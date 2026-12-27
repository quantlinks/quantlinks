// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! E0 off-air-bootstrapped symmetric HKDF ratchet and per-parcel AES-256-GCM.
//!
//! The air path only uses symmetric operations: HKDF-SHA384, AES-256-GCM, and
//! the fixed 16-byte tag with a 2-byte counter. No KEM or signature operation
//! is reachable from this module's `E0SymmetricCrypto` trait.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    reason = "ratchet counters and frame offsets are bounded by 16-bit counters and fixed frame sizes"
)]

use alloc::vec::Vec;
use core::fmt;

use net_crypto::suite::{AES_256_GCM_NONCE_LEN, AES_256_GCM_TAG_LEN, AES_256_KEY_LEN};
use net_crypto::{AeadKey, AwsLcProvider, CiphertextWithTag, Nonce, Provider, Suite};
use zeroize::Zeroizing;

use crate::error::ConstrainedError;
use crate::frame::{
    E0_MAX_MTU, E0_MAX_PAYLOAD, E0_METADATA_HEADER_LEN, E0_PARCEL_OVERHEAD, E0_TAG_LEN, FrameType,
    ParcelFrame, ParcelHeader,
};

/// Domain separator for ratchet chain derivation.
const RATCHET_DOMAIN: &[u8] = b"quantlinks.e0.ratchet.v1";
/// Domain separator for per-parcel message key derivation.
const MESSAGE_KEY_DOMAIN: &[u8] = b"quantlinks.e0.parcel-key.v1";
/// Domain separator for explicit rekeying.
const REKEY_DOMAIN: &[u8] = b"quantlinks.e0.rekey.v1";
/// Domain separator for per-parcel nonce derivation.
const PARCEL_COUNTER_DOMAIN: &[u8] = b"quantlinks.e0.parcel-nonce.v1";
/// Domain separator for E0 frame AEAD associated data.
const FRAME_AAD_DOMAIN: &[u8] = b"quantlinks.e0.parcel-aad.v1";
/// Fixed length of chain-advance HKDF info bytes.
const CHAIN_INFO_LEN: usize = RATCHET_DOMAIN.len() + 2;
/// Fixed length of frame AEAD associated data.
const FRAME_AAD_LEN: usize = FRAME_AAD_DOMAIN.len() + E0_METADATA_HEADER_LEN + 2;
/// Default bound on parcels per ratchet key epoch before rekey is required.
pub const DEFAULT_REKEY_INTERVAL: u32 = 1_024;
/// Maximum bound on parcels per key epoch (2-byte counter limit).
pub const MAX_REKEY_INTERVAL: u32 = 65_535;

/// Narrow symmetric-only crypto surface used by the E0 air path.
pub trait E0SymmetricCrypto {
    /// Derives HKDF-SHA384 output.
    ///
    /// # Errors
    ///
    /// Returns crypto errors for invalid lengths or backend failure.
    fn hkdf(
        &self,
        salt: &[u8],
        ikm: &[u8],
        info: &[u8],
        output_len: usize,
    ) -> Result<Zeroizing<Vec<u8>>, ConstrainedError>;

