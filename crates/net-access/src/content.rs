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
use crate::wire::{decode_canonical, domain_bytes};

/// Domain separator for object signatures and identifiers.
const OBJECT_DOMAIN: &[u8] = b"quantlinks.integration.object.v2\0";
/// Domain separator for sealed metadata and chunks.
const RECORD_DOMAIN: &[u8] = b"quantlinks.integration.record.v2\0";
/// Domain separator for wrapped content keys.
const WRAP_DOMAIN: &[u8] = b"quantlinks.integration.wrap.v2\0";
/// Domain separator for device directories.
const DIRECTORY_DOMAIN: &[u8] = b"quantlinks.integration.directory.v1\0";
/// Largest object accepted by this implementation.
pub const MAX_OBJECT_BYTES: usize = 64 * 1024 * 1024;
/// Plaintext bytes in one encrypted chunk.
pub const OBJECT_CHUNK_BYTES: usize = 256 * 1024;
/// Largest number of chunks in one object.
pub const MAX_OBJECT_CHUNKS: usize = 256;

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
#[serde(deny_unknown_fields)]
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
    pub(crate) fn duplicate(&self) -> Result<Self, AccessError> {
        Self::decode_secret(&Zeroizing::new(self.encode_secret()?))
    }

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

/// Object container format version.
pub const OBJECT_VERSION: u16 = 2;
/// Domain separator for node-signed service-terminated plaintext delivery.
// nosemgrep: semgrep.rust-hardcoded-crypto-assignment -- public domain separator, not key material
const SERVICE_DELIVERY_DOMAIN: &[u8] = b"quantlinks.integration.service-delivery.v2\0";
/// Leading bytes of a sealed object container.
pub const OBJECT_MAGIC: [u8; 4] = *b"QLO2";
/// Leading bytes of a service delivery container.
pub const DELIVERY_MAGIC: [u8; 4] = *b"QLS2";
/// Bytes before the signed header body: magic, body length, signature length.
pub const CONTAINER_PREAMBLE: usize = 12;
/// Largest accepted header body.
pub const MAX_HEADER_BYTES: usize = 512 * 1024;
/// Largest accepted encoded container.
pub const MAX_CONTAINER_BYTES: usize = 66 * 1024 * 1024;
/// Overhead of one suite-tagged sealed record.
pub const SEALED_OVERHEAD: usize = 8 + 12 + 16;
/// Accepted clock difference between sender and receiver, in seconds.
pub const CLOCK_SKEW_SECS: u64 = 300;
const DIGEST_BYTES: usize = 48;
const SIGNATURE_BYTES: usize = net_crypto::suite::ML_DSA_87_SIGNATURE_LEN;
const MAX_METADATA_BYTES: usize = 8192;

fn widen(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

fn narrow(value: u64) -> Result<usize, AccessError> {
    usize::try_from(value).map_err(|_| AccessError::Invalid("size is not representable".into()))
}

/// Where each chunk of a container lives. Every chunk but the last carries
/// [`OBJECT_CHUNK_BYTES`] of plaintext plus a fixed overhead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkLayout {
    data_offset: u64,
    length: u64,
    overhead: u64,
    digests: Vec<u8>,
}

impl ChunkLayout {
    fn new(
        length: u64,
        overhead: usize,
        digests: &[u8],
        data_offset: usize,
    ) -> Result<Self, AccessError> {
        if length == 0 || length > widen(MAX_OBJECT_BYTES) {
            return Err(AccessError::Invalid(
                "object content must be 1 byte to 64 MiB".into(),
            ));
        }
        let count = length.div_ceil(widen(OBJECT_CHUNK_BYTES));
        if widen(digests.len()) != count.saturating_mul(widen(DIGEST_BYTES)) {
            return Err(AccessError::Invalid("invalid object chunk count".into()));
        }
        Ok(Self {
            data_offset: widen(data_offset),
            length,
            overhead: widen(overhead),
            digests: digests.to_vec(),
        })
    }

    /// Plaintext length of the whole container.
    #[must_use]
    pub const fn length(&self) -> u64 {
        self.length
    }

