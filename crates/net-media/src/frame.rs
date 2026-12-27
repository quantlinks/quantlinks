// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Media frame format and session-ratchet-derived symmetric media keys.
//! Frames carry only a fixed 16-byte AEAD tag; there is no per-frame signature.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "frame header/tag offsets are fixed and bounded by explicit length checks"
)]

use alloc::vec::Vec;

use net_crypto::suite::AES_256_GCM_TAG_LEN;
use net_crypto::{
    AeadKey, AwsLcProvider, CiphertextWithTag, Nonce, Provider, Suite, hash::hkdf_sha384,
};

use crate::codec::MediaClass;
use crate::error::MediaError;

/// Media frame format version.
pub const MEDIA_FRAME_VERSION: u8 = 1;
/// Media frame metadata header length: version (1) + sequence (4) + timestamp (4).
pub const MEDIA_FRAME_HEADER_LEN: usize = 9;
/// Fixed media AEAD tag length.
pub const MEDIA_TAG_LEN: usize = AES_256_GCM_TAG_LEN;
/// Media frame wire overhead (header + tag, no signature).
pub const MEDIA_FRAME_OVERHEAD: usize = MEDIA_FRAME_HEADER_LEN + MEDIA_TAG_LEN;
/// Maximum media frame payload bytes.
pub const MAX_MEDIA_FRAME_PAYLOAD: usize = 1_200;
/// Maximum encoded media frame bytes.
pub const MAX_MEDIA_FRAME_BYTES: usize = MAX_MEDIA_FRAME_PAYLOAD + MEDIA_FRAME_OVERHEAD;
/// Domain prefix bound into every media-frame AAD.
const MEDIA_AAD_PREFIX: &[u8] = b"quantlinks.media.aad.v1";
/// Fixed AAD metadata length: sequence (4) + timestamp (4) + direction (1).
const MEDIA_AAD_METADATA_LEN: usize = 9;
/// Stack capacity for media-frame AAD before falling back to a heap buffer.
const MEDIA_AAD_STACK_CAPACITY: usize = 128;
/// Maximum inline capacity for concatenated frame ciphertext and tag.
const MAX_SEALED_MEDIA_BYTES: usize = MAX_MEDIA_FRAME_PAYLOAD + MEDIA_TAG_LEN;
/// HKDF info label for per-frame media derivation.
const MEDIA_FRAME_HKDF_LABEL: &[u8] = b"quantlinks.media.nonce.v1";
/// Length of the per-frame media nonce derivation input.
const MEDIA_NONCE_INPUT_LEN: usize = 5;
/// Domain prefix for media key derivation info.
const MEDIA_KEY_INFO_PREFIX: &[u8] = b"quantlinks.media.key.v1";
/// Length of media key derivation info: prefix + class tag + direction tag.
const MEDIA_KEY_INFO_LEN: usize = MEDIA_KEY_INFO_PREFIX.len() + 2;

/// Builds the per-frame derivation input from sequence and direction.
fn frame_derivation_input(
    sequence: u32,
    direction: MediaDirection,
) -> Result<[u8; MEDIA_NONCE_INPUT_LEN], MediaError> {
    let mut input = [0_u8; MEDIA_NONCE_INPUT_LEN];
    write_at(&mut input, 0, &sequence.to_be_bytes())?;
    write_at(&mut input, size_of::<u32>(), &[direction.to_u8()])?;
    Ok(input)
}

/// Copies `bytes` into `out` at `offset`, returning an encoding error if out of bounds.
fn write_at(out: &mut [u8], offset: usize, bytes: &[u8]) -> Result<(), MediaError> {
    let end = offset
        .checked_add(bytes.len())
        .ok_or(MediaError::InvalidEncoding("media buffer overflow"))?;
    let slot = out
        .get_mut(offset..end)
        .ok_or(MediaError::InvalidEncoding("media buffer overflow"))?;
    slot.copy_from_slice(bytes);
    Ok(())
}

/// Small-buffer AAD representation avoiding per-frame heap allocation.
struct BoundAad {
    /// Stack storage used when the encoded AAD fits inline.
    inline: [u8; MEDIA_AAD_STACK_CAPACITY],
    /// Heap fallback for lengths exceeding [`MEDIA_AAD_STACK_CAPACITY`].
    heap: Vec<u8>,
    /// Number of valid inline bytes; zero selects the heap buffer.
    inline_len: usize,
}

impl BoundAad {
    /// Creates an inline-backed AAD value.
    const fn from_inline(inline: [u8; MEDIA_AAD_STACK_CAPACITY], inline_len: usize) -> Self {
        Self {
            inline,
            heap: Vec::new(),
            inline_len,
        }
    }

