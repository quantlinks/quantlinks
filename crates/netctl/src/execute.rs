// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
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
    render_events, render_filtered_explain, render_logs, render_mark_messages_read,
    render_messages, render_network, render_operation, render_peers, render_plan, render_policy,
    render_radio, render_send_message, render_status, render_support_agent_bundle,
    render_support_bundle_list, render_support_inbox_action, render_support_preview,
    render_support_write, render_telemetry_consent, render_transmit_messages, render_update_apply,
    render_update_plan, render_workloads,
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
        Command::TelemetryIngestStatus => {
            let snapshot = client.diagnostics()?;
            let ingest = snapshot.telemetry_ingest;
            let human = ingest.as_ref().map_or_else(
                || String::from("telemetry ingest: disabled"),
                |info| {
                    format!(
                        "telemetry ingest: running={} listen={} window_ms={} threshold={} requests={} accepted={} rejected={}",
                        info.running,
                        info.listen,
                        info.window_ms,
                        info.threshold,
                        info.requests,
                        info.accepted,
                        info.rejected
                    )
                },
            );
            Ok(CommandOutput::from_value(
                serde_json::to_value(&ingest)
                    .map_err(|error| CliError::new(CliErrorKind::Internal, error.to_string()))?,
                human,
            ))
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
        Command::SupportInboxShare {
            invite_message_hex,
            recipient_kem_public_key_hex,
            plaintext,
            package_expires_at_ms,
            grant_expires_at_ms,
            now_ms,
        } => {
            let response = client.share_support_bundle(
                invite_message_hex,
                recipient_kem_public_key_hex,
                plaintext,
                *package_expires_at_ms,
                *grant_expires_at_ms,
                *now_ms,
            )?;
            let human = format!(
                "support share bundle={} grant={} inbox={} recipient={} verification_code={} package_bytes={} digest={} message={}",
                response.bundle_id,
                response.grant_id,
                response.inbox_id,
                response.recipient_id,
                response.verification_code,
                response.package_size,
                response.package_digest_hex,
                response.transport_message_hex
            );
            output(&response, human)
        }
        Command::SupportInboxSubmit {
            message_hex,
            now_ms,
        } => {
            let response = client.submit_support_submission(message_hex, *now_ms)?;
            let human = format!(
                "support submission bundle={} invite={} accepted={} status={} digest={}",
                response.bundle_id,
                response.invite_id,
                response.accepted,
                response.status,
                response.package_digest_hex
            );
            output(&response, human)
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
        Command::DnsStatus => {
            let response = client.get_dns_policy()?;
            let status = response.status.clone().unwrap_or_default();
            output(
                &response,
                format!(
                    "dns: stub_enabled={} listen={} upstream={} queries={} blocked={} forwarded={} errors={} blocklist_entries={} allowlist_entries={}",
                    status.stub_enabled,
                    status.listen,
                    status.upstream,
                    status.queries,
                    status.blocked,
                    status.forwarded,
                    status.errors,
                    status.blocked_entries,
                    status.allowed_entries
                ),
            )
        }
        Command::DnsUpdate {
            blocklist_text,
            allowlist_text,
            idempotency_key,
        } => {
            let response =
                client.update_dns_blocklist(blocklist_text, allowlist_text, idempotency_key)?;
            output(
                &response,
                format!(
                    "dns: updated={} blocklist_bytes={} allowlist_bytes={}",
                    response.updated,
                    response.blocklist_text.len(),
                    response.allowlist_text.len()
                ),
            )
        }
        Command::Workspace => {
            let response = client.get_workspace()?;
            let paused = response
                .connectivity
                .as_ref()
                .is_some_and(|status| status.paused);
            output(
                &response,
                format!(
                    "workspace: {} contacts, {} profiles, paused={paused}",
                    response.contacts.len(),
                    response.profiles.len()
                ),
            )
        }
        Command::WorkspaceContact {
            action,
            peer,
            petname,
            claimed_name,
            idempotency_key,
        } => {
            let response =
                client.mutate_contact(action, peer, petname, claimed_name, "", idempotency_key)?;
            output(
                &response,
                format!(
                    "workspace contact: action={action} peer={peer} changed={} contacts={}",
                    response.changed,
                    response.contacts.len()
                ),
            )
        }
        Command::WorkspaceProfileSave {
            name,
            description,
            toml,
            idempotency_key,
        } => {
            let response = client.save_profile(name, description, toml, idempotency_key)?;
            output(
                &response,
                format!(
                    "workspace profile: saved {name} replaced={} profiles={}",
                    response.replaced,
                    response.profiles.len()
                ),
            )
        }
        Command::WorkspaceProfileDelete {
            name,
            idempotency_key,
        } => {
            let response = client.delete_profile(name, idempotency_key)?;
            output(
                &response,
                format!(
                    "workspace profile: deleted {name} removed={} profiles={}",
                    response.removed,
                    response.profiles.len()
                ),
            )
        }
        Command::WorkspacePause {
            reason,
            idempotency_key,
        } => {
            let response = client.set_connectivity_paused(true, reason, idempotency_key)?;
            output(
                &response,
                format!(
                    "workspace: paused={} changed={}",
                    response.paused, response.changed
                ),
            )
        }
        Command::WorkspaceResume { idempotency_key } => {
            let response = client.set_connectivity_paused(false, "", idempotency_key)?;
            output(
                &response,
                format!(
                    "workspace: paused={} changed={}",
                    response.paused, response.changed
                ),
            )
        }
        Command::WorkspaceSyncExchange {
            folder_id,
            action,
            document_id,
            index,
            text,
            state_vector_hex,
            delta_hex,
            idempotency_key,
        } => {
            let response = client.sync_folder_exchange(
                folder_id,
                action,
                document_id,
                *index,
                text,
                state_vector_hex,
                delta_hex,
                idempotency_key,
            )?;
            output(
                &response,
                format!(
                    "sync exchange: action={action} document={} changed={} text_bytes={} delta_bytes={}",
                    response.document_id,
                    response.changed,
                    response.text.len(),
                    response.delta_hex.len()
                ),
            )
        }
        Command::WorkspaceReadLink { id, max_bytes } => {
            let response = client.read_share_link(id, *max_bytes)?;
            output(
                &response,
                format!(
                    "share link {}: kind={} target={} size={} digest={}",
                    response.id,
                    response.kind,
                    response.target,
                    response.size_bytes,
                    response.digest_hex
                ),
            )
        }
        Command::WorkspaceExtras {
            action,
            id,
            kind,
            target,
            label,
            name,
            conflict_policy,
            expires_at_ms,
            resolution,
            idempotency_key,
        } => {
            let response = client.mutate_workspace_extras(
                action,
                id,
                kind,
                target,
                label,
                name,
                conflict_policy,
                *expires_at_ms,
                resolution,
                idempotency_key,
            )?;
            output(
                &response,
                format!(
                    "workspace extras: action={action} changed={} shares={} folders={} conflicts={}",
                    response.changed,
                    response.share_links.len(),
                    response.sync_folders.len(),
                    response.sync_conflicts.len()
                ),
            )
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
        Command::EnqueueDelegation { record } => {
            let response = client.enqueue_delegation(record)?;
            output(
                &response,
                format!("delegation {}: enqueued={}", response.id, response.enqueued),
            )
        }
        Command::ResourceTransfer {
            destination_hex,
            content,
        } => {
            let response = client.start_resource_transfer(destination_hex, content)?;
            output(
                &response,
                format!(
                    "resource transfer {} -> {} ({} bytes)",
                    response.resource_id, response.destination, response.bytes
                ),
            )
        }
        Command::Workflow {
            operation,
            args_json,
            payload,
            out,
            idempotency_key,
        } => {
            let response = client.workflow_call(operation, args_json, payload, idempotency_key)?;
            workflow_output(&response, out.as_deref())
        }
        Command::FastPathRendezvousBegin {
            session_id_hex,
            local_candidates,
            relay,
        } => {
            let response =
                client.begin_fast_path_rendezvous(session_id_hex, local_candidates, relay)?;
            let human = format!(
                "fastpath rendezvous session={} path={} relay_available={} offer={}",
                response.session_id_hex,
                response.selected_path,
                response.relay_available,
                response.offer_message_hex
            );
            output(&response, human)
        }
        Command::FastPathRendezvousApply {
            session_id_hex,
            peer_message_hex,
            confirm_candidate,
            local_bind,
            probe_timeout_ms,
        } => {
            let response = client.apply_fast_path_rendezvous(
                session_id_hex,
                peer_message_hex,
                confirm_candidate,
                local_bind,
                *probe_timeout_ms,
            )?;
            let human = format!(
                "fastpath rendezvous session={} path={} direct_confirmed={} relay_available={}",
                response.session_id_hex,
                response.selected_path,
                response.direct_confirmed,
                response.relay_available
            );
            output(&response, human)
        }
        Command::LeakTest => {
            let response = client.leak_test()?;
            output(&response, format!("leak test passed={}", response.passed))
        }
        Command::Transfers => workload_view(client, "transfer", "transfers"),
        Command::Sites => workload_view(client, "site", "sites"),
        Command::Media => workload_view(client, "media", "media"),
        Command::Plugins => workload_view(client, "plugin", "plugins"),
        Command::PluginInstall {
            manifest_path,
            wasm_path,
            token_chain_hex,
            idempotency_key,
        } => {
            let response = client.install_plugin(
                manifest_path,
                wasm_path,
                token_chain_hex,
                idempotency_key,
            )?;
            output(
                &response,
                format!(
                    "plugin installed: {} started={}",
                    response.plugin_id, response.started
                ),
            )
        }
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
        Command::MarkMessagesRead { message_ids } => {
            let response = client.mark_messages_read(message_ids)?;
            output(&response, render_mark_messages_read(&response))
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

fn workflow_output(
    response: &net_api::WorkflowCallResponse,
    out: Option<&std::path::Path>,
) -> Result<CommandOutput, CliError> {
    let internal = |error: serde_json::Error| {
        CliError::new(
            CliErrorKind::Internal,
            format!("invalid workflow result JSON: {error}"),
        )
    };
    let result: serde_json::Value = if response.result_json.trim().is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::from_str(&response.result_json).map_err(internal)?
    };
    let mut human = serde_json::to_string_pretty(&result).map_err(internal)?;
    let length = response.payload.len();
    let mut envelope = serde_json::Map::new();
    let _result = envelope.insert(String::from("result"), result);
    if let Some(path) = out {
        std::fs::write(path, &response.payload).map_err(|error| {
            CliError::new(
                CliErrorKind::Internal,
                format!("cannot write payload to {}: {error}", path.display()),
            )
        })?;
        let shown = path.display().to_string();
        human.push_str(&format!("\npayload: {length} bytes written to {shown}"));
        let _out = envelope.insert(String::from("out"), json!(shown));
    } else {
        human.push_str(&format!("\npayload: {length} bytes"));
    }
    let _length = envelope.insert(String::from("payload_bytes"), json!(length));
    Ok(CommandOutput::from_value(
        serde_json::Value::Object(envelope),
        human,
    ))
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
        std::thread::sleep(Duration::from_millis(10));
        responses.push(client.log_tail(max_lines)?);
    }
    let merged = merge_log_tails(&responses);
    output(&merged, render_logs(&merged))
}
