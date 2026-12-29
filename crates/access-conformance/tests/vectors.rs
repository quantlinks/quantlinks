// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Vector conformance and independence.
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

use std::path::Path;

#[test]
fn published_vectors_pass() {
    let bytes = include_bytes!("../../../docs/vectors/access-v2.json");
    if let Err(error) = access_conformance::vectors::check(bytes) {
        panic!("{error}");
    }
}

#[test]
fn shares_only_crypto_with_the_implementation() {
    let manifest = include_str!("../Cargo.toml");
    let shared: Vec<&str> = manifest
        .lines()
        .filter(|l| l.contains("path = \".."))
        .collect();
    assert_eq!(shared.len(), 1);
    assert!(shared[0].starts_with("net-crypto "));
    for entry in std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("src")).unwrap() {
        let source = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        assert!(!source.contains("../net-access") && !source.contains("net_access"));
    }
}

#[test]
fn every_domain_used_is_published() {
    let known = access_conformance::schema()
        .registry("domains")
        .as_array()
        .unwrap();
    for entry in std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("src")).unwrap() {
        let source = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        for literal in source.split('"').skip(1).step_by(2) {
            if (literal.starts_with("integration.") || literal.starts_with("access."))
                && matches!(literal.rsplit('.').next(), Some("v1" | "v2"))
            {
                let full = format!("quantlinks.{literal}");
                assert!(known.iter().any(|d| d == &full), "{full}");
            }
        }
    }
}
