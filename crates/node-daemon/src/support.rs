// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Daemon support-inbox runtime with atomic persistence.
#![allow(
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    clippy::needless_pass_by_value,
    reason = "support runtime wraps persisted policy state and filesystem error mapping"
)]

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use std::fs;
use std::path::{Path, PathBuf};

use net_crypto::hash::sha384;
use net_support::{
    ReaderCapability, SignedSupportInvite, StoredSupportBundle, SupportBundleGrant, SupportError,
    SupportId, SupportInbox, SupportInboxSummary, SupportScope, SupportSubmission,
    SupportTransportError,
};
use serde::{Deserialize, Serialize};

use crate::error::DaemonError;

/// Persisted support-inbox state file name.
pub const SUPPORT_INBOX_FILE_NAME: &str = "support-inbox.json";
/// Directory for stored encrypted support package bytes.
pub const SUPPORT_PACKAGES_DIR_NAME: &str = "support-packages";
const SUPPORT_INBOX_VERSION: u32 = 1;
const MAX_SUPPORT_INBOX_BYTES: u64 = 8 * 1024 * 1024;
const MAX_SUPPORT_PACKAGE_BYTES: u64 = 16 * 1024 * 1024;
const SUPPORT_ID_DOMAIN: &[u8] = b"quantlinks.support.inbox.v1";

/// Daemon support inbox with persistence and read/respond wrappers.
#[derive(Debug)]
pub struct SupportRuntime {
    path: Option<PathBuf>,
    inbox: SupportInbox,
    packages: BTreeMap<SupportId, Vec<u8>>,
}

#[derive(Debug, Serialize, Deserialize)]
struct PersistedSupportInbox {
    version: u32,
    inbox: SupportInbox,
}

impl SupportRuntime {
    /// Opens the support inbox, restoring persisted state when present.
    pub fn open(state_dir: Option<&Path>) -> Result<Self, DaemonError> {
        let inbox_id = derive_inbox_id(state_dir);
        let Some(dir) = state_dir else {
            let inbox = SupportInbox::new(inbox_id, MAX_SUPPORT_PACKAGE_BYTES)
                .map_err(|error| DaemonError::Journal(error.to_string()))?;
            return Ok(Self {
                path: None,
                inbox,
                packages: BTreeMap::new(),
            });
        };
        fs::create_dir_all(dir).map_err(|error| {
            DaemonError::Journal(format!("cannot create support inbox dir: {error}"))
        })?;
        let path = dir.join(SUPPORT_INBOX_FILE_NAME);
        if path.exists() {
            let metadata = fs::metadata(&path).map_err(|error| {
                DaemonError::Journal(format!("cannot inspect support inbox: {error}"))
            })?;
            if metadata.len() > MAX_SUPPORT_INBOX_BYTES {
                return Err(DaemonError::Journal(String::from(
                    "support inbox state exceeds size limit",
                )));
            }
            let bytes = fs::read(&path).map_err(|error| {
                DaemonError::Journal(format!("cannot read support inbox: {error}"))
            })?;
            let stored: PersistedSupportInbox =
                serde_json::from_slice(&bytes).map_err(|error| {
                    DaemonError::Journal(format!("support inbox state is malformed: {error}"))
                })?;
            if stored.version != SUPPORT_INBOX_VERSION {
                return Err(DaemonError::Journal(format!(
                    "unsupported support inbox version {}",
                    stored.version
                )));
            }
            return Ok(Self {
                path: Some(path),
                inbox: stored.inbox,
                packages: BTreeMap::new(),
            });
        }
        let inbox = SupportInbox::new(inbox_id, MAX_SUPPORT_PACKAGE_BYTES)
            .map_err(|error| DaemonError::Journal(error.to_string()))?;
        Ok(Self {
            path: Some(path),
            inbox,
            packages: BTreeMap::new(),
        })
    }

    /// Returns the stable inbox identifier.
    #[must_use]
    pub const fn inbox_id(&self) -> SupportId {
        self.inbox.id
    }

    /// Exports a signed invite wire message for one stored invite.
    pub fn signed_invite(
        &self,
        id: SupportId,
        owner_identity: &net_crypto::SignatureKeyPair,
    ) -> Result<SignedSupportInvite, DaemonError> {
        let invite = self
            .inbox
            .invite(id)
            .cloned()
            .ok_or_else(|| DaemonError::Operation(String::from("unknown support invite id")))?;
        SignedSupportInvite::create(invite, owner_identity)
            .map_err(|error: SupportTransportError| DaemonError::Operation(error.to_string()))
    }

