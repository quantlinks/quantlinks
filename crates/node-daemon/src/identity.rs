//! Identity custody bootstrap using `net-keystore` unlock policy and role
//! requirements.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use net_keystore::{
    FileOsStore, KeyClass, KeyMetadata, KeyStore, KeystoreError, MemoryOsStore, OsKeystoreBackend,
    PlatformOsStore, SecretBytes, UnlockPolicy,
};
use std::path::PathBuf;

use crate::error::DaemonError;
use crate::role::{IdentityRequirement, NodeRole};

/// Identifier used for the daemon node key in the keystore.
pub const NODE_KEY_ID: &str = "node";
/// Identifier used for the desktop user identity key in the keystore.
pub const USER_KEY_ID: &str = "user";

/// Backend selection for daemon identity custody.
///
/// Production entrypoints select [`IdentityBackend::Platform`]; `Memory` and
/// `MemoryStore` are deterministic test/headless fixtures.
#[derive(Debug, Clone, Default)]
pub enum IdentityBackend {
    /// Fresh in-memory mock backend (tests).
    #[default]
    Memory,
    /// Shared in-memory mock backend (restart/persistence tests).
    MemoryStore(MemoryOsStore),
    /// Platform OS keystore binding (Keychain/Secret Service/DPAPI) with a
    /// user-private file fallback when the OS backend is unavailable.
    Platform {
        /// Service/namespace name.
        service: String,
        /// Fallback directory used only when the OS store is unusable.
        fallback_root: PathBuf,
    },
}

impl IdentityBackend {
    /// Creates a platform OS keystore selection with a private file fallback.
    ///
    /// # Errors
    ///
    /// Returns identity error for invalid service names or fallback roots.
    pub fn platform(service: &str, fallback_root: impl Into<PathBuf>) -> Result<Self, DaemonError> {
        let _validated = PlatformOsStore::new(service)?;
        let root = fallback_root.into();
        let _validated_fallback = FileOsStore::new(&root, service)?;
        Ok(Self::Platform {
            service: String::from(service),
            fallback_root: root,
        })
    }
}

/// Type-erased daemon keystore backend.
#[derive(Debug)]
enum DaemonKeystoreBackend {
    /// Shared in-memory backend.
    Memory(MemoryOsStore),
    /// Platform OS backend with private-file fallback.
    Platform {
        /// Primary OS keystore binding.
        primary: PlatformOsStore,
        /// File fallback used only when the OS store is unavailable.
        fallback: FileOsStore,
    },
}

impl OsKeystoreBackend for DaemonKeystoreBackend {
    fn backend_name(&self) -> &'static str {
        match self {
            Self::Memory(backend) => backend.backend_name(),
            Self::Platform { primary, .. } => primary.backend_name(),
        }
    }

    fn store_secret(&mut self, key_id: &str, secret: &[u8]) -> Result<(), KeystoreError> {
        match self {
            Self::Memory(backend) => backend.store_secret(key_id, secret),
            Self::Platform { primary, fallback } => match primary.store_secret(key_id, secret) {
                Ok(()) => match fallback.delete_secret(key_id) {
                    Ok(()) | Err(KeystoreError::KeyNotFound) => Ok(()),
                    Err(error) => Err(error),
                },
                Err(_) => fallback.store_secret(key_id, secret),
            },
        }
    }

    fn load_secret(&mut self, key_id: &str) -> Result<Vec<u8>, KeystoreError> {
        match self {
            Self::Memory(backend) => backend.load_secret(key_id),
            Self::Platform { primary, fallback } => match primary.load_secret(key_id) {
                Ok(secret) => Ok(secret),
                Err(KeystoreError::KeyNotFound | KeystoreError::Backend(_)) => {
                    fallback.load_secret(key_id)
                }
                Err(error) => Err(error),
            },
        }
    }

    fn delete_secret(&mut self, key_id: &str) -> Result<(), KeystoreError> {
        match self {
            Self::Memory(backend) => backend.delete_secret(key_id),
            Self::Platform { primary, fallback } => {
                let primary_result = primary.delete_secret(key_id);
                let fallback_result = fallback.delete_secret(key_id);
                if primary_result.is_ok() || fallback_result.is_ok() {
                    Ok(())
                } else if matches!(primary_result, Err(KeystoreError::KeyNotFound))
                    && matches!(fallback_result, Err(KeystoreError::KeyNotFound))
                {
                    Err(KeystoreError::KeyNotFound)
                } else {
                    primary_result
                        .err()
                        .or_else(|| fallback_result.err())
                        .map_or(Ok(()), Err)
                }
            }
        }
    }
}

