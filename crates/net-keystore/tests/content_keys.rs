// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Custody of ML-KEM content keys.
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

use net_keystore::{KeyClass, KeyStore, MemoryOsStore, SecretBytes, UnlockPolicy};

#[test]
fn content_keys_need_a_passphrase_and_never_sign() {
    let pass = SecretBytes::new(b"correct horse battery".to_vec());
    let mut store = KeyStore::open(MemoryOsStore::new(), UnlockPolicy::default()).unwrap();
    assert!(
        store
            .create_purpose_key("phone", KeyClass::ContentDevice, None, 1)
            .is_err()
    );
    store
        .create_purpose_key("phone", KeyClass::ContentDevice, Some(&pass), 1)
        .unwrap();
    store.create_node_key("node", 1).unwrap();
    let mut store = KeyStore::open(store.into_backend(), UnlockPolicy::default()).unwrap();
    assert!(store.content_keypair("phone", 2).is_err());
    assert!(
        store
            .unlock_key(
                "phone",
                Some(&SecretBytes::new(b"wrong passphrase".to_vec())),
                2
            )
            .is_err()
    );
    store.unlock_key("phone", Some(&pass), 2).unwrap();
    let held = store.content_keypair("phone", 3).unwrap();
    let public = held.public_key().as_bytes().to_vec();
    assert_eq!(store.public_key_bytes("phone").unwrap(), public);
    assert!(store.sign("phone", b"data", 3).is_err());
    assert!(store.signing_keypair("phone", 3).is_err());
    assert!(store.recovery_shares("phone", 2, 3, 3).is_err());
    store.rotate_key("phone", 4).unwrap();
    let rotated = store.public_key_bytes("phone").unwrap().to_vec();
    assert_ne!(rotated, public);
    store.lock("phone").unwrap();
    store.unlock_key("phone", Some(&pass), 5).unwrap();
    assert_eq!(
        store
            .content_keypair("phone", 6)
            .unwrap()
            .public_key()
            .as_bytes(),
        rotated
    );
    store.unlock_node_key("node", 6).unwrap();
    assert!(store.content_keypair("node", 6).is_err());
}
