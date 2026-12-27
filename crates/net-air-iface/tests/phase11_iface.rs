// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 11 interface framing/driver tests: KISS, HDLC/serial, `RNode`, AX.25,
//! BLE, Pipe, loopback/mock driver paths, hot-plug/failure reporting, and
//! hardware-dependent ignored test behavior.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic interface framing and driver fixtures"
)]

extern crate alloc;

use alloc::vec;

use net_air_iface::{
    AX25_CONTROL_UI, AX25_PID_NO_L3, Ax25Address, Ax25Driver, Ax25Frame, BleDriver, BleFramer,
    DriverEvent, DriverId, DriverStatus, HdlcFramer, HotplugEventKind, HotplugTracker, IfaceError,
    InterfaceDriver, InterfaceKind, KissDriver, KissFramer, PipeDriver, PipeFramer, RNodeCommand,
    RNodeDriver, RNodeFramer, SerialDriver, SerialFramer, crc16_ax25, crc16_ccitt,
};

#[test]
fn kiss_framer_escaping_and_strict_decoding() {
    assert!(KissFramer::new(0).is_err());
    assert!(KissFramer::new(5_000).is_err());
    let framer = KissFramer::new(64).unwrap();
    let payload = vec![0x01, 0xC0, 0xDB, 0xDC, 0xDD, 0xFF];
    let wire = framer.encode(&payload).unwrap();
    assert_eq!(wire.first(), Some(&0xC0));
    assert_eq!(wire.last(), Some(&0xC0));
    assert_eq!(framer.decode(&wire).unwrap(), payload);
    assert!(wire.contains(&0xDB));
    // Invalid escape sequence, dangling escape, missing delimiters, inner FEND.
    assert!(matches!(
        framer.decode(&[0xC0, 0xDB, 0x00, 0xC0]),
        Err(IfaceError::Escaping(_))
    ));
    assert!(matches!(
        framer.decode(&[0xC0, 0x01, 0xDB, 0xC0]),
        Err(IfaceError::Escaping(_))
    ));
    assert!(matches!(
        framer.decode(&[0x01, 0xC0]),
        Err(IfaceError::InvalidEncoding(_))
    ));
    assert!(matches!(
        framer.decode(&[0xC0, 0x01, 0xC0, 0x02, 0xC0]),
        Err(IfaceError::Escaping(_))
    ));
    assert!(matches!(
        framer.encode(&[0_u8; 65]),
        Err(IfaceError::FrameTooLarge)
    ));
    let mut too_big = vec![0xC0];
    too_big.extend_from_slice(&[0x11_u8; 65]);
    too_big.push(0xC0);
    assert!(matches!(
        framer.decode(&too_big),
        Err(IfaceError::FrameTooLarge)
    ));
}