    /// Returns summary counts for diagnostics/API/UI.
    #[must_use]
    pub fn summary(&self, now_ms: u64) -> SupportInboxSummary {
        self.inbox.summary(now_ms)
    }

    /// Issues one invite for a named recipient reader.
    pub fn create_invite(
        &mut self,
        id: SupportId,
        recipient: SupportId,
        verification_code: u32,
        expires_at_ms: u64,
        now_ms: u64,
    ) -> Result<(), DaemonError> {
        let _invite = self
            .inbox
            .create_invite(id, recipient, verification_code, expires_at_ms, now_ms)
            .map_err(support_error)?;
        self.persist()
    }

    /// Issues or replaces an owner-controlled reader capability.
    pub fn authorize_reader(
        &mut self,
        reader: SupportId,
        scopes: BTreeSet<SupportScope>,
        expires_at_ms: u64,
        now_ms: u64,
    ) -> Result<ReaderCapability, DaemonError> {
        let capability = self
            .inbox
            .authorize_reader(reader, scopes, expires_at_ms, now_ms)
            .map_err(support_error)?;
        self.persist()?;
        Ok(capability)
    }

    /// Revokes a reader immediately.
    pub fn revoke_reader(&mut self, reader: SupportId) -> Result<(), DaemonError> {
        self.inbox.revoke_reader(reader);
        self.persist()
    }

    /// Submits a bundle using an invite and one-bundle grant.
    pub fn submit_bundle(
        &mut self,
        invite_id: SupportId,
        grant: SupportBundleGrant,
        now_ms: u64,
    ) -> Result<SupportId, DaemonError> {
        let bundle_id = self
            .inbox
            .submit_bundle(invite_id, grant, now_ms)
            .map_err(support_error)?;
        self.persist()?;
        Ok(bundle_id)
    }

    /// Verifies a signed support submission, admits its grant, and stores the
    /// encrypted package bytes durably for authorized reads.
    pub fn submit_support_submission(
        &mut self,
        invite_id: SupportId,
        submission: SupportSubmission,
        now_ms: u64,
    ) -> Result<SupportId, DaemonError> {
        if submission.invite_id != invite_id {
            return Err(DaemonError::Operation(String::from(
                "support submission invite id mismatch",
            )));
        }
        if u64::try_from(submission.package.len()).unwrap_or(u64::MAX) > MAX_SUPPORT_PACKAGE_BYTES {
            return Err(DaemonError::Operation(String::from(
                "support package exceeds inbox size limit",
            )));
        }
        let grant = submission
            .verify(now_ms)
            .map_err(|error| DaemonError::Operation(error.to_string()))?;
        let bundle_id = self
            .inbox
            .submit_bundle(invite_id, grant, now_ms)
            .map_err(support_error)?;
        self.store_package(bundle_id, &submission.package)?;
        self.persist()?;
        Ok(bundle_id)
    }

    /// Consumes one authorized agent read and returns the encrypted package
    /// bytes along with bundle metadata.
    pub fn read_bundle_package_as_agent(
        &mut self,
        reader: SupportId,
        bundle_id: SupportId,
        now_ms: u64,
    ) -> Result<(StoredSupportBundle, Vec<u8>), DaemonError> {
        let bundle = self.read_bundle_as_agent(reader, bundle_id, now_ms)?;
        let package = self.load_package(bundle_id)?;
        Ok((bundle, package))
    }

    fn package_path(&self, bundle_id: SupportId) -> Option<PathBuf> {
        let state_dir = self.path.as_ref()?.parent()?;
        Some(
            state_dir
                .join(SUPPORT_PACKAGES_DIR_NAME)
                .join(format!("{bundle_id}.bin")),
        )
    }

