// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Asynchronous voice/video media bundles with E0 fountain-profile symbols
//! (non-RFC-6330), transcripts,
//! thumbnails, priority, expiry, custody, and tamper detection.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "media bundle framing/checksum arithmetic is bounded by validated field and symbol limits"
)]

use alloc::string::String;
use alloc::vec::Vec;

use net_constrained::wire::{
    MAX_WIRE_FIELD_LEN, WireReader, put_bytes, put_u8, put_u16, put_u32, put_u64,
};
use net_constrained::{
    FountainDecoder, FountainEncoder, FountainSymbol, MAX_FOUNTAIN_SYMBOL_LEN,
    MIN_FOUNTAIN_SYMBOL_LEN, ParcelPriority,
};
use net_crypto::hash::sha384;
use net_envelope::Envelope;

use crate::codec::MediaClass;
use crate::envelope::{AsyncParcelPlan, MediaBudget, ensure_media_envelope, plan_async_parcels};
use crate::error::MediaError;

/// Bundle domain separator.
const BUNDLE_DOMAIN: &[u8] = b"quantlinks.media.bundle.v1";
/// Bundle version.
const BUNDLE_VERSION: u8 = 1;
/// Maximum codec id length.
pub const MAX_CODEC_ID_LEN: usize = 32;
/// Maximum transcript language length.
pub const MAX_LANGUAGE_LEN: usize = 32;
/// Maximum transcript text length.
pub const MAX_TRANSCRIPT_TEXT_LEN: usize = 4_096;
/// Maximum thumbnail bytes.
pub const MAX_THUMBNAIL_BYTES: usize = 16 * 1024;
/// Maximum symbols in one media bundle.
pub const MAX_MEDIA_SYMBOLS: usize = 256;
/// Maximum encoded media bundle bytes.
pub const MAX_MEDIA_BUNDLE_BYTES: usize = 256 * 1024;

/// 16-byte async media bundle identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MediaBundleId([u8; 16]);

impl MediaBundleId {
    /// Creates an id from raw bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    /// Derives an id from a label and payload hash.
    ///
    /// # Errors
    ///
    /// Returns a crypto error if hashing fails.
    pub fn derive(label: &str, payload: &[u8]) -> Result<Self, MediaError> {
        let mut input = Vec::with_capacity(label.len() + payload.len() + 1);
        input.extend_from_slice(b"quantlinks.media.bundle-id.v1");
        input.extend_from_slice(label.as_bytes());
        input.push(0);
        input.extend_from_slice(payload);
        let digest =
            sha384(&input).map_err(|_| MediaError::InvalidEncoding("bundle id hash failed"))?;
        let bytes: [u8; 16] = digest
            .get(..16)
            .ok_or(MediaError::InvalidEncoding("bundle id digest too short"))?
            .try_into()
            .map_err(|_| MediaError::InvalidEncoding("bundle id digest length mismatch"))?;
        Ok(Self(bytes))
    }

    /// Borrows raw id bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }
}

/// Async note media kind.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaNoteKind {
    /// Asynchronous voice note.
    AudioNote,
    /// Asynchronous video note.
    VideoNote,
}

impl MediaNoteKind {
    /// Returns wire tag.
    #[must_use]
    pub const fn to_u8(self) -> u8 {
        match self {
            Self::AudioNote => 1,
            Self::VideoNote => 2,
        }
    }

    /// Parses wire tag strictly.
    ///
    /// # Errors
    ///
    /// Returns encoding error for unknown tags.
    pub const fn from_u8(tag: u8) -> Result<Self, MediaError> {
        match tag {
            1 => Ok(Self::AudioNote),
            2 => Ok(Self::VideoNote),
            _ => Err(MediaError::InvalidEncoding("unknown media note kind")),
        }
    }
}

/// Media transcript metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaTranscript {
    /// Language tag.
    pub language: String,
    /// Transcript text.
    pub text: String,
}

impl MediaTranscript {
    /// Creates validated transcript metadata.
    ///
    /// # Errors
    ///
    /// Returns config errors for empty/oversized fields.
    pub fn new(language: impl Into<String>, text: impl Into<String>) -> Result<Self, MediaError> {
        let transcript = Self {
            language: language.into(),
            text: text.into(),
        };
        transcript.validate()?;
        Ok(transcript)
    }

    /// Validates transcript fields.
    ///
    /// # Errors
    ///
    /// Returns config errors for empty/oversized language or text.
    pub const fn validate(&self) -> Result<(), MediaError> {
        if self.language.is_empty() || self.language.len() > MAX_LANGUAGE_LEN {
            return Err(MediaError::InvalidConfig(
                "transcript language length invalid",
            ));
        }
        if self.text.len() > MAX_TRANSCRIPT_TEXT_LEN {
            return Err(MediaError::InvalidConfig("transcript text exceeds limit"));
        }
        Ok(())
    }

