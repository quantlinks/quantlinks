// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Feature-gated live serial/TTY air-interface transport.
//!
//! With the `hardware` feature enabled this driver opens real POSIX/com-port
//! TTY devices through the `serial2` crate and applies the RNode/KISS/serial/
//! AX.25/BLE framing paths. Without the feature (or when a device cannot be
//! opened) every operation returns an explicit hardware-unavailable error.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "serial framing offset math is bounded by validated wire frame limits"
)]

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
#[cfg(feature = "hardware")]
use core::time::Duration;
#[cfg(feature = "hardware")]
use std::io::ErrorKind;

#[cfg(feature = "hardware")]
use serial2::SerialPort;

use crate::ax25::{Ax25Address, Ax25Frame};
use crate::ble::{BleFramer, MAX_BLE_FRAME};
use crate::driver::{DriverEvent, DriverStatus, InterfaceDriver, InterfaceKind};
use crate::error::IfaceError;
use crate::hdlc::HDLC_FLAG;
use crate::kiss::{KISS_FEND, KissFramer};
use crate::rnode::{RNodeCommand, RNodeDetectInfo, RNodeFramer, RNodeRadioConfig};
use crate::serial::SerialFramer;

/// Live serial/TTY interface driver with framing for all air-interface kinds.
pub struct HardwareSerialDriver {
    /// Interface protocol/framing kind.
    kind: InterfaceKind,
    /// Configured payload MTU.
    mtu: usize,
    /// TTY path or com-port name.
    path: String,
    /// Serial baud rate.
    baud: u32,
    /// Current driver status.
    status: DriverStatus,
    /// Pending lifecycle events.
    events: Vec<DriverEvent>,
    /// Last encoded wire frame.
    last_wire: Option<Vec<u8>>,
    /// Partial inbound wire bytes awaiting a complete frame.
    rx_buffer: Vec<u8>,
    /// Local AX.25 address for AX.25 over TTY operation.
    ax25_local: Option<Ax25Address>,
    /// Peer AX.25 address for AX.25 over TTY operation.
    ax25_peer: Option<Ax25Address>,
    /// `RNode` firmware version reported by detect, when configured.
    rnode_firmware: Option<Vec<u8>>,
    /// Most recent `RNode` error frame payload, if any.
    rnode_last_error: Option<Vec<u8>>,
    /// Open serial port when the hardware feature is active.
    #[cfg(feature = "hardware")]
    port: Option<SerialPort>,
    /// Cached data-path KISS framer for this MTU.
    kiss_framer: Option<KissFramer>,
    /// Cached serial HDLC framer for this MTU.
    serial_framer: Option<SerialFramer>,
    /// Cached BLE framer for this MTU.
    ble_framer: Option<BleFramer>,
    /// Cached `RNode` data framer for this MTU.
    rnode_data_framer: Option<RNodeFramer>,
    /// Cached `RNode` command framer for this MTU.
    rnode_command_framer: Option<RNodeFramer>,
    /// Cached KISS framer used to wrap AX.25 frames.
    ax25_kiss_framer: Option<KissFramer>,
}

impl fmt::Debug for HardwareSerialDriver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HardwareSerialDriver")
            .field("kind", &self.kind)
            .field("mtu", &self.mtu)
            .field("path", &self.path)
            .field("baud", &self.baud)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

/// Maps serial I/O failures to explicit typed interface errors.
#[cfg(feature = "hardware")]
fn map_io(error: &std::io::Error, action: &'static str) -> IfaceError {
    match error.kind() {
        ErrorKind::PermissionDenied => IfaceError::Unsupported("serial port permission denied"),
        ErrorKind::NotFound => IfaceError::Unsupported("serial device not found"),
        ErrorKind::WouldBlock | ErrorKind::TimedOut => {
            IfaceError::DriverFailed("serial port read timed out")
        }
        _ => IfaceError::DriverFailed(action),
    }
}

