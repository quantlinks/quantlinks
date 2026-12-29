// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Readable listings of pairings and grants, and checks on endpoints.

use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::time::Duration;

use net_access::key::hex_bytes_for_platform as hex;
use net_access::{AccessSnapshot, AdminRequest, AdminResponse, GrantId, PendingPairing};
use serde_json::{Value, json};

use super::presence::printable;
use super::{CliError, admin_call, now_secs};

fn unexpected() -> CliError {
    "unexpected response".into()
}

/// What an owner compares before approving, with the id `approve` takes.
pub(super) fn pending(entries: &[PendingPairing]) -> Result<String, CliError> {
    printable(&Value::Array(
        entries
            .iter()
            .map(|entry| {
                json!({
                    "id": hex(&entry.id),
                    "label": entry.label,
                    "sas": entry.ceremony.authenticating_string,
                    "client": entry.ceremony.transcript.client.identifier(),
                    "expires_at": entry.expires_at,
                })
            })
            .collect(),
    ))
}

pub(super) fn snapshot(state_dir: &Path) -> Result<AccessSnapshot, CliError> {
    match admin_call(state_dir, &AdminRequest::Snapshot)? {
        AdminResponse::Snapshot { snapshot } => Ok(snapshot),
        AdminResponse::Error { message, .. } => Err(CliError(message)),
        _ => Err(unexpected()),
    }
}

fn word(encoded: Value) -> Result<String, CliError> {
    Ok(serde_json::from_value(encoded)?)
}

/// Every grant on this node, newest first, in `--grant` notation.
pub(super) fn grants(state_dir: &Path) -> Result<String, CliError> {
    let mut snapshot = snapshot(state_dir)?;
    snapshot
        .grants
        .sort_by_key(|grant| core::cmp::Reverse(grant.body.issued_at));
    let now = now_secs();
    let mut listed = Vec::new();
    for grant in &snapshot.grants {
        let id = grant.id()?;
        let state = if snapshot.revoked.contains(&id) {
            "revoked"
        } else if now >= grant.body.expires_at {
            "expired"
        } else {
            "active"
        };
        let mut rules = Vec::new();
        for rule in &grant.body.rules {
            let capability = word(serde_json::to_value(rule.capability)?)?;
            for selector in &rule.resources {
                let kind = word(serde_json::to_value(selector.kind)?)?;
                rules.push(match &selector.id {
                    Some(resource) => format!("{capability}:{kind}:{resource}"),
                    None => format!("{capability}:{kind}"),
                });
            }
        }
        listed.push(json!({
            "id": id.as_str(),
            "client": grant.body.subject.identifier(),
            "state": state,
            "issued_at": grant.body.issued_at,
            "expires_at": grant.body.expires_at,
            "rules": rules,
        }));
    }
    printable(&Value::Array(listed))
}

/// Grants of one application that are still in force.
pub(super) fn live_grants(
    snapshot: &AccessSnapshot,
    client: &str,
) -> Result<Vec<GrantId>, CliError> {
    let now = now_secs();
    let mut found = Vec::new();
    for grant in &snapshot.grants {
        let id = grant.id()?;
        if grant.body.subject.identifier() == client
            && now < grant.body.expires_at
            && !snapshot.revoked.contains(&id)
        {
            found.push(id);
        }
    }
    if found.is_empty() {
        return Err("that client holds no active grant on this daemon".into());
    }
    Ok(found)
}

/// Refuses invitation endpoints that no client could dial.
pub(super) fn check_endpoint(endpoint: &str) -> Result<(), CliError> {
    let advice =
        || CliError("give the address clients connect to, such as quic://node.example:7443".into());
    let rest = endpoint.strip_prefix("quic://").unwrap_or(endpoint);
    let (host, port) = if let Ok(address) = rest.parse::<SocketAddr>() {
        (Some(address.ip()), address.port())
    } else {
        let (name, port) = rest.rsplit_once(':').ok_or_else(advice)?;
        let named = !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
        if !named {
            return Err(advice());
        }
        (None::<IpAddr>, port.parse().map_err(|_| advice())?)
    };
    if port == 0 || host.is_some_and(|ip| ip.is_unspecified()) {
        return Err(advice());
    }
    Ok(())
}

/// Waits briefly for a running node to pick up a newly installed owner key,
/// so the next command finds access open.
pub(super) fn await_access(state_dir: &Path) {
    let running = [
        "desktop",
        "headless-relay",
        "field-relay",
        "appliance",
        "ci",
    ]
    .into_iter()
    .any(|role| {
        let endpoint = net_local_ipc::LocalEndpoint::for_state_dir(state_dir, role);
        net_local_ipc::LocalConnection::connect(&endpoint).is_ok()
    });
    // A node that is still starting, or listens elsewhere, gets a shorter wait.
    let attempts = if running {
        40_u8
    } else if state_dir.join("netd.lock").exists() {
        12
    } else {
        0
    };
    for _attempt in 0..attempts {
        if admin_call(state_dir, &AdminRequest::Info).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(125));
    }
}

#[cfg(test)]
mod tests {
    use super::check_endpoint;

    #[test]
    fn invitation_endpoints_must_be_dialable() {
        for good in [
            "192.0.2.1:7443",
            "quic://[2001:db8::1]:7443",
            "node.example:7443",
        ] {
            assert!(check_endpoint(good).is_ok(), "{good}");
        }
        for bad in [
            "0.0.0.0:7443",
            "quic://[::]:7443",
            "host:0",
            "host",
            "https://h:1",
            ":9",
        ] {
            assert!(check_endpoint(bad).is_err(), "{bad}");
        }
    }
}