    /// Encodes transcript metadata.
    ///
    /// # Errors
    ///
    /// Returns encoding/validation errors.
    pub fn encode(&self) -> Result<Vec<u8>, MediaError> {
        self.validate()?;
        let capacity = self
            .language
            .len()
            .saturating_add(self.text.len())
            .saturating_add(8);
        let mut out = Vec::with_capacity(capacity);
        put_media_bytes(&mut out, self.language.as_bytes())?;
        put_media_bytes(&mut out, self.text.as_bytes())?;
        Ok(out)
    }

    /// Decodes transcript metadata strictly.
    ///
    /// # Errors
    ///
    /// Returns encoding errors for malformed/oversized input.
    pub fn decode(bytes: &[u8]) -> Result<Self, MediaError> {
        let mut reader = WireReader::new(bytes);
        let language = decode_string(&mut reader)?;
        let text = decode_string(&mut reader)?;
        reader
            .finish()
            .map_err(|_| MediaError::InvalidEncoding("trailing transcript bytes"))?;
        Self::new(language, text).map_err(|_| MediaError::InvalidEncoding("invalid transcript"))
    }
}

/// Asynchronous media bundle carrying E0 fountain-profile symbols and metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaBundle {
    /// Bundle identifier.
    pub id: MediaBundleId,
    /// Note kind.
    pub kind: MediaNoteKind,
    /// Codec identifier.
    pub codec: String,
    /// Duration in milliseconds.
    pub duration_ms: u32,
    /// Scheduling priority.
    pub priority: ParcelPriority,
    /// Expiry in virtual milliseconds.
    pub expiry_ms: u64,
    /// Custody flag.
    pub custody: bool,
    /// Transcript metadata.
    pub transcript: MediaTranscript,
    /// Thumbnail bytes.
    pub thumbnail: Vec<u8>,
    /// Fountain symbol payload size.
    pub symbol_size: u16,
    /// Original payload length.
    pub total_payload_len: u32,
    /// SHA-384 object hash.
    pub object_hash: [u8; 48],
    /// E0 fountain-profile symbols (non-RFC-6330; ADR 0014).
    pub symbols: Vec<FountainSymbol>,
    /// SHA-384 integrity digest over metadata+symbols (tamper detection).
    pub integrity: [u8; 48],
}

impl MediaBundle {
    /// Creates a media bundle from a payload using E0 fountain-profile symbols.
    ///
    /// # Errors
    ///
    /// Returns config/erasure/encoding errors for invalid inputs.
    pub fn from_payload(
        kind: MediaNoteKind,
        codec: &str,
        duration_ms: u32,
        priority: ParcelPriority,
        expiry_ms: u64,
        custody: bool,
        transcript: MediaTranscript,
        thumbnail: Vec<u8>,
        payload: &[u8],
        symbol_size: u16,
        symbol_count: usize,
    ) -> Result<Self, MediaError> {
        if codec.is_empty() || codec.len() > MAX_CODEC_ID_LEN {
            return Err(MediaError::InvalidConfig("codec id length invalid"));
        }
        if payload.is_empty() {
            return Err(MediaError::InvalidConfig("media payload must be non-empty"));
        }
        if thumbnail.len() > MAX_THUMBNAIL_BYTES {
            return Err(MediaError::FrameTooLarge);
        }
        if symbol_count == 0 || symbol_count > MAX_MEDIA_SYMBOLS {
            return Err(MediaError::InvalidConfig(
                "media symbol count out of bounds",
            ));
        }
        transcript.validate()?;
        let symbol_size_usize = usize::from(symbol_size);
        let encoder = FountainEncoder::new(payload, symbol_size_usize)
            .map_err(|_| MediaError::InvalidConfig("invalid fountain symbol size"))?;
        if symbol_count < encoder.source_symbol_count() {
            return Err(MediaError::InvalidConfig(
                "media symbol count below source symbol count",
            ));
        }
        let object_hash = encoder.object_hash();
        let mut symbols = Vec::with_capacity(symbol_count);
        for index in 1..=symbol_count {
            let id = u32::try_from(index)
                .map_err(|_| MediaError::InvalidConfig("media symbol id overflow"))?;
            symbols.push(
                encoder.symbol(id).map_err(|_| {
                    MediaError::InvalidEncoding("fountain symbol generation failed")
                })?,
            );
        }
        let total_payload_len =
            u32::try_from(payload.len()).map_err(|_| MediaError::FrameTooLarge)?;
        let id = MediaBundleId::derive(codec, payload)?;
        let mut bundle = Self {
            id,
            kind,
            codec: String::from(codec),
            duration_ms,
            priority,
            expiry_ms,
            custody,
            transcript,
            thumbnail,
            symbol_size,
            total_payload_len,
            object_hash,
            symbols,
            integrity: [0; 48],
        };
        bundle.integrity = bundle.compute_integrity()?;
        bundle.validate()?;
        Ok(bundle)
    }

