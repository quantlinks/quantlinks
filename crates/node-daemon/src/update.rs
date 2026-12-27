// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Live signed-update control plane wiring: daemon update configuration,
//! persistent counter-signing state key, bounded artifact loading, and API
//! response conversion over `net-update`.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::missing_docs_in_private_items,
    clippy::too_many_lines,
    reason = "update wiring groups small deterministic filesystem conversions and response mapping"
)]

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use net_api::{
    ApplyUpdateResponse, MAX_UPDATE_ARTIFACT_BYTES, MAX_UPDATE_ARTIFACT_PATH_BYTES,
    UpdateDiffEntry, UpdateInstalledRelease, UpdatePlanResponse,
};
use net_crypto::{SignatureKeyPair, identity_from_seed, random_array};
use net_update::{
    ApplyOutcome, FileArtifactHealthProbe, FileCounterStore, FileSlotManager, InstalledRelease,
    ReleaseTrustRoot, SignedReleaseManifest, UpdateAction, UpdateChannel, UpdateEngine, UpdatePlan,
    fetch_http_url,
};
use serde::Deserialize;

use crate::error::DaemonError;

/// Configuration for the daemon-hosted signed-update control plane.
///
/// Slot state, the monotonic signed counter, and the local counter-signing
/// state key live under an operator state directory so they survive daemon
/// restarts and stay outside replaceable installation slots.
#[derive(Clone)]
#[non_exhaustive]
pub struct UpdateControlConfig {
    /// Pinned ML-DSA-87 and LMS/XMSS release verification keys.
    trust_root: ReleaseTrustRoot,
    /// Policy-allowed release channel.
    allowed_channel: UpdateChannel,
    /// A/B slot directory root.
    slot_root: PathBuf,
    /// Signed anti-rollback counter file path.
    counter_path: PathBuf,
    /// Persistent seed file for the local counter-signing state key.
    state_key_path: PathBuf,
    /// Optional allowlisted HTTP update-source base URL.
    source_base_url: Option<String>,
    /// Optional deterministic state seed (tests only).
    state_seed: Option<[u8; 32]>,
}

impl fmt::Debug for UpdateControlConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UpdateControlConfig")
            .field("trust_root", &self.trust_root)
            .field("allowed_channel", &self.allowed_channel)
            .field("slot_root", &self.slot_root)
            .field("counter_path", &self.counter_path)
            .field("state_key_path", &self.state_key_path)
            .field("source_base_url", &self.source_base_url)
            .field("state_seed_present", &self.state_seed.is_some())
            .finish()
    }
}

impl UpdateControlConfig {
    /// Builds update paths under `<state_dir>/update`.
    #[must_use]
    pub fn under_state_dir(
        state_dir: impl Into<PathBuf>,
        trust_root: ReleaseTrustRoot,
        allowed_channel: UpdateChannel,
    ) -> Self {
        let root = state_dir.into().join("update");
        Self {
            trust_root,
            allowed_channel,
            slot_root: root.join("slots"),
            counter_path: root.join("counter.json"),
            state_key_path: root.join("state-key.bin"),
            source_base_url: None,
            state_seed: None,
        }
    }

    /// Supplies an allowlisted HTTP update-source base URL.
    #[must_use]
    pub fn with_source_base_url(mut self, base: impl Into<String>) -> Self {
        self.source_base_url = Some(base.into());
        self
    }

    /// Supplies a deterministic counter-signing seed instead of loading or
    /// creating the state key file (tests only).
    #[must_use]
    pub const fn with_state_seed(mut self, seed: [u8; 32]) -> Self {
        self.state_seed = Some(seed);
        self
    }

    /// Returns the policy-allowed update channel.
    #[must_use]
    pub const fn allowed_channel(&self) -> UpdateChannel {
        self.allowed_channel
    }

    /// Returns the pinned release trust root.
    #[must_use]
    pub const fn trust_root(&self) -> &ReleaseTrustRoot {
        &self.trust_root
    }

    /// Returns the A/B slot root.
    #[must_use]
    pub fn slot_root(&self) -> &Path {
        &self.slot_root
    }

    /// Returns the signed counter file path.
    #[must_use]
    pub fn counter_path(&self) -> &Path {
        &self.counter_path
    }