impl HardwareSerialDriver {
    /// Creates a hardware serial/TTY driver (opened on [`InterfaceDriver::open`]).
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid path/baud/MTU or unsupported Pipe kind.
    pub fn new(
        path: impl Into<String>,
        baud: u32,
        kind: InterfaceKind,
        mtu: usize,
    ) -> Result<Self, IfaceError> {
        let normalized_path = path.into();
        if normalized_path.trim().is_empty() || baud == 0 || mtu == 0 {
            return Err(IfaceError::InvalidConfig(
                "serial path, baud, and MTU must be non-zero",
            ));
        }
        if kind == InterfaceKind::Pipe {
            return Err(IfaceError::InvalidConfig(
                "Pipe framing does not use a hardware serial port",
            ));
        }
        Ok(Self {
            kind,
            mtu,
            path: normalized_path,
            baud,
            status: DriverStatus::Detached,
            events: Vec::new(),
            last_wire: None,
            rx_buffer: Vec::new(),
            ax25_local: None,
            ax25_peer: None,
            rnode_firmware: None,
            rnode_last_error: None,
            #[cfg(feature = "hardware")]
            port: None,
            kiss_framer: KissFramer::new(mtu).ok(),
            serial_framer: SerialFramer::new(mtu).ok(),
            ble_framer: BleFramer::new(mtu).ok(),
            rnode_data_framer: RNodeFramer::new(mtu.saturating_add(1)).ok(),
            rnode_command_framer: RNodeFramer::new(mtu.saturating_add(16)).ok(),
            ax25_kiss_framer: KissFramer::new(mtu.saturating_add(20)).ok(),
        })
    }

