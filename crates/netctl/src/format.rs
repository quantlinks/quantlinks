// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Human-readable output formatting derived directly from `net-api` messages.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use net_api::{
    ApiEvent, ApplyConfigResponse, ApplyUpdateResponse, ConfigExplainEntry, ConfigPlanResponse,
    DiagnosticsSnapshot, DoctorResponse, EmergencyStopResponse, EventClass, ExplainConfigResponse,
    ListMessagesResponse, ListSupportBundlesResponse, ListWorkloadsResponse, LogLine,
    LogTailResponse, MarkMessagesReadResponse, NodeStatus, OperationHandle, SendMessageResponse,
    SupportAgentBundleInfo, SupportBundlePreviewResponse, SupportInboxActionResponse,
    SupportRedactionSummary, TelemetryConsentInfo, TransmitMessagesResponse, UpdatePlanResponse,
    WorkloadStatus, WriteSupportBundleResponse,
};
use serde::Serialize;

/// Rendered command result: schema-derived JSON payload plus human text.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct CommandOutput {
    /// JSON payload derived from `net-api` message types.
    pub payload: serde_json::Value,
    /// Human-readable output.
    pub human: String,
}

impl CommandOutput {
    /// Serializes a schema-backed payload and stores its human rendering.
    ///
    /// # Errors
    ///
    /// Returns serialization errors.
    pub fn from_serializable<T: Serialize>(value: &T, human: String) -> Result<Self, String> {
        let payload = serde_json::to_value(value).map_err(|error| error.to_string())?;
        Ok(Self { payload, human })
    }

    /// Creates an output from an existing JSON value.
    #[must_use]
    pub fn from_value(payload: serde_json::Value, human: String) -> Self {
        Self { payload, human }
    }
}

/// Renders node status.
#[must_use]
pub fn render_status(status: &NodeStatus) -> String {
    format!(
        "role: {}\nenvelope: {}\npreset: {}\ngeneration: {}\nactive_peers: {}\nqueue_depth: {}\nairtime_utilization_permille: {}\nduty_cycle_compliant: {}\nsuite_id: {}\nsuite_state: {}\ncontact_window_active: {}\npolicy_provenance_layers: {}\n",
        status.role,
        status.envelope,
        status.preset,
        status.generation,
        status.active_peers,
        status.queue_depth,
        status.airtime_utilization_permille,
        status.duty_cycle_compliant,
        status.suite_id,
        status.suite_state,
        status.contact_window_active,
        status.policy_provenance.len()
    )
}

/// Renders complete config provenance chains for every key.
#[must_use]
pub fn render_config_explain(response: &ExplainConfigResponse) -> String {
    render_explain_entries(&response.entries, "configuration")
}

/// Filters explain entries whose keys start with any of the prefixes.
#[must_use]
pub fn filter_explain(
    response: &ExplainConfigResponse,
    prefixes: &[&str],
) -> ExplainConfigResponse {
    let entries: Vec<ConfigExplainEntry> = response
        .entries
        .iter()
        .filter(|entry| prefixes.iter().any(|prefix| entry.key.starts_with(prefix)))
        .cloned()
        .collect();
    ExplainConfigResponse { entries }
}

/// Renders filtered config entries.
#[must_use]
pub fn render_filtered_explain(
    response: &ExplainConfigResponse,
    prefixes: &[&str],
    title: &str,
) -> String {
    render_explain_entries(&filter_explain(response, prefixes).entries, title)
}

fn render_explain_entries(entries: &[ConfigExplainEntry], title: &str) -> String {
    let mut out = format!("{title}:\n");
    if entries.is_empty() {
        out.push_str("  (no entries)\n");
        return out;
    }
    for entry in entries {
        let layers = if entry.layers.is_empty() {
            String::from("<none>")
        } else {
            entry.layers.join(" -> ")
        };
        out.push_str(&format!("{} = {}  [{}]\n", entry.key, entry.value, layers));
    }
    out
}

/// Renders a configuration plan.
#[must_use]
pub fn render_plan(plan: &ConfigPlanResponse) -> String {
    let mut out = format!(
        "config plan: generation {} -> {}\n",
        plan.expected_generation, plan.next_generation
    );
    if plan.changes.is_empty() {
        out.push_str("changes: none\n");
    } else {
        out.push_str("changes:\n");
        for change in &plan.changes {
            out.push_str(&format!(
                "  {} [{}] {}: {:?} -> {:?}\n",
                change.key, change.class, change.kind, change.old_value, change.new_value
            ));
        }
    }
    append_string_list(&mut out, "torn_down_sessions", &plan.torn_down_sessions);
    append_string_list(&mut out, "torn_down_tunnels", &plan.torn_down_tunnels);
    out.push_str(&format!(
        "predicted_airtime_ms_per_day: {}\n",
        plan.predicted_airtime_ms_per_day
    ));
    append_string_list(&mut out, "envelopes_affected", &plan.envelopes_affected);
    append_string_list(
        &mut out,
        "suite_policy_implications",
        &plan.suite_policy_implications,
    );
    append_string_list(
        &mut out,
        "contact_plan_implications",
        &plan.contact_plan_implications,
    );
    out
}

