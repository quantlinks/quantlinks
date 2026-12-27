// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 25 schema guard: checked-in proto fields must match Rust Prost
//! message structs field-for-field (name and tag), and the shared local IPC
//! protocol must remain JSON-compatible.

#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::collapsible_if,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::shadow_reuse,
    clippy::shadow_unrelated,
    clippy::std_instead_of_alloc,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "schema parity integration test parses deterministic checked-in source files"
)]

use std::collections::BTreeMap;

fn proto_fields(source: &str) -> BTreeMap<String, BTreeMap<String, u32>> {
    let mut messages = BTreeMap::new();
    let mut current: Option<String> = None;
    let mut fields = BTreeMap::new();
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(name) = trimmed.strip_prefix("message ") {
            let name = name
                .split_whitespace()
                .next()
                .expect("message name")
                .to_string();
            current = Some(name);
            fields = BTreeMap::new();
            continue;
        }
        if trimmed == "}" {
            if let Some(name) = current.take() {
                messages.insert(name, fields.clone());
            }
            continue;
        }
        if current.is_none() || !trimmed.ends_with(';') || trimmed.starts_with("//") {
            continue;
        }
        let statement = trimmed.trim_end_matches(';');
        let Some((left, right)) = statement.rsplit_once('=') else {
            continue;
        };
        let tag: u32 = right.trim().parse().expect("numeric proto tag");
        let name = left
            .split_whitespace()
            .last()
            .expect("proto field name")
            .to_string();
        let _previous = fields.insert(name, tag);
    }
    messages
}

fn rust_fields(source: &str) -> BTreeMap<String, BTreeMap<String, u32>> {
    let mut messages: BTreeMap<String, BTreeMap<String, u32>> = BTreeMap::new();
    let mut current: Option<String> = None;
    let mut pending_tag: Option<u32> = None;
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("pub struct ") {
            let name = rest
                .trim_end_matches('{')
                .trim_end_matches(';')
                .trim()
                .to_string();
            current = Some(name.clone());
            let _entry = messages.entry(name).or_default();
            pending_tag = None;
            continue;
        }
        if trimmed == "}" {
            current = None;
            pending_tag = None;
            continue;
        }
        if current.is_none() {
            continue;
        }
        if trimmed.starts_with("#[prost(") {
            if let Some(tag_pos) = trimmed.find("tag = \"") {
                let rest = &trimmed[tag_pos + 7..];
                let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                if let Ok(tag) = digits.parse::<u32>() {
                    pending_tag = Some(tag);
                }
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("pub ")
            && let Some((name_part, _ty)) = rest.split_once(':')
        {
            let name = name_part.trim().to_string();
            if let Some(tag) = pending_tag.take()
                && let Some(named) = current.as_ref()
            {
                if let Some(fields) = messages.get_mut(named) {
                    let _previous = fields.insert(name, tag);
                }
            }
        }
    }
    messages
}

#[test]
fn proto_messages_match_prost_struct_fields_and_tags() {
    let proto = include_str!("../proto/quantlinks_api.proto");
    let rust = include_str!("../src/messages.rs");
    let proto_map = proto_fields(proto);
    let rust_map = rust_fields(rust);
    assert!(!proto_map.is_empty());
    for (message, proto_fields) in &proto_map {
        let rust_fields = rust_map
            .get(message)
            .unwrap_or_else(|| panic!("missing Rust struct for proto message {message}"));
        assert_eq!(
            proto_fields, rust_fields,
            "proto/Rust field drift in message {message}"
        );
    }
    for message in rust_map.keys() {
        assert!(
            proto_map.contains_key(message),
            "Rust struct {message} has no matching proto message"
        );
    }
}

#[test]
fn shared_local_protocol_roundtrips_json_and_uses_api_messages() {
    let request = net_api::LocalRequest::new(
        "token-value",
        net_api::LocalCall::Subscribe {
            session_chain: vec![1, 2, 3],
            after_sequence: 9,
        },
    );
    let encoded = serde_json::to_string(&request).unwrap();
    let decoded: net_api::LocalRequest = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, request);
    assert!(encoded.contains("\"method\":\"subscribe\""));
    let response = net_api::LocalResponse::success(String::from("{\"ok\":true}"));
    let encoded = serde_json::to_string(&response).unwrap();
    let decoded: net_api::LocalResponse = serde_json::from_str(&encoded).unwrap();
    assert!(decoded.ok);
    let failed = net_api::LocalResponse::failure("denied");
    assert!(!failed.ok);
}
