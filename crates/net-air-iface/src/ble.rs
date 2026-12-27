// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! BLE length-prefixed GATT frame codec.
#![allow(
    clippy::arithmetic_side_effects,
    reason = "BLE frame length prefix arithmetic is bounded by max frame size"
)]

use alloc::vec::Vec;

use crate::error::IfaceError;

/// Maximum BLE frame payload bytes.
pub const MAX_BLE_FRAME: usize = 512;
/// BLE length prefix bytes.
pub const BLE_LENGTH_PREFIX_LEN: usize = 2;

/// BLE length-prefixed framer (2-byte little-endian length).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BleFramer {
    /// Maximum payload bytes.
    max_frame: usize,
}

impl Default for BleFramer {
    fn default() -> Self {
        Self {
            max_frame: MAX_BLE_FRAME,
        }
    }
}

impl BleFramer {
    /// Creates a BLE framer.
    ///
    /// # Errors
    ///
    /// Returns [`IfaceError::InvalidConfig`] for zero or oversized limits.
    pub const fn new(max_frame: usize) -> Result<Self, IfaceError> {
        if max_frame == 0 || max_frame > MAX_BLE_FRAME {
            return Err(IfaceError::InvalidConfig(
                "BLE max frame must be in 1..=512",
            ));
        }
        Ok(Self { max_frame })
    }

    /// Encodes payload with a 2-byte little-endian length prefix.
    ///
    /// # Errors
    ///
    /// Returns [`IfaceError::FrameTooLarge`] if payload exceeds the limit.
    pub fn encode(&self, payload: &[u8]) -> Result<Vec<u8>, IfaceError> {
        if payload.len() > self.max_frame {
            return Err(IfaceError::FrameTooLarge);
        }
        let len = u16::try_from(payload.len()).map_err(|_| IfaceError::FrameTooLarge)?;
        let mut out = Vec::with_capacity(payload.len().saturating_add(BLE_LENGTH_PREFIX_LEN));
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(payload);
        Ok(out)
    }

    /// Decodes a BLE frame strictly.
    ///
    /// # Errors
    ///
    /// Returns encoding or frame-size errors for malformed input.
    pub fn decode(&self, wire: &[u8]) -> Result<Vec<u8>, IfaceError> {
        if wire.len() < BLE_LENGTH_PREFIX_LEN {
            return Err(IfaceError::InvalidEncoding("truncated BLE length prefix"));
        }
        let len_bytes: [u8; 2] = wire
            .get(..BLE_LENGTH_PREFIX_LEN)
            .ok_or(IfaceError::InvalidEncoding("truncated BLE length prefix"))?
            .try_into()
            .map_err(|_| IfaceError::InvalidEncoding("truncated BLE length prefix"))?;
        let len = usize::from(u16::from_le_bytes(len_bytes));
        if len > self.max_frame {
            return Err(IfaceError::FrameTooLarge);
        }
        if wire.len() != BLE_LENGTH_PREFIX_LEN.saturating_add(len) {
            return Err(IfaceError::InvalidEncoding(
                "BLE frame length does not match prefix",
            ));
        }
        Ok(wire
            .get(BLE_LENGTH_PREFIX_LEN..)
            .ok_or(IfaceError::InvalidEncoding("truncated BLE payload"))?
            .to_vec())
    }
}

/// Minimum ATT MTU defined by Bluetooth Core Specification.
pub const MIN_ATT_MTU: usize = 23;
/// Maximum negotiated ATT MTU supported by this framer.
pub const MAX_ATT_MTU: usize = 517;
/// ATT notification header bytes (opcode + attribute handle).
pub const ATT_NOTIFICATION_HEADER_BYTES: usize = 3;

/// BLE GATT notification fragmenter/reassembler around [`BleFramer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BleGattFramer {
    /// Negotiated ATT MTU in bytes.
    att_mtu: usize,
}

impl BleGattFramer {
    /// Creates a GATT framer for a negotiated ATT MTU.
    ///
    /// # Errors
    ///
    /// Returns [`IfaceError::InvalidConfig`] when MTU is outside 23..=517.
    pub const fn new(att_mtu: usize) -> Result<Self, IfaceError> {
        if att_mtu < MIN_ATT_MTU || att_mtu > MAX_ATT_MTU {
            return Err(IfaceError::InvalidConfig("ATT MTU must be in 23..=517"));
        }
        Ok(Self { att_mtu })
    }

    /// Returns the negotiated ATT MTU.
    #[must_use]
    pub const fn att_mtu(&self) -> usize {
        self.att_mtu
    }

    /// Returns the maximum fragment payload bytes per notification.
    #[must_use]
    pub const fn max_fragment_bytes(&self) -> usize {
        self.att_mtu.saturating_sub(ATT_NOTIFICATION_HEADER_BYTES)
    }

    /// Splits a length-prefixed BLE wire frame into GATT notification fragments.
    ///
    /// # Errors
    ///
    /// Returns config/frame-size errors from the inner [`BleFramer`].
    pub fn fragment(&self, payload: &[u8]) -> Result<Vec<Vec<u8>>, IfaceError> {
        let framer = BleFramer::new(MAX_BLE_FRAME)?;
        let wire = framer.encode(payload)?;
        let chunk = self.max_fragment_bytes();
        if chunk == 0 {
            return Err(IfaceError::InvalidConfig("ATT fragment size is zero"));
        }
        let mut fragments = Vec::with_capacity(wire.len().div_ceil(chunk));
        for part in wire.chunks(chunk) {
            fragments.push(part.to_vec());
        }
        Ok(fragments)
    }

    /// Reassembles GATT notification fragments into one BLE payload.
    ///
    /// # Errors
    ///
    /// Returns encoding/frame-size errors for empty, oversized, or malformed
    /// fragments and inner length-prefix validation failures.
    pub fn reassemble(&self, fragments: &[&[u8]]) -> Result<Vec<u8>, IfaceError> {
        if fragments.is_empty() {
            return Err(IfaceError::InvalidEncoding("empty BLE GATT fragment list"));
        }
        let chunk = self.max_fragment_bytes();
        let mut wire = Vec::new();
        for fragment in fragments {
            if fragment.is_empty() || fragment.len() > chunk {
                return Err(IfaceError::InvalidEncoding(
                    "BLE GATT fragment length out of range",
                ));
            }
            if wire.len().saturating_add(fragment.len()) > MAX_BLE_FRAME.saturating_add(2) {
                return Err(IfaceError::FrameTooLarge);
            }
            wire.extend_from_slice(fragment);
        }
        let framer = BleFramer::new(MAX_BLE_FRAME)?;
        framer.decode(&wire)
    }
}