fn append_string_list(out: &mut String, name: &str, values: &[String]) {
    if values.is_empty() {
        out.push_str(&format!("{name}: []\n"));
    } else {
        out.push_str(&format!("{name}: {}\n", values.join(", ")));
    }
}

/// Renders an applied config response.
#[must_use]
pub fn render_apply(response: &ApplyConfigResponse) -> String {
    let mut out = format!("config applied: generation {}\n", response.generation);
    if let Some(operation) = &response.operation {
        out.push_str(&render_operation(operation));
    }
    append_string_list(&mut out, "changed_keys", &response.changed_keys);
    out
}

/// Renders a verified update plan.
#[must_use]
pub fn render_update_plan(plan: &UpdatePlanResponse) -> String {
    let mut out = format!(
        "update plan: release_id={} channel={} action={}\nstored_counter: {}\nproposed_counter: {}\nhealth_check_required: {}\n",
        plan.release_id,
        plan.channel,
        plan.action,
        plan.stored_counter,
        plan.proposed_counter,
        plan.health_check_required
    );
    if let Some(current) = &plan.current_release {
        out.push_str(&format!(
            "current_release: slot={} release_id={} counter={} full_release_hash_hex={} artifact_sha384_hex={}\n",
            current.slot,
            current.release_id,
            current.counter,
            current.full_release_hash_hex,
            current.artifact_sha384_hex
        ));
    } else {
        out.push_str("current_release: none\n");
    }
    if plan.diff.is_empty() {
        out.push_str("diff:\n  (none)\n");
    } else {
        out.push_str("diff:\n");
        for entry in &plan.diff {
            out.push_str(&format!(
                "  {}: {} -> {}\n",
                entry.field, entry.previous, entry.next
            ));
        }
    }
    out
}

/// Renders a comprehensive diagnostics snapshot.
#[must_use]
pub fn render_diagnostics(snapshot: &DiagnosticsSnapshot) -> String {
    let mut out = String::from("diagnostics:\n");
    if let Some(service) = &snapshot.service {
        out.push_str(&format!(
            "service: name={} version={} role={} pid={} target={} telemetry={} update_configured={}\n",
            service.name,
            service.version,
            service.role,
            service.pid,
            service.target,
            service.telemetry_mode,
            service.update_configured
        ));
        if !service.state_dir.is_empty() {
            out.push_str(&format!("state_dir: {}\n", service.state_dir));
        }
    }
    out.push_str(&format!(
        "generation: {}\nvirtual_time_ms: {}\nworkloads: {}\nsubscribers: {}\nqlog: records={} bytes={} anomalies={} dropped={}\n",
        snapshot.config_generation,
        snapshot.virtual_time_ms,
        snapshot.workload_count,
        snapshot.subscriber_count,
        snapshot.qlog_retained_records,
        snapshot.qlog_retained_bytes,
        snapshot.qlog_anomaly_records,
        snapshot.qlog_dropped
    ));
    if let Some(update) = &snapshot.update {
        out.push_str(&format!(
            "update: configured={} source_configured={} channel={} slot={} release={} counter={}\n",
            update.configured,
            update.source_configured,
            update.allowed_channel,
            update.active_slot,
            update.active_release_id,
            update.stored_counter
        ));
    }
    out.push_str("subsystems:\n");
    for subsystem in &snapshot.subsystems {
        out.push_str(&format!(
            "  {} [{}] {}\n",
            subsystem.name, subsystem.status, subsystem.detail
        ));
    }
    out.push_str(&format!("metrics: {}\n", snapshot.metrics.len()));
    for metric in &snapshot.metrics {
        let labels = if metric.labels.is_empty() {
            String::new()
        } else {
            let joined = metric
                .labels
                .iter()
                .map(|label| format!("{}={}", label.key, label.value))
                .collect::<Vec<_>>()
                .join(",");
            format!("{{{joined}}}")
        };
        out.push_str(&format!(
            "  {}{} {}={}\n",
            metric.name, labels, metric.kind, metric.value
        ));
    }
    out.push_str(&format!("logs: {}\n", snapshot.logs.len()));
    out
}

