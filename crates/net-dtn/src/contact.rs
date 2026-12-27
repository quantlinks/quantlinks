// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Signed, versioned contact plans with provenance, reconciliation, and
//! DSN/LunaNet import adapter.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "contact schedule arithmetic is bounded by validated TAI windows and fixed field sizes"
)]

use alloc::string::String;
use alloc::vec::Vec;

use net_auth::DidKey;
use net_constrained::wire::{WireReader, put_bytes, put_u16, put_u32, put_u64};
use net_crypto::{Signature, SignatureKeyPair, sign, verify};
use serde::Deserialize;

use crate::error::DtnError;
use crate::time::TaiTime;

/// Contact plan format version.
pub const CONTACT_PLAN_VERSION: u32 = 1;
/// Domain separator for contact plan signatures.
const CONTACT_PLAN_DOMAIN: &[u8] = b"quantlinks.dtn.contact-plan.v1";

/// Plan provenance metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanProvenance {
    /// Human-readable source identifier (for example a DSN schedule file).
    pub source: String,
    /// Authority/operator that supplied the plan.
    pub authority: String,
    /// TAI time the plan was imported.
    pub imported_at: TaiTime,
}

impl PlanProvenance {
    /// Creates validated provenance metadata.
    ///
    /// # Errors
    ///
    /// Returns [`DtnError::ProvenanceInvalid`] for empty source/authority.
    pub fn new(
        source: impl Into<String>,
        authority: impl Into<String>,
        imported_at: TaiTime,
    ) -> Result<Self, DtnError> {
        let source_text = source.into();
        let authority_text = authority.into();
        if source_text.trim().is_empty() || authority_text.trim().is_empty() {
            return Err(DtnError::ProvenanceInvalid(
                "source and authority must be non-empty",
            ));
        }
        Ok(Self {
            source: source_text,
            authority: authority_text,
            imported_at,
        })
    }

    /// Validates provenance fields.
    ///
    /// # Errors
    ///
    /// Returns [`DtnError::ProvenanceInvalid`] for empty strings.
    pub fn validate(&self) -> Result<(), DtnError> {
        if self.source.trim().is_empty() || self.authority.trim().is_empty() {
            return Err(DtnError::ProvenanceInvalid(
                "source and authority must be non-empty",
            ));
        }
        Ok(())
    }
}

/// Scheduled contact window and link parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contact {
    /// Remote peer identity.
    pub peer: DidKey,
    /// Window start in TAI seconds.
    pub start: TaiTime,
    /// Window end in TAI seconds.
    pub end: TaiTime,
    /// Uplink rate in bits per second.
    pub rate_up_bps: u64,
    /// Downlink rate in bits per second.
    pub rate_down_bps: u64,
    /// One-way propagation delay in milliseconds.
    pub delay_ms: u64,
    /// Delay jitter in milliseconds.
    pub jitter_ms: u64,
    /// Relative routing cost.
    pub cost: u64,
    /// Link reliability in permille (0..=1000).
    pub reliability_permille: u16,
    /// Guard time before/after the contact window in milliseconds.
    pub guard_ms: u64,
}

impl Contact {
    /// Creates a validated contact.
    ///
    /// # Errors
    ///
    /// Returns [`DtnError::ContactInvalid`] for invalid windows/rates/reliability.
    pub fn new(
        peer: DidKey,
        start: TaiTime,
        end: TaiTime,
        rate_up_bps: u64,
        rate_down_bps: u64,
        delay_ms: u64,
        jitter_ms: u64,
        cost: u64,
        reliability_permille: u16,
        guard_ms: u64,
    ) -> Result<Self, DtnError> {
        if start.secs() >= end.secs() {
            return Err(DtnError::ContactInvalid("contact start must be before end"));
        }
        if rate_up_bps == 0 || rate_down_bps == 0 {
            return Err(DtnError::ContactInvalid("contact rates must be non-zero"));
        }
        if reliability_permille > 1000 {
            return Err(DtnError::ContactInvalid(
                "contact reliability exceeds 1000 permille",
            ));
        }
        Ok(Self {
            peer,
            start,
            end,
            rate_up_bps,
            rate_down_bps,
            delay_ms,
            jitter_ms,
            cost,
            reliability_permille,
            guard_ms,
        })
    }