    /// Creates a heap-backed AAD value.
    const fn from_heap(heap: Vec<u8>) -> Self {
        Self {
            inline: [0_u8; MEDIA_AAD_STACK_CAPACITY],
            heap,
            inline_len: 0,
        }
    }

    /// Borrows the encoded AAD bytes.
    fn as_slice(&self) -> &[u8] {
        if self.inline_len == 0 {
            self.heap.as_slice()
        } else {
            self.inline.get(..self.inline_len).unwrap_or(&[])
        }
    }
}

/// Small-buffer concatenation of frame ciphertext and tag.
struct SealedFrameBytes {
    /// Stack storage used when ciphertext plus tag fits inline.
    inline: [u8; MAX_SEALED_MEDIA_BYTES],
    /// Heap fallback for oversized frames.
    heap: Vec<u8>,
    /// Number of valid inline bytes; zero selects the heap buffer.
    inline_len: usize,
}

impl SealedFrameBytes {
    /// Creates a heap-backed concatenated frame value.
    const fn from_heap(heap: Vec<u8>) -> Self {
        Self {
            inline: [0_u8; MAX_SEALED_MEDIA_BYTES],
            heap,
            inline_len: 0,
        }
    }

    /// Borrows the concatenated ciphertext and tag bytes.
    fn as_slice(&self) -> &[u8] {
        if self.inline_len == 0 {
            self.heap.as_slice()
        } else {
            self.inline.get(..self.inline_len).unwrap_or(&[])
        }
    }
}

/// Media direction for key separation.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaDirection {
    /// Local-to-peer uplink.
    Uplink,
    /// Peer-to-local downlink.
    Downlink,
}

impl MediaDirection {
    /// Returns wire/domain tag.
    #[must_use]
    pub const fn to_u8(self) -> u8 {
        match self {
            Self::Uplink => 1,
            Self::Downlink => 2,
        }
    }
}

/// Symmetric media key derived from the session ratchet key.
#[derive(Debug)]
pub struct MediaKey {
    /// Derived AES-256-GCM key.
    key: AeadKey,
}

impl MediaKey {
    /// Derives a media key from a session-ratchet key, media class, and direction.
    ///
    /// # Errors
    ///
    /// Returns config/crypto errors for short session keys or HKDF failure.
    pub fn derive(
        session_ratchet_key: &[u8],
        class: MediaClass,
        direction: MediaDirection,
    ) -> Result<Self, MediaError> {
        if session_ratchet_key.len() < 32 {
            return Err(MediaError::InvalidConfig(
                "session ratchet key must be at least 32 bytes",
            ));
        }
        let class_tag = match class {
            MediaClass::PushToTalk => 1,
            MediaClass::OneWayLiveVideo => 2,
            MediaClass::AsyncNote => 3,
        };
        let direction_tag = direction.to_u8();
        let mut info = [0_u8; MEDIA_KEY_INFO_LEN];
        let prefix_len = MEDIA_KEY_INFO_PREFIX.len();
        write_at(&mut info, 0, MEDIA_KEY_INFO_PREFIX)?;
        write_at(&mut info, prefix_len, &[class_tag])?;
        write_at(&mut info, prefix_len.saturating_add(1), &[direction_tag])?;
        let derived = hkdf_sha384(session_ratchet_key, session_ratchet_key, &info, 32)
            .map_err(|_| MediaError::InvalidEncoding("media key derivation failed"))?;
        let key = AeadKey::from_bytes(&derived)
            .map_err(|_| MediaError::InvalidEncoding("derived media key length invalid"))?;
        Ok(Self { key })
    }

    /// Derives the per-frame nonce from key, sequence, and direction.
    fn derive_nonce(&self, sequence: u32, direction: MediaDirection) -> Result<Nonce, MediaError> {
        let input = frame_derivation_input(sequence, direction)?;
        let derived = hkdf_sha384(self.key.as_bytes(), &input, MEDIA_FRAME_HKDF_LABEL, 12)
            .map_err(|_| MediaError::InvalidEncoding("media nonce derivation failed"))?;
        Nonce::from_bytes(&derived)
            .map_err(|_| MediaError::InvalidEncoding("media nonce length invalid"))
    }
}

/// Media frame with fixed 16-byte tag and no signature field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaFrame {
    /// Sequence number.
    pub sequence: u32,
    /// Timestamp in virtual milliseconds.
    pub timestamp_ms: u32,
    /// Ciphertext bytes.
    pub ciphertext: Vec<u8>,
    /// Fixed AEAD tag.
    pub tag: [u8; MEDIA_TAG_LEN],
}

