// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-verification`: cross-role conformance vector verification, commons
//! acceptance fixtures, and continuous-verification helpers.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    clippy::missing_errors_doc,
    clippy::missing_docs_in_private_items,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "verification harness parses deterministic JSON vectors with typed errors and asserts test fixtures"
)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use std::path::Path;

use net_constrained::{E0_MAX_MTU, E0_MAX_PAYLOAD, E0_PARCEL_OVERHEAD, FrameType, ParcelHeader};
use net_dtn::BundleId;
use net_envelope::MediaMode;
use net_media::{
    MAX_MEDIA_FRAME_BYTES, MAX_MEDIA_FRAME_PAYLOAD, MEDIA_FRAME_HEADER_LEN, MEDIA_FRAME_OVERHEAD,
    MEDIA_TAG_LEN, MediaClass, MediaFrame,
};
use net_overlay::{ImmutableRecord, immutable_key_for};
use net_transport_proto::{ControlFrame, Plane, negotiate_versions};
use net_web::{P2pUrl, SITE_HASH_LEN, SiteId};
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod service_vectors;

/// Conformance specification identifier understood by the verifier for v1 role vectors.
pub const CONFORMANCE_SPEC: &str = "quantlinks-conformance-v1";
/// Conformance specification identifier for v2 live-service boundary vectors.
pub const CONFORMANCE_SPEC_V2: &str = "quantlinks-conformance-v2";
/// Schema document name referenced by v2 vector files.
pub const VECTOR_SCHEMA_V2: &str = "schema-v2.json";
/// License identifier required on every published vector file.
pub const VECTOR_LICENSE: &str = "CC-BY-4.0";

/// Roles with published conformance vector files.
pub const VECTOR_ROLES: [(&str, &str); 5] = [
    ("gateway", "gateway.json"),
    ("relay", "relay.json"),
    ("bootstrap", "bootstrap.json"),
    ("propagation", "propagation.json"),
    ("media", "media.json"),
];

/// Roles with published v2 live-service boundary vector files.
pub const VECTOR_ROLES_V2: [(&str, &str); 2] = [
    ("services", "services-v2.json"),
    ("access", "access-v2.json"),
];

/// Verification summary for one role vector file.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleReport {
    /// Role name.
    pub role: String,
    /// Source file name.
    pub file: String,
    /// Number of vectors checked.
    pub vectors_checked: usize,
    /// Whether all vectors passed.
    pub passed: bool,
}

/// Verifies every published role vector file in `directory`.
///
/// # Errors
///
/// Returns a description of the first missing file or mismatched vector.
pub fn verify_vectors_dir(directory: &Path) -> Result<Vec<RoleReport>, String> {
    let mut reports = Vec::new();
    for (role, file) in VECTOR_ROLES.into_iter().chain(VECTOR_ROLES_V2) {
        let path = directory.join(file);
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let report = verify_vector_file(role, file, &text)?;
        reports.push(report);
    }
    Ok(reports)
}

