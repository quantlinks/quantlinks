// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Chunked object containers.

use net_crypto::{AeadKey, AwsLcProvider, KemCiphertext, KemKeyPair, KemPublicKey};
use net_crypto::{KemSecretKey, Nonce, Provider, Suite};
use serde_json::{Value, json};

use crate::*;

const CHUNK: u64 = 262_144;
const OVERHEAD: u64 = 36;

/// Length of the container header announced by a preamble.
pub fn header_length(bytes: &[u8]) -> Outcome<usize> {
    ensure(
        matches!(bytes.get(..4), Some(b"QLO2" | b"QLS2")),
        "unknown container",
    )?;
    let body = u64::from(u32_at(bytes, 4)?);
    let signature = u32_at(bytes, 8)? as usize;
    ensure(
        (1..=schema().limit("header")?).contains(&body)
            && signature == net_crypto::suite::ML_DSA_87_SIGNATURE_LEN,
        "invalid container preamble",
    )?;
    Ok(12 + body as usize + signature)
}

/// A verified container header.
#[derive(Debug, Clone)]
pub struct Header {
    pub(crate) body: Value,
    pub(crate) id: Vec<u8>,
    pub(crate) length: u64,
    overhead: u64,
    pub(crate) size: usize,
}

pub(crate) fn check_mailbox(mailbox: &str) -> Outcome<()> {
    ensure(
        (1..=256).contains(&mailbox.len()) && !mailbox.chars().any(char::is_control),
        "invalid mailbox",
    )
}

pub(crate) fn key_id(key: &[u8]) -> Outcome<String> {
    Ok(hex(&digest(key)?[..16]))
}

fn metadata(value: &Value) -> Outcome<()> {
    let name = text(value, "filename")?;
    let media = text(value, "media_type")?;
    ensure(
        (1..=512).contains(&name.len())
            && !name.chars().any(char::is_control)
            && media.len() <= 128
            && media.bytes().all(|b| b.is_ascii_graphic()),
        "invalid metadata",
    )
}

fn parts(bytes: &[u8], magic: [u8; 4]) -> Outcome<(usize, Vec<u8>, Vec<u8>)> {
    let size = header_length(bytes)?;
    ensure(
        bytes.starts_with(&magic) && bytes.len() >= size,
        "bad header",
    )?;
    let split = size - net_crypto::suite::ML_DSA_87_SIGNATURE_LEN;
    Ok((size, bytes[12..split].to_vec(), bytes[split..size].to_vec()))
}

impl Header {
    fn new(body: Value, id: Vec<u8>, length: u64, overhead: u64, size: usize) -> Outcome<Self> {
        let header = Self {
            body,
            id,
            length,
            overhead,
            size,
        };
        ensure(
            (1..=schema().limit("content")?).contains(&length)
                && raw(at(&header.body, "chunk_digests"))?.len() as u64 == header.count() * 48,
            "invalid layout",
        )?;
        Ok(header)
    }

    /// Verifies an object header at the start of `bytes`.
    pub fn object(bytes: &[u8], now: u64) -> Outcome<Self> {
        let (size, encoded, signature) = parts(bytes, *b"QLO2")?;
        let body = schema().exact("ObjectBody", &encoded)?;
        check_mailbox(text(at(&body, "recipient"), "mailbox")?)?;
        let (created, expires) = (num(&body, "created_at")?, num(&body, "expires_at")?);
        ensure(
            num(&body, "version")? == 2
                && expires > created
                && now.saturating_add(300) >= created
                && now < expires,
            "unsupported or expired object",
        )?;
        let manifest = raw(at(at(&body, "manifest"), "ciphertext"))?;
        let wraps = list(at(&body, "key_wraps"))?.len();
        ensure(
            manifest.len() <= 8228 && (1..=64).contains(&wraps),
            "bad header",
        )?;
        let mut message = prefixed("integration.object.v2", &encoded);
        verify(&raw(at(&body, "sender"))?, &message, &signature)?;
        message.extend(signature);
        let length = num(&body, "length")?;
        Self::new(body, digest(&message)?.to_vec(), length, OVERHEAD, size)
    }

    /// Verifies a service delivery header at the start of `bytes`.
    pub fn delivery(bytes: &[u8], service: &[u8]) -> Outcome<Self> {
        let (size, encoded, signature) = parts(bytes, *b"QLS2")?;
        let message = prefixed("integration.service-delivery.v2", &encoded);
        verify(service, &message, &signature)?;
        let body = schema().exact("DeliveryBody", &encoded)?;
        let meta = at(&body, "metadata");
        metadata(meta)?;
        ensure(
            num(&body, "version")? == 2
                && at(at(&body, "recipient"), "mode") == "service-terminated",
            "unsupported delivery",
        )?;
        let (length, id) = (num(meta, "length")?, raw(at(&body, "object_id"))?);
        Self::new(body, id, length, 0, size)
    }

