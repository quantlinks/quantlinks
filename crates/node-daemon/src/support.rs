//! Daemon support-inbox runtime with atomic persistence.
#![allow(
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    clippy::needless_pass_by_value,
    reason = "support runtime wraps persisted policy state and filesystem error mapping"
)]

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use std::fs;
use std::path::{Path, PathBuf};

use net_crypto::hash::sha384;
use net_support::{
    ReaderCapability, StoredSupportBundle, SupportBundleGrant, SupportError, SupportId,
    SupportInbox, SupportInboxSummary, SupportScope,
};
use serde::{Deserialize, Serialize};

use crate::error::DaemonError;

/// Persisted support-inbox state file name.
pub const SUPPORT_INBOX_FILE_NAME: &str = "support-inbox.json";
const SUPPORT_INBOX_VERSION: u32 = 1;
const MAX_SUPPORT_INBOX_BYTES: u64 = 8 * 1024 * 1024;
const MAX_SUPPORT_PACKAGE_BYTES: u64 = 16 * 1024 * 1024;
const SUPPORT_ID_DOMAIN: &[u8] = b"quantlinks.support.inbox.v1";

/// Daemon support inbox with persistence and read/respond wrappers.
#[derive(Debug)]
pub struct SupportRuntime {
    path: Option<PathBuf>,
    inbox: SupportInbox,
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
            return Ok(Self { path: None, inbox });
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
            });
        }
        let inbox = SupportInbox::new(inbox_id, MAX_SUPPORT_PACKAGE_BYTES)
            .map_err(|error| DaemonError::Journal(error.to_string()))?;
        Ok(Self {
            path: Some(path),
            inbox,
        })
    }

    /// Returns the stable inbox identifier.
    #[must_use]
    pub const fn inbox_id(&self) -> SupportId {
        self.inbox.id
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
        fs::write(&temp, &bytes).map_err(|error| {
            DaemonError::Journal(format!("cannot write support inbox: {error}"))
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _permissions = fs::set_permissions(&temp, fs::Permissions::from_mode(0o600));
        }
        if fs::rename(&temp, path).is_err() {
            let _removed = fs::remove_file(path);
            fs::rename(&temp, path).map_err(|error| {
                DaemonError::Journal(format!("cannot replace support inbox: {error}"))
            })?;
        }
        Ok(())
    }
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
}