/// Verifies one role vector JSON document.
///
/// # Errors
///
/// Returns a description of malformed metadata or the first mismatched vector.
pub fn verify_vector_file(role: &str, file: &str, text: &str) -> Result<RoleReport, String> {
    let document: Value =
        serde_json::from_str(text).map_err(|error| format!("{file}: invalid JSON: {error}"))?;
    let declared_role = document
        .get("role")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{file}: missing role"))?;
    if declared_role != role {
        return Err(format!(
            "{file}: role {declared_role} does not match expected {role}"
        ));
    }
    let spec = document
        .get("spec")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{file}: missing spec"))?;
    let is_v2 = match spec {
        CONFORMANCE_SPEC => false,
        CONFORMANCE_SPEC_V2 => true,
        _ => return Err(format!("{file}: unsupported conformance spec {spec}")),
    };
    let license = document
        .get("license")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{file}: missing license"))?;
    if license != VECTOR_LICENSE {
        return Err(format!("{file}: license must be {VECTOR_LICENSE}"));
    }
    if is_v2 {
        if document.get("version").and_then(Value::as_u64) != Some(2) {
            return Err(format!("{file}: unsupported v2 vector version"));
        }
        if document.get("schema").and_then(Value::as_str) != Some(VECTOR_SCHEMA_V2) {
            return Err(format!(
                "{file}: v2 vectors must reference {VECTOR_SCHEMA_V2}"
            ));
        }
    } else if document.get("version").and_then(Value::as_u64) != Some(1) {
        return Err(format!("{file}: unsupported vector version"));
    }
    let vectors = document
        .get("vectors")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{file}: missing vectors array"))?;
    for vector in vectors {
        let id = vector
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("<unnamed>");
        let kind = vector
            .get("kind")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("{file}:{id}: missing kind"))?;
        let input = vector
            .get("input")
            .ok_or_else(|| format!("{file}:{id}: missing input"))?;
        let expected = vector
            .get("expected")
            .ok_or_else(|| format!("{file}:{id}: missing expected"))?;
        let result = if is_v2 && role == "access" {
            net_access::conformance::check(kind, input, expected)
        } else if is_v2 {
            service_vectors::verify_service_vector(role, kind, input, expected)
        } else {
            verify_vector(role, kind, input, expected)
        };
        result.map_err(|error| format!("{file}:{id}: {error}"))?;
    }
    Ok(RoleReport {
        role: String::from(role),
        file: String::from(file),
        vectors_checked: vectors.len(),
        passed: true,
    })
}

fn verify_vector(role: &str, kind: &str, input: &Value, expected: &Value) -> Result<(), String> {
    match (role, kind) {
        ("gateway", "p2p-url") => verify_p2p_url(input, expected),
        ("gateway", "p2p-path") => verify_p2p_path(input, expected),
        ("relay", "alpn") => verify_alpn(input, expected),
        ("relay", "control-frame") => verify_control_frame(input, expected),
        ("relay", "negotiate-versions") => verify_negotiate_versions(input, expected),
        ("bootstrap", "dht-immutable-key") => verify_dht_immutable_key(input, expected),
        ("bootstrap", "dht-immutable-record") => verify_dht_immutable_record(input, expected),
        ("propagation", "parcel-header") => verify_parcel_header(input, expected),
        ("propagation", "bundle-id") => verify_bundle_id(input, expected),
        ("propagation", "e0-budget") => verify_e0_budget(expected),
        ("media", "media-frame") => verify_media_frame(input, expected),
        ("media", "media-frame-length") => verify_media_frame_length(input, expected),
        ("media", "media-overhead") => verify_media_overhead(expected),
        ("media", "media-policy") => verify_media_policy(input, expected),
        _ => Err(format!("unknown vector kind {kind} for role {role}")),
    }
}

fn expected_accepted(expected: &Value) -> Result<bool, String> {
    expected
        .get("accepted")
        .and_then(Value::as_bool)
        .ok_or_else(|| String::from("expected.accepted must be boolean"))
}

fn input_str<'a>(input: &'a Value, key: &str) -> Result<&'a str, String> {
    input
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("input.{key} must be a string"))
}

fn input_u64(input: &Value, key: &str) -> Result<u64, String> {
    input
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("input.{key} must be an unsigned integer"))
}

fn expected_str<'a>(expected: &'a Value, key: &str) -> Result<&'a str, String> {
    expected
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("expected.{key} must be a string"))
}

fn expected_u64(expected: &Value, key: &str) -> Result<u64, String> {
    expected
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("expected.{key} must be an unsigned integer"))
}

fn hex_decode(text: &str) -> Result<Vec<u8>, String> {
    if !text.len().is_multiple_of(2) {
        return Err(String::from("hex string must have even length"));
    }
    text.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let piece = core::str::from_utf8(pair.as_slice())
                .map_err(|_| String::from("invalid hex UTF-8"))?;
            u8::from_str_radix(piece, 16).map_err(|_| String::from("invalid hex digit"))
        })
        .collect()
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let high = usize::from(byte >> 4);
        let low = usize::from(byte & 0x0f);
        if let (Some(high_digit), Some(low_digit)) = (HEX.get(high), HEX.get(low)) {
            out.push(char::from(*high_digit));
            out.push(char::from(*low_digit));
        }
    }
    out
}

