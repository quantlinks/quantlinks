// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-support`: private support-inbox policy core.
//!
//! A support inbox has two independent permissions:
//!
//! - submission uses a signed/expiring inbox invite plus a one-bundle grant
//!   from the sender naming a specific recipient reader;
//! - reading uses an owner-issued reader capability with explicit scopes
//!   (`list`, `read`, `respond`, `delete`), expiry, and immediate revocation.
//!
//! Bundle contents are treated as opaque untrusted bytes by this crate. A
//! read-only agent capability cannot reply, reconfigure, or delete anything.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::missing_errors_doc,
    clippy::missing_docs_in_private_items,
    clippy::module_name_repetitions,
    clippy::suspicious_operation_groupings,
    clippy::missing_const_for_fn,
    clippy::shadow_unrelated,
    clippy::collapsible_if,
    clippy::assert_is_empty,
    clippy::multiple_crate_versions,
    clippy::as_conversions,
    clippy::indexing_slicing,
    reason = "support policy IDs and wire records are explicit; hex decoding is fixed-width and bounded"
)]

extern crate alloc;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use serde::{Deserialize, Serialize};

pub mod package;
pub mod transport;

pub use package::{
    MAX_SUPPORT_PACKAGE_BYTES, MAX_SUPPORT_PACKAGE_CHUNKS, OpenedSupportPackage,
    SUPPORT_PACKAGE_CHUNK_BYTES, SUPPORT_PACKAGE_VERSION, SupportCryptoError, SupportPackage,
    SupportPackageManifest, support_package_digest,
};
pub use transport::{
    MAX_SUPPORT_TRANSPORT_BYTES, SUPPORT_TRANSPORT_VERSION, SignedSupportGrant,
    SignedSupportInvite, SupportSubmission, SupportTransportError, SupportTransportMessage,
    prepare_share_submission,
};

/// Maximum accepted support bundle bytes.
pub const MAX_SUPPORT_BUNDLE_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum active inbox invites.
pub const MAX_INVITES: usize = 32;
/// Maximum active sender grants/bundles.
pub const MAX_BUNDLES: usize = 64;
/// Maximum authorized readers.
pub const MAX_READERS: usize = 32;
/// Length of opaque IDs and digests' associated identifiers.
pub const ID_BYTES: usize = 16;

/// Opaque 128-bit support identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SupportId([u8; ID_BYTES]);

impl SupportId {
    /// Creates an identifier from raw bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; ID_BYTES]) -> Self {
        Self(bytes)
    }

    /// Returns raw identifier bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; ID_BYTES] {
        &self.0
    }

    /// Derives a support identifier from an ML-DSA-87 identity public key.
    #[must_use]
    pub fn from_identity_public_key(public_key: &[u8]) -> Self {
        let mut input = Vec::from(b"quantlinks.support.identity.v1".as_slice());
        input.extend_from_slice(public_key);
        let digest = net_crypto::hash::sha384(&input).unwrap_or([0_u8; 48]);
        let mut id = [0_u8; ID_BYTES];
        if let (Some(source), Some(target)) = (digest.get(..ID_BYTES), id.get_mut(..)) {
            target.copy_from_slice(source);
        }
        Self(id)
    }
}

/// Derives the six-digit verification code both sides compare for an inbox.
///
/// The code depends only on the inbox identifier and the identity key that
/// signs its invites, so a sender can recompute it from a signed invite.
#[must_use]
pub fn inbox_verification_code(inbox: SupportId, identity_public_key: &[u8]) -> u32 {
    let mut input = Vec::from(b"quantlinks.support.code.v1".as_slice());
    input.extend_from_slice(inbox.as_bytes());
    input.extend_from_slice(identity_public_key);
    let digest = net_crypto::hash::sha384(&input).unwrap_or([0_u8; 48]);
    let mut wide = [0_u8; 8];
    wide.copy_from_slice(&digest[..8]);
    let value = u64::from_be_bytes(wide).checked_rem(900_000).unwrap_or(0);
    u32::try_from(value).unwrap_or(0).saturating_add(100_000)
}

