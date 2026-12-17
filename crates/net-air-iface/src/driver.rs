//! Deterministic air-interface driver trait, mock/loopback drivers, hot-plug
//! events, and framing paths for `RNode`, KISS, AX.25, serial, BLE, and Pipe.

use alloc::collections::VecDeque;
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;

use crate::ax25::{AX25_ADDRESS_LEN, Ax25Address, Ax25Frame, MAX_AX25_INFO};
use crate::ble::{BleFramer, MAX_BLE_FRAME};
use crate::error::IfaceError;
use crate::hdlc::MAX_HDLC_FRAME;
use crate::kiss::{KissFramer, MAX_KISS_FRAME};
use crate::pipe::{MAX_PIPE_FRAME, PipeFramer};
use crate::rnode::{RNodeCommand, RNodeFramer};
use crate::serial::SerialFramer;

/// Air-interface driver kind.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterfaceKind {
    /// `RNode` firmware serial protocol.
    RNode,
    /// KISS TNC protocol.
    Kiss,
    /// AX.25 packet framing.
    Ax25,
    /// Generic serial framing.
    Serial,
    /// BLE GATT length-prefixed framing.
    Ble,
    /// Deterministic Pipe/mock driver.
    Pipe,
}

impl InterfaceKind {
    /// Returns the stable kind name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::RNode => "rnode",
            Self::Kiss => "kiss",
            Self::Ax25 => "ax25",
            Self::Serial => "serial",
            Self::Ble => "ble",
            Self::Pipe => "pipe",
        }
    }
}

/// Driver attachment/failure state.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverStatus {
    /// Not opened/attached.
    Detached,
    /// Open and usable.
    Attached,
    /// Failed with a static reason.
    Failed(&'static str),
}

/// Hot-plug/failure event emitted by a driver.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverEvent {
    /// Driver attached/opened.
    Attached,
    /// Driver detached/closed.
    Detached,
    /// Driver reported a failure.
    Failed(&'static str),
}

/// Deterministic air-interface driver trait.
pub trait InterfaceDriver {
    /// Returns the driver kind.
    fn kind(&self) -> InterfaceKind;

    /// Returns the maximum payload MTU in bytes.
    fn mtu(&self) -> usize;

    /// Returns the current driver status.
    fn status(&self) -> DriverStatus;

    /// Opens/attaches the driver.
    ///
    /// # Errors
    ///
    /// Returns config errors if the driver cannot be opened.
    fn open(&mut self) -> Result<(), IfaceError>;

    /// Closes/detaches the driver.
    ///
    /// # Errors
    ///
    /// Returns driver errors if closing fails.
    fn close(&mut self) -> Result<(), IfaceError>;

    /// Sends one payload frame through the interface framing path.
    ///
    /// # Errors
    ///
    /// Returns detached/failed/MTU/framing errors.
    fn send_frame(&mut self, frame: &[u8]) -> Result<(), IfaceError>;

    /// Receives one payload frame, if available.
    ///
    /// # Errors
    ///
    /// Returns detached/failed/decoding errors.
    fn recv_frame(&mut self) -> Result<Option<Vec<u8>>, IfaceError>;

    /// Injects a driver failure for hot-plug/failure reporting.
    fn fail(&mut self, reason: &'static str);

    /// Drains queued driver events.
    fn poll_events(&mut self) -> Vec<DriverEvent>;

    /// Returns the last encoded wire frame.
    fn last_wire_frame(&self) -> Option<&[u8]>;
}

/// Shared deterministic driver state.
#[derive(Debug, Clone, PartialEq, Eq)]
struct DriverCore {
    /// Interface kind.
    kind: InterfaceKind,
    /// Payload MTU.
    mtu: usize,
    /// Current status.
    status: DriverStatus,
    /// Pending events.
    events: Vec<DriverEvent>,
    /// Received frames (loopback/mock).
    rx_frames: VecDeque<Vec<u8>>,
    /// Last encoded wire bytes.
    last_wire: Option<Vec<u8>>,
    /// Loopback mode.
    loopback: bool,
}

impl DriverCore {
    /// Creates shared driver state.
    const fn new(kind: InterfaceKind, mtu: usize, loopback: bool) -> Result<Self, IfaceError> {
        if mtu == 0 {
            return Err(IfaceError::InvalidConfig("driver MTU must be non-zero"));
        }
        Ok(Self {
            kind,
            mtu,
            status: DriverStatus::Detached,
            events: Vec::new(),
            rx_frames: VecDeque::new(),
            last_wire: None,
            loopback,
        })
    }