    /// Number of chunks.
    #[must_use]
    pub fn count(&self) -> u64 {
        self.length.div_ceil(widen(OBJECT_CHUNK_BYTES))
    }

    /// Offset of the first chunk, which is also the encoded header length.
    #[must_use]
    pub const fn header_len(&self) -> u64 {
        self.data_offset
    }

    /// Length of the complete encoded container.
    #[must_use]
    pub fn total_len(&self) -> u64 {
        self.data_offset
            .saturating_add(self.length)
            .saturating_add(self.count().saturating_mul(self.overhead))
    }

    /// Index of the chunk holding plaintext byte `offset`.
    #[must_use]
    pub fn index_of(&self, offset: u64) -> u64 {
        offset.checked_div(widen(OBJECT_CHUNK_BYTES)).unwrap_or(0)
    }

    fn plain_len(&self, index: u64) -> Result<u64, AccessError> {
        if index >= self.count() {
            return Err(AccessError::Invalid(
                "chunk index is outside the object".into(),
            ));
        }
        let chunk = widen(OBJECT_CHUNK_BYTES);
        Ok(self
            .length
            .saturating_sub(index.saturating_mul(chunk))
            .min(chunk))
    }

    /// Returns the encoded offset and length of chunk `index`.
    ///
    /// # Errors
    ///
    /// Returns an error when the index is out of range.
    pub fn span(&self, index: u64) -> Result<(u64, u64), AccessError> {
        let stride = widen(OBJECT_CHUNK_BYTES).saturating_add(self.overhead);
        Ok((
            self.data_offset
                .saturating_add(index.saturating_mul(stride)),
            self.plain_len(index)?.saturating_add(self.overhead),
        ))
    }

    /// Checks one encoded chunk against the digest in the signed header.
    ///
    /// # Errors
    ///
    /// Returns authentication failure when the chunk differs.
    pub fn verify(&self, index: u64, chunk: &[u8]) -> Result<(), AccessError> {
        let (_, expected) = self.span(index)?;
        if widen(chunk.len()) != expected {
            return Err(AccessError::Authentication);
        }
        let digest = self
            .digests
            .chunks(DIGEST_BYTES)
            .nth(narrow(index)?)
            .ok_or(AccessError::Authentication)?;
        if net_crypto::hash::sha384(chunk)?.as_slice() != digest {
            return Err(AccessError::Authentication);
        }
        Ok(())
    }

    fn verify_all(&self, chunks: &[Vec<u8>]) -> Result<(), AccessError> {
        if widen(chunks.len()) != self.count() {
            return Err(AccessError::Invalid("invalid object chunk count".into()));
        }
        for (index, chunk) in (0_u64..).zip(chunks) {
            self.verify(index, chunk)?;
        }
        Ok(())
    }

    fn split(&self, mut rest: &[u8]) -> Result<Vec<Vec<u8>>, AccessError> {
        let mut chunks = Vec::new();
        for index in 0..self.count() {
            let (_, length) = self.span(index)?;
            let (chunk, tail) = rest
                .split_at_checked(narrow(length)?)
                .ok_or_else(|| AccessError::Encoding("container is truncated".into()))?;
            chunks.push(chunk.to_vec());
            rest = tail;
        }
        if !rest.is_empty() {
            return Err(AccessError::Encoding("container has trailing bytes".into()));
        }
        Ok(chunks)
    }
}

fn commit_chunks<'a>(chunks: impl IntoIterator<Item = &'a [u8]>) -> Result<Vec<u8>, AccessError> {
    let mut digests = Vec::new();
    for chunk in chunks {
        digests.extend_from_slice(&net_crypto::hash::sha384(chunk)?);
    }
    Ok(digests)
}

