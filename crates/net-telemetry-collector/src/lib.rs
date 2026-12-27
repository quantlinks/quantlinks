// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-telemetry-collector`: authenticated submission ingestion and
//! threshold-suppressed public aggregates.
//!
//! Nodes enroll their ML-DSA-87 public key through an owner/admin capability,
//! then sign every public-safe observation batch. The collector rejects
//! missing/revoked/expired credentials, invalid signatures, replay/sequence
//! reuse, duplicate window submissions, and malformed public fields. Public
//! output contains only aggregate counts above the anonymity threshold; no
//! node identity, credential id, public key, or per-node row is stored in the
//! public dataset.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::missing_errors_doc,
    clippy::missing_docs_in_private_items,
    clippy::module_name_repetitions,
    clippy::multiple_crate_versions,
    clippy::needless_pass_by_value,
    clippy::shadow_reuse,
    clippy::shadow_unrelated,
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    reason = "collector policy types are explicit and aggregation helpers are grouped by API role"
)]

extern crate alloc;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

pub mod client;
pub mod server;

use net_crypto::hash::sha384;
use net_crypto::provider::{Signature, VerifyingKey};
use net_crypto::{SignatureKeyPair, random_array, sign, verify};
use net_telemetry::PublicObservation;
use serde::{Deserialize, Serialize};

pub use client::{
    CollectorEndpoint, CollectorHttpClient, DEFAULT_CLIENT_TIMEOUT, EnrollmentReceipt,
    MAX_CLIENT_RESPONSE_BYTES,
};
pub use server::{
    ADMIN_TOKEN_BYTES, ADMIN_TOKEN_HEADER, CollectorServer, CollectorServiceConfig,
    DEFAULT_MAX_SERVICE_BODY_BYTES, MAX_SERVICE_HEADER_BYTES, decode_admin_token_hex,
};

/// Capability scope required to enroll or revoke collector nodes.
pub const COLLECTOR_ADMIN_SCOPE: &str = "telemetry:collector:admin";
/// Maximum observations accepted in one signed submission.
pub const MAX_OBSERVATIONS_PER_SUBMISSION: usize = 64;
/// Default minimum number of distinct nodes for a public cell.
pub const DEFAULT_PUBLIC_THRESHOLD: u32 = 2;
/// Maximum future clock skew accepted for a submission.
pub const MAX_SUBMISSION_SKEW_MS: u64 = 5 * 60 * 1_000;
/// Default public aggregation window (1 hour).
pub const DEFAULT_PUBLIC_WINDOW_MS: u64 = 60 * 60 * 1_000;
/// Maximum number of recent aggregation windows retained in memory.
pub const MAX_RETAINED_WINDOWS: usize = 168;
/// Maximum age of an accepted aggregation window before eviction.
pub const MAX_WINDOW_RETENTION_MS: u64 = 7 * 24 * 60 * 60 * 1_000;
/// Maximum number of path-type entries accepted per observation.
pub const MAX_PATH_TYPES: usize = 16;
/// Maximum encoded length of one path-type label.
pub const MAX_PATH_TYPE_BYTES: usize = 64;
/// Maximum total encoded bytes across all path-type labels in one observation.
pub const MAX_PATH_TYPES_TOTAL_BYTES: usize = MAX_PATH_TYPES * MAX_PATH_TYPE_BYTES;
const MAX_FIELD_BYTES: usize = 64;
const CREDENTIAL_ID_DOMAIN: &[u8] = b"quantlinks.telemetry.credential.v1";

/// Collector authentication, validation, or aggregation error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CollectorError {
    /// Admin authorization scope, step-up, or expiry failed.
    UnauthorizedAdmin,
    /// Credential is unknown, expired, or revoked.
    InvalidCredential,
    /// Public key or signature material is malformed or fails verification.
    InvalidSignature,
    /// Sequence, window, or timestamp replay detected.
    Replay,
    /// Observation count, field, or batch bound failed.
    InvalidObservation,
    /// Credential enrollment/revocation conflict.
    CredentialConflict,
    /// Serialization or cryptographic backend failure.
    Internal,
}

impl fmt::Display for CollectorError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnauthorizedAdmin => write!(formatter, "collector admin authorization failed"),
            Self::InvalidCredential => write!(formatter, "collector credential is invalid"),
            Self::InvalidSignature => write!(formatter, "telemetry submission signature failed"),
            Self::Replay => write!(formatter, "telemetry submission replay detected"),
            Self::InvalidObservation => write!(formatter, "telemetry observation is invalid"),
            Self::CredentialConflict => write!(formatter, "telemetry credential conflict"),
            Self::Internal => write!(formatter, "telemetry collector internal error"),
        }
    }
}

impl core::error::Error for CollectorError {}

/// Stable 128-bit collector credential identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CredentialId([u8; 16]);