    /// Derives two HKDF-SHA384 outputs sharing one salt/IKM extract.
    ///
    /// # Errors
    ///
    /// Returns crypto errors for invalid lengths or backend failure.
    #[allow(
        clippy::type_complexity,
        reason = "pair of zeroized HKDF outputs is clearer inline for callers"
    )]
    fn hkdf_pair(
        &self,
        salt: &[u8],
        ikm: &[u8],
        info_a: &[u8],
        output_len_a: usize,
        info_b: &[u8],
        output_len_b: usize,
    ) -> Result<(Zeroizing<Vec<u8>>, Zeroizing<Vec<u8>>), ConstrainedError> {
        Ok((
            self.hkdf(salt, ikm, info_a, output_len_a)?,
            self.hkdf(salt, ikm, info_b, output_len_b)?,
        ))
    }

    /// AES-256-GCM seals a plaintext.
    ///
    /// # Errors
    ///
    /// Returns crypto errors on backend failure.
    fn seal(
        &self,
        key: &AeadKey,
        nonce: &Nonce,
        aad: &[u8],
        plaintext: &[u8],
    ) -> Result<CiphertextWithTag, ConstrainedError>;

    /// AES-256-GCM opens a ciphertext with tag.
    ///
    /// # Errors
    ///
    /// Returns [`ConstrainedError::AuthenticationFailed`] on tag mismatch.
    fn open(
        &self,
        key: &AeadKey,
        nonce: &Nonce,
        aad: &[u8],
        ciphertext: &CiphertextWithTag,
    ) -> Result<Zeroizing<Vec<u8>>, ConstrainedError>;

    /// AES-256-GCM opens borrowed ciphertext-plus-tag bytes.
    ///
    /// # Errors
    ///
    /// Returns [`ConstrainedError::AuthenticationFailed`] on tag mismatch.
    fn open_bytes(
        &self,
        key: &AeadKey,
        nonce: &Nonce,
        aad: &[u8],
        ciphertext: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, ConstrainedError> {
        let sealed = CiphertextWithTag::from_bytes(ciphertext)
            .map_err(|_| ConstrainedError::AuthenticationFailed)?;
        self.open(key, nonce, aad, &sealed)
    }
}

/// Default symmetric implementation backed by the net-crypto provider.
#[derive(Debug, Clone, Copy, Default)]
pub struct DefaultE0Crypto;

impl E0SymmetricCrypto for DefaultE0Crypto {
    fn hkdf(
        &self,
        salt: &[u8],
        ikm: &[u8],
        info: &[u8],
        output_len: usize,
    ) -> Result<Zeroizing<Vec<u8>>, ConstrainedError> {
        let provider = AwsLcProvider::new();
        provider
            .hkdf_sha384(salt, ikm, info, output_len)
            .map_err(|_| ConstrainedError::Crypto("ratchet HKDF failed"))
    }

    fn hkdf_pair(
        &self,
        salt: &[u8],
        ikm: &[u8],
        info_a: &[u8],
        output_len_a: usize,
        info_b: &[u8],
        output_len_b: usize,
    ) -> Result<(Zeroizing<Vec<u8>>, Zeroizing<Vec<u8>>), ConstrainedError> {
        let provider = AwsLcProvider::new();
        provider
            .hkdf_sha384_pair(salt, ikm, info_a, output_len_a, info_b, output_len_b)
            .map_err(|_| ConstrainedError::Crypto("ratchet HKDF failed"))
    }

    fn seal(
        &self,
        key: &AeadKey,
        nonce: &Nonce,
        aad: &[u8],
        plaintext: &[u8],
    ) -> Result<CiphertextWithTag, ConstrainedError> {
        let provider = AwsLcProvider::new();
        provider
            .aead_seal(&Suite::V1, key, nonce, aad, plaintext)
            .map_err(|_| ConstrainedError::Crypto("parcel seal failed"))
    }

    fn open(
        &self,
        key: &AeadKey,
        nonce: &Nonce,
        aad: &[u8],
        ciphertext: &CiphertextWithTag,
    ) -> Result<Zeroizing<Vec<u8>>, ConstrainedError> {
        let provider = AwsLcProvider::new();
        provider
            .aead_open(&Suite::V1, key, nonce, aad, ciphertext)
            .map_err(|_| ConstrainedError::AuthenticationFailed)
    }

    fn open_bytes(
        &self,
        key: &AeadKey,
        nonce: &Nonce,
        aad: &[u8],
        ciphertext: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, ConstrainedError> {
        let provider = AwsLcProvider::new();
        provider
            .aead_open_bytes(&Suite::V1, key, nonce, aad, ciphertext)
            .map_err(|_| ConstrainedError::AuthenticationFailed)
    }
}

/// Symmetric HKDF ratchet for one E0 direction.
pub struct Ratchet {
    /// Current chain key (zeroized on drop).
    chain_key: Zeroizing<Vec<u8>>,
    /// Next 2-byte wire counter.
    counter: u16,
    /// Parcels sealed/opened in the current key epoch.
    epoch_messages: u32,
    /// Bound on messages per key epoch before an explicit rekey is required.
    rekey_interval: u32,
    /// Whether a rekey is required before the next parcel.
    rekey_required: bool,
}

impl fmt::Debug for Ratchet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ratchet")
            .field("chain_key", &"[redacted]")
            .field("counter", &self.counter)
            .field("epoch_messages", &self.epoch_messages)
            .field("rekey_interval", &self.rekey_interval)
            .field("rekey_required", &self.rekey_required)
            .finish()
    }
}