#[test]
fn hdlc_serial_and_rnode_framing_paths() {
    assert!(HdlcFramer::new(0).is_err());
    assert!(HdlcFramer::new(5_000).is_err());
    assert!(SerialFramer::new(0).is_err());
    assert!(RNodeFramer::new(0).is_err());
    let framer = HdlcFramer::new(64).unwrap();
    let payload = vec![0x7E, 0x7D, 0x20, 0x01, 0xFF];
    let wire = framer.encode(&payload).unwrap();
    assert_eq!(wire.first(), Some(&0x7E));
    assert_eq!(wire.last(), Some(&0x7E));
    assert_eq!(framer.decode(&wire).unwrap(), payload);
    assert!(wire.contains(&0x7D));

    // CRC corruption rejected.
    let mut corrupt = wire;
    let middle = corrupt.len() / 2;
    corrupt[middle] ^= 0x01;
    assert!(matches!(
        framer.decode(&corrupt),
        Err(IfaceError::CrcMismatch | IfaceError::Escaping(_) | IfaceError::InvalidEncoding(_))
    ));
    // Invalid/dangling escapes and missing flags.
    assert!(matches!(
        framer.decode(&[0x7E, 0x7D, 0x7E, 0x7E]),
        Err(IfaceError::Escaping(_))
    ));
    assert!(matches!(
        framer.decode(&[0x7E, 0x01, 0x7D, 0x7E]),
        Err(IfaceError::Escaping(_))
    ));
    assert!(matches!(
        framer.decode(&[0x01, 0x7E]),
        Err(IfaceError::InvalidEncoding(_))
    ));
    assert!(matches!(
        framer.decode(&[0x7E, 0x7E]),
        Err(IfaceError::InvalidEncoding(_))
    ));

    let serial = SerialFramer::new(64).unwrap();
    let serial_wire = serial.encode(&payload).unwrap();
    assert_eq!(serial.decode(&serial_wire).unwrap(), payload);

    let rnode = RNodeFramer::new(64).unwrap();
    for command in [
        RNodeCommand::Data,
        RNodeCommand::Frequency,
        RNodeCommand::Bandwidth,
        RNodeCommand::TxPower,
        RNodeCommand::SpreadingFactor,
        RNodeCommand::CodingRate,
        RNodeCommand::RadioState,
        RNodeCommand::Detect,
        RNodeCommand::Error,
    ] {
        let encoded = rnode.encode(command, &payload).unwrap();
        let (decoded_command, decoded_payload) = rnode.decode(&encoded).unwrap();
        assert_eq!(decoded_command, command);
        assert_eq!(decoded_payload, payload);
        assert_eq!(RNodeCommand::from_u8(command.to_u8()).unwrap(), command);
    }
    assert!(matches!(
        RNodeCommand::from_u8(0xFF),
        Err(IfaceError::Unsupported(_))
    ));
    let empty_inner = framer.encode(&[]).unwrap();
    assert!(matches!(
        rnode.decode(&empty_inner),
        Err(IfaceError::InvalidEncoding(_))
    ));
    let unknown_command = framer.encode(&[0xFF, 0x01]).unwrap();
    assert!(matches!(
        rnode.decode(&unknown_command),
        Err(IfaceError::Unsupported(_))
    ));
    assert_eq!(crc16_ccitt(b"123456789"), 0x29B1);
}

#[test]
fn ax25_addressing_fcs_and_strict_decoding() {
    assert!(Ax25Address::new("", 0).is_err());
    assert!(Ax25Address::new("toolong", 0).is_err());
    assert!(Ax25Address::new("abc", 0).is_err());
    assert!(Ax25Address::new("ABC", 16).is_err());
    let dest = Ax25Address::new("APRS", 0).unwrap();
    let source = Ax25Address::new("N0CALL", 3).unwrap();
    assert_eq!(dest.call(), "APRS");
    assert_eq!(source.ssid(), 3);
    let encoded_dest = dest.encode(false);
    assert_eq!(encoded_dest.len(), 7);
    let (decoded_dest, ext) = Ax25Address::decode(&encoded_dest).unwrap();
    assert_eq!(decoded_dest, dest);
    assert!(!ext);
    let encoded_source = source.encode(true);
    let (decoded_source, ext) = Ax25Address::decode(&encoded_source).unwrap();
    assert_eq!(decoded_source, source);
    assert!(ext);
    assert!(Ax25Address::decode(&encoded_dest[..6]).is_err());

    let frame = Ax25Frame::ui(dest.clone(), source.clone(), b"hello-ax25").unwrap();
    assert_eq!(frame.control, AX25_CONTROL_UI);
    assert_eq!(frame.pid, AX25_PID_NO_L3);
    let wire = frame.encode().unwrap();
    assert_eq!(Ax25Frame::decode(&wire).unwrap(), frame);
    assert!(matches!(
        Ax25Frame::decode(&wire[..10]),
        Err(IfaceError::InvalidEncoding(_))
    ));
    let mut corrupt = frame.encode().unwrap();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 0xff;
    assert_eq!(Ax25Frame::decode(&corrupt), Err(IfaceError::CrcMismatch));
    // FCS helper is deterministic and detects single-byte changes.
    assert_eq!(crc16_ax25(b"hello-ax25"), crc16_ax25(b"hello-ax25"));
    assert_ne!(crc16_ax25(b"hello-ax25"), crc16_ax25(b"hello-ax26"));
    // Invalid extension bit order rejected.
    let mut bad_ext = wire;
    bad_ext[6] |= 0x01;
    let payload_len = bad_ext.len() - 2;
    let fcs = crc16_ax25(&bad_ext[..payload_len]);
    bad_ext[payload_len..].copy_from_slice(&fcs.to_le_bytes());
    assert!(matches!(
        Ax25Frame::decode(&bad_ext),
        Err(IfaceError::InvalidEncoding(_))
    ));
    assert!(Ax25Frame::ui(dest, source, &[0_u8; 2_049]).is_err());
}

