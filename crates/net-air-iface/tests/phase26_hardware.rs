// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 26 air-interface hardware tests: real PTY serial transport for
//! RNode/KISS/serial/AX.25 framing, BLE GATT fragmentation/reassembly, and
//! explicit hardware-unavailable errors.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::similar_names,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic PTY pair framing and BLE GATT fixture behavior"
)]

extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;

use net_air_iface::BleGattFramer;
#[cfg(all(feature = "hardware", unix))]
use net_air_iface::{
    Ax25Address, DriverStatus, HardwareSerialDriver, IfaceError, InterfaceDriver, InterfaceKind,
};
#[cfg(not(feature = "hardware"))]
use net_air_iface::{HardwareSerialDriver, IfaceError, InterfaceDriver, InterfaceKind};

#[cfg(all(feature = "hardware", unix))]
fn roundtrip(kind: InterfaceKind, mtu: usize) {
    let (mut sender, mut receiver) = HardwareSerialDriver::pair(kind, mtu).unwrap();
    assert_eq!(sender.kind(), kind);
    assert_eq!(sender.mtu(), mtu);
    assert_eq!(sender.status(), DriverStatus::Attached);
    assert_eq!(receiver.status(), DriverStatus::Attached);
    assert!(!sender.path().is_empty());

    let payload: Vec<u8> = (0..64_u8).map(|value| value.wrapping_mul(3)).collect();
    sender.send_frame(&payload).unwrap();
    let wire = sender.last_wire_frame().unwrap().to_vec();
    assert!(!wire.is_empty());
    let received = receiver.recv_frame().unwrap().unwrap();
    assert_eq!(received, payload);

    let reply = vec![0x7e, 0x7d, 0x00, 0xc0, 0xdb, 0x42, 0xff];
    receiver.send_frame(&reply).unwrap();
    assert_eq!(sender.recv_frame().unwrap().unwrap(), reply);
    sender.close().unwrap();
    assert_eq!(sender.status(), DriverStatus::Detached);
    assert!(matches!(
        sender.recv_frame(),
        Err(IfaceError::DriverDetached)
    ));
    let events = sender.poll_events();
    assert!(events.contains(&net_air_iface::DriverEvent::Detached));
}

#[cfg(all(feature = "hardware", unix))]
#[test]
fn pty_serial_transport_roundtrips_rnode_kiss_serial_and_ax25() {
    for kind in [
        InterfaceKind::RNode,
        InterfaceKind::Kiss,
        InterfaceKind::Serial,
    ] {
        roundtrip(kind, 256);
    }
    let (mut sender, mut receiver) = HardwareSerialDriver::pair_ax25(
        256,
        Ax25Address::new("NOCALL", 0).unwrap(),
        Ax25Address::new("PEER", 1).unwrap(),
    )
    .unwrap();
    sender.send_frame(b"ax25-over-tty").unwrap();
    assert_eq!(receiver.recv_frame().unwrap().unwrap(), b"ax25-over-tty");
    receiver.send_frame(b"reply").unwrap();
    assert_eq!(sender.recv_frame().unwrap().unwrap(), b"reply");

    let mut missing = HardwareSerialDriver::new(
        "/nonexistent/quantlinks-tty",
        115_200,
        InterfaceKind::Serial,
        256,
    )
    .unwrap();
    assert!(matches!(missing.open(), Err(IfaceError::Unsupported(_))));
}

#[cfg(all(feature = "hardware", unix))]
#[test]
fn pty_hardware_driver_reports_mtu_and_framing_errors() {
    let (mut sender, _receiver) = HardwareSerialDriver::pair(InterfaceKind::RNode, 32).unwrap();
    assert!(matches!(
        sender.send_frame(&[0xAA; 64]),
        Err(IfaceError::FrameTooLarge)
    ));
    assert!(HardwareSerialDriver::new("pty", 115_200, InterfaceKind::Pipe, 64).is_err());
}

