//! Observability pipeline wiring redacted logs, metrics, qlog, opt-in OTLP
//! export, and telemetry-disabled operation.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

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

/// Combined observability pipeline.
pub struct ObservabilityPipeline {
    /// Configuration (default telemetry disabled).
    config: ObservabilityConfig,
    /// Metrics registry.
    metrics: MetricsRegistry,
    /// Redacted structured logs.
    logs: Vec<LogRecord>,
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
            logs: Vec::new(),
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
            let _removed = self.logs.remove(0);
        }
        self.logs.push(sanitized);
        self.logs.last().unwrap_or(&self.logs[0])
    }

    /// Returns redacted logs.
    #[must_use]
    pub fn logs(&self) -> &[LogRecord] {
        &self.logs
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
            logs: &self.logs,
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
