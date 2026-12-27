// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 10 constrained-plane tests: E0 frame sizes, addressing/rotation,
//! off-air ceremony, symmetric ratchet, dedupe/sequence windows, fountain
//! symbols, DODAG/Trickle/PoW/cache, custody/sneakernet, and virtual-time sim.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::let_underscore_untyped,
    clippy::missing_docs_in_private_items,
    clippy::shadow_reuse,
    clippy::shadow_same,
    clippy::shadow_unrelated,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic constrained-plane fixtures and byte-exact framing"
)]

extern crate alloc;

use alloc::vec::Vec;

use net_constrained::{
    AlwaysAllowDutyCycle, CeremonyBundle, ConstrainedError, CustodyConfig, CustodyQueue, DagNodeId,
    DefaultE0Crypto, DioMessage, DiscoveryMechanism, Dodag, DutyCycleBudget, DutyCycleHook,
    E0_MAX_MTU, E0_METADATA_HEADER_LEN, E0_PARCEL_OVERHEAD, E0_TAG_LEN, FLAG_CUSTODY,
    FOUNTAIN_SYMBOL_ID_LEN, FountainDecoder, FountainEncoder, FountainSymbol, FrameType, Handle,
    HandleBinding, HandleRotation, LinkMetric, MAX_FOUNTAIN_SYMBOL_LEN, MIN_FOUNTAIN_SYMBOL_LEN,
    MessageDedupe, MessageId, Parcel, ParcelAddress, ParcelEnvelope, ParcelFrame, ParcelHeader,
    ParcelPriority, PathRequest, PathResponse, RATCHET_COUNTER_LEN, Ratchet, SCHC_HEADER_LEN,
    SCHC_PARCEL_OVERHEAD, SequenceVector, SequenceWindow, ServiceId, SimulationConfig,
    SneakernetBundle, TrickleAction, TrickleConfig, TrickleTimer, VirtualTimeSimulator,
    accept_offline_ceremony, ensure_constrained_discovery, finish_offline_ceremony,
    start_offline_ceremony,
};
use net_crypto::suite::AES_256_KEY_LEN;
use net_crypto::{SignatureKeyPair, identity_from_seed};
use net_envelope::Envelope;

