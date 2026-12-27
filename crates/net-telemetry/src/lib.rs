// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-telemetry`: typed telemetry fields, owner-scoped consent, and a fixed
//! public-safe projection.
//!
//! Telemetry egress is off by default. Enabling private export or public
//! publication requires an unexpired owner capability with step-up
//! authentication. Public output is rebuilt from an explicit public-safe
//! observation type; private identifiers, per-peer data, precise location, and
//! content have no field in the public projection at all.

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
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    reason = "telemetry types mirror a fixed privacy schema; bucket arithmetic is bounded by validated sizes"
)]

extern crate alloc;

use alloc::collections::{BTreeSet, VecDeque};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;

use net_crypto::hash::sha384;
use serde::{Deserialize, Serialize};

/// Owner capability scope required to change telemetry consent.
pub const OWNER_TELEMETRY_SCOPE: &str = "telemetry:owner";
/// Minimum public time-bucket granularity (15 minutes).
pub const MIN_PUBLIC_BUCKET_MS: u64 = 15 * 60 * 1_000;
/// Maximum accepted public bucket granularity (24 hours).
pub const MAX_PUBLIC_BUCKET_MS: u64 = 24 * 60 * 60 * 1_000;
/// Domain separator for public projection digests.
const PROJECTION_DOMAIN: &[u8] = b"quantlinks.telemetry.public.v1";

/// Telemetry privacy class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PrivacyClass {
    /// Safe in the fixed public projection.
    PublicSafe,
    /// Usable only in aggregate/operator exports, never public raw rows.
    AggregateOnly,
    /// Never leaves the node through telemetry export.
    PrivateNever,
}

/// Stable telemetry field identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TelemetryField {
    /// Protocol/software version.
    ProtocolVersion,
    /// Platform family.
    PlatformFamily,
    /// Interface class.
    InterfaceClass,
    /// Radio band.
    RadioBand,
    /// Bucketed uptime.
    UptimeBucket,
    /// Bucketed peer count.
    PeerCountBucket,
    /// Enabled path classes.
    PathTypes,
    /// Delivered counters.
    DeliveredCount,
    /// Dropped counters.
    DroppedCount,
    /// Optional coarse public cell.
    CoarseCell,
    /// Node identity.
    NodeId,
    /// Peer identities.
    PeerIds,
    /// Precise location.
    PreciseLocation,
    /// Message or file content.
    MessageContent,
    /// Free-form logs.
    Logs,
}

impl TelemetryField {
    /// Returns the privacy class for this field.
    #[must_use]
    pub const fn privacy(self) -> PrivacyClass {
        match self {
            Self::ProtocolVersion
            | Self::PlatformFamily
            | Self::InterfaceClass
            | Self::RadioBand
            | Self::UptimeBucket
            | Self::PeerCountBucket
            | Self::PathTypes
            | Self::DeliveredCount
            | Self::DroppedCount
            | Self::CoarseCell => PrivacyClass::PublicSafe,
            Self::NodeId
            | Self::PeerIds
            | Self::PreciseLocation
            | Self::MessageContent
            | Self::Logs => PrivacyClass::PrivateNever,
        }
    }

    /// Returns whether the field is safe in public datasets.
    #[must_use]
    pub const fn is_public_safe(self) -> bool {
        matches!(self.privacy(), PrivacyClass::PublicSafe)
    }
}

/// Owner authorization used to change telemetry consent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerAuthorization {
    /// Capability scope string; must equal [`OWNER_TELEMETRY_SCOPE`].
    pub scope: String,
    /// Whether the owner re-authenticated for this grant.
    pub step_up: bool,
    /// Expiry timestamp in milliseconds.
    pub expires_at_ms: u64,
}

