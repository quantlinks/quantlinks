// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Strict DNS wire query/response codec for live `DoQ` transport.
//!
//! The parser is deterministic, bounds-checked, and free of ambient I/O. It
//! converts canonical names and the record types supported by `net-resolver`
//! (`A`, `AAAA`, `TXT`) to and from RFC 1035 wire encoding, including name
//! compression pointer handling with loop/depth limits.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "DNS parser offsets are bounds-checked against the slice length and message-size caps"
)]

use alloc::string::String;
use alloc::vec::Vec;
use core::net::{Ipv4Addr, Ipv6Addr};
use core::str;

use crate::error::ResolverError;
use crate::zone::{DnsRecord, RecordType, canonical_name};

/// Maximum encoded DNS message accepted or produced.
pub const MAX_DNS_WIRE_BYTES: usize = 65_535;
/// Maximum compression pointer jumps while decoding one name.
const MAX_COMPRESSION_JUMPS: usize = 16;
/// DNS class IN.
const CLASS_IN: u16 = 1;
/// Maximum DNS header byte length.
const HEADER_BYTES: usize = 12;

/// Encodes a DNS question message for one canonical name and record type.
///
/// # Errors
///
/// Returns config/encoding errors for invalid names or oversized labels.
pub fn encode_query(
    id: u16,
    name: &str,
    record_type: RecordType,
) -> Result<Vec<u8>, ResolverError> {
    let canonical = canonical_name(name)?;
    let mut out = Vec::with_capacity(canonical.len().saturating_add(18));
    out.extend_from_slice(&id.to_be_bytes());
    // Standard query with recursion desired.
    out.extend_from_slice(&0x0100_u16.to_be_bytes());
    out.extend_from_slice(&1_u16.to_be_bytes());
    out.extend_from_slice(&0_u16.to_be_bytes());
    out.extend_from_slice(&0_u16.to_be_bytes());
    out.extend_from_slice(&0_u16.to_be_bytes());
    for label in canonical.split('.') {
        let len = u8::try_from(label.len())
            .map_err(|_| ResolverError::InvalidConfig("DNS label too long"))?;
        out.push(len);
        out.extend_from_slice(label.as_bytes());
    }
    out.push(0);
    out.extend_from_slice(&wire_type(record_type).to_be_bytes());
    out.extend_from_slice(&CLASS_IN.to_be_bytes());
    if out.len() > MAX_DNS_WIRE_BYTES {
        return Err(ResolverError::InvalidEncoding("DNS query too large"));
    }
    Ok(out)
}

/// Maps a supported record type to its RFC 1035/3596 type code.
const fn wire_type(record_type: RecordType) -> u16 {
    match record_type {
        RecordType::A => 1,
        RecordType::Aaaa => 28,
        RecordType::Txt => 16,
    }
}

/// Maps a wire type code to a supported record type.
const fn supported_wire_type(code: u16) -> Option<RecordType> {
    match code {
        1 => Some(RecordType::A),
        16 => Some(RecordType::Txt),
        28 => Some(RecordType::Aaaa),
        _ => None,
    }
}

/// Reads a big-endian `u16` at `offset`, returning the value and next offset.
fn read_u16(bytes: &[u8], offset: usize) -> Result<(u16, usize), ResolverError> {
    let end = offset
        .checked_add(2)
        .ok_or(ResolverError::InvalidEncoding("DNS offset overflow"))?;
    let slice = bytes
        .get(offset..end)
        .ok_or(ResolverError::InvalidEncoding("truncated DNS u16"))?;
    let value = u16::from_be_bytes(
        slice
            .try_into()
            .map_err(|_| ResolverError::InvalidEncoding("truncated DNS u16"))?,
    );
    Ok((value, end))
}

/// Reads a big-endian `u32` at `offset`, returning the value and next offset.
fn read_u32(bytes: &[u8], offset: usize) -> Result<(u32, usize), ResolverError> {
    let end = offset
        .checked_add(4)
        .ok_or(ResolverError::InvalidEncoding("DNS offset overflow"))?;
    let slice = bytes
        .get(offset..end)
        .ok_or(ResolverError::InvalidEncoding("truncated DNS u32"))?;
    let value = u32::from_be_bytes(
        slice
            .try_into()
            .map_err(|_| ResolverError::InvalidEncoding("truncated DNS u32"))?,
    );
    Ok((value, end))
}