/// Identity key custody state owned by the daemon process.
pub struct IdentityCustody {
    /// Role that governs which keys are created.
    role: NodeRole,
    /// Software keystore with role-scoped keys and unlock sessions.
    store: KeyStore<DaemonKeystoreBackend>,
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
        Self::bootstrap_with_backend(
            role,
            unlock_policy,
            now_ms,
            user_passphrase,
            IdentityBackend::Memory,
        )
    }

    /// Bootstraps or reloads identity custody using the selected backend.
    ///
    /// Existing node/user key records are reopened from the backend metadata
    /// index; missing role-required keys are created.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::Identity`] for backend, key creation, or unlock
    /// failures.
    pub fn bootstrap_with_backend(
        role: NodeRole,
        unlock_policy: UnlockPolicy,
        now_ms: u64,
        user_passphrase: Option<&SecretBytes>,
        backend: IdentityBackend,
    ) -> Result<Self, DaemonError> {
        let selected_backend = match backend {
            IdentityBackend::Memory => DaemonKeystoreBackend::Memory(MemoryOsStore::new()),
            IdentityBackend::MemoryStore(store) => DaemonKeystoreBackend::Memory(store),
            IdentityBackend::Platform {
                service,
                fallback_root,
            } => DaemonKeystoreBackend::Platform {
                primary: PlatformOsStore::new(&service)?,
                fallback: FileOsStore::new(fallback_root, &service)?,
            },
        };
        let mut store = KeyStore::open(selected_backend, unlock_policy)?;
        let requirement = role.profile().identity;
        if matches!(requirement, IdentityRequirement::NonePersisted) {
            return Ok(Self {
                role,
                store,
                node_key_id: None,
                user_key_id: None,
            });
        }
        if store.key_metadata(NODE_KEY_ID).is_none() {
            let _node_metadata = store.create_node_key(NODE_KEY_ID, now_ms)?;
        }
        let _unlocked = store.unlock_node_key(NODE_KEY_ID, now_ms)?;
        let user_key_id = if requirement == IdentityRequirement::NodeAndUserKey
            && store.key_metadata(USER_KEY_ID).is_some()
        {
            if let Some(passphrase) = user_passphrase {
                let _user_unlocked = store.unlock_user_key(USER_KEY_ID, passphrase, now_ms)?;
            }
            Some(String::from(USER_KEY_ID))
        } else if let (IdentityRequirement::NodeAndUserKey, Some(passphrase)) =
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

    /// Returns the node public-key bytes when a node key exists.
    #[must_use]
    pub fn node_public_key_bytes(&self) -> Option<Vec<u8>> {
        let id = self.node_key_id.as_deref()?;
        self.store.public_key_bytes(id).map(<[u8]>::to_vec)
    }

    /// Derives the node ML-DSA-87 signing keypair while its session is unlocked.
    ///
    /// # Errors
    ///
    /// Returns an identity error if the node key is locked, expired, or cannot
    /// be derived.
    pub fn node_signing_keypair(
        &mut self,
        now_ms: u64,
    ) -> Result<Option<net_crypto::SignatureKeyPair>, DaemonError> {
        let Some(id) = self.node_key_id.clone() else {
            return Ok(None);
        };
        self.store
            .signing_keypair(&id, now_ms)
            .map(Some)
            .map_err(DaemonError::from)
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

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        reason = "identity custody test uses deterministic in-memory keystore bootstrap"
    )]

    use super::*;

    #[test]
    fn node_signing_keypair_derives_matching_public_key() {
        let mut custody =
            IdentityCustody::bootstrap(NodeRole::Desktop, UnlockPolicy::default(), 1_000, None)
                .unwrap();
        let keypair = custody.node_signing_keypair(1_000).unwrap().unwrap();
        assert_eq!(
            keypair.public_key().as_bytes(),
            custody.node_public_key_bytes().unwrap().as_slice()
        );
        let mut ci =
            IdentityCustody::bootstrap(NodeRole::Ci, UnlockPolicy::default(), 1_000, None).unwrap();
        assert!(ci.node_signing_keypair(1_000).unwrap().is_none());
    }
}
