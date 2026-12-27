// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Feature-gated codec engine boundary and deterministic portable reference
//! codecs used when external Opus/AV1/VP9 libraries are not linked.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    reason = "codec framing uses bounded frame sizes and checked length arithmetic"
)]

use alloc::vec::Vec;

use net_crypto::hash::sha384;

use crate::codec::{
    Av1Provider, CodecDescriptor, CodecKind, CodecProvider, OpusProvider, Vp9Provider,
};
use crate::error::MediaError;

/// Maximum plaintext input accepted by one portable codec call.
pub const MAX_PORTABLE_CODEC_INPUT_BYTES: usize = 1_048_576;
/// Portable codec framing header length: magic (4) + version (1) + profile (1) + length (4) + key (1).
pub const PORTABLE_CODEC_HEADER_LEN: usize = 11;
/// Truncated SHA-384 integrity suffix bytes in portable codec frames.
pub const PORTABLE_CODEC_CHECKSUM_LEN: usize = 16;
/// Portable codec frame overhead.
pub const PORTABLE_CODEC_OVERHEAD: usize = PORTABLE_CODEC_HEADER_LEN + PORTABLE_CODEC_CHECKSUM_LEN;
/// Magic bytes for portable reference codec frames.
const PORTABLE_MAGIC: [u8; 4] = *b"QLM1";
/// Portable reference codec frame version tag.
const PORTABLE_VERSION: u8 = 1;

/// Stateful encoder/decoder boundary behind the logical codec identifiers.
///
/// Implementations may wrap external Opus/AV1/VP9 libraries behind a feature
/// flag; the deterministic portable implementation is always available for CI
/// and constrained builds.
pub trait CodecEngine {
    /// Returns the logical codec descriptor.
    fn descriptor(&self) -> CodecDescriptor;

    /// Encodes one plaintext frame into a bounded wire payload.
    ///
    /// # Errors
    ///
    /// Returns codec or frame-size errors.
    fn encode(&mut self, plaintext: &[u8], max_output: usize) -> Result<Vec<u8>, MediaError>;

    /// Decodes and verifies one wire payload into plaintext bytes.
    ///
    /// # Errors
    ///
    /// Returns tamper, encoding, or output-size errors.
    fn decode(&mut self, payload: &[u8], max_output: usize) -> Result<Vec<u8>, MediaError>;

    /// Produces a deterministic packet-loss-concealment substitution frame.
    ///
    /// # Errors
    ///
    /// Returns codec errors when no reference can be synthesized.
    fn conceal_loss(&mut self, reference: &[u8], max_output: usize) -> Result<Vec<u8>, MediaError> {
        if reference.len() > max_output {
            return Err(MediaError::FrameTooLarge);
        }
        if reference.is_empty() {
            return Err(MediaError::CodecUnsupported);
        }
        Ok(reference.to_vec())
    }
}

/// Portable reference codec mapped to a logical Opus/AV1/VP9 identifier.
#[derive(Debug, Clone, Copy)]
pub struct PortableCodec {
    /// Logical codec kind/profile.
    kind: PortableCodecKind,
}

/// Logical codec identifier for a portable reference codec.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortableCodecKind {
    /// Logical `opus` wire identifier.
    Opus,
    /// Logical `av1` wire identifier.
    Av1,
    /// Logical `vp9` wire identifier.
    Vp9,
}

impl PortableCodecKind {
    /// Returns the logical codec name.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Opus => "opus",
            Self::Av1 => "av1",
            Self::Vp9 => "vp9",
        }
    }

    /// Returns the media kind.
    #[must_use]
    pub const fn media_kind(self) -> CodecKind {
        match self {
            Self::Opus => CodecKind::Audio,
            Self::Av1 | Self::Vp9 => CodecKind::Video,
        }
    }

    /// Returns the one-byte frame profile tag.
    #[must_use]
    const fn tag(self) -> u8 {
        match self {
            Self::Opus => 1,
            Self::Av1 => 2,
            Self::Vp9 => 3,
        }
    }
}

impl PortableCodec {
    /// Creates a portable reference codec.
    #[must_use]
    pub const fn new(kind: PortableCodecKind) -> Self {
        Self { kind }
    }

    /// Selects a portable codec from a logical codec identifier.
    ///
    /// # Errors
    ///
    /// Returns [`MediaError::CodecUnsupported`] for unknown identifiers.
    pub fn from_id(id: &str) -> Result<Self, MediaError> {
        match id {
            "opus" => Ok(Self::new(PortableCodecKind::Opus)),
            "av1" => Ok(Self::new(PortableCodecKind::Av1)),
            "vp9" => Ok(Self::new(PortableCodecKind::Vp9)),
            _ => Err(MediaError::CodecUnsupported),
        }
    }

    /// Returns the portable codec profile kind.
    #[must_use]
    pub const fn kind(self) -> PortableCodecKind {
        self.kind
    }

    /// Returns the per-call encoded frame overhead.
    #[must_use]
    pub const fn overhead_bytes(self) -> usize {
        PORTABLE_CODEC_OVERHEAD
    }
}

impl CodecProvider for PortableCodec {
    fn descriptor(&self) -> CodecDescriptor {
        match self.kind {
            PortableCodecKind::Opus => OpusProvider.descriptor(),
            PortableCodecKind::Av1 => Av1Provider.descriptor(),
            PortableCodecKind::Vp9 => Vp9Provider.descriptor(),
        }
    }
}