    /// Returns the cached KISS framer or constructs it for deferred errors.
    const fn get_kiss_framer(&self) -> Result<KissFramer, IfaceError> {
        #[allow(
            clippy::option_if_let_else,
            reason = "const fn cannot use map_or_else closures"
        )]
        match self.kiss_framer {
            Some(framer) => Ok(framer),
            None => KissFramer::new(self.mtu),
        }
    }

    /// Returns the cached serial HDLC framer or constructs it for deferred errors.
    const fn get_serial_framer(&self) -> Result<SerialFramer, IfaceError> {
        #[allow(
            clippy::option_if_let_else,
            reason = "const fn cannot use map_or_else closures"
        )]
        match self.serial_framer {
            Some(framer) => Ok(framer),
            None => SerialFramer::new(self.mtu),
        }
    }

    /// Returns the cached BLE framer or constructs it for deferred errors.
    const fn get_ble_framer(&self) -> Result<BleFramer, IfaceError> {
        #[allow(
            clippy::option_if_let_else,
            reason = "const fn cannot use map_or_else closures"
        )]
        match self.ble_framer {
            Some(framer) => Ok(framer),
            None => BleFramer::new(self.mtu),
        }
    }

    /// Returns the cached `RNode` data framer or constructs it for deferred errors.
    const fn get_rnode_data_framer(&self) -> Result<RNodeFramer, IfaceError> {
        #[allow(
            clippy::option_if_let_else,
            reason = "const fn cannot use map_or_else closures"
        )]
        match self.rnode_data_framer {
            Some(framer) => Ok(framer),
            None => RNodeFramer::new(self.mtu.saturating_add(1)),
        }
    }

    /// Returns the cached `RNode` command framer or constructs it for deferred errors.
    const fn get_rnode_command_framer(&self) -> Result<RNodeFramer, IfaceError> {
        #[allow(
            clippy::option_if_let_else,
            reason = "const fn cannot use map_or_else closures"
        )]
        match self.rnode_command_framer {
            Some(framer) => Ok(framer),
            None => RNodeFramer::new(self.mtu.saturating_add(16)),
        }
    }

    /// Returns the cached AX.25-over-KISS framer or constructs it for deferred errors.
    const fn get_ax25_kiss_framer(&self) -> Result<KissFramer, IfaceError> {
        #[allow(
            clippy::option_if_let_else,
            reason = "const fn cannot use map_or_else closures"
        )]
        match self.ax25_kiss_framer {
            Some(framer) => Ok(framer),
            None => KissFramer::new(self.mtu.saturating_add(20)),
        }
    }

    /// Supplies local and peer AX.25 addresses for `InterfaceKind::Ax25`.
    #[must_use]
    pub fn with_ax25_addresses(mut self, local: Ax25Address, peer: Ax25Address) -> Self {
        self.ax25_local = Some(local);
        self.ax25_peer = Some(peer);
        self
    }

    /// Returns the configured interface kind.
    #[must_use]
    pub const fn kind(&self) -> InterfaceKind {
        self.kind
    }

    /// Returns the configured payload MTU.
    #[must_use]
    pub const fn mtu(&self) -> usize {
        self.mtu
    }

    /// Returns the configured path.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Returns the current status.
    #[must_use]
    pub const fn status(&self) -> DriverStatus {
        self.status
    }

    /// Ensures the driver is attached.
    const fn ensure_open(&self) -> Result<(), IfaceError> {
        match self.status {
            DriverStatus::Attached => Ok(()),
            DriverStatus::Detached => Err(IfaceError::DriverDetached),
            DriverStatus::Failed(reason) => Err(IfaceError::DriverFailed(reason)),
        }
    }

    /// Encodes one payload using the configured interface framing.
    fn encode_wire(&self, frame: &[u8]) -> Result<Vec<u8>, IfaceError> {
        if frame.len() > self.mtu {
            return Err(IfaceError::FrameTooLarge);
        }
        match self.kind {
            InterfaceKind::RNode => {
                let framer = self.get_rnode_data_framer()?;
                framer.encode(RNodeCommand::Data, frame)
            }
            InterfaceKind::Kiss => self.get_kiss_framer()?.encode(frame),
            InterfaceKind::Serial => self.get_serial_framer()?.encode(frame),
            InterfaceKind::Ble => self.get_ble_framer()?.encode(frame),
            InterfaceKind::Ax25 => {
                let local = self
                    .ax25_local
                    .as_ref()
                    .ok_or(IfaceError::InvalidConfig("AX.25 local address missing"))?;
                let peer = self
                    .ax25_peer
                    .as_ref()
                    .ok_or(IfaceError::InvalidConfig("AX.25 peer address missing"))?;
                let ax25 = Ax25Frame::ui(peer.clone(), local.clone(), frame)?.encode()?;
                self.get_ax25_kiss_framer()?.encode(&ax25)
            }
            InterfaceKind::Pipe => Err(IfaceError::Unsupported(
                "Pipe framing does not use a hardware serial port",
            )),
        }
    }

    /// Decodes one complete wire frame using the configured interface framing.
    fn decode_wire(&self, wire: &[u8]) -> Result<Vec<u8>, IfaceError> {
        match self.kind {
            InterfaceKind::RNode => {
                let framer = self.get_rnode_data_framer()?;
                let (command, payload) = framer.decode(wire)?;
                if command != RNodeCommand::Data {
                    return Err(IfaceError::InvalidEncoding(
                        "unexpected RNode command in data stream",
                    ));
                }
                Ok(payload)
            }
            InterfaceKind::Kiss => self.get_kiss_framer()?.decode(wire),
            InterfaceKind::Serial => self.get_serial_framer()?.decode(wire),
            InterfaceKind::Ble => self.get_ble_framer()?.decode(wire),
            InterfaceKind::Ax25 => {
                let kiss = self.get_ax25_kiss_framer()?;
                let ax25_wire = kiss.decode(wire)?;
                let frame = Ax25Frame::decode(&ax25_wire)?;
                let local = self
                    .ax25_local
                    .as_ref()
                    .ok_or(IfaceError::InvalidConfig("AX.25 local address missing"))?;
                let peer = self
                    .ax25_peer
                    .as_ref()
                    .ok_or(IfaceError::InvalidConfig("AX.25 peer address missing"))?;
                if frame.source != *peer || frame.destination != *local {
                    return Err(IfaceError::InvalidEncoding(
                        "AX.25 address mismatch on hardware link",
                    ));
                }
                Ok(frame.info)
            }
            InterfaceKind::Pipe => Err(IfaceError::Unsupported(
                "Pipe framing does not use a hardware serial port",
            )),
        }
    }

    /// Extracts one complete wire frame (including delimiters) from the receive buffer.
    fn extract_wire(&mut self) -> Result<Option<Vec<u8>>, IfaceError> {
        if self.kind == InterfaceKind::Ble {
            if self.rx_buffer.len() < 2 {
                return Ok(None);
            }
            let len = usize::from(u16::from_le_bytes([self.rx_buffer[0], self.rx_buffer[1]]));
            if len > MAX_BLE_FRAME {
                drop(self.rx_buffer.drain(..2));
                return Err(IfaceError::FrameTooLarge);
            }
            let total = len.saturating_add(2);
            if self.rx_buffer.len() < total {
                return Ok(None);
            }
            return Ok(Some(self.take_prefix(total)));
        }
        let flag = if matches!(self.kind, InterfaceKind::RNode | InterfaceKind::Serial) {
            HDLC_FLAG
        } else {
            KISS_FEND
        };
        loop {
            let Some(start) = self.rx_buffer.iter().position(|byte| *byte == flag) else {
                if self.rx_buffer.len() > self.max_rx_bytes() {
                    self.rx_buffer.clear();
                    return Err(IfaceError::FrameTooLarge);
                }
                return Ok(None);
            };
            if start > 0 {
                self.rx_buffer.drain(..start);
            }
            if self.rx_buffer.len() < 2 {
                return Ok(None);
            }
            let Some(offset) = self.rx_buffer[1..].iter().position(|byte| *byte == flag) else {
                if self.rx_buffer.len() > self.max_rx_bytes() {
                    self.rx_buffer.clear();
                    return Err(IfaceError::FrameTooLarge);
                }
                return Ok(None);
            };
            if offset == 0 {
                // Empty delimiter frame (idle flag fill or duplicated FEND):
                // drop one delimiter and keep scanning for a non-empty frame.
                self.rx_buffer.remove(0);
                continue;
            }
            let end = offset.saturating_add(2);
            return Ok(Some(self.take_prefix(end)));
        }
    }

    /// Moves the first `count` bytes out of `rx_buffer` without copying them.
    fn take_prefix(&mut self, count: usize) -> Vec<u8> {
        let bounded = count.min(self.rx_buffer.len());
        if bounded >= self.rx_buffer.len() {
            return core::mem::take(&mut self.rx_buffer);
        }
        let tail = self.rx_buffer.split_off(bounded);
        core::mem::replace(&mut self.rx_buffer, tail)
    }

    /// Extracts and decodes one complete data frame from the receive buffer.
    fn extract_frame(&mut self) -> Result<Option<Vec<u8>>, IfaceError> {
        loop {
            let Some(wire) = self.extract_wire()? else {
                return Ok(None);
            };
            if self.kind == InterfaceKind::RNode {
                let framer = self.get_rnode_command_framer()?;
                let (command, payload) = framer.decode(&wire)?;
                match command {
                    RNodeCommand::Data => return Ok(Some(payload)),
                    RNodeCommand::Error => {
                        self.rnode_last_error = Some(payload);
                    }
                    _ => {}
                }
                continue;
            }
            return self.decode_wire(&wire).map(Some);
        }
    }

    /// Returns the bounded inbound wire buffer limit.
    const fn max_rx_bytes(&self) -> usize {
        match self.kind {
            InterfaceKind::Ble => MAX_BLE_FRAME.saturating_add(2),
            _ => self.mtu.saturating_mul(8).saturating_add(256),
        }
    }

    /// Reads one chunk of bytes from the serial port into the receive buffer.
    #[cfg(feature = "hardware")]
    fn pull_bytes(&mut self) -> Result<bool, IfaceError> {
        let mut temp = [0_u8; 512];
        let read_result = match self.port.as_ref() {
            Some(port) => port.read(&mut temp),
            None => return Err(IfaceError::DriverDetached),
        };
        let count = match read_result {
            Ok(0) => return Ok(false),
            Ok(count) => count,
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                return Ok(false);
            }
            Err(error) => return Err(map_io(&error, "serial read failed")),
        };
        let chunk = temp
            .get(..count)
            .ok_or(IfaceError::InvalidEncoding("serial read length invalid"))?;
        self.rx_buffer.extend_from_slice(chunk);
        if self.rx_buffer.len() > self.max_rx_bytes() {
            self.rx_buffer.clear();
            return Err(IfaceError::FrameTooLarge);
        }
        Ok(true)
    }

    /// Hardware-disabled builds cannot pull serial bytes.
    #[cfg(not(feature = "hardware"))]
    #[allow(
        clippy::unused_self,
        clippy::needless_pass_by_ref_mut,
        reason = "keeps the same method signature as the hardware-enabled implementation"
    )]
    const fn pull_bytes(&mut self) -> Result<bool, IfaceError> {
        Err(IfaceError::Unsupported(
            "air-interface hardware feature not enabled",
        ))
    }

    /// Writes an encoded wire frame to the port.
    #[cfg_attr(
        not(feature = "hardware"),
        allow(
            clippy::needless_pass_by_ref_mut,
            reason = "keeps the same method signature as the hardware-enabled implementation"
        )
    )]
    #[cfg_attr(
        not(feature = "hardware"),
        allow(
            unused_variables,
            reason = "wire bytes are only written by the hardware-enabled implementation"
        )
    )]
    fn write_wire(&mut self, wire: Vec<u8>) -> Result<(), IfaceError> {
        self.ensure_open()?;
        #[cfg(feature = "hardware")]
        {
            let port = self.port.as_ref().ok_or(IfaceError::DriverDetached)?;
            port.write_all(&wire)
                .map_err(|error| map_io(&error, "serial write failed"))?;
            self.last_wire = Some(wire);
            Ok(())
        }
        #[cfg(not(feature = "hardware"))]
        {
            drop(wire);
            Err(IfaceError::Unsupported(
                "air-interface hardware feature not enabled",
            ))
        }
    }

    /// Reads available serial bytes and extracts one complete data frame.
    fn receive_available(&mut self) -> Result<Option<Vec<u8>>, IfaceError> {
        if let Some(frame) = self.extract_frame()? {
            return Ok(Some(frame));
        }
        for _ in 0..16 {
            if !self.pull_bytes()? {
                break;
            }
            if let Some(frame) = self.extract_frame()? {
                return Ok(Some(frame));
            }
        }
        Ok(None)
    }

    /// Returns the `RNode` firmware version bytes learned during detect.
    #[must_use]
    pub fn rnode_firmware(&self) -> Option<&[u8]> {
        self.rnode_firmware.as_deref()
    }

    /// Returns the most recent `RNode` error payload, if any.
    #[must_use]
    pub fn rnode_last_error(&self) -> Option<&[u8]> {
        self.rnode_last_error.as_deref()
    }

    /// Reads one decoded `RNode` command frame, waiting through bounded polls.
    fn read_rnode_command(
        &mut self,
        framer: RNodeFramer,
    ) -> Result<Option<(RNodeCommand, Vec<u8>)>, IfaceError> {
        for _ in 0..24 {
            if let Some(wire) = self.extract_wire()? {
                let (command, payload) = framer.decode(&wire)?;
                if command == RNodeCommand::Error {
                    self.rnode_last_error = Some(payload.clone());
                }
                return Ok(Some((command, payload)));
            }
            let _pulled = self.pull_bytes()?;
        }
        Ok(None)
    }

    /// Encodes and writes one `RNode` command frame.
    ///
    /// # Errors
    ///
    /// Returns config, framing, or serial write errors.
    pub fn send_rnode_command(
        &mut self,
        command: RNodeCommand,
        payload: &[u8],
    ) -> Result<(), IfaceError> {
        let framer = self.get_rnode_command_framer()?;
        let wire = framer.encode(command, payload)?;
        self.write_wire(wire)
    }

    /// Reads one `RNode` command frame, waiting through bounded polls.
    ///
    /// # Errors
    ///
    /// Returns framing or serial read errors.
    pub fn recv_rnode_command(&mut self) -> Result<Option<(RNodeCommand, Vec<u8>)>, IfaceError> {
        self.ensure_open()?;
        let framer = self.get_rnode_command_framer()?;
        self.read_rnode_command(framer)
    }

    /// Runs the `RNode` detect handshake and configures modem parameters.
    ///
    /// # Errors
    ///
    /// Returns config, framing, timeout, or firmware-reported errors.
    pub fn configure_rnode(
        &mut self,
        config: &RNodeRadioConfig,
    ) -> Result<RNodeDetectInfo, IfaceError> {
        if self.kind != InterfaceKind::RNode {
            return Err(IfaceError::InvalidConfig(
                "RNode configuration requires RNode interface kind",
            ));
        }
        self.ensure_open()?;
        let framer = self.get_rnode_command_framer()?;
        let detect = framer.encode_detect()?;
        self.write_wire(detect)?;
        let mut info = None;
        for _ in 0..8 {
            let Some((command, payload)) = self.read_rnode_command(framer)? else {
                continue;
            };
            if command == RNodeCommand::Detect {
                info = Some(RNodeFramer::decode_detect(&payload)?);
                break;
            }
            if command == RNodeCommand::Error {
                return Err(IfaceError::DriverFailed(
                    "RNode reported error during detect",
                ));
            }
        }
        let detected = info.ok_or(IfaceError::DriverFailed("RNode detect timed out"))?;
        self.rnode_firmware = Some(detected.version.clone());
        for frame in framer.encode_radio_config(config)? {
            self.write_wire(frame)?;
        }
        // Wait briefly for firmware status/error frames. Firmware that does
        // not emit a ready status is accepted once the bounded read elapses
        // without an error frame.
        for _ in 0..8 {
            let Some((command, payload)) = self.read_rnode_command(framer)? else {
                break;
            };
            match command {
                RNodeCommand::Error => {
                    self.rnode_last_error = Some(payload);
                    return Err(IfaceError::DriverFailed(
                        "RNode reported error during configuration",
                    ));
                }
                RNodeCommand::StatusRadio if payload.first() == Some(&1) => break,
                _ => {}
            }
        }
        Ok(detected)
    }
}