    fn store_package(&mut self, bundle_id: SupportId, bytes: &[u8]) -> Result<(), DaemonError> {
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_SUPPORT_PACKAGE_BYTES {
            return Err(DaemonError::Operation(String::from(
                "support package exceeds inbox size limit",
            )));
        }
        if let Some(path) = self.package_path(bundle_id) {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|error| {
                    DaemonError::Journal(format!("cannot create support package dir: {error}"))
                })?;
            }
            let temp = path.with_extension("tmp");
            write_owner_only_file(&temp, bytes).map_err(|error| {
                DaemonError::Journal(format!("cannot write support package: {error}"))
            })?;
            if fs::rename(&temp, &path).is_err() {
                let _removed = fs::remove_file(&path);
                fs::rename(&temp, &path).map_err(|error| {
                    DaemonError::Journal(format!("cannot replace support package: {error}"))
                })?;
            }
        } else {
            let _previous = self.packages.insert(bundle_id, bytes.to_vec());
        }
        Ok(())
    }

    pub(crate) const fn inbox(&self) -> &SupportInbox {
        &self.inbox
    }

    pub(crate) fn revoke_invite(&mut self, id: SupportId) -> Result<(), DaemonError> {
        self.inbox.revoke_invite(id);
        self.persist()
    }

    pub(crate) fn load_package(&self, bundle_id: SupportId) -> Result<Vec<u8>, DaemonError> {
        if let Some(path) = self.package_path(bundle_id) {
            let metadata = fs::metadata(&path).map_err(|error| {
                DaemonError::Journal(format!("cannot inspect support package: {error}"))
            })?;
            if metadata.len() > MAX_SUPPORT_PACKAGE_BYTES {
                return Err(DaemonError::Journal(String::from(
                    "support package exceeds size limit",
                )));
            }
            return fs::read(&path).map_err(|error| {
                DaemonError::Journal(format!("cannot read support package: {error}"))
            });
        }
        self.packages
            .get(&bundle_id)
            .cloned()
            .ok_or_else(|| DaemonError::Journal(String::from("support package is unavailable")))
    }

    /// Lists visible bundle metadata for an authorized reader.
    pub fn list_bundles(
        &self,
        reader: SupportId,
        now_ms: u64,
    ) -> Result<Vec<StoredSupportBundle>, SupportError> {
        Ok(self
            .inbox
            .list_bundles(reader, now_ms)?
            .into_iter()
            .cloned()
            .collect())
    }

    /// Reads/consumes one bundle for an authorized reader or agent.
    pub fn read_bundle_as_agent(
        &mut self,
        reader: SupportId,
        bundle_id: SupportId,
        now_ms: u64,
    ) -> Result<StoredSupportBundle, DaemonError> {
        let bundle = self
            .inbox
            .read_bundle(reader, bundle_id, now_ms)
            .map_err(support_error)?
            .clone();
        self.persist()?;
        Ok(bundle)
    }

    /// Authorizes a reply/follow-up action with `Respond` scope.
    pub fn authorize_respond(&self, reader: SupportId, now_ms: u64) -> Result<(), SupportError> {
        self.inbox.authorize_respond(reader, now_ms)
    }

    fn persist(&self) -> Result<(), DaemonError> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let stored = PersistedSupportInbox {
            version: SUPPORT_INBOX_VERSION,
            inbox: self.inbox.clone(),
        };
        let bytes = serde_json::to_vec_pretty(&stored).map_err(|error| {
            DaemonError::Journal(format!("cannot encode support inbox: {error}"))
        })?;
        let temp = path.with_extension("tmp");
        write_owner_only_file(&temp, &bytes).map_err(|error| {
            DaemonError::Journal(format!("cannot write support inbox: {error}"))
        })?;
        if fs::rename(&temp, path).is_err() {
            let _removed = fs::remove_file(path);
            fs::rename(&temp, path).map_err(|error| {
                DaemonError::Journal(format!("cannot replace support inbox: {error}"))
            })?;
        }
        Ok(())
    }
}

/// Writes support state with owner-only creation permissions.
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

fn derive_inbox_id(state_dir: Option<&Path>) -> SupportId {
    let mut input = Vec::from(SUPPORT_ID_DOMAIN);
    if let Some(dir) = state_dir {
        input.extend_from_slice(dir.to_string_lossy().as_bytes());
    }
    let digest = sha384(&input).unwrap_or([0_u8; 48]);
    let mut id = [0_u8; 16];
    if let (Some(source), Some(target)) = (digest.get(..16), Some(&mut id[..])) {
        target.copy_from_slice(source);
    }
    SupportId::from_bytes(id)
}