    /// Returns the state-key seed file path.
    #[must_use]
    pub fn state_key_path(&self) -> &Path {
        &self.state_key_path
    }

    /// Returns the allowlisted update-source base URL, if configured.
    #[must_use]
    pub fn source_base_url(&self) -> Option<&str> {
        self.source_base_url.as_deref()
    }
}

/// Parses a release channel name for daemon CLI configuration.
///
/// # Errors
///
/// Returns [`DaemonError::InvalidConfig`] for unknown channel names.
pub fn parse_update_channel(value: &str) -> Result<UpdateChannel, DaemonError> {
    match value {
        "stable" => Ok(UpdateChannel::Stable),
        "beta" => Ok(UpdateChannel::Beta),
        "nightly" => Ok(UpdateChannel::Nightly),
        other => Err(DaemonError::InvalidConfig(format!(
            "unknown update channel {other}; expected stable|beta|nightly"
        ))),
    }
}

/// Parses a trust-root JSON document like `net-release trust-root --output`.
///
/// # Errors
///
/// Returns [`DaemonError::InvalidConfig`] for malformed JSON/hex or invalid
/// ML-DSA public-key bytes.
pub fn parse_trust_root_json(text: &str) -> Result<ReleaseTrustRoot, DaemonError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[allow(
        clippy::struct_field_names,
        reason = "field names mirror the net-release trust-root JSON document schema"
    )]
    struct TrustRootJson {
        ml_dsa_public_key_hex: String,
        lms_public_key_hex: Option<String>,
        xmss_public_key_hex: Option<String>,
    }
    let document: TrustRootJson = serde_json::from_str(text)
        .map_err(|error| DaemonError::InvalidConfig(format!("trust root JSON: {error}")))?;
    let ml_dsa = hex_decode(&document.ml_dsa_public_key_hex)?;
    let lms = document
        .lms_public_key_hex
        .as_deref()
        .map(hex_decode)
        .transpose()?;
    let xmss = document
        .xmss_public_key_hex
        .as_deref()
        .map(hex_decode)
        .transpose()?;
    ReleaseTrustRoot::new(ml_dsa, lms, xmss).map_err(DaemonError::from)
}

/// Loads a trust-root JSON document from an operator path.
///
/// # Errors
///
/// Returns I/O, encoding, or validation errors.
pub fn load_trust_root_json(path: &Path) -> Result<ReleaseTrustRoot, DaemonError> {
    let bytes = fs::read(path).map_err(|error| {
        DaemonError::InvalidConfig(format!(
            "cannot read update trust root {}: {error}",
            path.display()
        ))
    })?;
    let text = core::str::from_utf8(&bytes).map_err(|error| {
        DaemonError::InvalidConfig(format!("update trust root is not UTF-8: {error}"))
    })?;
    parse_trust_root_json(text)
}

/// Builds a live `UpdateEngine` over the file slot manager, file health probe,
/// signed counter store, and persistent local state key.
///
/// # Errors
///
/// Returns slot, counter-signing key, crypto, or configuration errors.
pub fn build_update_engine(config: &UpdateControlConfig) -> Result<UpdateEngine, DaemonError> {
    if let Some(base) = &config.source_base_url {
        validate_source_base(base)?;
    }
    let state_key = load_or_create_state_key(config)?;
    let slots = FileSlotManager::new(&config.slot_root)?;
    let health = FileArtifactHealthProbe::new(&config.slot_root);
    let counter = FileCounterStore::new(&config.counter_path);
    Ok(UpdateEngine::new(
        config.trust_root.clone(),
        config.allowed_channel,
        Box::new(slots),
        Box::new(health),
        Box::new(counter),
        state_key,
    ))
}

/// Loads or creates the local counter-signing seed.
fn load_or_create_state_key(config: &UpdateControlConfig) -> Result<SignatureKeyPair, DaemonError> {
    let seed = if let Some(seed) = config.state_seed {
        seed
    } else if config.state_key_path.exists() {
        let bytes = fs::read(&config.state_key_path).map_err(|error| {
            DaemonError::Io(format!(
                "cannot read update state key {}: {error}",
                config.state_key_path.display()
            ))
        })?;
        let seed: [u8; 32] = bytes.try_into().map_err(|_bytes: Vec<u8>| {
            DaemonError::Identity(String::from(
                "update state key file must contain exactly 32 bytes",
            ))
        })?;
        seed
    } else {
        let seed =
            random_array::<32>().map_err(|error| DaemonError::Identity(error.to_string()))?;
        write_state_key(&config.state_key_path, &seed)?;
        seed
    };
    identity_from_seed(&seed).map_err(|error| DaemonError::Identity(error.to_string()))
}