    /// Object identifier.
    #[must_use]
    pub fn id(&self) -> &[u8] {
        &self.id
    }

    /// Number of chunks.
    #[must_use]
    pub fn count(&self) -> u64 {
        self.length.div_ceil(CHUNK)
    }

    /// Offset and length of one chunk in the container.
    pub fn span(&self, index: u64) -> Outcome<(u64, u64)> {
        ensure(index < self.count(), "chunk outside container")?;
        let plain = (self.length - index * CHUNK).min(CHUNK);
        Ok((
            self.size as u64 + index * (CHUNK + self.overhead),
            plain + self.overhead,
        ))
    }

    /// Checks one chunk against the signed digest.
    pub fn check(&self, index: u64, chunk: &[u8]) -> Outcome<()> {
        let digests = raw(at(&self.body, "chunk_digests"))?;
        let start = index as usize * 48;
        ensure(
            chunk.len() as u64 == self.span(index)?.1
                && digests.get(start..start + 48) == Some(&digest(chunk)?[..]),
            "chunk does not match",
        )
    }

    pub(crate) fn chunks<'a>(&self, container: &'a [u8]) -> Outcome<Vec<&'a [u8]>> {
        ensure(
            self.size as u64 + self.length + self.count() * self.overhead == container.len() as u64,
            "container length mismatch",
        )?;
        (0..self.count())
            .map(|index| {
                let (start, length) = self.span(index)?;
                let chunk = &container[start as usize..(start + length) as usize];
                self.check(index, chunk)?;
                Ok(chunk)
            })
            .collect()
    }
}

pub(crate) fn seal(key: &[u8], aad: &[u8], plaintext: &[u8]) -> Outcome<Vec<u8>> {
    let nonce = Nonce::from_bytes(&net_crypto::random_array::<12>()?)?;
    let key = AeadKey::from_bytes(key)?;
    Ok(net_crypto::seal_record(
        &AwsLcProvider::new(),
        &Suite::V1,
        &key,
        &nonce,
        aad,
        plaintext,
    )?)
}

pub(crate) fn unseal(key: &[u8], aad: &[u8], record: &[u8]) -> Outcome<Vec<u8>> {
    let key = AeadKey::from_bytes(key)?;
    let opened = net_crypto::open_record(&AwsLcProvider::new(), &Suite::V1, &key, aad, record)?;
    Ok(opened.to_vec())
}

fn record_aad(recipient: &Value, length: u64, index: u64, kind: &str) -> Outcome<Vec<u8>> {
    let mut aad = prefixed("integration.record.v2", kind.as_bytes());
    aad.push(0);
    aad.extend(length.to_be_bytes());
    aad.extend(index.to_be_bytes());
    aad.extend(schema().encode("Recipient", recipient)?.bytes());
    Ok(aad)
}

fn wrap_aad(recipient: &Value, id: &str) -> Outcome<Vec<u8>> {
    Ok(signed_tuple(
        "integration.wrap.v2",
        &[schema().encode("Recipient", recipient)?, plain(&json!(id))],
    ))
}