/// Renders a support-bundle preview.
#[must_use]
pub fn render_support_preview(preview: &SupportBundlePreviewResponse) -> String {
    let mut out = format!(
        "support bundle preview:\ndigest_sha384: {}\nready_for_approval: {}\nartifacts:\n",
        preview.digest_hex, preview.ready_for_approval
    );
    for name in &preview.artifact_names {
        out.push_str(&format!("  {name}\n"));
    }
    append_redaction_summary(&mut out, preview.redactions.as_ref());
    out
}

/// Renders an approved support-bundle write result.
#[must_use]
pub fn render_support_write(response: &WriteSupportBundleResponse) -> String {
    let mut out = format!(
        "support bundle written:\noutput_dir: {}\nmanifest_path: {}\ndigest_sha384: {}\nreviewer: {}\nartifacts:\n",
        response.output_dir, response.manifest_path, response.digest_hex, response.reviewer
    );
    for name in &response.artifact_names {
        out.push_str(&format!("  {name}\n"));
    }
    append_redaction_summary(&mut out, response.redactions.as_ref());
    out
}

/// Appends redaction counts to human support-bundle output.
fn append_redaction_summary(out: &mut String, summary: Option<&SupportRedactionSummary>) {
    if let Some(summary) = summary {
        out.push_str(&format!(
            "redactions: fields={} total={}\n",
            summary.fields_redacted, summary.total_occurrences
        ));
        for item in &summary.by_class {
            out.push_str(&format!("  {}: {}\n", item.class, item.count));
        }
    }
}

/// Renders an update apply outcome.
#[must_use]
pub fn render_update_apply(response: &ApplyUpdateResponse) -> String {
    let mut out = format!(
        "update applied: activated={} slot={} stored_counter={}\n",
        response.activated, response.slot, response.stored_counter
    );
    if let Some(release) = &response.release {
        out.push_str(&format!(
            "release: release_id={} counter={} full_release_hash_hex={} artifact_sha384_hex={}\n",
            release.release_id,
            release.counter,
            release.full_release_hash_hex,
            release.artifact_sha384_hex
        ));
    } else {
        out.push_str("release: none\n");
    }
    if let Some(previous) = &response.previous {
        out.push_str(&format!(
            "previous: slot={} release_id={} counter={}\n",
            previous.slot, previous.release_id, previous.counter
        ));
    } else {
        out.push_str("previous: none\n");
    }
    if !response.cause.is_empty() {
        out.push_str(&format!("cause: {}\n", response.cause));
    }
    out
}

/// Renders an operation handle.
#[must_use]
pub fn render_operation(operation: &OperationHandle) -> String {
    format!(
        "operation: id={} kind={} state={} progress_permille={} terminal_cause={:?}\n",
        operation.operation_id,
        operation.kind,
        operation.state,
        operation.progress_permille,
        operation.terminal_cause
    )
}

/// Renders policy provenance.
#[must_use]
pub fn render_policy(status: &NodeStatus) -> String {
    let mut out = String::from("policy provenance:\n");
    if status.policy_provenance.is_empty() {
        out.push_str("  (no policy provenance)\n");
        return out;
    }
    for event in &status.policy_provenance {
        let layers = if event.layers.is_empty() {
            String::from("<none>")
        } else {
            event.layers.join(" -> ")
        };
        out.push_str(&format!(
            "  {} = {}  [{}]\n",
            event.key, event.value, layers
        ));
    }
    out
}

/// Renders crypto status plus crypto config provenance.
#[must_use]
pub fn render_crypto(status: &NodeStatus, explain: &ExplainConfigResponse) -> String {
    let mut out = format!(
        "crypto status:\nsuite_id: {}\nsuite_state: {}\nduty_cycle_compliant: {}\n",
        status.suite_id, status.suite_state, status.duty_cycle_compliant
    );
    out.push_str(&render_filtered_explain(
        explain,
        &["crypto."],
        "crypto explain",
    ));
    out
}

/// Renders peer summary.
#[must_use]
pub fn render_peers(status: &NodeStatus) -> String {
    format!(
        "peers:\nactive_peers: {}\nqueue_depth: {}\nenvelope: {}\npreset: {}\n",
        status.active_peers, status.queue_depth, status.envelope, status.preset
    )
}

/// Renders network summary and relevant config provenance.
#[must_use]
pub fn render_network(status: &NodeStatus, explain: &ExplainConfigResponse) -> String {
    let mut out = render_peers(status);
    out.push_str(&render_filtered_explain(
        explain,
        &["network.", "routing.", "vpn."],
        "network explain",
    ));
    out
}