/// Reads the total encoded header length from the first
/// [`CONTAINER_PREAMBLE`] bytes of either container kind.
///
/// # Errors
///
/// Returns an encoding error for a short, unknown, or oversized preamble.
pub fn header_length(preamble: &[u8]) -> Result<usize, AccessError> {
    let invalid = || AccessError::Encoding("invalid container preamble".into());
    let (magic, rest) = preamble.split_at_checked(4).ok_or_else(invalid)?;
    if magic != OBJECT_MAGIC && magic != DELIVERY_MAGIC {
        return Err(invalid());
    }
    let (body, rest) = rest.split_first_chunk::<4>().ok_or_else(invalid)?;
    let (signature, _) = rest.split_first_chunk::<4>().ok_or_else(invalid)?;
    let body = narrow(u64::from(u32::from_be_bytes(*body)))?;
    let signature = narrow(u64::from(u32::from_be_bytes(*signature)))?;
    if body == 0 || body > MAX_HEADER_BYTES || signature != SIGNATURE_BYTES {
        return Err(invalid());
    }
    Ok(CONTAINER_PREAMBLE
        .saturating_add(body)
        .saturating_add(signature))
}

fn encode_header(magic: [u8; 4], body: &[u8], signature: &[u8]) -> Result<Vec<u8>, AccessError> {
    if body.len() > MAX_HEADER_BYTES {
        return Err(AccessError::Invalid("object header is too large".into()));
    }
    let mut output = Vec::with_capacity(
        CONTAINER_PREAMBLE
            .saturating_add(body.len())
            .saturating_add(signature.len()),
    );
    output.extend_from_slice(&magic);
    for part in [body, signature] {
        let length = u32::try_from(part.len())
            .map_err(|_| AccessError::Invalid("object header is too large".into()))?;
        output.extend_from_slice(&length.to_be_bytes());
    }
    output.extend_from_slice(body);
    output.extend_from_slice(signature);
    Ok(output)
}

struct RawHeader<'a> {
    body: &'a [u8],
    signature: SignatureBytes,
    rest: &'a [u8],
    length: usize,
}

fn split_header(magic: [u8; 4], bytes: &[u8]) -> Result<RawHeader<'_>, AccessError> {
    let truncated = || AccessError::Encoding("container is truncated".into());
    if !bytes.starts_with(&magic) {
        return Err(AccessError::Encoding("unexpected container kind".into()));
    }
    let length = header_length(bytes)?;
    let (header, rest) = bytes.split_at_checked(length).ok_or_else(truncated)?;
    let payload = header.get(CONTAINER_PREAMBLE..).ok_or_else(truncated)?;
    let (body, signature) = payload
        .split_at_checked(payload.len().saturating_sub(SIGNATURE_BYTES))
        .ok_or_else(truncated)?;
    Ok(RawHeader {
        body,
        signature: SignatureBytes::from_bytes(signature.to_vec()),
        rest,
        length,
    })
}

fn prefixed(domain: &[u8], body: &[u8]) -> Vec<u8> {
    let mut message = Vec::with_capacity(domain.len().saturating_add(body.len()));
    message.extend_from_slice(domain);
    message.extend_from_slice(body);
    message
}

fn assemble(header: Vec<u8>, chunks: &[Vec<u8>]) -> Vec<u8> {
    let mut output = header;
    for chunk in chunks {
        output.extend_from_slice(chunk);
    }
    output
}

/// Content encoding applied before sealing. Only `identity` exists; any
/// compression scheme fails to decode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ContentEncoding {
    /// Plaintext is stored unchanged.
    Identity,
}

/// Signed header body of a service delivery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DeliveryBody {
    version: u16,
    encoding: ContentEncoding,
    object_id: ObjectId,
    #[serde(with = "crate::wire::public_key")]
    sender: PublicKey,
    recipient: Recipient,
    metadata: ObjectMetadata,
    #[serde(with = "crate::wire::bytes")]
    chunk_digests: Vec<u8>,
}

/// Header of a service delivery that has passed signature verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryHeader {
    body: DeliveryBody,
    layout: ChunkLayout,
}

impl DeliveryHeader {
    /// Parses and verifies one encoded delivery header.
    ///
    /// # Errors
    ///
    /// Returns encoding or authentication failure.
    pub fn verify(bytes: &[u8], service: &PublicKey) -> Result<Self, AccessError> {
        let (header, rest) = Self::parse(bytes, service)?;
        if !rest.is_empty() {
            return Err(AccessError::Encoding("header has trailing bytes".into()));
        }
        Ok(header)
    }