impl OwnerAuthorization {
    /// Validates the owner capability at `now_ms`.
    ///
    /// # Errors
    ///
    /// Returns an authorization error when scope, step-up, or expiry fails.
    pub fn validate(&self, now_ms: u64) -> Result<(), TelemetryError> {
        if self.scope != OWNER_TELEMETRY_SCOPE {
            return Err(TelemetryError::Unauthorized);
        }
        if !self.step_up || self.expires_at_ms <= now_ms {
            return Err(TelemetryError::Unauthorized);
        }
        Ok(())
    }
}

/// Explicit telemetry egress scope.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TelemetryScope {
    /// Enable private/operator export.
    pub private_export: bool,
    /// Enable public dataset publication.
    pub public_publish: bool,
    /// Explicitly selected public-safe fields.
    pub public_fields: BTreeSet<TelemetryField>,
}

impl TelemetryScope {
    /// Returns whether this scope enables any egress.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        !self.private_export && !self.public_publish && self.public_fields.is_empty()
    }

    /// Validates that public fields are all public-safe.
    ///
    /// # Errors
    ///
    /// Returns a privacy error when a non-public field is selected.
    pub fn validate(&self) -> Result<(), TelemetryError> {
        for field in &self.public_fields {
            if !field.is_public_safe() {
                return Err(TelemetryError::ForbiddenField);
            }
        }
        if self.public_publish && self.public_fields.is_empty() {
            return Err(TelemetryError::EmptyPublicScope);
        }
        Ok(())
    }
}

/// Active telemetry consent state, disabled by default.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TelemetryConsent {
    scope: Option<TelemetryScope>,
    granted_at_ms: u64,
    expires_at_ms: u64,
    scope_digest: Option<[u8; 48]>,
}

impl TelemetryConsent {
    /// Creates disabled consent.
    #[must_use]
    pub const fn disabled() -> Self {
        Self {
            scope: None,
            granted_at_ms: 0,
            expires_at_ms: 0,
            scope_digest: None,
        }
    }

    /// Grants consent for a validated scope after owner authorization.
    ///
    /// # Errors
    ///
    /// Returns an authorization, privacy, or scope error.
    pub fn grant(
        scope: TelemetryScope,
        authorization: &OwnerAuthorization,
        now_ms: u64,
        expires_at_ms: u64,
    ) -> Result<Self, TelemetryError> {
        authorization.validate(now_ms)?;
        if scope.is_empty() {
            return Err(TelemetryError::EmptyScope);
        }
        scope.validate()?;
        if expires_at_ms <= now_ms {
            return Err(TelemetryError::InvalidExpiry);
        }
        let digest = scope_digest(&scope)?;
        Ok(Self {
            scope: Some(scope),
            granted_at_ms: now_ms,
            expires_at_ms,
            scope_digest: Some(digest),
        })
    }

    /// Restores a previously persisted consent grant after validating its
    /// scope, expiry, and pinned digest.
    ///
    /// # Errors
    ///
    /// Returns a privacy, expiry, or scope-change error for inconsistent data.
    pub fn restore(
        scope: TelemetryScope,
        granted_at_ms: u64,
        expires_at_ms: u64,
        digest: [u8; 48],
    ) -> Result<Self, TelemetryError> {
        if scope.is_empty() {
            return Err(TelemetryError::EmptyScope);
        }
        scope.validate()?;
        if expires_at_ms <= granted_at_ms {
            return Err(TelemetryError::InvalidExpiry);
        }
        if scope_digest(&scope)? != digest {
            return Err(TelemetryError::ScopeChanged);
        }
        Ok(Self {
            scope: Some(scope),
            granted_at_ms,
            expires_at_ms,
            scope_digest: Some(digest),
        })
    }

    /// Returns whether consent is active at `now_ms`.
    #[must_use]
    pub const fn is_active(&self, now_ms: u64) -> bool {
        self.scope.is_some() && now_ms >= self.granted_at_ms && now_ms < self.expires_at_ms
    }

    /// Returns the active scope.
    #[must_use]
    pub const fn scope(&self) -> Option<&TelemetryScope> {
        self.scope.as_ref()
    }