    /// Validates bundle fields and bounds.
    ///
    /// # Errors
    ///
    /// Returns config/encoding errors for invalid fields.
    pub fn validate(&self) -> Result<(), MediaError> {
        if self.codec.is_empty() || self.codec.len() > MAX_CODEC_ID_LEN {
            return Err(MediaError::InvalidConfig("codec id length invalid"));
        }
        if self.total_payload_len == 0 {
            return Err(MediaError::InvalidConfig(
                "media payload length must be non-zero",
            ));
        }
        if self.thumbnail.len() > MAX_THUMBNAIL_BYTES {
            return Err(MediaError::FrameTooLarge);
        }
        if self.symbols.is_empty() || self.symbols.len() > MAX_MEDIA_SYMBOLS {
            return Err(MediaError::InvalidConfig("media symbols out of bounds"));
        }
        if self.symbol_size == 0 {
            return Err(MediaError::InvalidConfig(
                "media symbol size must be non-zero",
            ));
        }
        self.transcript.validate()?;
        Ok(())
    }

    /// Reconstructs and verifies the original media payload from symbols.
    ///
    /// # Errors
    ///
    /// Returns [`MediaError::TamperDetected`] if reconstruction/hash fails.
    pub fn decode_payload(&self) -> Result<Vec<u8>, MediaError> {
        let mut decoder = FountainDecoder::new(
            self.object_hash,
            usize::try_from(self.total_payload_len).map_err(|_| MediaError::FrameTooLarge)?,
            usize::from(self.symbol_size),
        )
        .map_err(|_| MediaError::InvalidConfig("invalid fountain decoder parameters"))?;
        for symbol in &self.symbols {
            match decoder.add_symbol(symbol) {
                Ok(Some(payload)) => return Ok(payload),
                Ok(None) => {}
                Err(_) => return Err(MediaError::TamperDetected),
            }
        }
        Err(MediaError::TamperDetected)
    }

    /// Computes the encoded body length in bytes before allocation.
    fn encoded_body_len(&self) -> usize {
        let mut len = BUNDLE_DOMAIN.len();
        len = len.saturating_add(1); // version
        len = len.saturating_add(16); // bundle id
        len = len.saturating_add(1); // kind
        len = len.saturating_add(4).saturating_add(self.codec.len());
        len = len.saturating_add(4); // duration
        len = len.saturating_add(1); // priority
        len = len.saturating_add(8); // expiry
        len = len.saturating_add(1); // custody
        len = len.saturating_add(12); // transcript length prefix + field lengths
        len = len.saturating_add(self.transcript.language.len());
        len = len.saturating_add(self.transcript.text.len());
        len = len.saturating_add(4).saturating_add(self.thumbnail.len());
        len = len.saturating_add(2); // symbol size
        len = len.saturating_add(4); // total payload length
        len = len.saturating_add(48); // object hash
        len = len.saturating_add(2); // symbol count
        for symbol in &self.symbols {
            len = len.saturating_add(8).saturating_add(symbol.payload.len());
        }
        len
    }