    fn parse<'a>(bytes: &'a [u8], service: &PublicKey) -> Result<(Self, &'a [u8]), AccessError> {
        let raw = split_header(DELIVERY_MAGIC, bytes)?;
        verify_signature(
            service,
            &prefixed(SERVICE_DELIVERY_DOMAIN, raw.body),
            &raw.signature,
        )?;
        let body: DeliveryBody = decode_canonical(raw.body)?;
        if body.version != OBJECT_VERSION || body.recipient.mode != ContentMode::ServiceTerminated {
            return Err(AccessError::Invalid("unsupported service delivery".into()));
        }
        validate_metadata(&body.metadata)?;
        let layout = ChunkLayout::new(body.metadata.length, 0, &body.chunk_digests, raw.length)?;
        Ok((Self { body, layout }, raw.rest))
    }

    /// Chunk positions and digests.
    #[must_use]
    pub const fn layout(&self) -> &ChunkLayout {
        &self.layout
    }

    /// Identifier of the sealed object this delivery came from.
    #[must_use]
    pub const fn object_id(&self) -> &ObjectId {
        &self.body.object_id
    }

    /// Authenticated sender of the sealed object.
    #[must_use]
    pub const fn sender(&self) -> &PublicKey {
        &self.body.sender
    }

    /// Recipient service mailbox.
    #[must_use]
    pub const fn recipient(&self) -> &Recipient {
        &self.body.recipient
    }

    /// Authenticated metadata.
    #[must_use]
    pub const fn metadata(&self) -> &ObjectMetadata {
        &self.body.metadata
    }
}

/// Node-decrypted service-terminated object returned over an authorized data
/// channel. It uses the same signed-header and committed-chunk layout as a
/// sealed object, so ranges can be verified independently.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceObjectDelivery {
    /// Identifier of the signed sealed object that was decrypted.
    pub object_id: ObjectId,
    /// Authenticated sender of the original sealed object.
    pub sender: PublicKey,
    /// Authenticated metadata from the encrypted manifest.
    pub metadata: ObjectMetadata,
    /// Complete verified plaintext.
    pub plaintext: Vec<u8>,
    encoded: Vec<u8>,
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
        recipient: Recipient,
        opened: OpenedObject,
    ) -> Result<Self, AccessError> {
        let body = DeliveryBody {
            version: OBJECT_VERSION,
            encoding: ContentEncoding::Identity,
            object_id,
            sender: opened.sender,
            recipient,
            metadata: opened.metadata,
            chunk_digests: commit_chunks(opened.plaintext.chunks(OBJECT_CHUNK_BYTES))?,
        };
        let encoded_body = serde_json::to_vec(&body)?;
        let signature = server.sign(&prefixed(SERVICE_DELIVERY_DOMAIN, &encoded_body))?;
        let mut encoded = encode_header(DELIVERY_MAGIC, &encoded_body, signature.as_bytes())?;
        encoded.extend_from_slice(&opened.plaintext);
        Ok(Self {
            object_id: body.object_id,
            sender: body.sender,
            metadata: body.metadata,
            plaintext: opened.plaintext,
            encoded,
        })
    }

    /// Borrows the encoded delivery container.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.encoded
    }

    /// Decodes a delivery after verifying its header and every chunk.
    ///
    /// # Errors
    ///
    /// Returns encoding or authentication failure.
    pub fn decode(bytes: &[u8], service: &PublicKey) -> Result<Self, AccessError> {
        let (header, rest) = DeliveryHeader::parse(bytes, service)?;
        header.layout.verify_all(&header.layout.split(rest)?)?;
        Ok(Self {
            object_id: header.body.object_id,
            sender: header.body.sender,
            metadata: header.body.metadata,
            plaintext: rest.to_vec(),
            encoded: bytes.to_vec(),
        })
    }

    /// Re-verifies the integration service signature and contents.
    ///
    /// # Errors
    ///
    /// Returns authentication or validation failure.
    pub fn verify(&self, service: &PublicKey) -> Result<(), AccessError> {
        Self::decode(&self.encoded, service).map(drop)
    }

    /// Returns opened-object fields.
    #[must_use]
    pub fn into_opened(self) -> OpenedObject {
        OpenedObject {
            sender: self.sender,
            metadata: self.metadata,
            plaintext: self.plaintext,
        }
    }
}