    /// Validates contact fields.
    ///
    /// # Errors
    ///
    /// Returns [`DtnError::ContactInvalid`] for invalid fields.
    pub const fn validate(&self) -> Result<(), DtnError> {
        if self.start.secs() >= self.end.secs() {
            return Err(DtnError::ContactInvalid("contact start must be before end"));
        }
        if self.rate_up_bps == 0 || self.rate_down_bps == 0 {
            return Err(DtnError::ContactInvalid("contact rates must be non-zero"));
        }
        if self.reliability_permille > 1000 {
            return Err(DtnError::ContactInvalid(
                "contact reliability exceeds 1000 permille",
            ));
        }
        Ok(())
    }

    /// Returns whether `at` is inside the guarded contact window.
    #[must_use]
    pub const fn is_active_at(&self, at: TaiTime) -> bool {
        let guard_secs = self.guard_ms.div_ceil(1_000);
        let guarded_start = self.start.secs().saturating_add(guard_secs);
        let guarded_end = self.end.secs().saturating_sub(guard_secs);
        at.secs() >= guarded_start && at.secs() < guarded_end
    }

    /// Returns guarded start/end seconds, or `None` if guards consume the window.
    #[must_use]
    pub const fn guarded_window(&self) -> Option<(u64, u64)> {
        let guard_secs = self.guard_ms.div_ceil(1_000);
        let start = self.start.secs().saturating_add(guard_secs);
        let end = self.end.secs().saturating_sub(guard_secs);
        if start < end {
            Some((start, end))
        } else {
            None
        }
    }
}

/// Signed, versioned contact plan with provenance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactPlan {
    /// Plan format version.
    version: u32,
    /// Stable plan identifier.
    plan_id: String,
    /// Provenance metadata.
    provenance: PlanProvenance,
    /// Signing issuer.
    issuer: DidKey,
    /// Scheduled contacts.
    contacts: Vec<Contact>,
    /// ML-DSA-87 signature over the canonical plan payload.
    signature: Signature,
}

impl ContactPlan {
    /// Signs a new versioned contact plan.
    ///
    /// # Errors
    ///
    /// Returns validation or signing errors.
    pub fn sign(
        issuer_key: &SignatureKeyPair,
        plan_id: impl Into<String>,
        provenance: PlanProvenance,
        contacts: Vec<Contact>,
    ) -> Result<Self, DtnError> {
        let plan_id_text = plan_id.into();
        if plan_id_text.trim().is_empty() {
            return Err(DtnError::InvalidConfig("plan_id must be non-empty"));
        }
        if contacts.is_empty() {
            return Err(DtnError::ContactInvalid(
                "contact plan requires at least one contact",
            ));
        }
        provenance.validate()?;
        for contact in &contacts {
            contact.validate()?;
        }
        let issuer = DidKey::from_verifying_key(issuer_key.public_key().clone());
        let payload = plan_payload(
            CONTACT_PLAN_VERSION,
            &plan_id_text,
            &provenance,
            &issuer,
            &contacts,
        )?;
        let signature =
            sign(issuer_key.secret_key(), &payload).map_err(|_| DtnError::SignatureInvalid)?;
        Ok(Self {
            version: CONTACT_PLAN_VERSION,
            plan_id: plan_id_text,
            provenance,
            issuer,
            contacts,
            signature,
        })
    }

    /// Returns the plan version.
    #[must_use]
    pub const fn version(&self) -> u32 {
        self.version
    }

    /// Returns the plan identifier.
    #[must_use]
    pub fn plan_id(&self) -> &str {
        &self.plan_id
    }

    /// Returns provenance metadata.
    #[must_use]
    pub const fn provenance(&self) -> &PlanProvenance {
        &self.provenance
    }

    /// Returns the signing issuer.
    #[must_use]
    pub const fn issuer(&self) -> &DidKey {
        &self.issuer
    }