    /// Ensures the driver is attached.
    const fn ensure_open(&self) -> Result<(), IfaceError> {
        match self.status {
            DriverStatus::Attached => Ok(()),
            DriverStatus::Detached => Err(IfaceError::DriverDetached),
            DriverStatus::Failed(reason) => Err(IfaceError::DriverFailed(reason)),
        }
    }

    /// Opens the driver and emits an event.
    fn open(&mut self) {
        if self.status != DriverStatus::Attached {
            self.status = DriverStatus::Attached;
            self.events.push(DriverEvent::Attached);
        }
    }

    /// Closes the driver and emits an event.
    fn close(&mut self) {
        self.status = DriverStatus::Detached;
        self.events.push(DriverEvent::Detached);
    }

    /// Marks the driver failed and emits an event.
    fn fail(&mut self, reason: &'static str) {
        self.status = DriverStatus::Failed(reason);
        self.events.push(DriverEvent::Failed(reason));
    }

    /// Validates payload MTU.
    const fn validate_mtu(&self, frame: &[u8]) -> Result<(), IfaceError> {
        if frame.len() > self.mtu {
            Err(IfaceError::FrameTooLarge)
        } else {
            Ok(())
        }
    }

    /// Records sent wire bytes and optional loopback frame.
    fn record_sent(&mut self, wire: Vec<u8>, loopback_frame: Option<Vec<u8>>) {
        self.last_wire = Some(wire);
        if self.loopback
            && let Some(frame) = loopback_frame
        {
            self.rx_frames.push_back(frame);
        }
    }

    /// Receives one loopback frame.
    fn recv(&mut self) -> Result<Option<Vec<u8>>, IfaceError> {
        self.ensure_open()?;
        Ok(self.rx_frames.pop_front())
    }

    /// Drains events.
    fn drain_events(&mut self) -> Vec<DriverEvent> {
        core::mem::take(&mut self.events)
    }
}

/// `RNode` driver over HDLC command framing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RNodeDriver {
    /// Shared state.
    core: DriverCore,
    /// `RNode` framer.
    framer: RNodeFramer,
}

impl RNodeDriver {
    /// Creates an `RNode` driver.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid MTU.
    pub fn new(mtu: usize, loopback: bool) -> Result<Self, IfaceError> {
        if mtu >= MAX_HDLC_FRAME {
            return Err(IfaceError::InvalidConfig("RNode MTU too large"));
        }
        let framer = RNodeFramer::new(mtu.saturating_add(1))?;
        Ok(Self {
            core: DriverCore::new(InterfaceKind::RNode, mtu, loopback)?,
            framer,
        })
    }
}

impl InterfaceDriver for RNodeDriver {
    fn kind(&self) -> InterfaceKind {
        self.core.kind
    }

    fn mtu(&self) -> usize {
        self.core.mtu
    }

    fn status(&self) -> DriverStatus {
        self.core.status
    }

    fn open(&mut self) -> Result<(), IfaceError> {
        self.core.open();
        Ok(())
    }

    fn close(&mut self) -> Result<(), IfaceError> {
        self.core.close();
        Ok(())
    }

    fn send_frame(&mut self, frame: &[u8]) -> Result<(), IfaceError> {
        self.core.ensure_open()?;
        self.core.validate_mtu(frame)?;
        let wire = self.framer.encode(RNodeCommand::Data, frame)?;
        let loopback = if self.core.loopback {
            let (command, payload) = self.framer.decode(&wire)?;
            if command != RNodeCommand::Data {
                return Err(IfaceError::InvalidEncoding(
                    "RNode loopback command mismatch",
                ));
            }
            Some(payload)
        } else {
            None
        };
        self.core.record_sent(wire, loopback);
        Ok(())
    }