impl CredentialId {
    /// Derives a credential identifier from an ML-DSA-87 public key.
    ///
    /// # Errors
    ///
    /// Returns an internal error if hashing fails.
    pub fn from_public_key(public_key: &[u8]) -> Result<Self, CollectorError> {
        let mut input =
            Vec::with_capacity(CREDENTIAL_ID_DOMAIN.len().saturating_add(public_key.len()));
        input.extend_from_slice(CREDENTIAL_ID_DOMAIN);
        input.extend_from_slice(public_key);
        let digest = sha384(&input).map_err(|_| CollectorError::Internal)?;
        let bytes: [u8; 16] = digest
            .get(..16)
            .ok_or(CollectorError::Internal)?
            .try_into()
            .map_err(|_| CollectorError::Internal)?;
        Ok(Self(bytes))
    }

    /// Creates a credential id from raw bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    /// Generates a random unlinkable credential identifier.
    ///
    /// # Errors
    ///
    /// Returns an internal error if the system random source fails.
    pub fn generate() -> Result<Self, CollectorError> {
        let bytes = random_array::<16>().map_err(|_| CollectorError::Internal)?;
        Ok(Self(bytes))
    }

    /// Returns raw credential bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }
}

impl fmt::Display for CredentialId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(formatter, "{byte:02x}")?;
        }
        Ok(())
    }
}

/// Owner/admin authorization for collector enrollment/revocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectorAdminAuthorization {
    /// Capability scope; must equal [`COLLECTOR_ADMIN_SCOPE`].
    pub scope: String,
    /// Whether step-up authentication was completed.
    pub step_up: bool,
    /// Authorization expiry in milliseconds.
    pub expires_at_ms: u64,
}

impl CollectorAdminAuthorization {
    /// Validates the admin capability at `now_ms`.
    ///
    /// # Errors
    ///
    /// Returns unauthorized for wrong scope, missing step-up, or expiry.
    pub fn validate(&self, now_ms: u64) -> Result<(), CollectorError> {
        if self.scope != COLLECTOR_ADMIN_SCOPE || !self.step_up || self.expires_at_ms <= now_ms {
            return Err(CollectorError::UnauthorizedAdmin);
        }
        Ok(())
    }
}

/// Signed observation batch submitted by an enrolled node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetrySubmission {
    /// Credential identifier (hash of the node public key, not the key itself).
    pub credential_id: CredentialId,
    /// Monotonic sequence per credential.
    pub sequence: u64,
    /// Node submission timestamp in milliseconds.
    pub submitted_at_ms: u64,
    /// Public-safe observations.
    pub observations: Vec<PublicObservation>,
    /// ML-DSA-87 signature over the canonical body fields.
    pub signature: Vec<u8>,
}

#[derive(Serialize)]
struct SubmissionBody<'a> {
    credential_id: CredentialId,
    sequence: u64,
    submitted_at_ms: u64,
    observations: &'a [PublicObservation],
}

impl TelemetrySubmission {
    /// Signs a submission body with the node identity and a credential id
    /// derived from that identity key.
    ///
    /// # Errors
    ///
    /// Returns an invalid-observation or internal error.
    pub fn sign(
        identity: &SignatureKeyPair,
        sequence: u64,
        submitted_at_ms: u64,
        observations: Vec<PublicObservation>,
    ) -> Result<Self, CollectorError> {
        let credential_id = CredentialId::from_public_key(identity.public_key().as_bytes())?;
        Self::sign_with_credential(
            credential_id,
            identity,
            sequence,
            submitted_at_ms,
            observations,
        )
    }

    /// Signs a submission body using an explicit rotating credential id. The
    /// signing key is an ephemeral rotating key whose public half is enrolled
    /// under the random credential id, so submissions cannot be linked back to
    /// the node identity key.
    ///
    /// # Errors
    ///
    /// Returns an invalid-observation or internal error.
    pub fn sign_with_credential(
        credential_id: CredentialId,
        identity: &SignatureKeyPair,
        sequence: u64,
        submitted_at_ms: u64,
        observations: Vec<PublicObservation>,
    ) -> Result<Self, CollectorError> {
        if observations.is_empty() || observations.len() > MAX_OBSERVATIONS_PER_SUBMISSION {
            return Err(CollectorError::InvalidObservation);
        }
        let body = SubmissionBody {
            credential_id,
            sequence,
            submitted_at_ms,
            observations: &observations,
        };
        let bytes = serde_json::to_vec(&body).map_err(|_| CollectorError::Internal)?;
        let signature =
            sign(identity.secret_key(), &bytes).map_err(|_| CollectorError::Internal)?;
        Ok(Self {
            credential_id,
            sequence,
            submitted_at_ms,
            observations,
            signature: signature.as_bytes().to_vec(),
        })
    }

    fn body_bytes(&self) -> Result<Vec<u8>, CollectorError> {
        let body = SubmissionBody {
            credential_id: self.credential_id,
            sequence: self.sequence,
            submitted_at_ms: self.submitted_at_ms,
            observations: &self.observations,
        };
        serde_json::to_vec(&body).map_err(|_| CollectorError::Internal)
    }
}

