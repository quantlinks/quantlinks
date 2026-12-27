// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Observability pipeline wiring redacted logs, metrics, qlog, opt-in OTLP
//! export, and telemetry-disabled operation.

use alloc::collections::{BTreeMap, VecDeque};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::time::Duration;
use std::io::{Read, Write};
use std::net::TcpStream;

use serde::{Deserialize, Serialize};

use crate::error::ObsError;
use crate::metrics::{MetricSample, MetricsRegistry};
use crate::qlog::QlogStore;
use crate::redaction::{LogLevel, LogRecord, RedactionSummary, Redactor};

/// Telemetry export mode. Disabled is the default and requires no endpoint.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum TelemetryMode {
    /// Telemetry export disabled; product remains fully functional.
    #[default]
    Disabled,
    /// Operator opted into OTLP export to the configured endpoint.
    Otlp {
        /// Operator-chosen OTLP endpoint (never a built-in collector).
        endpoint: String,
    },
}

/// Observability configuration.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ObservabilityConfig {
    /// Telemetry mode; default is disabled.
    pub telemetry: TelemetryMode,
}

impl ObservabilityConfig {
    /// Creates a telemetry-disabled configuration.
    #[must_use]
    pub const fn disabled() -> Self {
        Self {
            telemetry: TelemetryMode::Disabled,
        }
    }

    /// Creates an opt-in OTLP configuration.
    ///
    /// # Errors
    ///
    /// Returns [`ObsError::InvalidConfig`] for an empty endpoint.
    pub fn otlp(endpoint: &str) -> Result<Self, ObsError> {
        let trimmed = endpoint.trim();
        if trimmed.is_empty() || trimmed.len() > 512 || trimmed.chars().any(char::is_control) {
            return Err(ObsError::InvalidConfig(String::from(
                "OTLP endpoint must be a non-empty bounded URL",
            )));
        }
        Ok(Self {
            telemetry: TelemetryMode::Otlp {
                endpoint: String::from(trimmed),
            },
        })
    }
}

/// Injected OTLP transport used by tests/embedders.
pub trait OtlpTransport {
    /// Sends one serialized OTLP payload to the endpoint.
    ///
    /// # Errors
    ///
    /// Returns [`ObsError::Export`] on transport failure.
    fn send(&mut self, endpoint: &str, payload: &[u8]) -> Result<(), ObsError>;
}

/// Recording OTLP transport for tests.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RecordingTransport {
    /// Recorded `(endpoint, payload_len)` sends.
    pub sends: Vec<(String, usize)>,
}

impl OtlpTransport for RecordingTransport {
    fn send(&mut self, endpoint: &str, payload: &[u8]) -> Result<(), ObsError> {
        self.sends.push((String::from(endpoint), payload.len()));
        Ok(())
    }
}

/// Result of attempting an OTLP export.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportOutcome {
    /// Telemetry disabled; nothing sent.
    Disabled,
    /// Telemetry exported to the configured endpoint.
    Exported {
        /// Endpoint used.
        endpoint: String,
        /// Serialized OTLP payload byte length.
        bytes: usize,
    },
}

/// OTLP JSON payload fragment.
#[derive(Debug, Serialize)]
struct OtlpPayload<'a> {
    /// Schema/resource hint.
    resource: &'static str,
    /// Metrics samples.
    metrics: &'a [MetricSample],
    /// Redacted log records.
    logs: &'a [LogRecord],
}

/// Minimal HTTP/1.1 OTLP/JSON transport for operator-chosen local collectors.
///
/// HTTPS requires a TLS client and is rejected with a typed export error; local
/// collectors on `http://127.0.0.1:*` are fully supported. The transport is
/// opt-in and only used when telemetry is enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HttpOtlpTransport {
    /// Socket connect/write/read timeout in milliseconds.
    timeout_ms: u64,
}

impl Default for HttpOtlpTransport {
    fn default() -> Self {
        Self { timeout_ms: 2_000 }
    }
}