impl Ratchet {
    /// Creates a ratchet from a ceremony-derived 32-byte session key.
    ///
    /// # Errors
    ///
    /// Returns [`ConstrainedError::InvalidConfig`] for a short key or zero
    /// rekey interval.
    pub fn new(
        session_key: &[u8],
        rekey_interval: u32,
        crypto: &impl E0SymmetricCrypto,
    ) -> Result<Self, ConstrainedError> {
        if session_key.len() < AES_256_KEY_LEN {
            return Err(ConstrainedError::InvalidConfig(
                "session key must be at least 32 bytes",
            ));
        }
        if rekey_interval == 0 || rekey_interval > MAX_REKEY_INTERVAL {
            return Err(ConstrainedError::InvalidConfig(
                "rekey interval must be in 1..=65535",
            ));
        }
        let chain_key = crypto.hkdf(session_key, session_key, RATCHET_DOMAIN, 32)?;
        Ok(Self {
            chain_key,
            counter: 0,
            epoch_messages: 0,
            rekey_interval,
            rekey_required: false,
        })
    }

    /// Returns the next wire counter value.
    #[must_use]
    pub const fn counter(&self) -> u16 {
        self.counter
    }

    /// Returns the number of parcels processed in the current key epoch.
    #[must_use]
    pub const fn epoch_messages(&self) -> u32 {
        self.epoch_messages
    }

    /// Returns the configured rekey interval bound.
    #[must_use]
    pub const fn rekey_interval(&self) -> u32 {
        self.rekey_interval
    }

    /// Returns whether an explicit rekey is required before more parcels.
    #[must_use]
    pub const fn rekey_required(&self) -> bool {
        self.rekey_required
    }

    /// Performs an explicit symmetric rekey, advancing the chain key and
    /// resetting the epoch message count without resetting the wire counter.
    ///
    /// # Errors
    ///
    /// Returns crypto errors if HKDF fails.
    pub fn rekey(&mut self, crypto: &impl E0SymmetricCrypto) -> Result<(), ConstrainedError> {
        let next = crypto.hkdf(&self.chain_key, &self.chain_key, REKEY_DOMAIN, 32)?;
        self.chain_key = next;
        self.epoch_messages = 0;
        self.rekey_required = false;
        Ok(())
    }

    /// Derives the per-message AES key and nonce for the current counter.
    fn derive_message_key(
        &self,
        crypto: &impl E0SymmetricCrypto,
        counter: u16,
    ) -> Result<(AeadKey, Nonce), ConstrainedError> {
        let counter_bytes = counter.to_be_bytes();
        let (key_bytes, nonce_bytes) = crypto.hkdf_pair(
            &self.chain_key,
            &counter_bytes,
            MESSAGE_KEY_DOMAIN,
            32,
            PARCEL_COUNTER_DOMAIN,
            AES_256_GCM_NONCE_LEN,
        )?;
        let key = AeadKey::from_bytes(&key_bytes)
            .map_err(|_| ConstrainedError::Crypto("invalid derived key length"))?;
        let nonce = Nonce::from_bytes(&nonce_bytes)
            .map_err(|_| ConstrainedError::Crypto("invalid derived nonce length"))?;
        Ok((key, nonce))
    }

    /// Computes the next chain key for a commit at the given post-increment counter.
    fn next_chain_key(
        &self,
        crypto: &impl E0SymmetricCrypto,
        next_counter: u16,
    ) -> Result<Zeroizing<Vec<u8>>, ConstrainedError> {
        let info = chain_info(next_counter);
        crypto.hkdf(&self.chain_key, &self.chain_key, &info, 32)
    }