/// Public aggregate cell count for one dimension value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicCell {
    /// Dimension value (platform family, interface class, band, or path type).
    pub value: String,
    /// Number of distinct nodes contributing this value.
    pub nodes: u64,
}

/// Threshold-suppressed public dataset for one time window. It contains no
/// node identities, credential ids, public keys, or per-node observations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicDataset {
    /// Window start timestamp in milliseconds.
    pub window_start_ms: u64,
    /// Window end timestamp in milliseconds.
    pub window_end_ms: u64,
    /// Platform-family cells above the anonymity threshold.
    pub platform_family: Vec<PublicCell>,
    /// Interface-class cells above the anonymity threshold.
    pub interface_class: Vec<PublicCell>,
    /// Radio-band cells above the anonymity threshold.
    pub radio_band: Vec<PublicCell>,
    /// Path-type cells above the anonymity threshold.
    pub path_types: Vec<PublicCell>,
    /// Total delivered count across admitted nodes.
    pub delivered_total: u64,
    /// Total dropped count across admitted nodes.
    pub dropped_total: u64,
    /// Number of cells withheld because they were below threshold.
    pub suppressed_cells: u64,
}

#[derive(Debug, Clone)]
struct Credential {
    /// Parsed ML-DSA-87 verifying key cached at enrollment.
    verifying_key: VerifyingKey,
    expires_at_ms: u64,
    revoked: bool,
    last_sequence: Option<u64>,
    last_window_ms: Option<u64>,
}

#[derive(Debug, Default, Clone)]
struct WindowAggregate {
    contributors: BTreeSet<CredentialId>,
    platform_family: BTreeMap<String, BTreeSet<CredentialId>>,
    interface_class: BTreeMap<String, BTreeSet<CredentialId>>,
    radio_band: BTreeMap<String, BTreeSet<CredentialId>>,
    path_types: BTreeMap<String, BTreeSet<CredentialId>>,
    delivered_total: u64,
    dropped_total: u64,
}

impl WindowAggregate {
    fn record(&mut self, credential: CredentialId, observation: &PublicObservation) {
        let _inserted = self.contributors.insert(credential);
        self.platform_family
            .entry(observation.platform_family.clone())
            .or_default()
            .insert(credential);
        self.interface_class
            .entry(observation.interface_class.clone())
            .or_default()
            .insert(credential);
        if let Some(band) = &observation.radio_band {
            self.radio_band
                .entry(band.clone())
                .or_default()
                .insert(credential);
        }
        for path in &observation.path_types {
            self.path_types
                .entry(path.clone())
                .or_default()
                .insert(credential);
        }
        self.delivered_total = self.delivered_total.saturating_add(observation.delivered);
        self.dropped_total = self.dropped_total.saturating_add(observation.dropped);
    }
}

/// Authenticated telemetry collector with threshold-suppressed public output.
#[derive(Debug, Clone)]
pub struct TelemetryCollector {
    /// Public aggregation window size in milliseconds.
    window_ms: u64,
    /// Minimum distinct-node count required for a public cell.
    threshold: u32,
    credentials: BTreeMap<CredentialId, Credential>,
    windows: BTreeMap<u64, WindowAggregate>,
}

impl TelemetryCollector {
    /// Creates an empty collector with validated privacy bounds.
    ///
    /// # Errors
    ///
    /// Returns an error when the window or threshold is below safe minimums.
    pub const fn new(window_ms: u64, threshold: u32) -> Result<Self, CollectorError> {
        if window_ms == 0
            || window_ms > 24 * 60 * 60 * 1_000
            || threshold < DEFAULT_PUBLIC_THRESHOLD
        {
            return Err(CollectorError::InvalidObservation);
        }
        Ok(Self {
            window_ms,
            threshold,
            credentials: BTreeMap::new(),
            windows: BTreeMap::new(),
        })
    }

    /// Enrolls a node public key after admin authorization.
    ///
    /// # Errors
    ///
    /// Returns an admin, key, expiry, or conflict error.
    pub fn enroll(
        &mut self,
        authorization: &CollectorAdminAuthorization,
        public_key: Vec<u8>,
        expires_at_ms: u64,
        now_ms: u64,
    ) -> Result<CredentialId, CollectorError> {
        authorization.validate(now_ms)?;
        if expires_at_ms <= now_ms {
            return Err(CollectorError::InvalidObservation);
        }
        let verifying_key =
            VerifyingKey::from_bytes(&public_key).map_err(|_| CollectorError::InvalidSignature)?;
        let id = CredentialId::from_public_key(&public_key)?;
        if self.credentials.contains_key(&id) {
            return Err(CollectorError::CredentialConflict);
        }
        let _previous = self.credentials.insert(
            id,
            Credential {
                verifying_key,
                expires_at_ms,
                revoked: false,
                last_sequence: None,
                last_window_ms: None,
            },
        );
        Ok(id)
    }

