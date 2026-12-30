// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Daemon telemetry-consent runtime and persisted owner grant state.
#![allow(
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    clippy::too_many_lines,
    clippy::shadow_reuse,
    clippy::indexing_slicing,
    clippy::as_conversions,
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::assert_is_empty,
    reason = "telemetry runtime maps persisted field names and owner scopes deterministically"
)]

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use net_telemetry::{
    OwnerAuthorization, PublicObservation, PublicTelemetrySnapshot, TelemetryConsent,
    TelemetryError, TelemetryExportBatch, TelemetryExportQueue, TelemetryField, TelemetryScope,
    project_public,
};
use serde::{Deserialize, Serialize};

use crate::error::DaemonError;

/// Persisted telemetry consent file name.
pub const TELEMETRY_CONSENT_FILE_NAME: &str = "telemetry-consent.json";
/// Persisted rotating public-submission credential file name.
pub const TELEMETRY_CREDENTIAL_FILE_NAME: &str = "telemetry-credential.json";
const TELEMETRY_CONSENT_VERSION: u32 = 1;
const TELEMETRY_CREDENTIAL_VERSION: u32 = 1;
const MAX_TELEMETRY_CONSENT_BYTES: u64 = 64 * 1024;
const MAX_TELEMETRY_CREDENTIAL_BYTES: u64 = 16 * 1024;

/// Persisted rotating unlinkable public-submission credential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicTelemetryCredential {
    /// Rotating credential identifier.
    pub credential_id: [u8; 16],
    /// Ephemeral signature seed for the rotating key.
    pub seed: [u8; 32],
    /// Credential expiry timestamp in milliseconds.
    pub expires_at_ms: u64,
    /// Next monotonic submission sequence.
    pub next_sequence: u64,
}

/// Bounded telemetry consent status for diagnostics/API/UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelemetryConsentStatus {
    /// Whether consent is active at the queried time.
    pub active: bool,
    /// Private/operator export enabled.
    pub private_export: bool,
    /// Public publication enabled.
    pub public_publish: bool,
    /// Selected public field names.
    pub public_fields: Vec<String>,
    /// Grant expiry timestamp in milliseconds.
    pub expires_at_ms: u64,
    /// Pinned scope digest in lowercase hex, when granted.
    pub digest_hex: String,
}

/// Daemon telemetry-consent state with atomic persistence.
#[derive(Debug, Clone)]
pub struct TelemetryRuntime {
    path: Option<PathBuf>,
    credential_path: Option<PathBuf>,
    consent: TelemetryConsent,
    scope: TelemetryScope,
    granted_at_ms: u64,
    expires_at_ms: u64,
    export_queue: TelemetryExportQueue,
    public_credential: Option<PublicTelemetryCredential>,
}

impl TelemetryRuntime {
    /// Opens the runtime and restores any persisted owner grant.
    pub fn open(state_dir: Option<&Path>) -> Result<Self, DaemonError> {
        let Some(dir) = state_dir else {
            return Ok(Self::empty(None));
        };
        fs::create_dir_all(dir).map_err(|error| {
            DaemonError::Journal(format!("cannot create telemetry state dir: {error}"))
        })?;
        let path = dir.join(TELEMETRY_CONSENT_FILE_NAME);
        let credential_path = dir.join(TELEMETRY_CREDENTIAL_FILE_NAME);
        let mut runtime = Self::empty(Some(path.clone()));
        runtime.credential_path = Some(credential_path);
        if let Some(stored_path) = runtime.credential_path.as_ref()
            && stored_path.exists()
            && let Ok(credential) = load_credential(stored_path)
        {
            runtime.public_credential = Some(credential);
        }
        if !path.exists() {
            return Ok(runtime);
        }
        let metadata = fs::metadata(&path).map_err(|error| {
            DaemonError::Journal(format!("cannot inspect telemetry consent: {error}"))
        })?;
        if metadata.len() > MAX_TELEMETRY_CONSENT_BYTES {
            return Err(DaemonError::Journal(String::from(
                "telemetry consent file exceeds size limit",
            )));
        }
        let bytes = fs::read(&path).map_err(|error| {
            DaemonError::Journal(format!("cannot read telemetry consent: {error}"))
        })?;
        let stored: PersistedConsent = serde_json::from_slice(&bytes).map_err(|error| {
            DaemonError::Journal(format!("telemetry consent file is malformed: {error}"))
        })?;
        if stored.version != TELEMETRY_CONSENT_VERSION {
            return Err(DaemonError::Journal(format!(
                "unsupported telemetry consent version {}",
                stored.version
            )));
        }
        let Some(scope) = stored.scope else {
            return Ok(runtime);
        };
        let scope = decode_scope(&scope)?;
        let digest = decode_fixed_hex::<48>(&stored.digest_hex)
            .map_err(|()| DaemonError::Journal(String::from("invalid telemetry consent digest")))?;
        let consent = TelemetryConsent::restore(
            scope.clone(),
            stored.granted_at_ms,
            stored.expires_at_ms,
            digest,
        )
        .map_err(|error| DaemonError::Journal(format!("invalid telemetry consent: {error}")))?;
        runtime.consent = consent;
        runtime.scope = scope;
        runtime.granted_at_ms = stored.granted_at_ms;
        runtime.expires_at_ms = stored.expires_at_ms;
        Ok(runtime)
    }

