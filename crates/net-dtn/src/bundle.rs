// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! BPv7/LTP-informed bundle metadata, custody transfer, earliest-delivery
//! routing, replay windows, partition authority, and deep-space profile.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "bundle/contact time arithmetic is bounded by validated TAI windows and fixed metadata sizes"
)]

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;

use net_auth::{DidKey, Lease, RevocationBundle, RevocationState, TimeConfidence, TokenId};
use net_constrained::wire::{WireReader, put_bytes, put_u8, put_u64};
use net_crypto::hash::sha384;

use crate::contact::{Contact, ContactPlan};
use crate::error::DtnError;
use crate::time::TaiTime;

/// Bundle identifier length.
pub const BUNDLE_ID_LEN: usize = 16;
/// Maximum bundle payload bytes.
pub const MAX_BUNDLE_PAYLOAD: usize = 64 * 1024;
/// Moon reference one-way link RTT in milliseconds.
pub const MOON_RTT_MS: u64 = 2_560;
/// Moon reference minimum downlink bps.
pub const MOON_DOWN_MIN_BPS: u64 = 1_000_000;
/// Moon reference maximum downlink bps.
pub const MOON_DOWN_MAX_BPS: u64 = 10_000_000;
/// Moon reference minimum uplink bps.
pub const MOON_UP_MIN_BPS: u64 = 256_000;
/// Moon reference maximum uplink bps.
pub const MOON_UP_MAX_BPS: u64 = 1_000_000;
/// Moon reference minimum contact hours per day.
pub const MOON_CONTACT_HOURS_MIN: u64 = 8;
/// Moon reference maximum contact hours per day.
pub const MOON_CONTACT_HOURS_MAX: u64 = 12;
/// Moon reference far-side blackout days.
pub const MOON_BLACKOUT_DAYS: u64 = 14;
/// Moon reference bit error rate in parts per million (1e-3 BER).
pub const MOON_BER_PPM: u32 = 1_000;

/// 16-byte bundle identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BundleId([u8; BUNDLE_ID_LEN]);

impl BundleId {
    /// Creates a bundle id from raw bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; BUNDLE_ID_LEN]) -> Self {
        Self(bytes)
    }

    /// Derives a bundle id from a label and payload hash.
    ///
    /// # Errors
    ///
    /// Returns a bundle error if hashing fails.
    pub fn derive(label: &str, payload: &[u8]) -> Result<Self, DtnError> {
        let mut input = Vec::with_capacity(label.len() + payload.len() + 1);
        input.extend_from_slice(b"quantlinks.dtn.bundle-id.v1");
        input.extend_from_slice(label.as_bytes());
        input.push(0);
        input.extend_from_slice(payload);
        let digest =
            sha384(&input).map_err(|_| DtnError::BundleInvalid("bundle id hash failed"))?;
        let bytes: [u8; BUNDLE_ID_LEN] = digest
            .get(..BUNDLE_ID_LEN)
            .ok_or(DtnError::BundleInvalid("bundle id digest too short"))?
            .try_into()
            .map_err(|_| DtnError::BundleInvalid("bundle id digest mismatch"))?;
        Ok(Self(bytes))
    }

    /// Borrows raw id bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; BUNDLE_ID_LEN] {
        &self.0
    }
}

/// Bundle scheduling priority.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BundlePriority {
    /// Bulk/background.
    Bulk = 0,
    /// Low priority.
    Low = 1,
    /// Normal priority.
    Normal = 2,
    /// High priority.
    High = 3,
    /// Emergency priority.
    Emergency = 4,
}

impl BundlePriority {
    /// Returns wire tag.
    #[must_use]
    pub const fn to_u8(self) -> u8 {
        match self {
            Self::Bulk => 0,
            Self::Low => 1,
            Self::Normal => 2,
            Self::High => 3,
            Self::Emergency => 4,
        }
    }

    /// Parses wire tag strictly.
    ///
    /// # Errors
    ///
    /// Returns bundle error for unknown tags.
    pub const fn from_u8(tag: u8) -> Result<Self, DtnError> {
        match tag {
            0 => Ok(Self::Bulk),
            1 => Ok(Self::Low),
            2 => Ok(Self::Normal),
            3 => Ok(Self::High),
            4 => Ok(Self::Emergency),
            _ => Err(DtnError::BundleInvalid("unknown bundle priority")),
        }
    }
}