#[cfg(all(feature = "hardware", unix))]
impl HardwareSerialDriver {
    /// Creates a connected pair of PTY-backed hardware drivers for tests.
    ///
    /// # Errors
    ///
    /// Returns config or OS PTY errors.
    pub fn pair(kind: InterfaceKind, mtu: usize) -> Result<(Self, Self), IfaceError> {
        let (first_port, second_port) =
            SerialPort::pair().map_err(|error| map_io(&error, "serial PTY pair failed"))?;
        let first_driver = Self::from_pair_port(first_port, kind, mtu)?;
        let second_driver = Self::from_pair_port(second_port, kind, mtu)?;
        Ok((first_driver, second_driver))
    }

    /// Creates a connected PTY pair preconfigured for AX.25 framing.
    ///
    /// # Errors
    ///
    /// Returns config or OS PTY errors.
    pub fn pair_ax25(
        mtu: usize,
        local: Ax25Address,
        peer: Ax25Address,
    ) -> Result<(Self, Self), IfaceError> {
        let (first_port, second_port) =
            SerialPort::pair().map_err(|error| map_io(&error, "serial PTY pair failed"))?;
        let first = Self::from_pair_port(first_port, InterfaceKind::Ax25, mtu)?
            .with_ax25_addresses(local.clone(), peer.clone());
        let second = Self::from_pair_port(second_port, InterfaceKind::Ax25, mtu)?
            .with_ax25_addresses(peer, local);
        Ok((first, second))
    }

