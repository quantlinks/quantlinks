// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-obs`: structured redacted logging, metrics registry, qlog sampling and
//! byte-budgeted rotation, opt-in OTLP export, and review-before-write support
//! bundles.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::indexing_slicing,
    clippy::missing_errors_doc,
    clippy::missing_docs_in_private_items,
    reason = "items are grouped by API role; bounded counters and fixed token scanning use checked/saturating arithmetic"
)]

extern crate alloc;

pub mod collector;
pub mod error;
pub mod host;
pub mod metrics;
pub mod pipeline;
pub mod qlog;
pub mod redaction;
pub mod support;

pub use collector::{
    CollectorConfig, DEFAULT_MAX_COLLECTOR_BODY_BYTES, MAX_COLLECTOR_HEADER_BYTES, ReceivedOtlp,
    TelemetryCollector,
};
pub use error::ObsError;
pub use host::collect_host_metrics;
pub use metrics::{MetricKind, MetricSample, MetricValue, MetricsRegistry};
pub use pipeline::{
    ExportOutcome, HttpOtlpTransport, ObservabilityConfig, ObservabilityPipeline, OtlpTransport,
    RecordingTransport, TelemetryMode,
};
pub use qlog::{
    QlogAnomaly, QlogPushOutcome, QlogRecord, QlogRetention, QlogStore, QlogStoreConfig,
    snapshot_for_insta,
};
pub use redaction::{
    LogLevel, LogRecord, RedactionClass, RedactionSummary, Redactor, contains_unredacted_sensitive,
    redact_text,
};
pub use support::{
    ApprovedSupportBundle, SupportArtifact, SupportBundleDraft, SupportBundlePreview,
};
