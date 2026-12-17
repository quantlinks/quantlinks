//! `RNode` firmware command framing over HDLC flag/escaping.
#![allow(
    clippy::arithmetic_side_effects,
    reason = "RNode command framing is bounded by HDLC max frame limits"
)]

use alloc::vec::Vec;

use crate::error::IfaceError;
use crate::hdlc::HdlcFramer;

/// `RNode` firmware command tags.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RNodeCommand {
    /// Data frame.
    Data,
    /// Detect/announce command.
    Detect,
    /// Set radio parameters.
    SetRadio,
    /// Set modem parameters.
    SetModem,
    /// Get radio parameters.
    GetRadio,
}

impl RNodeCommand {
    /// Returns the wire tag.
    #[must_use]
    pub const fn to_u8(self) -> u8 {
        match self {
            Self::Data => 0x00,
            Self::Detect => 0x08,
            Self::SetRadio => 0x01,
            Self::SetModem => 0x02,
            Self::GetRadio => 0x03,
        }
    }

    /// Parses a wire tag strictly.
    ///
    /// # Errors
    ///
    /// Returns [`IfaceError::Unsupported`] for unknown commands.
    pub const fn from_u8(tag: u8) -> Result<Self, IfaceError> {
        match tag {
            0x00 => Ok(Self::Data),
            0x08 => Ok(Self::Detect),
            0x01 => Ok(Self::SetRadio),
            0x02 => Ok(Self::SetModem),
            0x03 => Ok(Self::GetRadio),
            _ => Err(IfaceError::Unsupported("unknown RNode command")),
        }
    }
}

/// `RNode` command frame codec.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RNodeFramer {
    /// Underlying HDLC framer.
    hdlc: HdlcFramer,
}

impl RNodeFramer {
    /// Creates an `RNode` framer.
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

    /// Encodes command + payload into an HDLC frame.
    ///
    /// # Errors
    ///
    /// Returns frame-size or config errors.
    pub fn encode(&self, command: RNodeCommand, payload: &[u8]) -> Result<Vec<u8>, IfaceError> {
        let mut inner = Vec::with_capacity(payload.len().saturating_add(1));
        inner.push(command.to_u8());
        inner.extend_from_slice(payload);
        self.hdlc.encode(&inner)
    }

    /// Decodes an `RNode` command frame strictly.
    ///
    /// # Errors
    ///
    /// Returns encoding, escaping, CRC, or command errors.
    pub fn decode(&self, wire: &[u8]) -> Result<(RNodeCommand, Vec<u8>), IfaceError> {
        let inner = self.hdlc.decode(wire)?;
        let (command_byte, payload) = inner
            .split_first()
            .ok_or(IfaceError::InvalidEncoding("empty RNode frame"))?;
        let command = RNodeCommand::from_u8(*command_byte)?;
        Ok((command, payload.to_vec()))
    }
}