    /// Returns the scope digest pinned at grant time.
    #[must_use]
    pub const fn scope_digest(&self) -> Option<&[u8; 48]> {
        self.scope_digest.as_ref()
    }

    /// Revokes consent immediately.
    pub fn revoke(&mut self) {
        *self = Self::disabled();
    }

    /// Requires active consent with a matching scope and fresh digest.
    ///
    /// # Errors
    ///
    /// Returns unauthorized, expired, or scope-change errors.
    pub fn require(&self, scope: &TelemetryScope, now_ms: u64) -> Result<(), TelemetryError> {
        if !self.is_active(now_ms) {
            return Err(TelemetryError::Unauthorized);
        }
        let Some(granted) = self.scope.as_ref() else {
            return Err(TelemetryError::Unauthorized);
        };
        if granted != scope || self.scope_digest != Some(scope_digest(scope)?) {
            return Err(TelemetryError::ScopeChanged);
        }
        Ok(())
    }
}

/// Public-safe fields available for projection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicObservation {
    /// Software protocol version.
    pub protocol_version: String,
    /// Platform family, for example `linux-x86_64`.
    pub platform_family: String,
    /// Interface class, for example `rnode`.
    pub interface_class: String,
    /// Optional radio band label.
    pub radio_band: Option<String>,
    /// Uptime in seconds before bucketing.
    pub uptime_secs: u64,
    /// Peer count before bucketing.
    pub peer_count: u32,
    /// Enabled path classes (for example `direct`, `relay`).
    pub path_types: BTreeSet<String>,
    /// Delivered counter.
    pub delivered: u64,
    /// Dropped counter.
    pub dropped: u64,
    /// Optional coarse geographic cell explicitly selected by the owner.
    pub coarse_cell: Option<String>,
}

/// Fixed public-safe projection. It intentionally has no identity, peer,
/// precise-location, content, or log fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicTelemetrySnapshot {
    /// Coarsened window start in milliseconds.
    pub window_start_ms: u64,
    /// Coarsened window end in milliseconds.
    pub window_end_ms: u64,
    /// Software protocol version, when selected.
    pub protocol_version: Option<String>,
    /// Platform family, when selected.
    pub platform_family: Option<String>,
    /// Interface class, when selected.
    pub interface_class: Option<String>,
    /// Radio band, when selected.
    pub radio_band: Option<String>,
    /// Bucketed uptime label, when selected.
    pub uptime_bucket: Option<String>,
    /// Bucketed peer count label, when selected.
    pub peer_count_bucket: Option<String>,
    /// Enabled path classes, when selected.
    pub path_types: Vec<String>,
    /// Delivered counter, when selected.
    pub delivered: Option<u64>,
    /// Dropped counter, when selected.
    pub dropped: Option<u64>,
    /// Optional coarse cell, when selected.
    pub coarse_cell: Option<String>,
}

impl PublicTelemetrySnapshot {
    /// Encodes the projection deterministically for preview/signing.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(PROJECTION_DOMAIN);
        out.extend_from_slice(&self.window_start_ms.to_be_bytes());
        out.extend_from_slice(&self.window_end_ms.to_be_bytes());
        encode_optional(&mut out, self.protocol_version.as_deref());
        encode_optional(&mut out, self.platform_family.as_deref());
        encode_optional(&mut out, self.interface_class.as_deref());
        encode_optional(&mut out, self.radio_band.as_deref());
        encode_optional(&mut out, self.uptime_bucket.as_deref());
        encode_optional(&mut out, self.peer_count_bucket.as_deref());
        let count = u32::try_from(self.path_types.len()).unwrap_or(u32::MAX);
        out.extend_from_slice(&count.to_be_bytes());
        for path in &self.path_types {
            encode_optional(&mut out, Some(path.as_str()));
        }
        match self.delivered {
            Some(value) => {
                out.push(1);
                out.extend_from_slice(&value.to_be_bytes());
            }
            None => out.push(0),
        }
        match self.dropped {
            Some(value) => {
                out.push(1);
                out.extend_from_slice(&value.to_be_bytes());
            }
            None => out.push(0),
        }
        encode_optional(&mut out, self.coarse_cell.as_deref());
        out
    }

    /// Returns the SHA-384 digest of the deterministic projection.
    ///
    /// # Errors
    ///
    /// Returns a crypto error if hashing fails.
    pub fn digest(&self) -> Result<[u8; 48], TelemetryError> {
        sha384(&self.encode()).map_err(|_| TelemetryError::Crypto)
    }
}

