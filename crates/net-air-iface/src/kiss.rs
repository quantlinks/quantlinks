// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! KISS framing with FEND/FESC/TFEND/TFESC escaping.
#![allow(
    clippy::arithmetic_side_effects,
    reason = "KISS frame bounds are fixed constants and capacity calculations are bounded"
)]

use alloc::vec::Vec;

use crate::error::IfaceError;

/// KISS frame delimiter.
pub const KISS_FEND: u8 = 0xC0;
/// KISS escape byte.
pub const KISS_FESC: u8 = 0xDB;
/// Escaped FEND byte.
pub const KISS_TFEND: u8 = 0xDC;
/// Escaped FESC byte.
pub const KISS_TFESC: u8 = 0xDD;
/// Maximum KISS frame payload bytes.
pub const MAX_KISS_FRAME: usize = 4_096;

/// KISS single-frame encoder/decoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KissFramer {
    /// Maximum payload bytes.
    max_frame: usize,
}

impl Default for KissFramer {
    fn default() -> Self {
        Self::new(MAX_KISS_FRAME).unwrap_or(Self { max_frame: 1 })
    }
}

impl KissFramer {
    /// Creates a KISS framer.
    ///
    /// # Errors
    ///
    /// Returns [`IfaceError::InvalidConfig`] for a zero or oversized frame limit.
    pub const fn new(max_frame: usize) -> Result<Self, IfaceError> {
        if max_frame == 0 || max_frame > MAX_KISS_FRAME {
            return Err(IfaceError::InvalidConfig(
                "KISS max frame must be in 1..=4096",
            ));
        }
        Ok(Self { max_frame })
    }

    /// Encodes a payload with FEND delimiters and escaping.
    ///
    /// # Errors
    ///
    /// Returns [`IfaceError::FrameTooLarge`] if the payload exceeds the limit.
    pub fn encode(&self, payload: &[u8]) -> Result<Vec<u8>, IfaceError> {
        if payload.len() > self.max_frame {
            return Err(IfaceError::FrameTooLarge);
        }
        let mut out = Vec::with_capacity(payload.len().saturating_add(2));
        out.push(KISS_FEND);
        for byte in payload {
            match *byte {
                KISS_FEND => {
                    out.push(KISS_FESC);
                    out.push(KISS_TFEND);
                }
                KISS_FESC => {
                    out.push(KISS_FESC);
                    out.push(KISS_TFESC);
                }
                value => out.push(value),
            }
        }
        out.push(KISS_FEND);
        Ok(out)
    }

    /// Decodes a single KISS frame strictly.
    ///
    /// # Errors
    ///
    /// Returns escaping/encoding/frame-size errors for malformed input.
    pub fn decode(&self, wire: &[u8]) -> Result<Vec<u8>, IfaceError> {
        if wire.len() < 2 || wire.first() != Some(&KISS_FEND) || wire.last() != Some(&KISS_FEND) {
            return Err(IfaceError::InvalidEncoding(
                "KISS frame must start and end with FEND",
            ));
        }
        let body = wire
            .get(1..wire.len().saturating_sub(1))
            .ok_or(IfaceError::InvalidEncoding("truncated KISS frame"))?;
        let mut out = Vec::new();
        let mut escaped = false;
        for byte in body {
            if escaped {
                match *byte {
                    KISS_TFEND => out.push(KISS_FEND),
                    KISS_TFESC => out.push(KISS_FESC),
                    _ => return Err(IfaceError::Escaping("invalid KISS escape sequence")),
                }
                escaped = false;
            } else {
                match *byte {
                    KISS_FEND => {
                        return Err(IfaceError::Escaping("unescaped FEND inside KISS frame"));
                    }
                    KISS_FESC => escaped = true,
                    value => out.push(value),
                }
            }
            if out.len() > self.max_frame {
                return Err(IfaceError::FrameTooLarge);
            }
        }
        if escaped {
            return Err(IfaceError::Escaping("dangling KISS escape byte"));
        }
        Ok(out)
    }
}