/// Builds a sealed object for one recipient key.
pub fn seal_object(
    sender: &Signer,
    service_mode: bool,
    mailbox: &str,
    recipient_key: &[u8],
    plaintext: &[u8],
    now: u64,
) -> Outcome<Vec<u8>> {
    let mode = if service_mode {
        "service-terminated"
    } else {
        "personal-endpoint"
    };
    let recipient = json!({"mode": mode, "mailbox": mailbox});
    let length = plaintext.len() as u64;
    let key = net_crypto::random_array::<32>()?;
    let meta = json!({"filename": "conformance.bin", "media_type": "application/octet-stream", "length": length});
    let meta = schema().encode("ObjectMetadata", &meta)?;
    let manifest = seal(
        &key,
        &record_aad(&recipient, length, 0, "manifest")?,
        meta.as_bytes(),
    )?;
    let (mut payload, mut digests) = (Vec::new(), Vec::new());
    for (index, chunk) in (0_u64..).zip(plaintext.chunks(CHUNK as usize)) {
        let record = seal(
            &key,
            &record_aad(&recipient, length, index, "chunk")?,
            chunk,
        )?;
        digests.extend(digest(&record)?);
        payload.extend(record);
    }
    let target = KemPublicKey::from_bytes(recipient_key)?;
    let (capsule, shared) = AwsLcProvider::new().kem_encapsulate(&Suite::V1, &target)?;
    let id = key_id(recipient_key)?;
    let wrapped = seal(shared.as_bytes(), &wrap_aad(&recipient, &id)?, &key)?;
    let body = json!({
        "version": 2, "encoding": "identity", "recipient": recipient,
        "sender": b64(sender.public()), "created_at": now, "expires_at": now + 3600,
        "length": length, "manifest": {"ciphertext": b64(&manifest)},
        "chunk_digests": b64(&digests),
        "key_wraps": [{"recipient_key_id": id, "kem_ciphertext": b64(capsule.as_bytes()), "ciphertext": b64(&wrapped)}],
    });
    let body = schema().encode("ObjectBody", &body)?;
    let signature = sender.sign(&prefixed("integration.object.v2", body.as_bytes()))?;
    let mut out = b"QLO2".to_vec();
    out.extend((body.len() as u32).to_be_bytes());
    out.extend((signature.len() as u32).to_be_bytes());
    out.extend(body.bytes());
    out.extend(signature);
    out.extend(payload);
    Ok(out)
}

/// Opens a complete service delivery.
pub fn open_delivery(container: &[u8], service: &[u8]) -> Outcome<(Header, Vec<u8>)> {
    let header = Header::delivery(container, service)?;
    let plaintext = header.chunks(container)?.concat();
    Ok((header, plaintext))
}

pub(crate) fn open_object(
    container: &[u8],
    now: u64,
    secret: &[u8],
    public: &[u8],
) -> Outcome<(Value, Vec<u8>)> {
    let header = Header::object(container, now)?;
    let chunks = header.chunks(container)?;
    let pair = KemKeyPair::new(
        KemSecretKey::from_bytes(secret)?,
        KemPublicKey::from_bytes(public)?,
    );
    let id = key_id(public)?;
    let recipient = at(&header.body, "recipient");
    let wrap = list(at(&header.body, "key_wraps"))?
        .iter()
        .find(|w| *at(w, "recipient_key_id") == *id)
        .ok_or_else(|| Refused("not a recipient".into()))?;
    let capsule = KemCiphertext::from_bytes(&raw(at(wrap, "kem_ciphertext"))?)?;
    let shared = AwsLcProvider::new().kem_decapsulate(&Suite::V1, pair.secret_key(), &capsule)?;
    let key = unseal(
        shared.as_bytes(),
        &wrap_aad(recipient, &id)?,
        &raw(at(wrap, "ciphertext"))?,
    )?;
    let manifest = raw(at(at(&header.body, "manifest"), "ciphertext"))?;
    let meta = unseal(
        &key,
        &record_aad(recipient, header.length, 0, "manifest")?,
        &manifest,
    )?;
    let meta = schema().decode("ObjectMetadata", &meta)?;
    metadata(&meta)?;
    ensure(num(&meta, "length")? == header.length, "length mismatch")?;
    let mut plaintext = Vec::new();
    for (index, chunk) in (0_u64..).zip(chunks) {
        plaintext.extend(unseal(
            &key,
            &record_aad(recipient, header.length, index, "chunk")?,
            chunk,
        )?);
    }
    Ok((meta, plaintext))
}

/// A device decryption key.
#[derive(Debug)]
pub struct Device {
    secret: Vec<u8>,
    public: Vec<u8>,
}

impl Device {
    /// Creates a fresh key.
    pub fn generate() -> Outcome<Self> {
        let pair = AwsLcProvider::new().kem_generate(&Suite::V1)?;
        Ok(Self {
            secret: pair.secret_key().as_bytes().to_vec(),
            public: pair.public_key().as_bytes().to_vec(),
        })
    }

    /// Public key bytes.
    #[must_use]
    pub fn public(&self) -> &[u8] {
        &self.public
    }

    /// Opens a complete object.
    pub fn open(&self, container: &[u8], now: u64) -> Outcome<Vec<u8>> {
        Ok(open_object(container, now, &self.secret, &self.public)?.1)
    }

    #[cfg(unix)]
    pub(crate) fn export(&self) -> Outcome<Vec<u8>> {
        Ok(serde_json::to_vec(&json!([
            key_id(&self.public)?,
            self.secret,
            self.public
        ]))?)
    }
}
