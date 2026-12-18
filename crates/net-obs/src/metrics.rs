//! Structured metrics registry covering path, handshake, suite, contact-window,
//! media, plugin, update health, and airtime-ledger observations.

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

/// Histogram bucket upper bounds for post-quantum handshake latency (ms).
pub const PQ_HANDSHAKE_BUCKETS_MS: [u64; 7] = [10, 25, 50, 100, 250, 500, 1_000];

/// Metric value kind.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricKind {
    /// Monotonic counter.
    Counter,
    /// Gauge or point-in-time observation.
    Gauge,
    /// Histogram bucket count.
    Histogram,
}

/// Metric sample value.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricValue {
    /// Unsigned counter/gauge value.
    Unsigned(u64),
    /// Signed gauge value.
    Signed(i64),
}

impl MetricValue {
    /// Returns the unsigned value if this is an unsigned metric.
    #[must_use]
    pub const fn as_unsigned(self) -> Option<u64> {
        match self {
            Self::Unsigned(value) => Some(value),
            Self::Signed(_) => None,
        }
    }
}

/// One metric sample with labels.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetricSample {
    /// Metric name.
    pub name: String,
    /// Labels (for example path/interface/plugin identifiers).
    pub labels: BTreeMap<String, String>,
    /// Metric kind.
    pub kind: MetricKind,
    /// Sample value.
    pub value: MetricValue,
}

impl MetricSample {
    /// Creates a metric sample.
    #[must_use]
    pub fn new(
        name: &str,
        labels: BTreeMap<String, String>,
        kind: MetricKind,
        value: MetricValue,
    ) -> Self {
        Self {
            name: String::from(name),
            labels,
            kind,
            value,
        }
    }
}

/// In-memory metrics registry keyed by metric name and labels.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MetricsRegistry {
    /// Samples keyed by canonical name+labels key.
    samples: BTreeMap<String, MetricSample>,
}

impl MetricsRegistry {
    /// Creates an empty metrics registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns a sorted snapshot of all metric samples.
    #[must_use]
    pub fn snapshot(&self) -> Vec<MetricSample> {
        self.samples.values().cloned().collect()
    }

    /// Returns the number of unique series.
    #[must_use]
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    /// Returns whether no metric samples have been recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// Records per-path RTT, loss, and throughput.
    pub fn observe_path(
        &mut self,
        path_id: &str,
        rtt_ms: u64,
        loss_permille: u64,
        throughput_bps: u64,
    ) {
        let labels = labels(&[("path", path_id)]);
        self.set_gauge("path_rtt_ms", &labels, rtt_ms);
        self.set_gauge("path_loss_permille", &labels, loss_permille);
        self.set_gauge("path_throughput_bps", &labels, throughput_bps);
    }

    /// Records one PQ handshake latency observation into histograms.
    pub fn observe_pq_handshake_latency_ms(&mut self, latency_ms: u64) {
        for bucket in PQ_HANDSHAKE_BUCKETS_MS {
            if latency_ms <= bucket {
                let labels = labels(&[("le_ms", &bucket.to_string())]);
                self.increment("pq_handshake_latency_ms", &labels, 1);
                return;
            }
        }
        let labels = labels(&[("le_ms", "inf")]);
        self.increment("pq_handshake_latency_ms", &labels, 1);
    }

    /// Records suite lifecycle status (1 accepted, 0 not accepted).
    pub fn observe_suite_status(&mut self, suite_id: u16, state: &str, accepted: bool) {
        let labels = labels(&[("suite_id", &suite_id.to_string()), ("state", state)]);
        self.set_gauge("suite_status_accepted", &labels, u64::from(accepted));
    }

    /// Records contact-window airtime/utilization in permille.
    pub fn observe_contact_window_utilization(&mut self, utilization_permille: u16) {
        let labels = labels(&[("window", "active")]);
        self.set_gauge(
            "contact_window_utilization_permille",
            &labels,
            u64::from(utilization_permille),
        );
    }