/// Projects a public-safe observation under active consent.
///
/// The window is aligned to at least [`MIN_PUBLIC_BUCKET_MS`], peer counts are
/// bucketed, optional values are included only when their field was selected,
/// and no private field is ever copied.
///
/// # Errors
///
/// Returns a consent or bucket error when publication is not authorized or the
/// bucket size is invalid.
pub fn project_public(
    observation: &PublicObservation,
    consent: &TelemetryConsent,
    scope: &TelemetryScope,
    now_ms: u64,
    window_ms: u64,
    bucket_ms: u64,
) -> Result<PublicTelemetrySnapshot, TelemetryError> {
    if !(MIN_PUBLIC_BUCKET_MS..=MAX_PUBLIC_BUCKET_MS).contains(&bucket_ms) {
        return Err(TelemetryError::InvalidBucket);
    }
    consent.require(scope, now_ms)?;
    if !scope.public_publish {
        return Err(TelemetryError::Unauthorized);
    }
    let include = |field: TelemetryField| scope.public_fields.contains(&field);
    let bucket_start = window_ms / bucket_ms * bucket_ms;
    let bucket_end = bucket_start.saturating_add(bucket_ms);
    let mut path_types: Vec<String> = observation
        .path_types
        .iter()
        .filter(|path| sanitize_public_text(path).is_some())
        .cloned()
        .collect();
    path_types.sort();
    Ok(PublicTelemetrySnapshot {
        window_start_ms: bucket_start,
        window_end_ms: bucket_end,
        protocol_version: include(TelemetryField::ProtocolVersion)
            .then(|| sanitize_public_text(&observation.protocol_version))
            .flatten(),
        platform_family: include(TelemetryField::PlatformFamily)
            .then(|| sanitize_public_text(&observation.platform_family))
            .flatten(),
        interface_class: include(TelemetryField::InterfaceClass)
            .then(|| sanitize_public_text(&observation.interface_class))
            .flatten(),
        radio_band: include(TelemetryField::RadioBand)
            .then(|| {
                observation
                    .radio_band
                    .as_deref()
                    .and_then(sanitize_public_text)
            })
            .flatten(),
        uptime_bucket: include(TelemetryField::UptimeBucket)
            .then(|| bucket_uptime(observation.uptime_secs)),
        peer_count_bucket: include(TelemetryField::PeerCountBucket)
            .then(|| bucket_peers(observation.peer_count)),
        path_types: if include(TelemetryField::PathTypes) {
            path_types
        } else {
            Vec::new()
        },
        delivered: include(TelemetryField::DeliveredCount).then_some(observation.delivered),
        dropped: include(TelemetryField::DroppedCount).then_some(observation.dropped),
        coarse_cell: include(TelemetryField::CoarseCell)
            .then(|| {
                observation
                    .coarse_cell
                    .as_deref()
                    .and_then(sanitize_public_text)
            })
            .flatten(),
    })
}

/// One queued signed telemetry export batch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelemetryExportBatch {
    /// Monotonic batch sequence.
    pub sequence: u64,
    /// Batch timestamp in milliseconds.
    pub submitted_at_ms: u64,
    /// Encoded public-safe payload bytes.
    pub payload: Vec<u8>,
    /// SHA-384 digest of the payload.
    pub digest: [u8; 48],
}