    fn recv_frame(&mut self) -> Result<Option<Vec<u8>>, IfaceError> {
        self.core.recv()
    }

    fn fail(&mut self, reason: &'static str) {
        self.core.fail(reason);
    }

    fn poll_events(&mut self) -> Vec<DriverEvent> {
        self.core.drain_events()
    }

    fn last_wire_frame(&self) -> Option<&[u8]> {
        self.core.last_wire.as_deref()
    }
}

/// KISS TNC driver over FEND/FESC framing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KissDriver {
    /// Shared state.
    core: DriverCore,
    /// KISS framer.
    framer: KissFramer,
}

impl KissDriver {
    /// Creates a KISS driver.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid MTU.
    pub fn new(mtu: usize, loopback: bool) -> Result<Self, IfaceError> {
        if mtu > MAX_KISS_FRAME {
            return Err(IfaceError::InvalidConfig("KISS MTU too large"));
        }
        let framer = KissFramer::new(mtu)?;
        Ok(Self {
            core: DriverCore::new(InterfaceKind::Kiss, mtu, loopback)?,
            framer,
        })
    }
}

impl InterfaceDriver for KissDriver {
    fn kind(&self) -> InterfaceKind {
        self.core.kind
    }

    fn mtu(&self) -> usize {
        self.core.mtu
    }

    fn status(&self) -> DriverStatus {
        self.core.status
    }

    fn open(&mut self) -> Result<(), IfaceError> {
        self.core.open();
        Ok(())
    }

    fn close(&mut self) -> Result<(), IfaceError> {
        self.core.close();
        Ok(())
    }

    fn send_frame(&mut self, frame: &[u8]) -> Result<(), IfaceError> {
        self.core.ensure_open()?;
        self.core.validate_mtu(frame)?;
        let wire = self.framer.encode(frame)?;
        let loopback = if self.core.loopback {
            Some(self.framer.decode(&wire)?)
        } else {
            None
        };
        self.core.record_sent(wire, loopback);
        Ok(())
    }

    fn recv_frame(&mut self) -> Result<Option<Vec<u8>>, IfaceError> {
        self.core.recv()
    }

    fn fail(&mut self, reason: &'static str) {
        self.core.fail(reason);
    }

    fn poll_events(&mut self) -> Vec<DriverEvent> {
        self.core.drain_events()
    }

    fn last_wire_frame(&self) -> Option<&[u8]> {
        self.core.last_wire.as_deref()
    }
}

/// AX.25 UI frame driver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ax25Driver {
    /// Shared state.
    core: DriverCore,
    /// Local source address.
    local: Ax25Address,
    /// Peer destination address.
    peer: Ax25Address,
}

impl Ax25Driver {
    /// Creates an AX.25 driver.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid MTU.
    pub fn new(
        mtu: usize,
        loopback: bool,
        local: Ax25Address,
        peer: Ax25Address,
    ) -> Result<Self, IfaceError> {
        if mtu == 0 || mtu > MAX_AX25_INFO {
            return Err(IfaceError::InvalidConfig("AX.25 MTU out of bounds"));
        }
        Ok(Self {
            core: DriverCore::new(InterfaceKind::Ax25, mtu, loopback)?,
            local,
            peer,
        })
    }
}

impl InterfaceDriver for Ax25Driver {
    fn kind(&self) -> InterfaceKind {
        self.core.kind
    }

    fn mtu(&self) -> usize {
        self.core.mtu
    }

    fn status(&self) -> DriverStatus {
        self.core.status
    }

    fn open(&mut self) -> Result<(), IfaceError> {
        self.core.open();
        Ok(())
    }

    fn close(&mut self) -> Result<(), IfaceError> {
        self.core.close();
        Ok(())
    }

