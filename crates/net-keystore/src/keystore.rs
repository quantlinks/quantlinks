// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Key custody for node and user identity keys with DEK-wrapped software
//! ML-DSA-87 keys, unlock sessions, idle re-lock, rotation, and recovery shares.
//!
//! Honest limitation: this crate provides software ML-DSA-87 signing keys
//! wrapped by a DEK; it does not claim hardware-backed post-quantum signing.
//! Node keys are unlocked unattended via the OS keystore backend; user identity
//! keys require explicit passphrase unlock, have a bounded session, re-lock on
//! idle timeout, and retain social recovery authority via Shamir shares.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;

use net_crypto::recovery::{ShamirShare, combine_shares, split_secret};
use net_crypto::{
    AeadKey, AwsLcProvider, Nonce, Provider as _, Signature, SignatureKeyPair, Suite,
    identity_from_seed, open_record, random_array, seal_record, sign,
};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::argon::{ARGON2_SALT_LEN, Argon2Params, derive_kek};
use crate::backend::OsKeystoreBackend;
use crate::error::KeystoreError;
use crate::secret::SecretBytes;

/// Domain separator for seed wrapping AAD.
const SEED_AAD_DOMAIN: &[u8] = b"quantlinks.keystore.seed.v1";
/// Domain separator for DEK wrapping AAD.
const DEK_AAD_DOMAIN: &[u8] = b"quantlinks.keystore.dek.v1";
/// Default user session lifetime (15 minutes).
pub const DEFAULT_USER_SESSION_TTL_MS: u64 = 15 * 60 * 1_000;
/// Default user idle timeout (5 minutes).
pub const DEFAULT_USER_IDLE_TIMEOUT_MS: u64 = 5 * 60 * 1_000;
/// Minimum user passphrase length.
pub const MIN_PASSPHRASE_LEN: usize = 8;

/// Key custody class.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyClass {
    /// Node key; unattended boot unlock via OS keystore.
    Node,
    /// User identity key; explicit unlock, bounded session, idle re-lock.
    UserIdentity,
    /// Owner authority key for third-party integration grants and
    /// revocations. It is never the node identity or management key.
    OwnerAuthority,
    /// ML-KEM device content key used for personal endpoint objects. Requires
    /// explicit unlock and cannot sign.
    ContentDevice,
    /// Third-party application access signing key.
    ApplicationAccess,
}

impl KeyClass {
    /// Returns the class tag.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Node => "node",
            Self::UserIdentity => "user_identity",
            Self::OwnerAuthority => "owner_authority",
            Self::ContentDevice => "content_device",
            Self::ApplicationAccess => "application_access",
        }
    }

    /// Returns whether keys of this class require explicit passphrase unlock.
    #[must_use]
    pub const fn requires_passphrase(self) -> bool {
        matches!(
            self,
            Self::UserIdentity | Self::OwnerAuthority | Self::ContentDevice
        )
    }
}

/// Unlock session policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnlockPolicy {
    /// User identity session lifetime in virtual milliseconds.
    pub user_session_ttl_ms: u64,
    /// User identity idle timeout in virtual milliseconds.
    pub user_idle_timeout_ms: u64,
    /// Optional node key session lifetime (None = until explicit lock/reboot).
    pub node_session_ttl_ms: Option<u64>,
}

impl Default for UnlockPolicy {
    fn default() -> Self {
        Self {
            user_session_ttl_ms: DEFAULT_USER_SESSION_TTL_MS,
            user_idle_timeout_ms: DEFAULT_USER_IDLE_TIMEOUT_MS,
            node_session_ttl_ms: None,
        }
    }
}

impl UnlockPolicy {
    /// Creates a validated unlock policy.
    ///
    /// # Errors
    ///
    /// Returns [`KeystoreError::InvalidConfig`] for zero timeouts.
    pub const fn new(
        user_session_ttl_ms: u64,
        user_idle_timeout_ms: u64,
        node_session_ttl_ms: Option<u64>,
    ) -> Result<Self, KeystoreError> {
        if user_session_ttl_ms == 0 || user_idle_timeout_ms == 0 {
            return Err(KeystoreError::InvalidConfig(
                "user session/idle timeouts must be non-zero",
            ));
        }
        if let Some(ttl) = node_session_ttl_ms
            && ttl == 0
        {
            return Err(KeystoreError::InvalidConfig(
                "node session ttl must be non-zero when set",
            ));
        }
        Ok(Self {
            user_session_ttl_ms,
            user_idle_timeout_ms,
            node_session_ttl_ms,
        })
    }
}