    /// Returns contacts.
    #[must_use]
    pub fn contacts(&self) -> &[Contact] {
        &self.contacts
    }

    /// Validates version, provenance, issuer binding, contacts, and signature.
    ///
    /// # Errors
    ///
    /// Returns signature/provenance/contact errors.
    pub fn verify(&self) -> Result<(), DtnError> {
        if self.version != CONTACT_PLAN_VERSION {
            return Err(DtnError::PolicyRejected("unsupported contact plan version"));
        }
        if self.plan_id.trim().is_empty() {
            return Err(DtnError::InvalidConfig("plan_id must be non-empty"));
        }
        if self.contacts.is_empty() {
            return Err(DtnError::ContactInvalid(
                "contact plan requires at least one contact",
            ));
        }
        self.provenance.validate()?;
        for contact in &self.contacts {
            contact.validate()?;
        }
        let payload = plan_payload(
            self.version,
            &self.plan_id,
            &self.provenance,
            &self.issuer,
            &self.contacts,
        )?;
        verify(self.issuer.verifying_key(), &payload, &self.signature)
            .map_err(|_| DtnError::SignatureInvalid)
    }

    /// Returns contacts for a peer.
    #[must_use]
    pub fn contacts_for(&self, peer: &DidKey) -> Vec<&Contact> {
        self.contacts
            .iter()
            .filter(|contact| contact.peer == *peer)
            .collect()
    }

    /// Returns the active contact for a peer at `at`, if any.
    #[must_use]
    pub fn active_contact(&self, peer: &DidKey, at: TaiTime) -> Option<&Contact> {
        self.contacts
            .iter()
            .find(|contact| contact.peer == *peer && contact.is_active_at(at))
    }

    /// Encodes the signed plan canonically.
    ///
    /// # Errors
    ///
    /// Returns encoding errors.
    pub fn encode(&self) -> Result<Vec<u8>, DtnError> {
        let payload = plan_payload(
            self.version,
            &self.plan_id,
            &self.provenance,
            &self.issuer,
            &self.contacts,
        )?;
        let mut out = payload;
        put_bytes(&mut out, self.signature.as_bytes())?;
        Ok(out)
    }

    /// Decodes and verifies a contact plan strictly.
    ///
    /// # Errors
    ///
    /// Returns encoding or signature errors.
    pub fn decode(bytes: &[u8]) -> Result<Self, DtnError> {
        let mut reader = WireReader::new(bytes);
        let domain = reader
            .take(CONTACT_PLAN_DOMAIN.len())
            .map_err(|_| DtnError::InvalidEncoding("truncated contact plan domain"))?;
        if domain != CONTACT_PLAN_DOMAIN {
            return Err(DtnError::InvalidEncoding("invalid contact plan domain"));
        }
        let version = reader
            .u32()
            .map_err(|_| DtnError::InvalidEncoding("truncated plan version"))?;
        if version != CONTACT_PLAN_VERSION {
            return Err(DtnError::PolicyRejected("unsupported contact plan version"));
        }
        let plan_id = decode_string(&mut reader)?;
        let provenance = decode_provenance(&mut reader)?;
        let issuer_text = decode_string(&mut reader)?;
        let issuer = DidKey::parse(&issuer_text)
            .map_err(|_| DtnError::InvalidEncoding("invalid plan issuer DID"))?;
        let count = usize::try_from(
            reader
                .u32()
                .map_err(|_| DtnError::InvalidEncoding("truncated contact count"))?,
        )
        .map_err(|_| DtnError::InvalidEncoding("contact count overflow"))?;
        if count == 0 || count > 4_096 {
            return Err(DtnError::ContactInvalid("contact count out of bounds"));
        }
        let mut contacts = Vec::with_capacity(count);
        for _ in 0..count {
            contacts.push(decode_contact(&mut reader)?);
        }
        let signature_bytes = reader
            .bytes()
            .map_err(|_| DtnError::InvalidEncoding("truncated plan signature"))?;
        reader
            .finish()
            .map_err(|_| DtnError::InvalidEncoding("trailing contact plan bytes"))?;
        let signature = Signature::from_bytes(&signature_bytes)
            .map_err(|_| DtnError::InvalidEncoding("invalid plan signature encoding"))?;
        let plan = Self {
            version,
            plan_id,
            provenance,
            issuer,
            contacts,
            signature,
        };
        plan.verify()?;
        Ok(plan)
    }
}