/// BPv7/LTP-informed bundle metadata and payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    /// Bundle identifier.
    pub id: BundleId,
    /// Source identity.
    pub source: DidKey,
    /// Destination identity.
    pub destination: DidKey,
    /// Creation TAI time.
    pub creation: TaiTime,
    /// Expiry TAI time.
    pub expiry: TaiTime,
    /// Scheduling priority.
    pub priority: BundlePriority,
    /// Custody requested flag.
    pub custody_requested: bool,
    /// Source sequence number for replay windows.
    pub sequence: u64,
    /// Payload bytes.
    pub payload: Vec<u8>,
}

impl Bundle {
    /// Creates and validates a bundle.
    ///
    /// # Errors
    ///
    /// Returns [`DtnError::BundleInvalid`] for invalid metadata/payload.
    pub fn new(
        id: BundleId,
        source: DidKey,
        destination: DidKey,
        creation: TaiTime,
        expiry: TaiTime,
        priority: BundlePriority,
        custody_requested: bool,
        sequence: u64,
        payload: Vec<u8>,
    ) -> Result<Self, DtnError> {
        if creation.secs() >= expiry.secs() {
            return Err(DtnError::BundleInvalid(
                "bundle creation must precede expiry",
            ));
        }
        if payload.len() > MAX_BUNDLE_PAYLOAD {
            return Err(DtnError::BundleInvalid("bundle payload exceeds limit"));
        }
        Ok(Self {
            id,
            source,
            destination,
            creation,
            expiry,
            priority,
            custody_requested,
            sequence,
            payload,
        })
    }

    /// Validates metadata and payload bounds.
    ///
    /// # Errors
    ///
    /// Returns [`DtnError::BundleInvalid`] for invalid fields.
    pub const fn validate(&self) -> Result<(), DtnError> {
        if self.creation.secs() >= self.expiry.secs() {
            return Err(DtnError::BundleInvalid(
                "bundle creation must precede expiry",
            ));
        }
        if self.payload.len() > MAX_BUNDLE_PAYLOAD {
            return Err(DtnError::BundleInvalid("bundle payload exceeds limit"));
        }
        Ok(())
    }

    /// Returns whether the bundle is expired at `at`.
    #[must_use]
    pub const fn is_expired_at(&self, at: TaiTime) -> bool {
        at.secs() >= self.expiry.secs()
    }

    /// Encodes bundle metadata and payload canonically.
    ///
    /// # Errors
    ///
    /// Returns encoding errors for oversized fields.
    pub fn encode(&self) -> Result<Vec<u8>, DtnError> {
        self.validate()?;
        let mut out = Vec::new();
        out.extend_from_slice(self.id.as_bytes());
        put_bytes(&mut out, self.source.to_did_string().as_bytes())?;
        put_bytes(&mut out, self.destination.to_did_string().as_bytes())?;
        put_u64(&mut out, self.creation.secs());
        put_u64(&mut out, self.expiry.secs());
        put_u8(&mut out, self.priority.to_u8());
        put_u8(&mut out, u8::from(self.custody_requested));
        put_u64(&mut out, self.sequence);
        put_bytes(&mut out, &self.payload)?;
        Ok(out)
    }

    /// Decodes bundle metadata and payload strictly.
    ///
    /// # Errors
    ///
    /// Returns encoding/bundle errors for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, DtnError> {
        let mut reader = WireReader::new(bytes);
        let id: [u8; BUNDLE_ID_LEN] = reader
            .take(BUNDLE_ID_LEN)
            .map_err(|_| DtnError::InvalidEncoding("truncated bundle id"))?
            .try_into()
            .map_err(|_| DtnError::InvalidEncoding("truncated bundle id"))?;
        let source_text = decode_string(&mut reader)?;
        let destination_text = decode_string(&mut reader)?;
        let source = DidKey::parse(&source_text)
            .map_err(|_| DtnError::InvalidEncoding("invalid bundle source DID"))?;
        let destination = DidKey::parse(&destination_text)
            .map_err(|_| DtnError::InvalidEncoding("invalid bundle destination DID"))?;
        let creation = TaiTime::new(
            reader
                .u64()
                .map_err(|_| DtnError::InvalidEncoding("truncated bundle creation"))?,
        );
        let expiry = TaiTime::new(
            reader
                .u64()
                .map_err(|_| DtnError::InvalidEncoding("truncated bundle expiry"))?,
        );
        let priority = BundlePriority::from_u8(
            reader
                .u8()
                .map_err(|_| DtnError::InvalidEncoding("truncated bundle priority"))?,
        )?;
        let custody_byte = reader
            .u8()
            .map_err(|_| DtnError::InvalidEncoding("truncated custody flag"))?;
        let custody_requested = match custody_byte {
            0 => false,
            1 => true,
            _ => return Err(DtnError::InvalidEncoding("invalid custody flag")),
        };
        let sequence = reader
            .u64()
            .map_err(|_| DtnError::InvalidEncoding("truncated bundle sequence"))?;
        let payload = reader
            .bytes()
            .map_err(|_| DtnError::InvalidEncoding("truncated bundle payload"))?;
        reader
            .finish()
            .map_err(|_| DtnError::InvalidEncoding("trailing bundle bytes"))?;
        Self::new(
            BundleId::from_bytes(id),
            source,
            destination,
            creation,
            expiry,
            priority,
            custody_requested,
            sequence,
            payload,
        )
        .map_err(|_| DtnError::InvalidEncoding("invalid bundle metadata"))
    }
}

