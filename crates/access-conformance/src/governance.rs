// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Directories, field policy, and owner decisions.

use serde_json::{Map, Value, json};

use crate::protocol::{check_rule, grant, resource_id};
use crate::*;

const NAME: &str = "integration.directory.v2";
const DECISION: &str = "access.operation-decision.v2";

fn hex_of(value: &str, length: usize) -> Outcome<()> {
    ensure(
        value.len() == length && is_hex(value),
        "malformed identifier",
    )
}

fn device(entry: &Value) -> Outcome<()> {
    let id = text(entry, "device_id")?;
    ensure(
        (1..=128).contains(&id.len()) && !id.chars().any(char::is_control),
        "invalid device identifier",
    )
}

pub(crate) fn directory(directory: &Value) -> Outcome<Value> {
    let body = at(directory, "body");
    let host = at(body, "host");
    if !host.is_null() {
        let endpoint = text(host, "endpoint")?;
        ensure(
            (1..=128).contains(&endpoint.len()) && endpoint.bytes().all(|b| b.is_ascii_graphic()),
            "invalid host",
        )?;
        resource_id(text(host, "mailbox")?)?;
    }
    let devices = list(at(body, "devices"))?;
    ensure((1..=32).contains(&devices.len()), "invalid device count")?;
    let mut ids = Vec::new();
    let mut keys = Vec::new();
    for entry in devices {
        device(entry)?;
        let (id, key) = (at(entry, "device_id"), at(entry, "encryption_key"));
        ensure(
            !ids.contains(&id) && !keys.contains(&key),
            "duplicate device",
        )?;
        ids.push(id);
        keys.push(key);
    }
    for node in list(at(body, "node_devices"))? {
        let found = ids.iter().position(|id| *id == node);
        ensure(found.is_some(), "invalid node device")?;
        ids.retain(|id| *id != node);
    }
    let key = field(body, "identity")?;
    let message = signed(NAME, "DeviceDirectoryBody", body)?;
    verify(&key, &message, &field(directory, "signature")?)?;
    Ok(
        json!({"identity": digest_hex(&key)?, "version": at(body, "version"), "digest": digest_hex(&message)?}),
    )
}

pub(crate) fn mark(value: &Value) -> Outcome<u64> {
    hex_of(text(value, "identity")?, 96)?;
    hex_of(text(value, "digest")?, 96)?;
    num(value, "version")
}

pub(crate) fn succeeds(held: &Value, next: &Value) -> Outcome<bool> {
    let (old, new) = (mark(held)?, mark(next)?);
    ensure(
        at(held, "identity") == at(next, "identity")
            && (new > old || (new == old && at(held, "digest") == at(next, "digest"))),
        "directory does not succeed",
    )?;
    Ok(new > old)
}

pub(crate) fn locator(locator: &str) -> Outcome<Value> {
    let rest = locator.strip_prefix("qldir://").unwrap_or_default();
    let parts: Vec<&str> = rest.split('/').collect();
    ensure(parts.len() == 3, "bad locator")?;
    let version: u64 = parts[1]
        .parse()
        .map_err(|_| Refused("bad version".into()))?;
    ensure(version.to_string() == parts[1], "bad version")?;
    let found = json!({"identity": parts[0], "version": version, "digest": parts[2]});
    mark(&found)?;
    Ok(found)
}

pub(crate) fn confirm(request: &Value, compared: &str, allow_node: bool) -> Outcome<String> {
    let entry = at(request, "device");
    device(entry)?;
    let seen = digest(&signed(
        "integration.device-request.v2",
        "DeviceRequest",
        request,
    )?)?;
    let given: String = compared
        .chars()
        .filter(|c| *c != '-' && !c.is_whitespace())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    ensure(given == hex(&seen[..16]), "fingerprint mismatch")?;
    ensure(
        allow_node || !flag(request, "node")?,
        "node consent missing",
    )?;
    content::key_id(&field(entry, "encryption_key")?)
}

fn fields<'a>(value: &'a Value, key: &str) -> Outcome<&'a Map<String, Value>> {
    at(value, key)
        .as_object()
        .ok_or_else(|| Refused("expected fields".into()))
}