/// Public key metadata exposed to config/control plane (never key material).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyMetadata {
    /// Key identifier.
    pub key_id: String,
    /// Key class.
    pub class: KeyClass,
    /// Public ML-DSA-87 verification key in lowercase hex.
    pub public_key_hex: String,
    /// Rotation epoch counter.
    pub rotation_epoch: u64,
    /// Creation virtual time in milliseconds.
    pub created_at_ms: u64,
}

/// Result of rotating a key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyRotation {
    /// Key identifier.
    pub key_id: String,
    /// Previous public key hex.
    pub previous_public_key_hex: String,
    /// New public key hex.
    pub new_public_key_hex: String,
    /// Incremented rotation epoch.
    pub rotation_epoch: u64,
}

/// Backend key used for the non-secret key metadata index.
const META_KEY: &str = "__ql_keystore_meta";

/// Internal key record; wrapped seed is redacted from Debug.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyRecord {
    /// Key identifier.
    key_id: String,
    /// Key class.
    class: KeyClass,
    /// Public key bytes.
    public_key: Vec<u8>,
    /// Argon2id salt (user keys).
    salt: [u8; ARGON2_SALT_LEN],
    /// Argon2id parameters (user keys).
    params: Argon2Params,
    /// Sealed seed record (encrypted with DEK).
    wrapped_seed: Vec<u8>,
    /// Rotation epoch.
    rotation_epoch: u64,
    /// Creation virtual time.
    created_at_ms: u64,
}

#[allow(
    clippy::missing_fields_in_debug,
    reason = "manual Debug redacts wrapped seed and internal wrapping metadata"
)]
impl fmt::Debug for KeyRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeyRecord")
            .field("key_id", &self.key_id)
            .field("class", &self.class)
            .field("rotation_epoch", &self.rotation_epoch)
            .field("wrapped_seed", &"[redacted]")
            .finish()
    }
}

impl KeyRecord {
    /// Builds public metadata without secrets.
    fn metadata(&self) -> KeyMetadata {
        KeyMetadata {
            key_id: self.key_id.clone(),
            class: self.class,
            public_key_hex: hex_encode(&self.public_key),
            rotation_epoch: self.rotation_epoch,
            created_at_ms: self.created_at_ms,
        }
    }
}

/// Secret key material of an unlocked session.
#[allow(clippy::missing_docs_in_private_items, reason = "private holder")]
enum Custody {
    Signing(Arc<SignatureKeyPair>),
    Kem(Arc<net_crypto::KemKeyPair>),
}

#[allow(clippy::missing_docs_in_private_items, reason = "private holder")]
impl Custody {
    fn generate(class: KeyClass) -> Result<(Self, Zeroizing<Vec<u8>>), KeystoreError> {
        if class == KeyClass::ContentDevice {
            let pair = AwsLcProvider::new()
                .kem_generate(&Suite::V1)
                .map_err(|_| KeystoreError::Crypto("ML-KEM key generation failed"))?;
            let secret = Zeroizing::new(pair.secret_key().as_bytes().to_vec());
            return Ok((Self::Kem(Arc::new(pair)), secret));
        }
        let seed = Zeroizing::new(Vec::from(
            random_array::<32>()
                .map_err(|_| KeystoreError::Crypto("random seed generation failed"))?,
        ));
        Ok((Self::restore(class, &seed, &[])?, seed))
    }

    fn restore(class: KeyClass, secret: &[u8], public: &[u8]) -> Result<Self, KeystoreError> {
        if class == KeyClass::ContentDevice {
            let invalid = |_| KeystoreError::AuthenticationFailed;
            let secret_key = net_crypto::KemSecretKey::from_bytes(secret).map_err(invalid)?;
            let public_key = net_crypto::KemPublicKey::from_bytes(public).map_err(invalid)?;
            // The metadata public key is not wrapped, so prove it matches.
            let provider = AwsLcProvider::new();
            let (ciphertext, expected) = provider
                .kem_encapsulate(&Suite::V1, &public_key)
                .map_err(invalid)?;
            let actual = provider
                .kem_decapsulate(&Suite::V1, &secret_key, &ciphertext)
                .map_err(invalid)?;
            if actual.as_bytes() != expected.as_bytes() {
                return Err(KeystoreError::AuthenticationFailed);
            }
            return Ok(Self::Kem(Arc::new(net_crypto::KemKeyPair::new(
                secret_key, public_key,
            ))));
        }
        identity_from_seed(secret)
            .map(|pair| Self::Signing(Arc::new(pair)))
            .map_err(|_| KeystoreError::Crypto("ML-DSA-87 key derivation failed"))
    }

    fn public(&self) -> Vec<u8> {
        match self {
            Self::Signing(pair) => pair.public_key().as_bytes().to_vec(),
            Self::Kem(pair) => pair.public_key().as_bytes().to_vec(),
        }
    }