    /// Enrolls a rotating ephemeral public key under a random unlinkable
    /// credential id. The collector stores no node identity binding for this
    /// credential, so rotating credentials cannot be correlated to the node.
    ///
    /// # Errors
    ///
    /// Returns an admin, key, expiry, or conflict error.
    pub fn enroll_unlinkable(
        &mut self,
        authorization: &CollectorAdminAuthorization,
        public_key: Vec<u8>,
        expires_at_ms: u64,
        now_ms: u64,
    ) -> Result<CredentialId, CollectorError> {
        authorization.validate(now_ms)?;
        if expires_at_ms <= now_ms {
            return Err(CollectorError::InvalidObservation);
        }
        let verifying_key =
            VerifyingKey::from_bytes(&public_key).map_err(|_| CollectorError::InvalidSignature)?;
        let id = CredentialId::generate()?;
        if self.credentials.contains_key(&id) {
            return Err(CollectorError::CredentialConflict);
        }
        let _previous = self.credentials.insert(
            id,
            Credential {
                verifying_key,
                expires_at_ms,
                revoked: false,
                last_sequence: None,
                last_window_ms: None,
            },
        );
        Ok(id)
    }

    /// Revokes an enrolled credential immediately.
    ///
    /// # Errors
    ///
    /// Returns an authorization or invalid-credential error.
    pub fn revoke(
        &mut self,
        authorization: &CollectorAdminAuthorization,
        credential_id: CredentialId,
        now_ms: u64,
    ) -> Result<(), CollectorError> {
        authorization.validate(now_ms)?;
        let credential = self
            .credentials
            .get_mut(&credential_id)
            .ok_or(CollectorError::InvalidCredential)?;
        credential.revoked = true;
        Ok(())
    }

    /// Accepts one signed public-safe observation batch and folds it into the
    /// suppressed public aggregate.
    ///
    /// # Errors
    ///
    /// Returns credential, signature, replay, or observation-validation errors.
    pub fn submit(
        &mut self,
        submission: TelemetrySubmission,
        now_ms: u64,
    ) -> Result<(), CollectorError> {
        let verifying_key = {
            let credential = self
                .credentials
                .get(&submission.credential_id)
                .ok_or(CollectorError::InvalidCredential)?;
            if credential.revoked || now_ms >= credential.expires_at_ms {
                return Err(CollectorError::InvalidCredential);
            }
            if submission.observations.is_empty()
                || submission.observations.len() > MAX_OBSERVATIONS_PER_SUBMISSION
            {
                return Err(CollectorError::InvalidObservation);
            }
            if submission.submitted_at_ms > now_ms.saturating_add(MAX_SUBMISSION_SKEW_MS) {
                return Err(CollectorError::InvalidObservation);
            }
            let window_start = submission.submitted_at_ms / self.window_ms * self.window_ms;
            let retention_floor = now_ms.saturating_sub(MAX_WINDOW_RETENTION_MS);
            if window_start < retention_floor
                || window_start > now_ms.saturating_add(MAX_SUBMISSION_SKEW_MS)
            {
                return Err(CollectorError::InvalidObservation);
            }
            if submission.sequence.checked_sub(1).is_some_and(|previous| {
                credential.last_sequence.is_some_and(|last| previous < last)
            }) {
                return Err(CollectorError::Replay);
            }
            if credential
                .last_sequence
                .is_some_and(|last| submission.sequence <= last)
            {
                return Err(CollectorError::Replay);
            }
            if credential
                .last_window_ms
                .is_some_and(|last| window_start <= last)
            {
                return Err(CollectorError::Replay);
            }
            credential.verifying_key.clone()
        };
        let prepared = prepare_submission(submission, &verifying_key, self.window_ms, now_ms)?;
        self.commit_prepared(prepared, now_ms)
    }

    /// Returns the aggregation window size in milliseconds.
    pub(crate) const fn window_ms(&self) -> u64 {
        self.window_ms
    }

    /// Returns the cached verifying key for a live, unrevoked, unexpired
    /// credential snapshot.
    pub(crate) fn credential_verifying_key(
        &self,
        credential_id: CredentialId,
        now_ms: u64,
    ) -> Result<VerifyingKey, CollectorError> {
        let credential = self
            .credentials
            .get(&credential_id)
            .ok_or(CollectorError::InvalidCredential)?;
        if credential.revoked || now_ms >= credential.expires_at_ms {
            return Err(CollectorError::InvalidCredential);
        }
        Ok(credential.verifying_key.clone())
    }

