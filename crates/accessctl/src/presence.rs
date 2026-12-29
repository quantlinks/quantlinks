// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Review and signing of operations that integrations propose.

use std::path::Path;

use net_access::command::OwnerCommand;
use net_access::presence::{
    NodeIdentity, OperationDecision, OperationSummary, PassphrasePresence, PendingOperation,
    PresencePolicy, PresenceProvider, Review,
};
use net_access::{AccessError, AdminRequest, AdminResponse};
use serde_json::Value;

use super::args::{Args, read_json};
use super::{CliError, admin_call, commands, now_secs, unlock_owner};

const SIGNED: [&str; 2] = ["state-dir", "passphrase-file"];
const MIN_PREFIX: usize = 16;

pub(super) const USAGE: &str = "Owner approvals and relay policy\n  pending-operations                       exact values awaiting review\n  approve-operation <id> --digest REVIEWED --passphrase-file FILE\n  deny-operation <id> --digest REVIEWED --passphrase-file FILE\n  presence-set <policy.json> --passphrase-file FILE   {enrollment, grant_requests, invitation_requests}\n  relay-set <policy.json> --passphrase-file FILE      {endpoints, peers}\n  remote-enable <addr> --passphrase-file FILE\n  remote-disable --passphrase-file FILE\n";

pub(super) fn run(command: &str, raw: &[String]) -> Option<Result<String, CliError>> {
    Some(match command {
        "pending-operations" => {
            Args::parse(raw, 0, &["state-dir"], &[]).and_then(|args| list(args.path("state-dir")?))
        }
        "approve-operation" | "deny-operation" => {
            Args::parse(raw, 1, &["state-dir", "passphrase-file", "digest"], &[])
                .and_then(|args| decide(&args, command == "approve-operation"))
        }
        "presence-set" => Args::parse(raw, 1, &SIGNED, &[]).and_then(|args| {
            let policy: PresencePolicy = read_json!(args.arg())?;
            send(&args, OwnerCommand::SetPresence { policy })
        }),
        "relay-set" => Args::parse(raw, 1, &SIGNED, &[]).and_then(|args| {
            let policy: net_access::relay::RelayPolicy = read_json!(args.arg())?;
            policy.validate()?;
            send(&args, OwnerCommand::SetRelay { policy })
        }),
        "remote-enable" => Args::parse(raw, 1, &SIGNED, &[]).and_then(|args| {
            let given = args.arg();
            let listen = given.strip_prefix("quic://").unwrap_or(given);
            listen.parse::<std::net::SocketAddr>().map_err(|_| {
                CliError::from("remote listen address must be an IP address and port")
            })?;
            send(
                &args,
                OwnerCommand::SetRemote {
                    listen: Some(listen.to_owned()),
                },
            )
        }),
        "remote-disable" => Args::parse(raw, 0, &SIGNED, &[])
            .and_then(|args| send(&args, OwnerCommand::SetRemote { listen: None })),
        _ => return None,
    })
}

fn send(args: &Args, action: OwnerCommand) -> Result<String, CliError> {
    let dir = args.path("state-dir")?;
    let (owner, _) = unlock_owner(dir, args.path("passphrase-file")?)?;
    commands::submit(dir, &owner, action)
}

fn other(response: AdminResponse) -> CliError {
    match response {
        AdminResponse::Error { message, .. } => CliError(message),
        _ => "unexpected response".into(),
    }
}

fn pending(dir: &Path) -> Result<Vec<PendingOperation>, CliError> {
    match admin_call(dir, &AdminRequest::ListPendingOperations)? {
        AdminResponse::PendingOperations { pending } => Ok(pending),
        response => Err(other(response)),
    }
}

/// Pretty JSON with directional and invisible characters escaped, so a
/// crafted value cannot rearrange what the reviewer reads.
pub(super) fn printable(value: &Value) -> Result<String, CliError> {
    let text = serde_json::to_string_pretty(value)?;
    Ok(text
        .chars()
        .map(|c| match c {
            '\u{7f}'..='\u{9f}'
            | '\u{ad}'
            | '\u{61c}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}' => format!("\\u{:04x}", u32::from(c)),
            _ => c.to_string(),
        })
        .collect())
}