#[test]
fn ble_and_pipe_length_prefixed_framing() {
    assert!(BleFramer::new(0).is_err());
    assert!(BleFramer::new(513).is_err());
    let ble = BleFramer::new(64).unwrap();
    let payload = vec![0xAA, 0xBB, 0xCC];
    let wire = ble.encode(&payload).unwrap();
    assert_eq!(&wire[..2], &[3, 0]);
    assert_eq!(ble.decode(&wire).unwrap(), payload);
    assert!(matches!(
        ble.decode(&wire[..1]),
        Err(IfaceError::InvalidEncoding(_))
    ));
    assert!(matches!(
        ble.decode(&[5, 0, 1, 2]),
        Err(IfaceError::InvalidEncoding(_))
    ));
    assert!(matches!(
        ble.encode(&[0_u8; 65]),
        Err(IfaceError::FrameTooLarge)
    ));
    assert!(matches!(
        ble.decode(&[0xFF, 0xFF]),
        Err(IfaceError::FrameTooLarge)
    ));

    assert!(PipeFramer::new(0).is_err());
    assert!(PipeFramer::new(5_000).is_err());
    let pipe = PipeFramer::new(64).unwrap();
    let wire = pipe.encode(&payload).unwrap();
    assert_eq!(&wire[..4], &[0, 0, 0, 3]);
    assert_eq!(pipe.decode(&wire).unwrap(), payload);
    assert!(matches!(
        pipe.decode(&wire[..2]),
        Err(IfaceError::InvalidEncoding(_))
    ));
    assert!(matches!(
        pipe.decode(&[0, 0, 0, 5, 1, 2]),
        Err(IfaceError::InvalidEncoding(_))
    ));
    assert!(matches!(
        pipe.encode(&[0_u8; 65]),
        Err(IfaceError::FrameTooLarge)
    ));
    assert!(matches!(
        pipe.decode(&[0, 0, 0xFF, 0xFF]),
        Err(IfaceError::FrameTooLarge)
    ));
}

fn assert_driver_lifecycle(driver: &mut impl InterfaceDriver, payload: &[u8]) {
    assert_eq!(driver.status(), DriverStatus::Detached);
    assert_eq!(driver.send_frame(payload), Err(IfaceError::DriverDetached));
    driver.open().unwrap();
    assert_eq!(driver.status(), DriverStatus::Attached);
    assert_eq!(driver.poll_events(), vec![DriverEvent::Attached]);
    driver.send_frame(payload).unwrap();
    assert!(driver.last_wire_frame().is_some());
    assert_eq!(driver.recv_frame().unwrap().as_deref(), Some(payload));
    assert!(driver.recv_frame().unwrap().is_none());
    assert!(matches!(
        driver.send_frame(&vec![0_u8; driver.mtu().saturating_add(1)]),
        Err(IfaceError::FrameTooLarge)
    ));
    driver.fail("radio lost");
    assert_eq!(driver.status(), DriverStatus::Failed("radio lost"));
    assert_eq!(
        driver.send_frame(payload),
        Err(IfaceError::DriverFailed("radio lost"))
    );
    assert_eq!(
        driver.poll_events(),
        vec![DriverEvent::Failed("radio lost")]
    );
    driver.open().unwrap();
    assert_eq!(driver.status(), DriverStatus::Attached);
    assert_eq!(driver.poll_events(), vec![DriverEvent::Attached]);
    driver.close().unwrap();
    assert_eq!(driver.status(), DriverStatus::Detached);
    assert_eq!(driver.poll_events(), vec![DriverEvent::Detached]);
    assert_eq!(driver.send_frame(payload), Err(IfaceError::DriverDetached));
}