/// Decodes a UTF-8 string field from a wire reader.
fn decode_string(reader: &mut WireReader<'_>) -> Result<String, DtnError> {
    let bytes = reader
        .bytes()
        .map_err(|_| DtnError::InvalidEncoding("truncated string field"))?;
    String::from_utf8(bytes).map_err(|_| DtnError::InvalidEncoding("invalid UTF-8 string field"))
}

/// Custody transfer receipt; relay custody is explicitly not trust.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustodyReceipt {
    /// Bundle id.
    pub bundle_id: BundleId,
    /// Previous custodian/source.
    pub from: DidKey,
    /// New custodian.
    pub to: DidKey,
    /// Acceptance TAI time.
    pub accepted_at: TaiTime,
    /// Bundle expiry.
    pub expires_at: TaiTime,
    /// Always true: relay custody is not trust.
    pub relay_custody_not_trust: bool,
}

/// Custody transfer ledger/chain.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CustodyLedger {
    /// Receipt chains keyed by bundle id.
    chains: BTreeMap<BundleId, Vec<CustodyReceipt>>,
}

impl CustodyLedger {
    /// Creates an empty custody ledger.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            chains: BTreeMap::new(),
        }
    }

    /// Accepts custody of a bundle at `now`, recording a receipt.
    ///
    /// # Errors
    ///
    /// Returns custody/bundle errors if custody was not requested, the bundle
    /// is expired, or the transfer is self-to-self.
    pub fn accept_custody(
        &mut self,
        bundle: &Bundle,
        from: &DidKey,
        to: &DidKey,
        now: TaiTime,
    ) -> Result<CustodyReceipt, DtnError> {
        bundle.validate()?;
        if !bundle.custody_requested {
            return Err(DtnError::CustodyRejected("bundle did not request custody"));
        }
        if bundle.is_expired_at(now) {
            return Err(DtnError::BundleExpired);
        }
        if from == to {
            return Err(DtnError::CustodyRejected(
                "custody transfer requires distinct custodians",
            ));
        }
        let receipt = CustodyReceipt {
            bundle_id: bundle.id,
            from: from.clone(),
            to: to.clone(),
            accepted_at: now,
            expires_at: bundle.expiry,
            relay_custody_not_trust: true,
        };
        self.chains
            .entry(bundle.id)
            .or_default()
            .push(receipt.clone());
        Ok(receipt)
    }

    /// Returns the custody chain for a bundle.
    #[must_use]
    pub fn history(&self, id: &BundleId) -> &[CustodyReceipt] {
        self.chains.get(id).map_or(&[], Vec::as_slice)
    }
}

/// Earliest-delivery route decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteDecision {
    /// Next hop peer.
    pub next_hop: DidKey,
    /// Selected contact index.
    pub contact_index: usize,
    /// Transmission start TAI time.
    pub transmit_start: TaiTime,
    /// Expected arrival TAI time.
    pub arrival: TaiTime,
    /// Contact cost.
    pub cost: u64,
    /// Contact reliability.
    pub reliability_permille: u16,
}

