// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Serial framing path (HDLC flags, escaping, CRC-16).

use alloc::vec::Vec;

use crate::error::IfaceError;
use crate::hdlc::HdlcFramer;

/// Serial framer using HDLC framing with CRC-16.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SerialFramer {
    /// Underlying HDLC framer.
    hdlc: HdlcFramer,
}

impl SerialFramer {
    /// Creates a serial framer.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid frame limits.
    pub const fn new(max_frame: usize) -> Result<Self, IfaceError> {
        match HdlcFramer::new(max_frame) {
            Ok(hdlc) => Ok(Self { hdlc }),
            Err(error) => Err(error),
        }
    }

    /// Encodes a serial frame.
    ///
    /// # Errors
    ///
    /// Returns frame-size errors.
    pub fn encode(&self, payload: &[u8]) -> Result<Vec<u8>, IfaceError> {
        self.hdlc.encode(payload)
    }

    /// Decodes a serial frame.
    ///
    /// # Errors
    ///
    /// Returns encoding, escaping, CRC, or size errors.
    pub fn decode(&self, wire: &[u8]) -> Result<Vec<u8>, IfaceError> {
        self.hdlc.decode(wire)
    }
}
