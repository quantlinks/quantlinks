// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-release`: reproducible release tooling for the quantlinks workspace.
//!
//! Provides deterministic CycloneDX 1.5 SBOM generation from `cargo metadata`,
//! signed release manifest assembly/verification over `net-update`'s CNSA 2.0
//! ML-DSA-87 + LMS/XMSS path, durable offline/HSM one-time key-index handling,
//! and the localized static documentation site/reference pipeline.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::case_sensitive_file_extension_comparisons,
    clippy::chunks_exact_to_as_chunks,
    clippy::doc_markdown,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::literal_string_with_formatting_args,
    clippy::multiple_crate_versions,
    clippy::missing_errors_doc,
    clippy::missing_docs_in_private_items,
    clippy::option_if_let_else,
    clippy::similar_names,
    clippy::single_char_add_str,
    clippy::too_many_arguments,
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::indexing_slicing,
    clippy::items_after_statements,
    clippy::too_many_lines,
    clippy::format_push_string,
    clippy::missing_const_for_fn,
    clippy::shadow_unrelated,
    clippy::shadow_reuse,
    reason = "release/docs tooling groups commands by artifact role; path/schema iteration is bounds-checked; dependency duplicates are governed by cargo-deny"
)]

extern crate alloc;

pub mod access_docs;
pub mod docsgen;
pub mod error;
pub(crate) mod highlight;
pub mod offline;
pub mod release;
pub mod update_server;

pub use access_docs::generated_access_docs;
pub use docsgen::{
    DOC_PAGES, DOCS_SITE_LOCALES, DocPageSpec, REQUIRED_RUNBOOKS, REQUIRED_SITE_STRINGS,
    SiteLocale, build_docs_site, check_docs_site, generated_api_reference,
    generated_config_reference, generated_config_schema_json, markdown_to_html,
    validate_docs_assets, validate_site_locales, write_docs_site,
};
pub use error::ReleaseError;
pub use offline::{FileKeyIndex, IndexedOfflineSigner, KeyIndexState, OfflineHsmBackend};
pub use release::{
    TrustRootDocument, VerifiedRelease, assemble_signed_manifest, build_manifest, hex_decode,
    hex_encode, manifest_json, parse_channel, parse_manifest, parse_sbom, parse_signed_manifest,
    parse_stateful_scheme, sbom_from_cargo_metadata, sha384_bytes, sha384_hex,
    sign_manifest_with_hsm, signed_manifest_json, verify_release,
};
pub use update_server::{UpdateServer, UpdateServerStats};