fn verify_p2p_url(input: &Value, expected: &Value) -> Result<(), String> {
    let url = input_str(input, "url")?;
    let accepted = expected_accepted(expected)?;
    match P2pUrl::parse(url) {
        Ok(parsed) => {
            if !accepted {
                return Err(String::from("URL should have been rejected"));
            }
            let canonical = expected_str(expected, "canonical")?;
            if parsed.to_string() != canonical {
                return Err(format!(
                    "canonical URL mismatch: got {parsed}, expected {canonical}"
                ));
            }
            let site_kind = expected_str(expected, "site_kind")?;
            let actual_kind = if parsed.site().content_hash().is_some() {
                "hash"
            } else {
                "did"
            };
            if actual_kind != site_kind {
                return Err(format!(
                    "site kind mismatch: got {actual_kind}, expected {site_kind}"
                ));
            }
            if parsed.path() != expected_str(expected, "path")? {
                return Err(String::from("path mismatch"));
            }
            Ok(())
        }
        Err(_error) => {
            if accepted {
                Err(String::from("valid URL was rejected"))
            } else {
                Ok(())
            }
        }
    }
}

fn verify_p2p_path(input: &Value, expected: &Value) -> Result<(), String> {
    let path = input_str(input, "path")?;
    let site = SiteId::Hash([0x11_u8; SITE_HASH_LEN]);
    let accepted = expected_accepted(expected)?;
    let result = P2pUrl::new(site, path);
    if accepted && result.is_err() {
        Err(String::from("valid site path was rejected"))
    } else if !accepted && result.is_ok() {
        Err(String::from("invalid site path was accepted"))
    } else {
        Ok(())
    }
}

fn verify_alpn(input: &Value, expected: &Value) -> Result<(), String> {
    let alpn = input_str(input, "alpn")?;
    let accepted = expected_accepted(expected)?;
    match Plane::from_alpn(alpn.as_bytes()) {
        Ok(plane) => {
            if !accepted {
                return Err(String::from("unknown ALPN should be rejected"));
            }
            let actual = match plane {
                Plane::Control => "control",
                Plane::Chat => "chat",
                Plane::Blobs => "blobs",
                Plane::Web => "web",
                Plane::Media => "media",
                Plane::VpnDatagrams => "vpn-datagrams",
                _unknown => "unknown",
            };
            if actual != expected_str(expected, "plane")? {
                return Err(format!("plane mismatch: got {actual}"));
            }
            Ok(())
        }
        Err(_) => {
            if accepted {
                Err(String::from("valid ALPN was rejected"))
            } else {
                Ok(())
            }
        }
    }
}

fn verify_control_frame(input: &Value, expected: &Value) -> Result<(), String> {
    let frame = ControlFrame::VersionOffer {
        min_version: u32::try_from(input_u64(input, "min_version")?)
            .map_err(|_| String::from("min_version out of range"))?,
        max_version: u32::try_from(input_u64(input, "max_version")?)
            .map_err(|_| String::from("max_version out of range"))?,
    };
    let encoded = frame.encode().map_err(|error| error.to_string())?;
    let expected_hex = expected_str(expected, "hex")?;
    if hex_encode(&encoded) != expected_hex {
        return Err(format!(
            "control frame encoding mismatch: got {}",
            hex_encode(&encoded)
        ));
    }
    let decoded = ControlFrame::decode(&encoded).map_err(|error| error.to_string())?;
    if decoded != frame {
        return Err(String::from("control frame roundtrip mismatch"));
    }
    Ok(())
}