#[test]
fn loopback_driver_tests_cover_each_interface_framing_path() {
    let payload = vec![0x00, 0x7E, 0x7D, 0xC0, 0xDB, 0xFF, 0x55];
    let mut rnode = RNodeDriver::new(64, true).unwrap();
    assert_eq!(rnode.kind(), InterfaceKind::RNode);
    assert_eq!(rnode.mtu(), 64);
    assert_eq!(InterfaceKind::RNode.name(), "rnode");
    assert_driver_lifecycle(&mut rnode, &payload);
    assert!(RNodeDriver::new(0, true).is_err());
    assert!(RNodeDriver::new(5_000, true).is_err());

    let mut kiss = KissDriver::new(64, true).unwrap();
    assert_eq!(kiss.kind(), InterfaceKind::Kiss);
    assert_driver_lifecycle(&mut kiss, &payload);
    assert!(KissDriver::new(0, true).is_err());
    assert!(KissDriver::new(5_000, true).is_err());

    let local = Ax25Address::new("N0CALL", 1).unwrap();
    let peer = Ax25Address::new("APRS", 0).unwrap();
    let mut ax25 = Ax25Driver::new(64, true, local, peer).unwrap();
    assert_eq!(ax25.kind(), InterfaceKind::Ax25);
    assert_driver_lifecycle(&mut ax25, &payload);
    assert!(
        Ax25Driver::new(
            0,
            true,
            Ax25Address::new("A", 0).unwrap(),
            Ax25Address::new("B", 0).unwrap()
        )
        .is_err()
    );

    let mut serial = SerialDriver::new(64, true).unwrap();
    assert_eq!(serial.kind(), InterfaceKind::Serial);
    assert_driver_lifecycle(&mut serial, &payload);
    assert!(SerialDriver::new(0, true).is_err());
    assert!(SerialDriver::new(5_000, true).is_err());

    let mut ble = BleDriver::new(64, true).unwrap();
    assert_eq!(ble.kind(), InterfaceKind::Ble);
    assert_driver_lifecycle(&mut ble, &payload);
    assert!(BleDriver::new(0, true).is_err());
    assert!(BleDriver::new(513, true).is_err());

    // Pipe pair is a deterministic mock transport path.
    let (mut first, mut second) = PipeDriver::pair(64).unwrap();
    assert_eq!(first.kind(), InterfaceKind::Pipe);
    assert_eq!(first.status(), DriverStatus::Detached);
    first.open().unwrap();
    second.open().unwrap();
    assert_eq!(first.poll_events(), vec![DriverEvent::Attached]);
    assert_eq!(second.poll_events(), vec![DriverEvent::Attached]);
    first.send_frame(&payload).unwrap();
    assert_eq!(first.last_wire_frame().unwrap().len(), 4 + payload.len());
    assert_eq!(second.recv_frame().unwrap(), Some(payload.clone()));
    assert!(second.recv_frame().unwrap().is_none());
    second.send_frame(b"reply").unwrap();
    assert_eq!(first.recv_frame().unwrap(), Some(b"reply".to_vec()));
    assert!(matches!(
        first.send_frame(&[0_u8; 65]),
        Err(IfaceError::FrameTooLarge)
    ));
    first.fail("pipe broken");
    assert_eq!(
        first.send_frame(b"x"),
        Err(IfaceError::DriverFailed("pipe broken"))
    );
    assert_eq!(
        first.poll_events(),
        vec![DriverEvent::Failed("pipe broken")]
    );
    second.close().unwrap();
    assert_eq!(second.status(), DriverStatus::Detached);
    assert_eq!(second.recv_frame(), Err(IfaceError::DriverDetached));
    assert!(PipeDriver::pair(0).is_err());
    assert!(PipeDriver::pair(5_000).is_err());
}

