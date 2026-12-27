// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 26 DNS wire codec tests: `DoQ` query encoding, response parsing,
//! compression pointers, NXDOMAIN, and malformed input rejection.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic DNS wire fixtures"
)]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use core::net::{Ipv4Addr, Ipv6Addr};

use net_resolver::{DnsRecord, RecordType, decode_response, encode_query, is_supported_type};

fn question_bytes(query: &[u8]) -> Vec<u8> {
    query[12..].to_vec()
}

fn a_response(query: &[u8], address: [u8; 4]) -> Vec<u8> {
    let mut response = Vec::new();
    response.extend_from_slice(&query[0..2]);
    response.extend_from_slice(&0x8180_u16.to_be_bytes());
    response.extend_from_slice(&1_u16.to_be_bytes());
    response.extend_from_slice(&1_u16.to_be_bytes());
    response.extend_from_slice(&0_u16.to_be_bytes());
    response.extend_from_slice(&0_u16.to_be_bytes());
    response.extend_from_slice(&question_bytes(query));
    response.extend_from_slice(&[0xc0, 0x0c]);
    response.extend_from_slice(&1_u16.to_be_bytes());
    response.extend_from_slice(&1_u16.to_be_bytes());
    response.extend_from_slice(&60_u32.to_be_bytes());
    response.extend_from_slice(&4_u16.to_be_bytes());
    response.extend_from_slice(&address);
    response
}

#[test]
fn query_encoding_is_canonical_and_bounded() {
    let query = encode_query(0x1234, "Host.Example.", RecordType::A).unwrap();
    assert_eq!(&query[0..2], &[0x12, 0x34]);
    assert_eq!(&query[2..4], &0x0100_u16.to_be_bytes());
    assert_eq!(&query[4..6], &1_u16.to_be_bytes());
    assert_eq!(&query[12..], b"\x04host\x07example\x00\x00\x01\x00\x01");
    assert!(encode_query(1, "bad..name", RecordType::A).is_err());
    assert!(is_supported_type(1));
    assert!(is_supported_type(16));
    assert!(is_supported_type(28));
    assert!(!is_supported_type(5));
}

#[test]
fn response_decoding_supports_a_aaaa_txt_and_compression() {
    let query = encode_query(0x2222, "host.example", RecordType::A).unwrap();
    let response = a_response(&query, [192, 0, 2, 55]);
    assert_eq!(
        decode_response(0x2222, "HOST.EXAMPLE.", RecordType::A, &response).unwrap(),
        Some(DnsRecord::A(Ipv4Addr::new(192, 0, 2, 55)))
    );
    assert!(decode_response(0x2223, "host.example", RecordType::A, &response).is_err());

    let aaaa_query = encode_query(0x3333, "v6.example", RecordType::Aaaa).unwrap();
    let mut aaaa_response = Vec::new();
    aaaa_response.extend_from_slice(&aaaa_query[0..2]);
    aaaa_response.extend_from_slice(&0x8180_u16.to_be_bytes());
    aaaa_response.extend_from_slice(&1_u16.to_be_bytes());
    aaaa_response.extend_from_slice(&1_u16.to_be_bytes());
    aaaa_response.extend_from_slice(&0_u16.to_be_bytes());
    aaaa_response.extend_from_slice(&0_u16.to_be_bytes());
    aaaa_response.extend_from_slice(&question_bytes(&aaaa_query));
    aaaa_response.extend_from_slice(&[0xc0, 0x0c]);
    aaaa_response.extend_from_slice(&28_u16.to_be_bytes());
    aaaa_response.extend_from_slice(&1_u16.to_be_bytes());
    aaaa_response.extend_from_slice(&0_u32.to_be_bytes());
    aaaa_response.extend_from_slice(&16_u16.to_be_bytes());
    aaaa_response.extend_from_slice(&Ipv6Addr::LOCALHOST.octets());
    assert_eq!(
        decode_response(0x3333, "v6.example", RecordType::Aaaa, &aaaa_response).unwrap(),
        Some(DnsRecord::Aaaa(Ipv6Addr::LOCALHOST))
    );

    let txt_query = encode_query(0x4444, "txt.example", RecordType::Txt).unwrap();
    let mut txt_response = Vec::new();
    txt_response.extend_from_slice(&txt_query[0..2]);
    txt_response.extend_from_slice(&0x8180_u16.to_be_bytes());
    txt_response.extend_from_slice(&1_u16.to_be_bytes());
    txt_response.extend_from_slice(&1_u16.to_be_bytes());
    txt_response.extend_from_slice(&0_u16.to_be_bytes());
    txt_response.extend_from_slice(&0_u16.to_be_bytes());
    txt_response.extend_from_slice(&question_bytes(&txt_query));
    txt_response.extend_from_slice(&[0xc0, 0x0c]);
    txt_response.extend_from_slice(&16_u16.to_be_bytes());
    txt_response.extend_from_slice(&1_u16.to_be_bytes());
    txt_response.extend_from_slice(&0_u32.to_be_bytes());
    let rdata = b"\x03abc\x02de";
    txt_response.extend_from_slice(&u16::try_from(rdata.len()).unwrap().to_be_bytes());
    txt_response.extend_from_slice(rdata);
    assert_eq!(
        decode_response(0x4444, "txt.example", RecordType::Txt, &txt_response).unwrap(),
        Some(DnsRecord::Txt(String::from("abcde")))
    );
}

