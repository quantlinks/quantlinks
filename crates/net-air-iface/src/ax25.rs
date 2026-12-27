// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! AX.25 UI frame addressing, control/PID, and FCS framing.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "AX.25 address/FCS encoding operates on fixed 7-byte address fields and bounded info fields"
)]

use alloc::string::String;
use alloc::vec::Vec;

use crate::crc::crc16_ax25;
use crate::error::IfaceError;

/// Length of one AX.25 encoded address.
pub const AX25_ADDRESS_LEN: usize = 7;
/// Maximum AX.25 information field bytes.
pub const MAX_AX25_INFO: usize = 2_048;
/// AX.25 UI control byte.
pub const AX25_CONTROL_UI: u8 = 0x03;
/// AX.25 no-layer-3 PID.
pub const AX25_PID_NO_L3: u8 = 0xF0;

/// AX.25 callsign/SSID address.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ax25Address {
    /// Uppercase callsign (1-6 ASCII alphanumeric characters).
    call: String,
    /// SSID (0-15).
    ssid: u8,
}

impl Ax25Address {
    /// Creates a validated AX.25 address.
    ///
    /// # Errors
    ///
    /// Returns [`IfaceError::InvalidConfig`] for invalid callsign or SSID.
    pub fn new(call: &str, ssid: u8) -> Result<Self, IfaceError> {
        if call.is_empty() || call.len() > 6 || ssid > 15 {
            return Err(IfaceError::InvalidConfig(
                "AX.25 call must be 1-6 chars and SSID 0-15",
            ));
        }
        if !call
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
        {
            return Err(IfaceError::InvalidConfig(
                "AX.25 call must be uppercase ASCII letters/digits",
            ));
        }
        Ok(Self {
            call: String::from(call),
            ssid,
        })
    }

    /// Returns the callsign.
    #[must_use]
    pub fn call(&self) -> &str {
        &self.call
    }

    /// Returns the SSID.
    #[must_use]
    pub const fn ssid(&self) -> u8 {
        self.ssid
    }

    /// Encodes the address into 7 AX.25 bytes.
    #[must_use]
    pub fn encode(&self, last: bool) -> [u8; AX25_ADDRESS_LEN] {
        let mut out = [b' ' << 1; AX25_ADDRESS_LEN];
        for (index, byte) in self.call.bytes().enumerate().take(6) {
            if let Some(slot) = out.get_mut(index) {
                *slot = byte << 1;
            }
        }
        let extension = u8::from(last);
        out[6] = 0x60 | ((self.ssid & 0x0f) << 1) | extension;
        out
    }

    /// Decodes a 7-byte AX.25 address and returns its extension bit.
    ///
    /// # Errors
    ///
    /// Returns [`IfaceError::InvalidEncoding`] for invalid characters/SSID.
    pub fn decode(bytes: &[u8]) -> Result<(Self, bool), IfaceError> {
        if bytes.len() != AX25_ADDRESS_LEN {
            return Err(IfaceError::InvalidEncoding("AX.25 address must be 7 bytes"));
        }
        let mut call = String::new();
        for byte in bytes.iter().take(6) {
            let decoded = byte >> 1;
            let ch = char::from(decoded);
            if ch != ' ' {
                if !(ch.is_ascii_uppercase() || ch.is_ascii_digit()) {
                    return Err(IfaceError::InvalidEncoding(
                        "invalid AX.25 callsign character",
                    ));
                }
                call.push(ch);
            }
        }
        if call.is_empty() {
            return Err(IfaceError::InvalidEncoding("empty AX.25 callsign"));
        }
        let ssid_byte = bytes[6];
        let ssid = (ssid_byte >> 1) & 0x0f;
        let last = ssid_byte & 0x01 != 0;
        Ok((Self { call, ssid }, last))
    }
}

/// AX.25 UI frame with source/destination addresses, control/PID, and info.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ax25Frame {
    /// Destination address.
    pub destination: Ax25Address,
    /// Source address.
    pub source: Ax25Address,
    /// Control byte.
    pub control: u8,
    /// PID byte.
    pub pid: u8,
    /// Information field.
    pub info: Vec<u8>,
}