impl HttpOtlpTransport {
    /// Creates an HTTP OTLP transport with a bounded timeout.
    ///
    /// # Errors
    ///
    /// Returns [`ObsError::InvalidConfig`] for zero timeout.
    pub fn new(timeout_ms: u64) -> Result<Self, ObsError> {
        if timeout_ms == 0 {
            return Err(ObsError::InvalidConfig(String::from(
                "OTLP transport timeout must be non-zero",
            )));
        }
        Ok(Self { timeout_ms })
    }

    /// Parses an `http://host[:port]/path` endpoint.
    fn parse_http_endpoint(endpoint: &str) -> Result<(String, String), ObsError> {
        let rest = endpoint.strip_prefix("http://").ok_or_else(|| {
            ObsError::Export(String::from(
                "OTLP HTTP transport requires an http:// endpoint",
            ))
        })?;
        let (authority, path) = rest
            .split_once('/')
            .map_or((rest, ""), |(authority, path)| (authority, path));
        if authority.is_empty() || authority.chars().any(char::is_whitespace) {
            return Err(ObsError::Export(String::from("invalid OTLP endpoint host")));
        }
        let host = http_connect_host(authority)?;
        let request_path = if path.is_empty() {
            String::from("/")
        } else {
            format!("/{path}")
        };
        Ok((host, request_path))
    }
}

/// Builds a `host:port` connect target, adding port 80 for bare hosts and `[ipv6]`.
fn http_connect_host(authority: &str) -> Result<String, ObsError> {
    if let Some(rest) = authority.strip_prefix('[') {
        let (inside, after) = rest
            .split_once(']')
            .ok_or_else(|| ObsError::Export(String::from("invalid OTLP endpoint host")))?;
        if inside.is_empty() {
            return Err(ObsError::Export(String::from("invalid OTLP endpoint host")));
        }
        if after.is_empty() {
            return Ok(format!("[{inside}]:80"));
        }
        let port = after
            .strip_prefix(':')
            .ok_or_else(|| ObsError::Export(String::from("invalid OTLP endpoint host")))?;
        if port.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(ObsError::Export(String::from("invalid OTLP endpoint host")));
        }
        return Ok(format!("[{inside}]:{port}"));
    }
    if let Some((host, port)) = authority.rsplit_once(':') {
        if host.is_empty()
            || port.is_empty()
            || host.contains(':')
            || !port.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(ObsError::Export(String::from("invalid OTLP endpoint host")));
        }
        return Ok(authority.to_string());
    }
    Ok(format!("{authority}:80"))
}

/// Parses the numeric HTTP status code from a status line.
fn http_status_code(status_line: &str) -> Option<u16> {
    let mut parts = status_line.split_whitespace();
    let version = parts.next()?;
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return None;
    }
    let code = parts.next()?;
    if code.len() != 3 || !code.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    code.parse().ok()
}

impl OtlpTransport for HttpOtlpTransport {
    fn send(&mut self, endpoint: &str, payload: &[u8]) -> Result<(), ObsError> {
        let (host, path) = Self::parse_http_endpoint(endpoint)?;
        let mut stream = TcpStream::connect(&host)
            .map_err(|error| ObsError::Export(format!("OTLP connect {host} failed: {error}")))?;
        let timeout = Duration::from_millis(self.timeout_ms);
        stream
            .set_read_timeout(Some(timeout))
            .map_err(|error| ObsError::Export(error.to_string()))?;
        stream
            .set_write_timeout(Some(timeout))
            .map_err(|error| ObsError::Export(error.to_string()))?;
        let request = format!(
            "POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            payload.len()
        );
        stream
            .write_all(request.as_bytes())
            .map_err(|error| ObsError::Export(error.to_string()))?;
        stream
            .write_all(payload)
            .map_err(|error| ObsError::Export(error.to_string()))?;
        stream
            .flush()
            .map_err(|error| ObsError::Export(error.to_string()))?;
        // Drain the bounded HTTP response so closing the socket does not leave
        // unread bytes (which can surface as a reset on Windows) and so the
        // server observes a clean close.
        let mut response = Vec::new();
        let mut chunk = [0_u8; 512];
        loop {
            let read = stream
                .read(&mut chunk)
                .map_err(|error| ObsError::Export(error.to_string()))?;
            if read == 0 {
                break;
            }
            let bytes = chunk.get(..read).unwrap_or(&[]);
            response.extend_from_slice(bytes);
            if response.len() >= 8_192 {
                break;
            }
        }
        let line = core::str::from_utf8(response.get(..response.len().min(256)).unwrap_or(&[]))
            .unwrap_or("")
            .lines()
            .next()
            .unwrap_or("");
        if http_status_code(line) != Some(200) {
            return Err(ObsError::Export(format!(
                "OTLP collector returned non-success status: {line}"
            )));
        }
        Ok(())
    }
}

