//! Observability hook points for daemon lifecycle, config, and emergency stop.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use std::sync::Mutex;

use net_obs::{
    LogLevel, MetricSample, ObservabilityPipeline, OtlpTransport, QlogRecord, QlogStore,
};

/// Diagnostics summary extracted from an observability sink.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObservabilityDiagnostics {
    /// Metric samples from the registry.
    pub metrics: Vec<MetricSample>,
    /// Number of redacted structured log records retained.
    pub log_count: usize,
    /// qlog retained record count.
    pub qlog_retained_records: u64,
    /// qlog retained bytes.
    pub qlog_retained_bytes: u64,
    /// qlog anomaly records observed.
    pub qlog_anomaly_records: u64,
    /// qlog sampled-out/dropped records.
    pub qlog_dropped: u64,
    /// Whether OTLP telemetry is enabled.
    pub telemetry_enabled: bool,
    /// Telemetry mode string (`disabled` or `otlp`).
    pub telemetry_mode: String,
    /// Configured OTLP endpoint when enabled.
    pub otlp_endpoint: Option<String>,
}

/// Structured daemon observability event.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObservabilityEvent {
    /// Daemon started and reconciled boot state.
    Started {
        /// Node role key.
        role: String,
        /// Whether journaled state was restored.
        restored_from_journal: bool,
    },
    /// Configuration plan/apply completed.
    ConfigApplied {
        /// New generation.
        generation: u64,
        /// Changed key count.
        changed_keys: usize,
    },
    /// Workload action completed.
    WorkloadAction {
        /// Workload identifier.
        workload_id: String,
        /// Requested action.
        action: String,
        /// Resulting state.
        state: String,
    },
    /// Emergency stop completed.
    EmergencyStop {
        /// Reason supplied by the operator.
        reason: String,
        /// Whether every emergency hook succeeded.
        all_ok: bool,
    },
    /// Doctor repair completed.
    DoctorRepair {
        /// Whether a journal was restored.
        restored_from_journal: bool,
        /// Orphan routes removed.
        orphan_routes_removed: usize,
    },
}

/// Sink for daemon observability hooks.
pub trait ObservabilityHook: Send {
    /// Records one observability event.
    fn on_event(&mut self, event: &ObservabilityEvent);
    /// Returns a diagnostics summary when supported by this sink.
    fn diagnostics(&self) -> ObservabilityDiagnostics {
        ObservabilityDiagnostics::default()
    }
}

/// No-op observability sink.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NoopObservability;

impl ObservabilityHook for NoopObservability {
    fn on_event(&mut self, _event: &ObservabilityEvent) {}
}

/// In-memory observability sink for tests and headless diagnostics.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MemoryObservability {
    /// Events recorded in order.
    events: Vec<ObservabilityEvent>,
}

impl MemoryObservability {
    /// Creates an empty recorder.
    #[must_use]
    pub const fn new() -> Self {
        Self { events: Vec::new() }
    }

    /// Returns recorded events.
    #[must_use]
    pub fn events(&self) -> &[ObservabilityEvent] {
        &self.events
    }
}

impl ObservabilityHook for MemoryObservability {
    fn on_event(&mut self, event: &ObservabilityEvent) {
        self.events.push(event.clone());
    }
}

impl fmt::Display for ObservabilityEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Started {
                role,
                restored_from_journal,
            } => write!(
                f,
                "started role={role} restored_from_journal={restored_from_journal}"
            ),
            Self::ConfigApplied {
                generation,
                changed_keys,
            } => write!(
                f,
                "config_applied generation={generation} changed_keys={changed_keys}"
            ),
            Self::WorkloadAction {
                workload_id,
                action,
                state,
            } => write!(
                f,
                "workload_action id={workload_id} action={action} state={state}"
            ),
            Self::EmergencyStop { reason, all_ok } => {
                write!(f, "emergency_stop reason={reason} all_ok={all_ok}")
            }
            Self::DoctorRepair {
                restored_from_journal,
                orphan_routes_removed,
            } => write!(
                f,
                "doctor_repair restored_from_journal={restored_from_journal} orphan_routes_removed={orphan_routes_removed}"
            ),
        }
    }
}

/// Observability hook bridge that writes daemon events into the redacting
/// `net-obs` pipeline and optionally exports OTLP over an injected transport.
pub struct ObservabilityBridge {
    /// Shared observability pipeline (metrics/logs/qlog).
    pipeline: Arc<Mutex<ObservabilityPipeline>>,
    /// Optional opt-in OTLP transport.
    transport: Option<Box<dyn OtlpTransport + Send>>,
}

impl fmt::Debug for ObservabilityBridge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ObservabilityBridge")
            .field("otlp_enabled", &self.transport.is_some())
            .finish_non_exhaustive()
    }
}

impl ObservabilityBridge {
    /// Builds a bridge over an existing observability pipeline without OTLP
    /// export (telemetry-disabled functionality).
    #[must_use]
    pub fn new(pipeline: ObservabilityPipeline) -> Self {
        Self {
            pipeline: Arc::new(Mutex::new(pipeline)),
            transport: None,
        }
    }

    /// Builds a bridge with an optional OTLP transport; each tracked event is
    /// exported only when the pipeline's telemetry mode is enabled.
    #[must_use]
    pub fn with_transport(
        pipeline: ObservabilityPipeline,
        transport: Box<dyn OtlpTransport + Send>,
    ) -> Self {
        Self {
            pipeline: Arc::new(Mutex::new(pipeline)),
            transport: Some(transport),
        }
    }

    /// Returns the shared pipeline handle for tests/diagnostics.
    #[must_use]
    pub fn pipeline_handle(&self) -> Arc<Mutex<ObservabilityPipeline>> {
        Arc::clone(&self.pipeline)
    }

