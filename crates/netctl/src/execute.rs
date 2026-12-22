//! Command execution over [`DaemonClient`] with schema-derived payloads.

use alloc::string::String;
use core::time::Duration;

use serde_json::json;

use crate::client::DaemonClient;
use crate::command::{Command, GlobalOptions};
use crate::completion;
use crate::error::{CliError, CliErrorKind};
use crate::format::{
    CommandOutput, filter_explain, filter_workloads, merge_log_tails, render_apply,
    render_config_explain, render_crypto, render_diagnostics, render_doctor, render_emergency_stop,
    render_events, render_filtered_explain, render_logs, render_messages, render_network,
    render_operation, render_peers, render_plan, render_policy, render_radio, render_send_message,
    render_status, render_support_agent_bundle, render_support_bundle_list,
    render_support_inbox_action, render_support_preview, render_support_write,
    render_telemetry_consent, render_transmit_messages, render_update_apply, render_update_plan,
    render_workloads,
};

/// Renders commands that do not require connecting to a daemon.
#[must_use]
pub fn render_local_command(command: &Command) -> Option<CommandOutput> {
    match command {
        Command::Help => {
            let text = crate::command::usage_text();
            Some(CommandOutput::from_value(
                serde_json::Value::String(text.clone()),
                text,
            ))
        }
        Command::Completion { shell } => {
            let script = completion::generate(*shell);
            Some(CommandOutput::from_value(
                serde_json::Value::String(script.clone()),
                script,
            ))
        }
        _ => None,
    }
}