/// A random nonce and authenticated ciphertext.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SealedRecord {
    /// Suite-tagged sealed record containing its random nonce and tag.
    #[serde(with = "crate::wire::bytes")]
    pub ciphertext: Vec<u8>,
}

/// A content key wrapped to one recipient device or service key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyWrap {
    /// Identifier of the key in the recipient directory.
    pub recipient_key_id: String,
    /// ML-KEM ciphertext establishing the wrapping secret.
    #[serde(with = "crate::wire::bytes")]
    pub kem_ciphertext: Vec<u8>,
    /// Suite-tagged sealed record containing the wrapped content key.
    #[serde(with = "crate::wire::bytes")]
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

/// Signed object header body. It commits to every chunk by digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectBody {
    /// Format version.
    pub version: u16,
    /// Content encoding. Compression is unsupported.
    pub encoding: ContentEncoding,
    /// Protection boundary and recipient mailbox.
    pub recipient: Recipient,
    /// Authenticated sender. Delivery relays do not need to decrypt this.
    #[serde(with = "crate::wire::public_key")]
    pub sender: PublicKey,
    /// Creation time in Unix seconds.
    pub created_at: u64,
    /// Expiry time in Unix seconds; receivers reject content at or after it.
    pub expires_at: u64,
    /// Plaintext length, which fixes every chunk position.
    pub length: u64,
    /// Encrypted object metadata.
    pub manifest: SealedRecord,
    /// Concatenated SHA-384 digests of the sealed chunks, in order.
    #[serde(with = "crate::wire::bytes")]
    pub chunk_digests: Vec<u8>,
    /// Content-key wraps, one per recipient key.
    pub key_wraps: Vec<KeyWrap>,
}

/// SHA-384 identifier of a signed object.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ObjectId(#[serde(with = "crate::wire::bytes")] Vec<u8>);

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

fn object_id(body: &[u8], signature: &SignatureBytes) -> Result<ObjectId, AccessError> {
    let mut signed = prefixed(OBJECT_DOMAIN, body);
    signed.extend_from_slice(signature.as_bytes());
    Ok(ObjectId(net_crypto::hash::sha384(&signed)?.to_vec()))
}

impl ObjectBody {
    fn layout(&self, header_len: usize) -> Result<ChunkLayout, AccessError> {
        if self.version != OBJECT_VERSION {
            return Err(AccessError::Invalid("unsupported object version".into()));
        }
        validate_mailbox(&self.recipient.mailbox)?;
        if self.expires_at <= self.created_at {
            return Err(AccessError::Expired);
        }
        if self.manifest.ciphertext.len() > MAX_METADATA_BYTES + SEALED_OVERHEAD {
            return Err(AccessError::Invalid("object metadata is too large".into()));
        }
        if self.key_wraps.is_empty() || self.key_wraps.len() > 64 {
            return Err(AccessError::Invalid(
                "an object needs 1..=64 recipient keys".into(),
            ));
        }
        ChunkLayout::new(
            self.length,
            SEALED_OVERHEAD,
            &self.chunk_digests,
            header_len,
        )
    }

    /// Checks that `now` lies inside the validity window.
    ///
    /// # Errors
    ///
    /// Returns expiry or a creation time too far in the future.
    pub fn check_time(&self, now: u64) -> Result<(), AccessError> {
        if now.saturating_add(CLOCK_SKEW_SECS) < self.created_at {
            return Err(AccessError::Invalid("object is from the future".into()));
        }
        if now >= self.expires_at {
            return Err(AccessError::Expired);
        }
        Ok(())
    }
}

/// Object header whose sender signature has been verified over the exact
/// received bytes. It is enough to authenticate any single chunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectHeader {
    body: ObjectBody,
    id: ObjectId,
    signature: SignatureBytes,
    layout: ChunkLayout,
    encoded: Vec<u8>,
}