    /// Wraps an already-connected PTY port in an attached driver.
    fn from_pair_port(
        mut port: SerialPort,
        kind: InterfaceKind,
        mtu: usize,
    ) -> Result<Self, IfaceError> {
        port.set_read_timeout(Duration::from_millis(200))
            .map_err(|error| map_io(&error, "serial timeout setup failed"))?;
        let mut driver = Self::new("pty-pair", 115_200, kind, mtu)?;
        driver.port = Some(port);
        driver.status = DriverStatus::Attached;
        driver.events.push(DriverEvent::Attached);
        Ok(driver)
    }
}

#[cfg(not(all(feature = "hardware", unix)))]
impl HardwareSerialDriver {
    /// Reports that PTY hardware pairs require the `hardware` feature on Unix.
    ///
    /// # Errors
    ///
    /// Always returns [`IfaceError::Unsupported`].
    pub const fn pair(_kind: InterfaceKind, _mtu: usize) -> Result<(Self, Self), IfaceError> {
        Err(IfaceError::Unsupported(
            "hardware serial pairs require the hardware feature on Unix",
        ))
    }

    /// Reports that PTY hardware pairs require the `hardware` feature on Unix.
    ///
    /// # Errors
    ///
    /// Always returns [`IfaceError::Unsupported`].
    pub fn pair_ax25(
        _mtu: usize,
        _local: Ax25Address,
        _peer: Ax25Address,
    ) -> Result<(Self, Self), IfaceError> {
        Err(IfaceError::Unsupported(
            "hardware serial pairs require the hardware feature on Unix",
        ))
    }
}