/// Persists the local state-key seed with user-only permissions.
fn write_state_key(path: &Path, seed: &[u8; 32]) -> Result<(), DaemonError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| DaemonError::Io(error.to_string()))?;
    }
    let temp = path.with_extension("bin.tmp");
    let mut options = OpenOptions::new();
    let _opts = options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let _mode = options.mode(0o600);
    }
    let mut file = options
        .open(&temp)
        .map_err(|error| DaemonError::Io(error.to_string()))?;
    file.write_all(seed)
        .map_err(|error| DaemonError::Io(error.to_string()))?;
    file.sync_all()
        .map_err(|error| DaemonError::Io(error.to_string()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&temp, fs::Permissions::from_mode(0o600))
            .map_err(|error| DaemonError::Io(error.to_string()))?;
    }
    if let Err(first) = fs::rename(&temp, path) {
        if fs::remove_file(path).is_err() {
            return Err(DaemonError::Io(first.to_string()));
        }
        fs::rename(&temp, path).map_err(|error| DaemonError::Io(error.to_string()))?;
    }
    Ok(())
}

/// Parses a signed release manifest JSON payload.
///
/// # Errors
///
/// Returns [`DaemonError::Update`] for malformed JSON.
pub fn parse_signed_manifest_json(
    signed_manifest_json: &str,
) -> Result<SignedReleaseManifest, DaemonError> {
    serde_json::from_str(signed_manifest_json)
        .map_err(|error| DaemonError::Update(format!("invalid signed manifest JSON: {error}")))
}

/// Resolves a signed manifest from inline JSON or an allowlisted source URL.
///
/// # Errors
///
/// Returns source-policy, HTTP fetch, encoding, or manifest parse errors.
pub fn resolve_signed_manifest(
    signed_manifest_json: &str,
    manifest_url: &str,
    source_base_url: Option<&str>,
) -> Result<SignedReleaseManifest, DaemonError> {
    let has_json = !signed_manifest_json.trim().is_empty();
    let has_url = !manifest_url.is_empty();
    if has_json == has_url {
        return Err(DaemonError::InvalidConfig(String::from(
            "exactly one of signed_manifest_json or manifest_url is required",
        )));
    }
    if has_json {
        return parse_signed_manifest_json(signed_manifest_json);
    }
    validate_source_url(source_base_url, manifest_url)?;
    let bytes = fetch_http_url(manifest_url, net_api::MAX_UPDATE_MANIFEST_BYTES)?;
    let text = core::str::from_utf8(&bytes)
        .map_err(|error| DaemonError::Update(format!("remote manifest is not UTF-8: {error}")))?;
    parse_signed_manifest_json(text)
}

/// Validates an update-source base URL.
fn validate_source_base(base: &str) -> Result<(), DaemonError> {
    let trimmed = base.trim_end_matches('/');
    if !trimmed.starts_with("http://")
        || trimmed.len() <= "http://".len()
        || trimmed
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
        || trimmed.contains('?')
        || trimmed.contains('#')
        || trimmed
            .split('/')
            .any(|segment| segment == ".." || segment == ".")
    {
        return Err(DaemonError::InvalidConfig(String::from(
            "update source must be a bounded http:// base URL without query/fragment or traversal",
        )));
    }
    Ok(())
}

