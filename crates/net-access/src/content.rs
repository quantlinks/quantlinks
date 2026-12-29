// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Encrypted objects addressed to services or a person's enrolled devices.

use net_crypto::aead::{open_record, seal_record};
use net_crypto::{
    AeadKey, AwsLcProvider, KemCiphertext, KemKeyPair, KemPublicKey, KemSecretKey, Nonce, Provider,
    Suite,
};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::error::AccessError;
use crate::key::{KeyPair, PublicKey, SignatureBytes, verify_signature};

/// Domain separator for object signatures and identifiers.
const OBJECT_DOMAIN: &[u8] = b"quantlinks.integration.object.v1\0";
/// Domain separator for sealed metadata and chunks.
const RECORD_DOMAIN: &[u8] = b"quantlinks.integration.record.v1\0";
/// Domain separator for wrapped content keys.
const WRAP_DOMAIN: &[u8] = b"quantlinks.integration.wrap.v1\0";
/// Domain separator for device directories.
const DIRECTORY_DOMAIN: &[u8] = b"quantlinks.integration.directory.v1\0";
/// Largest object accepted by this implementation.
pub const MAX_OBJECT_BYTES: usize = 64 * 1024 * 1024;
/// Plaintext bytes in one encrypted chunk.
pub const OBJECT_CHUNK_BYTES: usize = 1024 * 1024;
/// Largest number of chunks in one object.
pub const MAX_OBJECT_CHUNKS: usize = 64;

/// Where content protection terminates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ContentMode {
    /// The service or node is the recipient and can decrypt the content.
    ServiceTerminated,
    /// Enrolled user devices are the recipients; a relay cannot decrypt.
    PersonalEndpoint,
}

/// Address of the object's recipient collection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipient {
    /// Security boundary for this object.
    pub mode: ContentMode,
    /// Service identifier or personal identity identifier.
    pub mailbox: String,
}

/// An ML-KEM-1024 encryption key used to wrap an object's content key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptionKey(Vec<u8>);

impl EncryptionKey {
    /// Validates encoded encapsulation-key bytes.
    ///
    /// # Errors
    ///
    /// Returns an error when the provider rejects the key encoding.
    pub fn new(bytes: Vec<u8>) -> Result<Self, AccessError> {
        let key = KemPublicKey::from_bytes(&bytes)?;
        Ok(Self(key.as_bytes().to_vec()))
    }

    /// Returns the identifier of this encryption key.
    ///
    /// # Errors
    ///
    /// Returns a cryptographic failure.
    pub fn key_id(&self) -> Result<String, AccessError> {
        Ok(crate::key::hex(&net_crypto::hash::sha384(&self.0)?[..16]))
    }

    fn key(&self) -> Result<KemPublicKey, AccessError> {
        Ok(KemPublicKey::from_bytes(&self.0)?)
    }
}

/// Device encryption keypair. It is separate from the signing key.
pub struct EncryptionKeyPair {
    key_id: String,
    inner: KemKeyPair,
}

impl core::fmt::Debug for EncryptionKeyPair {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("EncryptionKeyPair")
            .field("key_id", &self.key_id)
            .finish_non_exhaustive()
    }
}

impl EncryptionKeyPair {
    /// Generates a fresh device encryption key.
    ///
    /// # Errors
    ///
    /// Returns a cryptographic provider failure.
    pub fn generate() -> Result<Self, AccessError> {
        let inner = AwsLcProvider::new().kem_generate(&Suite::V1)?;
        let public = inner.public_key().as_bytes().to_vec();
        let id = crate::key::hex(&net_crypto::hash::sha384(&public)?[..16]);
        Ok(Self { key_id: id, inner })
    }

    /// Returns the non-secret key identifier.
    #[must_use]
    pub fn key_id(&self) -> &str {
        self.key_id.as_str()
    }