impl InterfaceDriver for HardwareSerialDriver {
    fn kind(&self) -> InterfaceKind {
        self.kind
    }

    fn mtu(&self) -> usize {
        self.mtu
    }

    fn status(&self) -> DriverStatus {
        self.status
    }

    fn open(&mut self) -> Result<(), IfaceError> {
        if self.status == DriverStatus::Attached {
            return Ok(());
        }
        #[cfg(feature = "hardware")]
        {
            let mut port = SerialPort::open(self.path.as_str(), self.baud)
                .map_err(|error| map_io(&error, "serial device open failed"))?;
            port.set_read_timeout(Duration::from_millis(50))
                .map_err(|error| map_io(&error, "serial timeout setup failed"))?;
            self.port = Some(port);
            self.rx_buffer.clear();
            self.status = DriverStatus::Attached;
            self.events.push(DriverEvent::Attached);
            Ok(())
        }
        #[cfg(not(feature = "hardware"))]
        {
            Err(IfaceError::Unsupported(
                "air-interface hardware feature not enabled",
            ))
        }
    }

    fn close(&mut self) -> Result<(), IfaceError> {
        #[cfg(feature = "hardware")]
        if let Some(port) = self.port.take() {
            port.close()
                .map_err(|error| map_io(&error, "serial close failed"))?;
        }
        self.status = DriverStatus::Detached;
        self.events.push(DriverEvent::Detached);
        Ok(())
    }

