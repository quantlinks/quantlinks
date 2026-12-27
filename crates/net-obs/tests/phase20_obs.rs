// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 20 observability tests: redaction denylist, support-bundle review
//! before write, telemetry-disabled end-to-end operation, opt-in OTLP export,
//! metrics families, and qlog byte-budget sampling/rotation.

#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::items_after_statements,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::shadow_unrelated,
    clippy::missing_docs_in_private_items,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic redaction/metrics/qlog/support-bundle fixtures"
)]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use std::path::PathBuf;

use net_obs::{
    ExportOutcome, LogLevel, LogRecord, MetricKind, MetricsRegistry, ObsError, ObservabilityConfig,
    ObservabilityPipeline, OtlpTransport, QlogAnomaly, QlogPushOutcome, QlogRecord, QlogStore,
    QlogStoreConfig, RecordingTransport, RedactionClass, Redactor, SupportArtifact,
    SupportBundleDraft, TelemetryMode, contains_unredacted_sensitive, redact_text,
};

fn fields(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for (key, value) in entries {
        let _previous = map.insert(String::from(*key), String::from(*value));
    }
    map
}

fn test_pem_block(body: &str) -> String {
    format!(
        "-----BEGIN {}PRIVATE KEY-----\n{body}\n-----END {}PRIVATE KEY-----",
        "", ""
    )
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("quantlinks-p20-obs-{}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn redaction_denylist_blocks_keys_tokens_plaintext_and_peer_addresses() {
    let pem = test_pem_block("MIIEvQIBADANBgkqhkiG9w0BAQEFAASC");
    let record = LogRecord::new(
        10,
        LogLevel::Info,
        "node",
        "peer 192.168.1.10 connected from 2001:db8::1 via aa:bb:cc:dd:ee:ff token=secret-token-value Bearer launch-secret",
        fields(&[
            ("private_key", "key-material-secret"),
            ("seed", "seed-material"),
            ("bearer_token", "token-value"),
            ("authorization", "Bearer abc"),
            ("cookie", "session=cookie-secret"),
            ("payload", "plaintext-message"),
            ("peer_id", "peer-1234"),
            ("remote_addr", "10.0.0.2:4433"),
            ("did", "did:key:z6MkPeer"),
            ("airtime_ms", "100"),
        ]),
    );
    let (sanitized, summary) = Redactor::new().redact_log(&record);
    let serialized = format!("{sanitized:?}");
    for forbidden in [
        "key-material-secret",
        "seed-material",
        "token-value",
        "cookie-secret",
        "plaintext-message",
        "peer-1234",
        "10.0.0.2",
        "did:key:z6MkPeer",
        "192.168.1.10",
        "2001:db8::1",
        "aa:bb:cc:dd:ee:ff",
        "secret-token-value",
        "launch-secret",
    ] {
        assert!(
            !serialized.contains(forbidden),
            "leaked {forbidden}: {serialized}"
        );
    }
    assert_eq!(sanitized.fields["private_key"], "[REDACTED:key_material]");
    assert_eq!(sanitized.fields["bearer_token"], "[REDACTED:session_token]");
    assert_eq!(sanitized.fields["payload"], "[REDACTED:plaintext_payload]");
    assert_eq!(sanitized.fields["peer_id"], "[REDACTED:peer_address]");
    assert_eq!(sanitized.fields["airtime_ms"], "100");
    assert!(summary.occurrences[&RedactionClass::KeyMaterial] >= 2);
    assert!(summary.occurrences[&RedactionClass::SessionToken] >= 3);
    assert!(summary.occurrences[&RedactionClass::PlaintextPayload] >= 1);
    assert!(summary.occurrences[&RedactionClass::PeerAddress] >= 4);
    assert!(!contains_unredacted_sensitive(&serialized));

    let redacted_pem = redact_text(&pem);
    assert_eq!(redacted_pem, "[REDACTED:key_material]");
    assert!(!redacted_pem.contains("MIIEvQ"));
    let metadata = redact_text("airtime_ms=250 bytes=1024 queue_depth=3");
    assert_eq!(metadata, "airtime_ms=250 bytes=1024 queue_depth=3");
    assert!(!contains_unredacted_sensitive(&metadata));
    assert!(contains_unredacted_sensitive("peer 192.0.2.5"));
    assert!(contains_unredacted_sensitive("did:key:z6MkSomething"));
}

#[test]
fn support_bundle_requires_review_approval_and_redacts_before_write() {
    let artifacts = vec![
        SupportArtifact::new(
            "logs.txt",
            "text/plain",
            "peer=203.0.113.9 token=super-secret Bearer another-secret airtime_ms=50",
        ),
        SupportArtifact::new(
            "ledger.csv",
            "text/csv",
            "interface,parcel,bytes,airtime_ms\nlora0,parcel-1,1200,300",
        ),
        SupportArtifact::new(
            "qlog.json",
            "application/json",
            "{\"event\":\"path_migration\",\"peer\":\"198.51.100.7\",\"airtime_ms\":75}",
        ),
    ];
    let draft = SupportBundleDraft::assemble(&artifacts).unwrap();
    let counts = draft.redaction_counts();
    assert!(
        counts
            .get(&RedactionClass::PeerAddress)
            .copied()
            .unwrap_or(0)
            >= 2,
        "redaction counts: {counts:?}"
    );
    let preview = draft.review().unwrap();
    assert!(preview.ready_for_approval);
    assert_eq!(preview.artifact_names.len(), 3);
    assert_eq!(preview.digest_hex.len(), 96);
    assert!(preview.redactions.total_occurrences() > 0);

    let approved = draft.approve("reviewer@example", 1_234).unwrap();
    assert_eq!(approved.reviewer(), "reviewer@example");
    assert_eq!(approved.approved_at_ms(), 1_234);
    let dir = temp_dir("bundle");
    let written = approved.write_to_dir(&dir).unwrap();
    assert_eq!(written, dir);
    let logs = std::fs::read_to_string(dir.join("logs.txt")).unwrap();
    assert!(!logs.contains("203.0.113.9"));
    assert!(!logs.contains("super-secret"));
    assert!(!logs.contains("another-secret"));
    assert!(logs.contains("airtime_ms=50"));
    let ledger = std::fs::read_to_string(dir.join("ledger.csv")).unwrap();
    assert!(ledger.contains("1200,300"));
    let qlog = std::fs::read_to_string(dir.join("qlog.json")).unwrap();
    assert!(!qlog.contains("198.51.100.7"));
    assert!(qlog.contains("75"));
    let manifest = std::fs::read_to_string(dir.join("bundle-manifest.json")).unwrap();
    assert!(manifest.contains("reviewer@example"));
    assert!(manifest.contains(&approved.digest_hex()));
    match std::fs::remove_dir_all(dir) {
        Ok(()) => {}
        Err(_error) => {}
    }

    assert!(
        SupportBundleDraft::assemble(&[SupportArtifact::new(
            "../escape.txt",
            "text/plain",
            "hello"
        )])
        .is_err()
    );
}

#[test]
fn telemetry_disabled_end_to_end_remains_fully_functional() {
    let qlog = QlogStore::new(QlogStoreConfig::new(4_096, 1).unwrap());
    let mut pipeline = ObservabilityPipeline::new(ObservabilityConfig::disabled(), qlog);
    assert!(!pipeline.telemetry_enabled());
    assert_eq!(pipeline.otlp_endpoint(), None);
    assert_eq!(
        pipeline.config_telemetry_for_test(),
        TelemetryMode::Disabled
    );

    {
        let metrics = pipeline.metrics_mut();
        metrics.observe_path("path-1", 25, 10, 1_000_000);
        metrics.observe_pq_handshake_latency_ms(30);
        metrics.observe_suite_status(1, "active", true);
        metrics.observe_contact_window_utilization(750);
        metrics.observe_media("media-1", 900, 875);
        metrics.observe_plugin("plugin-1", 250, 2_048, 500);
        metrics.observe_update_health(true);
        metrics.observe_airtime_ledger("lora0", 1_200, 300, 100);
    }
    assert!(pipeline.metrics().len() >= 12);
    pipeline.log(
        50,
        LogLevel::Warn,
        "daemon",
        "endpoint 192.0.2.8 changed",
        fields(&[("token", "log-secret"), ("path", "path-1")]),
    );
    assert_eq!(pipeline.logs().len(), 1);
    let logged = format!("{:?}", pipeline.logs());
    assert!(!logged.contains("log-secret"));
    assert!(!logged.contains("192.0.2.8"));

    let record = QlogRecord::new(
        1,
        60,
        "path_migration",
        Some(QlogAnomaly::PathMigration),
        fields(&[("peer", "198.51.100.5"), ("duration_ms", "12")]),
    );
    let outcome = pipeline.qlog_mut().push(record).unwrap();
    assert!(matches!(outcome, QlogPushOutcome::Retained { .. }));
    assert_eq!(pipeline.qlog().retention().retained_records, 1);
    let snapshot = pipeline.qlog().snapshot_json();
    assert!(!snapshot.contains("198.51.100.5"));
    assert!(snapshot.contains("duration_ms"));

    let mut transport = RecordingTransport::default();
    assert_eq!(
        pipeline.export_otlp(&mut transport).unwrap(),
        ExportOutcome::Disabled
    );
    assert!(transport.sends.is_empty());
    assert!(pipeline.diagnostics_line().contains("telemetry=disabled"));

    // Support bundles still assemble/approve while telemetry is disabled.
    let draft = SupportBundleDraft::assemble(&[SupportArtifact::new(
        "metrics.txt",
        "text/plain",
        "airtime_tx_ms 300\npeer 192.0.2.8",
    )])
    .unwrap();
    assert!(draft.approve("reviewer", 1).is_ok());
    assert!(ObservabilityConfig::otlp("").is_err());
}

#[test]
fn opt_in_otlp_export_sends_only_redacted_payload() {
    let config = ObservabilityConfig::otlp("https://collector.example/v1/otlp").unwrap();
    let qlog = QlogStore::new(QlogStoreConfig::new(2_048, 1).unwrap());
    let mut pipeline = ObservabilityPipeline::new(config, qlog);
    assert!(pipeline.telemetry_enabled());
    pipeline
        .metrics_mut()
        .observe_airtime_ledger("lora0", 100, 50, 20);
    pipeline.log(
        1,
        LogLevel::Info,
        "sync",
        "Bearer embedded-secret peer 192.0.2.7",
        BTreeMap::new(),
    );
    struct Capture {
        payloads: Vec<Vec<u8>>,
        endpoints: Vec<String>,
    }
    impl OtlpTransport for Capture {
        fn send(&mut self, endpoint: &str, payload: &[u8]) -> Result<(), ObsError> {
            self.endpoints.push(String::from(endpoint));
            self.payloads.push(payload.to_vec());
            Ok(())
        }
    }
    let mut capture = Capture {
        payloads: Vec::new(),
        endpoints: Vec::new(),
    };
    let outcome = pipeline.export_otlp(&mut capture).unwrap();
    assert!(matches!(outcome, ExportOutcome::Exported { .. }));
    assert_eq!(
        capture.endpoints,
        vec![String::from("https://collector.example/v1/otlp")]
    );
    assert_eq!(capture.payloads.len(), 1);
    let text = String::from_utf8_lossy(&capture.payloads[0]);
    assert!(!text.contains("embedded-secret"));
    assert!(!text.contains("192.0.2.7"));
    assert!(text.contains("airtime_tx_bytes"));
}

#[test]
fn qlog_sampling_anomaly_retention_and_budget_rotation() {
    let mut store = QlogStore::new(QlogStoreConfig::new(500, 2).unwrap());
    for sequence in 1..=30_u64 {
        let record = QlogRecord::new(
            sequence,
            sequence.saturating_mul(10),
            "path_metric",
            None,
            fields(&[("path", "path-1"), ("rtt_ms", "20")]),
        );
        let _outcome = store.push(record).unwrap();
    }
    let retention = store.retention();
    assert_eq!(retention.sampled_out, 15);
    assert!(retention.retained_records > 0 && retention.retained_records <= 15);
    assert!(retention.retained_bytes <= 500);
    assert!(store.snapshot_bytes().len() <= 500);

    let anomaly = QlogRecord::new(
        31,
        310,
        "handshake_failure",
        Some(QlogAnomaly::HandshakeFailure),
        fields(&[("reason", "timeout"), ("peer", "192.0.2.44")]),
    );
    let outcome = store.push(anomaly).unwrap();
    assert!(matches!(outcome, QlogPushOutcome::Retained { .. }));
    let records = store.records();
    assert!(records.iter().any(|record| record.sequence == 31));
    assert!(
        records
            .iter()
            .any(|record| record.anomaly == Some(QlogAnomaly::HandshakeFailure))
    );
    assert!(store.retention().retained_bytes <= 500);
    assert!(store.records().iter().all(|record| {
        record
            .fields
            .values()
            .all(|value| !value.contains("192.0.2.44"))
    }));
    assert!(store.retention().dropped > 0);
    assert!(!store.snapshot_json().is_empty());

    let congestion = QlogRecord::new(
        32,
        320,
        "congestion_collapse",
        Some(QlogAnomaly::CongestionCollapse),
        fields(&[("path", "path-9"), ("queue", "64")]),
    );
    assert!(matches!(
        store.push(congestion).unwrap(),
        QlogPushOutcome::Retained { .. } | QlogPushOutcome::DroppedTooLarge
    ));
    assert!(
        store
            .records()
            .iter()
            .any(|record| record.anomaly == Some(QlogAnomaly::CongestionCollapse))
    );

    // A single record larger than the whole budget is rejected.
    let tiny = QlogStoreConfig::new(64, 1).unwrap();
    let mut tiny_store = QlogStore::new(tiny);
    assert_eq!(
        tiny_store
            .push(QlogRecord::new(
                1,
                1,
                "path_migration",
                Some(QlogAnomaly::PathMigration),
                fields(&[("detail", "x".repeat(200).as_str())]),
            ))
            .unwrap(),
        QlogPushOutcome::DroppedTooLarge
    );
    assert_eq!(tiny_store.retention().retained_bytes, 0);
}

#[test]
fn metrics_registry_covers_all_required_metric_families() {
    let mut metrics = MetricsRegistry::new();
    assert!(metrics.is_empty());
    metrics.observe_path("p", 12, 5, 2_000_000);
    metrics.observe_pq_handshake_latency_ms(12);
    metrics.observe_pq_handshake_latency_ms(900);
    metrics.observe_suite_status(1, "active", true);
    metrics.observe_contact_window_utilization(500);
    metrics.observe_media("m", 800, 900);
    metrics.observe_plugin("plugin", 100, 1024, 50);
    metrics.observe_update_health(false);
    metrics.observe_airtime_ledger("lora0", 2048, 512, 250);
    let not_empty = !metrics.is_empty();
    assert!(not_empty);
    let snapshot = metrics.snapshot();
    for name in [
        "path_rtt_ms",
        "path_loss_permille",
        "path_throughput_bps",
        "pq_handshake_latency_ms",
        "suite_status_accepted",
        "contact_window_utilization_permille",
        "media_mos_permille",
        "media_delivery_permille",
        "plugin_cpu_permille",
        "plugin_memory_bytes",
        "plugin_fuel_used",
        "update_health",
        "airtime_tx_bytes",
        "airtime_tx_ms",
        "airtime_duty_cycle_permille",
    ] {
        assert!(
            snapshot.iter().any(|sample| sample.name == name),
            "missing metric {name}"
        );
    }
    assert!(
        snapshot
            .iter()
            .any(|sample| sample.kind == MetricKind::Histogram)
    );
}

trait PipelineTestExt {
    fn config_telemetry_for_test(&self) -> TelemetryMode;
}

impl PipelineTestExt for ObservabilityPipeline {
    fn config_telemetry_for_test(&self) -> TelemetryMode {
        if self.telemetry_enabled() {
            TelemetryMode::Otlp {
                endpoint: self.otlp_endpoint().unwrap_or("").to_string(),
            }
        } else {
            TelemetryMode::Disabled
        }
    }
}

#[test]
fn qlog_snapshot_integration_hook_matches_insta_snapshot() {
    let mut store = QlogStore::new(QlogStoreConfig::new(4_096, 1).unwrap());
    for (sequence, event, anomaly) in [
        (1_u64, "path_added", None),
        (2, "path_migrated", Some(QlogAnomaly::PathMigration)),
        (3, "handshake_failed", Some(QlogAnomaly::HandshakeFailure)),
    ] {
        let _outcome = store
            .push(QlogRecord::new(
                sequence,
                sequence.saturating_mul(10),
                event,
                anomaly,
                fields(&[("path_id", "1")]),
            ))
            .unwrap();
    }
    let snapshot = store.snapshot_json();
    insta::assert_snapshot!("qlog_anomaly_snapshot", snapshot);
}

#[test]
fn redaction_never_leaks_in_generated_corpus() {
    let decoded_pem = test_pem_block("ABCXYZ");
    let secrets = [
        decoded_pem.as_str(),
        "peer=198.51.100.44",
        "2001:db8::42",
        "aa:bb:cc:dd:ee:ff",
        "did:key:z6MkSecret",
        "Bearer synthetic-token-value",
        "token=another-secret-token",
        "payload=private plaintext body",
        "private_key=raw-key-seed",
    ];
    for iteration in 0_u32..64 {
        let size = usize::try_from((iteration % 7).saturating_add(1)).unwrap_or(1);
        let mut text = String::new();
        for offset in 0..size {
            let index =
                usize::try_from((iteration + u32::try_from(offset).unwrap_or(0)) % 9).unwrap_or(0);
            text.push_str(secrets[index]);
            text.push(' ');
        }
        text.push_str("airtime_ms=42");
        let mut map = BTreeMap::new();
        let _previous = map.insert(String::from("token"), format!("token-{iteration}"));
        let _previous = map.insert(String::from("peer_id"), format!("peer-{iteration}"));
        let _previous = map.insert(String::from("airtime_ms"), String::from("42"));
        let record = LogRecord::new(1, LogLevel::Info, "fuzz", &text, map);
        let (sanitized, _summary) = Redactor::new().redact_log(&record);
        let rendered = format!("{sanitized:?}");
        for forbidden in [
            "ABCXYZ",
            "198.51.100.44",
            "2001:db8::42",
            "aa:bb:cc:dd:ee:ff",
            "did:key:z6MkSecret",
            "synthetic-token-value",
            "another-secret-token",
            "private plaintext body",
            "raw-key-seed",
            &format!("token-{iteration}"),
            &format!("peer-{iteration}"),
        ] {
            assert!(
                !rendered.contains(forbidden),
                "iteration {iteration} leaked {forbidden}"
            );
        }
        assert!(rendered.contains("airtime_ms"));
        let draft = SupportBundleDraft::assemble(&[SupportArtifact::new(
            "logs.txt",
            "text/plain",
            &rendered,
        )])
        .unwrap();
        let approved = draft
            .approve("fuzz-reviewer", u64::from(iteration))
            .unwrap();
        assert_eq!(approved.reviewer(), "fuzz-reviewer");
    }
}

#[test]
fn collector_and_host_metrics_endpoints_report_structured_diagnostics() {
    use core::net::SocketAddr;
    use core::time::Duration;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    use net_obs::{CollectorConfig, TelemetryCollector, collect_host_metrics};

    let metrics = collect_host_metrics("test-process");
    assert!(metrics.iter().any(|m| m.name == "host_cpu_count"));
    assert!(metrics.iter().any(|m| m.name == "host_memory_total_bytes"));
    assert!(metrics.iter().any(|m| m.name == "process_pid"));

    let collector =
        TelemetryCollector::bind("127.0.0.1:0".parse().unwrap(), CollectorConfig::default())
            .unwrap();
    let addr = collector.local_addr().unwrap();
    let thread = std::thread::spawn(move || collector.serve_n(2).unwrap());
    let request = |addr: SocketAddr, path: &str| -> String {
        let mut stream = TcpStream::connect(addr).unwrap();
        let _timeout = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let raw = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
        stream.write_all(raw.as_bytes()).unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    };
    let health = request(addr, "/healthz");
    assert!(health.starts_with("HTTP/1.1 200"), "{health}");
    assert!(health.contains("\"role\":\"telemetry-collector\""));
    assert!(health.contains("\"received\":0"));
    let metrics_response = request(addr, "/metrics");
    assert!(metrics_response.starts_with("HTTP/1.1 200"));
    assert!(metrics_response.contains("\"max_body_bytes\""));
    assert!(metrics_response.contains("host_cpu_count"));
    thread.join().unwrap();
}