fn verify_negotiate_versions(input: &Value, expected: &Value) -> Result<(), String> {
    let policy_min = u32::try_from(input_u64(input, "policy_min")?)
        .map_err(|_| String::from("policy_min out of range"))?;
    let policy_max = u32::try_from(input_u64(input, "policy_max")?)
        .map_err(|_| String::from("policy_max out of range"))?;
    let peer_min = u32::try_from(input_u64(input, "peer_min")?)
        .map_err(|_| String::from("peer_min out of range"))?;
    let peer_max = u32::try_from(input_u64(input, "peer_max")?)
        .map_err(|_| String::from("peer_max out of range"))?;
    let accepted = expected_accepted(expected)?;
    match negotiate_versions(policy_min, policy_max, peer_min, peer_max) {
        Ok(version) => {
            if !accepted {
                return Err(String::from(
                    "incompatible version bounds should be rejected",
                ));
            }
            if u64::from(version) != expected_u64(expected, "version")? {
                return Err(format!("negotiated version mismatch: got {version}"));
            }
            Ok(())
        }
        Err(_) => {
            if accepted {
                Err(String::from("compatible versions were rejected"))
            } else {
                Ok(())
            }
        }
    }
}

fn verify_dht_immutable_key(input: &Value, expected: &Value) -> Result<(), String> {
    let value = hex_decode(input_str(input, "value_hex")?)?;
    let key = immutable_key_for(&value).map_err(|error| error.to_string())?;
    let expected_key = hex_decode(expected_str(expected, "key_hex")?)?;
    if key.as_bytes().as_slice() != expected_key.as_slice() {
        return Err(format!(
            "immutable key mismatch: got {}",
            hex_encode(key.as_bytes())
        ));
    }
    Ok(())
}

fn verify_dht_immutable_record(input: &Value, expected: &Value) -> Result<(), String> {
    let value = hex_decode(input_str(input, "value_hex")?)?;
    let record = ImmutableRecord::new(value).map_err(|error| error.to_string())?;
    record.verify().map_err(|error| error.to_string())?;
    let expected_key = hex_decode(expected_str(expected, "key_hex")?)?;
    if record.key().as_bytes().as_slice() != expected_key.as_slice() {
        return Err(String::from("immutable record key mismatch"));
    }
    if !expected
        .get("verified")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Err(String::from("expected.verified must be true"));
    }
    Ok(())
}

fn verify_parcel_header(input: &Value, expected: &Value) -> Result<(), String> {
    let frame_type = match input_str(input, "frame_type")? {
        "data" => FrameType::Data,
        "ack" => FrameType::Ack,
        "path_request" => FrameType::PathRequest,
        "path_response" => FrameType::PathResponse,
        other => return Err(format!("unknown frame_type {other}")),
    };
    let header = ParcelHeader::new(
        frame_type,
        u8::try_from(input_u64(input, "flags")?).map_err(|_| String::from("flags out of range"))?,
        u8::try_from(input_u64(input, "ttl")?).map_err(|_| String::from("ttl out of range"))?,
        u8::try_from(input_u64(input, "hop_count")?)
            .map_err(|_| String::from("hop_count out of range"))?,
        u16::try_from(input_u64(input, "link_label")?)
            .map_err(|_| String::from("link_label out of range"))?,
        u16::try_from(input_u64(input, "sequence")?)
            .map_err(|_| String::from("sequence out of range"))?,
    )
    .map_err(|error| error.to_string())?;
    let encoded = header.encode();
    if hex_encode(&encoded) != expected_str(expected, "hex")? {
        return Err(format!(
            "parcel header mismatch: got {}",
            hex_encode(&encoded)
        ));
    }
    let decoded = ParcelHeader::decode(&encoded).map_err(|error| error.to_string())?;
    if decoded != header {
        return Err(String::from("parcel header roundtrip mismatch"));
    }
    Ok(())
}

fn verify_bundle_id(input: &Value, expected: &Value) -> Result<(), String> {
    let payload = hex_decode(input_str(input, "payload_hex")?)?;
    let id = BundleId::derive(input_str(input, "label")?, &payload)
        .map_err(|error| error.to_string())?;
    if hex_encode(id.as_bytes()) != expected_str(expected, "id_hex")? {
        return Err(format!(
            "bundle id mismatch: got {}",
            hex_encode(id.as_bytes())
        ));
    }
    Ok(())
}