/// Renders a workload list.
#[must_use]
pub fn render_workloads(response: &ListWorkloadsResponse, title: &str) -> String {
    let mut out = format!("{title}:\n");
    if response.workloads.is_empty() {
        out.push_str("  (none)\n");
        return out;
    }
    out.push_str("  ID\tKIND\tSTATE\tRESTARTS\tCAUSE\n");
    for workload in &response.workloads {
        out.push_str(&format!(
            "  {}\t{}\t{}\t{}\t{}\n",
            workload.id, workload.kind, workload.state, workload.restart_count, workload.cause
        ));
    }
    out
}

/// Renders external radio modem status from diagnostics.
#[must_use]
pub fn render_radio(snapshot: &DiagnosticsSnapshot) -> String {
    let mut out = String::from("radio status:\n");
    if let Some(radio) = snapshot
        .subsystems
        .iter()
        .find(|subsystem| subsystem.name == "radio")
    {
        out.push_str(&format!(
            "status: {}\ndetail: {}\n",
            radio.status, radio.detail
        ));
    } else {
        out.push_str("status: unavailable\ndetail: radio subsystem missing\n");
    }
    let metrics: Vec<_> = snapshot
        .metrics
        .iter()
        .filter(|metric| metric.name.starts_with("daemon_radio_"))
        .collect();
    if metrics.is_empty() {
        out.push_str("metrics: (none)\n");
    } else {
        out.push_str("metrics:\n");
        for metric in metrics {
            out.push_str(&format!("  {}={}\n", metric.name, metric.value));
        }
    }
    out
}

/// Renders doctor response.
#[must_use]
pub fn render_doctor(response: &DoctorResponse) -> String {
    format!(
        "doctor:\nhealthy: {}\nrestored_from_journal: {}\nrestored_generation: {}\norphan_routes_removed: {}\nresolver_repaired: {}\nfirewall_repaired: {}\n",
        response.healthy,
        response.restored_from_journal,
        response.restored_generation,
        response.orphan_routes_removed.join(", "),
        response.resolver_repaired,
        response.firewall_repaired
    )
}

/// Renders emergency stop result.
#[must_use]
pub fn render_emergency_stop(response: &EmergencyStopResponse) -> String {
    format!(
        "emergency stop:\ncompleted: {}\nsteps: {}\nidentity_preserved: {}\nledger_preserved: {}\n",
        response.completed,
        response.steps.join(" -> "),
        response.identity_preserved,
        response.ledger_preserved
    )
}

/// Renders log tail lines.
#[must_use]
pub fn render_logs(response: &LogTailResponse) -> String {
    let mut out = String::new();
    for line in &response.lines {
        append_log_line(&mut out, line);
    }
    out.push_str(&format!("dropped_lines: {}\n", response.dropped_lines));
    out
}

fn append_log_line(out: &mut String, line: &LogLine) {
    out.push_str(&format!(
        "{} {} {} {}\n",
        line.sequence, line.timestamp_ms, line.level, line.message
    ));
}

/// Renders push events from the single Subscribe stream.
#[must_use]
pub fn render_events(events: &[ApiEvent]) -> String {
    let mut out = format!("events: {}\n", events.len());
    for event in events {
        let class_name = EventClass::all()
            .into_iter()
            .find(|class| class.code() == event.class)
            .map_or_else(
                || format!("class_{}", event.class),
                |class| String::from(class.name()),
            );
        let payload = serde_json::to_string(event).unwrap_or_else(|_| String::from("{}"));
        out.push_str(&format!(
            "  #{} t={} class={} payload={}\n",
            event.sequence, event.timestamp_ms, class_name, payload
        ));
    }
    out
}

/// Builds a deterministic sequence-deduplicated log tail from polled responses.
#[must_use]
pub fn merge_log_tails(responses: &[LogTailResponse]) -> LogTailResponse {
    let mut lines_by_sequence = BTreeMap::new();
    let mut dropped_lines = 0_u32;
    for response in responses {
        dropped_lines = response.dropped_lines;
        for line in &response.lines {
            let _previous = lines_by_sequence.insert(line.sequence, line.clone());
        }
    }
    let lines: Vec<LogLine> = lines_by_sequence.into_values().collect();
    LogTailResponse {
        lines,
        dropped_lines,
    }
}

/// Renders a workload subset view.
#[must_use]
pub fn filter_workloads(
    response: &ListWorkloadsResponse,
    kind: Option<&str>,
) -> ListWorkloadsResponse {
    let workloads: Vec<WorkloadStatus> = response
        .workloads
        .iter()
        .filter(|workload| match kind {
            Some("other") => workload.kind == "other" && workload.id != "control-plane",
            Some(expected) => workload.kind == expected,
            None => true,
        })
        .cloned()
        .collect();
    ListWorkloadsResponse { workloads }
}