/// Bounded telemetry export queue with immediate purge-on-revoke semantics.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TelemetryExportQueue {
    max_batches: usize,
    max_bytes: usize,
    batches: VecDeque<TelemetryExportBatch>,
    queued_bytes: usize,
    dropped: u64,
}

impl TelemetryExportQueue {
    /// Creates a bounded queue with explicit batch and byte limits.
    #[must_use]
    pub const fn new(max_batches: usize, max_bytes: usize) -> Self {
        Self {
            max_batches,
            max_bytes,
            batches: VecDeque::new(),
            queued_bytes: 0,
            dropped: 0,
        }
    }

    /// Enqueues a batch, dropping the oldest queued batch when the queue is at
    /// capacity or over its byte budget. Returns `true` when an older batch was
    /// dropped under backpressure.
    pub fn enqueue(&mut self, batch: TelemetryExportBatch) -> bool {
        let mut dropped_any = false;
        if batch.payload.len() > self.max_bytes || self.max_batches == 0 {
            self.dropped = self.dropped.saturating_add(1);
            return true;
        }
        while self.batches.len() >= self.max_batches
            || self.queued_bytes.saturating_add(batch.payload.len()) > self.max_bytes
        {
            let Some(oldest) = self.batches.pop_front() else {
                break;
            };
            self.queued_bytes = self.queued_bytes.saturating_sub(oldest.payload.len());
            self.dropped = self.dropped.saturating_add(1);
            dropped_any = true;
        }
        self.queued_bytes = self.queued_bytes.saturating_add(batch.payload.len());
        self.batches.push_back(batch);
        dropped_any
    }

    /// Drains all queued batches in sequence order.
    pub fn drain(&mut self) -> Vec<TelemetryExportBatch> {
        self.queued_bytes = 0;
        self.batches.drain(..).collect()
    }

    /// Immediately purges all queued batches on consent revoke.
    pub fn purge(&mut self) {
        self.queued_bytes = 0;
        self.batches.clear();
    }

    /// Returns queued batch count.
    #[must_use]
    pub fn len(&self) -> usize {
        self.batches.len()
    }

    /// Returns whether the queue is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.batches.is_empty()
    }

    /// Returns queued payload bytes.
    #[must_use]
    pub const fn queued_bytes(&self) -> usize {
        self.queued_bytes
    }

    /// Returns batches dropped because of capacity/backpressure.
    #[must_use]
    pub const fn dropped(&self) -> u64 {
        self.dropped
    }
}

/// Telemetry consent or projection error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TelemetryError {
    /// Capability scope, step-up, expiry, or active consent failed.
    Unauthorized,
    /// Consent scope changed after it was granted.
    ScopeChanged,
    /// Scope selected no telemetry egress.
    EmptyScope,
    /// Public publication selected no public-safe fields.
    EmptyPublicScope,
    /// A non-public field was selected for public output.
    ForbiddenField,
    /// Consent expiry was not in the future.
    InvalidExpiry,
    /// Public window bucket size was outside the allowed range.
    InvalidBucket,
    /// Cryptographic digest failed.
    Crypto,
}

impl fmt::Display for TelemetryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unauthorized => write!(formatter, "telemetry is not authorized"),
            Self::ScopeChanged => write!(formatter, "telemetry scope changed after consent"),
            Self::EmptyScope => write!(formatter, "telemetry scope is empty"),
            Self::EmptyPublicScope => write!(formatter, "public telemetry selects no fields"),
            Self::ForbiddenField => write!(formatter, "telemetry field is not public-safe"),
            Self::InvalidExpiry => write!(formatter, "telemetry expiry must be in the future"),
            Self::InvalidBucket => write!(formatter, "invalid public telemetry bucket"),
            Self::Crypto => write!(formatter, "telemetry digest failed"),
        }
    }
}

impl core::error::Error for TelemetryError {}