    const fn signing(&self) -> Result<&Arc<SignatureKeyPair>, KeystoreError> {
        match self {
            Self::Signing(pair) => Ok(pair),
            Self::Kem(_) => Err(KeystoreError::InvalidConfig(
                "content device keys cannot sign",
            )),
        }
    }
}

/// Unlocked in-memory session; all secret fields are redacted from Debug.
struct UnlockedSession {
    /// Derived software ML-DSA-87 keypair shared with callers without
    /// re-running key derivation.
    keypair: Custody,
    /// Seed used to derive keypair (for recovery shares/rotation).
    seed: Zeroizing<Vec<u8>>,
    /// Cached KEK for user keys (for rotation re-wrap).
    kek: Option<Zeroizing<Vec<u8>>>,
    /// Last activity virtual time.
    last_used_ms: u64,
    /// Absolute session expiry.
    expires_at_ms: Option<u64>,
    /// Idle timeout.
    idle_timeout_ms: Option<u64>,
}

impl fmt::Debug for UnlockedSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UnlockedSession")
            .field("keypair", &"[redacted]")
            .field("seed", &"[redacted]")
            .field("kek", &self.kek.as_ref().map(|_| "[redacted]"))
            .field("last_used_ms", &self.last_used_ms)
            .field("expires_at_ms", &self.expires_at_ms)
            .field("idle_timeout_ms", &self.idle_timeout_ms)
            .finish()
    }
}

/// Key custody store over an OS/mock backend.
pub struct KeyStore<B: OsKeystoreBackend> {
    /// OS/mock backend.
    backend: B,
    /// Unlock session policy.
    policy: UnlockPolicy,
    /// Key records keyed by id.
    records: BTreeMap<String, KeyRecord>,
    /// Unlocked sessions keyed by id.
    sessions: BTreeMap<String, UnlockedSession>,
}

impl<B: OsKeystoreBackend> fmt::Debug for KeyStore<B> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let keys: Vec<KeyMetadata> = self.records.values().map(KeyRecord::metadata).collect();
        f.debug_struct("KeyStore")
            .field("backend", &self.backend.backend_name())
            .field("policy", &self.policy)
            .field("keys", &keys)
            .field("unlocked", &self.sessions.len())
            .finish()
    }
}

impl<B: OsKeystoreBackend> KeyStore<B> {
    /// Creates an empty keystore with a backend and unlock policy.
    #[must_use]
    pub const fn new(backend: B, policy: UnlockPolicy) -> Self {
        Self {
            backend,
            policy,
            records: BTreeMap::new(),
            sessions: BTreeMap::new(),
        }
    }

    /// Opens a keystore and reloads persisted non-secret key records from the
    /// backend metadata index.
    ///
    /// # Errors
    ///
    /// Returns [`KeystoreError::Backend`] on I/O failures or
    /// [`KeystoreError::InvalidBackendData`] for malformed/duplicate records.
    pub fn open(mut backend: B, policy: UnlockPolicy) -> Result<Self, KeystoreError> {
        let records = match backend.load_secret(META_KEY) {
            Ok(bytes) => parse_records(&bytes)?,
            Err(KeystoreError::KeyNotFound) => BTreeMap::new(),
            Err(error) => return Err(error),
        };
        Ok(Self {
            backend,
            policy,
            records,
            sessions: BTreeMap::new(),
        })
    }

    /// Consumes the keystore and returns its backend, for persistence tests and
    /// backend inspection.
    #[must_use]
    pub fn into_backend(self) -> B {
        self.backend
    }

    /// Persists all non-secret key records into the backend metadata index.
    fn persist_metadata(&mut self) -> Result<(), KeystoreError> {
        if self.records.is_empty() {
            match self.backend.delete_secret(META_KEY) {
                Ok(()) | Err(KeystoreError::KeyNotFound) => return Ok(()),
                Err(error) => return Err(error),
            }
        }
        let records: Vec<&KeyRecord> = self.records.values().collect();
        let encoded = serde_json::to_vec(&records)
            .map_err(|_| KeystoreError::Crypto("key metadata serialization failed"))?;
        self.backend.store_secret(META_KEY, &encoded)
    }