impl ObjectHeader {
    /// Parses and verifies one encoded header without checking the clock.
    ///
    /// # Errors
    ///
    /// Returns encoding, validation, or authentication failure.
    pub fn parse(bytes: &[u8]) -> Result<Self, AccessError> {
        let (header, rest) = Self::split(bytes)?;
        if !rest.is_empty() {
            return Err(AccessError::Encoding("header has trailing bytes".into()));
        }
        Ok(header)
    }

    fn split(bytes: &[u8]) -> Result<(Self, &[u8]), AccessError> {
        let raw = split_header(OBJECT_MAGIC, bytes)?;
        let body: ObjectBody = decode_canonical(raw.body)?;
        let layout = body.layout(raw.length)?;
        verify_signature(
            &body.sender,
            &prefixed(OBJECT_DOMAIN, raw.body),
            &raw.signature,
        )?;
        Ok((
            Self {
                id: object_id(raw.body, &raw.signature)?,
                body,
                signature: raw.signature,
                layout,
                encoded: bytes.get(..raw.length).unwrap_or_default().to_vec(),
            },
            raw.rest,
        ))
    }

    /// Parses and verifies one encoded header valid at `now`.
    ///
    /// # Errors
    ///
    /// Returns encoding, authentication, or expiry failure.
    pub fn verify(bytes: &[u8], now: u64) -> Result<Self, AccessError> {
        let header = Self::parse(bytes)?;
        header.body.check_time(now)?;
        Ok(header)
    }

    /// Verified signed fields.
    #[must_use]
    pub const fn body(&self) -> &ObjectBody {
        &self.body
    }

    /// Object identifier.
    #[must_use]
    pub const fn id(&self) -> &ObjectId {
        &self.id
    }

    /// Chunk positions and digests.
    #[must_use]
    pub const fn layout(&self) -> &ChunkLayout {
        &self.layout
    }

    /// Exact encoded header bytes.
    #[must_use]
    pub fn encoded(&self) -> &[u8] {
        &self.encoded
    }

    /// Unwraps the content key so individual chunks can be decrypted.
    ///
    /// # Errors
    ///
    /// Returns authentication failure when this key has no valid wrap.
    pub fn opener(&self, recipient: &EncryptionKeyPair) -> Result<ObjectOpener, AccessError> {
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
        let key = AeadKey::from_bytes(&raw_key)?;
        let metadata_bytes = open_record(
            &provider,
            &Suite::V1,
            &key,
            &record_aad(&self.body.recipient, self.body.length, 0, b"manifest")?,
            &self.body.manifest.ciphertext,
        )?;
        let metadata: ObjectMetadata = serde_json::from_slice(&metadata_bytes)?;
        validate_metadata(&metadata)?;
        if metadata.length != self.body.length {
            return Err(AccessError::Authentication);
        }
        Ok(ObjectOpener {
            key,
            metadata,
            recipient: self.body.recipient.clone(),
            layout: self.layout.clone(),
        })
    }

    /// Reassembles a complete object after checking every chunk.
    ///
    /// # Errors
    ///
    /// Returns authentication failure for missing or altered chunks.
    pub fn assemble(&self, chunks: Vec<Vec<u8>>) -> Result<ObjectDocument, AccessError> {
        self.layout.verify_all(&chunks)?;
        Ok(ObjectDocument {
            body: self.body.clone(),
            id: self.id.clone(),
            signature: self.signature.clone(),
            chunks,
        })
    }
}

/// Per-chunk decryptor derived from a verified header.
pub struct ObjectOpener {
    key: AeadKey,
    metadata: ObjectMetadata,
    recipient: Recipient,
    layout: ChunkLayout,
}

impl core::fmt::Debug for ObjectOpener {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("ObjectOpener")
            .field("length", &self.layout.length)
            .finish_non_exhaustive()
    }
}

impl ObjectOpener {
    /// Decrypted metadata.
    #[must_use]
    pub const fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    /// Verifies and decrypts one chunk.
    ///
    /// # Errors
    ///
    /// Returns authentication failure when the chunk was altered.
    pub fn open_chunk(&self, index: u64, chunk: &[u8]) -> Result<Vec<u8>, AccessError> {
        self.layout.verify(index, chunk)?;
        let plain = open_record(
            &AwsLcProvider::new(),
            &Suite::V1,
            &self.key,
            &record_aad(&self.recipient, self.layout.length, index, b"chunk")?,
            chunk,
        )?;
        if widen(plain.len()) != self.layout.plain_len(index)? {
            return Err(AccessError::Authentication);
        }
        Ok(plain.to_vec())
    }
}