/// Decodes a DNS name with bounded compression-pointer traversal.
fn decode_name(bytes: &[u8], start: usize) -> Result<(String, usize), ResolverError> {
    let mut labels: Vec<String> = Vec::new();
    let mut cursor = start;
    let mut end = start;
    let mut jumps = 0_usize;
    let mut jumped = false;
    let mut label_bytes_total = 0_usize;
    let mut label_count = 0_usize;
    loop {
        let length = *bytes
            .get(cursor)
            .ok_or(ResolverError::InvalidEncoding("truncated DNS name"))?;
        if (length & 0xc0) == 0xc0 {
            let next = cursor
                .checked_add(1)
                .ok_or(ResolverError::InvalidEncoding("DNS pointer overflow"))?;
            let second = *bytes
                .get(next)
                .ok_or(ResolverError::InvalidEncoding("truncated DNS pointer"))?;
            let pointer = usize::from(u16::from(length & 0x3f) << 8 | u16::from(second));
            if pointer >= bytes.len() || pointer == cursor {
                return Err(ResolverError::InvalidEncoding(
                    "invalid DNS compression pointer",
                ));
            }
            if !jumped {
                end = cursor
                    .checked_add(2)
                    .ok_or(ResolverError::InvalidEncoding("DNS pointer overflow"))?;
                jumped = true;
            }
            jumps = jumps.saturating_add(1);
            if jumps > MAX_COMPRESSION_JUMPS {
                return Err(ResolverError::InvalidEncoding(
                    "DNS compression pointer loop",
                ));
            }
            cursor = pointer;
            continue;
        }
        if (length & 0xc0) != 0 {
            return Err(ResolverError::InvalidEncoding("reserved DNS label bits"));
        }
        if length == 0 {
            if !jumped {
                end = cursor
                    .checked_add(1)
                    .ok_or(ResolverError::InvalidEncoding("DNS name offset overflow"))?;
            }
            break;
        }
        let length_usize = usize::from(length);
        let label_start = cursor
            .checked_add(1)
            .ok_or(ResolverError::InvalidEncoding("DNS label offset overflow"))?;
        let label_end = label_start
            .checked_add(length_usize)
            .ok_or(ResolverError::InvalidEncoding("DNS label length overflow"))?;
        let label_bytes = bytes
            .get(label_start..label_end)
            .ok_or(ResolverError::InvalidEncoding("truncated DNS label"))?;
        label_bytes_total = label_bytes_total
            .checked_add(length_usize)
            .ok_or(ResolverError::InvalidEncoding("DNS name length overflow"))?;
        label_count = label_count.saturating_add(1);
        let decompressed_len = label_bytes_total.saturating_add(label_count.saturating_sub(1));
        if decompressed_len > 253 {
            return Err(ResolverError::InvalidEncoding(
                "DNS name exceeds maximum length",
            ));
        }
        let label = str::from_utf8(label_bytes)
            .map_err(|_| ResolverError::InvalidEncoding("non-UTF-8 DNS label"))?;
        labels.push(String::from(label));
        cursor = label_end;
    }
    let joined = labels.join(".");
    let canonical = canonical_name(&joined)?;
    Ok((canonical, end))
}

/// Parses one resource record at `offset` and returns owner, type, RDATA, and next offset.
fn parse_record(bytes: &[u8], offset: usize) -> Result<(String, u16, &[u8], usize), ResolverError> {
    let (name, mut cursor) = decode_name(bytes, offset)?;
    let (record_type, after_type) = read_u16(bytes, cursor)?;
    let (class, after_class) = read_u16(bytes, after_type)?;
    let (_ttl, after_ttl) = read_u32(bytes, after_class)?;
    let (rd_length, after_length) = read_u16(bytes, after_ttl)?;
    let rdata_end = after_length
        .checked_add(usize::from(rd_length))
        .ok_or(ResolverError::InvalidEncoding("DNS RDATA offset overflow"))?;
    let rdata = bytes
        .get(after_length..rdata_end)
        .ok_or(ResolverError::InvalidEncoding("truncated DNS RDATA"))?;
    cursor = rdata_end;
    if class != CLASS_IN {
        return Ok((name, u16::MAX, &[], cursor));
    }
    Ok((name, record_type, rdata, cursor))
}

