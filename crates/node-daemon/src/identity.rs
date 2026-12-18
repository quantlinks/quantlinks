//! Identity custody bootstrap using `net-keystore` unlock policy and role
//! requirements.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use net_keystore::{KeyClass, KeyMetadata, KeyStore, MemoryOsStore, SecretBytes, UnlockPolicy};

use crate::error::DaemonError;
use crate::role::{IdentityRequirement, NodeRole};

/// Identifier used for the daemon node key in the keystore.
pub const NODE_KEY_ID: &str = "node";
/// Identifier used for the desktop user identity key in the keystore.
pub const USER_KEY_ID: &str = "user";

/// Identity key custody state owned by the daemon process.
pub struct IdentityCustody {
    /// Role that governs which keys are created.
    role: NodeRole,
    /// Software keystore with role-scoped keys and unlock sessions.
    store: KeyStore<MemoryOsStore>,
    /// Node key identifier when persistent identity is enabled.
    node_key_id: Option<String>,
    /// User identity key identifier for desktop user keys.
    user_key_id: Option<String>,
}

impl fmt::Debug for IdentityCustody {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IdentityCustody")
            .field("role", &self.role)
            .field("node_key_id", &self.node_key_id)
            .field("user_key_id", &self.user_key_id)
            .field("node_unlocked", &self.is_node_unlocked())
            .field("backend", &self.store.backend_name())
            .finish()
    }
}

impl IdentityCustody {
    /// Bootstraps identity custody for a role and unlock policy.
    ///
    /// CI nodes never create persistent keys. All other roles create and
    /// unattended-unlock a node key. Desktop nodes additionally create and
    /// unlock a user identity key when a passphrase is supplied.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::Identity`] for keystore failures.
    pub fn bootstrap(
        role: NodeRole,
        unlock_policy: UnlockPolicy,
        now_ms: u64,
        user_passphrase: Option<&SecretBytes>,
    ) -> Result<Self, DaemonError> {
        let mut store = KeyStore::new(MemoryOsStore::new(), unlock_policy);
        let requirement = role.profile().identity;
        if matches!(requirement, IdentityRequirement::NonePersisted) {
            return Ok(Self {
                role,
                store,
                node_key_id: None,
                user_key_id: None,
            });
        }
        let _node_metadata = store.create_node_key(NODE_KEY_ID, now_ms)?;
        let _unlocked = store.unlock_node_key(NODE_KEY_ID, now_ms)?;
        let user_key_id = if let (IdentityRequirement::NodeAndUserKey, Some(passphrase)) =
            (requirement, user_passphrase)
        {
            let _user_metadata = store.create_user_key(USER_KEY_ID, passphrase, now_ms)?;
            let _user_unlocked = store.unlock_user_key(USER_KEY_ID, passphrase, now_ms)?;
            Some(String::from(USER_KEY_ID))
        } else {
            None
        };
        Ok(Self {
            role,
            store,
            node_key_id: Some(String::from(NODE_KEY_ID)),
            user_key_id,
        })
    }

    /// Returns the node role.
    #[must_use]
    pub const fn role(&self) -> NodeRole {
        self.role
    }

    /// Returns whether persistent identity keys exist for this process.
    #[must_use]
    pub const fn has_persistent_identity(&self) -> bool {
        self.node_key_id.is_some()
    }

    /// Returns the node key metadata when present.
    #[must_use]
    pub fn node_metadata(&self) -> Option<KeyMetadata> {
        self.node_key_id
            .as_deref()
            .and_then(|id| self.store.key_metadata(id))
    }

    /// Returns the user identity key metadata when present.
    #[must_use]
    pub fn user_metadata(&self) -> Option<KeyMetadata> {
        self.user_key_id
            .as_deref()
            .and_then(|id| self.store.key_metadata(id))
    }

    /// Returns whether the node key session is currently unlocked.
    #[must_use]
    pub fn is_node_unlocked(&self) -> bool {
        self.node_key_id
            .as_deref()
            .is_some_and(|id| self.store.is_unlocked(id))
    }

    /// Returns whether the user identity key session is currently unlocked.
    #[must_use]
    pub fn is_user_unlocked(&self) -> bool {
        self.user_key_id
            .as_deref()
            .is_some_and(|id| self.store.is_unlocked(id))
    }

    /// Relocks expired or idle sessions at the injected virtual time.
    #[must_use]
    pub fn relock_expired(&mut self, now_ms: u64) -> Vec<String> {
        self.store.relock_expired(now_ms)
    }

    /// Returns key classes currently held in custody for diagnostics.
    #[must_use]
    pub fn key_classes(&self) -> Vec<KeyClass> {
        self.store
            .list_keys()
            .into_iter()
            .map(|key| key.class)
            .collect()
    }
}