/// Observed contact record for reconciliation against a signed plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedContact {
    /// Observed remote peer.
    pub peer: DidKey,
    /// Observed start TAI.
    pub start: TaiTime,
    /// Observed end TAI.
    pub end: TaiTime,
    /// Observed uplink rate.
    pub rate_up_bps: u64,
    /// Observed downlink rate.
    pub rate_down_bps: u64,
    /// Observed one-way delay.
    pub delay_ms: u64,
    /// Observed jitter.
    pub jitter_ms: u64,
    /// Observed reliability.
    pub reliability_permille: u16,
}

/// Reconciliation tolerance configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconciliationConfig {
    /// Rate tolerance in permille.
    pub rate_tolerance_permille: u16,
    /// Delay tolerance in milliseconds.
    pub delay_tolerance_ms: u64,
    /// Reliability tolerance in permille.
    pub reliability_tolerance_permille: u16,
}

impl Default for ReconciliationConfig {
    fn default() -> Self {
        Self {
            rate_tolerance_permille: 100,
            delay_tolerance_ms: 1_000,
            reliability_tolerance_permille: 100,
        }
    }
}

/// Deviation of a matched observed contact from the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactDeviation {
    /// Planned contact index.
    pub planned_index: usize,
    /// Observed contact index.
    pub observed_index: usize,
    /// Absolute uplink rate delta in permille of planned rate.
    pub rate_delta_permille: u16,
    /// Absolute delay delta in milliseconds.
    pub delay_delta_ms: u64,
    /// Absolute reliability delta in permille.
    pub reliability_delta_permille: u16,
    /// Whether all deviations are within configured tolerance.
    pub within_tolerance: bool,
}

/// Contact-plan reconciliation report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconciliationReport {
    /// Number of matched planned contacts.
    pub matched: usize,
    /// Planned contact indices without an observed match.
    pub missed_contacts: Vec<usize>,
    /// Observed contact indices without a planned match.
    pub unexpected_observed: Vec<usize>,
    /// Matched contact deviations.
    pub deviations: Vec<ContactDeviation>,
    /// Whether all planned contacts matched and deviations are within tolerance.
    pub clean: bool,
}

/// Reconciles a signed contact plan against observed contacts.
///
/// # Errors
///
/// Returns verification errors if the plan is invalid.
pub fn reconcile_contact_plan(
    plan: &ContactPlan,
    observed: &[ObservedContact],
    config: ReconciliationConfig,
) -> Result<ReconciliationReport, DtnError> {
    plan.verify()?;
    let mut matched_observed = vec![false; observed.len()];
    let mut missed_contacts = Vec::new();
    let mut deviations = Vec::new();
    let mut matched = 0_usize;
    for (planned_index, contact) in plan.contacts().iter().enumerate() {
        let found = observed.iter().enumerate().find(|(index, obs)| {
            !matched_observed[*index]
                && obs.peer == contact.peer
                && obs.start.secs() < contact.end.secs()
                && contact.start.secs() < obs.end.secs()
        });
        if let Some((observed_index, obs)) = found {
            matched_observed[observed_index] = true;
            matched = matched.saturating_add(1);
            let rate_delta = relative_delta_permille(contact.rate_up_bps, obs.rate_up_bps);
            let delay_delta = contact.delay_ms.abs_diff(obs.delay_ms);
            let reliability_delta = contact
                .reliability_permille
                .abs_diff(obs.reliability_permille);
            let within_tolerance = rate_delta <= config.rate_tolerance_permille
                && delay_delta <= config.delay_tolerance_ms
                && reliability_delta <= config.reliability_tolerance_permille;
            deviations.push(ContactDeviation {
                planned_index,
                observed_index,
                rate_delta_permille: rate_delta,
                delay_delta_ms: delay_delta,
                reliability_delta_permille: reliability_delta,
                within_tolerance,
            });
        } else {
            missed_contacts.push(planned_index);
        }
    }
    let unexpected_observed = matched_observed
        .iter()
        .enumerate()
        .filter_map(|(index, was_matched)| (!*was_matched).then_some(index))
        .collect::<Vec<_>>();
    let clean = missed_contacts.is_empty()
        && unexpected_observed.is_empty()
        && deviations
            .iter()
            .all(|deviation| deviation.within_tolerance);
    Ok(ReconciliationReport {
        matched,
        missed_contacts,
        unexpected_observed,
        deviations,
        clean,
    })
}