    /// Advances the chain key after one parcel for symmetric forward secrecy.
    fn advance_chain(&mut self, crypto: &impl E0SymmetricCrypto) -> Result<(), ConstrainedError> {
        let next = self.next_chain_key(crypto, self.counter)?;
        self.chain_key = next;
        Ok(())
    }

    /// Validates and returns the next wire counter without mutating state.
    const fn peek_counter(&self) -> Result<u16, ConstrainedError> {
        if self.rekey_required {
            return Err(ConstrainedError::PolicyRejected(
                "ratchet rekey required before next parcel",
            ));
        }
        let counter = self.counter;
        if self.epoch_messages >= self.rekey_interval {
            return Err(ConstrainedError::PolicyRejected(
                "ratchet rekey interval reached",
            ));
        }
        if counter == u16::MAX && self.epoch_messages > 0 {
            return Err(ConstrainedError::PolicyRejected(
                "ratchet 16-bit counter exhausted",
            ));
        }
        Ok(counter)
    }

    /// Commits the counter advance after a parcel has been fully prepared.
    const fn commit_counter(&mut self) {
        self.epoch_messages = self.epoch_messages.saturating_add(1);
        self.counter = self.counter.wrapping_add(1);
        if self.epoch_messages >= self.rekey_interval {
            self.rekey_required = true;
        }
    }

    /// Seals plaintext into an E0 parcel frame with a fixed 16-byte tag.
    ///
    /// # Errors
    ///
    /// Returns ratchet policy errors, crypto errors, or frame encoding errors.
    pub fn seal_frame(
        &mut self,
        crypto: &impl E0SymmetricCrypto,
        header: ParcelHeader,
        plaintext: &[u8],
    ) -> Result<ParcelFrame, ConstrainedError> {
        if plaintext.len() > E0_MAX_PAYLOAD {
            return Err(ConstrainedError::InvalidEncoding(
                "parcel frame exceeds E0 MTU",
            ));
        }
        let counter = self.peek_counter()?;
        let next_chain_key = self.next_chain_key(crypto, counter.wrapping_add(1))?;
        let (key, nonce) = self.derive_message_key(crypto, counter)?;
        let aad = frame_aad_array(&header, counter)?;
        let mut sealed_bytes = crypto.seal(&key, &nonce, &aad, plaintext)?.into_vec();
        if sealed_bytes.len() < E0_TAG_LEN {
            return Err(ConstrainedError::Crypto("sealed parcel shorter than tag"));
        }
        let split = sealed_bytes
            .len()
            .checked_sub(E0_TAG_LEN)
            .ok_or(ConstrainedError::Crypto("sealed parcel missing tag"))?;
        let tag_slice = sealed_bytes
            .get(split..)
            .ok_or(ConstrainedError::Crypto("sealed parcel missing tag"))?;
        if tag_slice.len() != AES_256_GCM_TAG_LEN || tag_slice.len() != E0_TAG_LEN {
            return Err(ConstrainedError::Crypto("parcel tag length mismatch"));
        }
        let tag: [u8; E0_TAG_LEN] = tag_slice
            .try_into()
            .map_err(|_| ConstrainedError::Crypto("parcel tag length mismatch"))?;
        sealed_bytes.truncate(split);
        let decoded_header = ParcelHeader::decode(&header.encode())?;
        if decoded_header != header {
            return Err(ConstrainedError::InvalidEncoding(
                "invalid parcel header for encoding",
            ));
        }
        let total = E0_PARCEL_OVERHEAD
            .checked_add(sealed_bytes.len())
            .ok_or(ConstrainedError::InvalidEncoding("parcel length overflow"))?;
        if total > E0_MAX_MTU {
            return Err(ConstrainedError::InvalidEncoding(
                "parcel frame exceeds E0 MTU",
            ));
        }
        let frame = ParcelFrame::new(header, counter, sealed_bytes, tag);
        self.chain_key = next_chain_key;
        self.commit_counter();
        Ok(frame)
    }

