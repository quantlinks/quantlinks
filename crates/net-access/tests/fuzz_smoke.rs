// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic mutation corpus for access decoders.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::assert_is_empty,
    clippy::cast_possible_truncation,
    clippy::clone_on_ref_ptr,
    clippy::disallowed_methods,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::items_after_statements,
    clippy::missing_docs_in_private_items,
    clippy::needless_pass_by_value,
    clippy::panic,
    clippy::redundant_clone,
    clippy::shadow_reuse,
    clippy::shadow_unrelated,
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::arbitrary_source_item_ordering,
    clippy::doc_markdown,
    clippy::single_match_else,
    clippy::map_unwrap_or,
    clippy::missing_panics_doc,
    clippy::match_same_arms,
    clippy::implicit_clone,
    clippy::redundant_closure,
    clippy::uninlined_format_args,
    clippy::cloned_instead_of_copied,
    clippy::match_wildcard_for_single_variants,
    clippy::needless_collect,
    clippy::if_not_else,
    clippy::str_to_string,
    clippy::shadow_same,
    clippy::significant_drop_tightening,
    clippy::significant_drop_in_scrutinee,
    clippy::missing_const_for_fn,
    clippy::let_underscore_must_use,
    clippy::used_underscore_binding,
    clippy::similar_names,
    clippy::manual_let_else,
    clippy::wildcard_imports,
    clippy::integer_division,
    clippy::large_futures,
    clippy::struct_field_names,
    clippy::option_if_let_else,
    clippy::too_many_arguments,
    clippy::let_underscore_untyped,
    clippy::float_cmp,
    clippy::unused_self,
    clippy::struct_excessive_bools,
    clippy::empty_line_after_doc_comments,
    clippy::needless_raw_string_hashes,
    clippy::redundant_closure_for_method_calls,
    unused_qualifications,
    reason = "integration tests use concise fixtures and assertions"
)]

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .map(|index| u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).unwrap())
        .collect()
}

fn seeds() -> Vec<Vec<u8>> {
    let mut seeds: Vec<Vec<u8>> = [
        &br#"{"method":"request-write","object_id":"AAAA","mailbox":"m","length":9,"destination":null}"#[..],
        br#"{"kind":"ready","offset":0,"length":18446744073709551615}"#,
        b"\x00\x00\x00\x12{\"method\":\"close\"}",
        b"QLO2\x00\x00\x00\x02\x00\x00\x12\x13{}",
        b"objects/abc",
    ]
    .into_iter()
    .map(<[u8]>::to_vec)
    .collect();
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/vectors/access-v2.json"
    );
    if let Ok(text) = std::fs::read_to_string(path) {
        let document: serde_json::Value = serde_json::from_str(&text).unwrap();
        for vector in document["vectors"].as_array().unwrap() {
            for (name, value) in vector["input"].as_object().unwrap() {
                match (name.as_str(), value.as_str()) {
                    ("bytes", Some(text)) => seeds.push(unhex(text)),
                    (_, Some(text)) => seeds.push(text.as_bytes().to_vec()),
                    (_, None) => seeds.push(serde_json::to_vec(value).unwrap()),
                }
            }
        }
    }
    seeds
}

#[test]
fn mutated_access_inputs_never_panic() {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state as usize
    };
    for _ in 0..256 {
        let length = next() % 300;
        let noise: Vec<u8> = (0..length).map(|_| next() as u8).collect();
        net_access::conformance::fuzz(&noise);
    }
    for seed in seeds() {
        net_access::conformance::fuzz(&seed);
        if seed.is_empty() {
            continue;
        }
        let rounds = if seed.len() > 4000 { 6 } else { 24 };
        for _ in 0..rounds {
            let mut mutated = seed.clone();
            let at = next() % mutated.len();
            match next() % 3 {
                0 => mutated[at] ^= 1 << (next() % 8),
                1 => mutated.truncate(at),
                _ => mutated[at] = b'9',
            }
            net_access::conformance::fuzz(&mutated);
        }
    }
}