    fn send_frame(&mut self, frame: &[u8]) -> Result<(), IfaceError> {
        self.core.ensure_open()?;
        self.core.validate_mtu(frame)?;
        let ax25 = Ax25Frame::ui(self.peer.clone(), self.local.clone(), frame)?;
        let wire = ax25.encode()?;
        let loopback = if self.core.loopback {
            Some(Ax25Frame::decode(&wire)?.info)
        } else {
            None
        };
        self.core.record_sent(wire, loopback);
        Ok(())
    }

    fn recv_frame(&mut self) -> Result<Option<Vec<u8>>, IfaceError> {
        self.core.recv()
    }

    fn fail(&mut self, reason: &'static str) {
        self.core.fail(reason);
    }

    fn poll_events(&mut self) -> Vec<DriverEvent> {
        self.core.drain_events()
    }

    fn last_wire_frame(&self) -> Option<&[u8]> {
        self.core.last_wire.as_deref()
    }
}

/// Generic serial driver over HDLC framing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SerialDriver {
    /// Shared state.
    core: DriverCore,
    /// Serial framer.
    framer: SerialFramer,
}

impl SerialDriver {
    /// Creates a serial driver.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid MTU.
    pub fn new(mtu: usize, loopback: bool) -> Result<Self, IfaceError> {
        if mtu > MAX_HDLC_FRAME {
            return Err(IfaceError::InvalidConfig("serial MTU too large"));
        }
        let framer = SerialFramer::new(mtu)?;
        Ok(Self {
            core: DriverCore::new(InterfaceKind::Serial, mtu, loopback)?,
            framer,
        })
    }
}

impl InterfaceDriver for SerialDriver {
    fn kind(&self) -> InterfaceKind {
        self.core.kind
    }

    fn mtu(&self) -> usize {
        self.core.mtu
    }

    fn status(&self) -> DriverStatus {
        self.core.status
    }

    fn open(&mut self) -> Result<(), IfaceError> {
        self.core.open();
        Ok(())
    }

    fn close(&mut self) -> Result<(), IfaceError> {
        self.core.close();
        Ok(())
    }

    fn send_frame(&mut self, frame: &[u8]) -> Result<(), IfaceError> {
        self.core.ensure_open()?;
        self.core.validate_mtu(frame)?;
        let wire = self.framer.encode(frame)?;
        let loopback = if self.core.loopback {
            Some(self.framer.decode(&wire)?)
        } else {
            None
        };
        self.core.record_sent(wire, loopback);
        Ok(())
    }

    fn recv_frame(&mut self) -> Result<Option<Vec<u8>>, IfaceError> {
        self.core.recv()
    }

    fn fail(&mut self, reason: &'static str) {
        self.core.fail(reason);
    }

    fn poll_events(&mut self) -> Vec<DriverEvent> {
        self.core.drain_events()
    }

    fn last_wire_frame(&self) -> Option<&[u8]> {
        self.core.last_wire.as_deref()
    }
}

/// BLE GATT length-prefixed driver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BleDriver {
    /// Shared state.
    core: DriverCore,
    /// BLE framer.
    framer: BleFramer,
}

impl BleDriver {
    /// Creates a BLE driver.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid MTU.
    pub fn new(mtu: usize, loopback: bool) -> Result<Self, IfaceError> {
        if mtu > MAX_BLE_FRAME {
            return Err(IfaceError::InvalidConfig("BLE MTU too large"));
        }
        let framer = BleFramer::new(mtu)?;
        Ok(Self {
            core: DriverCore::new(InterfaceKind::Ble, mtu, loopback)?,
            framer,
        })
    }
}

impl InterfaceDriver for BleDriver {
    fn kind(&self) -> InterfaceKind {
        self.core.kind
    }

    fn mtu(&self) -> usize {
        self.core.mtu
    }

    fn status(&self) -> DriverStatus {
        self.core.status
    }

    fn open(&mut self) -> Result<(), IfaceError> {
        self.core.open();
        Ok(())
    }

    fn close(&mut self) -> Result<(), IfaceError> {
        self.core.close();
        Ok(())
    }