    /// Records media MOS and delivery metrics in permille.
    pub fn observe_media(&mut self, session_id: &str, mos_permille: u16, delivery_permille: u16) {
        let labels = labels(&[("session", session_id)]);
        self.set_gauge("media_mos_permille", &labels, u64::from(mos_permille));
        self.set_gauge(
            "media_delivery_permille",
            &labels,
            u64::from(delivery_permille),
        );
    }

    /// Records plugin CPU, memory, and fuel usage.
    pub fn observe_plugin(
        &mut self,
        plugin_id: &str,
        cpu_permille: u16,
        memory_bytes: u64,
        fuel_used: u64,
    ) {
        let labels = labels(&[("plugin", plugin_id)]);
        self.set_gauge("plugin_cpu_permille", &labels, u64::from(cpu_permille));
        self.set_gauge("plugin_memory_bytes", &labels, memory_bytes);
        self.set_gauge("plugin_fuel_used", &labels, fuel_used);
    }

    /// Records update health (1 = healthy, 0 = unhealthy/failed).
    pub fn observe_update_health(&mut self, healthy: bool) {
        let labels = labels(&[("component", "updater")]);
        self.set_gauge("update_health", &labels, u64::from(healthy));
    }

    /// Records airtime-ledger totals for an interface.
    pub fn observe_airtime_ledger(
        &mut self,
        interface: &str,
        tx_bytes: u64,
        airtime_ms: u64,
        duty_cycle_permille: u16,
    ) {
        let labels = labels(&[("interface", interface)]);
        self.set_counter("airtime_tx_bytes", &labels, tx_bytes);
        self.set_counter("airtime_tx_ms", &labels, airtime_ms);
        self.set_gauge(
            "airtime_duty_cycle_permille",
            &labels,
            u64::from(duty_cycle_permille),
        );
    }

    /// Sets an unsigned gauge sample.
    fn set_gauge(&mut self, name: &str, labels: &BTreeMap<String, String>, value: u64) {
        self.insert(
            name,
            labels,
            MetricKind::Gauge,
            MetricValue::Unsigned(value),
        );
    }

    /// Sets an unsigned counter sample.
    fn set_counter(&mut self, name: &str, labels: &BTreeMap<String, String>, value: u64) {
        self.insert(
            name,
            labels,
            MetricKind::Counter,
            MetricValue::Unsigned(value),
        );
    }

    /// Increments an unsigned counter or histogram bucket.
    fn increment(&mut self, name: &str, labels: &BTreeMap<String, String>, amount: u64) {
        let key = series_key(name, labels);
        let current = self
            .samples
            .get(&key)
            .and_then(|sample| sample.value.as_unsigned())
            .unwrap_or(0);
        let kind = if name.contains("latency") {
            MetricKind::Histogram
        } else {
            MetricKind::Counter
        };
        self.samples.insert(
            key,
            MetricSample::new(
                name,
                labels.clone(),
                kind,
                MetricValue::Unsigned(current.saturating_add(amount)),
            ),
        );
    }

    /// Inserts a sample into the registry.
    fn insert(
        &mut self,
        name: &str,
        labels: &BTreeMap<String, String>,
        kind: MetricKind,
        value: MetricValue,
    ) {
        let key = series_key(name, labels);
        self.samples
            .insert(key, MetricSample::new(name, labels.clone(), kind, value));
    }
}

/// Builds a label map from borrowed key/value slices.
fn labels(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for (key, value) in entries {
        let _previous = map.insert((*key).to_string(), (*value).to_string());
    }
    map
}

/// Builds a canonical series key from metric name and sorted labels.
fn series_key(name: &str, labels: &BTreeMap<String, String>) -> String {
    let mut key = String::from(name);
    for (label, value) in labels {
        key.push('{');
        key.push_str(label);
        key.push('=');
        key.push_str(value);
        key.push('}');
    }
    key
}