    fn empty(path: Option<PathBuf>) -> Self {
        Self {
            path,
            credential_path: None,
            consent: TelemetryConsent::disabled(),
            scope: TelemetryScope::default(),
            granted_at_ms: 0,
            expires_at_ms: 0,
            export_queue: TelemetryExportQueue::new(64, 1024 * 1024),
            public_credential: None,
        }
    }

    /// Returns the stored rotating public credential, if enrolled.
    #[must_use]
    pub const fn public_credential(&self) -> Option<&PublicTelemetryCredential> {
        self.public_credential.as_ref()
    }

    /// Persists a newly enrolled rotating public credential.
    pub fn store_public_credential(
        &mut self,
        credential: PublicTelemetryCredential,
    ) -> Result<(), DaemonError> {
        self.public_credential = Some(credential);
        self.persist_credential()
    }

    /// Returns the next submission sequence and increments it durably.
    pub fn take_next_public_sequence(&mut self) -> Result<u64, DaemonError> {
        let Some(credential) = self.public_credential.as_mut() else {
            return Err(DaemonError::Operation(String::from(
                "public telemetry credential is not enrolled",
            )));
        };
        let sequence = credential.next_sequence.max(1);
        credential.next_sequence = sequence.saturating_add(1);
        self.persist_credential()?;
        Ok(sequence)
    }

    fn persist_credential(&self) -> Result<(), DaemonError> {
        let Some(path) = &self.credential_path else {
            return Ok(());
        };
        let Some(credential) = &self.public_credential else {
            return Ok(());
        };
        let stored = PersistedCredential {
            version: TELEMETRY_CREDENTIAL_VERSION,
            credential_id_hex: hex(&credential.credential_id),
            seed_hex: hex(&credential.seed),
            expires_at_ms: credential.expires_at_ms,
            next_sequence: credential.next_sequence,
        };
        let bytes = serde_json::to_vec_pretty(&stored).map_err(|error| {
            DaemonError::Journal(format!("cannot encode telemetry credential: {error}"))
        })?;
        let temp = path.with_extension("tmp");
        write_owner_only_file(&temp, &bytes).map_err(|error| {
            DaemonError::Journal(format!("cannot write telemetry credential: {error}"))
        })?;
        if fs::rename(&temp, path).is_err() {
            let _removed = fs::remove_file(path);
            fs::rename(&temp, path).map_err(|error| {
                DaemonError::Journal(format!("cannot replace telemetry credential: {error}"))
            })?;
        }
        Ok(())
    }

    /// Grants consent for a validated scope after owner authorization.
    pub fn grant(
        &mut self,
        scope: TelemetryScope,
        authorization: &OwnerAuthorization,
        now_ms: u64,
        expires_at_ms: u64,
    ) -> Result<(), DaemonError> {
        let consent = TelemetryConsent::grant(scope.clone(), authorization, now_ms, expires_at_ms)
            .map_err(|error| DaemonError::InvalidConfig(error.to_string()))?;
        self.consent = consent;
        self.scope = scope;
        self.granted_at_ms = now_ms;
        self.expires_at_ms = expires_at_ms;
        self.persist()
    }

    /// Revokes consent immediately and clears persisted state.
    pub fn revoke(&mut self) -> Result<(), DaemonError> {
        self.consent.revoke();
        self.scope = TelemetryScope::default();
        self.granted_at_ms = 0;
        self.expires_at_ms = 0;
        self.export_queue.purge();
        self.persist()
    }

