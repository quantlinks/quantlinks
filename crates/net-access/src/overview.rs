// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Owner-facing listings shared by the daemon overview and the owner CLI.

use serde::Serialize;
use serde_json::{Value, json};

use crate::error::AccessError;
use crate::key::hex_bytes_for_platform as hex;
use crate::{AccessSnapshot, InvitationSummary, PendingPairing};

/// What an owner compares before approving, with the id `approve` takes.
#[must_use]
pub fn pending(entries: &[PendingPairing]) -> Value {
    Value::Array(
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
    )
}

fn word<T: Serialize>(value: T) -> Result<String, AccessError> {
    Ok(serde_json::from_value(serde_json::to_value(value)?)?)
}

/// Every grant, newest first, in `capability:kind[:resource]` notation.
pub fn grants(snapshot: &AccessSnapshot, now: u64) -> Result<Value, AccessError> {
    let mut ordered: Vec<_> = snapshot.grants.iter().collect();
    ordered.sort_by_key(|grant| core::cmp::Reverse(grant.body.issued_at));
    let mut listed = Vec::with_capacity(ordered.len());
    for grant in ordered {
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
            let capability = word(rule.capability)?;
            for selector in &rule.resources {
                let kind = word(selector.kind)?;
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
    Ok(Value::Array(listed))
}

/// Active invitations without their admission secrets.
#[must_use]
pub fn invitations(entries: &[InvitationSummary]) -> Value {
    Value::Array(
        entries
            .iter()
            .map(|entry| {
                json!({
                    "id": hex(&entry.id),
                    "endpoint": entry.endpoint,
                    "expires_at": entry.expires_at,
                })
            })
            .collect(),
    )
}