/// Validates that a URL is inside the configured allowlisted source base.
///
/// # Errors
///
/// Returns configuration or update-policy errors.
pub fn validate_source_url(source_base_url: Option<&str>, url: &str) -> Result<(), DaemonError> {
    let Some(base) = source_base_url else {
        return Err(DaemonError::Update(String::from(
            "update source fetch is disabled; configure --update-source",
        )));
    };
    validate_source_base(base)?;
    if url.len() > net_api::MAX_UPDATE_SOURCE_URL_BYTES
        || url.chars().any(|ch| ch.is_control() || ch.is_whitespace())
        || url.contains('?')
        || url.contains('#')
    {
        return Err(DaemonError::Update(String::from(
            "update source URL is invalid or exceeds bounds",
        )));
    }
    let normalized = base.trim_end_matches('/');
    let Some(suffix) = url.strip_prefix(normalized) else {
        return Err(DaemonError::Update(String::from(
            "update source URL is outside the configured update source",
        )));
    };
    if !(suffix.is_empty() || suffix.starts_with('/')) {
        return Err(DaemonError::Update(String::from(
            "update source URL is outside the configured update source",
        )));
    }
    if suffix
        .split('/')
        .any(|segment| segment == ".." || segment == ".")
    {
        return Err(DaemonError::Update(String::from(
            "update source URL contains traversal segments",
        )));
    }
    Ok(())
}

/// Resolves exactly one update artifact source into bounded bytes.
///
/// # Errors
///
/// Returns validation, filesystem, HTTP fetch, size, or emptiness errors.
pub fn resolve_update_artifact(
    artifact: &[u8],
    artifact_path: &str,
    artifact_url: &str,
    source_base_url: Option<&str>,
) -> Result<Vec<u8>, DaemonError> {
    let has_inline = !artifact.is_empty();
    let has_path = !artifact_path.is_empty();
    let has_url = !artifact_url.is_empty();
    let selected = usize::from(has_inline)
        .saturating_add(usize::from(has_path))
        .saturating_add(usize::from(has_url));
    if selected != 1 {
        return Err(DaemonError::InvalidConfig(String::from(
            "exactly one of artifact, artifact_path, or artifact_url is required",
        )));
    }
    if has_inline {
        if artifact.len() > MAX_UPDATE_ARTIFACT_BYTES {
            return Err(DaemonError::InvalidConfig(format!(
                "artifact exceeds {MAX_UPDATE_ARTIFACT_BYTES} byte limit"
            )));
        }
        return Ok(artifact.to_vec());
    }
    if has_url {
        validate_source_url(source_base_url, artifact_url)?;
        let bytes = fetch_http_url(artifact_url, MAX_UPDATE_ARTIFACT_BYTES)?;
        if bytes.is_empty() {
            return Err(DaemonError::Update(String::from(
                "remote update artifact is empty",
            )));
        }
        return Ok(bytes);
    }
    if artifact_path.len() > MAX_UPDATE_ARTIFACT_PATH_BYTES {
        return Err(DaemonError::InvalidConfig(String::from(
            "artifact_path exceeds length limit",
        )));
    }
    if artifact_path.chars().any(char::is_control) {
        return Err(DaemonError::InvalidConfig(String::from(
            "artifact_path contains control characters",
        )));
    }
    let path = Path::new(artifact_path);
    let metadata = fs::metadata(path).map_err(|error| {
        DaemonError::Update(format!(
            "cannot stat update artifact {}: {error}",
            path.display()
        ))
    })?;
    if !metadata.is_file() {
        return Err(DaemonError::Update(format!(
            "update artifact {} is not a regular file",
            path.display()
        )));
    }
    if metadata.len() > u64::try_from(MAX_UPDATE_ARTIFACT_BYTES).unwrap_or(u64::MAX) {
        return Err(DaemonError::Update(format!(
            "update artifact exceeds {MAX_UPDATE_ARTIFACT_BYTES} byte limit"
        )));
    }
    let bytes = fs::read(path).map_err(|error| {
        DaemonError::Update(format!(
            "cannot read update artifact {}: {error}",
            path.display()
        ))
    })?;
    if bytes.is_empty() {
        return Err(DaemonError::Update(String::from(
            "update artifact is empty",
        )));
    }
    if bytes.len() > MAX_UPDATE_ARTIFACT_BYTES {
        return Err(DaemonError::Update(format!(
            "update artifact exceeds {MAX_UPDATE_ARTIFACT_BYTES} byte limit"
        )));
    }
    Ok(bytes)
}