    /// Serializes the expanded device encryption key for user-only durable
    /// custody. The returned bytes are secret.
    ///
    /// # Errors
    ///
    /// Returns an encoding or key-validation error.
    pub fn encode_secret(&self) -> Result<Vec<u8>, AccessError> {
        let public = self.inner.public_key().as_bytes().to_vec();
        let secret = self.inner.secret_key().as_bytes().to_vec();
        Ok(serde_json::to_vec(&(self.key_id.clone(), secret, public))?)
    }

    /// Restores a device encryption key from [`EncryptionKeyPair::encode_secret`].
    ///
    /// # Errors
    ///
    /// Returns a serialization or key-validation failure.
    pub fn decode_secret(bytes: &[u8]) -> Result<Self, AccessError> {
        let (key_id, secret, public): (String, Vec<u8>, Vec<u8>) = serde_json::from_slice(bytes)?;
        let secret_key = KemSecretKey::from_bytes(&secret)?;
        let public_key = KemPublicKey::from_bytes(&public)?;
        if key_id != crate::key::hex(&net_crypto::hash::sha384(public_key.as_bytes())?[..16]) {
            return Err(AccessError::Authentication);
        }
        Ok(Self {
            key_id,
            inner: KemKeyPair::new(secret_key, public_key),
        })
    }

    /// Returns the public encryption key for a device directory or sender.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the generated key is malformed.
    pub fn public_key(&self) -> Result<EncryptionKey, AccessError> {
        EncryptionKey::new(self.inner.public_key().as_bytes().to_vec())
    }
}

/// One enrolled device in a personal identity's directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceEntry {
    /// Device identifier chosen by the identity owner.
    pub device_id: String,
    /// Encryption public key used to wrap content keys.
    pub encryption_key: EncryptionKey,
}

/// Signed body of a device directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceDirectoryBody {
    /// Personal identity signing key.
    pub identity: PublicKey,
    /// Monotonic directory version. Senders must not use a lower version.
    pub version: u64,
    /// Devices eligible for newly wrapped content.
    pub devices: Vec<DeviceEntry>,
}

/// A personal identity's signed device directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceDirectory {
    /// Signed entries.
    pub body: DeviceDirectoryBody,
    /// Signature by the personal identity key.
    pub signature: SignatureBytes,
}

impl DeviceDirectory {
    /// Creates and signs a directory. Removing a device prevents it from
    /// receiving newly wrapped content but cannot erase content already held.
    ///
    /// # Errors
    ///
    /// Returns an error for duplicate or invalid device entries or signing.
    pub fn create(
        identity: &KeyPair,
        version: u64,
        devices: Vec<DeviceEntry>,
    ) -> Result<Self, AccessError> {
        validate_directory_entries(&devices)?;
        let body = DeviceDirectoryBody {
            identity: identity.public_key(),
            version,
            devices,
        };
        let signature = identity.sign(&directory_bytes(&body)?)?;
        Ok(Self { body, signature })
    }

    /// Returns recipient keys for sealing new objects to every enrolled device.
    ///
    /// # Errors
    ///
    /// Returns signature, entry validation, or key-identifier failure.
    pub fn recipient_keys(&self) -> Result<Vec<RecipientKey>, AccessError> {
        self.verify()?;
        self.body
            .devices
            .iter()
            .map(|device| {
                Ok(RecipientKey {
                    key_id: device.encryption_key.key_id()?,
                    key: device.encryption_key.clone(),
                })
            })
            .collect()
    }

    /// Creates a newer signed directory with one device added.
    ///
    /// # Errors
    ///
    /// Returns authentication when the signing key is not this directory's
    /// identity, conflict for a non-increasing version, or validation failure.
    pub fn with_added_device(
        &self,
        identity: &KeyPair,
        version: u64,
        entry: DeviceEntry,
    ) -> Result<Self, AccessError> {
        self.verify()?;
        if identity.public_key() != self.body.identity {
            return Err(AccessError::Authentication);
        }
        if version <= self.body.version {
            return Err(AccessError::Conflict);
        }
        let mut devices = self.body.devices.clone();
        devices.push(entry);
        Self::create(identity, version, devices)
    }