#[test]
fn response_decoding_handles_nxdomain_and_rejects_malformed_messages() {
    let query = encode_query(0x5555, "missing.example", RecordType::A).unwrap();
    let mut nxdomain = Vec::new();
    nxdomain.extend_from_slice(&query[0..2]);
    nxdomain.extend_from_slice(&0x8183_u16.to_be_bytes());
    nxdomain.extend_from_slice(&1_u16.to_be_bytes());
    nxdomain.extend_from_slice(&0_u16.to_be_bytes());
    nxdomain.extend_from_slice(&0_u16.to_be_bytes());
    nxdomain.extend_from_slice(&0_u16.to_be_bytes());
    nxdomain.extend_from_slice(&question_bytes(&query));
    assert_eq!(
        decode_response(0x5555, "missing.example", RecordType::A, &nxdomain).unwrap(),
        None
    );

    let response = a_response(&query, [192, 0, 2, 1]);
    assert!(
        decode_response(
            0x5555,
            "missing.example",
            RecordType::A,
            &response[..response.len().saturating_sub(1)]
        )
        .is_err()
    );
    assert!(decode_response(0x5555, "missing.example", RecordType::A, &[0; 4]).is_err());

    // Compression pointer pointing to itself must be rejected without looping.
    let mut looped = Vec::new();
    looped.extend_from_slice(&query[0..2]);
    looped.extend_from_slice(&0x8180_u16.to_be_bytes());
    looped.extend_from_slice(&1_u16.to_be_bytes());
    looped.extend_from_slice(&0_u16.to_be_bytes());
    looped.extend_from_slice(&0_u16.to_be_bytes());
    looped.extend_from_slice(&0_u16.to_be_bytes());
    looped.extend_from_slice(&[0xc0, 0x0c, 0, 1, 0, 1]);
    assert!(decode_response(0x5555, "missing.example", RecordType::A, &looped).is_err());

    // Wrong question name/type is rejected even in an otherwise valid response.
    assert!(decode_response(0x5555, "other.example", RecordType::A, &response).is_err());
    assert!(decode_response(0x5555, "missing.example", RecordType::Txt, &response).is_err());
}

#[test]
fn response_decoding_rejects_answer_owner_name_mismatch() {
    let query = encode_query(0x6666, "host.example", RecordType::A).unwrap();
    let mut response = Vec::new();
    response.extend_from_slice(&query[0..2]);
    response.extend_from_slice(&0x8180_u16.to_be_bytes());
    response.extend_from_slice(&1_u16.to_be_bytes());
    response.extend_from_slice(&1_u16.to_be_bytes());
    response.extend_from_slice(&0_u16.to_be_bytes());
    response.extend_from_slice(&0_u16.to_be_bytes());
    response.extend_from_slice(&question_bytes(&query));
    response.extend_from_slice(b"\x05other\x07example\x00");
    response.extend_from_slice(&1_u16.to_be_bytes());
    response.extend_from_slice(&1_u16.to_be_bytes());
    response.extend_from_slice(&60_u32.to_be_bytes());
    response.extend_from_slice(&4_u16.to_be_bytes());
    response.extend_from_slice(&[192, 0, 2, 9]);
    assert!(decode_response(0x6666, "host.example", RecordType::A, &response).is_err());
}