impl Serialize for SupportId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for SupportId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        if text.len() != ID_BYTES.saturating_mul(2) {
            return Err(serde::de::Error::custom(
                "support id must be 32 hex characters",
            ));
        }
        let bytes = text.as_bytes();
        let mut out = [0_u8; ID_BYTES];
        for (index, slot) in out.iter_mut().enumerate() {
            let pair = bytes
                .get(index.saturating_mul(2)..index.saturating_mul(2).saturating_add(2))
                .ok_or_else(|| serde::de::Error::custom("truncated support id"))?;
            let high = (pair[0] as char)
                .to_digit(16)
                .ok_or_else(|| serde::de::Error::custom("invalid support id"))?;
            let low = (pair[1] as char)
                .to_digit(16)
                .ok_or_else(|| serde::de::Error::custom("invalid support id"))?;
            *slot = u8::try_from((high << 4) | low)
                .map_err(|_| serde::de::Error::custom("invalid support id"))?;
        }
        Ok(Self(out))
    }
}

impl fmt::Display for SupportId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(formatter, "{byte:02x}")?;
        }
        Ok(())
    }
}

/// Reader capability scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SupportScope {
    /// List summaries of bundles in the inbox.
    List,
    /// Read/decrypt an authorized bundle (may consume a one-time grant).
    Read,
    /// Send a reply or follow-up action.
    Respond,
    /// Delete or otherwise mutate inbox state.
    Delete,
}

/// Owner-issued reader capability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReaderCapability {
    /// Authorized reader identity.
    pub reader: SupportId,
    /// Inbox this capability applies to.
    pub inbox: SupportId,
    /// Granted scopes.
    pub scopes: BTreeSet<SupportScope>,
    /// Expiry timestamp in milliseconds.
    pub expires_at_ms: u64,
    /// Revocation latch managed by the inbox owner.
    pub revoked: bool,
}

impl ReaderCapability {
    /// Returns whether the capability currently permits `scope`.
    #[must_use]
    pub fn permits(&self, scope: SupportScope, now_ms: u64) -> bool {
        !self.revoked && now_ms < self.expires_at_ms && self.scopes.contains(&scope)
    }
}

/// Signed/expiring invite allowing one sender to submit a bundle to a named
/// recipient reader in the inbox.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SupportInvite {
    /// Invite identifier.
    pub id: SupportId,
    /// Target inbox.
    pub inbox: SupportId,
    /// Recipient reader the sender is expected to grant access to.
    pub recipient: SupportId,
    /// Short verification code shown out of band for key confirmation.
    pub verification_code: u32,
    /// Expiry timestamp in milliseconds.
    pub expires_at_ms: u64,
    /// Revocation latch.
    pub revoked: bool,
    /// Whether this invite was consumed.
    pub used: bool,
}

/// Sender-authorized grant for one bundle and one recipient.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SupportBundleGrant {
    /// Grant identifier.
    pub id: SupportId,
    /// Bundle identifier.
    pub bundle_id: SupportId,
    /// Target inbox.
    pub inbox: SupportId,
    /// Recipient reader allowed to fetch the bundle.
    pub recipient: SupportId,
    /// Sender identity.
    pub sender: SupportId,
    /// SHA-384 digest of the encrypted package bytes.
    #[serde(with = "digest_serde")]
    pub package_digest: [u8; 48],
    /// Encrypted package size in bytes.
    pub package_size: u64,
    /// Expiry timestamp in milliseconds.
    pub expires_at_ms: u64,
    /// Whether only one successful read is permitted.
    pub one_time: bool,
    /// Revocation latch.
    pub revoked: bool,
}

/// Stored bundle metadata and read state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredSupportBundle {
    /// Bundle identifier.
    pub bundle_id: SupportId,
    /// Grant that admitted the bundle.
    pub grant_id: SupportId,
    /// Sender identity.
    pub sender: SupportId,
    /// Intended recipient.
    pub recipient: SupportId,
    /// SHA-384 digest of package bytes.
    #[serde(with = "digest_serde")]
    pub package_digest: [u8; 48],
    /// Package byte size.
    pub package_size: u64,
    /// Whether the grant was one-time.
    pub one_time: bool,
    /// Reader that consumed the bundle, if any.
    pub read_by: Option<SupportId>,
    /// Revocation latch.
    pub revoked: bool,
}