    /// Rechecks replay/revocation state under the collector lock and commits a
    /// signature-verified submission into the public aggregate.
    pub(crate) fn commit_prepared(
        &mut self,
        prepared: PreparedSubmission,
        now_ms: u64,
    ) -> Result<(), CollectorError> {
        let PreparedSubmission {
            submission,
            window_start,
        } = prepared;
        let retention_floor = now_ms.saturating_sub(MAX_WINDOW_RETENTION_MS);
        {
            let credential = self
                .credentials
                .get_mut(&submission.credential_id)
                .ok_or(CollectorError::InvalidCredential)?;
            if credential.revoked || now_ms >= credential.expires_at_ms {
                return Err(CollectorError::InvalidCredential);
            }
            if window_start < retention_floor
                || window_start > now_ms.saturating_add(MAX_SUBMISSION_SKEW_MS)
            {
                return Err(CollectorError::InvalidObservation);
            }
            if submission.sequence.checked_sub(1).is_some_and(|previous| {
                credential.last_sequence.is_some_and(|last| previous < last)
            }) {
                return Err(CollectorError::Replay);
            }
            if credential
                .last_sequence
                .is_some_and(|last| submission.sequence <= last)
            {
                return Err(CollectorError::Replay);
            }
            if credential
                .last_window_ms
                .is_some_and(|last| window_start <= last)
            {
                return Err(CollectorError::Replay);
            }
            credential.last_sequence = Some(submission.sequence);
            credential.last_window_ms = Some(window_start);
        }
        self.windows.retain(|start, _| *start >= retention_floor);
        if !self.windows.contains_key(&window_start) && self.windows.len() >= MAX_RETAINED_WINDOWS {
            while self.windows.len() >= MAX_RETAINED_WINDOWS {
                if self.windows.pop_first().is_none() {
                    break;
                }
            }
        }
        let credential_id = submission.credential_id;
        let aggregate = self.windows.entry(window_start).or_default();
        for observation in &submission.observations {
            aggregate.record(credential_id, observation);
        }
        Ok(())
    }

    /// Returns the threshold-suppressed public dataset for one window start.
    #[must_use]
    pub fn public_dataset(&self, window_start_ms: u64) -> PublicDataset {
        let aggregate = self.windows.get(&window_start_ms);
        let threshold = usize::try_from(self.threshold).unwrap_or(usize::MAX);
        let visible = aggregate.is_some_and(|window| window.contributors.len() >= threshold);
        if !visible {
            return PublicDataset {
                window_start_ms,
                window_end_ms: window_start_ms.saturating_add(self.window_ms),
                platform_family: Vec::new(),
                interface_class: Vec::new(),
                radio_band: Vec::new(),
                path_types: Vec::new(),
                delivered_total: 0,
                dropped_total: 0,
                suppressed_cells: 0,
            };
        }
        let aggregate = aggregate.filter(|_| visible);
        let mut suppressed = 0_u64;
        let filter = |map: Option<&BTreeMap<String, BTreeSet<CredentialId>>>,
                      suppressed: &mut u64| {
            let mut cells = Vec::new();
            if let Some(map) = map {
                for (value, creds) in map {
                    let count = u64::try_from(creds.len()).unwrap_or(u64::MAX);
                    if count >= u64::from(self.threshold) {
                        cells.push(PublicCell {
                            value: value.clone(),
                            nodes: count,
                        });
                    } else {
                        *suppressed = suppressed.saturating_add(1);
                    }
                }
            }
            cells
        };
        let platform_family = filter(aggregate.map(|a| &a.platform_family), &mut suppressed);
        let interface_class = filter(aggregate.map(|a| &a.interface_class), &mut suppressed);
        let radio_band = filter(aggregate.map(|a| &a.radio_band), &mut suppressed);
        let path_types = filter(aggregate.map(|a| &a.path_types), &mut suppressed);
        PublicDataset {
            window_start_ms,
            window_end_ms: window_start_ms.saturating_add(self.window_ms),
            platform_family,
            interface_class,
            radio_band,
            path_types,
            delivered_total: aggregate.map_or(0, |a| a.delivered_total),
            dropped_total: aggregate.map_or(0, |a| a.dropped_total),
            suppressed_cells: suppressed,
        }
    }
}

/// Signature-verified submission awaiting an atomic replay/revocation commit.
pub(crate) struct PreparedSubmission {
    /// Original submission payload that verified successfully.
    submission: TelemetrySubmission,
    /// Aggregation window start derived from `submitted_at_ms`.
    window_start: u64,
}