/// Fallback record used only if the non-empty log ring is unexpectedly empty.
static EMPTY_LOG: LogRecord = LogRecord {
    timestamp_ms: 0,
    level: LogLevel::Info,
    target: String::new(),
    message: String::new(),
    fields: BTreeMap::new(),
};

/// Combined observability pipeline.
pub struct ObservabilityPipeline {
    /// Configuration (default telemetry disabled).
    config: ObservabilityConfig,
    /// Metrics registry.
    metrics: MetricsRegistry,
    /// Redacted structured logs retained in a bounded ring buffer.
    logs: VecDeque<LogRecord>,
    /// Budgeted qlog store.
    qlog: QlogStore,
    /// Redactor for logs and payloads.
    redactor: Redactor,
    /// Aggregate redaction counts.
    redactions: RedactionSummary,
}

impl core::fmt::Debug for ObservabilityPipeline {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ObservabilityPipeline")
            .field("config", &self.config)
            .field("metrics", &self.metrics.len())
            .field("logs", &self.logs.len())
            .field("qlog", &self.qlog.retention())
            .finish_non_exhaustive()
    }
}

impl ObservabilityPipeline {
    /// Creates a pipeline with default telemetry-disabled config.
    #[must_use]
    pub fn new(config: ObservabilityConfig, qlog: QlogStore) -> Self {
        Self {
            config,
            metrics: MetricsRegistry::new(),
            logs: VecDeque::new(),
            qlog,
            redactor: Redactor::new(),
            redactions: RedactionSummary::new(),
        }
    }

    /// Returns whether telemetry export is enabled.
    #[must_use]
    pub const fn telemetry_enabled(&self) -> bool {
        matches!(self.config.telemetry, TelemetryMode::Otlp { .. })
    }

    /// Returns configured OTLP endpoint when enabled.
    #[must_use]
    pub fn otlp_endpoint(&self) -> Option<&str> {
        match &self.config.telemetry {
            TelemetryMode::Otlp { endpoint } => Some(endpoint),
            TelemetryMode::Disabled => None,
        }
    }

    /// Returns mutable metrics registry.
    pub const fn metrics_mut(&mut self) -> &mut MetricsRegistry {
        &mut self.metrics
    }

    /// Returns metrics snapshot.
    #[must_use]
    pub fn metrics(&self) -> Vec<MetricSample> {
        self.metrics.snapshot()
    }

    /// Returns mutable qlog store.
    pub const fn qlog_mut(&mut self) -> &mut QlogStore {
        &mut self.qlog
    }

    /// Returns qlog store reference.
    #[must_use]
    pub const fn qlog(&self) -> &QlogStore {
        &self.qlog
    }

    /// Records a redacted structured log record.
    pub fn log(
        &mut self,
        timestamp_ms: u64,
        level: LogLevel,
        target: &str,
        message: &str,
        fields: BTreeMap<String, String>,
    ) -> &LogRecord {
        let raw = LogRecord::new(timestamp_ms, level, target, message, fields);
        let (sanitized, summary) = self.redactor.redact_log(&raw);
        self.redactions.merge(&summary);
        if self.logs.len() >= 4_096 {
            let _removed = self.logs.pop_front();
        }
        self.logs.push_back(sanitized);
        let records = self.logs.make_contiguous();
        records.last().unwrap_or(&EMPTY_LOG)
    }