    /// Returns the backend name.
    #[must_use]
    pub fn backend_name(&self) -> &'static str {
        self.backend.backend_name()
    }

    /// Returns a reference to the backend for tests/diagnostics.
    #[must_use]
    pub const fn backend(&self) -> &B {
        &self.backend
    }

    /// Returns a mutable reference to the backend for tests/diagnostics.
    pub const fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    /// Creates a node key (unattended boot unlock via OS keystore).
    ///
    /// # Errors
    ///
    /// Returns id/duplicate/backend/crypto errors.
    pub fn create_node_key(
        &mut self,
        key_id: &str,
        now_ms: u64,
    ) -> Result<KeyMetadata, KeystoreError> {
        self.create_key(key_id, KeyClass::Node, None, now_ms)
    }

    /// Creates a user identity key protected by Argon2id fallback KEK.
    ///
    /// # Errors
    ///
    /// Returns id/duplicate/passphrase/backend/crypto errors.
    pub fn create_user_key(
        &mut self,
        key_id: &str,
        passphrase: &SecretBytes,
        now_ms: u64,
    ) -> Result<KeyMetadata, KeystoreError> {
        if passphrase.len() < MIN_PASSPHRASE_LEN {
            return Err(KeystoreError::InvalidConfig(
                "user passphrase must be at least 8 bytes",
            ));
        }
        self.create_key(key_id, KeyClass::UserIdentity, Some(passphrase), now_ms)
    }

    /// Creates a purpose-specific key with either explicit passphrase unlock
    /// or unattended platform-keystore unlock according to its class.
    ///
    /// # Errors
    ///
    /// Returns id, duplicate, passphrase, backend, or cryptographic errors.
    pub fn create_purpose_key(
        &mut self,
        key_id: &str,
        class: KeyClass,
        passphrase: Option<&SecretBytes>,
        now_ms: u64,
    ) -> Result<KeyMetadata, KeystoreError> {
        if class.requires_passphrase() {
            let passphrase_bytes = passphrase.ok_or(KeystoreError::InvalidConfig(
                "key class requires a passphrase",
            ))?;
            if passphrase_bytes.len() < MIN_PASSPHRASE_LEN {
                return Err(KeystoreError::InvalidConfig(
                    "passphrase must be at least 8 bytes",
                ));
            }
        }
        self.create_key(key_id, class, passphrase, now_ms)
    }

    /// Unlocks any key class using the unlock method required by its purpose.
    ///
    /// # Errors
    ///
    /// Returns key/class/passphrase/backend/decryption errors.
    pub fn unlock_key(
        &mut self,
        key_id: &str,
        passphrase: Option<&SecretBytes>,
        now_ms: u64,
    ) -> Result<KeyMetadata, KeystoreError> {
        let record = self.record(key_id)?.clone();
        if record.class.requires_passphrase() {
            let passphrase_bytes = passphrase.ok_or(KeystoreError::InvalidConfig(
                "key class requires a passphrase",
            ))?;
            self.unlock_passphrase_key(key_id, passphrase_bytes, now_ms)
        } else {
            self.unlock_platform_key(key_id, now_ms)
        }
    }

    /// Shared key creation path.
    fn create_key(
        &mut self,
        key_id: &str,
        class: KeyClass,
        passphrase: Option<&SecretBytes>,
        now_ms: u64,
    ) -> Result<KeyMetadata, KeystoreError> {
        validate_key_id(key_id)?;
        if self.records.contains_key(key_id) {
            return Err(KeystoreError::KeyExists);
        }
        let dek = Zeroizing::new(
            random_array::<32>()
                .map_err(|_| KeystoreError::Crypto("random DEK generation failed"))?,
        );
        let (keypair, seed) = Custody::generate(class)?;
        let public_key = keypair.public();
        let salt = random_array::<ARGON2_SALT_LEN>()
            .map_err(|_| KeystoreError::Crypto("random salt generation failed"))?;
        let params = Argon2Params::default();
        let wrapped_seed = seal_secret(&dek[..], &seed_aad(key_id, class), &seed[..])?;
        let stored_secret = if class.requires_passphrase() {
            let passphrase_bytes = passphrase.ok_or(KeystoreError::InvalidConfig(
                "key class requires a passphrase",
            ))?;
            let kek = derive_kek(passphrase_bytes, &salt, params)?;
            seal_secret(&kek[..], &dek_aad(key_id, class), &dek[..]).map(Zeroizing::new)?
        } else {
            Zeroizing::new(dek[..].to_vec())
        };
        self.backend.store_secret(key_id, &stored_secret)?;
        let record = KeyRecord {
            key_id: String::from(key_id),
            class,
            public_key,
            salt,
            params,
            wrapped_seed,
            rotation_epoch: 0,
            created_at_ms: now_ms,
        };
        let metadata = record.metadata();
        let _previous = self.records.insert(String::from(key_id), record);
        if let Err(error) = self.persist_metadata() {
            let _removed = self.records.remove(key_id);
            if let Err(delete_error) = self.backend.delete_secret(key_id)
                && delete_error != KeystoreError::KeyNotFound
            {
                return Err(delete_error);
            }
            return Err(error);
        }
        Ok(metadata)
    }

    /// Unlocks a node key unattended using the OS keystore secret.
    ///
    /// # Errors
    ///
    /// Returns key/class/backend/decryption errors.
    pub fn unlock_node_key(
        &mut self,
        key_id: &str,
        now_ms: u64,
    ) -> Result<KeyMetadata, KeystoreError> {
        let record = self.record(key_id)?.clone();
        if record.class != KeyClass::Node {
            return Err(KeystoreError::InvalidConfig(
                "unlock_node_key requires a node key",
            ));
        }
        self.unlock_platform_key(key_id, now_ms)
    }

    /// Unlocks a platform-protected key by opening its seed with the DEK held
    /// in the platform backend.
    fn unlock_platform_key(
        &mut self,
        key_id: &str,
        now_ms: u64,
    ) -> Result<KeyMetadata, KeystoreError> {
        let record = self.record(key_id)?.clone();
        if record.class.requires_passphrase() {
            return Err(KeystoreError::InvalidConfig(
                "passphrase-protected key requires unlock_key with a passphrase",
            ));
        }
        let dek = Zeroizing::new(self.backend.load_secret(key_id)?);
        let seed = open_secret(
            &dek[..],
            &seed_aad(key_id, record.class),
            &record.wrapped_seed,
        )?;
        let keypair = Custody::restore(record.class, &seed[..], &record.public_key)?;
        let expires_at_ms = match self.policy.node_session_ttl_ms {
            Some(ttl) => Some(
                now_ms
                    .checked_add(ttl)
                    .ok_or(KeystoreError::InvalidConfig("session time overflow"))?,
            ),
            None => None,
        };
        let session = UnlockedSession {
            keypair,
            seed,
            kek: None,
            last_used_ms: now_ms,
            expires_at_ms,
            idle_timeout_ms: None,
        };
        let _previous = self.sessions.insert(String::from(key_id), session);
        Ok(record.metadata())
    }

    /// Explicitly unlocks a user identity key with its passphrase.
    ///
    /// # Errors
    ///
    /// Returns key/class/passphrase/backend/decryption errors.
    pub fn unlock_user_key(
        &mut self,
        key_id: &str,
        passphrase: &SecretBytes,
        now_ms: u64,
    ) -> Result<KeyMetadata, KeystoreError> {
        let record = self.record(key_id)?.clone();
        if record.class != KeyClass::UserIdentity {
            return Err(KeystoreError::InvalidConfig(
                "unlock_user_key requires a user identity key",
            ));
        }
        self.unlock_passphrase_key(key_id, passphrase, now_ms)
    }

    /// Unlocks a passphrase-protected key by deriving its KEK and opening the
    /// wrapped DEK and seed.
    fn unlock_passphrase_key(
        &mut self,
        key_id: &str,
        passphrase: &SecretBytes,
        now_ms: u64,
    ) -> Result<KeyMetadata, KeystoreError> {
        let record = self.record(key_id)?.clone();
        if !record.class.requires_passphrase() {
            return Err(KeystoreError::InvalidConfig(
                "platform-protected key does not accept a passphrase",
            ));
        }
        let kek = derive_kek(passphrase, &record.salt, record.params)?;
        let wrapped_dek = self.backend.load_secret(key_id)?;
        let dek = open_secret(&kek[..], &dek_aad(key_id, record.class), &wrapped_dek)
            .map_err(|_| KeystoreError::AuthenticationFailed)?;
        let seed = open_secret(
            &dek[..],
            &seed_aad(key_id, record.class),
            &record.wrapped_seed,
        )
        .map_err(|_| KeystoreError::AuthenticationFailed)?;
        let keypair = Custody::restore(record.class, &seed[..], &record.public_key)?;
        let expires_at_ms = now_ms
            .checked_add(self.policy.user_session_ttl_ms)
            .ok_or(KeystoreError::InvalidConfig("session time overflow"))?;
        let session = UnlockedSession {
            keypair,
            seed,
            kek: Some(kek),
            last_used_ms: now_ms,
            expires_at_ms: Some(expires_at_ms),
            idle_timeout_ms: Some(self.policy.user_idle_timeout_ms),
        };
        let _previous = self.sessions.insert(String::from(key_id), session);
        Ok(record.metadata())
    }

    /// Locks a key, dropping its unlocked session and zeroizing secrets.
    ///
    /// # Errors
    ///
    /// Returns [`KeystoreError::KeyNotFound`] for unknown ids.
    pub fn lock(&mut self, key_id: &str) -> Result<(), KeystoreError> {
        if !self.records.contains_key(key_id) {
            return Err(KeystoreError::KeyNotFound);
        }
        let _removed = self.sessions.remove(key_id);
        Ok(())
    }

    /// Re-locks all sessions that have expired or exceeded idle timeout.
    #[must_use]
    pub fn relock_expired(&mut self, now_ms: u64) -> Vec<String> {
        let expired: Vec<String> = self
            .sessions
            .iter()
            .filter(|(_, session)| session_expired(session, now_ms).is_some())
            .map(|(key_id, _)| key_id.clone())
            .collect();
        for key_id in &expired {
            let _removed = self.sessions.remove(key_id);
        }
        expired
    }

    /// Returns whether a key is currently unlocked.
    #[must_use]
    pub fn is_unlocked(&self, key_id: &str) -> bool {
        self.sessions.contains_key(key_id)
    }

    /// Signs a message with an unlocked key, enforcing expiry and idle timeout.
    ///
    /// # Errors
    ///
    /// Returns [`KeystoreError::Locked`], [`KeystoreError::SessionExpired`], [`KeystoreError::IdleTimeout`],
    /// or crypto errors.
    pub fn sign(
        &mut self,
        key_id: &str,
        message: &[u8],
        now_ms: u64,
    ) -> Result<Signature, KeystoreError> {
        if !self.records.contains_key(key_id) {
            return Err(KeystoreError::KeyNotFound);
        }
        let Some(session_snapshot) = self.sessions.get(key_id) else {
            return Err(KeystoreError::Locked);
        };
        if let Some(reason) = session_expired(session_snapshot, now_ms) {
            let _removed = self.sessions.remove(key_id);
            return Err(reason);
        }
        let Some(session) = self.sessions.get_mut(key_id) else {
            return Err(KeystoreError::Locked);
        };
        session.last_used_ms = now_ms;
        sign(session.keypair.signing()?.secret_key(), message)
            .map_err(|_| KeystoreError::Crypto("ML-DSA-87 signing failed"))
    }

    /// Returns the cached ML-DSA-87 signing keypair for an active session.
    ///
    /// The session keypair derived at unlock/rotation time is shared without
    /// re-deriving it, and the same expiry/idle checks as [`Self::sign`] are
    /// enforced.
    ///
    /// # Errors
    ///
    /// Returns [`KeystoreError::KeyNotFound`], [`KeystoreError::Locked`], or
    /// session expiry/idle errors.
    pub fn signing_keypair(
        &mut self,
        key_id: &str,
        now_ms: u64,
    ) -> Result<Arc<SignatureKeyPair>, KeystoreError> {
        if !self.records.contains_key(key_id) {
            return Err(KeystoreError::KeyNotFound);
        }
        let Some(session_snapshot) = self.sessions.get(key_id) else {
            return Err(KeystoreError::Locked);
        };
        if let Some(reason) = session_expired(session_snapshot, now_ms) {
            let _removed = self.sessions.remove(key_id);
            return Err(reason);
        }
        let Some(session) = self.sessions.get_mut(key_id) else {
            return Err(KeystoreError::Locked);
        };
        session.last_used_ms = now_ms;
        session.keypair.signing().map(Arc::clone)
    }

    /// Returns the ML-KEM key pair of an unlocked content device key.
    ///
    /// # Errors
    ///
    /// Returns [`KeystoreError::Locked`] or an expiry error when no session
    /// is live, and [`KeystoreError::InvalidConfig`] for other key classes.
    pub fn content_keypair(
        &mut self,
        key_id: &str,
        now_ms: u64,
    ) -> Result<Arc<net_crypto::KemKeyPair>, KeystoreError> {
        self.record(key_id)?;
        let session = self.sessions.get_mut(key_id).ok_or(KeystoreError::Locked)?;
        if let Some(reason) = session_expired(session, now_ms) {
            let _removed = self.sessions.remove(key_id);
            return Err(reason);
        }
        session.last_used_ms = now_ms;
        match &session.keypair {
            Custody::Kem(pair) => Ok(Arc::clone(pair)),
            Custody::Signing(_) => Err(KeystoreError::InvalidConfig(
                "content_keypair requires a content device key",
            )),
        }
    }

    /// Returns public metadata for a key without secret material.
    #[must_use]
    pub fn key_metadata(&self, key_id: &str) -> Option<KeyMetadata> {
        self.records.get(key_id).map(KeyRecord::metadata)
    }

    /// Lists public metadata for all keys.
    #[must_use]
    pub fn list_keys(&self) -> Vec<KeyMetadata> {
        self.records.values().map(KeyRecord::metadata).collect()
    }

    /// Returns a key's public verification key bytes.
    #[must_use]
    pub fn public_key_bytes(&self, key_id: &str) -> Option<&[u8]> {
        self.records
            .get(key_id)
            .map(|record| record.public_key.as_slice())
    }

    /// Rotates an unlocked key: new software ML-DSA-87 keypair and new DEK.
    ///
    /// # Errors
    ///
    /// Returns locked/expired/backend/crypto errors.
    pub fn rotate_key(&mut self, key_id: &str, now_ms: u64) -> Result<KeyRotation, KeystoreError> {
        let record = self.record(key_id)?.clone();
        let session = self.sessions.get(key_id).ok_or(KeystoreError::Locked)?;
        if let Some(reason) = session_expired(session, now_ms) {
            let _removed = self.sessions.remove(key_id);
            return Err(reason);
        }
        let kek = session.kek.clone();
        let previous_public_key_hex = hex_encode(&record.public_key);
        let new_dek = Zeroizing::new(
            random_array::<32>()
                .map_err(|_| KeystoreError::Crypto("random DEK generation failed"))?,
        );
        let (new_keypair, new_seed) = Custody::generate(record.class)?;
        let new_public_key = new_keypair.public();
        let wrapped_seed =
            seal_secret(&new_dek[..], &seed_aad(key_id, record.class), &new_seed[..])?;
        let previous_secret = Zeroizing::new(self.backend.load_secret(key_id)?);
        let stored_secret = if record.class.requires_passphrase() {
            let session_kek = kek.ok_or(KeystoreError::Locked)?;
            seal_secret(
                &session_kek[..],
                &dek_aad(key_id, record.class),
                &new_dek[..],
            )
            .map(Zeroizing::new)?
        } else {
            Zeroizing::new(new_dek[..].to_vec())
        };
        let new_epoch = record.rotation_epoch.saturating_add(1);
        let expires_at_ms = if record.class.requires_passphrase() {
            Some(
                now_ms
                    .checked_add(self.policy.user_session_ttl_ms)
                    .ok_or(KeystoreError::InvalidConfig("session time overflow"))?,
            )
        } else {
            match self.policy.node_session_ttl_ms {
                Some(ttl) => Some(
                    now_ms
                        .checked_add(ttl)
                        .ok_or(KeystoreError::InvalidConfig("session time overflow"))?,
                ),
                None => None,
            }
        };
        self.backend.store_secret(key_id, &stored_secret)?;
        if let Some(entry) = self.records.get_mut(key_id) {
            entry.public_key.clone_from(&new_public_key);
            entry.wrapped_seed.clone_from(&wrapped_seed);
            entry.rotation_epoch = new_epoch;
        }
        if let Err(error) = self.persist_metadata() {
            if let Some(entry) = self.records.get_mut(key_id) {
                entry.clone_from(&record);
            }
            self.backend.store_secret(key_id, &previous_secret)?;
            return Err(error);
        }
        if let Some(entry) = self.sessions.get_mut(key_id) {
            entry.keypair = new_keypair;
            entry.seed = new_seed;
            entry.last_used_ms = now_ms;
            entry.expires_at_ms = expires_at_ms;
        }
        Ok(KeyRotation {
            key_id: String::from(key_id),
            previous_public_key_hex,
            new_public_key_hex: hex_encode(&new_public_key),
            rotation_epoch: new_epoch,
        })
    }

    /// Splits the unlocked key's seed into Shamir recovery shares.
    ///
    /// # Errors
    ///
    /// Returns locked/expired/recovery errors.
    pub fn recovery_shares(
        &mut self,
        key_id: &str,
        threshold: u8,
        total: u8,
        now_ms: u64,
    ) -> Result<Vec<ShamirShare>, KeystoreError> {
        let session = self.sessions.get(key_id).ok_or(KeystoreError::Locked)?;
        if let Some(reason) = session_expired(session, now_ms) {
            let _removed = self.sessions.remove(key_id);
            return Err(reason);
        }
        let _signing = session.keypair.signing()?;
        let seed = session.seed.clone();
        split_secret(&seed[..], threshold, total)
            .map_err(|_| KeystoreError::Recovery("recovery share split failed"))
    }

    /// Deletes a key and its backend secret.
    ///
    /// # Errors
    ///
    /// Returns key/backend errors.
    pub fn delete_key(&mut self, key_id: &str) -> Result<(), KeystoreError> {
        if self.records.remove(key_id).is_none() {
            return Err(KeystoreError::KeyNotFound);
        }
        let _removed = self.sessions.remove(key_id);
        let backend_result = match self.backend.delete_secret(key_id) {
            Ok(()) | Err(KeystoreError::KeyNotFound) => Ok(()),
            Err(error) => Err(error),
        };
        backend_result?;
        self.persist_metadata()
    }

    /// Returns a record by key id.
    fn record(&self, key_id: &str) -> Result<&KeyRecord, KeystoreError> {
        self.records.get(key_id).ok_or(KeystoreError::KeyNotFound)
    }
}