fn scope_digest(scope: &TelemetryScope) -> Result<[u8; 48], TelemetryError> {
    let mut input = Vec::new();
    input.extend_from_slice(PROJECTION_DOMAIN);
    input.push(u8::from(scope.private_export));
    input.push(u8::from(scope.public_publish));
    for field in &scope.public_fields {
        input.extend_from_slice(format!("{field:?}").as_bytes());
        input.push(0);
    }
    sha384(&input).map_err(|_| TelemetryError::Crypto)
}

fn sanitize_public_text(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.len() > 64 || trimmed.chars().any(char::is_control) {
        return None;
    }
    Some(trimmed.to_string())
}

fn bucket_uptime(uptime_secs: u64) -> String {
    let hours = uptime_secs / 3_600;
    match hours {
        0 => String::from("lt1h"),
        1..=6 => String::from("1_6h"),
        7..=24 => String::from("7_24h"),
        25..=168 => String::from("1_7d"),
        _ => String::from("gt7d"),
    }
}

fn bucket_peers(peer_count: u32) -> String {
    match peer_count {
        0 => String::from("0"),
        1..=4 => String::from("1_4"),
        5..=16 => String::from("5_16"),
        17..=64 => String::from("17_64"),
        _ => String::from("65_plus"),
    }
}