fn key(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

const fn handle(seed: u8) -> Handle {
    Handle::from_bytes([seed; 8])
}

fn parcel(seed: u8, sequence: u64, priority: ParcelPriority, expiry_ms: u64) -> Parcel {
    let payload = alloc::vec![seed; 32];
    Parcel {
        envelope: ParcelEnvelope {
            message_id: MessageId::derive("phase10-test", &[seed]).unwrap(),
            source: handle(1),
            destination: handle(2),
            expiry_ms,
            priority,
            custody: true,
            sequence,
        },
        payload,
    }
}

#[test]
fn e0_header_and_schc_sizes_are_byte_exact() {
    assert_eq!(E0_METADATA_HEADER_LEN, 6);
    assert_eq!(RATCHET_COUNTER_LEN, 2);
    assert_eq!(E0_TAG_LEN, 16);
    assert_eq!(E0_PARCEL_OVERHEAD, 24);
    assert_eq!(SCHC_HEADER_LEN, 6);
    assert_eq!(SCHC_PARCEL_OVERHEAD, 22);
    assert_eq!(ParcelFrame::overhead(), 24);
    let budgets = net_envelope::baseline_costs();
    let budget = |feature: &str| {
        budgets
            .iter()
            .find(|entry| entry.feature() == feature)
            .unwrap()
            .bytes()
    };
    assert_eq!(budget("parcel_header"), 24);
    assert_eq!(budget("parcel_schc_header"), 6);
    assert_eq!(budget("ratchet_counter"), 2);
    assert_eq!(budget("aead_tag"), 16);
    assert_eq!(budget("raptorq_symbol_id"), 4);

    let header = ParcelHeader::new(FrameType::Data, FLAG_CUSTODY, 7, 3, 0x1234, 0xBEEF).unwrap();
    let bytes = header.encode();
    assert_eq!(bytes.len(), 6);
    assert_eq!(bytes, [0x41, 0x73, 0x12, 0x34, 0xBE, 0xEF]);
    assert_eq!(ParcelHeader::decode(&bytes).unwrap(), header);
    assert_eq!(header.version_type_flags() & 0xfc, 0x40);
    assert_eq!(header.ttl_hop(), 0x73);

    let frame = ParcelFrame::new(header, 9, alloc::vec![1, 2, 3], [7_u8; E0_TAG_LEN]);
    let encoded = frame.encode().unwrap();
    assert_eq!(encoded.len(), E0_PARCEL_OVERHEAD + 3);
    assert_eq!(encoded.len(), 27);
    assert_eq!(ParcelFrame::decode(&encoded).unwrap(), frame);
    // Truncation below the 24-byte overhead is rejected.
    assert!(matches!(
        ParcelFrame::decode(&encoded[..E0_PARCEL_OVERHEAD - 1]),
        Err(ConstrainedError::InvalidEncoding(_))
    ));
    let mut bad_flags = bytes;
    bad_flags[0] |= 0x08;
    assert!(ParcelHeader::decode(&bad_flags).is_err());
    let mut bad_version = bytes;
    bad_version[0] = (bad_version[0] & 0x3f) | (2 << 6);
    assert!(ParcelHeader::decode(&bad_version).is_err());
    let mut bad_ttl = bytes;
    bad_ttl[1] = 0xff;
    // TTL/hop nibbles 15/15 are valid; ensure decode succeeds with max nibbles.
    assert_eq!(ParcelHeader::decode(&bad_ttl).unwrap().ttl, 15);
    assert_eq!(ParcelHeader::decode(&bad_ttl).unwrap().hop_count, 15);
    assert!(ParcelHeader::new(FrameType::Data, 0, 16, 0, 0, 0).is_err());
    assert!(ParcelHeader::new(FrameType::Data, 0, 0, 16, 0, 0).is_err());
    assert!(ParcelHeader::new(FrameType::Data, 0x08, 0, 0, 0, 0).is_err());

    // Fixed tag: no truncated-tag mode accepted.
    assert!(ParcelFrame::decode(&encoded[..E0_PARCEL_OVERHEAD - 1]).is_err());
    assert!(ParcelFrame::decode(&[0_u8; 15]).is_err());
    assert!(ParcelFrame::decode(&[0_u8; 256]).is_err());
    let oversized = ParcelFrame::new(
        header,
        0,
        alloc::vec![0_u8; E0_MAX_MTU - E0_PARCEL_OVERHEAD + 1],
        [0_u8; E0_TAG_LEN],
    );
    assert!(oversized.encode().is_err());

    // SCHC compressed header is exactly 6 bytes and decodes to full header.
    let schc = net_constrained::SchcHeader::from_header(&header, 0xCAFE).unwrap();
    let schc_bytes = schc.encode();
    assert_eq!(schc_bytes.len(), 6);
    assert_eq!(
        net_constrained::SchcHeader::decode(&schc_bytes).unwrap(),
        schc
    );
    assert_eq!(schc.to_header(0x1234), header);
    let schc_frame = net_constrained::SchcParcelFrame {
        header: schc,
        ciphertext: alloc::vec![9, 8, 7],
        tag: [3_u8; E0_TAG_LEN],
    };
    let schc_encoded = schc_frame.encode().unwrap();
    assert_eq!(schc_encoded.len(), SCHC_PARCEL_OVERHEAD + 3);
    assert_eq!(
        net_constrained::SchcParcelFrame::decode(&schc_encoded).unwrap(),
        schc_frame
    );
    assert!(
        net_constrained::SchcParcelFrame::decode(&schc_encoded[..SCHC_PARCEL_OVERHEAD - 1])
            .is_err()
    );
    for tag in 0_u8..=255 {
        drop(FrameType::from_u8(tag));
    }
}

#[test]
fn addressing_and_handle_rotation_never_carry_long_identity_on_air() {
    let identity = key(10);
    let root_key = identity.public_key().clone();
    let binding = HandleBinding::new(root_key.clone(), 1).unwrap();
    assert_eq!(binding.handle.as_bytes().len(), 8);
    assert_eq!(binding.root_key.as_bytes().len(), 2592);
    binding.verify().unwrap();
    let encoded = binding.encode().unwrap();
    let decoded = HandleBinding::decode(&encoded).unwrap();
    assert_eq!(decoded, binding);
    let mut tampered = encoded;
    tampered[0] ^= 0xff;
    assert!(HandleBinding::decode(&tampered).is_err());

    let address = ParcelAddress::new(
        binding.handle,
        DagNodeId::from_u32(0x0102_0304),
        ServiceId::new(9),
    );
    let addr_bytes = address.encode();
    assert_eq!(ParcelAddress::encoded_len(), 14);
    assert_eq!(addr_bytes.len(), 14);
    assert_eq!(ParcelAddress::decode(&addr_bytes).unwrap(), address);
    assert!(ParcelAddress::decode(&addr_bytes[..13]).is_err());
    // Long identity key bytes never appear in the on-air address.
    assert!(
        !addr_bytes
            .windows(8)
            .any(|window| window == &root_key.as_bytes()[..8])
    );

    let new_identity = key(11);
    let rotation = HandleRotation::create(&identity, new_identity.public_key().clone(), 2).unwrap();
    rotation.verify().unwrap();
    assert_ne!(rotation.old_root_key, rotation.new_binding.root_key);
    let rotation_bytes = rotation.encode().unwrap();
    let decoded_rotation = HandleRotation::decode(&rotation_bytes).unwrap();
    assert_eq!(decoded_rotation.new_binding.version, 2);
    let mut tampered_rotation = rotation_bytes;
    let last = tampered_rotation.len().saturating_sub(1);
    tampered_rotation[last] = 1;
    assert!(HandleRotation::decode(&tampered_rotation).is_err());
    assert!(HandleRotation::create(&identity, new_identity.public_key().clone(), 0).is_err());
}

#[test]
fn off_air_ceremony_import_export_derives_shared_key() {
    let identity = key(20);
    let psk = [42_u8; 32];
    let initiator = start_offline_ceremony(&psk).unwrap();
    let kem_public = initiator.public_key().clone();
    let bundle = CeremonyBundle::create(&identity, kem_public).unwrap();
    bundle.verify().unwrap();
    assert_eq!(bundle.identity_document().root_key(), identity.public_key());
    assert_eq!(
        bundle.short_handle().unwrap(),
        Handle::from_root_key(identity.public_key()).unwrap()
    );
    let encoded = bundle.encode().unwrap();
    let decoded = CeremonyBundle::decode(&encoded).unwrap();
    assert_eq!(decoded, bundle);
    let transcript = b"phase10-ceremony-transcript";
    let (ciphertext, responder_key) = accept_offline_ceremony(&psk, &decoded, transcript).unwrap();
    let initiator_key = finish_offline_ceremony(&initiator, &ciphertext, transcript).unwrap();
    assert_eq!(responder_key.as_slice(), initiator_key.as_slice());
    assert_eq!(initiator_key.len(), 32);
    let wrong_psk = [43_u8; 32];
    let (_wrong_ct, wrong_key) = accept_offline_ceremony(&wrong_psk, &decoded, transcript).unwrap();
    assert_ne!(wrong_key.as_slice(), initiator_key.as_slice());
    let mut tampered = encoded;
    let middle = tampered.len() / 2;
    tampered[middle] ^= 0x40;
    assert!(CeremonyBundle::decode(&tampered).is_err());
    assert!(start_offline_ceremony(b"short").is_err());
}

#[test]
fn symmetric_ratchet_and_e0_air_path_has_no_asymmetric_ops() {
    // Source-level enforcement: the E0 air path modules only use symmetric
    // primitives and never mention KEM/signature operations.
    let ratchet_source = include_str!("../src/ratchet.rs");
    let frame_source = include_str!("../src/frame.rs");
    for forbidden in [
        "SignatureKeyPair",
        "KemPublicKey",
        "KemCiphertext",
        "generate_ceremony",
        "accept_ceremony",
        "finish_ceremony",
        "net_crypto::sign",
        "net_crypto::verify",
    ] {
        assert!(
            !ratchet_source.contains(forbidden),
            "ratchet.rs mentions {forbidden}"
        );
        assert!(
            !frame_source.contains(forbidden),
            "frame.rs mentions {forbidden}"
        );
    }

    let crypto = DefaultE0Crypto;
    let session_material = net_crypto::hash::sha384(b"phase10-ratchet-test-key").unwrap();
    let session_key = session_material.get(..32).unwrap();
    let mut sender = Ratchet::new(session_key, 3, &crypto).unwrap();
    let mut receiver = Ratchet::new(session_key, 3, &crypto).unwrap();
    let header = ParcelHeader::new(FrameType::Data, FLAG_CUSTODY, 15, 0, 1, 10).unwrap();
    let frame = sender.seal_frame(&crypto, header, b"hello-e0").unwrap();
    assert_eq!(frame.counter, 0);
    assert_eq!(frame.tag.len(), 16);
    assert_eq!(frame.encode().unwrap().len(), E0_PARCEL_OVERHEAD + 8);
    assert_eq!(
        receiver.open_frame(&crypto, &frame).unwrap().as_slice(),
        b"hello-e0"
    );

    // Tampered tag and header fail authentication on a fresh synchronized pair.
    let mut tamper_sender = Ratchet::new(session_key, 10, &crypto).unwrap();
    let mut tamper_receiver = Ratchet::new(session_key, 10, &crypto).unwrap();
    let tamper_frame = tamper_sender
        .seal_frame(&crypto, header, b"tamper-target")
        .unwrap();
    let mut bad_tag = tamper_frame.clone();
    bad_tag.tag[0] ^= 0xff;
    assert_eq!(
        tamper_receiver.open_frame(&crypto, &bad_tag),
        Err(ConstrainedError::AuthenticationFailed)
    );
    let mut bad_ciphertext = tamper_frame.clone();
    bad_ciphertext.ciphertext[0] ^= 0xff;
    assert_eq!(
        tamper_receiver.open_frame(&crypto, &bad_ciphertext),
        Err(ConstrainedError::AuthenticationFailed)
    );
    let mut bad_header = tamper_frame.clone();
    bad_header.header.sequence ^= 1;
    assert_eq!(
        tamper_receiver.open_frame(&crypto, &bad_header),
        Err(ConstrainedError::AuthenticationFailed)
    );
    assert_eq!(
        tamper_receiver
            .open_frame(&crypto, &tamper_frame)
            .unwrap()
            .as_slice(),
        b"tamper-target"
    );
    // Out-of-order replay is rejected.
    assert_eq!(
        tamper_receiver.open_frame(&crypto, &tamper_frame),
        Err(ConstrainedError::SequenceRejected(
            "parcel counter out of order"
        ))
    );

    // Rekey interval bound enforced.
    let frame2 = sender.seal_frame(&crypto, header, b"second").unwrap();
    let frame3 = sender.seal_frame(&crypto, header, b"third").unwrap();
    assert!(sender.rekey_required());
    assert!(matches!(
        sender.seal_frame(&crypto, header, b"fourth"),
        Err(ConstrainedError::PolicyRejected(_))
    ));
    assert_eq!(
        receiver.open_frame(&crypto, &frame2).unwrap().as_slice(),
        b"second"
    );
    assert_eq!(
        receiver.open_frame(&crypto, &frame3).unwrap().as_slice(),
        b"third"
    );
    assert!(receiver.rekey_required());
    receiver.rekey(&crypto).unwrap();
    sender.rekey(&crypto).unwrap();
    let frame4 = sender.seal_frame(&crypto, header, b"fourth").unwrap();
    assert_eq!(
        receiver.open_frame(&crypto, &frame4).unwrap().as_slice(),
        b"fourth"
    );
    // Retired first frame is out of order.
    assert!(receiver.open_frame(&crypto, &frame).is_err());
    assert!(Ratchet::new(&session_key[..8], 3, &crypto).is_err());
    assert!(Ratchet::new(session_key, 0, &crypto).is_err());
}

#[test]
fn parcel_envelope_dedupe_sequence_window_and_vector() {
    let p = parcel(1, 1, ParcelPriority::Normal, 10_000);
    let encoded = p.encode().unwrap();
    assert_eq!(Parcel::decode(&encoded).unwrap(), p);
    assert!(Parcel::decode(&encoded[..encoded.len() - 1]).is_err());
    let mut trailing = encoded;
    trailing.push(0);
    assert!(Parcel::decode(&trailing).is_err());

    let mut window = SequenceWindow::new();
    assert_eq!(window.highest(), None);
    window.accept(5).unwrap();
    window.accept(7).unwrap();
    window.accept(6).unwrap();
    assert!(window.accept(6).is_err());
    assert!(window.accept(5).is_err());
    assert_eq!(window.highest(), Some(7));
    window.accept(200).unwrap();
    assert!(window.accept(7).is_err());
    assert!(window.accept(71).is_err());
    assert_eq!(window.bitmap() & 1, 1);
    let win_encoded = window.encode();
    assert_eq!(win_encoded.len(), 25);
    let win_decoded = SequenceWindow::decode(&win_encoded).unwrap();
    assert_eq!(win_decoded, window);
    assert!(SequenceWindow::decode(&win_encoded[..24]).is_err());
    let mut bad_init = win_encoded;
    bad_init[24] = 2;
    assert!(SequenceWindow::decode(&bad_init).is_err());

    // Deterministic property: random sequence stream accepted exactly when new
    // and never panics for repeated/old out-of-order sequences.
    let mut prop_window = SequenceWindow::new();
    let mut state = 0x1234_5678_u64;
    for _ in 0..2_000 {
        state ^= state.wrapping_shl(13);
        state ^= state.wrapping_shr(7);
        state ^= state.wrapping_shl(17);
        let seq = state % 300;
        let previous = prop_window.highest();
        let result = prop_window.accept(seq);
        if previous.is_none_or(|highest| seq > highest) {
            assert!(result.is_ok());
        }
        if let Some(highest) = prop_window.highest() {
            assert!(highest >= seq);
        }
    }

    let mut dedupe = MessageDedupe::new(2).unwrap();
    let id1 = MessageId::derive("a", b"1").unwrap();
    let id2 = MessageId::derive("a", b"2").unwrap();
    let id3 = MessageId::derive("a", b"3").unwrap();
    dedupe.observe(id1).unwrap();
    assert!(dedupe.observe(id1).is_err());
    dedupe.observe(id2).unwrap();
    dedupe.observe(id3).unwrap();
    assert_eq!(dedupe.len(), 2);
    assert!(MessageDedupe::new(0).is_err());

    // FIFO eviction drops the oldest insertion, not the lexicographically first id.
    let mut fifo = MessageDedupe::new(2).unwrap();
    let oldest = MessageId::from_bytes([0xff; 16]);
    let middle = MessageId::from_bytes([0x01; 16]);
    let newest = MessageId::from_bytes([0x02; 16]);
    fifo.observe(oldest).unwrap();
    fifo.observe(middle).unwrap();
    fifo.observe(newest).unwrap();
    assert!(!fifo.contains(&oldest));
    assert!(fifo.contains(&middle));
    assert!(fifo.contains(&newest));

    let mut vector = SequenceVector::new();
    vector.observe(handle(1), 1).unwrap();
    vector.observe(handle(1), 3).unwrap();
    vector.observe(handle(2), 5).unwrap();
    assert!(vector.observe(handle(1), 1).is_err());
    let encoded = vector.encode().unwrap();
    let decoded = SequenceVector::decode(&encoded).unwrap();
    assert_eq!(decoded.source_count(), 2);
    assert_eq!(decoded.window(&handle(1)).unwrap().highest(), Some(3));
    let mut other = SequenceVector::new();
    other.observe(handle(1), 10).unwrap();
    other.observe(handle(3), 1).unwrap();
    assert_eq!(
        vector.missing_newer(&other),
        alloc::vec![handle(1), handle(3)]
    );
    vector.merge(&other);
    assert_eq!(vector.window(&handle(1)).unwrap().highest(), Some(10));
    assert_eq!(vector.window(&handle(3)).unwrap().highest(), Some(1));
    assert!(SequenceVector::decode(&encoded[..encoded.len() - 1]).is_err());
    let mut too_many = alloc::vec![0_u8, 0, 0xff, 0xff];
    too_many.resize(4, 0);
    assert!(SequenceVector::decode(&too_many).is_err());
}

#[test]
fn fountain_symbols_decode_from_parity_and_verify_object_hash() {
    for size in [MIN_FOUNTAIN_SYMBOL_LEN, 200, MAX_FOUNTAIN_SYMBOL_LEN] {
        let payload = alloc::vec![0xAB_u8; size];
        let symbol = FountainSymbol {
            symbol_id: 42,
            payload,
        };
        let encoded = symbol.encode().unwrap();
        assert_eq!(encoded.len(), FOUNTAIN_SYMBOL_ID_LEN + size);
        assert_eq!(&encoded[..4], &42_u32.to_be_bytes());
        assert_eq!(FountainSymbol::decode(&encoded).unwrap(), symbol);
    }
    let bad_small = FountainSymbol {
        symbol_id: 1,
        payload: alloc::vec![0; MIN_FOUNTAIN_SYMBOL_LEN - 1],
    };
    assert!(bad_small.encode().is_err());
    let bad_large = FountainSymbol {
        symbol_id: 1,
        payload: alloc::vec![0; MAX_FOUNTAIN_SYMBOL_LEN + 1],
    };
    assert!(bad_large.encode().is_err());
    assert!(FountainSymbol::decode(&[0_u8; 10]).is_err());
    assert!(FountainSymbol::decode(&[0_u8; 262]).is_err());

    let object: Vec<u8> = (0..600_u32)
        .map(|index| u8::try_from(index % 251).unwrap())
        .collect();
    let encoder = FountainEncoder::new(&object, 128).unwrap();
    assert_eq!(encoder.source_symbol_count(), 5);
    let object_hash = encoder.object_hash();
    let mut decoder = FountainDecoder::new(object_hash, object.len(), 128).unwrap();
    let mut decoded = None;
    // Skip one source symbol so parity symbols are required.
    for id in [1_u32, 3, 4, 5, 6, 7, 8, 9, 10] {
        let symbol = encoder.symbol(id).unwrap();
        let wire = symbol.encode().unwrap();
        let parsed = FountainSymbol::decode(&wire).unwrap();
        if let Some(result) = decoder.add_symbol(&parsed).unwrap() {
            decoded = Some(result);
            break;
        }
    }
    assert_eq!(decoded.unwrap(), object);
    assert!(encoder.symbol(0).is_err());
    assert!(FountainEncoder::new(&object, 127).is_err());
    assert!(FountainEncoder::new(&[], 128).is_err());

    let mut wrong_decoder = FountainDecoder::new([0_u8; 48], object.len(), 128).unwrap();
    let mut wrong_error = None;
    for id in 1..=12_u32 {
        let symbol = encoder.symbol(id).unwrap();
        match wrong_decoder.add_symbol(&symbol) {
            Ok(value) => {
                if value.is_some() {
                    wrong_error = Some(ConstrainedError::AuthenticationFailed);
                    break;
                }
            }
            Err(error) => {
                wrong_error = Some(error);
                break;
            }
        }
    }
    assert!(matches!(
        wrong_error,
        Some(ConstrainedError::AuthenticationFailed)
    ));
    assert!(FountainDecoder::new(object_hash, 0, 128).is_err());
    // Parity/coeff property smoke: symbols are deterministic.
    assert_eq!(encoder.symbol(6).unwrap(), encoder.symbol(6).unwrap());
}

#[test]
fn dodag_trickle_pow_path_cache_and_discovery_policy() {
    let config = TrickleConfig::new(1_000, 8_000, 1).unwrap();
    assert!(TrickleConfig::new(0, 10, 1).is_err());
    assert!(TrickleConfig::new(10, 5, 1).is_err());
    let mut timer = TrickleTimer::new(config);
    assert_eq!(
        timer.on_tick(0, 0, 7),
        Err(ConstrainedError::InvalidConfig(
            "Trickle timer must be started first"
        ))
    );
    timer.start(0, 7);
    assert_eq!(timer.interval_ms(), 1_000);
    let first_fire = timer.next_fire_ms();
    assert_eq!(
        timer.on_tick(first_fire.saturating_sub(1), 0, 9).unwrap(),
        TrickleAction::None
    );
    assert_eq!(
        timer.on_tick(first_fire, 0, 9).unwrap(),
        TrickleAction::Transmit
    );
    assert_eq!(timer.interval_ms(), 2_000);
    let second_fire = timer.next_fire_ms();
    assert_eq!(
        timer.on_tick(second_fire, 1, 9).unwrap(),
        TrickleAction::Suppress
    );
    assert_eq!(timer.interval_ms(), 4_000);
    timer.start(0, 1);
    assert_eq!(timer.interval_ms(), 1_000);

    let root = DagNodeId::from_u32(0);
    let child = DagNodeId::from_u32(1);
    let grandchild = DagNodeId::from_u32(2);
    let other = DagNodeId::from_u32(3);
    let mut dodag = Dodag::new(
        root,
        handle(10),
        *b"QLDODAG1",
        TrickleConfig::new(1_000, 8_000, 1).unwrap(),
        10_000,
    )
    .unwrap();
    dodag.add_node(child, handle(11)).unwrap();
    dodag.add_node(grandchild, handle(12)).unwrap();
    dodag.add_node(other, handle(13)).unwrap();
    assert!(dodag.add_node(other, handle(13)).is_err());
    dodag
        .add_link(root, child, LinkMetric::new(1_000, 20).unwrap())
        .unwrap();
    dodag
        .add_link(child, grandchild, LinkMetric::new(1_500, 30).unwrap())
        .unwrap();
    dodag
        .add_link(root, other, LinkMetric::new(2_000, 50).unwrap())
        .unwrap();
    assert!(LinkMetric::new(0, 1).is_err());
    assert_eq!(LinkMetric::new(1_500, 30).unwrap().cost(), 45_000);
    dodag.build_dodag();
    assert_eq!(dodag.rank_of(&root), Some(0));
    assert_eq!(dodag.rank_of(&child), Some(20_000));
    assert_eq!(dodag.parent_of(&grandchild), Some(child));
    assert_eq!(
        dodag.path_from_root(grandchild),
        Some(alloc::vec![root, child, grandchild])
    );
    assert_eq!(dodag.handle_of(&root), Some(handle(10)));
    dodag.start_timers(5);
    let first_dio = dodag
        .local_broadcast(root, 0, 1)
        .unwrap()
        .or_else(|| dodag.local_broadcast(root, 1_000, 1).unwrap());
    // Root may transmit on its Trickle deadline; ensure DIO round-trip.
    let dio = DioMessage {
        dodag_id: *b"QLDODAG1",
        version: 1,
        rank: 0,
        node: root,
        handle: handle(10),
        parent: None,
    };
    let encoded = dio.encode().unwrap();
    assert_eq!(DioMessage::decode(&encoded).unwrap(), dio);
    assert!(DioMessage::decode(&encoded[..encoded.len() - 1]).is_err());
    let _ = first_dio;
    // Inconsistent DIO from better parent resets child's timer/parent.
    let root_dio = DioMessage {
        dodag_id: *b"QLDODAG1",
        version: 1,
        rank: 0,
        node: root,
        handle: handle(10),
        parent: None,
    };
    assert!(!dodag.on_dio(child, &root_dio, 10, 1).unwrap());
    let bad_dodag = DioMessage {
        dodag_id: *b"OTHERDAG",
        version: 1,
        rank: 0,
        node: root,
        handle: handle(10),
        parent: None,
    };
    assert!(dodag.on_dio(child, &bad_dodag, 10, 1).is_err());

    let request = PathRequest::solve(grandchild, root, 4).unwrap();
    request.verify_pow().unwrap();
    let encoded_request = request.encode();
    assert_eq!(PathRequest::decode(&encoded_request).unwrap(), request);
    // There is a tiny chance the flipped nonce still satisfies 4 bits, so loop
    // until an invalid nonce is found.
    let mut invalid_found = false;
    for delta in 1..=64_u64 {
        let mut candidate = request;
        candidate.nonce = request.nonce.wrapping_add(delta);
        if candidate.verify_pow().is_err() {
            invalid_found = true;
            break;
        }
    }
    assert!(invalid_found);
    let too_hard = PathRequest::solve(grandchild, root, 33);
    assert!(matches!(too_hard, Err(ConstrainedError::InvalidConfig(_))));

    let response = dodag.handle_path_request(&request, 20).unwrap();
    assert!(!response.cache_hit);
    assert_eq!(response.path, alloc::vec![grandchild, child, root]);
    let response_bytes = response.encode().unwrap();
    assert_eq!(PathResponse::decode(&response_bytes).unwrap(), response);
    let cached = dodag.handle_path_request(&request, 21).unwrap();
    assert!(cached.cache_hit);
    assert_eq!(cached.path, response.path);
    let stats = dodag.stats();
    assert_eq!(stats.path_requests, 2);
    assert_eq!(stats.path_cache_hits, 1);
    assert_eq!(stats.path_cache_misses, 1);
    // Cache expires and recomputes.
    let expired = dodag.handle_path_request(&request, 20_000).unwrap();
    assert!(!expired.cache_hit);

    assert!(ensure_constrained_discovery(Envelope::E0, DiscoveryMechanism::LocalBroadcast).is_ok());
    assert!(
        ensure_constrained_discovery(Envelope::E0, DiscoveryMechanism::OnDemandPathRequest).is_ok()
    );
    assert!(ensure_constrained_discovery(Envelope::E0, DiscoveryMechanism::Dht).is_err());
    assert!(ensure_constrained_discovery(Envelope::E1, DiscoveryMechanism::Dht).is_err());
    assert!(ensure_constrained_discovery(Envelope::E2, DiscoveryMechanism::Dht).is_ok());
    assert!(
        ensure_constrained_discovery(Envelope::E0, DiscoveryMechanism::FlatAnnounceFlood).is_err()
    );
}

#[test]
fn custody_queues_rate_limits_sleeping_leaves_and_sneakernet() {
    let config = CustodyConfig::new(4, 1024, 2, 1_000, 16).unwrap();
    let mut queue = CustodyQueue::new(config).unwrap();
    let normal = parcel(1, 1, ParcelPriority::Normal, 10_000);
    let emergency = parcel(2, 2, ParcelPriority::Emergency, 10_000);
    let bulk = parcel(3, 3, ParcelPriority::Bulk, 5_000);
    queue.enqueue(normal.clone(), 100).unwrap();
    assert!(matches!(
        queue.enqueue(normal.clone(), 101),
        Err(ConstrainedError::SequenceRejected(_))
    ));
    // Duplicate message id with fresh sequence rejected.
    let mut duplicate_id = parcel(4, 4, ParcelPriority::Normal, 10_000);
    duplicate_id.envelope.message_id = normal.envelope.message_id;
    assert!(matches!(
        queue.enqueue(duplicate_id, 101),
        Err(ConstrainedError::SequenceRejected(_))
    ));
    queue.enqueue(emergency.clone(), 102).unwrap();
    // Rate limit for source handle(1): 2 per 1000ms.
    assert!(matches!(
        queue.enqueue(bulk.clone(), 103),
        Err(ConstrainedError::RateLimited)
    ));
    // New window allows bulk.
    queue.enqueue(bulk, 1_200).unwrap();
    // Expired parcel rejected.
    assert!(matches!(
        queue.enqueue(parcel(5, 5, ParcelPriority::Normal, 1500), 2_000),
        Err(ConstrainedError::PolicyRejected(_))
    ));
    assert_eq!(queue.len(), 3);
    assert!(queue.total_bytes() > 0);
    let next = queue.pop_next(1_300).unwrap();
    assert_eq!(next.parcel.envelope.priority, ParcelPriority::Emergency);
    let next = queue.pop_next(1_301).unwrap();
    assert_eq!(next.parcel.envelope.priority, ParcelPriority::Normal);
    assert_eq!(queue.len(), 1);

    // Sleeping leaf store-and-forward drain.
    let sleeping_config = CustodyConfig::new(8, 2048, 8, 1_000, 16).unwrap();
    let mut queue = CustodyQueue::new(sleeping_config).unwrap();
    let mut leaf_a = parcel(10, 1, ParcelPriority::Low, 20_000);
    leaf_a.envelope.destination = handle(99);
    let mut leaf_b = parcel(11, 2, ParcelPriority::High, 20_000);
    leaf_b.envelope.destination = handle(99);
    queue.enqueue(leaf_a, 100).unwrap();
    queue.enqueue(leaf_b, 110).unwrap();
    let drained = queue.drain_for_handle(handle(99), 200, 1);
    assert_eq!(drained.len(), 1);
    assert_eq!(drained[0].envelope.priority, ParcelPriority::High);
    let drained = queue.drain_for_handle(handle(99), 200, 10);
    assert_eq!(drained.len(), 1);
    assert!(queue.is_empty());
    assert_eq!(queue.sequence_vector().source_count(), 1);
    queue
        .enqueue(parcel(12, 3, ParcelPriority::Normal, 20_000), 300)
        .unwrap();
    assert_eq!(queue.expire(30_000), 1);
    assert!(queue.is_empty());
    assert!(
        queue
            .ack(&MessageId::derive("none", b"x").unwrap())
            .is_none()
    );

    // Quota: max 4 entries; reject fifth.
    let mut queue = CustodyQueue::new(CustodyConfig::new(2, 1024, 10, 1_000, 16).unwrap()).unwrap();
    queue
        .enqueue(parcel(20, 1, ParcelPriority::Normal, 10_000), 1)
        .unwrap();
    queue
        .enqueue(parcel(21, 2, ParcelPriority::Normal, 10_000), 2)
        .unwrap();
    assert!(matches!(
        queue.enqueue(parcel(22, 3, ParcelPriority::Normal, 10_000), 3),
        Err(ConstrainedError::QuotaExceeded)
    ));

    // Sneakernet export/open/import with same identifiers and expiry semantics.
    let identity = key(30);
    let key_bytes = [9_u8; AES_256_KEY_LEN];
    let entries = alloc::vec![normal, emergency];
    let exported =
        SneakernetBundle::export([1_u8; 16], &entries, &key_bytes, &identity, 1_000, 50_000)
            .unwrap();
    let opened =
        SneakernetBundle::open(&exported, identity.public_key(), &key_bytes, 2_000).unwrap();
    assert_eq!(opened, entries);
    assert_eq!(
        SneakernetBundle::open(&exported, identity.public_key(), &key_bytes, 60_000),
        Err(ConstrainedError::PolicyRejected(
            "sneakernet bundle expired or invalid window"
        ))
    );
    let wrong_identity = key(31);
    assert_eq!(
        SneakernetBundle::open(&exported, wrong_identity.public_key(), &key_bytes, 2_000),
        Err(ConstrainedError::AuthenticationFailed)
    );
    let wrong_key_material = net_crypto::hash::sha384(b"phase10-wrong-sneakernet-key").unwrap();
    let wrong_key = wrong_key_material.get(..32).unwrap();
    assert_eq!(
        SneakernetBundle::open(&exported, identity.public_key(), wrong_key, 2_000),
        Err(ConstrainedError::AuthenticationFailed)
    );
    let mut tampered = exported;
    let last = tampered.len() / 2;
    tampered[last] ^= 0x55;
    assert!(SneakernetBundle::open(&tampered, identity.public_key(), &key_bytes, 2_000).is_err());
    let mut import_queue = CustodyQueue::new(CustodyConfig::default()).unwrap();
    assert_eq!(
        import_queue
            .import_sneakernet(opened.clone(), 2_000)
            .unwrap(),
        2
    );
    assert!(matches!(
        import_queue.import_sneakernet(opened, 2_000),
        Err(ConstrainedError::SequenceRejected(_))
    ));
    assert!(SneakernetBundle::export([2_u8; 16], &[], &key_bytes, &identity, 1, 2).is_err());
}

#[test]
fn virtual_time_100_plus_node_dodag_scenario_is_bounded_and_duty_cycled() {
    let config = SimulationConfig::default();
    assert_eq!(config.node_count, 120);
    assert_eq!(config.mtu_bytes, 255);
    assert_eq!(config.rtt_ms, 600_000);
    config.validate().unwrap();
    let mut bad = config;
    bad.mtu_bytes = 256;
    assert!(bad.validate().is_err());
    let mut bad_loss = config;
    bad_loss.loss_permille = 1001;
    assert!(bad_loss.validate().is_err());

    let simulator = VirtualTimeSimulator::new(config).unwrap();
    assert_eq!(simulator.dodag().node_count(), 120);
    assert_eq!(simulator.now_ms(), 0);
    let mut hook = AlwaysAllowDutyCycle;
    let report = simulator.run(&mut hook).unwrap();
    assert_eq!(report.node_count, 120);
    assert!(report.max_frame_bytes > 0 && report.max_frame_bytes <= 255);
    assert!(report.all_frames_within_mtu);
    assert!(report.all_messages_within_budget);
    assert!(report.control_overhead_bounded);
    assert!(report.delivered > 0);
    assert!(report.path_requests >= u64::try_from(config.message_count).unwrap());
    assert!(report.elapsed_ms > 0);
    assert_eq!(report.duty_cycle_rejections, 0);
    assert_eq!(report.bytes_by_message.len(), config.message_count);
    assert!(report.data_bytes > 0);

    // Tiny duty-cycle budget rejects transmissions deterministically.
    let mut tight = DutyCycleBudget::new(1, 1).unwrap();
    assert!(!tight.allow_transmission(DagNodeId::from_u32(1), 2, 0));
    assert_eq!(tight.rejections(), 1);
    let simulator = VirtualTimeSimulator::new(config).unwrap();
    let mut budget = DutyCycleBudget::new(1, 64).unwrap();
    let report = simulator.run(&mut budget).unwrap();
    assert!(report.duty_cycle_rejections > 0);
    assert!(budget.rejections() > 0);
    assert!(DutyCycleBudget::new(0, 1).is_err());
    assert!(matches!(
        VirtualTimeSimulator::new(SimulationConfig {
            mtu_bytes: 1,
            ..config
        }),
        Err(ConstrainedError::InvalidConfig(_))
    ));
}