/// Bounded support inbox summary for diagnostics/UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SupportInboxSummary {
    /// Total pending/unconsumed bundles that are not revoked.
    pub pending_bundles: usize,
    /// Active, unexpired, unused invites.
    pub active_invites: usize,
    /// Active, unexpired, unrevoked reader capabilities.
    pub authorized_readers: usize,
}

/// Support inbox and reader authorization error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SupportError {
    /// Invite missing, expired, revoked, or already used.
    InvalidInvite,
    /// Grant does not match the invite, inbox, recipient, or size limits.
    InvalidGrant,
    /// Reader capability is missing, expired, revoked, or lacks a scope.
    Unauthorized,
    /// Bundle was already consumed under a one-time grant.
    AlreadyRead,
    /// Bundle is missing or not addressed to this reader.
    BundleUnavailable,
    /// Identifier or capability field is malformed.
    InvalidField,
}

impl fmt::Display for SupportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInvite => write!(formatter, "support invite is invalid or expired"),
            Self::InvalidGrant => write!(formatter, "support bundle grant is invalid"),
            Self::Unauthorized => write!(formatter, "support reader is not authorized"),
            Self::AlreadyRead => write!(formatter, "support bundle was already read"),
            Self::BundleUnavailable => write!(formatter, "support bundle is unavailable"),
            Self::InvalidField => write!(formatter, "support field is invalid"),
        }
    }
}

impl core::error::Error for SupportError {}

/// In-memory support inbox policy state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SupportInbox {
    /// Inbox identifier.
    pub id: SupportId,
    invites: BTreeMap<SupportId, SupportInvite>,
    readers: BTreeMap<SupportId, ReaderCapability>,
    bundles: BTreeMap<SupportId, StoredSupportBundle>,
    grants: BTreeMap<SupportId, SupportBundleGrant>,
    max_bundle_bytes: u64,
}

impl SupportInbox {
    /// Creates an empty support inbox with a bounded bundle size.
    ///
    /// # Errors
    ///
    /// Returns an invalid-field error for a zero or oversized byte limit.
    pub fn new(id: SupportId, max_bundle_bytes: u64) -> Result<Self, SupportError> {
        if max_bundle_bytes == 0 || max_bundle_bytes > MAX_SUPPORT_BUNDLE_BYTES {
            return Err(SupportError::InvalidField);
        }
        Ok(Self {
            id,
            invites: BTreeMap::new(),
            readers: BTreeMap::new(),
            bundles: BTreeMap::new(),
            grants: BTreeMap::new(),
            max_bundle_bytes,
        })
    }

    /// Issues one invite for a named recipient.
    ///
    /// # Errors
    ///
    /// Returns an invalid-field error for a zero/overlong expiry or exhausted
    /// invite capacity.
    pub fn create_invite(
        &mut self,
        id: SupportId,
        recipient: SupportId,
        verification_code: u32,
        expires_at_ms: u64,
        now_ms: u64,
    ) -> Result<SupportInvite, SupportError> {
        self.prune_inactive(now_ms);
        if expires_at_ms <= now_ms || self.active_invite_count(now_ms) >= MAX_INVITES {
            return Err(SupportError::InvalidField);
        }
        let invite = SupportInvite {
            id,
            inbox: self.id,
            recipient,
            verification_code,
            expires_at_ms,
            revoked: false,
            used: false,
        };
        let _previous = self.invites.insert(id, invite.clone());
        Ok(invite)
    }

    /// Returns one stored invite by id.
    #[must_use]
    pub fn invite(&self, id: SupportId) -> Option<&SupportInvite> {
        self.invites.get(&id)
    }

    /// Returns every stored invite.
    pub fn invites(&self) -> impl Iterator<Item = &SupportInvite> {
        self.invites.values()
    }

    /// Returns every stored reader capability.
    pub fn readers(&self) -> impl Iterator<Item = &ReaderCapability> {
        self.readers.values()
    }