    /// Appends the serialized bundle metadata and symbols without the integrity digest.
    ///
    /// # Errors
    ///
    /// Returns encoding errors.
    fn encode_body_into(&self, out: &mut Vec<u8>) -> Result<(), MediaError> {
        out.extend_from_slice(BUNDLE_DOMAIN);
        put_u8(out, BUNDLE_VERSION);
        out.extend_from_slice(self.id.as_bytes());
        put_u8(out, self.kind.to_u8());
        put_media_bytes(out, self.codec.as_bytes())?;
        put_u32(out, self.duration_ms);
        put_u8(out, self.priority.to_u8());
        put_u64(out, self.expiry_ms);
        put_u8(out, u8::from(self.custody));
        self.transcript.validate()?;
        let transcript_len = self
            .transcript
            .language
            .len()
            .saturating_add(self.transcript.text.len())
            .saturating_add(8);
        let transcript_len_u32 =
            u32::try_from(transcript_len).map_err(|_| MediaError::FrameTooLarge)?;
        out.extend_from_slice(&transcript_len_u32.to_be_bytes());
        put_media_bytes(out, self.transcript.language.as_bytes())?;
        put_media_bytes(out, self.transcript.text.as_bytes())?;
        put_media_bytes(out, &self.thumbnail)?;
        put_u16(out, self.symbol_size);
        put_u32(out, self.total_payload_len);
        out.extend_from_slice(&self.object_hash);
        let count = u16::try_from(self.symbols.len())
            .map_err(|_| MediaError::InvalidEncoding("too many media symbols"))?;
        put_u16(out, count);
        for symbol in &self.symbols {
            if !(MIN_FOUNTAIN_SYMBOL_LEN..=MAX_FOUNTAIN_SYMBOL_LEN).contains(&symbol.payload.len())
            {
                return Err(MediaError::InvalidEncoding("invalid media symbol"));
            }
            let encoded_len = 4_usize.saturating_add(symbol.payload.len());
            let encoded_len_u32 =
                u32::try_from(encoded_len).map_err(|_| MediaError::FrameTooLarge)?;
            out.extend_from_slice(&encoded_len_u32.to_be_bytes());
            out.extend_from_slice(&symbol.symbol_id.to_be_bytes());
            out.extend_from_slice(&symbol.payload);
        }
        Ok(())
    }

    /// Computes the integrity digest over bundle metadata and symbols.
    fn compute_integrity(&self) -> Result<[u8; 48], MediaError> {
        let mut body = Vec::with_capacity(self.encoded_body_len());
        self.encode_body_into(&mut body)?;
        sha384(&body).map_err(|_| MediaError::InvalidEncoding("media integrity hash failed"))
    }

    /// Encodes the bundle canonically including integrity digest.
    ///
    /// # Errors
    ///
    /// Returns encoding/validation errors.
    pub fn encode(&self) -> Result<Vec<u8>, MediaError> {
        self.validate()?;
        let total_len = self.encoded_body_len().saturating_add(48);
        let capacity = if total_len <= MAX_MEDIA_BUNDLE_BYTES {
            total_len
        } else {
            0
        };
        let mut out = Vec::with_capacity(capacity);
        self.encode_body_into(&mut out)?;
        out.extend_from_slice(&self.integrity);
        if out.len() > MAX_MEDIA_BUNDLE_BYTES {
            return Err(MediaError::FrameTooLarge);
        }
        Ok(out)
    }