    /// Opens an E0 parcel frame, verifying the counter, tag, and AAD header.
    ///
    /// # Errors
    ///
    /// Returns authentication, counter, or crypto errors.
    pub fn open_frame(
        &mut self,
        crypto: &impl E0SymmetricCrypto,
        frame: &ParcelFrame,
    ) -> Result<Zeroizing<Vec<u8>>, ConstrainedError> {
        if frame.counter != self.counter {
            return Err(ConstrainedError::SequenceRejected(
                "parcel counter out of order",
            ));
        }
        if self.rekey_required || self.epoch_messages >= self.rekey_interval {
            return Err(ConstrainedError::PolicyRejected(
                "ratchet rekey required before next parcel",
            ));
        }
        let (key, nonce) = self.derive_message_key(crypto, frame.counter)?;
        let aad = frame_aad_array(&frame.header, frame.counter)?;
        let total = frame
            .ciphertext
            .len()
            .checked_add(E0_TAG_LEN)
            .ok_or(ConstrainedError::AuthenticationFailed)?;
        let mut sealed_stack = [0_u8; E0_MAX_MTU];
        let mut sealed_heap = Vec::new();
        let sealed_bytes: &[u8] = if total <= E0_MAX_MTU {
            if let Some(slot) = sealed_stack.get_mut(..frame.ciphertext.len()) {
                slot.copy_from_slice(&frame.ciphertext);
            }
            if let Some(slot) = sealed_stack.get_mut(frame.ciphertext.len()..total) {
                slot.copy_from_slice(&frame.tag);
            }
            sealed_stack
                .get(..total)
                .ok_or(ConstrainedError::AuthenticationFailed)?
        } else {
            sealed_heap.reserve(total);
            sealed_heap.extend_from_slice(&frame.ciphertext);
            sealed_heap.extend_from_slice(&frame.tag);
            sealed_heap.as_slice()
        };
        let plaintext = crypto.open_bytes(&key, &nonce, &aad, sealed_bytes)?;
        self.epoch_messages = self.epoch_messages.saturating_add(1);
        self.counter = self.counter.wrapping_add(1);
        if self.epoch_messages >= self.rekey_interval {
            self.rekey_required = true;
        }
        self.advance_chain(crypto)?;
        Ok(plaintext)
    }
}

/// Builds fixed stack info bytes for chain-key derivation.
fn chain_info(next_counter: u16) -> [u8; CHAIN_INFO_LEN] {
    let mut info = [0_u8; CHAIN_INFO_LEN];
    info[..RATCHET_DOMAIN.len()].copy_from_slice(RATCHET_DOMAIN);
    info[RATCHET_DOMAIN.len()..].copy_from_slice(&next_counter.to_be_bytes());
    info
}

/// Builds frame associated data on the stack.
fn frame_aad_array(
    header: &ParcelHeader,
    counter: u16,
) -> Result<[u8; FRAME_AAD_LEN], ConstrainedError> {
    let _type = FrameType::from_u8((header.version_type_flags() >> 4) & 0x03)?;
    let mut aad = [0_u8; FRAME_AAD_LEN];
    let mut offset = 0_usize;
    aad[offset..offset + FRAME_AAD_DOMAIN.len()].copy_from_slice(FRAME_AAD_DOMAIN);
    offset += FRAME_AAD_DOMAIN.len();
    aad[offset..offset + E0_METADATA_HEADER_LEN].copy_from_slice(&header.encode());
    offset += E0_METADATA_HEADER_LEN;
    aad[offset..].copy_from_slice(&counter.to_be_bytes());
    Ok(aad)
}

/// Builds associated data binding the full parcel header and counter.
///
/// # Errors
///
/// Returns encoding errors if the header is invalid.
pub fn frame_aad(header: &ParcelHeader, counter: u16) -> Result<Vec<u8>, ConstrainedError> {
    Ok(frame_aad_array(header, counter)?.to_vec())
}