fn list(dir: &Path) -> Result<String, CliError> {
    let reviews = pending(dir)?
        .iter()
        .map(PendingOperation::review)
        .collect::<Result<Vec<Review>, _>>()?;
    printable(&serde_json::to_value(reviews)?)
}

fn node(dir: &Path) -> Result<NodeIdentity, CliError> {
    match admin_call(dir, &AdminRequest::Info)? {
        AdminResponse::Info {
            owner,
            service,
            remote_certificate,
            ..
        } => Ok(NodeIdentity {
            owner,
            service,
            certificate: remote_certificate,
        }),
        response => Err(other(response)),
    }
}

fn decide(args: &Args, approved: bool) -> Result<String, CliError> {
    let dir = args.path("state-dir")?;
    let operation = pending(dir)?
        .into_iter()
        .find(|entry| entry.body.id == args.arg())
        .ok_or("pending operation not found")?;
    let review = operation.review()?;
    let Some(reviewed) = args.opt("digest") else {
        return Err(CliError(format!(
            "Review this operation, then repeat with --digest {}:\n{}",
            review.digest,
            printable(&serde_json::to_value(&review)?)?
        )));
    };
    if reviewed.len() < MIN_PREFIX || !operation.digest.starts_with(reviewed) {
        return Err("the reviewed digest does not match this operation".into());
    }
    let unlock = args.opt("passphrase-file").map(|file| {
        move || {
            unlock_owner(dir, Path::new(file))
                .map(|(key, _)| key)
                .map_err(|error| AccessError::Invalid(error.to_string()))
        }
    });
    decide_operation(
        dir,
        &mut PassphrasePresence::new(unlock),
        &operation.body.id,
        &operation.digest,
        approved,
    )
}

/// Signs and submits a decision through any presence provider. `reviewed`
/// is the digest of the operation the owner was shown.
pub fn decide_operation(
    state_dir: &Path,
    provider: &mut dyn PresenceProvider,
    id: &str,
    reviewed: &str,
    approved: bool,
) -> Result<String, CliError> {
    let operation = pending(state_dir)?
        .into_iter()
        .find(|entry| entry.body.id == id)
        .ok_or("pending operation not found")?;
    let decision = OperationDecision::sign(
        provider,
        &node(state_dir)?,
        &operation,
        reviewed,
        approved,
        now_secs(),
    )
    .map_err(|error| match error {
        AccessError::Conflict => {
            CliError::from("the reviewed digest does not match this operation")
        }
        AccessError::Invalid(message) => CliError(message),
        failure => failure.into(),
    })?;
    let result: Value = match admin_call(
        state_dir,
        &AdminRequest::SubmitDecision {
            decision: Box::new(decision),
        },
    )? {
        AdminResponse::Decided { operation } => {
            let mut summary = serde_json::to_value(OperationSummary::of(&operation))?;
            if let (net_access::presence::OperationState::Failed { code }, Some(map)) =
                (&operation.status, summary.as_object_mut())
            {
                map.insert("code".into(), serde_json::to_value(code)?);
            }
            summary
        }
        AdminResponse::Accepted { detail } => serde_json::json!({ "detail": detail }),
        response => return Err(other(response)),
    };
    printable(&result)
}

/// Owner endorsements for one directory publication.
pub(super) fn endorse(
    dir: &Path,
    owner: &net_access::KeyPair,
    mailbox: String,
    directory: net_access::DeviceDirectory,
    bind: bool,
) -> Result<String, CliError> {
    let consent = if commands::settings(dir)?.presence.enrollment {
        Some(net_access::presence::DirectoryConsent::create(
            owner,
            &commands::service(dir)?,
            &mailbox,
            &directory,
            now_secs(),
        )?)
    } else {
        None
    };
    let binding = if bind {
        Some(net_access::DirectoryBinding::create(
            owner,
            &mailbox,
            directory.body.identity.clone(),
            now_secs(),
        )?)
    } else {
        None
    };
    super::accepted(admin_call(
        dir,
        &AdminRequest::PublishDeviceDirectory {
            mailbox,
            directory,
            binding,
            consent,
        },
    )?)
}