/// Executes a parsed command against a daemon client.
///
/// # Errors
///
/// Returns confirmation, client transport/API, or serialization errors.
pub fn execute<C: DaemonClient>(
    command: &Command,
    client: &C,
    globals: &GlobalOptions,
) -> Result<CommandOutput, CliError> {
    if command.requires_confirmation() && !globals.confirm {
        return Err(CliError::confirmation(command.name()));
    }
    match command {
        Command::Help | Command::Completion { .. } => render_local_command(command)
            .ok_or_else(|| CliError::new(CliErrorKind::Internal, "local command dispatch failed")),
        Command::Status => {
            let status = client.get_node_status()?;
            output(&status, render_status(&status))
        }
        Command::ConfigExplain => {
            let response = client.explain_config()?;
            output(&response, render_config_explain(&response))
        }
        Command::ConfigPlan {
            expected_generation,
            desired_toml,
        } => {
            let plan = client.plan_config(*expected_generation, desired_toml)?;
            output(&plan, render_plan(&plan))
        }
        Command::ConfigApply {
            expected_generation,
            desired_toml,
            idempotency_key,
        } => {
            let response =
                client.apply_config(*expected_generation, desired_toml, idempotency_key)?;
            output(&response, render_apply(&response))
        }
        Command::UpdatePlan {
            signed_manifest_json,
            manifest_url,
        } => {
            let plan = client.plan_update(signed_manifest_json, manifest_url)?;
            output(&plan, render_update_plan(&plan))
        }
        Command::UpdateApply {
            signed_manifest_json,
            manifest_url,
            artifact_path,
            artifact_url,
            idempotency_key,
        } => {
            let artifact_path = artifact_path.as_ref().map(|path| path.to_string_lossy());
            let response = client.apply_update(
                signed_manifest_json,
                manifest_url,
                artifact_path.as_deref(),
                artifact_url,
                idempotency_key,
            )?;
            output(&response, render_update_apply(&response))
        }
        Command::Diagnostics => {
            let snapshot = client.diagnostics()?;
            output(&snapshot, render_diagnostics(&snapshot))
        }
        Command::TelemetryGrant {
            private_export,
            public_publish,
            public_fields,
            expires_at_ms,
            owner_step_up,
            authorization_expires_at_ms,
        } => {
            let response = client.grant_telemetry_consent(
                *private_export,
                *public_publish,
                public_fields,
                *expires_at_ms,
                *owner_step_up,
                *authorization_expires_at_ms,
            )?;
            output(&response, render_telemetry_consent(&response))
        }
        Command::TelemetryRevoke => {
            let response = client.revoke_telemetry_consent()?;
            output(&response, render_telemetry_consent(&response))
        }
        Command::SupportBundlePrepare => {
            let preview = client.prepare_support_bundle()?;
            output(&preview, render_support_preview(&preview))
        }
        Command::SupportInboxListBundles { reader_hex } => {
            let response = client.list_support_bundles(reader_hex)?;
            output(&response, render_support_bundle_list(&response))
        }
        Command::SupportInboxReadBundle {
            reader_hex,
            bundle_id_hex,
        } => {
            let response = client.read_support_bundle_as_agent(reader_hex, bundle_id_hex)?;
            output(&response, render_support_agent_bundle(&response))
        }
        Command::SupportInboxInvite {
            recipient_hex,
            verification_code,
            ttl_seconds,
        } => {
            let response =
                client.create_support_invite(recipient_hex, *verification_code, *ttl_seconds)?;
            output(&response, render_support_inbox_action(&response))
        }
        Command::SupportInboxAuthorizeReader {
            reader_hex,
            scopes,
            ttl_seconds,
        } => {
            let response = client.authorize_support_reader(reader_hex, scopes, *ttl_seconds)?;
            output(&response, render_support_inbox_action(&response))
        }
        Command::SupportInboxRevokeReader { reader_hex } => {
            let response = client.revoke_support_reader(reader_hex)?;
            output(&response, render_support_inbox_action(&response))
        }
        Command::SupportBundleWrite {
            reviewer,
            expected_digest_hex,
            idempotency_key,
        } => {
            let response =
                client.write_support_bundle(reviewer, expected_digest_hex, idempotency_key)?;
            output(&response, render_support_write(&response))
        }
        Command::PolicyExplain => {
            let status = client.get_node_status()?;
            output(&status.policy_provenance, render_policy(&status))
        }
        Command::CryptoStatus => {
            let status = client.get_node_status()?;
            let explain = client.explain_config()?;
            let filtered = filter_explain(&explain, &["crypto."]);
            let payload = json!({
                "node_status": status,
                "explain": filtered,
            });
            Ok(CommandOutput::from_value(
                payload,
                render_crypto(&status, &explain),
            ))
        }
        Command::ResilienceExplain => {
            let explain = client.explain_config()?;
            let filtered = filter_explain(&explain, &["resilience.", "store_forward."]);
            Ok(CommandOutput::from_value(
                serde_json::to_value(&filtered)
                    .map_err(|error| CliError::new(CliErrorKind::Internal, error.to_string()))?,
                render_filtered_explain(
                    &explain,
                    &["resilience.", "store_forward."],
                    "resilience explain",
                ),
            ))
        }
        Command::RadioStatus => {
            let snapshot = client.diagnostics()?;
            let radio = snapshot
                .subsystems
                .iter()
                .find(|subsystem| subsystem.name == "radio")
                .cloned();
            let metrics: Vec<_> = snapshot
                .metrics
                .iter()
                .filter(|metric| metric.name.starts_with("daemon_radio_"))
                .cloned()
                .collect();
            let payload = json!({
                "radio": radio,
                "metrics": metrics,
            });
            Ok(CommandOutput::from_value(payload, render_radio(&snapshot)))
        }
        Command::Doctor { repair } => {
            let response = client.doctor(*repair)?;
            output(&response, render_doctor(&response))
        }
        Command::Peers => {
            let status = client.get_node_status()?;
            output(&status, render_peers(&status))
        }
        Command::Requests => {
            let response = client.list_delegations()?;
            output(
                &response,
                format!("pending delegations: {}", response.delegations.len()),
            )
        }
        Command::RevokeDelegation {
            delegation_id,
            idempotency_key,
        } => {
            let response = client.revoke_delegation(delegation_id, idempotency_key)?;
            output(
                &response,
                format!(
                    "delegation {}: revoked={}",
                    response.delegation_id, response.revoked
                ),
            )
        }
        Command::LeakTest => {
            let response = client.leak_test()?;
            output(&response, format!("leak test passed={}", response.passed))
        }
        Command::Transfers => workload_view(client, "transfer", "transfers"),
        Command::Sites => workload_view(client, "site", "sites"),
        Command::Media => workload_view(client, "media", "media"),
        Command::Plugins => workload_view(client, "plugin", "plugins"),
        Command::Network => {
            let status = client.get_node_status()?;
            let explain = client.explain_config()?;
            let filtered = filter_explain(&explain, &["network.", "routing.", "vpn."]);
            let payload = json!({
                "node_status": status,
                "explain": filtered,
            });
            Ok(CommandOutput::from_value(
                payload,
                render_network(&status, &explain),
            ))
        }
        Command::Workloads => {
            let response = client.list_workloads()?;
            output(&response, render_workloads(&response, "workloads"))
        }
        Command::WorkloadAction {
            workload_id,
            action,
            idempotency_key,
        } => {
            let handle = client.workload_action(workload_id, action, idempotency_key)?;
            output(&handle, render_operation(&handle))
        }
        Command::Operation { operation_id } => {
            let handle = client.get_operation(operation_id)?;
            output(&handle, render_operation(&handle))
        }
        Command::EmergencyStop {
            reason,
            idempotency_key,
        } => {
            let response = client.emergency_stop(reason, idempotency_key)?;
            output(&response, render_emergency_stop(&response))
        }
        Command::LogTail {
            max_lines,
            follow,
            follow_polls,
        } => execute_logs(client, *max_lines, *follow, *follow_polls),
        Command::Subscribe { after_sequence } => {
            let events = client.subscribe(*after_sequence)?;
            output(&events, render_events(&events))
        }
        Command::Messages => {
            let response = client.list_messages()?;
            output(&response, render_messages(&response))
        }
        Command::SendMessage {
            destination,
            body,
            expires_in_secs,
        } => {
            let response = client.send_message(destination, body, *expires_in_secs)?;
            output(&response, render_send_message(&response))
        }
        Command::TransmitMessages { now_ms, max_frames } => {
            let response = client.transmit_messages(*now_ms, *max_frames)?;
            output(&response, render_transmit_messages(&response))
        }
        Command::IngestMessageFrames { frames, now_ms } => {
            let response = client.ingest_message_frames(frames, *now_ms)?;
            output(
                &response,
                format!(
                    "message frames ingested: accepted={} received={} relayed={} rejected={}\n",
                    response.accepted, response.received, response.relayed, response.rejected
                ),
            )
        }
    }
}

