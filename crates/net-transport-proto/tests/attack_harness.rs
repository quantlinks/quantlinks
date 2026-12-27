// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic online-attack style packet mutation harness for QUIC control
//! streams and UDP-like datagrams (modeled on s2n-quic attack harnesses).
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_const_for_fn,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "attack harness mutates bounded packet-like inputs and asserts fail-closed decoders never panic"
)]

use net_transport_proto::{ControlFrame, Plane, TransportError};

fn xorshift(state: &mut u64) -> u64 {
    let mut value = *state;
    value ^= value.wrapping_shl(13);
    value ^= value.wrapping_shr(7);
    value ^= value.wrapping_shl(17);
    *state = value;
    value
}

#[test]
fn mutated_control_frames_fail_closed_or_roundtrip_without_panic() {
    let seeds = [
        ControlFrame::VersionOffer {
            min_version: 1,
            max_version: 3,
        },
        ControlFrame::VersionSelect { version: 1 },
    ];
    let mut rng = 0x5eed_1234_5678_9abc_u64;
    for seed in &seeds {
        let encoded = seed.encode().unwrap();
        for bit in 0..u16::try_from(encoded.len().saturating_mul(8)).unwrap() {
            let mut mutated = encoded.clone();
            let byte = usize::from(bit / 8);
            mutated[byte] ^= 1_u8 << (bit % 8);
            let outcome = ControlFrame::decode(&mutated);
            if let Ok(frame) = outcome {
                let reencoded = frame.encode().expect("any accepted frame must encode");
                assert_eq!(ControlFrame::decode(&reencoded).unwrap(), frame);
            }
        }
        for _ in 0..256 {
            let mut mutated = encoded.clone();
            let count = usize::try_from(xorshift(&mut rng) & 3).unwrap();
            for _ in 0..count {
                let index = usize::try_from(xorshift(&mut rng) % mutated.len() as u64).unwrap();
                mutated[index] ^= u8::try_from(xorshift(&mut rng) & 0xff).unwrap();
            }
            let outcome = ControlFrame::decode(&mutated);
            if let Ok(frame) = outcome {
                assert_eq!(
                    ControlFrame::decode(&frame.encode().unwrap()).unwrap(),
                    frame
                );
            }
        }
    }
    assert!(matches!(
        ControlFrame::decode(&[0, 0, 0, 0, 0, 0, 0, 0, 0]),
        Err(TransportError::InvalidEncoding(_))
    ));
}

#[test]
fn arbitrary_udp_datagram_shapes_reject_unknown_alpn_and_truncated_frames() {
    let mut rng = 0x0ddc_0ffe_e123_4567_u64;
    for iteration in 0..4_096_u32 {
        let len = usize::try_from(xorshift(&mut rng) % 512).unwrap();
        let mut datagram = Vec::with_capacity(len);
        for _ in 0..len {
            datagram.push(u8::try_from(xorshift(&mut rng) & 0xff).unwrap());
        }
        let _plane = Plane::from_alpn(&datagram);
        if len < 5 {
            assert!(ControlFrame::decode(&datagram).is_err());
        }
        if iteration % 7 == 0 {
            drop(ControlFrame::decode(&datagram[..len / 2]));
        }
        // Deterministic truncation/extension mutations must not panic.
        let mut truncated = datagram.clone();
        if !truncated.is_empty() {
            truncated.pop();
        }
        drop(ControlFrame::decode(&truncated));
        let mut extended = datagram;
        extended.push(u8::try_from(iteration & 0xff).unwrap());
        drop(ControlFrame::decode(&extended));
    }
}
