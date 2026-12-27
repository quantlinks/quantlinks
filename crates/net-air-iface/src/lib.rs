// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-air-iface`: deterministic air-interface drivers and framing/escaping
//! for `RNode`, KISS, AX.25, serial, BLE, and Pipe.
//!
//! The crate is sans-io and forbids unsafe code. Hardware-dependent probes are
//! ignored unless hardware is present; deterministic loopback/mock drivers
//! exercise every framing path in CI.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    reason = "items are grouped by API role; dependency duplicates are governed by cargo-deny"
)]

extern crate alloc;

pub mod ax25;
pub mod ble;
pub mod crc;
pub mod driver;
pub mod error;
pub mod hardware;
pub mod hdlc;
pub mod hotplug;
pub mod kiss;
pub mod pipe;
pub mod rnode;
pub mod serial;

pub use ax25::{
    AX25_ADDRESS_LEN, AX25_CONTROL_UI, AX25_PID_NO_L3, Ax25Address, Ax25Frame, MAX_AX25_INFO,
};
pub use ble::{
    ATT_NOTIFICATION_HEADER_BYTES, BLE_LENGTH_PREFIX_LEN, BleFramer, BleGattFramer, MAX_ATT_MTU,
    MAX_BLE_FRAME, MIN_ATT_MTU,
};
pub use crc::{crc16_ax25, crc16_ccitt};
pub use driver::{
    Ax25Driver, BleDriver, DriverEvent, DriverStatus, InterfaceDriver, InterfaceKind, KissDriver,
    PipeDriver, RNodeDriver, SerialDriver,
};
pub use error::IfaceError;
pub use hardware::HardwareSerialDriver;
pub use hdlc::{HDLC_ESC, HDLC_FLAG, HDLC_XOR, HdlcFramer, MAX_HDLC_FRAME};
pub use hotplug::{DriverId, HotplugEvent, HotplugEventKind, HotplugTracker, InterfaceRecord};
pub use kiss::{KISS_FEND, KISS_FESC, KISS_TFEND, KISS_TFESC, KissFramer, MAX_KISS_FRAME};
pub use pipe::{MAX_PIPE_FRAME, PIPE_LENGTH_PREFIX_LEN, PipeFramer};
pub use rnode::{RNODE_DETECT_MAGIC, RNodeCommand, RNodeDetectInfo, RNodeFramer, RNodeRadioConfig};
pub use serial::SerialFramer;