fn encode_optional(out: &mut Vec<u8>, value: Option<&str>) {
    match value {
        Some(text) => {
            out.push(1);
            let length = u32::try_from(text.len()).unwrap_or(u32::MAX);
            out.extend_from_slice(&length.to_be_bytes());
            out.extend_from_slice(text.as_bytes());
        }
        None => out.push(0),
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::shadow_unrelated,
        clippy::redundant_clone,
        clippy::arithmetic_side_effects,
        reason = "telemetry tests use fixed observations and explicit consent fixtures"
    )]

    use super::*;

    fn auth(now_ms: u64) -> OwnerAuthorization {
        OwnerAuthorization {
            scope: OWNER_TELEMETRY_SCOPE.to_string(),
            step_up: true,
            expires_at_ms: now_ms + 1_000,
        }
    }

    fn scope() -> TelemetryScope {
        let mut fields = BTreeSet::new();
        fields.insert(TelemetryField::ProtocolVersion);
        fields.insert(TelemetryField::PlatformFamily);
        fields.insert(TelemetryField::PeerCountBucket);
        fields.insert(TelemetryField::PathTypes);
        fields.insert(TelemetryField::DeliveredCount);
        TelemetryScope {
            private_export: false,
            public_publish: true,
            public_fields: fields,
        }
    }

    fn observation() -> PublicObservation {
        let mut paths = BTreeSet::new();
        paths.insert(String::from("relay"));
        paths.insert(String::from("direct"));
        PublicObservation {
            protocol_version: String::from("1.1.2"),
            platform_family: String::from("linux-x86_64"),
            interface_class: String::from("rnode"),
            radio_band: Some(String::from("915mhz")),
            uptime_secs: 7_300,
            peer_count: 12,
            path_types: paths,
            delivered: 44,
            dropped: 2,
            coarse_cell: Some(String::from("cell-abc")),
        }
    }

    #[test]
    fn consent_is_disabled_by_default_and_requires_owner_step_up() {
        let consent = TelemetryConsent::disabled();
        assert!(!consent.is_active(100));
        assert_eq!(
            project_public(
                &observation(),
                &consent,
                &scope(),
                100,
                1_000_000,
                MIN_PUBLIC_BUCKET_MS
            ),
            Err(TelemetryError::Unauthorized)
        );
        let no_step_up = OwnerAuthorization {
            step_up: false,
            ..auth(100)
        };
        assert_eq!(
            TelemetryConsent::grant(scope(), &no_step_up, 100, 10_000),
            Err(TelemetryError::Unauthorized)
        );
        let expired = OwnerAuthorization {
            expires_at_ms: 100,
            ..auth(100)
        };
        assert!(TelemetryConsent::grant(scope(), &expired, 100, 10_000).is_err());
    }

    #[test]
    fn public_projection_only_emits_selected_safe_fields_and_buckets() {
        let scope = scope();
        let consent = TelemetryConsent::grant(scope.clone(), &auth(100), 100, 10_000_000).unwrap();
        let now = 20 * 60 * 1_000;
        let window = 26 * 60 * 1_000;
        let snapshot = project_public(
            &observation(),
            &consent,
            &scope,
            now,
            window,
            MIN_PUBLIC_BUCKET_MS,
        )
        .unwrap();
        assert_eq!(snapshot.window_start_ms, 15 * 60 * 1_000);
        assert_eq!(snapshot.window_end_ms, 30 * 60 * 1_000);
        assert_eq!(snapshot.protocol_version.as_deref(), Some("1.1.2"));
        assert_eq!(snapshot.platform_family.as_deref(), Some("linux-x86_64"));
        assert_eq!(snapshot.peer_count_bucket.as_deref(), Some("5_16"));
        assert!(snapshot.interface_class.is_none());
        assert!(snapshot.radio_band.is_none());
        assert!(snapshot.uptime_bucket.is_none());
        assert!(snapshot.coarse_cell.is_none());
        assert_eq!(snapshot.path_types, vec!["direct", "relay"]);
        assert_eq!(snapshot.delivered, Some(44));
        assert_eq!(snapshot.dropped, None);
        let encoded = snapshot.encode();
        assert!(!encoded.windows(7).any(|window| window == b"cell-ab"));
        assert!(!encoded.windows(6).any(|window| window == b"rnode"));
        assert!(snapshot.digest().is_ok());
    }

    #[test]
    fn private_fields_cannot_be_published_and_scope_changes_invalidate_consent() {
        let mut bad = scope();
        bad.public_fields.insert(TelemetryField::NodeId);
        assert_eq!(bad.validate(), Err(TelemetryError::ForbiddenField));
        assert_eq!(
            TelemetryConsent::grant(bad, &auth(100), 100, 10_000),
            Err(TelemetryError::ForbiddenField)
        );

        let original = scope();
        let consent = TelemetryConsent::grant(original.clone(), &auth(100), 100, 10_000).unwrap();
        let mut changed = original.clone();
        changed
            .public_fields
            .remove(&TelemetryField::DeliveredCount);
        assert_eq!(
            consent.require(&changed, 200),
            Err(TelemetryError::ScopeChanged)
        );
        assert!(consent.is_active(9_999));
        assert!(!consent.is_active(10_000));
        let mut revoked = consent;
        revoked.revoke();
        assert!(!revoked.is_active(200));
    }

    #[test]
    fn bucket_size_is_bounded() {
        let scope = scope();
        let consent = TelemetryConsent::grant(scope.clone(), &auth(100), 100, 10_000).unwrap();
        assert_eq!(
            project_public(&observation(), &consent, &scope, 200, 1_000, 60_000),
            Err(TelemetryError::InvalidBucket)
        );
    }
    #[test]
    fn export_queue_is_bounded_and_purges_on_revoke() {
        let mut queue = TelemetryExportQueue::new(2, 8);
        let batch = |sequence: u64, len: usize| TelemetryExportBatch {
            sequence,
            submitted_at_ms: sequence,
            payload: alloc::vec![1_u8; len],
            digest: [0_u8; 48],
        };
        assert!(!queue.enqueue(batch(1, 4)));
        assert!(!queue.enqueue(batch(2, 4)));
        assert_eq!(queue.len(), 2);
        assert!(queue.enqueue(batch(3, 2)));
        assert_eq!(queue.len(), 2);
        assert_eq!(queue.dropped(), 1);
        assert_eq!(queue.queued_bytes(), 6);
        assert!(queue.enqueue(batch(4, 9)));
        assert_eq!(queue.len(), 2);
        queue.purge();
        assert!(queue.is_empty());
        assert_eq!(queue.queued_bytes(), 0);
        assert!(!queue.enqueue(batch(5, 1)));
        assert_eq!(queue.drain().len(), 1);
    }
}