fn support_error(error: SupportError) -> DaemonError {
    DaemonError::Operation(error.to_string())
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::arithmetic_side_effects,
        clippy::disallowed_methods,
        reason = "support runtime tests use fixed ids and temporary state directories"
    )]

    use super::*;
    use net_support::SupportBundleGrant;

    fn id(byte: u8) -> SupportId {
        SupportId::from_bytes([byte; 16])
    }

    fn grant(recipient: SupportId, bundle: u8) -> SupportBundleGrant {
        SupportBundleGrant {
            id: id(50),
            bundle_id: id(bundle),
            inbox: derive_inbox_id(None),
            recipient,
            sender: id(9),
            package_digest: [7; 48],
            package_size: 1_024,
            expires_at_ms: 50_000,
            one_time: true,
            revoked: false,
        }
    }

    #[test]
    fn persists_inbox_and_enforces_agent_scopes() {
        static NEXT_DIR: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
        let sequence = NEXT_DIR.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "quantlinks-support-{}-{sequence}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let mut runtime = SupportRuntime::open(Some(&dir)).unwrap();
        let inbox_id = runtime.inbox_id();
        let agent = id(2);
        let mut scopes = BTreeSet::new();
        scopes.insert(SupportScope::List);
        scopes.insert(SupportScope::Read);
        runtime
            .authorize_reader(agent, scopes, 10_000, 100)
            .unwrap();
        runtime
            .create_invite(id(3), agent, 123_456, 10_000, 100)
            .unwrap();
        let mut bundle_grant = grant(agent, 4);
        bundle_grant.inbox = inbox_id;
        let bundle_id = runtime.submit_bundle(id(3), bundle_grant, 200).unwrap();
        let summary = runtime.summary(300);
        assert_eq!(summary.pending_bundles, 1);
        assert_eq!(summary.authorized_readers, 1);
        assert_eq!(summary.active_invites, 0);
        drop(runtime);

        let mut reopened = SupportRuntime::open(Some(&dir)).unwrap();
        assert_eq!(reopened.inbox_id(), inbox_id);
        let listed = reopened.list_bundles(agent, 300).unwrap();
        assert_eq!(listed.len(), 1);
        let read = reopened
            .read_bundle_as_agent(agent, bundle_id, 300)
            .unwrap();
        assert_eq!(read.read_by, Some(agent));
        assert!(
            reopened
                .read_bundle_as_agent(agent, bundle_id, 301)
                .is_err()
        );
        assert!(reopened.authorize_respond(agent, 300).is_err());
        reopened.revoke_reader(agent).unwrap();
        assert!(reopened.list_bundles(agent, 302).is_err());
        let _removed = fs::remove_dir_all(&dir);
    }
    #[test]
    fn persists_signed_bundle_packages_and_serves_authorized_agent_reads() {
        use net_crypto::{AwsLcProvider, Provider, Suite, identity_from_seed};
        use net_support::{SupportPackage, SupportSubmission, support_package_digest};

        static NEXT_DIR: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
        let sequence = NEXT_DIR.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "quantlinks-support-package-{}-{sequence}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let mut runtime = SupportRuntime::open(Some(&dir)).unwrap();
        let inbox_id = runtime.inbox_id();
        let random_id = || SupportId::from_bytes(net_crypto::random_array::<16>().unwrap());
        let agent = random_id();
        let invite_id = random_id();
        let bundle_id = random_id();
        let sender_key = identity_from_seed(&[7_u8; 32]).unwrap();
        let sender_id = SupportId::from_identity_public_key(sender_key.public_key().as_bytes());
        let grant_id = random_id();
        let mut scopes = BTreeSet::new();
        scopes.insert(SupportScope::List);
        scopes.insert(SupportScope::Read);
        runtime
            .authorize_reader(agent, scopes, 100_000, 100)
            .unwrap();
        runtime
            .create_invite(invite_id, agent, 123_456, 100_000, 100)
            .unwrap();
        let recipient_kem = AwsLcProvider::new().kem_generate(&Suite::V1).unwrap();
        let package = SupportPackage::seal(
            &sender_key,
            bundle_id,
            inbox_id,
            sender_id,
            agent,
            recipient_kem.public_key().as_bytes(),
            200,
            90_000,
            b"private support bundle bytes",
        )
        .unwrap();
        let package_bytes = package.encode().unwrap();
        let digest = support_package_digest(&package_bytes).unwrap();
        let grant = SupportBundleGrant {
            id: grant_id,
            bundle_id,
            inbox: inbox_id,
            recipient: agent,
            sender: sender_id,
            package_digest: digest,
            package_size: u64::try_from(package_bytes.len()).unwrap(),
            expires_at_ms: 90_000,
            one_time: true,
            revoked: false,
        };
        let submission =
            SupportSubmission::create(invite_id, grant, package_bytes.clone(), &sender_key)
                .unwrap();
        let submitted = runtime
            .submit_support_submission(invite_id, submission, 300)
            .unwrap();
        assert_eq!(submitted, bundle_id);
        assert_eq!(runtime.summary(400).pending_bundles, 1);
        drop(runtime);

        let mut reopened = SupportRuntime::open(Some(&dir)).unwrap();
        let (bundle, stored_package) = reopened
            .read_bundle_package_as_agent(agent, bundle_id, 500)
            .unwrap();
        assert_eq!(bundle.bundle_id, bundle_id);
        assert_eq!(stored_package, package_bytes);
        assert!(
            reopened
                .read_bundle_package_as_agent(agent, bundle_id, 501)
                .is_err()
        );
        let _removed = fs::remove_dir_all(&dir);
    }
}