    /// Queues a signed public-safe export batch under active consent. Returns
    /// `true` when backpressure dropped an older queued batch.
    ///
    /// # Errors
    ///
    /// Returns a consent/projection error when publication is not authorized.
    pub fn enqueue_export_batch(
        &mut self,
        snapshot: &PublicTelemetrySnapshot,
        now_ms: u64,
        sequence: u64,
    ) -> Result<bool, DaemonError> {
        self.consent
            .require(&self.scope, now_ms)
            .map_err(|error| DaemonError::Operation(error.to_string()))?;
        if !self.scope.public_publish {
            return Err(DaemonError::Operation(String::from(
                "public telemetry publication is not enabled",
            )));
        }
        let payload = snapshot.encode();
        let digest = snapshot
            .digest()
            .map_err(|error| DaemonError::Operation(error.to_string()))?;
        Ok(self.export_queue.enqueue(TelemetryExportBatch {
            sequence,
            submitted_at_ms: now_ms,
            payload,
            digest,
        }))
    }

    /// Drains queued export batches in sequence order.
    pub fn drain_export_batches(&mut self) -> Vec<TelemetryExportBatch> {
        self.export_queue.drain()
    }

    /// Returns the queued export batch count.
    #[must_use]
    pub fn export_queue_len(&self) -> usize {
        self.export_queue.len()
    }

    /// Returns bounded consent status at `now_ms`.
    #[must_use]
    pub fn status(&self, now_ms: u64) -> TelemetryConsentStatus {
        let active = self.consent.is_active(now_ms);
        TelemetryConsentStatus {
            active,
            private_export: active && self.scope.private_export,
            public_publish: active && self.scope.public_publish,
            public_fields: self
                .scope
                .public_fields
                .iter()
                .map(|field| field_key(*field).to_string())
                .collect(),
            expires_at_ms: self.expires_at_ms,
            digest_hex: self
                .consent
                .scope_digest()
                .map_or_default(|digest| hex(digest)),
        }
    }

    /// Projects a public-safe observation under active consent.
    pub fn project_public(
        &self,
        observation: &PublicObservation,
        now_ms: u64,
        window_ms: u64,
        bucket_ms: u64,
    ) -> Result<PublicTelemetrySnapshot, TelemetryError> {
        project_public(
            observation,
            &self.consent,
            &self.scope,
            now_ms,
            window_ms,
            bucket_ms,
        )
    }

    fn persist(&self) -> Result<(), DaemonError> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let stored = PersistedConsent {
            version: TELEMETRY_CONSENT_VERSION,
            scope: self.consent.scope().map(|_| encode_scope(&self.scope)),
            granted_at_ms: self.granted_at_ms,
            expires_at_ms: self.expires_at_ms,
            digest_hex: self
                .consent
                .scope_digest()
                .map_or_default(|digest| hex(digest)),
        };
        let bytes = serde_json::to_vec_pretty(&stored).map_err(|error| {
            DaemonError::Journal(format!("cannot encode telemetry consent: {error}"))
        })?;
        let temp = path.with_extension("tmp");
        write_owner_only_file(&temp, &bytes).map_err(|error| {
            DaemonError::Journal(format!("cannot write telemetry consent: {error}"))
        })?;
        if fs::rename(&temp, path).is_err() {
            let _removed = fs::remove_file(path);
            fs::rename(&temp, path).map_err(|error| {
                DaemonError::Journal(format!("cannot replace telemetry consent: {error}"))
            })?;
        }
        Ok(())
    }
}