    /// Creates a newer signed directory with one device removed. Removing a
    /// device prevents future wraps only; previously wrapped content remains
    /// readable by that device.
    ///
    /// # Errors
    ///
    /// Returns authentication for a wrong identity, conflict for a
    /// non-increasing version or missing device, or validation failure when
    /// the last device would be removed.
    pub fn with_removed_device(
        &self,
        identity: &KeyPair,
        version: u64,
        device_id: &str,
    ) -> Result<Self, AccessError> {
        self.verify()?;
        if identity.public_key() != self.body.identity {
            return Err(AccessError::Authentication);
        }
        if version <= self.body.version {
            return Err(AccessError::Conflict);
        }
        let before = self.body.devices.len();
        let devices: Vec<DeviceEntry> = self
            .body
            .devices
            .iter()
            .filter(|device| device.device_id != device_id)
            .cloned()
            .collect();
        if devices.len() == before {
            return Err(AccessError::Invalid("unknown device identifier".into()));
        }
        Self::create(identity, version, devices)
    }

    /// Verifies the directory signature and device entries.
    ///
    /// # Errors
    ///
    /// Returns an authentication or validation error.
    pub fn verify(&self) -> Result<(), AccessError> {
        validate_directory_entries(&self.body.devices)?;
        verify_signature(
            &self.body.identity,
            &directory_bytes(&self.body)?,
            &self.signature,
        )
    }
}

fn validate_directory_entries(devices: &[DeviceEntry]) -> Result<(), AccessError> {
    if devices.is_empty() || devices.len() > 64 {
        return Err(AccessError::Invalid(
            "a device directory must contain 1..=64 devices".into(),
        ));
    }
    for (index, device) in devices.iter().enumerate() {
        if device.device_id.is_empty()
            || device.device_id.len() > 128
            || device.device_id.chars().any(char::is_control)
        {
            return Err(AccessError::Invalid("invalid device identifier".into()));
        }
        let prior_devices = devices.get(..index).unwrap_or(&[]);
        if prior_devices
            .iter()
            .any(|prior| prior.device_id == device.device_id)
        {
            return Err(AccessError::Invalid("duplicate device identifier".into()));
        }
    }
    Ok(())
}

fn directory_bytes(body: &DeviceDirectoryBody) -> Result<Vec<u8>, AccessError> {
    domain_json(DIRECTORY_DOMAIN, body)
}

/// Domain separator for node-signed service-terminated plaintext delivery.
// nosemgrep: semgrep.rust-hardcoded-crypto-assignment -- public domain separator, not key material
const SERVICE_DELIVERY_DOMAIN: &[u8] = b"quantlinks.integration.service-delivery.v1\0";

/// Node-decrypted service-terminated object returned over an authorized data
/// channel. The node is the protection boundary and signs this delivery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceObjectDelivery {
    /// Identifier of the signed sealed object that was decrypted.
    pub object_id: ObjectId,
    /// Authenticated sender of the original sealed object.
    pub sender: PublicKey,
    /// Authenticated metadata from the encrypted manifest.
    pub metadata: ObjectMetadata,
    /// Complete verified plaintext.
    pub plaintext: Vec<u8>,
    /// Integration service signature over the delivery, lowercase hex encoded
    /// so serialized delivery size is stable across signing calls.
    pub signature: String,
}

impl ServiceObjectDelivery {
    /// Builds and signs a service-terminated plaintext delivery.
    ///
    /// # Errors
    ///
    /// Returns signing or encoding failure.
    pub fn create(
        server: &KeyPair,
        object_id: ObjectId,
        sender: PublicKey,
        metadata: ObjectMetadata,
        plaintext: Vec<u8>,
    ) -> Result<Self, AccessError> {
        let mut delivery = Self {
            object_id,
            sender,
            metadata,
            plaintext,
            signature: String::new(),
        };
        let signature = server.sign(&service_delivery_bytes(&delivery)?)?;
        delivery.signature = crate::key::hex(signature.as_bytes());
        Ok(delivery)
    }