    /// Revokes an invite so no new submission can use it.
    pub fn revoke_invite(&mut self, id: SupportId) {
        if let Some(invite) = self.invites.get_mut(&id) {
            invite.revoked = true;
        }
    }

    /// Owner-issues a reader capability with explicit scopes and expiry.
    ///
    /// # Errors
    ///
    /// Returns an invalid-field error for empty scopes, non-future expiry, or
    /// exhausted reader capacity.
    pub fn authorize_reader(
        &mut self,
        reader: SupportId,
        scopes: BTreeSet<SupportScope>,
        expires_at_ms: u64,
        now_ms: u64,
    ) -> Result<ReaderCapability, SupportError> {
        self.prune_inactive(now_ms);
        let replacing = self.readers.contains_key(&reader);
        if scopes.is_empty()
            || expires_at_ms <= now_ms
            || (!replacing && self.active_reader_count(now_ms) >= MAX_READERS)
        {
            return Err(SupportError::InvalidField);
        }
        let capability = ReaderCapability {
            reader,
            inbox: self.id,
            scopes,
            expires_at_ms,
            revoked: false,
        };
        let _previous = self.readers.insert(reader, capability.clone());
        Ok(capability)
    }

    /// Immediately revokes all access for a reader.
    pub fn revoke_reader(&mut self, reader: SupportId) {
        if let Some(capability) = self.readers.get_mut(&reader) {
            capability.revoked = true;
        }
    }

    /// Checks that `reader` currently holds `scope` for this inbox.
    ///
    /// # Errors
    ///
    /// Returns unauthorized for a missing, expired, revoked, wrong-inbox, or
    /// insufficiently scoped capability.
    pub fn require_reader(
        &self,
        reader: SupportId,
        scope: SupportScope,
        now_ms: u64,
    ) -> Result<&ReaderCapability, SupportError> {
        let capability = self
            .readers
            .get(&reader)
            .ok_or(SupportError::Unauthorized)?;
        if capability.inbox != self.id || !capability.permits(scope, now_ms) {
            return Err(SupportError::Unauthorized);
        }
        Ok(capability)
    }

    /// Submits one bundle using a valid invite and sender grant.
    ///
    /// # Errors
    ///
    /// Returns invalid-invite, invalid-grant, or capacity errors. The invite is
    /// consumed only after all grant checks pass.
    pub fn submit_bundle(
        &mut self,
        invite_id: SupportId,
        grant: SupportBundleGrant,
        now_ms: u64,
    ) -> Result<SupportId, SupportError> {
        self.prune_inactive(now_ms);
        let active_bundles = self.active_bundle_count(now_ms);
        let Some(invite) = self.invites.get_mut(&invite_id) else {
            return Err(SupportError::InvalidInvite);
        };
        if invite.revoked || invite.used || now_ms >= invite.expires_at_ms {
            return Err(SupportError::InvalidInvite);
        }
        if grant.inbox != self.id
            || grant.recipient != invite.recipient
            || grant.revoked
            || now_ms >= grant.expires_at_ms
            || grant.package_size == 0
            || grant.package_size > self.max_bundle_bytes
            || active_bundles >= MAX_BUNDLES
            || self.bundles.contains_key(&grant.bundle_id)
        {
            return Err(SupportError::InvalidGrant);
        }
        invite.used = true;
        let bundle = StoredSupportBundle {
            bundle_id: grant.bundle_id,
            grant_id: grant.id,
            sender: grant.sender,
            recipient: grant.recipient,
            package_digest: grant.package_digest,
            package_size: grant.package_size,
            one_time: grant.one_time,
            read_by: None,
            revoked: false,
        };
        let bundle_id = bundle.bundle_id;
        let _previous = self.grants.insert(grant.id, grant);
        let _previous = self.bundles.insert(bundle_id, bundle);
        Ok(bundle_id)
    }

    /// Lists bundle metadata visible to a reader with `List` scope.
    ///
    /// # Errors
    ///
    /// Returns unauthorized if the reader lacks list access.
    pub fn list_bundles(
        &self,
        reader: SupportId,
        now_ms: u64,
    ) -> Result<Vec<&StoredSupportBundle>, SupportError> {
        let _capability = self.require_reader(reader, SupportScope::List, now_ms)?;
        Ok(self
            .bundles
            .values()
            .filter(|bundle| {
                !bundle.revoked
                    && bundle.recipient == reader
                    && !(bundle.one_time && bundle.read_by.is_some())
            })
            .collect())
    }