fn usize_u64(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

fn verify_e0_budget(expected: &Value) -> Result<(), String> {
    if expected_u64(expected, "max_mtu")? != usize_u64(E0_MAX_MTU)
        || expected_u64(expected, "parcel_overhead")? != usize_u64(E0_PARCEL_OVERHEAD)
        || expected_u64(expected, "max_payload")? != usize_u64(E0_MAX_PAYLOAD)
    {
        return Err(String::from(
            "E0 budget expectation does not match implementation",
        ));
    }
    Ok(())
}

fn verify_media_frame(input: &Value, expected: &Value) -> Result<(), String> {
    let tag_bytes = hex_decode(input_str(input, "tag_hex")?)?;
    let tag: [u8; MEDIA_TAG_LEN] = tag_bytes
        .try_into()
        .map_err(|_| String::from("tag must be 16 bytes"))?;
    let frame = MediaFrame {
        sequence: u32::try_from(input_u64(input, "sequence")?)
            .map_err(|_| String::from("sequence out of range"))?,
        timestamp_ms: u32::try_from(input_u64(input, "timestamp_ms")?)
            .map_err(|_| String::from("timestamp_ms out of range"))?,
        ciphertext: hex_decode(input_str(input, "ciphertext_hex")?)?,
        tag,
    };
    let encoded = frame.encode().map_err(|error| error.to_string())?;
    if hex_encode(&encoded) != expected_str(expected, "hex")? {
        return Err(format!(
            "media frame mismatch: got {}",
            hex_encode(&encoded)
        ));
    }
    let decoded = MediaFrame::decode(&encoded).map_err(|error| error.to_string())?;
    if decoded != frame {
        return Err(String::from("media frame roundtrip mismatch"));
    }
    Ok(())
}

fn verify_media_frame_length(input: &Value, expected: &Value) -> Result<(), String> {
    let payload_len = usize::try_from(input_u64(input, "payload_len")?)
        .map_err(|_| String::from("payload_len out of range"))?;
    let accepted = expected_accepted(expected)?;
    let frame = MediaFrame {
        sequence: 1,
        timestamp_ms: 1,
        ciphertext: alloc::vec![0_u8; payload_len],
        tag: [0_u8; MEDIA_TAG_LEN],
    };
    if accepted && frame.encode().is_err() {
        Err(String::from("valid media frame was rejected"))
    } else if !accepted && frame.encode().is_ok() {
        Err(String::from("oversized media frame was accepted"))
    } else {
        Ok(())
    }
}

fn verify_media_overhead(expected: &Value) -> Result<(), String> {
    if expected_u64(expected, "header_len")? != usize_u64(MEDIA_FRAME_HEADER_LEN)
        || expected_u64(expected, "tag_len")? != usize_u64(MEDIA_TAG_LEN)
        || expected_u64(expected, "max_payload")? != usize_u64(MAX_MEDIA_FRAME_PAYLOAD)
        || expected_u64(expected, "max_frame")? != usize_u64(MAX_MEDIA_FRAME_BYTES)
        || expected_u64(expected, "header_len")? + expected_u64(expected, "tag_len")?
            != usize_u64(MEDIA_FRAME_OVERHEAD)
    {
        return Err(String::from(
            "media overhead expectation does not match implementation",
        ));
    }
    Ok(())
}

fn verify_media_policy(input: &Value, expected: &Value) -> Result<(), String> {
    let mode = match input_str(input, "mode")? {
        "none" => MediaMode::None,
        "push_to_talk" => MediaMode::PushToTalk,
        "one_way_video" => MediaMode::OneWayVideo,
        "async_notes" => MediaMode::AsyncNotes,
        "full_duplex" => MediaMode::FullDuplex,
        other => return Err(format!("unknown media mode {other}")),
    };
    let accepted = expected_accepted(expected)?;
    let result = MediaClass::from_media_mode(mode);
    if accepted && result.is_err() {
        Err(String::from("valid media mode was rejected"))
    } else if !accepted && result.is_ok() {
        Err(String::from("rejected media mode was accepted"))
    } else {
        Ok(())
    }
}