    /// Verifies the integration service signature and internal length.
    ///
    /// # Errors
    ///
    /// Returns authentication or validation failure.
    pub fn verify(&self, service: &PublicKey) -> Result<(), AccessError> {
        if self.plaintext.is_empty()
            || self.plaintext.len() > MAX_OBJECT_BYTES
            || u64::try_from(self.plaintext.len()).ok() != Some(self.metadata.length)
        {
            return Err(AccessError::Invalid(
                "service delivery length is invalid".into(),
            ));
        }
        let signature = decode_hex(&self.signature)?;
        verify_signature(
            service,
            &service_delivery_bytes(self)?,
            &SignatureBytes::from_bytes(signature),
        )
    }

    /// Reassembles opened-object fields after verifying the signature.
    ///
    /// # Errors
    ///
    /// Returns authentication or validation failure.
    pub fn open(&self, service: &PublicKey) -> Result<OpenedObject, AccessError> {
        self.verify(service)?;
        Ok(OpenedObject {
            sender: self.sender.clone(),
            metadata: self.metadata.clone(),
            plaintext: self.plaintext.clone(),
        })
    }
}

fn service_delivery_bytes(delivery: &ServiceObjectDelivery) -> Result<Vec<u8>, AccessError> {
    let unsigned = (
        &delivery.object_id,
        &delivery.sender,
        &delivery.metadata,
        &delivery.plaintext,
    );
    let encoded = serde_json::to_vec(&unsigned)?;
    let mut message =
        Vec::with_capacity(SERVICE_DELIVERY_DOMAIN.len().saturating_add(encoded.len()));
    message.extend_from_slice(SERVICE_DELIVERY_DOMAIN);
    message.extend_from_slice(&encoded);
    Ok(message)
}

/// A random nonce and authenticated ciphertext.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealedRecord {
    /// Suite-tagged sealed record containing its random nonce and tag.
    pub ciphertext: Vec<u8>,
}

/// A content key wrapped to one recipient device or service key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyWrap {
    /// Identifier of the key in the recipient directory.
    pub recipient_key_id: String,
    /// ML-KEM ciphertext establishing the wrapping secret.
    pub kem_ciphertext: Vec<u8>,
    /// Suite-tagged sealed record containing the wrapped content key.
    pub ciphertext: Vec<u8>,
}

/// Private metadata visible only to a content key holder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectMetadata {
    /// Suggested file name. Receivers treat it as untrusted display text.
    pub filename: String,
    /// Suggested media type. Receivers treat it as a hint.
    pub media_type: String,
    /// Plaintext byte length.
    pub length: u64,
}

/// Signed object body before identifier assignment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectBody {
    /// Format version.
    pub version: u16,
    /// Protection boundary and recipient mailbox.
    pub recipient: Recipient,
    /// Authenticated sender. Delivery relays do not need to decrypt this.
    pub sender: PublicKey,
    /// Creation time in Unix seconds.
    pub created_at: u64,
    /// Expiry time in Unix seconds; receivers reject content at or after it.
    pub expires_at: u64,
    /// Encrypted object metadata.
    pub manifest: SealedRecord,
    /// Encrypted chunks in order.
    pub chunks: Vec<SealedRecord>,
    /// Content-key wraps, one per recipient key.
    pub key_wraps: Vec<KeyWrap>,
}

/// SHA-384 identifier of a signed object.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ObjectId(Vec<u8>);

impl ObjectId {
    /// Constructs an object identifier from its 48-byte SHA-384 value.
    ///
    /// # Errors
    ///
    /// Returns an error when the value is not 48 bytes.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, AccessError> {
        if bytes.len() != 48 {
            return Err(AccessError::Invalid(
                "object identifiers are 48 bytes".into(),
            ));
        }
        Ok(Self(bytes))
    }

    /// Borrows the identifier bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_slice()
    }
}

/// Complete downloadable object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectDocument {
    /// Signed body.
    pub body: ObjectBody,
    /// SHA-384 identifier over the signed object, encoded for transport.
    pub id: ObjectId,
    /// Sender signature over the body.
    pub signature: SignatureBytes,
}