impl Ax25Frame {
    /// Builds a UI frame (control 0x03, PID 0xF0).
    ///
    /// # Errors
    ///
    /// Returns [`IfaceError::FrameTooLarge`] if info exceeds the limit.
    pub fn ui(
        destination: Ax25Address,
        source: Ax25Address,
        info: &[u8],
    ) -> Result<Self, IfaceError> {
        if info.len() > MAX_AX25_INFO {
            return Err(IfaceError::FrameTooLarge);
        }
        Ok(Self {
            destination,
            source,
            control: AX25_CONTROL_UI,
            pid: AX25_PID_NO_L3,
            info: info.to_vec(),
        })
    }

    /// Encodes the frame with addresses, control, PID, info, and AX.25 FCS.
    ///
    /// # Errors
    ///
    /// Returns [`IfaceError::FrameTooLarge`] for oversized info fields.
    pub fn encode(&self) -> Result<Vec<u8>, IfaceError> {
        if self.info.len() > MAX_AX25_INFO {
            return Err(IfaceError::FrameTooLarge);
        }
        let mut out = Vec::with_capacity(16 + self.info.len());
        out.extend_from_slice(&self.destination.encode(false));
        out.extend_from_slice(&self.source.encode(true));
        out.push(self.control);
        out.push(self.pid);
        out.extend_from_slice(&self.info);
        let fcs = crc16_ax25(&out);
        out.extend_from_slice(&fcs.to_le_bytes());
        Ok(out)
    }

    /// Decodes an AX.25 frame strictly and verifies the FCS.
    ///
    /// # Errors
    ///
    /// Returns encoding, address, or FCS errors.
    pub fn decode(bytes: &[u8]) -> Result<Self, IfaceError> {
        let min_len = AX25_ADDRESS_LEN * 2 + 2 + 2;
        if bytes.len() < min_len {
            return Err(IfaceError::InvalidEncoding("AX.25 frame too short"));
        }
        let payload_len = bytes.len().saturating_sub(2);
        let payload = bytes
            .get(..payload_len)
            .ok_or(IfaceError::InvalidEncoding("truncated AX.25 payload"))?;
        let fcs_bytes: [u8; 2] = bytes
            .get(payload_len..)
            .ok_or(IfaceError::InvalidEncoding("truncated AX.25 FCS"))?
            .try_into()
            .map_err(|_| IfaceError::InvalidEncoding("truncated AX.25 FCS"))?;
        if crc16_ax25(payload) != u16::from_le_bytes(fcs_bytes) {
            return Err(IfaceError::CrcMismatch);
        }
        let destination = Ax25Address::decode(
            payload
                .get(..AX25_ADDRESS_LEN)
                .ok_or(IfaceError::InvalidEncoding("truncated AX.25 destination"))?,
        )?;
        if destination.1 {
            return Err(IfaceError::InvalidEncoding(
                "AX.25 destination extension bit must be clear",
            ));
        }
        let source = Ax25Address::decode(
            payload
                .get(AX25_ADDRESS_LEN..AX25_ADDRESS_LEN * 2)
                .ok_or(IfaceError::InvalidEncoding("truncated AX.25 source"))?,
        )?;
        if !source.1 {
            return Err(IfaceError::InvalidEncoding(
                "AX.25 source extension bit must be set",
            ));
        }
        let control = *payload
            .get(AX25_ADDRESS_LEN * 2)
            .ok_or(IfaceError::InvalidEncoding("truncated AX.25 control"))?;
        let pid = *payload
            .get(AX25_ADDRESS_LEN * 2 + 1)
            .ok_or(IfaceError::InvalidEncoding("truncated AX.25 PID"))?;
        let info = payload
            .get(AX25_ADDRESS_LEN * 2 + 2..)
            .ok_or(IfaceError::InvalidEncoding("truncated AX.25 info"))?
            .to_vec();
        if info.len() > MAX_AX25_INFO {
            return Err(IfaceError::FrameTooLarge);
        }
        Ok(Self {
            destination: destination.0,
            source: source.0,
            control,
            pid,
            info,
        })
    }
}