impl MediaFrame {
    /// Encodes the frame canonically.
    ///
    /// # Errors
    ///
    /// Returns frame-too-large errors for oversized payloads.
    pub fn encode(&self) -> Result<Vec<u8>, MediaError> {
        if self.ciphertext.len() > MAX_MEDIA_FRAME_PAYLOAD {
            return Err(MediaError::FrameTooLarge);
        }
        let mut out = Vec::with_capacity(MEDIA_FRAME_OVERHEAD + self.ciphertext.len());
        out.push(MEDIA_FRAME_VERSION);
        out.extend_from_slice(&self.sequence.to_be_bytes());
        out.extend_from_slice(&self.timestamp_ms.to_be_bytes());
        out.extend_from_slice(&self.ciphertext);
        out.extend_from_slice(&self.tag);
        Ok(out)
    }

    /// Decodes a frame strictly.
    ///
    /// # Errors
    ///
    /// Returns encoding/frame errors for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, MediaError> {
        if !(MEDIA_FRAME_OVERHEAD..=MAX_MEDIA_FRAME_BYTES).contains(&bytes.len()) {
            return Err(MediaError::InvalidEncoding(
                "media frame length out of bounds",
            ));
        }
        let version = *bytes
            .first()
            .ok_or(MediaError::InvalidEncoding("truncated media frame version"))?;
        if version != MEDIA_FRAME_VERSION {
            return Err(MediaError::InvalidEncoding(
                "unsupported media frame version",
            ));
        }
        let sequence = u32::from_be_bytes(
            bytes
                .get(1..5)
                .ok_or(MediaError::InvalidEncoding("truncated media sequence"))?
                .try_into()
                .map_err(|_| MediaError::InvalidEncoding("truncated media sequence"))?,
        );
        let timestamp_ms = u32::from_be_bytes(
            bytes
                .get(5..9)
                .ok_or(MediaError::InvalidEncoding("truncated media timestamp"))?
                .try_into()
                .map_err(|_| MediaError::InvalidEncoding("truncated media timestamp"))?,
        );
        let ciphertext_end = bytes
            .len()
            .checked_sub(MEDIA_TAG_LEN)
            .ok_or(MediaError::InvalidEncoding("media frame missing tag"))?;
        let ciphertext = bytes
            .get(MEDIA_FRAME_HEADER_LEN..ciphertext_end)
            .ok_or(MediaError::InvalidEncoding("truncated media ciphertext"))?
            .to_vec();
        if ciphertext.len() > MAX_MEDIA_FRAME_PAYLOAD {
            return Err(MediaError::FrameTooLarge);
        }
        let tag: [u8; MEDIA_TAG_LEN] = bytes
            .get(ciphertext_end..)
            .ok_or(MediaError::InvalidEncoding("truncated media tag"))?
            .try_into()
            .map_err(|_| MediaError::InvalidEncoding("truncated media tag"))?;
        Ok(Self {
            sequence,
            timestamp_ms,
            ciphertext,
            tag,
        })
    }
}

/// Symmetric media frame cipher (AES-256-GCM, fixed tag, no per-frame signature).
#[derive(Debug)]
pub struct MediaCipher {
    /// Derived media key.
    key: MediaKey,
    /// Direction bound into nonce/AAD.
    direction: MediaDirection,
}

impl MediaCipher {
    /// Creates a media cipher from a derived key and direction.
    #[must_use]
    pub const fn new(key: MediaKey, direction: MediaDirection) -> Self {
        Self { key, direction }
    }

    /// Seals a media payload into a frame.
    ///
    /// # Errors
    ///
    /// Returns frame/crypto errors.
    pub fn seal(
        &self,
        sequence: u32,
        timestamp_ms: u32,
        aad: &[u8],
        payload: &[u8],
    ) -> Result<MediaFrame, MediaError> {
        if payload.len() > MAX_MEDIA_FRAME_PAYLOAD {
            return Err(MediaError::FrameTooLarge);
        }
        let nonce = self.key.derive_nonce(sequence, self.direction)?;
        let bound_aad = bind_aad(aad, sequence, timestamp_ms, self.direction)?;
        let sealed = AwsLcProvider::new()
            .aead_seal(
                &Suite::V1,
                &self.key.key,
                &nonce,
                bound_aad.as_slice(),
                payload,
            )
            .map_err(|_| MediaError::InvalidEncoding("media frame seal failed"))?;
        let bytes = sealed.as_bytes();
        let split = bytes
            .len()
            .checked_sub(MEDIA_TAG_LEN)
            .ok_or(MediaError::InvalidEncoding("media seal missing tag"))?;
        let ciphertext = bytes
            .get(..split)
            .ok_or(MediaError::InvalidEncoding("media seal missing ciphertext"))?
            .to_vec();
        let tag: [u8; MEDIA_TAG_LEN] = bytes
            .get(split..)
            .ok_or(MediaError::InvalidEncoding("media seal missing tag"))?
            .try_into()
            .map_err(|_| MediaError::InvalidEncoding("media seal tag length mismatch"))?;
        Ok(MediaFrame {
            sequence,
            timestamp_ms,
            ciphertext,
            tag,
        })
    }