/// One recipient key available to a sender.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipientKey {
    /// Key identifier from a device directory or service record.
    pub key_id: String,
    /// Encryption public key.
    pub key: EncryptionKey,
}

/// Opens a verified object for one device or service key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenedObject {
    /// Verified sender.
    pub sender: PublicKey,
    /// Decrypted metadata.
    pub metadata: ObjectMetadata,
    /// Reassembled plaintext, verified as a complete object before return.
    pub plaintext: Vec<u8>,
}

impl ObjectDocument {
    /// Encrypts, signs, and identifies an object.
    ///
    /// # Errors
    ///
    /// Returns an error for empty or oversized content, invalid metadata,
    /// duplicate recipient keys, missing recipients, expiry, or crypto failure.
    #[allow(
        clippy::too_many_arguments,
        reason = "object construction names each public field explicitly"
    )]
    pub fn seal(
        sender: &KeyPair,
        recipient: Recipient,
        recipient_keys: &[RecipientKey],
        metadata: ObjectMetadata,
        plaintext: &[u8],
        created_at: u64,
        expires_at: u64,
    ) -> Result<Self, AccessError> {
        if plaintext.is_empty() || plaintext.len() > MAX_OBJECT_BYTES {
            return Err(AccessError::Invalid(
                "object content must be 1 byte to 64 MiB".into(),
            ));
        }
        if recipient.mailbox.is_empty()
            || recipient.mailbox.len() > 256
            || recipient.mailbox.chars().any(char::is_control)
        {
            return Err(AccessError::Invalid("invalid recipient mailbox".into()));
        }
        if expires_at <= created_at {
            return Err(AccessError::Expired);
        }
        validate_metadata(&metadata)?;
        if recipient_keys.is_empty() || recipient_keys.len() > 64 {
            return Err(AccessError::Invalid(
                "an object needs 1..=64 recipient keys".into(),
            ));
        }
        for (index, key) in recipient_keys.iter().enumerate() {
            if key.key_id.is_empty() || key.key_id.len() > 128 {
                return Err(AccessError::Invalid("invalid recipient key id".into()));
            }
            let prior_keys = recipient_keys.get(..index).unwrap_or(&[]);
            if prior_keys.iter().any(|prior| prior.key_id == key.key_id) {
                return Err(AccessError::Invalid("duplicate recipient key id".into()));
            }
        }
        let raw_key = Zeroizing::new(net_crypto::random_array::<32>()?);
        let content_key = AeadKey::from_bytes(raw_key.as_slice())?;
        let metadata_bytes = serde_json::to_vec(&metadata)?;
        if metadata_bytes.len() > 8192 {
            return Err(AccessError::Invalid("object metadata is too large".into()));
        }
        let manifest = seal_with_key(
            &content_key,
            &record_aad(&recipient, 0, b"manifest")?,
            &metadata_bytes,
        )?;
        let chunks = plaintext
            .chunks(OBJECT_CHUNK_BYTES)
            .enumerate()
            .map(|(index, chunk)| {
                let index_u64 = u64::try_from(index)
                    .map_err(|_| AccessError::Invalid("object has too many chunks".into()))?;
                seal_with_key(
                    &content_key,
                    &record_aad(&recipient, index_u64, b"chunk")?,
                    chunk,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        if chunks.len() > MAX_OBJECT_CHUNKS {
            return Err(AccessError::Invalid("object has too many chunks".into()));
        }
        let mut key_wraps = Vec::with_capacity(recipient_keys.len());
        let provider = AwsLcProvider::new();
        for target in recipient_keys {
            let (kem_ciphertext, shared) =
                provider.kem_encapsulate(&Suite::V1, &target.key.key()?)?;
            let wrapping_key = AeadKey::from_bytes(shared.as_bytes())?;
            let wrap = seal_with_key(
                &wrapping_key,
                &wrap_aad(&recipient, &target.key_id)?,
                raw_key.as_slice(),
            )?;
            key_wraps.push(KeyWrap {
                recipient_key_id: target.key_id.clone(),
                kem_ciphertext: kem_ciphertext.as_bytes().to_vec(),
                ciphertext: wrap.ciphertext,
            });
        }
        let body = ObjectBody {
            version: 1,
            recipient,
            sender: sender.public_key(),
            created_at,
            expires_at,
            manifest,
            chunks,
            key_wraps,
        };
        let signature = sender.sign(&object_body_bytes(&body)?)?;
        let mut signed = object_body_bytes(&body)?;
        signed.extend_from_slice(signature.as_bytes());
        let id = ObjectId(net_crypto::hash::sha384(&signed)?.to_vec());
        Ok(Self {
            body,
            id,
            signature,
        })
    }

    /// Verifies the identifier, sender signature, and expiry bounds.
    ///
    /// # Errors
    ///
    /// Returns an authentication, expiry, or validation error.
    pub fn verify(&self, now: u64) -> Result<(), AccessError> {
        if self.body.version != 1 {
            return Err(AccessError::Invalid("unsupported object version".into()));
        }
        if now < self.body.created_at {
            return Err(AccessError::Invalid("object is from the future".into()));
        }
        if now >= self.body.expires_at {
            return Err(AccessError::Expired);
        }
        verify_signature(
            &self.body.sender,
            &object_body_bytes(&self.body)?,
            &self.signature,
        )?;
        let mut signed = object_body_bytes(&self.body)?;
        signed.extend_from_slice(self.signature.as_bytes());
        if self.id.0.len() != 48 || net_crypto::hash::sha384(&signed)?.as_slice() != self.id.0 {
            return Err(AccessError::Authentication);
        }
        if self.body.chunks.is_empty() || self.body.chunks.len() > MAX_OBJECT_CHUNKS {
            return Err(AccessError::Invalid("invalid object chunk count".into()));
        }
        if self.body.key_wraps.len() > 64 {
            return Err(AccessError::Invalid("too many key wraps".into()));
        }
        Ok(())
    }

    /// Opens an object with a recipient key. All chunks and metadata are
    /// authenticated and the complete object is returned only after success.
    ///
    /// # Errors
    ///
    /// Returns an authentication, expiry, validation, or crypto failure.
    pub fn open(
        &self,
        recipient: &EncryptionKeyPair,
        now: u64,
    ) -> Result<OpenedObject, AccessError> {
        self.verify(now)?;
        let wrap = self
            .body
            .key_wraps
            .iter()
            .find(|wrap| wrap.recipient_key_id == recipient.key_id)
            .ok_or(AccessError::Authentication)?;
        let provider = AwsLcProvider::new();
        let ciphertext = KemCiphertext::from_bytes(&wrap.kem_ciphertext)?;
        let shared =
            provider.kem_decapsulate(&Suite::V1, recipient.inner.secret_key(), &ciphertext)?;
        let wrapping_key = AeadKey::from_bytes(shared.as_bytes())?;
        let raw_key = Zeroizing::new(open_record(
            &provider,
            &Suite::V1,
            &wrapping_key,
            &wrap_aad(&self.body.recipient, &wrap.recipient_key_id)?,
            &wrap.ciphertext,
        )?);
        let content_key = AeadKey::from_bytes(&raw_key)?;
        let metadata_bytes = open_record(
            &provider,
            &Suite::V1,
            &content_key,
            &record_aad(&self.body.recipient, 0, b"manifest")?,
            &self.body.manifest.ciphertext,
        )?;
        if metadata_bytes.len() > 8192 {
            return Err(AccessError::Invalid("object metadata is too large".into()));
        }
        let metadata: ObjectMetadata = serde_json::from_slice(&metadata_bytes)?;
        validate_metadata(&metadata)?;
        let expected_length = usize::try_from(metadata.length)
            .map_err(|_| AccessError::Invalid("object length is not representable".into()))?;
        if expected_length == 0 || expected_length > MAX_OBJECT_BYTES {
            return Err(AccessError::Invalid(
                "object length is outside limits".into(),
            ));
        }
        let mut plaintext = Vec::with_capacity(expected_length);
        for (index, chunk) in self.body.chunks.iter().enumerate() {
            let index_u64 = u64::try_from(index)
                .map_err(|_| AccessError::Invalid("object has too many chunks".into()))?;
            let opened = open_record(
                &provider,
                &Suite::V1,
                &content_key,
                &record_aad(&self.body.recipient, index_u64, b"chunk")?,
                &chunk.ciphertext,
            )?;
            if plaintext.len().saturating_add(opened.len()) > MAX_OBJECT_BYTES {
                return Err(AccessError::Invalid(
                    "object expands beyond its limit".into(),
                ));
            }
            plaintext.extend_from_slice(&opened);
        }
        if plaintext.len() != expected_length {
            return Err(AccessError::Authentication);
        }
        Ok(OpenedObject {
            sender: self.body.sender.clone(),
            metadata,
            plaintext,
        })
    }
}

fn validate_metadata(metadata: &ObjectMetadata) -> Result<(), AccessError> {
    if metadata.filename.is_empty()
        || metadata.filename.len() > 512
        || metadata.filename.chars().any(char::is_control)
    {
        return Err(AccessError::Invalid("invalid object filename".into()));
    }
    if metadata.media_type.len() > 128
        || metadata
            .media_type
            .chars()
            .any(|character| !character.is_ascii_graphic())
    {
        return Err(AccessError::Invalid("invalid media type hint".into()));
    }
    Ok(())
}

fn seal_with_key(
    key: &AeadKey,
    associated: &[u8],
    plaintext: &[u8],
) -> Result<SealedRecord, AccessError> {
    let nonce_bytes = net_crypto::random_array::<12>()?;
    let nonce = Nonce::from_bytes(&nonce_bytes)?;
    let ciphertext = seal_record(
        &AwsLcProvider::new(),
        &Suite::V1,
        key,
        &nonce,
        associated,
        plaintext,
    )?;
    Ok(SealedRecord { ciphertext })
}

fn object_body_bytes(body: &ObjectBody) -> Result<Vec<u8>, AccessError> {
    domain_json(OBJECT_DOMAIN, body)
}

fn record_aad(recipient: &Recipient, index: u64, kind: &[u8]) -> Result<Vec<u8>, AccessError> {
    let mut associated = Vec::from(RECORD_DOMAIN);
    associated.extend_from_slice(kind);
    associated.extend_from_slice(&serde_json::to_vec(recipient)?);
    associated.extend_from_slice(&index.to_be_bytes());
    Ok(associated)
}

fn wrap_aad(recipient: &Recipient, key_id: &str) -> Result<Vec<u8>, AccessError> {
    let mut associated = Vec::from(WRAP_DOMAIN);
    associated.extend_from_slice(&serde_json::to_vec(recipient)?);
    associated.extend_from_slice(key_id.as_bytes());
    Ok(associated)
}

fn domain_json<T: Serialize>(domain: &[u8], value: &T) -> Result<Vec<u8>, AccessError> {
    let encoded = serde_json::to_vec(value)?;
    let mut output = Vec::with_capacity(domain.len().saturating_add(encoded.len()));
    output.extend_from_slice(domain);
    output.extend_from_slice(&encoded);
    Ok(output)
}

#[allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    reason = "signature hex decoding bounds-checks the even length before two-byte indexing"
)]
fn decode_hex(text: &str) -> Result<Vec<u8>, AccessError> {
    if !text.len().is_multiple_of(2) {
        return Err(AccessError::Authentication);
    }
    let bytes = text.as_bytes();
    let mut output = Vec::with_capacity(bytes.len() / 2);
    let mut index = 0;
    while index < bytes.len() {
        let pair = core::str::from_utf8(&bytes[index..index + 2])
            .map_err(|_| AccessError::Authentication)?;
        output.push(u8::from_str_radix(pair, 16).map_err(|_| AccessError::Authentication)?);
        index += 2;
    }
    Ok(output)
}