fn output<T: serde::Serialize>(value: &T, human: String) -> Result<CommandOutput, CliError> {
    CommandOutput::from_serializable(value, human)
        .map_err(|error| CliError::new(CliErrorKind::Internal, error))
}

fn workload_view<C: DaemonClient>(
    client: &C,
    kind: &str,
    title: &str,
) -> Result<CommandOutput, CliError> {
    let response = client.list_workloads()?;
    let filtered = filter_workloads(&response, Some(kind));
    output(&filtered, render_workloads(&filtered, title))
}

fn execute_logs<C: DaemonClient>(
    client: &C,
    max_lines: u32,
    follow: bool,
    follow_polls: Option<u32>,
) -> Result<CommandOutput, CliError> {
    let first = client.log_tail(max_lines)?;
    if !follow {
        return output(&first, render_logs(&first));
    }
    let polls = follow_polls.ok_or_else(|| {
        CliError::usage("unbounded --follow is streamed by run_with_args; use --follow-polls N")
    })?;
    let mut responses = Vec::new();
    responses.push(first);
    for _index in 1..polls {
        std::thread::sleep(Duration::from_millis(100));
        responses.push(client.log_tail(max_lines)?);
    }
    let merged = merge_log_tails(&responses);
    output(&merged, render_logs(&merged))
}