    /// Returns redacted logs.
    ///
    /// The ring is kept contiguous after each mutation so callers can borrow a
    /// single slice without copying.
    #[must_use]
    pub fn logs(&self) -> &[LogRecord] {
        self.log_records()
    }

    /// Returns the contiguous view of retained log records.
    fn log_records(&self) -> &[LogRecord] {
        self.logs.as_slices().0
    }

    /// Returns aggregate redaction summary.
    #[must_use]
    pub const fn redaction_summary(&self) -> &RedactionSummary {
        &self.redactions
    }

    /// Exports metrics/logs over OTLP only when configured.
    ///
    /// # Errors
    ///
    /// Returns [`ObsError::Export`] if the enabled transport fails.
    pub fn export_otlp(
        &self,
        transport: &mut dyn OtlpTransport,
    ) -> Result<ExportOutcome, ObsError> {
        let TelemetryMode::Otlp { endpoint } = &self.config.telemetry else {
            return Ok(ExportOutcome::Disabled);
        };
        let payload = OtlpPayload {
            resource: "quantlinks.node",
            metrics: &self.metrics.snapshot(),
            logs: self.log_records(),
        };
        let bytes = serde_json::to_vec(&payload)
            .map_err(|error| ObsError::Serialization(error.to_string()))?;
        transport.send(endpoint, &bytes)?;
        Ok(ExportOutcome::Exported {
            endpoint: endpoint.clone(),
            bytes: bytes.len(),
        })
    }

    /// Redacts free text with the pipeline's redactor.
    #[must_use]
    pub fn redact_text(&self, text: &str) -> String {
        self.redactor.redact_text(text)
    }

    /// Formats a short diagnostics summary.
    #[must_use]
    pub fn diagnostics_line(&self) -> String {
        format!(
            "telemetry={} metrics={} logs={} qlog_records={}",
            if self.telemetry_enabled() {
                "otlp"
            } else {
                "disabled"
            },
            self.metrics.len(),
            self.logs.len(),
            self.qlog.retention().retained_records
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{HttpOtlpTransport, http_connect_host, http_status_code};

    #[test]
    fn parses_ipv6_default_port_and_strict_status() {
        assert_eq!(http_connect_host("[::1]").unwrap(), "[::1]:80");
        assert_eq!(
            HttpOtlpTransport::parse_http_endpoint("http://[::1]/v1/metrics").unwrap(),
            (String::from("[::1]:80"), String::from("/v1/metrics"))
        );
        assert_eq!(http_status_code("HTTP/1.1 200 OK"), Some(200));
        assert_eq!(http_status_code("HTTP/1.1 204 No Content"), Some(204));
        assert_ne!(http_status_code("HTTP/1.1 1200 OK"), Some(200));
        assert_eq!(http_status_code("HTTP/1.1 2000 OK"), None);
    }

    #[test]
    fn log_ring_evicts_oldest_and_keeps_contiguous_order() {
        let mut pipeline = super::ObservabilityPipeline::new(
            super::ObservabilityConfig::disabled(),
            crate::qlog::QlogStore::new(crate::qlog::QlogStoreConfig::new(64, 1).unwrap()),
        );
        let mut last_timestamp = 0_u64;
        for timestamp in 0..4_097_u64 {
            let record = pipeline.log(
                timestamp,
                super::LogLevel::Info,
                "test",
                "message",
                super::BTreeMap::new(),
            );
            last_timestamp = record.timestamp_ms;
        }
        let logs = pipeline.logs();
        assert_eq!(logs.len(), 4_096);
        assert_eq!(logs.first().map(|record| record.timestamp_ms), Some(1));
        assert_eq!(logs.last().map(|record| record.timestamp_ms), Some(4_096));
        assert_eq!(last_timestamp, 4_096);
        assert!(
            logs.windows(2)
                .all(|pair| pair[0].timestamp_ms < pair[1].timestamp_ms)
        );
    }
}