/// Computes absolute relative delta in permille of the planned value.
fn relative_delta_permille(planned: u64, observed: u64) -> u16 {
    if planned == 0 {
        return if observed == 0 { 0 } else { u16::MAX };
    }
    let delta = planned.abs_diff(observed);
    let permille = u128::from(delta).saturating_mul(1000) / u128::from(planned);
    u16::try_from(permille).unwrap_or(u16::MAX)
}

/// DSN/LunaNet JSON contact record for the import adapter.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct DsnContactRecord {
    /// Peer DID string.
    peer: String,
    /// Start TAI seconds.
    start_tai_secs: u64,
    /// End TAI seconds.
    end_tai_secs: u64,
    /// Uplink rate bps.
    rate_up_bps: u64,
    /// Downlink rate bps.
    rate_down_bps: u64,
    /// One-way delay ms.
    delay_ms: u64,
    /// Jitter ms.
    jitter_ms: u64,
    /// Relative cost.
    cost: u64,
    /// Reliability permille.
    reliability_permille: u16,
    /// Guard time ms.
    #[serde(default)]
    guard_ms: u64,
}

/// Imports DSN/LunaNet JSON contact records into validated contacts.
///
/// # Errors
///
/// Returns import/encoding errors for malformed JSON, invalid DIDs, or contacts.
pub fn import_dsn_lunanet_contacts(json: &str) -> Result<Vec<Contact>, DtnError> {
    let records: Vec<DsnContactRecord> = serde_json::from_str(json)
        .map_err(|_| DtnError::Import("invalid DSN/LunaNet contact JSON"))?;
    if records.is_empty() {
        return Err(DtnError::Import("contact list is empty"));
    }
    let mut contacts = Vec::with_capacity(records.len());
    for record in records {
        let peer = DidKey::parse(&record.peer)
            .map_err(|_| DtnError::Import("invalid peer DID in DSN contact"))?;
        let contact = Contact::new(
            peer,
            TaiTime::new(record.start_tai_secs),
            TaiTime::new(record.end_tai_secs),
            record.rate_up_bps,
            record.rate_down_bps,
            record.delay_ms,
            record.jitter_ms,
            record.cost,
            record.reliability_permille,
            record.guard_ms,
        )
        .map_err(|_| DtnError::Import("invalid contact in DSN schedule"))?;
        contacts.push(contact);
    }
    Ok(contacts)
}

/// Imports and signs a DSN/LunaNet JSON contact plan.
///
/// # Errors
///
/// Returns import or plan signing errors.
pub fn import_dsn_lunanet_plan(
    issuer_key: &SignatureKeyPair,
    plan_id: impl Into<String>,
    provenance: PlanProvenance,
    json: &str,
) -> Result<ContactPlan, DtnError> {
    let contacts = import_dsn_lunanet_contacts(json)?;
    ContactPlan::sign(issuer_key, plan_id, provenance, contacts)
}

/// Encodes plan provenance fields.
fn encode_provenance(out: &mut Vec<u8>, provenance: &PlanProvenance) -> Result<(), DtnError> {
    put_bytes(out, provenance.source.as_bytes())?;
    put_bytes(out, provenance.authority.as_bytes())?;
    put_u64(out, provenance.imported_at.secs());
    Ok(())
}

