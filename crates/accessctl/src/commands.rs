// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Commands that read node state and submit owner-signed settings.

use std::path::Path;

use net_access::command::{NodeSettings, OwnerCommand, SignedCommand};
use net_access::{AdminRequest, AdminResponse, KeyPair, PublicKey};

use super::{CliError, accepted, admin_call, now_secs, unlock_owner};

const COMMAND_LIFETIME: u64 = 3600;

pub(super) fn report(state_dir: &Path, request: &AdminRequest) -> Result<String, CliError> {
    let value = serde_json::to_value(match admin_call(state_dir, request)? {
        AdminResponse::Error { message, .. } => return Err(CliError(message)),
        other => other,
    })?;
    let body = value
        .as_object()
        .and_then(|map| map.iter().find(|(name, _)| *name != "kind"))
        .map_or(&value, |(_, body)| body);
    Ok(serde_json::to_string_pretty(body)?)
}

pub(super) fn read_file(path: &str) -> Result<Vec<u8>, CliError> {
    std::fs::read(path).map_err(|error| CliError(format!("{path}: {error}")))
}

pub(super) fn service(state_dir: &Path) -> Result<PublicKey, CliError> {
    match admin_call(state_dir, &AdminRequest::Info)? {
        AdminResponse::Info { service, .. } => Ok(service),
        AdminResponse::Error { message, .. } => Err(CliError(message)),
        _ => Err("unexpected response".into()),
    }
}

pub(super) fn settings(state_dir: &Path) -> Result<NodeSettings, CliError> {
    match admin_call(state_dir, &AdminRequest::Settings)? {
        AdminResponse::Settings { settings } => Ok(settings),
        AdminResponse::Error { message, .. } => Err(CliError(message)),
        _ => Err("unexpected response".into()),
    }
}

pub(super) fn submit(
    state_dir: &Path,
    owner: &KeyPair,
    action: OwnerCommand,
) -> Result<String, CliError> {
    let command = SignedCommand::create(
        owner,
        &service(state_dir)?,
        settings(state_dir)?.sequence + 1,
        now_secs() + COMMAND_LIFETIME,
        action,
    )?;
    accepted(admin_call(
        state_dir,
        &AdminRequest::SubmitCommand { command },
    )?)
}

pub(super) fn ingress_set(
    state_dir: &Path,
    passphrase: &Path,
    file: &str,
) -> Result<String, CliError> {
    let policy: net_access::command::IngressPolicy = serde_json::from_slice(&read_file(file)?)?;
    policy.validate()?;
    let (owner, _) = unlock_owner(state_dir, passphrase)?;
    submit(state_dir, &owner, OwnerCommand::SetIngress { policy })
}