    /// Opens a media frame and returns plaintext.
    ///
    /// # Errors
    ///
    /// Returns [`MediaError::TamperDetected`] on tag/AAD mismatch.
    pub fn open(&self, frame: &MediaFrame, aad: &[u8]) -> Result<Vec<u8>, MediaError> {
        let nonce = self.key.derive_nonce(frame.sequence, self.direction)?;
        let bound_aad = bind_aad(aad, frame.sequence, frame.timestamp_ms, self.direction)?;
        let sealed_bytes = concatenate_sealed(&frame.ciphertext, &frame.tag)?;
        let sealed = CiphertextWithTag::from_bytes(sealed_bytes.as_slice())
            .map_err(|_| MediaError::TamperDetected)?;
        let mut plaintext = AwsLcProvider::new()
            .aead_open(
                &Suite::V1,
                &self.key.key,
                &nonce,
                bound_aad.as_slice(),
                &sealed,
            )
            .map_err(|_| MediaError::TamperDetected)?;
        Ok(core::mem::take(&mut *plaintext))
    }
}

/// Binds sequence, timestamp, and direction into frame AAD.
fn bind_aad(
    aad: &[u8],
    sequence: u32,
    timestamp_ms: u32,
    direction: MediaDirection,
) -> Result<BoundAad, MediaError> {
    let total_len = MEDIA_AAD_PREFIX
        .len()
        .saturating_add(MEDIA_AAD_METADATA_LEN)
        .saturating_add(aad.len());
    if total_len <= MEDIA_AAD_STACK_CAPACITY {
        let mut bytes = [0_u8; MEDIA_AAD_STACK_CAPACITY];
        let mut offset = 0_usize;
        write_at(&mut bytes, offset, MEDIA_AAD_PREFIX)?;
        offset = offset.saturating_add(MEDIA_AAD_PREFIX.len());
        write_at(&mut bytes, offset, &sequence.to_be_bytes())?;
        offset = offset.saturating_add(size_of::<u32>());
        write_at(&mut bytes, offset, &timestamp_ms.to_be_bytes())?;
        offset = offset.saturating_add(size_of::<u32>());
        write_at(&mut bytes, offset, &[direction.to_u8()])?;
        offset = offset.saturating_add(1);
        write_at(&mut bytes, offset, aad)?;
        Ok(BoundAad::from_inline(bytes, total_len))
    } else {
        let mut bound = Vec::with_capacity(total_len);
        bound.extend_from_slice(MEDIA_AAD_PREFIX);
        bound.extend_from_slice(&sequence.to_be_bytes());
        bound.extend_from_slice(&timestamp_ms.to_be_bytes());
        bound.push(direction.to_u8());
        bound.extend_from_slice(aad);
        Ok(BoundAad::from_heap(bound))
    }
}

/// Concatenates frame ciphertext and tag, using inline storage when small enough.
fn concatenate_sealed(
    ciphertext: &[u8],
    tag: &[u8; MEDIA_TAG_LEN],
) -> Result<SealedFrameBytes, MediaError> {
    let total_len = ciphertext
        .len()
        .checked_add(MEDIA_TAG_LEN)
        .ok_or(MediaError::TamperDetected)?;
    if total_len <= MAX_SEALED_MEDIA_BYTES {
        let mut bytes = [0_u8; MAX_SEALED_MEDIA_BYTES];
        write_at(&mut bytes, 0, ciphertext)?;
        write_at(&mut bytes, ciphertext.len(), tag)?;
        Ok(SealedFrameBytes {
            inline: bytes,
            heap: Vec::new(),
            inline_len: total_len,
        })
    } else {
        let mut bytes = Vec::with_capacity(total_len);
        bytes.extend_from_slice(ciphertext);
        bytes.extend_from_slice(tag);
        Ok(SealedFrameBytes::from_heap(bytes))
    }
}
