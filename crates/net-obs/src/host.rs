// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Cross-platform host/process metrics collection backed by `sysinfo`.
#![allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::float_arithmetic,
    clippy::missing_docs_in_private_items,
    clippy::too_many_lines,
    reason = "sysinfo exposes CPU usage as f32 percent; values are clamped and converted to bounded integer permille for diagnostics"
)]

use alloc::collections::BTreeMap;
use alloc::string::ToString;
use alloc::vec::Vec;

use sysinfo::{Disks, Networks, Pid, ProcessesToUpdate, System};

use crate::metrics::{MetricKind, MetricSample, MetricValue};

/// Collects live host CPU, memory, disk, network, and current-process metrics.
///
/// The collector is best-effort: unavailable platform subsystems simply omit
/// their metric series rather than failing the diagnostics snapshot.
#[must_use]
pub fn collect_host_metrics(process_label: &str) -> Vec<MetricSample> {
    let mut samples = Vec::new();
    let Ok(mut system) = System::new() else {
        return samples;
    };
    system.refresh_memory();
    system.refresh_cpu_usage();
    let cpu_permille =
        u64::from((system.global_cpu_usage().clamp(0.0, 100.0) * 10.0).round() as u32);
    samples.push(sample(
        "host_cpu_usage_permille",
        &[],
        MetricKind::Gauge,
        cpu_permille,
    ));
    let cpu_count = u64::try_from(system.cpus().len()).unwrap_or(u64::MAX);
    samples.push(sample("host_cpu_count", &[], MetricKind::Gauge, cpu_count));
    samples.push(sample(
        "host_memory_total_bytes",
        &[],
        MetricKind::Gauge,
        system.total_memory(),
    ));
    samples.push(sample(
        "host_memory_used_bytes",
        &[],
        MetricKind::Gauge,
        system.used_memory(),
    ));
    samples.push(sample(
        "host_memory_available_bytes",
        &[],
        MetricKind::Gauge,
        system.available_memory(),
    ));
    samples.push(sample(
        "host_swap_total_bytes",
        &[],
        MetricKind::Gauge,
        system.total_swap(),
    ));
    samples.push(sample(
        "host_swap_used_bytes",
        &[],
        MetricKind::Gauge,
        system.used_swap(),
    ));

    let pid = Pid::from_u32(std::process::id());
    system.refresh_processes(ProcessesToUpdate::Some(&[pid]), false);
    if let Some(process) = system.process(pid) {
        let labels = [("process", process_label)];
        samples.push(sample(
            "process_pid",
            &labels,
            MetricKind::Gauge,
            u64::from(std::process::id()),
        ));
        samples.push(sample(
            "process_memory_bytes",
            &labels,
            MetricKind::Gauge,
            process.memory(),
        ));
        let process_cpu_permille =
            u64::from((process.cpu_usage().clamp(0.0, 100.0) * 10.0).round() as u32);
        samples.push(sample(
            "process_cpu_usage_permille",
            &labels,
            MetricKind::Gauge,
            process_cpu_permille,
        ));
    }

    if let Ok(disks) = Disks::new_with_refreshed_list() {
        for disk in &disks {
            let mount = disk.mount_point().to_string_lossy().to_string();
            let labels = [("mount", mount.as_str())];
            let total = disk.total_space();
            let available = disk.available_space();
            samples.push(sample(
                "host_disk_total_bytes",
                &labels,
                MetricKind::Gauge,
                total,
            ));
            samples.push(sample(
                "host_disk_available_bytes",
                &labels,
                MetricKind::Gauge,
                available,
            ));
            samples.push(sample(
                "host_disk_used_bytes",
                &labels,
                MetricKind::Gauge,
                total.saturating_sub(available),
            ));
        }
    }

    if let Ok(networks) = Networks::new_with_refreshed_list() {
        for (name, data) in &networks {
            let interface = name.to_string_lossy().to_string();
            let labels = [("interface", interface.as_str())];
            samples.push(sample(
                "host_network_rx_bytes",
                &labels,
                MetricKind::Counter,
                data.total_received(),
            ));
            samples.push(sample(
                "host_network_tx_bytes",
                &labels,
                MetricKind::Counter,
                data.total_transmitted(),
            ));
            samples.push(sample(
                "host_network_rx_packets",
                &labels,
                MetricKind::Counter,
                data.total_packets_received(),
            ));
            samples.push(sample(
                "host_network_tx_packets",
                &labels,
                MetricKind::Counter,
                data.total_packets_transmitted(),
            ));
            samples.push(sample(
                "host_network_rx_errors",
                &labels,
                MetricKind::Counter,
                data.total_errors_on_received(),
            ));
            samples.push(sample(
                "host_network_tx_errors",
                &labels,
                MetricKind::Counter,
                data.total_errors_on_transmitted(),
            ));
        }
    }
    samples.sort_by(|left, right| (&left.name, &left.labels).cmp(&(&right.name, &right.labels)));
    samples
}

/// Builds one unsigned metric sample.
fn sample(name: &str, labels: &[(&str, &str)], kind: MetricKind, value: u64) -> MetricSample {
    let mut map = BTreeMap::new();
    for (key, label_value) in labels {
        let _previous = map.insert((*key).to_string(), (*label_value).to_string());
    }
    MetricSample::new(name, map, kind, MetricValue::Unsigned(value))
}