/// Routes a bundle on the earliest-delivery feasible contact.
///
/// # Errors
///
/// Returns bundle/contact/route errors if no feasible contact exists.
pub fn route_earliest(
    plan: &ContactPlan,
    bundle: &Bundle,
    now: TaiTime,
) -> Result<RouteDecision, DtnError> {
    plan.verify()?;
    bundle.validate()?;
    if bundle.is_expired_at(now) {
        return Err(DtnError::BundleExpired);
    }
    let payload_bits = u64::try_from(bundle.payload.len())
        .map_err(|_| DtnError::BundleInvalid("payload length overflow"))?
        .saturating_mul(8);
    let mut best: Option<RouteDecision> = None;
    for (index, contact) in plan.contacts().iter().enumerate() {
        if contact.peer != bundle.destination {
            continue;
        }
        let Some((guarded_start, guarded_end)) = contact.guarded_window() else {
            continue;
        };
        let start = now.secs().max(guarded_start);
        let tx_secs = payload_bits.div_ceil(contact.rate_up_bps);
        let finish = start.saturating_add(tx_secs);
        if finish > guarded_end {
            continue;
        }
        let delay_secs = contact.delay_ms.div_ceil(1_000);
        let arrival = finish.saturating_add(delay_secs);
        if arrival > bundle.expiry.secs() {
            continue;
        }
        let decision = RouteDecision {
            next_hop: contact.peer.clone(),
            contact_index: index,
            transmit_start: TaiTime::new(start),
            arrival: TaiTime::new(arrival),
            cost: contact.cost,
            reliability_permille: contact.reliability_permille,
        };
        let better = match &best {
            None => true,
            Some(current) => {
                decision.arrival < current.arrival
                    || (decision.arrival == current.arrival && decision.cost < current.cost)
            }
        };
        if better {
            best = Some(decision);
        }
    }
    best.ok_or(DtnError::NoRoute)
}

/// Large sliding replay window for partitioned deep-space links.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LargeReplayWindow {
    /// Window width in sequence numbers.
    window_size: u64,
    /// Highest accepted sequence.
    highest: Option<u64>,
    /// Accepted sequences still inside the window.
    seen: BTreeSet<u64>,
}

impl LargeReplayWindow {
    /// Creates a replay window.
    ///
    /// # Errors
    ///
    /// Returns config error for zero window size.
    pub const fn new(window_size: u64) -> Result<Self, DtnError> {
        if window_size == 0 {
            return Err(DtnError::InvalidConfig(
                "replay window size must be non-zero",
            ));
        }
        Ok(Self {
            window_size,
            highest: None,
            seen: BTreeSet::new(),
        })
    }

    /// Returns the highest accepted sequence.
    #[must_use]
    pub const fn highest(&self) -> Option<u64> {
        self.highest
    }

    /// Returns the number of retained accepted sequences.
    #[must_use]
    pub fn len(&self) -> usize {
        self.seen.len()
    }

    /// Returns whether the window is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.seen.is_empty()
    }

    /// Observes a sequence number, rejecting duplicates and stale sequences.
    ///
    /// # Errors
    ///
    /// Returns [`DtnError::ReplayRejected`] for duplicates or old sequences.
    pub fn observe(&mut self, sequence: u64) -> Result<(), DtnError> {
        match self.highest {
            None => {
                self.highest = Some(sequence);
                let _inserted = self.seen.insert(sequence);
            }
            Some(highest) if sequence > highest => {
                self.highest = Some(sequence);
                let _inserted = self.seen.insert(sequence);
                if let Some(cutoff) = sequence.checked_sub(self.window_size) {
                    self.seen.retain(|value| *value > cutoff);
                }
            }
            Some(highest) => {
                if sequence.saturating_add(self.window_size) <= highest {
                    return Err(DtnError::ReplayRejected(
                        "sequence older than replay window",
                    ));
                }
                if !self.seen.insert(sequence) {
                    return Err(DtnError::ReplayRejected("duplicate sequence"));
                }
            }
        }
        Ok(())
    }
}

/// Partition-aware lease/revocation/replay authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartitionAuthority {
    /// Trusted revocation issuer.
    trusted_issuer: DidKey,
    /// Offline revocation state.
    revocation: RevocationState,
    /// Replay window.
    replay: LargeReplayWindow,
    /// Maximum accepted clock-skew tolerance in seconds.
    max_clock_skew_secs: u64,
}

impl PartitionAuthority {
    /// Creates a partition authority.
    ///
    /// # Errors
    ///
    /// Returns config error for invalid replay window.
    pub fn new(
        trusted_issuer: DidKey,
        replay_window: u64,
        max_clock_skew_secs: u64,
    ) -> Result<Self, DtnError> {
        Ok(Self {
            trusted_issuer,
            revocation: RevocationState::new(),
            replay: LargeReplayWindow::new(replay_window)?,
            max_clock_skew_secs,
        })
    }

    /// Returns the revocation epoch.
    #[must_use]
    pub const fn revocation_epoch(&self) -> u64 {
        self.revocation.epoch()
    }

