//! `RNode` firmware command framing over HDLC flag/escaping.
#![allow(
    clippy::arithmetic_side_effects,
    reason = "RNode command framing is bounded by HDLC max frame limits"
)]

use alloc::vec::Vec;

use crate::error::IfaceError;
use crate::hdlc::HdlcFramer;

/// `RNode` detect request/response magic marker.
pub const RNODE_DETECT_MAGIC: [u8; 4] = [0x73, 0x6E, 0x72, 0x76];

/// `RNode` firmware command tags.
///
/// Tags follow the upstream `RNode` firmware serial protocol. Configuration
/// values are big-endian fixed-width integers except single-byte modem
/// parameters.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RNodeCommand {
    /// Data frame.
    Data,
    /// Set carrier frequency in Hz (4-byte big-endian `u32`).
    Frequency,
    /// Set channel bandwidth in Hz (4-byte big-endian `u32`).
    Bandwidth,
    /// Set transmit power in dBm (1-byte signed value).
    TxPower,
    /// Set spreading factor (1 byte).
    SpreadingFactor,
    /// Set coding rate denominator (1 byte, 5 = 4/5).
    CodingRate,
    /// Set radio state (1 byte: 0 = off, 1 = on).
    RadioState,
    /// Radio lock command (1 byte).
    RadioLock,
    /// Detect/announce command with magic payload.
    Detect,
    /// Implicit header mode (1 byte).
    Implicit,
    /// Leave command.
    Leave,
    /// Status: airtime lock acquired (1 byte).
    StatusAirtimeLock,
    /// Status: queue overflow counter (1 byte).
    StatusOverflow,
    /// Status: CSMA state (1 byte).
    StatusCsma,
    /// Status: random backoff value (1 byte).
    StatusRandom,
    /// Status: radio state (1 byte).
    StatusRadio,
    /// Status: queue length (1 byte).
    StatusQueue,
    /// Status: transmitting flag (1 byte).
    StatusTransmit,
    /// Status: RSSI in dBm (1-byte signed value).
    StatusRssi,
    /// Status: SNR in dB (1-byte signed value).
    StatusSnr,
    /// Firmware error report (1-byte code).
    Error,
}

impl RNodeCommand {
    /// Returns the wire tag.
    #[must_use]
    pub const fn to_u8(self) -> u8 {
        match self {
            Self::Data => 0x00,
            Self::Frequency => 0x01,
            Self::Bandwidth => 0x02,
            Self::TxPower => 0x03,
            Self::SpreadingFactor => 0x04,
            Self::CodingRate => 0x05,
            Self::RadioState => 0x06,
            Self::RadioLock => 0x07,
            Self::Detect => 0x08,
            Self::Implicit => 0x09,
            Self::Leave => 0x0A,
            Self::StatusAirtimeLock => 0x0B,
            Self::StatusOverflow => 0x0C,
            Self::StatusCsma => 0x0D,
            Self::StatusRandom => 0x0E,
            Self::StatusRadio => 0x0F,
            Self::StatusQueue => 0x10,
            Self::StatusTransmit => 0x11,
            Self::StatusRssi => 0x12,
            Self::StatusSnr => 0x13,
            Self::Error => 0x40,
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
            0x01 => Ok(Self::Frequency),
            0x02 => Ok(Self::Bandwidth),
            0x03 => Ok(Self::TxPower),
            0x04 => Ok(Self::SpreadingFactor),
            0x05 => Ok(Self::CodingRate),
            0x06 => Ok(Self::RadioState),
            0x07 => Ok(Self::RadioLock),
            0x08 => Ok(Self::Detect),
            0x09 => Ok(Self::Implicit),
            0x0A => Ok(Self::Leave),
            0x0B => Ok(Self::StatusAirtimeLock),
            0x0C => Ok(Self::StatusOverflow),
            0x0D => Ok(Self::StatusCsma),
            0x0E => Ok(Self::StatusRandom),
            0x0F => Ok(Self::StatusRadio),
            0x10 => Ok(Self::StatusQueue),
            0x11 => Ok(Self::StatusTransmit),
            0x12 => Ok(Self::StatusRssi),
            0x13 => Ok(Self::StatusSnr),
            0x40 => Ok(Self::Error),
            _ => Err(IfaceError::Unsupported("unknown RNode command")),
        }
    }
}

/// Desired modem parameters sent to `RNode` firmware during configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RNodeRadioConfig {
    /// Carrier frequency in Hz.
    pub frequency_hz: u32,
    /// Channel bandwidth in Hz.
    pub bandwidth_hz: u32,
    /// Transmit power in dBm.
    pub tx_power_dbm: i8,
    /// Spreading factor (typically 7-12).
    pub spreading_factor: u8,
    /// Coding rate denominator (5-8 for 4/5-4/8).
    pub coding_rate: u8,
}

/// Firmware identity reported by an `RNode` detect response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RNodeDetectInfo {
    /// Firmware version bytes following the detect magic marker, if any.
    pub version: Vec<u8>,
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

    /// Encodes the detect/announce request.
    ///
    /// # Errors
    ///
    /// Returns frame-size or config errors.
    pub fn encode_detect(&self) -> Result<Vec<u8>, IfaceError> {
        self.encode(RNodeCommand::Detect, &RNODE_DETECT_MAGIC)
    }

    /// Parses a detect response payload into firmware identity.
    ///
    /// # Errors
    ///
    /// Returns [`IfaceError::InvalidEncoding`] when the magic marker is absent.
    pub fn decode_detect(payload: &[u8]) -> Result<RNodeDetectInfo, IfaceError> {
        if payload.len() < RNODE_DETECT_MAGIC.len()
            || payload.get(..RNODE_DETECT_MAGIC.len()) != Some(RNODE_DETECT_MAGIC.as_slice())
        {
            return Err(IfaceError::InvalidEncoding(
                "RNode detect response missing magic marker",
            ));
        }
        let version = payload
            .get(RNODE_DETECT_MAGIC.len()..)
            .unwrap_or(&[])
            .to_vec();
        Ok(RNodeDetectInfo { version })
    }

    /// Encodes the full radio configuration sequence in transmission order.
    ///
    /// # Errors
    ///
    /// Returns config errors for out-of-range parameters or frame errors.
    pub fn encode_radio_config(
        &self,
        config: &RNodeRadioConfig,
    ) -> Result<Vec<Vec<u8>>, IfaceError> {
        if config.frequency_hz == 0
            || config.bandwidth_hz == 0
            || !(5..=12).contains(&config.spreading_factor)
            || !(5..=8).contains(&config.coding_rate)
        {
            return Err(IfaceError::InvalidConfig(
                "RNode radio parameters out of range",
            ));
        }
        Ok(vec![
            self.encode(RNodeCommand::Frequency, &config.frequency_hz.to_be_bytes())?,
            self.encode(RNodeCommand::Bandwidth, &config.bandwidth_hz.to_be_bytes())?,
            self.encode(RNodeCommand::TxPower, &config.tx_power_dbm.to_ne_bytes())?,
            self.encode(RNodeCommand::SpreadingFactor, &[config.spreading_factor])?,
            self.encode(RNodeCommand::CodingRate, &[config.coding_rate])?,
            self.encode(RNodeCommand::Implicit, &[0])?,
            self.encode(RNodeCommand::RadioState, &[1])?,
        ])
    }
}