#[test]
fn hotplug_tracker_reports_attach_detach_and_failure() {
    let mut tracker = HotplugTracker::new();
    assert_eq!(tracker.interface_count(), 0);
    let first = tracker.attach(InterfaceKind::RNode, 100).unwrap();
    assert_eq!(first, DriverId::new(1));
    let second = tracker.attach(InterfaceKind::Ble, 110).unwrap();
    assert_eq!(second, DriverId::new(2));
    assert_eq!(tracker.interface_count(), 2);
    assert_eq!(tracker.status(first), Some(DriverStatus::Attached));
    tracker.detach(first, 200).unwrap();
    assert_eq!(tracker.status(first), Some(DriverStatus::Detached));
    tracker.report_failure(second, "radio lost", 210).unwrap();
    assert_eq!(
        tracker.status(second),
        Some(DriverStatus::Failed("radio lost"))
    );
    let events = tracker.poll_events();
    assert_eq!(events.len(), 4);
    assert_eq!(events[0].id, first);
    assert_eq!(events[0].kind, InterfaceKind::RNode);
    assert_eq!(events[0].event, HotplugEventKind::Attached);
    assert_eq!(events[0].at_ms, 100);
    assert_eq!(events[1].event, HotplugEventKind::Attached);
    assert_eq!(events[2].event, HotplugEventKind::Detached);
    assert_eq!(events[3].event, HotplugEventKind::Failed("radio lost"));
    assert_eq!(events[3].at_ms, 210);
    assert_eq!(
        tracker.poll_events(),
        Vec::<net_air_iface::HotplugEvent>::new()
    );
    assert!(matches!(
        tracker.detach(DriverId::new(999), 300),
        Err(IfaceError::Hotplug(_))
    ));
    assert!(matches!(
        tracker.report_failure(DriverId::new(999), "x", 300),
        Err(IfaceError::Hotplug(_))
    ));
}

#[test]
#[ignore = "hardware-dependent: requires real RNode/serial/BLE hardware and the hardware feature"]
fn hardware_driver_probe_is_ignored_without_hardware() {
    // This test is intentionally ignored unless hardware is present. It
    // documents the hardware-in-the-loop boundary for the interface crate.
    let probe = RNodeDriver::new(64, false);
    assert!(probe.is_ok());
}

#[test]
fn rnode_golden_command_tags_and_config_sequence() {
    use net_air_iface::{RNODE_DETECT_MAGIC, RNodeDetectInfo, RNodeRadioConfig};

    assert_eq!(RNodeCommand::Data.to_u8(), 0x00);
    assert_eq!(RNodeCommand::Frequency.to_u8(), 0x01);
    assert_eq!(RNodeCommand::Bandwidth.to_u8(), 0x02);
    assert_eq!(RNodeCommand::TxPower.to_u8(), 0x03);
    assert_eq!(RNodeCommand::SpreadingFactor.to_u8(), 0x04);
    assert_eq!(RNodeCommand::CodingRate.to_u8(), 0x05);
    assert_eq!(RNodeCommand::RadioState.to_u8(), 0x06);
    assert_eq!(RNodeCommand::Detect.to_u8(), 0x08);
    assert_eq!(RNodeCommand::Error.to_u8(), 0x40);

    let framer = RNodeFramer::new(64).unwrap();
    let detect = framer.encode_detect().unwrap();
    let (command, payload) = framer.decode(&detect).unwrap();
    assert_eq!(command, RNodeCommand::Detect);
    assert_eq!(payload, RNODE_DETECT_MAGIC.to_vec());
    let mut response = RNODE_DETECT_MAGIC.to_vec();
    response.extend_from_slice(&[1, 2, 3]);
    assert_eq!(
        RNodeFramer::decode_detect(&response).unwrap(),
        RNodeDetectInfo {
            version: vec![1, 2, 3]
        }
    );
    assert!(RNodeFramer::decode_detect(&[0x00]).is_err());

    let config = RNodeRadioConfig {
        frequency_hz: 915_000_000,
        bandwidth_hz: 125_000,
        tx_power_dbm: 14,
        spreading_factor: 9,
        coding_rate: 5,
    };
    let config_frames = framer.encode_radio_config(&config).unwrap();
    assert_eq!(config_frames.len(), 7);
    let (first, first_payload) = framer.decode(&config_frames[0]).unwrap();
    assert_eq!(first, RNodeCommand::Frequency);
    assert_eq!(first_payload, 915_000_000_u32.to_be_bytes().to_vec());
    let (second, second_payload) = framer.decode(&config_frames[1]).unwrap();
    assert_eq!(second, RNodeCommand::Bandwidth);
    assert_eq!(second_payload, 125_000_u32.to_be_bytes().to_vec());
    let (third, third_payload) = framer.decode(&config_frames[2]).unwrap();
    assert_eq!(third, RNodeCommand::TxPower);
    assert_eq!(third_payload, vec![14_u8]);
    assert!(
        framer
            .encode_radio_config(&RNodeRadioConfig {
                spreading_factor: 4,
                ..config
            })
            .is_err()
    );
}