/// Parses RDATA for a supported record type.
fn parse_rdata(record_type: u16, rdata: &[u8]) -> Result<Option<DnsRecord>, ResolverError> {
    match record_type {
        1 => {
            if rdata.len() != 4 {
                return Err(ResolverError::InvalidEncoding("invalid A RDATA length"));
            }
            let octets: [u8; 4] = rdata
                .try_into()
                .map_err(|_| ResolverError::InvalidEncoding("invalid A RDATA length"))?;
            Ok(Some(DnsRecord::A(Ipv4Addr::from(octets))))
        }
        28 => {
            if rdata.len() != 16 {
                return Err(ResolverError::InvalidEncoding("invalid AAAA RDATA length"));
            }
            let octets: [u8; 16] = rdata
                .try_into()
                .map_err(|_| ResolverError::InvalidEncoding("invalid AAAA RDATA length"))?;
            Ok(Some(DnsRecord::Aaaa(Ipv6Addr::from(octets))))
        }
        16 => {
            let mut cursor = 0_usize;
            let mut text = Vec::new();
            while cursor < rdata.len() {
                let length = usize::from(rdata[cursor]);
                cursor = cursor
                    .checked_add(1)
                    .ok_or(ResolverError::InvalidEncoding("TXT offset overflow"))?;
                let end = cursor
                    .checked_add(length)
                    .ok_or(ResolverError::InvalidEncoding("TXT length overflow"))?;
                let chunk = rdata
                    .get(cursor..end)
                    .ok_or(ResolverError::InvalidEncoding("truncated TXT RDATA"))?;
                text.extend_from_slice(chunk);
                cursor = end;
            }
            let value = String::from_utf8(text)
                .map_err(|_| ResolverError::InvalidEncoding("non-UTF-8 TXT RDATA"))?;
            Ok(Some(DnsRecord::Txt(value)))
        }
        _ => Ok(None),
    }
}

/// Decodes a DNS response and returns the first answer matching the question.
///
/// NXDOMAIN or a successful response without a matching supported answer
/// returns `Ok(None)`. Malformed messages, question mismatches, and non-success
/// RCODEs return typed resolver errors.
///
/// # Errors
///
/// Returns [`ResolverError::InvalidEncoding`] for malformed/truncated wire data
/// or question mismatches, and [`ResolverError::Backend`] for upstream error
/// RCODEs.
pub fn decode_response(
    expected_id: u16,
    expected_name: &str,
    expected_type: RecordType,
    bytes: &[u8],
) -> Result<Option<DnsRecord>, ResolverError> {
    if bytes.len() < HEADER_BYTES || bytes.len() > MAX_DNS_WIRE_BYTES {
        return Err(ResolverError::InvalidEncoding(
            "DNS response size out of bounds",
        ));
    }
    let (id, _) = read_u16(bytes, 0)?;
    if id != expected_id {
        return Err(ResolverError::InvalidEncoding("DNS response id mismatch"));
    }
    let (flags, _) = read_u16(bytes, 2)?;
    if (flags & 0x8000) == 0 {
        return Err(ResolverError::InvalidEncoding(
            "DNS message is not a response",
        ));
    }
    if (flags & 0x0200) != 0 {
        return Err(ResolverError::InvalidEncoding("truncated DNS response"));
    }
    let rcode = flags & 0x000f;
    if rcode == 3 {
        return Ok(None);
    }
    if rcode != 0 {
        return Err(ResolverError::Backend("DNS upstream returned error RCODE"));
    }
    let (question_count, _) = read_u16(bytes, 4)?;
    let (answer_count, _) = read_u16(bytes, 6)?;
    let (authority_count, _) = read_u16(bytes, 8)?;
    let (additional_count, _) = read_u16(bytes, 10)?;
    if question_count != 1 {
        return Err(ResolverError::InvalidEncoding(
            "DNS response question count invalid",
        ));
    }
    let expected_canonical = canonical_name(expected_name)?;
    let (question_name, mut cursor) = decode_name(bytes, HEADER_BYTES)?;
    if question_name != expected_canonical {
        return Err(ResolverError::InvalidEncoding(
            "DNS response question name mismatch",
        ));
    }
    let (question_type, after_type) = read_u16(bytes, cursor)?;
    let (question_class, after_class) = read_u16(bytes, after_type)?;
    if question_type != wire_type(expected_type) || question_class != CLASS_IN {
        return Err(ResolverError::InvalidEncoding(
            "DNS response question mismatch",
        ));
    }
    cursor = after_class;

    let mut matching: Option<DnsRecord> = None;
    let total_records = u32::from(answer_count)
        .saturating_add(u32::from(authority_count))
        .saturating_add(u32::from(additional_count));
    let mut record_index = 0_u32;
    while record_index < total_records {
        let (owner, record_type, rdata, next) = parse_record(bytes, cursor)?;
        cursor = next;
        if record_index < u32::from(answer_count) {
            if owner != expected_canonical {
                return Err(ResolverError::InvalidEncoding(
                    "DNS answer owner name mismatch",
                ));
            }
            if record_type == wire_type(expected_type)
                && let Some(record) = parse_rdata(record_type, rdata)?
                && matching.is_none()
            {
                matching = Some(record);
            }
        }
        record_index = record_index.saturating_add(1);
    }
    Ok(matching)
}

/// Returns whether a DNS record type is supported by the wire codec.
#[must_use]
pub const fn is_supported_type(code: u16) -> bool {
    supported_wire_type(code).is_some()
}