/// Writes telemetry secrets with owner-only creation permissions.
fn write_owner_only_file(path: &Path, bytes: &[u8]) -> Result<(), std::io::Error> {
    use std::io::Write as _;
    let mut options = fs::OpenOptions::new();
    let _flags = options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        let _mode = options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

#[derive(Debug, Serialize, Deserialize)]
struct PersistedCredential {
    version: u32,
    credential_id_hex: String,
    seed_hex: String,
    expires_at_ms: u64,
    next_sequence: u64,
}

fn load_credential(path: &Path) -> Result<PublicTelemetryCredential, DaemonError> {
    let metadata = fs::metadata(path).map_err(|error| {
        DaemonError::Journal(format!("cannot inspect telemetry credential: {error}"))
    })?;
    if metadata.len() > MAX_TELEMETRY_CREDENTIAL_BYTES {
        return Err(DaemonError::Journal(String::from(
            "telemetry credential file exceeds size limit",
        )));
    }
    let bytes = fs::read(path).map_err(|error| {
        DaemonError::Journal(format!("cannot read telemetry credential: {error}"))
    })?;
    let stored: PersistedCredential = serde_json::from_slice(&bytes).map_err(|error| {
        DaemonError::Journal(format!("telemetry credential file is malformed: {error}"))
    })?;
    if stored.version != TELEMETRY_CREDENTIAL_VERSION {
        return Err(DaemonError::Journal(format!(
            "unsupported telemetry credential version {}",
            stored.version
        )));
    }
    let credential_id = decode_fixed_hex::<16>(&stored.credential_id_hex)
        .map_err(|()| DaemonError::Journal(String::from("invalid telemetry credential id")))?;
    let seed = decode_fixed_hex::<32>(&stored.seed_hex)
        .map_err(|()| DaemonError::Journal(String::from("invalid telemetry credential seed")))?;
    Ok(PublicTelemetryCredential {
        credential_id,
        seed,
        expires_at_ms: stored.expires_at_ms,
        next_sequence: stored.next_sequence,
    })
}

#[derive(Debug, Serialize, Deserialize)]
struct PersistedConsent {
    version: u32,
    scope: Option<PersistedScope>,
    granted_at_ms: u64,
    expires_at_ms: u64,
    digest_hex: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedScope {
    private_export: bool,
    public_publish: bool,
    public_fields: Vec<String>,
}

fn encode_scope(scope: &TelemetryScope) -> PersistedScope {
    PersistedScope {
        private_export: scope.private_export,
        public_publish: scope.public_publish,
        public_fields: scope
            .public_fields
            .iter()
            .map(|field| field_key(*field).to_string())
            .collect(),
    }
}

fn decode_scope(scope: &PersistedScope) -> Result<TelemetryScope, DaemonError> {
    let mut fields = BTreeSet::new();
    for name in &scope.public_fields {
        let field = parse_field(name)
            .ok_or_else(|| DaemonError::Journal(format!("unknown telemetry field {name}")))?;
        fields.insert(field);
    }
    let decoded = TelemetryScope {
        private_export: scope.private_export,
        public_publish: scope.public_publish,
        public_fields: fields,
    };
    decoded
        .validate()
        .map_err(|error| DaemonError::Journal(format!("invalid telemetry scope: {error}")))?;
    Ok(decoded)
}

pub(crate) const fn field_key(field: TelemetryField) -> &'static str {
    match field {
        TelemetryField::ProtocolVersion => "protocol_version",
        TelemetryField::PlatformFamily => "platform_family",
        TelemetryField::InterfaceClass => "interface_class",
        TelemetryField::RadioBand => "radio_band",
        TelemetryField::UptimeBucket => "uptime_bucket",
        TelemetryField::PeerCountBucket => "peer_count_bucket",
        TelemetryField::PathTypes => "path_types",
        TelemetryField::DeliveredCount => "delivered_count",
        TelemetryField::DroppedCount => "dropped_count",
        TelemetryField::CoarseCell => "coarse_cell",
        TelemetryField::NodeId => "node_id",
        TelemetryField::PeerIds => "peer_ids",
        TelemetryField::PreciseLocation => "precise_location",
        TelemetryField::MessageContent => "message_content",
        TelemetryField::Logs => "logs",
    }
}

pub(crate) fn parse_field(name: &str) -> Option<TelemetryField> {
    Some(match name {
        "protocol_version" => TelemetryField::ProtocolVersion,
        "platform_family" => TelemetryField::PlatformFamily,
        "interface_class" => TelemetryField::InterfaceClass,
        "radio_band" => TelemetryField::RadioBand,
        "uptime_bucket" => TelemetryField::UptimeBucket,
        "peer_count_bucket" => TelemetryField::PeerCountBucket,
        "path_types" => TelemetryField::PathTypes,
        "delivered_count" => TelemetryField::DeliveredCount,
        "dropped_count" => TelemetryField::DroppedCount,
        "coarse_cell" => TelemetryField::CoarseCell,
        "node_id" => TelemetryField::NodeId,
        "peer_ids" => TelemetryField::PeerIds,
        "precise_location" => TelemetryField::PreciseLocation,
        "message_content" => TelemetryField::MessageContent,
        "logs" => TelemetryField::Logs,
        _ => return None,
    })
}

pub(crate) fn hex_bytes(bytes: &[u8]) -> String {
    hex(bytes)
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let _ignored = write!(&mut out, "{byte:02x}");
    }
    out
}