    /// Decodes and integrity-verifies a media bundle strictly.
    ///
    /// # Errors
    ///
    /// Returns encoding or [`MediaError::TamperDetected`] errors.
    pub fn decode(bytes: &[u8]) -> Result<Self, MediaError> {
        if bytes.len() > MAX_MEDIA_BUNDLE_BYTES {
            return Err(MediaError::FrameTooLarge);
        }
        let mut reader = WireReader::new(bytes);
        let domain = reader
            .take(BUNDLE_DOMAIN.len())
            .map_err(|_| MediaError::InvalidEncoding("truncated media bundle domain"))?;
        if domain != BUNDLE_DOMAIN {
            return Err(MediaError::InvalidEncoding("invalid media bundle domain"));
        }
        let version = reader
            .u8()
            .map_err(|_| MediaError::InvalidEncoding("truncated media bundle version"))?;
        if version != BUNDLE_VERSION {
            return Err(MediaError::InvalidEncoding(
                "unsupported media bundle version",
            ));
        }
        let id: [u8; 16] = reader
            .take(16)
            .map_err(|_| MediaError::InvalidEncoding("truncated media bundle id"))?
            .try_into()
            .map_err(|_| MediaError::InvalidEncoding("truncated media bundle id"))?;
        let kind = MediaNoteKind::from_u8(
            reader
                .u8()
                .map_err(|_| MediaError::InvalidEncoding("truncated media kind"))?,
        )?;
        let codec = decode_string(&mut reader)?;
        let duration_ms = reader
            .u32()
            .map_err(|_| MediaError::InvalidEncoding("truncated media duration"))?;
        let priority = ParcelPriority::from_u8(
            reader
                .u8()
                .map_err(|_| MediaError::InvalidEncoding("truncated media priority"))?,
        )
        .map_err(|_| MediaError::InvalidEncoding("invalid media priority"))?;
        let expiry_ms = reader
            .u64()
            .map_err(|_| MediaError::InvalidEncoding("truncated media expiry"))?;
        let custody_byte = reader
            .u8()
            .map_err(|_| MediaError::InvalidEncoding("truncated media custody"))?;
        let custody = match custody_byte {
            0 => false,
            1 => true,
            _ => return Err(MediaError::InvalidEncoding("invalid media custody flag")),
        };
        let transcript_bytes = read_field_slice(&mut reader, "truncated transcript")?;
        let transcript = MediaTranscript::decode(transcript_bytes)?;
        let thumbnail = reader
            .bytes()
            .map_err(|_| MediaError::InvalidEncoding("truncated thumbnail"))?;
        if thumbnail.len() > MAX_THUMBNAIL_BYTES {
            return Err(MediaError::FrameTooLarge);
        }
        let symbol_size = reader
            .u16()
            .map_err(|_| MediaError::InvalidEncoding("truncated media symbol size"))?;
        let total_payload_len = reader
            .u32()
            .map_err(|_| MediaError::InvalidEncoding("truncated media payload length"))?;
        let object_hash: [u8; 48] = reader
            .take(48)
            .map_err(|_| MediaError::InvalidEncoding("truncated media object hash"))?
            .try_into()
            .map_err(|_| MediaError::InvalidEncoding("truncated media object hash"))?;
        let count = usize::from(
            reader
                .u16()
                .map_err(|_| MediaError::InvalidEncoding("truncated media symbol count"))?,
        );
        if count == 0 || count > MAX_MEDIA_SYMBOLS {
            return Err(MediaError::InvalidEncoding(
                "media symbol count out of bounds",
            ));
        }
        let mut symbols = Vec::with_capacity(count);
        for _ in 0..count {
            let encoded = read_field_slice(&mut reader, "truncated media symbol")?;
            symbols.push(
                FountainSymbol::decode(encoded)
                    .map_err(|_| MediaError::InvalidEncoding("invalid media symbol"))?,
            );
        }
        let integrity: [u8; 48] = reader
            .take(48)
            .map_err(|_| MediaError::InvalidEncoding("truncated media integrity"))?
            .try_into()
            .map_err(|_| MediaError::InvalidEncoding("truncated media integrity"))?;
        reader
            .finish()
            .map_err(|_| MediaError::InvalidEncoding("trailing media bundle bytes"))?;
        let bundle = Self {
            id: MediaBundleId::from_bytes(id),
            kind,
            codec,
            duration_ms,
            priority,
            expiry_ms,
            custody,
            transcript,
            thumbnail,
            symbol_size,
            total_payload_len,
            object_hash,
            symbols,
            integrity,
        };
        bundle.validate()?;
        let body_len = bytes
            .len()
            .checked_sub(48)
            .ok_or(MediaError::InvalidEncoding("truncated media integrity"))?;
        let body = bytes
            .get(..body_len)
            .ok_or(MediaError::InvalidEncoding("truncated media integrity"))?;
        let expected =
            sha384(body).map_err(|_| MediaError::InvalidEncoding("media integrity hash failed"))?;
        if expected != bundle.integrity {
            return Err(MediaError::TamperDetected);
        }
        Ok(bundle)
    }

    /// Plans async note parcels and wire budget for an envelope.
    ///
    /// # Errors
    ///
    /// Returns envelope/encoding/budget errors.
    pub fn plan_parcels(
        &self,
        envelope: Envelope,
        budget: MediaBudget,
    ) -> Result<AsyncParcelPlan, MediaError> {
        ensure_media_envelope(envelope, MediaClass::AsyncNote)?;
        let encoded = self.encode()?;
        plan_async_parcels(&encoded, envelope, budget)
    }
}

/// Appends a bounded length-prefixed field, mapping wire limits to media errors.
fn put_media_bytes(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), MediaError> {
    put_bytes(out, bytes).map_err(|_| MediaError::FrameTooLarge)
}

/// Borrows a length-prefixed wire field without copying it.
fn read_field_slice<'a>(
    reader: &mut WireReader<'a>,
    truncated_message: &'static str,
) -> Result<&'a [u8], MediaError> {
    let len = usize::try_from(
        reader
            .u32()
            .map_err(|_| MediaError::InvalidEncoding(truncated_message))?,
    )
    .map_err(|_| MediaError::InvalidEncoding(truncated_message))?;
    if len > MAX_WIRE_FIELD_LEN {
        return Err(MediaError::InvalidEncoding(truncated_message));
    }
    reader
        .take(len)
        .map_err(|_| MediaError::InvalidEncoding(truncated_message))
}

/// Decodes a length-prefixed UTF-8 string field.
fn decode_string(reader: &mut WireReader<'_>) -> Result<String, MediaError> {
    let bytes = reader
        .bytes()
        .map_err(|_| MediaError::InvalidEncoding("truncated string field"))?;
    String::from_utf8(bytes).map_err(|_| MediaError::InvalidEncoding("invalid UTF-8 field"))
}