    /// Reads/consumes one bundle for an authorized recipient.
    ///
    /// Requires `Read` scope. A one-time bundle can be read once; subsequent
    /// attempts return [`SupportError::AlreadyRead`]. A revoked grant returns
    /// [`SupportError::Unauthorized`].
    ///
    /// # Errors
    ///
    /// Returns authorization, already-read, or unavailable errors.
    pub fn read_bundle(
        &mut self,
        reader: SupportId,
        bundle_id: SupportId,
        now_ms: u64,
    ) -> Result<&StoredSupportBundle, SupportError> {
        let _capability = self.require_reader(reader, SupportScope::Read, now_ms)?;
        let bundle = self
            .bundles
            .get_mut(&bundle_id)
            .ok_or(SupportError::BundleUnavailable)?;
        if bundle.recipient != reader || bundle.revoked {
            return Err(SupportError::BundleUnavailable);
        }
        if let Some(grant) = self.grants.get(&bundle.grant_id) {
            if grant.revoked || now_ms >= grant.expires_at_ms {
                return Err(SupportError::Unauthorized);
            }
        }
        if bundle.one_time && bundle.read_by.is_some() {
            return Err(SupportError::AlreadyRead);
        }
        bundle.read_by = Some(reader);
        bundle_ref(&self.bundles, bundle_id, reader)
    }

    /// Authorizes a reply/follow-up action with `Respond` scope.
    ///
    /// # Errors
    ///
    /// Returns unauthorized for read-only or revoked capabilities.
    pub fn authorize_respond(&self, reader: SupportId, now_ms: u64) -> Result<(), SupportError> {
        let _capability = self.require_reader(reader, SupportScope::Respond, now_ms)?;
        Ok(())
    }

    /// Returns bounded summary counts for diagnostics/API/UI.
    #[must_use]
    pub fn summary(&self, now_ms: u64) -> SupportInboxSummary {
        SupportInboxSummary {
            pending_bundles: self
                .bundles
                .values()
                .filter(|bundle| {
                    !(bundle.revoked || (bundle.one_time && bundle.read_by.is_some()))
                        && self
                            .grants
                            .get(&bundle.grant_id)
                            .is_none_or(|grant| !grant.revoked && now_ms < grant.expires_at_ms)
                })
                .count(),
            active_invites: self
                .invites
                .values()
                .filter(|invite| !invite.used && !invite.revoked && now_ms < invite.expires_at_ms)
                .count(),
            authorized_readers: self
                .readers
                .values()
                .filter(|reader| !reader.revoked && now_ms < reader.expires_at_ms)
                .count(),
        }
    }

    /// Revokes a submitted bundle by id.
    pub fn revoke_bundle(&mut self, bundle_id: SupportId) {
        if let Some(bundle) = self.bundles.get_mut(&bundle_id) {
            bundle.revoked = true;
        }
    }

    /// Drops expired, used, and revoked inbox records.
    fn prune_inactive(&mut self, now_ms: u64) {
        self.invites
            .retain(|_, invite| !invite.used && !invite.revoked && now_ms < invite.expires_at_ms);
        self.readers
            .retain(|_, reader| !reader.revoked && now_ms < reader.expires_at_ms);
        let active_grants: BTreeSet<SupportId> = self
            .grants
            .iter()
            .filter(|(_, grant)| !grant.revoked && now_ms < grant.expires_at_ms)
            .map(|(id, _)| *id)
            .collect();
        self.bundles.retain(|_, bundle| {
            !(bundle.revoked || (bundle.one_time && bundle.read_by.is_some()))
                && active_grants.contains(&bundle.grant_id)
        });
        let live_grants: BTreeSet<SupportId> = self
            .bundles
            .values()
            .map(|bundle| bundle.grant_id)
            .collect();
        self.grants.retain(|id, grant| {
            live_grants.contains(id) && !grant.revoked && now_ms < grant.expires_at_ms
        });
    }