#[cfg(all(feature = "hardware", unix))]
#[test]
fn pty_rnode_detect_and_configuration_handshake() {
    use net_air_iface::{RNODE_DETECT_MAGIC, RNodeCommand, RNodeRadioConfig};

    let (mut host, mut modem) = HardwareSerialDriver::pair(InterfaceKind::RNode, 255).unwrap();
    let responder = std::thread::spawn(move || {
        let mut configured = 0_usize;
        let mut configured_done = false;
        for _ in 0..80 {
            let Ok(Some((command, payload))) = modem.recv_rnode_command() else {
                continue;
            };
            match command {
                RNodeCommand::Detect => {
                    let mut response = RNODE_DETECT_MAGIC.to_vec();
                    response.extend_from_slice(&[1, 70]);
                    modem
                        .send_rnode_command(RNodeCommand::Detect, &response)
                        .unwrap();
                }
                RNodeCommand::Frequency
                | RNodeCommand::Bandwidth
                | RNodeCommand::TxPower
                | RNodeCommand::SpreadingFactor
                | RNodeCommand::CodingRate
                | RNodeCommand::Implicit => {
                    assert!(!payload.is_empty());
                    configured = configured.saturating_add(1);
                }
                RNodeCommand::RadioState => {
                    modem
                        .send_rnode_command(RNodeCommand::StatusRadio, &[1])
                        .unwrap();
                    modem
                        .send_rnode_command(RNodeCommand::Data, b"rnode-reply")
                        .unwrap();
                    configured_done = true;
                }
                RNodeCommand::Data => {
                    assert_eq!(payload, b"rnode-data");
                    if configured_done {
                        return configured;
                    }
                }
                _ => {}
            }
            if configured_done && configured >= 6 {
                // Keep polling for the host data frame.
            }
        }
        configured
    });
    let info = host
        .configure_rnode(&RNodeRadioConfig {
            frequency_hz: 868_000_000,
            bandwidth_hz: 125_000,
            tx_power_dbm: 14,
            spreading_factor: 9,
            coding_rate: 5,
        })
        .unwrap();
    assert_eq!(info.version, vec![1, 70]);
    assert_eq!(host.rnode_firmware(), Some([1, 70].as_slice()));
    let mut reply = None;
    for _ in 0..50 {
        if let Some(frame) = host.recv_frame().unwrap() {
            reply = Some(frame);
            break;
        }
        std::thread::sleep(core::time::Duration::from_millis(10));
    }
    assert_eq!(reply, Some(b"rnode-reply".to_vec()));
    host.send_frame(b"rnode-data").unwrap();
    let configured = responder.join().unwrap();
    assert_eq!(configured, 6);
}

#[cfg(not(feature = "hardware"))]
#[test]
fn hardware_serial_reports_unavailable_without_feature() {
    let mut driver =
        HardwareSerialDriver::new("/dev/ttyUSB0", 115_200, InterfaceKind::RNode, 256).unwrap();
    assert!(matches!(
        driver.open(),
        Err(IfaceError::Unsupported(
            "air-interface hardware feature not enabled"
        ))
    ));
    assert!(matches!(
        HardwareSerialDriver::pair(InterfaceKind::Kiss, 128),
        Err(IfaceError::Unsupported(_))
    ));
}

#[test]
fn ble_gatt_fragmentation_roundtrips_and_validates_att_mtu() {
    assert!(BleGattFramer::new(22).is_err());
    assert!(BleGattFramer::new(518).is_err());
    let framer = BleGattFramer::new(23).unwrap();
    assert_eq!(framer.att_mtu(), 23);
    assert_eq!(framer.max_fragment_bytes(), 20);
    let payload: Vec<u8> = (0..100_u16)
        .map(|value| u8::try_from(value % 251).unwrap())
        .collect();
    let fragments = framer.fragment(&payload).unwrap();
    assert!(fragments.len() > 1);
    for fragment in &fragments {
        assert!(!fragment.is_empty());
        assert!(fragment.len() <= framer.max_fragment_bytes());
    }
    let borrowed: Vec<&[u8]> = fragments.iter().map(Vec::as_slice).collect();
    assert_eq!(framer.reassemble(&borrowed).unwrap(), payload);
    assert!(framer.reassemble(&[]).is_err());
    assert!(framer.reassemble(&[&[0u8; 21]]).is_err());
    assert!(framer.fragment(&vec![0_u8; 513]).is_err());
}