    fn send_frame(&mut self, frame: &[u8]) -> Result<(), IfaceError> {
        self.core.ensure_open()?;
        self.core.validate_mtu(frame)?;
        let wire = self.framer.encode(frame)?;
        let loopback = if self.core.loopback {
            Some(self.framer.decode(&wire)?)
        } else {
            None
        };
        self.core.record_sent(wire, loopback);
        Ok(())
    }

    fn recv_frame(&mut self) -> Result<Option<Vec<u8>>, IfaceError> {
        self.core.recv()
    }

    fn fail(&mut self, reason: &'static str) {
        self.core.fail(reason);
    }

    fn poll_events(&mut self) -> Vec<DriverEvent> {
        self.core.drain_events()
    }

    fn last_wire_frame(&self) -> Option<&[u8]> {
        self.core.last_wire.as_deref()
    }
}

/// Deterministic connected-pair Pipe/mock driver.
#[derive(Debug)]
pub struct PipeDriver {
    /// Shared state.
    core: DriverCore,
    /// Pipe framer.
    framer: PipeFramer,
    /// Inbound wire frames from the peer.
    inbound: Rc<RefCell<VecDeque<Vec<u8>>>>,
    /// Outbound wire frames to the peer.
    outbound: Rc<RefCell<VecDeque<Vec<u8>>>>,
}

impl PipeDriver {
    /// Creates a connected pair of Pipe drivers.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid MTU.
    pub fn pair(mtu: usize) -> Result<(Self, Self), IfaceError> {
        if mtu > MAX_PIPE_FRAME {
            return Err(IfaceError::InvalidConfig("pipe MTU too large"));
        }
        let framer = PipeFramer::new(mtu)?;
        let queue_a = Rc::new(RefCell::new(VecDeque::new()));
        let queue_b = Rc::new(RefCell::new(VecDeque::new()));
        let first = Self {
            core: DriverCore::new(InterfaceKind::Pipe, mtu, false)?,
            framer,
            inbound: Rc::clone(&queue_a),
            outbound: Rc::clone(&queue_b),
        };
        let second = Self {
            core: DriverCore::new(InterfaceKind::Pipe, mtu, false)?,
            framer,
            inbound: queue_b,
            outbound: queue_a,
        };
        Ok((first, second))
    }
}

impl InterfaceDriver for PipeDriver {
    fn kind(&self) -> InterfaceKind {
        self.core.kind
    }

    fn mtu(&self) -> usize {
        self.core.mtu
    }

    fn status(&self) -> DriverStatus {
        self.core.status
    }

    fn open(&mut self) -> Result<(), IfaceError> {
        self.core.open();
        Ok(())
    }

    fn close(&mut self) -> Result<(), IfaceError> {
        self.core.close();
        Ok(())
    }

    fn send_frame(&mut self, frame: &[u8]) -> Result<(), IfaceError> {
        self.core.ensure_open()?;
        self.core.validate_mtu(frame)?;
        let wire = self.framer.encode(frame)?;
        self.core.record_sent(wire.clone(), None);
        self.outbound.borrow_mut().push_back(wire);
        Ok(())
    }

    fn recv_frame(&mut self) -> Result<Option<Vec<u8>>, IfaceError> {
        self.core.ensure_open()?;
        let wire = self.inbound.borrow_mut().pop_front();
        match wire {
            Some(bytes) => Ok(Some(self.framer.decode(&bytes)?)),
            None => Ok(None),
        }
    }

    fn fail(&mut self, reason: &'static str) {
        self.core.fail(reason);
    }

    fn poll_events(&mut self) -> Vec<DriverEvent> {
        self.core.drain_events()
    }

    fn last_wire_frame(&self) -> Option<&[u8]> {
        self.core.last_wire.as_deref()
    }
}

/// Helper returning the maximum AX.25 frame info length for tests.
#[must_use]
pub const fn ax25_info_limit() -> usize {
    MAX_AX25_INFO
}

/// Helper returning the encoded AX.25 address length.
#[must_use]
pub const fn ax25_address_len() -> usize {
    AX25_ADDRESS_LEN
}