pub(crate) fn needs_approval(declared: &Value, kind: &str, change: &Value) -> Outcome<bool> {
    let floor: &[&str] = match kind {
        "peer" => &["verified", "blocked"],
        "radio" => &[
            "region_preset",
            "frequency_hz",
            "bandwidth_khz",
            "tx_power_dbm",
            "spreading_factor",
            "coding_rate",
            "device",
            "kind",
        ],
        _ => &[],
    };
    let set = fields(change, "set")?;
    ensure((1..=64).contains(&set.len()), "invalid change size")?;
    let has = |group: &str, name: &String| {
        at(declared, group)
            .as_array()
            .is_some_and(|all| all.iter().any(|v| v == name))
    };
    let mut approval = false;
    for name in set.keys() {
        ensure(
            has("managed_fields", name) && !has("secret_fields", name),
            "field not writable",
        )?;
        approval |=
            floor.contains(&name.as_str()) || at(at(declared, "sensitivity"), name) != "routine";
    }
    Ok(approval)
}

/// Verifies an owner decision and returns whether it approves.
pub(crate) fn decision(
    decision: &Value,
    owner: &[u8],
    service: &[u8],
    pending: &Value,
    now: u64,
) -> Outcome<bool> {
    let (held, answer) = (at(pending, "body"), at(decision, "body"));
    let artifact = at(decision, "artifact");
    let expires = num(answer, "expires_at")?;
    ensure(now < expires, "decision expired")?;
    let message = signed(DECISION, "DecisionBody", answer)?;
    verify(owner, &message, &field(decision, "signature")?)?;
    ensure(
        *text(answer, "artifact")? == digest_hex(&signed(DECISION, "Artifact", artifact)?)?,
        "artifact mismatch",
    )?;
    let (start, end) = (num(held, "requested_at")?, num(held, "expires_at")?);
    hex_of(text(held, "id")?, 48)?;
    hex_of(text(held, "requested_by")?, 96)?;
    resource_id(text(held, "resource")?)?;
    ensure(
        end > start
            && end - start <= 300
            && expires <= end
            && *text(held, "service")? == digest_hex(service)?
            && at(answer, "digest") == at(pending, "digest")
            && *text(pending, "digest")?
                == digest_hex(&signed("access.operation.v2", "OperationBody", held)?)?,
        "decision does not fit the operation",
    )?;
    for key in ["id", "service", "grant_id", "resource", "revision"] {
        ensure(
            at(held, key) == at(answer, key),
            "decision is for another operation",
        )?;
    }
    let operation = at(held, "operation");
    let kind = text(operation, "type")?;
    let approved = flag(answer, "approved")?;
    let target = match kind {
        "change" => {
            let change = at(operation, "change");
            ensure(
                at(change, "expected_revision") == at(held, "revision")
                    && fields(change, "set")?
                        .keys()
                        .eq(fields(operation, "before")?.keys()),
                "change mismatch",
            )?;
            text(change, "resource")?
        }
        "enrollment" => {
            let seen = directory(at(operation, "directory"))?;
            ensure(
                num(&seen, "version")? > num(held, "revision")?,
                "stale enrollment",
            )?;
            text(operation, "mailbox")?
        }
        _ => "node",
    };
    ensure(text(held, "resource")? == target, "resource mismatch")?;
    let asked = at(operation, kind);
    let fits = |terms: &Value| -> Outcome<()> {
        let (from, to) = (num(terms, "issued_at")?, num(terms, "expires_at")?);
        ensure(
            from.saturating_add(60) >= start
                && from < end
                && from <= now.saturating_add(60)
                && to.checked_sub(from) == Some(num(asked, "lifetime_secs")?),
            "artifact lifetime mismatch",
        )
    };
    match (approved, kind, text(artifact, "type")?) {
        (false, _, "none") | (true, "change" | "enrollment", "none") => {}
        (true, "grant", "grant") => {
            list(at(asked, "rules"))?.iter().try_for_each(check_rule)?;
            let issued = at(artifact, "grant");
            grant(issued, owner, now)?;
            let terms = at(issued, "body");
            fits(terms)?;
            ensure(
                field(terms, "subject")? == field(asked, "subject")?
                    && at(terms, "rules") == at(asked, "rules")
                    && field(terms, "server")? == service
                    && at(terms, "pairing_id").is_null(),
                "grant mismatch",
            )?;
        }
        (true, "invitation", "invitation") => {
            let issued = at(artifact, "invitation");
            fits(issued)?;
            let message = signed_tuple(
                "integration.invitation.v1",
                &schema().fields("PairingInvitation", issued, 1)?,
            );
            verify(owner, &message, &field(issued, "signature")?)?;
            ensure(
                field(issued, "server")? == owner
                    && now < num(issued, "expires_at")?
                    && field(issued, "service")? == service
                    && at(issued, "endpoint") == at(asked, "endpoint"),
                "invitation mismatch",
            )?;
        }
        _ => return refuse("artifact does not fit"),
    }
    Ok(approved)
}