/// Parses persisted key metadata and rejects duplicates.
fn parse_records(bytes: &[u8]) -> Result<BTreeMap<String, KeyRecord>, KeystoreError> {
    let records: Vec<KeyRecord> = serde_json::from_slice(bytes)
        .map_err(|_| KeystoreError::InvalidBackendData("malformed key metadata index"))?;
    let mut map = BTreeMap::new();
    for record in records {
        validate_key_id(&record.key_id)?;
        record.params.validate().map_err(|_| {
            KeystoreError::InvalidBackendData("invalid argon2 parameters in key metadata")
        })?;
        if map.insert(record.key_id.clone(), record).is_some() {
            return Err(KeystoreError::InvalidBackendData(
                "duplicate key metadata record",
            ));
        }
    }
    Ok(map)
}

/// Recovers a software ML-DSA-87 identity keypair from Shamir shares.
///
/// # Errors
///
/// Returns [`KeystoreError::Recovery`] when shares are insufficient/invalid.
pub fn recover_identity_from_shares(
    shares: &[ShamirShare],
    threshold: u8,
) -> Result<SignatureKeyPair, KeystoreError> {
    let seed = combine_shares(shares, threshold)
        .map_err(|_| KeystoreError::Recovery("recovery share combine failed"))?;
    identity_from_seed(&seed[..])
        .map_err(|_| KeystoreError::Crypto("ML-DSA-87 key derivation failed"))
}