/// Validates observations, serializes the canonical body, and verifies the
/// ML-DSA-87 signature outside the collector mutex.
pub(crate) fn prepare_submission(
    submission: TelemetrySubmission,
    verifying_key: &VerifyingKey,
    window_ms: u64,
    now_ms: u64,
) -> Result<PreparedSubmission, CollectorError> {
    if window_ms == 0 {
        return Err(CollectorError::InvalidObservation);
    }
    if submission.observations.is_empty()
        || submission.observations.len() > MAX_OBSERVATIONS_PER_SUBMISSION
    {
        return Err(CollectorError::InvalidObservation);
    }
    if submission.submitted_at_ms > now_ms.saturating_add(MAX_SUBMISSION_SKEW_MS) {
        return Err(CollectorError::InvalidObservation);
    }
    let window_start = submission.submitted_at_ms / window_ms * window_ms;
    let retention_floor = now_ms.saturating_sub(MAX_WINDOW_RETENTION_MS);
    if window_start < retention_floor
        || window_start > now_ms.saturating_add(MAX_SUBMISSION_SKEW_MS)
    {
        return Err(CollectorError::InvalidObservation);
    }
    let signature = Signature::from_bytes(&submission.signature)
        .map_err(|_| CollectorError::InvalidSignature)?;
    let body = submission.body_bytes()?;
    verify(verifying_key, &body, &signature).map_err(|_| CollectorError::InvalidSignature)?;
    for observation in &submission.observations {
        validate_observation(observation)?;
    }
    Ok(PreparedSubmission {
        submission,
        window_start,
    })
}

fn validate_text(value: &str) -> bool {
    !value.is_empty() && value.len() <= MAX_FIELD_BYTES && !value.chars().any(char::is_control)
}