impl CodecEngine for PortableCodec {
    fn descriptor(&self) -> CodecDescriptor {
        CodecProvider::descriptor(self)
    }

    fn encode(&mut self, plaintext: &[u8], max_output: usize) -> Result<Vec<u8>, MediaError> {
        if plaintext.is_empty() {
            return Err(MediaError::FrameTooLarge);
        }
        if plaintext.len() > MAX_PORTABLE_CODEC_INPUT_BYTES {
            return Err(MediaError::FrameTooLarge);
        }
        let total = plaintext
            .len()
            .checked_add(PORTABLE_CODEC_OVERHEAD)
            .ok_or(MediaError::FrameTooLarge)?;
        if total > max_output {
            return Err(MediaError::FrameTooLarge);
        }
        let len_u32 = u32::try_from(plaintext.len()).map_err(|_| MediaError::FrameTooLarge)?;
        let key = portable_key(self.kind, len_u32);
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(&PORTABLE_MAGIC);
        out.push(PORTABLE_VERSION);
        out.push(self.kind.tag());
        out.extend_from_slice(&len_u32.to_be_bytes());
        out.push(key);
        for byte in plaintext {
            out.push(byte ^ key);
        }
        let digest = checksum(self.kind, plaintext)?;
        out.extend_from_slice(&digest);
        Ok(out)
    }

    fn decode(&mut self, payload: &[u8], max_output: usize) -> Result<Vec<u8>, MediaError> {
        if payload.len() < PORTABLE_CODEC_OVERHEAD {
            return Err(MediaError::InvalidEncoding("codec frame truncated"));
        }
        let magic = payload
            .get(..4)
            .ok_or(MediaError::InvalidEncoding("codec magic truncated"))?;
        if magic != PORTABLE_MAGIC {
            return Err(MediaError::TamperDetected);
        }
        let version = *payload
            .get(4)
            .ok_or(MediaError::InvalidEncoding("codec version truncated"))?;
        let tag = *payload
            .get(5)
            .ok_or(MediaError::InvalidEncoding("codec profile truncated"))?;
        if version != PORTABLE_VERSION || tag != self.kind.tag() {
            return Err(MediaError::InvalidEncoding(
                "unsupported codec frame profile",
            ));
        }
        let len_bytes: [u8; 4] = payload
            .get(6..10)
            .ok_or(MediaError::InvalidEncoding("codec length truncated"))?
            .try_into()
            .map_err(|_| MediaError::InvalidEncoding("codec length invalid"))?;
        let key = *payload
            .get(10)
            .ok_or(MediaError::InvalidEncoding("codec key truncated"))?;
        let plaintext_len = usize::try_from(u32::from_be_bytes(len_bytes))
            .map_err(|_| MediaError::FrameTooLarge)?;
        if plaintext_len == 0 || plaintext_len > MAX_PORTABLE_CODEC_INPUT_BYTES {
            return Err(MediaError::FrameTooLarge);
        }
        if plaintext_len > max_output {
            return Err(MediaError::FrameTooLarge);
        }
        let expected_frame_len = plaintext_len
            .checked_add(PORTABLE_CODEC_OVERHEAD)
            .ok_or(MediaError::FrameTooLarge)?;
        if payload.len() != expected_frame_len {
            return Err(MediaError::TamperDetected);
        }
        let body_start: usize = PORTABLE_CODEC_HEADER_LEN;
        let body_end = body_start
            .checked_add(plaintext_len)
            .ok_or(MediaError::FrameTooLarge)?;
        let body = payload
            .get(body_start..body_end)
            .ok_or(MediaError::InvalidEncoding("codec body truncated"))?;
        let mut plaintext = Vec::with_capacity(plaintext_len);
        for byte in body {
            plaintext.push(byte ^ key);
        }
        let suffix = payload
            .get(body_end..)
            .ok_or(MediaError::InvalidEncoding("codec checksum truncated"))?;
        let expected = checksum(self.kind, &plaintext)?;
        if suffix != expected.as_slice() {
            return Err(MediaError::TamperDetected);
        }
        Ok(plaintext)
    }
}

/// Derives the deterministic stream mask key from codec profile and length.
fn portable_key(kind: PortableCodecKind, len: u32) -> u8 {
    let mut key = kind.tag().wrapping_mul(37);
    for byte in len.to_be_bytes() {
        key = key.wrapping_mul(31).wrapping_add(byte);
    }
    key | 1
}

/// Computes the truncated integrity suffix over kind and plaintext bytes.
fn checksum(
    kind: PortableCodecKind,
    plaintext: &[u8],
) -> Result<[u8; PORTABLE_CODEC_CHECKSUM_LEN], MediaError> {
    let mut input = Vec::with_capacity(plaintext.len().saturating_add(1));
    input.push(kind.tag());
    input.extend_from_slice(plaintext);
    let digest = sha384(&input).map_err(|_| MediaError::InvalidEncoding("codec hash failed"))?;
    let mut out = [0_u8; PORTABLE_CODEC_CHECKSUM_LEN];
    let prefix = digest
        .get(..PORTABLE_CODEC_CHECKSUM_LEN)
        .ok_or(MediaError::InvalidEncoding("codec digest too short"))?;
    out.copy_from_slice(prefix);
    Ok(out)
}