/// Returns whether a session is expired and why.
fn session_expired(session: &UnlockedSession, now_ms: u64) -> Option<KeystoreError> {
    if session.expires_at_ms.is_some_and(|expiry| now_ms >= expiry) {
        return Some(KeystoreError::SessionExpired);
    }
    if session
        .idle_timeout_ms
        .is_some_and(|idle| now_ms.saturating_sub(session.last_used_ms) >= idle)
    {
        return Some(KeystoreError::IdleTimeout);
    }
    None
}

/// Validates a key identifier.
fn validate_key_id(key_id: &str) -> Result<(), KeystoreError> {
    if key_id.is_empty()
        || key_id.len() > 64
        || !key_id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
    {
        return Err(KeystoreError::InvalidKeyId(
            "key id must be 1-64 alphanumeric/-/_/. characters",
        ));
    }
    if key_id.starts_with("__ql_") {
        return Err(KeystoreError::InvalidKeyId(
            "key id must not use the reserved __ql_ prefix",
        ));
    }
    Ok(())
}

/// Builds seed-wrapping AAD.
fn seed_aad(key_id: &str, class: KeyClass) -> Vec<u8> {
    let mut aad = Vec::from(SEED_AAD_DOMAIN);
    aad.extend_from_slice(key_id.as_bytes());
    aad.push(b':');
    aad.extend_from_slice(class.as_str().as_bytes());
    aad
}