    fn send_frame(&mut self, frame: &[u8]) -> Result<(), IfaceError> {
        let wire = self.encode_wire(frame)?;
        self.write_wire(wire)
    }

    fn recv_frame(&mut self) -> Result<Option<Vec<u8>>, IfaceError> {
        self.ensure_open()?;
        self.receive_available()
    }

    fn fail(&mut self, reason: &'static str) {
        #[cfg(feature = "hardware")]
        {
            self.port = None;
        }
        self.status = DriverStatus::Failed(reason);
        self.events.push(DriverEvent::Failed(reason));
    }

    fn poll_events(&mut self) -> Vec<DriverEvent> {
        core::mem::take(&mut self.events)
    }

    fn last_wire_frame(&self) -> Option<&[u8]> {
        self.last_wire.as_deref()
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        reason = "unit test fixture uses fixed serial frame bytes"
    )]

    use super::*;

    #[test]
    fn extract_wire_skips_empty_delimiter_frames() {
        let mut driver = HardwareSerialDriver::new("tty", 115_200, InterfaceKind::Serial, 256)
            .expect("driver config");
        driver.rx_buffer = vec![0x7E, 0x7E, 0x7E];
        assert!(driver.extract_wire().expect("no error").is_none());
        driver.rx_buffer = vec![0x7E, 0x7E, 0x01, 0x02, 0x7E];
        let wire = driver.extract_wire().expect("no error").expect("frame");
        assert_eq!(wire, vec![0x7E, 0x01, 0x02, 0x7E]);
        let mut kiss = HardwareSerialDriver::new("tty", 115_200, InterfaceKind::Kiss, 256)
            .expect("driver config");
        kiss.rx_buffer = vec![0xC0, 0xC0];
        assert!(kiss.extract_wire().expect("no error").is_none());
    }
}