/// Complete downloadable object. Its wire form is the binary container from
/// [`ObjectDocument::encode`]; embedded in JSON it is one base64 string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectDocument {
    /// Signed body.
    pub body: ObjectBody,
    /// SHA-384 identifier over the signed header.
    pub id: ObjectId,
    /// Sender signature over the body.
    pub signature: SignatureBytes,
    /// Sealed chunks in order.
    pub chunks: Vec<Vec<u8>>,
}

impl Serialize for ObjectDocument {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let encoded = self.encode().map_err(serde::ser::Error::custom)?;
        crate::wire::bytes::serialize(&encoded, serializer)
    }
}

impl<'de> Deserialize<'de> for ObjectDocument {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let encoded = crate::wire::bytes::deserialize(deserializer)?;
        Self::decode(&encoded).map_err(serde::de::Error::custom)
    }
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

pub(crate) fn validate_mailbox(mailbox: &str) -> Result<(), AccessError> {
    if mailbox.is_empty() || mailbox.len() > 256 || mailbox.chars().any(char::is_control) {
        return Err(AccessError::Invalid("invalid recipient mailbox".into()));
    }
    Ok(())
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
        validate_mailbox(&recipient.mailbox)?;
        if expires_at <= created_at {
            return Err(AccessError::Expired);
        }
        validate_metadata(&metadata)?;
        let length = widen(plaintext.len());
        if metadata.length != length {
            return Err(AccessError::Invalid(
                "metadata length does not match the content".into(),
            ));
        }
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
        if metadata_bytes.len() > MAX_METADATA_BYTES {
            return Err(AccessError::Invalid("object metadata is too large".into()));
        }
        let manifest = SealedRecord {
            ciphertext: seal_with_key(
                &content_key,
                &record_aad(&recipient, length, 0, b"manifest")?,
                &metadata_bytes,
            )?,
        };
        let chunks = (0_u64..)
            .zip(plaintext.chunks(OBJECT_CHUNK_BYTES))
            .map(|(index, chunk)| {
                seal_with_key(
                    &content_key,
                    &record_aad(&recipient, length, index, b"chunk")?,
                    chunk,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut key_wraps = Vec::with_capacity(recipient_keys.len());
        let provider = AwsLcProvider::new();
        for target in recipient_keys {
            let (kem_ciphertext, shared) =
                provider.kem_encapsulate(&Suite::V1, &target.key.key()?)?;
            let wrapping_key = AeadKey::from_bytes(shared.as_bytes())?;
            key_wraps.push(KeyWrap {
                recipient_key_id: target.key_id.clone(),
                kem_ciphertext: kem_ciphertext.as_bytes().to_vec(),
                ciphertext: seal_with_key(
                    &wrapping_key,
                    &wrap_aad(&recipient, &target.key_id)?,
                    raw_key.as_slice(),
                )?,
            });
        }
        let body = ObjectBody {
            version: OBJECT_VERSION,
            encoding: ContentEncoding::Identity,
            recipient,
            sender: sender.public_key(),
            created_at,
            expires_at,
            length,
            manifest,
            chunk_digests: commit_chunks(chunks.iter().map(Vec::as_slice))?,
            key_wraps,
        };
        let encoded = serde_json::to_vec(&body)?;
        if encoded.len() > MAX_HEADER_BYTES {
            return Err(AccessError::Invalid("object header is too large".into()));
        }
        let signature = sender.sign(&prefixed(OBJECT_DOMAIN, &encoded))?;
        Ok(Self {
            id: object_id(&encoded, &signature)?,
            body,
            signature,
            chunks,
        })
    }

    /// Encodes the header: preamble, canonical body, and signature.
    ///
    /// # Errors
    ///
    /// Returns an encoding failure.
    pub fn encode_header(&self) -> Result<Vec<u8>, AccessError> {
        encode_header(
            OBJECT_MAGIC,
            &serde_json::to_vec(&self.body)?,
            self.signature.as_bytes(),
        )
    }

    /// Encodes the complete binary container.
    ///
    /// # Errors
    ///
    /// Returns an encoding failure.
    pub fn encode(&self) -> Result<Vec<u8>, AccessError> {
        Ok(assemble(self.encode_header()?, &self.chunks))
    }

    /// Decodes a container, verifying the signature and every chunk. The
    /// caller still checks validity time with [`ObjectDocument::verify`].
    ///
    /// # Errors
    ///
    /// Returns encoding, validation, or authentication failure.
    pub fn decode(bytes: &[u8]) -> Result<Self, AccessError> {
        let (header, rest) = ObjectHeader::split(bytes)?;
        header.assemble(header.layout.split(rest)?)
    }

    /// Returns the layout of this object's encoding.
    ///
    /// # Errors
    ///
    /// Returns a validation failure for inconsistent fields.
    pub fn layout(&self) -> Result<ChunkLayout, AccessError> {
        self.body.layout(self.encode_header()?.len())
    }

    /// Returns the verified header, without checking chunks or the clock.
    ///
    /// # Errors
    ///
    /// Returns an authentication or validation error.
    pub fn verified_header(&self) -> Result<ObjectHeader, AccessError> {
        let header = ObjectHeader::parse(&self.encode_header()?)?;
        if header.id != self.id {
            return Err(AccessError::Authentication);
        }
        Ok(header)
    }

    /// Verifies the identifier, sender signature, chunks, and expiry bounds.
    ///
    /// # Errors
    ///
    /// Returns an authentication, expiry, or validation error.
    pub fn verify(&self, now: u64) -> Result<(), AccessError> {
        self.checked(now).map(drop)
    }

    /// Verifies integrity and returns the header, for storage callers.
    ///
    /// # Errors
    ///
    /// Returns an authentication, expiry, or validation error.
    pub fn checked(&self, now: u64) -> Result<ObjectHeader, AccessError> {
        self.body.check_time(now)?;
        let header = self.verified_header()?;
        header.layout.verify_all(&self.chunks)?;
        Ok(header)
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
        self.body.check_time(now)?;
        let header = self.verified_header()?;
        if widen(self.chunks.len()) != header.layout.count() {
            return Err(AccessError::Invalid("invalid object chunk count".into()));
        }
        let opener = header.opener(recipient)?;
        let mut plaintext = Vec::with_capacity(narrow(header.layout.length)?);
        for (index, chunk) in (0_u64..).zip(&self.chunks) {
            plaintext.extend_from_slice(&opener.open_chunk(index, chunk)?);
        }
        Ok(OpenedObject {
            sender: header.body.sender,
            metadata: opener.metadata,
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

pub(crate) fn seal_with_key(
    key: &AeadKey,
    associated: &[u8],
    plaintext: &[u8],
) -> Result<Vec<u8>, AccessError> {
    let nonce_bytes = net_crypto::random_array::<12>()?;
    let nonce = Nonce::from_bytes(&nonce_bytes)?;
    Ok(seal_record(
        &AwsLcProvider::new(),
        &Suite::V1,
        key,
        &nonce,
        associated,
        plaintext,
    )?)
}

fn record_aad(
    recipient: &Recipient,
    length: u64,
    index: u64,
    kind: &[u8],
) -> Result<Vec<u8>, AccessError> {
    let mut associated = Vec::from(RECORD_DOMAIN);
    associated.extend_from_slice(kind);
    associated.push(0);
    associated.extend_from_slice(&length.to_be_bytes());
    associated.extend_from_slice(&index.to_be_bytes());
    associated.extend_from_slice(&serde_json::to_vec(recipient)?);
    Ok(associated)
}

fn wrap_aad(recipient: &Recipient, key_id: &str) -> Result<Vec<u8>, AccessError> {
    domain_bytes(WRAP_DOMAIN, &(recipient, key_id))
}

fn domain_json<T: Serialize>(domain: &[u8], value: &T) -> Result<Vec<u8>, AccessError> {
    domain_bytes(domain, value)
}
