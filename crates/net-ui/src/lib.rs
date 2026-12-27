// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-ui`: shared control-plane frontend bundle, strict loopback web bridge,
//! versioned in-app documentation, locale catalog validation, ICU4X
//! normalization/collation, and Tauri v2 desktop shell configuration.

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
    clippy::integer_division_remainder_used,
    clippy::items_after_statements,
    clippy::shadow_unrelated,
    clippy::shadow_reuse,
    clippy::too_many_lines,
    clippy::format_push_string,
    reason = "UI bridge formats deterministic JSON/diagnostics; dependency duplicates are governed by cargo-deny; translated catalog parsing reports structured errors"
)]

extern crate alloc;

pub mod bundle;
pub mod docs;
pub mod locale;
pub mod locale_check;
pub mod web;

pub use bundle::{
    EmbeddedAsset, WEB_CSP, app_css, app_js, assets, find_asset, index_html, security_headers,
    security_headers_static,
};
pub use docs::{
    DOCS_VERSION, DocSection, REQUIRED_DOC_ANCHORS, UI_GUIDE_MARKDOWN, help_deep_link,
    parse_sections, sections, validate_sections, version as docs_version,
};
pub use locale::{
    ALL_LOCALES, LOCALE_DESCRIPTORS, LineBreakMode, LocaleDescriptor, LocaleError, TextDirection,
    collate, find_locale, is_supported_locale, normalize_for_display, sort_labels,
};
pub use locale_check::{
    ALL_LOCALES as ALL_CATALOG_LOCALES, CatalogSummary, MACHINE_TRANSLATION_MARKER,
    extract_placeholders, parse_catalog, validate_catalogs,
};
pub use web::{
    DiagnosticProbe, HttpError, HttpRequest, HttpResponse, MAX_HTTP_REQUEST_BYTES,
    ShutdownResponse, WebApiBackend, WebAuthorizer, WebHandler, WebRequestMeta,
    dispatch_backend_call, parse_http_request, read_http_request, serve_connection,
    write_http_response,
};