/// Decodes plan provenance fields.
fn decode_provenance(reader: &mut WireReader<'_>) -> Result<PlanProvenance, DtnError> {
    let source = decode_string(reader)?;
    let authority = decode_string(reader)?;
    let imported_at = TaiTime::new(
        reader
            .u64()
            .map_err(|_| DtnError::InvalidEncoding("truncated provenance time"))?,
    );
    PlanProvenance::new(source, authority, imported_at)
}

/// Encodes one contact field set.
fn encode_contact(out: &mut Vec<u8>, contact: &Contact) -> Result<(), DtnError> {
    put_bytes(out, contact.peer.to_did_string().as_bytes())?;
    put_u64(out, contact.start.secs());
    put_u64(out, contact.end.secs());
    put_u64(out, contact.rate_up_bps);
    put_u64(out, contact.rate_down_bps);
    put_u64(out, contact.delay_ms);
    put_u64(out, contact.jitter_ms);
    put_u64(out, contact.cost);
    put_u16(out, contact.reliability_permille);
    put_u64(out, contact.guard_ms);
    Ok(())
}

/// Decodes one contact field set.
fn decode_contact(reader: &mut WireReader<'_>) -> Result<Contact, DtnError> {
    let peer_text = decode_string(reader)?;
    let peer = DidKey::parse(&peer_text)
        .map_err(|_| DtnError::InvalidEncoding("invalid contact peer DID"))?;
    let start = TaiTime::new(
        reader
            .u64()
            .map_err(|_| DtnError::InvalidEncoding("truncated contact start"))?,
    );
    let end = TaiTime::new(
        reader
            .u64()
            .map_err(|_| DtnError::InvalidEncoding("truncated contact end"))?,
    );
    let rate_up_bps = reader
        .u64()
        .map_err(|_| DtnError::InvalidEncoding("truncated contact uplink"))?;
    let rate_down_bps = reader
        .u64()
        .map_err(|_| DtnError::InvalidEncoding("truncated contact downlink"))?;
    let delay_ms = reader
        .u64()
        .map_err(|_| DtnError::InvalidEncoding("truncated contact delay"))?;
    let jitter_ms = reader
        .u64()
        .map_err(|_| DtnError::InvalidEncoding("truncated contact jitter"))?;
    let cost = reader
        .u64()
        .map_err(|_| DtnError::InvalidEncoding("truncated contact cost"))?;
    let reliability_permille = reader
        .u16()
        .map_err(|_| DtnError::InvalidEncoding("truncated contact reliability"))?;
    let guard_ms = reader
        .u64()
        .map_err(|_| DtnError::InvalidEncoding("truncated contact guard"))?;
    Contact::new(
        peer,
        start,
        end,
        rate_up_bps,
        rate_down_bps,
        delay_ms,
        jitter_ms,
        cost,
        reliability_permille,
        guard_ms,
    )
    .map_err(|_| DtnError::InvalidEncoding("invalid encoded contact"))
}

/// Decodes a UTF-8 string field.
fn decode_string(reader: &mut WireReader<'_>) -> Result<String, DtnError> {
    let bytes = reader
        .bytes()
        .map_err(|_| DtnError::InvalidEncoding("truncated string field"))?;
    String::from_utf8(bytes).map_err(|_| DtnError::InvalidEncoding("invalid UTF-8 string field"))
}

/// Builds the canonical signed plan payload.
fn plan_payload(
    version: u32,
    plan_id: &str,
    provenance: &PlanProvenance,
    issuer: &DidKey,
    contacts: &[Contact],
) -> Result<Vec<u8>, DtnError> {
    let mut out = Vec::new();
    out.extend_from_slice(CONTACT_PLAN_DOMAIN);
    put_u32(&mut out, version);
    put_bytes(&mut out, plan_id.as_bytes())?;
    encode_provenance(&mut out, provenance)?;
    put_bytes(&mut out, issuer.to_did_string().as_bytes())?;
    let count = u32::try_from(contacts.len())
        .map_err(|_| DtnError::InvalidEncoding("too many contacts"))?;
    put_u32(&mut out, count);
    for contact in contacts {
        encode_contact(&mut out, contact)?;
    }
    Ok(out)
}