/// Maps a verified native update plan to the API response.
#[must_use]
pub fn plan_to_api(plan: &UpdatePlan) -> UpdatePlanResponse {
    UpdatePlanResponse {
        release_id: plan.release_id.clone(),
        channel: plan.channel.as_str().to_string(),
        proposed_counter: plan.proposed_counter,
        stored_counter: plan.stored_counter,
        action: action_name(plan.action).to_string(),
        current_release: plan.current_release.as_ref().map(installed_release_to_api),
        diff: plan
            .diff
            .iter()
            .map(|entry| UpdateDiffEntry {
                field: entry.field.clone(),
                previous: entry.previous.clone(),
                next: entry.next.clone(),
            })
            .collect(),
        health_check_required: plan.health_check_required,
    }
}

/// Maps an apply outcome and persisted counter to the API response.
#[must_use]
pub fn apply_outcome_to_api(outcome: &ApplyOutcome, stored_counter: u64) -> ApplyUpdateResponse {
    match outcome {
        ApplyOutcome::Activated {
            slot,
            release,
            previous,
        } => ApplyUpdateResponse {
            activated: true,
            slot: slot.as_str().to_string(),
            release: Some(installed_release_to_api(release)),
            previous: previous.as_ref().map(installed_release_to_api),
            cause: String::new(),
            stored_counter,
        },
        ApplyOutcome::RolledBack {
            failed_slot,
            restored,
            cause,
        } => ApplyUpdateResponse {
            activated: false,
            slot: failed_slot.as_str().to_string(),
            release: restored.as_ref().map(installed_release_to_api),
            previous: None,
            cause: cause.clone(),
            stored_counter,
        },
        _ => ApplyUpdateResponse {
            activated: false,
            slot: String::new(),
            release: None,
            previous: None,
            cause: String::from("unrecognized apply outcome"),
            stored_counter,
        },
    }
}

/// Converts installed-release metadata to its API representation.
fn installed_release_to_api(release: &InstalledRelease) -> UpdateInstalledRelease {
    UpdateInstalledRelease {
        slot: release.slot.as_str().to_string(),
        release_id: release.release_id.clone(),
        counter: release.counter,
        full_release_hash_hex: hex_encode(&release.full_release_hash),
        artifact_sha384_hex: hex_encode(&release.artifact_sha384),
    }
}

/// Returns the stable update action name.
const fn action_name(action: UpdateAction) -> &'static str {
    match action {
        UpdateAction::Full => "full",
        UpdateAction::Delta => "delta",
        _ => "unknown",
    }
}

/// Encodes bytes as lowercase hex.
fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let high = usize::from(byte >> 4);
        let low = usize::from(byte & 0x0f);
        if let (Some(h), Some(l)) = (HEX.get(high), HEX.get(low)) {
            out.push(char::from(*h));
            out.push(char::from(*l));
        }
    }
    out
}

/// Decodes ASCII hexadecimal bytes.
fn hex_decode(text: &str) -> Result<Vec<u8>, DaemonError> {
    let raw = text.trim().as_bytes();
    let (pairs, remainder) = raw.as_chunks::<2>();
    if !remainder.is_empty() {
        return Err(DaemonError::InvalidConfig(String::from(
            "hex input must have even length",
        )));
    }
    let mut out = Vec::with_capacity(pairs.len());
    for pair in pairs {
        let first = pair
            .first()
            .copied()
            .ok_or_else(|| DaemonError::InvalidConfig(String::from("truncated hex input")))?;
        let second = pair
            .get(1)
            .copied()
            .ok_or_else(|| DaemonError::InvalidConfig(String::from("truncated hex input")))?;
        let high = hex_digit(first)?;
        let low = hex_digit(second)?;
        out.push(high.wrapping_shl(4) | low);
    }
    Ok(out)
}

/// Decodes one hexadecimal digit.
fn hex_digit(byte: u8) -> Result<u8, DaemonError> {
    match byte {
        b'0'..=b'9' => Ok(byte.wrapping_sub(b'0')),
        b'a'..=b'f' => Ok(byte.wrapping_sub(b'a').wrapping_add(10)),
        b'A'..=b'F' => Ok(byte.wrapping_sub(b'A').wrapping_add(10)),
        _other => Err(DaemonError::InvalidConfig(String::from(
            "invalid hexadecimal digit",
        ))),
    }
}