    /// Records one event and performs opt-in export.
    fn record(&mut self, event: &ObservabilityEvent) {
        let Ok(mut pipeline) = self.pipeline.lock() else {
            return;
        };
        let timestamp_ms = match event {
            ObservabilityEvent::Started { .. } => 0,
            ObservabilityEvent::ConfigApplied { generation, .. } => *generation,
            ObservabilityEvent::WorkloadAction { .. } => 1,
            ObservabilityEvent::EmergencyStop { .. } => 2,
            ObservabilityEvent::DoctorRepair { .. } => 3,
        };
        let (level, message, fields): (LogLevel, String, BTreeMap<String, String>) = match event {
            ObservabilityEvent::Started {
                role,
                restored_from_journal,
            } => {
                let mut fields = BTreeMap::new();
                let _role = fields.insert(String::from("role"), role.clone());
                let _restored = fields.insert(
                    String::from("restored_from_journal"),
                    restored_from_journal.to_string(),
                );
                (LogLevel::Info, String::from("daemon started"), fields)
            }
            ObservabilityEvent::ConfigApplied {
                generation,
                changed_keys,
            } => {
                let mut fields = BTreeMap::new();
                let _generation = fields.insert(String::from("generation"), generation.to_string());
                let _changed =
                    fields.insert(String::from("changed_keys"), changed_keys.to_string());
                (
                    LogLevel::Info,
                    String::from("configuration applied"),
                    fields,
                )
            }
            ObservabilityEvent::WorkloadAction {
                workload_id,
                action,
                state,
            } => {
                let mut fields = BTreeMap::new();
                let _id = fields.insert(String::from("workload_id"), workload_id.clone());
                let _action = fields.insert(String::from("action"), action.clone());
                let _state = fields.insert(String::from("state"), state.clone());
                (LogLevel::Info, String::from("workload action"), fields)
            }
            ObservabilityEvent::EmergencyStop { reason, all_ok } => {
                let mut fields = BTreeMap::new();
                let _reason = fields.insert(String::from("reason"), reason.clone());
                let _ok = fields.insert(String::from("all_ok"), all_ok.to_string());
                (LogLevel::Warn, String::from("emergency stop"), fields)
            }
            ObservabilityEvent::DoctorRepair {
                restored_from_journal,
                orphan_routes_removed,
            } => {
                let mut fields = BTreeMap::new();
                let _restored = fields.insert(
                    String::from("restored_from_journal"),
                    restored_from_journal.to_string(),
                );
                let _orphans = fields.insert(
                    String::from("orphan_routes_removed"),
                    orphan_routes_removed.to_string(),
                );
                (LogLevel::Info, String::from("doctor repair"), fields)
            }
        };
        let _output = pipeline.log(timestamp_ms, level, "daemon", &message, fields);
        let sequence = u64::try_from(pipeline.logs().len()).unwrap_or(u64::MAX);
        let qlog_fields = BTreeMap::from([(String::from("event"), message)]);
        let qlog_record =
            QlogRecord::new(sequence, timestamp_ms, "daemon_event", None, qlog_fields);
        let _pushed = pipeline.qlog_mut().push(qlog_record);
        if let Some(transport) = self.transport.as_mut() {
            let _outcome = pipeline.export_otlp(transport.as_mut());
        }
    }
}

impl ObservabilityHook for ObservabilityBridge {
    fn on_event(&mut self, event: &ObservabilityEvent) {
        self.record(event);
    }

    fn diagnostics(&self) -> ObservabilityDiagnostics {
        let Ok(pipeline) = self.pipeline.lock() else {
            return ObservabilityDiagnostics::default();
        };
        let retention = pipeline.qlog().retention();
        ObservabilityDiagnostics {
            metrics: pipeline.metrics(),
            log_count: pipeline.logs().len(),
            qlog_retained_records: u64::try_from(retention.retained_records).unwrap_or(u64::MAX),
            qlog_retained_bytes: u64::try_from(retention.retained_bytes).unwrap_or(u64::MAX),
            qlog_anomaly_records: retention.anomaly_records,
            qlog_dropped: retention.dropped.saturating_add(retention.sampled_out),
            telemetry_enabled: pipeline.telemetry_enabled(),
            telemetry_mode: if pipeline.telemetry_enabled() {
                String::from("otlp")
            } else {
                String::from("disabled")
            },
            otlp_endpoint: pipeline.otlp_endpoint().map(String::from),
        }
    }
}

/// Returns the telemetry-disabled observability configuration.
#[must_use]
pub const fn observability_config_disabled() -> net_obs::ObservabilityConfig {
    net_obs::ObservabilityConfig::disabled()
}

/// Builds opt-in OTLP configuration from an endpoint URL.
///
/// # Errors
///
/// Returns a daemon invalid-configuration error for malformed endpoints.
pub fn observability_config_otlp(
    endpoint: &str,
) -> Result<net_obs::ObservabilityConfig, crate::error::DaemonError> {
    net_obs::ObservabilityConfig::otlp(endpoint)
        .map_err(|error| crate::error::DaemonError::InvalidConfig(error.to_string()))
}

/// Builds the default daemon observability pipeline.
///
/// # Errors
///
/// Returns an observability configuration error for invalid store settings.
pub fn default_observability_pipeline(
    config: net_obs::ObservabilityConfig,
) -> Result<ObservabilityPipeline, net_obs::ObsError> {
    let qlog = QlogStore::new(net_obs::QlogStoreConfig::new(1_048_576, 1)?);
    Ok(ObservabilityPipeline::new(config, qlog))
}