/// Returns a human description for a request view.
#[must_use]
pub fn requests_title() -> &'static str {
    "pending requests"
}

/// Renders a sent-message response.
#[must_use]
pub fn render_send_message(response: &SendMessageResponse) -> String {
    format!(
        "message queued: id={} local_id={} envelope={} status={} fragments={} queued_bytes={} expires_at_ms={}\n",
        response.message_id,
        response.local_id,
        response.envelope,
        response.status,
        response.fragments,
        response.queued_bytes,
        response.expires_at_ms
    )
}

/// Renders a mark-messages-read response.
#[must_use]
pub fn render_mark_messages_read(response: &MarkMessagesReadResponse) -> String {
    format!("messages marked read: {}\n", response.marked)
}

/// Renders message inbox/outbox and store-and-forward status.
#[must_use]
pub fn render_messages(response: &ListMessagesResponse) -> String {
    let mut out = format!(
        "messages (local_id={} count={}) store_forward_location={} custody_entries={} bytes={}/{} expiry_secs={}\n",
        response.local_id,
        response.messages.len(),
        response.store_forward_location,
        response.custody_entries,
        response.store_forward_bytes,
        response.store_forward_max_bytes,
        response.store_forward_message_expiry_secs
    );
    for message in &response.messages {
        out.push_str(&format!(
            "  {} [{}] {} -> {} envelope={} status={} fragments={} body={:?}\n",
            message.id,
            message.direction,
            message.source,
            message.destination,
            message.envelope,
            message.status,
            message.fragments,
            message.body
        ));
    }
    out
}

/// Renders drained outbound message frames.
#[must_use]
pub fn render_transmit_messages(response: &TransmitMessagesResponse) -> String {
    let mut out = format!(
        "transmit messages: frames={} remaining={}\n",
        response.frames.len(),
        response.remaining
    );
    for frame in &response.frames {
        out.push_str(&format!(
            "  {} {} -> {} envelope={} bytes={}\n",
            frame.message_id,
            frame.source,
            frame.destination,
            frame.envelope,
            frame.bytes.len()
        ));
    }
    out
}

/// Renders telemetry consent status.
#[must_use]
pub fn render_telemetry_consent(response: &TelemetryConsentInfo) -> String {
    format!(
        "telemetry consent: active={}\nprivate_export: {}\npublic_publish: {}\npublic_fields: {}\nexpires_at_ms: {}\ndigest_hex: {}\n",
        response.active,
        response.private_export,
        response.public_publish,
        response.public_fields.join(", "),
        response.expires_at_ms,
        response.digest_hex
    )
}

/// Renders a support-inbox action response.
#[must_use]
pub fn render_support_inbox_action(response: &SupportInboxActionResponse) -> String {
    let mut out = format!("support inbox action: id={}\n", response.id);
    if let Some(inbox) = response.inbox.as_ref() {
        out.push_str(&format!(
            "inbox_id: {}\npending_bundles: {}\nactive_invites: {}\nauthorized_readers: {}\n",
            inbox.inbox_id, inbox.pending_bundles, inbox.active_invites, inbox.authorized_readers
        ));
    }
    out
}

/// Renders a support bundle list.
#[must_use]
pub fn render_support_bundle_list(response: &ListSupportBundlesResponse) -> String {
    let mut out = format!("support bundles: {}\n", response.bundles.len());
    for bundle in &response.bundles {
        out.push_str(&format!(
            "  {} sender={} recipient={} size={} read={} revoked={}\n",
            bundle.bundle_id,
            bundle.sender,
            bundle.recipient,
            bundle.package_size,
            bundle.read,
            bundle.revoked
        ));
    }
    out
}

/// Renders an agent bundle envelope.
#[must_use]
pub fn render_support_agent_bundle(response: &SupportAgentBundleInfo) -> String {
    format!(
        "support bundle: {}\ngrant: {}\nsender: {}\nrecipient: {}\nsize: {}\ndigest: {}\nread_consumed: {}\ncontent_untrusted: {}\ntool_calls_allowed: {}\nrespond_allowed: {}\nnotice: {}\n",
        response.bundle_id,
        response.grant_id,
        response.sender,
        response.recipient,
        response.package_size,
        response.package_digest_hex,
        response.read_consumed,
        response.content_untrusted,
        response.tool_calls_allowed,
        response.respond_allowed,
        response.notice
    )
}