    /// Counts invites that are still usable.
    fn active_invite_count(&self, now_ms: u64) -> usize {
        self.invites
            .values()
            .filter(|invite| !invite.used && !invite.revoked && now_ms < invite.expires_at_ms)
            .count()
    }

    /// Counts reader capabilities that are still usable.
    fn active_reader_count(&self, now_ms: u64) -> usize {
        self.readers
            .values()
            .filter(|reader| !reader.revoked && now_ms < reader.expires_at_ms)
            .count()
    }

    /// Counts bundles that still occupy inbox capacity.
    fn active_bundle_count(&self, now_ms: u64) -> usize {
        self.bundles
            .values()
            .filter(|bundle| {
                !(bundle.revoked || (bundle.one_time && bundle.read_by.is_some()))
                    && self
                        .grants
                        .get(&bundle.grant_id)
                        .is_none_or(|grant| !grant.revoked && now_ms < grant.expires_at_ms)
            })
            .count()
    }
}

fn bundle_ref(
    bundles: &BTreeMap<SupportId, StoredSupportBundle>,
    bundle_id: SupportId,
    reader: SupportId,
) -> Result<&StoredSupportBundle, SupportError> {
    let bundle = bundles
        .get(&bundle_id)
        .ok_or(SupportError::BundleUnavailable)?;
    if bundle.recipient != reader {
        return Err(SupportError::BundleUnavailable);
    }
    Ok(bundle)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        reason = "support tests use fixed identifiers and explicit policy fixtures"
    )]

    use super::*;

    fn id(byte: u8) -> SupportId {
        SupportId::from_bytes([byte; ID_BYTES])
    }

    fn grant(inbox: SupportId, recipient: SupportId, bundle: u8) -> SupportBundleGrant {
        SupportBundleGrant {
            id: id(50),
            bundle_id: id(bundle),
            inbox,
            recipient,
            sender: id(9),
            package_digest: [7; 48],
            package_size: 1_024,
            expires_at_ms: 50_000,
            one_time: true,
            revoked: false,
        }
    }

    fn scopes(items: &[SupportScope]) -> BTreeSet<SupportScope> {
        items.iter().copied().collect()
    }

    #[test]
    fn invite_plus_grant_admits_one_bundle_and_consumes_invite() {
        let inbox_id = id(1);
        let recipient = id(2);
        let mut inbox = SupportInbox::new(inbox_id, 1_000_000).unwrap();
        let invite = inbox
            .create_invite(id(3), recipient, 123_456, 5_000, 100)
            .unwrap();
        let bad = grant(id(1), id(8), 4);
        assert_eq!(
            inbox.submit_bundle(invite.id, bad, 200),
            Err(SupportError::InvalidGrant)
        );
        assert!(!inbox.invites.get(&invite.id).unwrap().used);
        let bundle_id = inbox
            .submit_bundle(invite.id, grant(inbox_id, recipient, 4), 200)
            .unwrap();
        assert_eq!(bundle_id, id(4));
        assert!(inbox.invites.get(&invite.id).unwrap().used);
        assert_eq!(
            inbox.submit_bundle(invite.id, grant(inbox_id, recipient, 5), 201),
            Err(SupportError::InvalidInvite)
        );
    }

    #[test]
    fn reader_requires_explicit_scope_and_one_time_read() {
        let inbox_id = id(1);
        let reader = id(2);
        let mut inbox = SupportInbox::new(inbox_id, 1_000_000).unwrap();
        let _cap = inbox
            .authorize_reader(
                reader,
                scopes(&[SupportScope::List, SupportScope::Read]),
                5_000,
                100,
            )
            .unwrap();
        let invite = inbox.create_invite(id(3), reader, 1, 5_000, 100).unwrap();
        let bundle_id = inbox
            .submit_bundle(invite.id, grant(inbox_id, reader, 4), 200)
            .unwrap();
        assert_eq!(inbox.list_bundles(reader, 300).unwrap().len(), 1);
        assert_eq!(
            inbox.read_bundle(reader, bundle_id, 300).unwrap().read_by,
            Some(reader)
        );
        assert_eq!(
            inbox.read_bundle(reader, bundle_id, 301),
            Err(SupportError::AlreadyRead)
        );
        assert!(inbox.list_bundles(reader, 302).unwrap().is_empty());
        assert_eq!(
            inbox.authorize_respond(reader, 300),
            Err(SupportError::Unauthorized)
        );
        assert!(inbox.list_bundles(id(8), 300).is_err());
    }

    #[test]
    fn revocation_expiry_and_respond_scope_are_enforced() {
        let inbox_id = id(1);
        let agent = id(6);
        let mut inbox = SupportInbox::new(inbox_id, 1_000_000).unwrap();
        let _cap = inbox
            .authorize_reader(
                agent,
                scopes(&[
                    SupportScope::List,
                    SupportScope::Read,
                    SupportScope::Respond,
                ]),
                5_000,
                100,
            )
            .unwrap();
        assert!(inbox.authorize_respond(agent, 300).is_ok());
        assert!(inbox.list_bundles(agent, 5_000).is_err());
        inbox.revoke_reader(agent);
        assert!(inbox.authorize_respond(agent, 300).is_err());
        assert!(inbox.list_bundles(agent, 300).is_err());
    }

    #[test]
    fn owner_controls_revocation_and_expiry_of_pending_bundle() {
        let inbox_id = id(1);
        let reader = id(2);
        let mut inbox = SupportInbox::new(inbox_id, 1_000_000).unwrap();
        let _cap = inbox
            .authorize_reader(reader, scopes(&[SupportScope::Read]), 5_000, 100)
            .unwrap();
        let invite = inbox.create_invite(id(3), reader, 1, 5_000, 100).unwrap();
        let bundle_id = inbox
            .submit_bundle(invite.id, grant(inbox_id, reader, 4), 200)
            .unwrap();
        inbox.revoke_bundle(bundle_id);
        assert!(inbox.read_bundle(reader, bundle_id, 300).is_err());
    }

    #[test]
    fn capacity_counts_only_active_records_and_allows_reader_replace() {
        let inbox_id = id(1);
        let mut inbox = SupportInbox::new(inbox_id, 1_000_000).unwrap();
        for index in 0..MAX_READERS {
            let reader = SupportId::from_bytes([u8::try_from(index).unwrap(); ID_BYTES]);
            inbox
                .authorize_reader(reader, scopes(&[SupportScope::Read]), 1_000, 100)
                .unwrap();
        }
        let replacement = SupportId::from_bytes([0; ID_BYTES]);
        inbox
            .authorize_reader(
                replacement,
                scopes(&[SupportScope::List, SupportScope::Read]),
                5_000,
                200,
            )
            .unwrap();
        inbox
            .authorize_reader(id(90), scopes(&[SupportScope::Read]), 5_000, 1_000)
            .unwrap();
        assert_eq!(inbox.summary(1_000).authorized_readers, 2);

        for index in 0..MAX_INVITES {
            let invite_id = SupportId::from_bytes([u8::try_from(index + 1).unwrap(); ID_BYTES]);
            inbox.create_invite(invite_id, id(2), 1, 500, 100).unwrap();
        }
        inbox.create_invite(id(200), id(2), 1, 5_000, 500).unwrap();
        assert_eq!(inbox.summary(500).active_invites, 1);
    }
}

mod digest_serde {
    use alloc::vec::Vec;

    use serde::{Deserialize, Deserializer, Serializer};

    #[allow(
        unreachable_pub,
        clippy::redundant_pub_crate,
        reason = "serde with-path helper must be public inside a private module"
    )]
    pub(crate) fn serialize<S>(value: &[u8; 48], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.collect_seq(value.iter())
    }

    #[allow(
        unreachable_pub,
        clippy::redundant_pub_crate,
        reason = "serde with-path helper must be public inside a private module"
    )]
    pub(crate) fn deserialize<'de, D>(deserializer: D) -> Result<[u8; 48], D::Error>
    where
        D: Deserializer<'de>,
    {
        let bytes = Vec::<u8>::deserialize(deserializer)?;
        bytes
            .try_into()
            .map_err(|_| serde::de::Error::custom("digest must be 48 bytes"))
    }
}
