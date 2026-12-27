// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Optional Phase 29 hardware-in-the-loop serial/BLE attachment test.
#![allow(
    clippy::disallowed_methods,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "hardware-in-loop test is gated by explicit device environment variables and exercises the hardware feature through a dev-dependency"
)]

use net_air_iface::{DriverStatus, HardwareSerialDriver, InterfaceDriver, InterfaceKind};

#[test]
fn optional_hardware_in_loop_attachment_is_explicit() {
    let serial = std::env::var("QUANTLINKS_SERIAL_DEVICE").ok();
    let ble = std::env::var("QUANTLINKS_BLE_DEVICE").ok();
    if serial.is_none() && ble.is_none() {
        return;
    }
    let kind = match std::env::var("QUANTLINKS_SERIAL_KIND").as_deref() {
        Ok("rnode") => InterfaceKind::RNode,
        Ok("kiss") => InterfaceKind::Kiss,
        Ok("ax25") => InterfaceKind::Ax25,
        Ok("ble") => InterfaceKind::Ble,
        _ => InterfaceKind::Serial,
    };
    let Some(path) = serial.or(ble) else {
        panic!("missing device path");
    };
    let mut driver = HardwareSerialDriver::new(&path, 115_200, kind, 255).unwrap();
    driver.open().unwrap();
    assert_eq!(driver.status(), DriverStatus::Attached);
    assert_eq!(driver.kind(), kind);
    driver.close().unwrap();
    assert_eq!(driver.status(), DriverStatus::Detached);
}