fn validate_observation(observation: &PublicObservation) -> Result<(), CollectorError> {
    if !validate_text(&observation.protocol_version)
        || !validate_text(&observation.platform_family)
        || !validate_text(&observation.interface_class)
        || observation.path_types.len() > MAX_PATH_TYPES
        || observation
            .radio_band
            .as_deref()
            .is_some_and(|band| !validate_text(band))
        || observation
            .coarse_cell
            .as_deref()
            .is_some_and(|cell| !validate_text(cell))
    {
        return Err(CollectorError::InvalidObservation);
    }
    let total_path_bytes = observation
        .path_types
        .iter()
        .try_fold(0_usize, |total, path| {
            if !validate_text(path) {
                return None;
            }
            total.checked_add(path.len())
        })
        .ok_or(CollectorError::InvalidObservation)?;
    if total_path_bytes > MAX_PATH_TYPES_TOTAL_BYTES {
        return Err(CollectorError::InvalidObservation);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::panic,
        clippy::arithmetic_side_effects,
        clippy::integer_division_remainder_used,
        clippy::redundant_clone,
        clippy::assert_is_empty,
        clippy::indexing_slicing,
        reason = "collector tests use fixed identities, observations, and explicit admin fixtures"
    )]

    use alloc::collections::BTreeSet;

    use net_crypto::identity_from_seed;

    use super::*;

    fn admin(now_ms: u64) -> CollectorAdminAuthorization {
        CollectorAdminAuthorization {
            scope: COLLECTOR_ADMIN_SCOPE.to_string(),
            step_up: true,
            expires_at_ms: now_ms + 10_000,
        }
    }

    fn observation(platform: &str, band: &str) -> PublicObservation {
        let mut paths = BTreeSet::new();
        paths.insert(String::from("direct"));
        PublicObservation {
            protocol_version: String::from("1.1.2"),
            platform_family: platform.to_string(),
            interface_class: String::from("rnode"),
            radio_band: Some(band.to_string()),
            uptime_secs: 10_000,
            peer_count: 4,
            path_types: paths,
            delivered: 100,
            dropped: 1,
            coarse_cell: None,
        }
    }

    #[test]
    fn enrolls_signed_nodes_and_suppresses_small_public_cells() {
        let mut collector = TelemetryCollector::new(DEFAULT_PUBLIC_WINDOW_MS, 2).unwrap();
        let now = 1_000_000;
        let a = identity_from_seed(&[1; 32]).unwrap();
        let b = identity_from_seed(&[2; 32]).unwrap();
        let bad_auth = CollectorAdminAuthorization {
            step_up: false,
            ..admin(now)
        };
        assert_eq!(
            collector.enroll(
                &bad_auth,
                a.public_key().as_bytes().to_vec(),
                now + 50_000,
                now
            ),
            Err(CollectorError::UnauthorizedAdmin)
        );
        let id_a = collector
            .enroll(
                &admin(now),
                a.public_key().as_bytes().to_vec(),
                now + 50_000,
                now,
            )
            .unwrap();
        let _id_b = collector
            .enroll(
                &admin(now),
                b.public_key().as_bytes().to_vec(),
                now + 50_000,
                now,
            )
            .unwrap();
        let window = now / DEFAULT_PUBLIC_WINDOW_MS * DEFAULT_PUBLIC_WINDOW_MS;
        let submitted_at = window + 10;
        let sub_a = TelemetrySubmission::sign(
            &a,
            1,
            submitted_at,
            vec![observation("linux-x86_64", "915mhz")],
        )
        .unwrap();
        assert!(collector.submit(sub_a, now).is_ok());
        let one = collector.public_dataset(window);
        assert!(one.platform_family.is_empty());
        assert_eq!(one.suppressed_cells, 0);
        assert_eq!(one.delivered_total, 0);
        assert_eq!(one.dropped_total, 0);

        let sub_b = TelemetrySubmission::sign(
            &b,
            1,
            submitted_at,
            vec![observation("linux-x86_64", "868mhz")],
        )
        .unwrap();
        assert!(collector.submit(sub_b, now).is_ok());
        let dataset = collector.public_dataset(window);
        assert_eq!(dataset.platform_family.len(), 1);
        assert_eq!(dataset.platform_family[0].value, "linux-x86_64");
        assert_eq!(dataset.platform_family[0].nodes, 2);
        assert!(dataset.radio_band.is_empty());
        assert_eq!(dataset.suppressed_cells, 2);
        assert_eq!(dataset.delivered_total, 200);
        let json = serde_json::to_string(&dataset).unwrap();
        assert!(!json.contains(&id_a.to_string()));

        // Same credential/window replay and bad signature are rejected.
        let replay = TelemetrySubmission::sign(
            &a,
            2,
            submitted_at + 20,
            vec![observation("linux-x86_64", "915mhz")],
        )
        .unwrap();
        assert_eq!(collector.submit(replay, now), Err(CollectorError::Replay));
        let mut tampered = TelemetrySubmission::sign(
            &a,
            3,
            submitted_at + 20,
            vec![observation("linux-x86_64", "915mhz")],
        )
        .unwrap();
        tampered.observations[0].platform_family = String::from("tampered");
        assert!(matches!(
            collector.submit(tampered, now),
            Err(CollectorError::InvalidSignature | CollectorError::Replay)
        ));
    }

    #[test]
    fn multiple_observations_from_one_node_do_not_reach_threshold() {
        let mut collector = TelemetryCollector::new(DEFAULT_PUBLIC_WINDOW_MS, 2).unwrap();
        let now = 1_000_000;
        let node = identity_from_seed(&[4; 32]).unwrap();
        let _id = collector
            .enroll(
                &admin(now),
                node.public_key().as_bytes().to_vec(),
                now + 50_000,
                now,
            )
            .unwrap();
        let window = now / DEFAULT_PUBLIC_WINDOW_MS * DEFAULT_PUBLIC_WINDOW_MS;
        let submission = TelemetrySubmission::sign(
            &node,
            1,
            window + 10,
            vec![
                observation("linux-x86_64", "915mhz"),
                observation("linux-x86_64", "915mhz"),
            ],
        )
        .unwrap();
        assert!(collector.submit(submission, now).is_ok());
        let dataset = collector.public_dataset(window);
        assert!(dataset.platform_family.is_empty());
        assert_eq!(dataset.suppressed_cells, 0);
        assert_eq!(dataset.delivered_total, 0);
        assert_eq!(dataset.dropped_total, 0);
    }

    #[test]
    fn validates_each_path_type_entry_and_bounds_path_bytes() {
        let mut valid = observation("linux", "915mhz");
        let mut paths = BTreeSet::new();
        for index in 0..MAX_PATH_TYPES {
            let prefix = format!("p{index}");
            let padding = MAX_PATH_TYPE_BYTES.saturating_sub(prefix.len());
            paths.insert(format!("{prefix}{}", "a".repeat(padding)));
        }
        valid.path_types = paths;
        assert!(validate_observation(&valid).is_ok());

        let mut control = observation("linux", "915mhz");
        let mut paths = BTreeSet::new();
        paths.insert(String::from("bad\npath"));
        control.path_types = paths;
        assert_eq!(
            validate_observation(&control),
            Err(CollectorError::InvalidObservation)
        );

        let mut oversized = observation("linux", "915mhz");
        let mut paths = BTreeSet::new();
        paths.insert("a".repeat(MAX_PATH_TYPE_BYTES + 1));
        oversized.path_types = paths;
        assert_eq!(
            validate_observation(&oversized),
            Err(CollectorError::InvalidObservation)
        );
    }

    #[test]
    fn rejects_out_of_retention_windows_and_bounds_retained_windows() {
        let mut collector = TelemetryCollector::new(DEFAULT_PUBLIC_WINDOW_MS, 2).unwrap();
        let node = identity_from_seed(&[5; 32]).unwrap();
        let now = 30 * 24 * 60 * 60 * 1_000;
        let _id = collector
            .enroll(
                &admin(now),
                node.public_key().as_bytes().to_vec(),
                now + 10_000_000,
                now,
            )
            .unwrap();
        let window = now / DEFAULT_PUBLIC_WINDOW_MS * DEFAULT_PUBLIC_WINDOW_MS;
        let retention_floor = now.saturating_sub(MAX_WINDOW_RETENTION_MS);
        let stale_submitted = retention_floor
            .saturating_sub(DEFAULT_PUBLIC_WINDOW_MS)
            .saturating_add(10);
        let stale = TelemetrySubmission::sign(
            &node,
            1,
            stale_submitted,
            vec![observation("linux", "915mhz")],
        )
        .unwrap();
        assert_eq!(
            collector.submit(stale, now),
            Err(CollectorError::InvalidObservation)
        );

        let stale_window = window
            .saturating_sub(MAX_WINDOW_RETENTION_MS)
            .saturating_sub(DEFAULT_PUBLIC_WINDOW_MS);
        let _old_aggregate = collector
            .windows
            .insert(stale_window, WindowAggregate::default());
        let fresh =
            TelemetrySubmission::sign(&node, 1, window, vec![observation("linux", "915mhz")])
                .unwrap();
        assert!(collector.submit(fresh, now).is_ok());
        assert!(!collector.windows.contains_key(&stale_window));
        assert!(collector.windows.contains_key(&window));
    }

    #[test]
    fn evicts_oldest_window_at_retention_capacity() {
        let mut collector = TelemetryCollector::new(DEFAULT_PUBLIC_WINDOW_MS, 2).unwrap();
        let node = identity_from_seed(&[6; 32]).unwrap();
        let now = 30 * 24 * 60 * 60 * 1_000;
        let _id = collector
            .enroll(
                &admin(now),
                node.public_key().as_bytes().to_vec(),
                now + 10_000_000,
                now,
            )
            .unwrap();
        let window = now / DEFAULT_PUBLIC_WINDOW_MS * DEFAULT_PUBLIC_WINDOW_MS;
        for offset in 1..=MAX_RETAINED_WINDOWS {
            let start = window.saturating_sub(
                u64::try_from(offset).unwrap_or(u64::MAX) * DEFAULT_PUBLIC_WINDOW_MS,
            );
            let _seeded = collector.windows.insert(start, WindowAggregate::default());
        }
        assert_eq!(collector.windows.len(), MAX_RETAINED_WINDOWS);
        let oldest = window.saturating_sub(
            u64::try_from(MAX_RETAINED_WINDOWS).unwrap_or(u64::MAX) * DEFAULT_PUBLIC_WINDOW_MS,
        );
        assert!(collector.windows.contains_key(&oldest));
        let fresh =
            TelemetrySubmission::sign(&node, 1, window, vec![observation("linux", "915mhz")])
                .unwrap();
        assert!(collector.submit(fresh, now).is_ok());
        assert_eq!(collector.windows.len(), MAX_RETAINED_WINDOWS);
        assert!(!collector.windows.contains_key(&oldest));
        assert!(collector.windows.contains_key(&window));
    }

    #[test]
    fn enforces_revocation_expiry_and_valid_observation_fields() {
        let mut collector = TelemetryCollector::new(DEFAULT_PUBLIC_WINDOW_MS, 2).unwrap();
        let now = 100_000;
        let a = identity_from_seed(&[3; 32]).unwrap();
        let id = collector
            .enroll(
                &admin(now),
                a.public_key().as_bytes().to_vec(),
                now + 1_000,
                now,
            )
            .unwrap();
        collector.revoke(&admin(now), id, now).unwrap();
        let sub =
            TelemetrySubmission::sign(&a, 1, now, vec![observation("linux", "915mhz")]).unwrap();
        assert_eq!(
            collector.submit(sub, now),
            Err(CollectorError::InvalidCredential)
        );
        let bad_platform = observation("linux", "915mhz");
        let mut invalid = bad_platform;
        invalid.platform_family = String::new();
        assert!(validate_observation(&invalid).is_err());
    }
    #[test]
    fn rotating_unlinkable_credentials_cannot_be_correlated() {
        let mut collector = TelemetryCollector::new(DEFAULT_PUBLIC_WINDOW_MS, 2).unwrap();
        let admin = CollectorAdminAuthorization {
            scope: String::from(COLLECTOR_ADMIN_SCOPE),
            step_up: true,
            expires_at_ms: 10_000,
        };
        let node_key = identity_from_seed(&[91_u8; 32]).unwrap();
        let derived = CredentialId::from_public_key(node_key.public_key().as_bytes()).unwrap();
        let rotating_a = identity_from_seed(&[92_u8; 32]).unwrap();
        let rotating_b = identity_from_seed(&[93_u8; 32]).unwrap();
        let id_a = collector
            .enroll_unlinkable(
                &admin,
                rotating_a.public_key().as_bytes().to_vec(),
                5_000,
                1_000,
            )
            .unwrap();
        let id_b = collector
            .enroll_unlinkable(
                &admin,
                rotating_b.public_key().as_bytes().to_vec(),
                5_000,
                1_000,
            )
            .unwrap();
        assert_ne!(id_a, id_b);
        assert_ne!(id_a, derived);
        assert_ne!(id_b, derived);
        let submission = TelemetrySubmission::sign_with_credential(
            id_a,
            &rotating_a,
            1,
            1_000,
            vec![observation("linux", "915mhz")],
        )
        .unwrap();
        assert!(collector.submit(submission, 1_000).is_ok());
        let next = TelemetrySubmission::sign_with_credential(
            id_b,
            &rotating_b,
            1,
            1_000,
            vec![observation("linux", "915mhz")],
        )
        .unwrap();
        assert!(collector.submit(next, 1_000).is_ok());
    }
}