fn decode_fixed_hex<const N: usize>(text: &str) -> Result<[u8; N], ()> {
    if text.len() != N.saturating_mul(2) {
        return Err(());
    }
    let mut out = [0_u8; N];
    let bytes = text.as_bytes();
    for (index, slot) in out.iter_mut().enumerate() {
        let pair = bytes
            .get(index.saturating_mul(2)..index.saturating_mul(2).saturating_add(2))
            .ok_or(())?;
        let high = (pair[0] as char).to_digit(16).ok_or(())?;
        let low = (pair[1] as char).to_digit(16).ok_or(())?;
        *slot = u8::try_from((high << 4) | low).map_err(|_| ())?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        reason = "telemetry runtime tests use fixed owner grants and temporary state directories"
    )]

    use super::*;
    use net_telemetry::{OWNER_TELEMETRY_SCOPE, TelemetryField};

    fn scope() -> TelemetryScope {
        let mut fields = BTreeSet::new();
        fields.insert(TelemetryField::ProtocolVersion);
        fields.insert(TelemetryField::PlatformFamily);
        TelemetryScope {
            private_export: false,
            public_publish: true,
            public_fields: fields,
        }
    }

    fn auth(now_ms: u64) -> OwnerAuthorization {
        OwnerAuthorization {
            scope: OWNER_TELEMETRY_SCOPE.to_string(),
            step_up: true,
            expires_at_ms: now_ms + 1_000,
        }
    }

    #[test]
    fn grants_persists_restores_and_revokes_consent() {
        let dir = std::env::temp_dir().join(format!(
            "quantlinks-telemetry-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        fs::create_dir_all(&dir).unwrap();
        let mut runtime = TelemetryRuntime::open(Some(&dir)).unwrap();
        assert!(!runtime.status(100).active);
        runtime.grant(scope(), &auth(100), 100, 10_000).unwrap();
        let status = runtime.status(200);
        assert!(status.active);
        assert!(status.public_publish);
        assert_eq!(status.public_fields.len(), 2);
        assert!(!status.digest_hex.is_empty());
        drop(runtime);

        let mut reopened = TelemetryRuntime::open(Some(&dir)).unwrap();
        assert!(reopened.status(200).active);
        assert!(!reopened.status(10_000).active);
        reopened.revoke().unwrap();
        assert!(!reopened.status(200).active);
        drop(reopened);
        let after_revoke = TelemetryRuntime::open(Some(&dir)).unwrap();
        assert!(!after_revoke.status(200).active);
        let _removed = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_unauthorized_or_forbidden_grants() {
        let dir = std::env::temp_dir().join(format!(
            "quantlinks-telemetry-deny-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        let mut runtime = TelemetryRuntime::open(Some(&dir)).unwrap();
        let mut bad_auth = auth(100);
        bad_auth.step_up = false;
        assert!(runtime.grant(scope(), &bad_auth, 100, 10_000).is_err());
        let mut bad_scope = scope();
        bad_scope.public_fields.insert(TelemetryField::NodeId);
        assert!(runtime.grant(bad_scope, &auth(100), 100, 10_000).is_err());
        let _removed = fs::remove_dir_all(&dir);
    }
    #[test]
    fn queues_export_batches_and_purges_them_on_revoke() {
        let mut runtime = TelemetryRuntime::open(None).unwrap();
        runtime.grant(scope(), &auth(100), 100, 10_000).unwrap();
        let observation = PublicObservation {
            protocol_version: String::from("1.1.2"),
            platform_family: String::from("linux-x86_64"),
            interface_class: String::from("rnode"),
            radio_band: Some(String::from("915mhz")),
            uptime_secs: 3_600,
            peer_count: 2,
            path_types: BTreeSet::new(),
            delivered: 4,
            dropped: 0,
            coarse_cell: None,
        };
        let snapshot = runtime
            .project_public(&observation, 200, 60_000, 900_000)
            .unwrap();
        assert!(!runtime.enqueue_export_batch(&snapshot, 200, 1).unwrap());
        assert_eq!(runtime.export_queue_len(), 1);
        let drained = runtime.drain_export_batches();
        assert_eq!(drained.len(), 1);
        assert_eq!(drained[0].sequence, 1);
        assert!(!runtime.enqueue_export_batch(&snapshot, 200, 2).unwrap());
        runtime.revoke().unwrap();
        assert_eq!(runtime.export_queue_len(), 0);
    }
}