    /// Checks a lease at a TAI time with bounded clock-skew tolerance.
    ///
    /// # Errors
    ///
    /// Returns [`DtnError::LeaseRejected`] when the lease is not valid under
    /// the time-confidence interval.
    pub fn check_lease(
        &self,
        lease: &Lease,
        now_tai: TaiTime,
        clock_skew_secs: u64,
    ) -> Result<(), DtnError> {
        let skew = clock_skew_secs.min(self.max_clock_skew_secs);
        let confidence = TimeConfidence::new(now_tai.secs(), skew)
            .map_err(|_| DtnError::LeaseRejected("time confidence overflow"))?;
        lease
            .check_time(&confidence)
            .map_err(|_| DtnError::LeaseRejected("lease time window rejected"))
    }

    /// Applies an offline revocation epoch bundle.
    ///
    /// # Errors
    ///
    /// Returns [`DtnError::RevocationRejected`] for invalid/stale/replayed bundles.
    pub fn apply_revocation_bundle(
        &mut self,
        bundle: &RevocationBundle,
        now_tai: TaiTime,
        clock_skew_secs: u64,
    ) -> Result<(), DtnError> {
        let skew = clock_skew_secs.min(self.max_clock_skew_secs);
        let confidence = TimeConfidence::new(now_tai.secs(), skew)
            .map_err(|_| DtnError::RevocationRejected("time confidence overflow"))?;
        self.revocation
            .apply_bundle(bundle, &self.trusted_issuer, &confidence)
            .map_err(|_| DtnError::RevocationRejected("revocation bundle rejected"))
    }

    /// Returns whether a token id is revoked.
    #[must_use]
    pub fn is_revoked(&self, token_id: &TokenId) -> bool {
        self.revocation.is_revoked(token_id)
    }

    /// Observes a sequence number in the replay window.
    ///
    /// # Errors
    ///
    /// Returns [`DtnError::ReplayRejected`] for duplicate/old sequences.
    pub fn observe_sequence(&mut self, sequence: u64) -> Result<(), DtnError> {
        self.replay.observe(sequence)
    }
}

/// Deep-space reference mission profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeepSpaceProfile {
    /// Reference RTT in milliseconds.
    pub rtt_ms: u64,
    /// Minimum downlink bps.
    pub down_min_bps: u64,
    /// Maximum downlink bps.
    pub down_max_bps: u64,
    /// Minimum uplink bps.
    pub up_min_bps: u64,
    /// Maximum uplink bps.
    pub up_max_bps: u64,
    /// Minimum contact hours per day.
    pub contact_hours_min: u64,
    /// Maximum contact hours per day.
    pub contact_hours_max: u64,
    /// Far-side blackout days.
    pub blackout_days: u64,
    /// Reference BER in parts per million.
    pub ber_ppm: u32,
}

impl DeepSpaceProfile {
    /// Returns the moon reference profile.
    #[must_use]
    pub const fn moon_reference() -> Self {
        Self {
            rtt_ms: MOON_RTT_MS,
            down_min_bps: MOON_DOWN_MIN_BPS,
            down_max_bps: MOON_DOWN_MAX_BPS,
            up_min_bps: MOON_UP_MIN_BPS,
            up_max_bps: MOON_UP_MAX_BPS,
            contact_hours_min: MOON_CONTACT_HOURS_MIN,
            contact_hours_max: MOON_CONTACT_HOURS_MAX,
            blackout_days: MOON_BLACKOUT_DAYS,
            ber_ppm: MOON_BER_PPM,
        }
    }

    /// Returns blackout duration in seconds.
    #[must_use]
    pub const fn blackout_secs(&self) -> u64 {
        self.blackout_days.saturating_mul(24).saturating_mul(3_600)
    }

    /// Validates profile ordering and bounds.
    ///
    /// # Errors
    ///
    /// Returns config errors for inverted bounds or zero values.
    pub const fn validate(&self) -> Result<(), DtnError> {
        if self.rtt_ms == 0
            || self.down_min_bps == 0
            || self.down_min_bps > self.down_max_bps
            || self.up_min_bps == 0
            || self.up_min_bps > self.up_max_bps
            || self.contact_hours_min > self.contact_hours_max
            || self.contact_hours_max > 24
            || self.blackout_days == 0
            || self.ber_ppm == 0
        {
            return Err(DtnError::InvalidConfig("deep-space profile bounds invalid"));
        }
        Ok(())
    }

    /// Returns whether a contact fits the deep-space rate envelope.
    #[must_use]
    pub const fn contact_fits(&self, contact: &Contact) -> bool {
        contact.rate_up_bps >= self.up_min_bps
            && contact.rate_up_bps <= self.up_max_bps
            && contact.rate_down_bps >= self.down_min_bps
            && contact.rate_down_bps <= self.down_max_bps
    }
}