/// Builds DEK-wrapping AAD.
fn dek_aad(key_id: &str, class: KeyClass) -> Vec<u8> {
    let mut aad = Vec::from(DEK_AAD_DOMAIN);
    aad.extend_from_slice(key_id.as_bytes());
    aad.push(b':');
    aad.extend_from_slice(class.as_str().as_bytes());
    aad
}

/// Seals plaintext with AES-256-GCM under a wrapping key.
fn seal_secret(key: &[u8], aad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, KeystoreError> {
    let aead_key = AeadKey::from_bytes(key)
        .map_err(|_| KeystoreError::Crypto("wrapping key length invalid"))?;
    let nonce_bytes = random_array::<12>()
        .map_err(|_| KeystoreError::Crypto("random nonce generation failed"))?;
    let nonce = Nonce::from_bytes(&nonce_bytes)
        .map_err(|_| KeystoreError::Crypto("nonce length invalid"))?;
    let provider = AwsLcProvider::new();
    seal_record(&provider, &Suite::V1, &aead_key, &nonce, aad, plaintext)
        .map_err(|_| KeystoreError::Crypto("AEAD seal failed"))
}

/// Opens a sealed record with AES-256-GCM.
fn open_secret(key: &[u8], aad: &[u8], sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, KeystoreError> {
    let aead_key = AeadKey::from_bytes(key)
        .map_err(|_| KeystoreError::Crypto("wrapping key length invalid"))?;
    let provider = AwsLcProvider::new();
    open_record(&provider, &Suite::V1, &aead_key, aad, sealed)
        .map_err(|_| KeystoreError::AuthenticationFailed)
}

/// Encodes bytes as lowercase hex.
fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let high = usize::from(byte >> 4);
        let low = usize::from(byte & 0x0f);
        if let (Some(h), Some(l)) = (HEX.get(high), HEX.get(low)) {
            out.push(char::from(*h));
            out.push(char::from(*l));
        }
    }
    out
}
