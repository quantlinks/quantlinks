// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Evaluates the published access vectors.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::content::Header;
use crate::protocol::{Mark, Trust};
use crate::*;

/// Server-internal vector kinds that a client does not implement.
pub const SERVER_ONLY: &[&str] = &[
    "admission",
    "admission-source",
    "config-intent",
    "delivery-envelope",
    "exchange-message",
    "ingress",
    "operation-review",
    "relay-link",
    "relay-policy",
    "store-key",
];

/// Computes the outcome of one vector, or `None` for an unsupported kind.
#[must_use]
pub fn evaluate(kind: &str, input: &Value) -> Option<Value> {
    if SERVER_ONLY.contains(&kind) {
        return None;
    }
    match run(kind, input) {
        Ok(Some(mut out)) => {
            out["accepted"] = json!(true);
            Some(out)
        }
        Ok(None) => None,
        Err(_) => Some(json!({"accepted": false})),
    }
}

fn spans(header: &Header) -> Outcome<Value> {
    let chunks: Vec<(u64, u64)> = (0..header.count())
        .map(|i| header.span(i))
        .collect::<Outcome<_>>()?;
    Ok(json!({"header_length": header.size, "chunks": chunks}))
}

fn compact(input: &Value, key: &str) -> Outcome<Vec<u8>> {
    unb64(text(input, key)?)
}

fn canonical(kind: &str, input: &Value) -> Outcome<(Value, String)> {
    let value = schema().decode(kind, text(input, "json")?.as_bytes())?;
    let encoded = schema().encode(kind, &value)?;
    Ok((value, encoded))
}

fn optional_record(input: &Value, key: &str) -> Outcome<Value> {
    match at(input, key) {
        Value::Null => Ok(Value::Null),
        other => schema().normalize("RevocationEpoch", other),
    }
}

fn rules(input: &Value, key: &str) -> Outcome<Vec<Value>> {
    list(at(input, key))?
        .iter()
        .map(|r| schema().normalize("CapabilityRule", r))
        .collect()
}

fn run(kind: &str, i: &Value) -> Outcome<Option<Value>> {
    let now = || num(i, "now");
    Ok(Some(match kind {
        "base64" => json!({"bytes": hex(&compact(i, "text")?)}),
        "container-preamble" => {
            json!({"header_length": content::header_length(&hexed(i, "bytes")?)?})
        }
        "object" => {
            let bytes = hexed(i, "bytes")?;
            let header = Header::object(&bytes, now()?)?;
            header.chunks(&bytes)?;
            let mut out = spans(&header)?;
            out["object_id"] = json!(hex(&header.id));
            out["mailbox"] = at(at(&header.body, "recipient"), "mailbox").clone();
            out["length"] = json!(header.length);
            out
        }
        kind @ ("object-header" | "object-range") => {
            let ranged = kind == "object-range";
            let bytes = hexed(i, if ranged { "header" } else { "bytes" })?;
            let header = Header::object(&bytes, now()?)?;
            ensure(header.size == bytes.len(), "trailing bytes")?;
            if ranged {
                header.check(num(i, "index")?, &hexed(i, "chunk")?)?;
                json!({})
            } else {
                spans(&header)?
            }
        }
        "object-open" => {
            let (device, public) = (compact(i, "device_private")?, compact(i, "device_public")?);
            let (meta, opened) =
                content::open_object(&hexed(i, "bytes")?, now()?, &device, &public)?;
            json!({"metadata": meta, "plaintext": hex(&opened)})
        }
        "service-delivery" => {
            let service = hexed(i, "service")?;
            let (header, opened) = content::open_delivery(&hexed(i, "bytes")?, &service)?;
            json!({"object_id": hex(&header.id), "plaintext": hex(&opened)})
        }
        "request" => {
            let (value, encoded) = canonical("Request", i)?;
            let gate = at(schema().registry("gated_methods"), text(&value, "method")?);
            json!({"canonical": encoded, "capability": gate})
        }
        "response" => json!({"canonical": canonical("Response", i)?.1}),
        "stream-frame" => {
            let (value, encoded) = canonical("StreamFrame", i)?;
            if at(&value, "kind") == "data" {
                let max = schema().limit("stream_frame")? as usize;
                ensure(
                    (1..=max).contains(&field(&value, "data")?.len()),
                    "bad payload",
                )?;
            }
            json!({"canonical": encoded})
        }
        "frame-length" => {
            let stage = match text(i, "stage")? {
                "handshake" => "handshake_frame",
                "established" => "control_frame",
                _ => return refuse("unknown stage"),
            };
            json!({"length": protocol::frame_length(&hexed(i, "prefix")?, stage)?})
        }
        "frame" => {
            let bytes = hexed(i, "bytes")?;
            let prefix = bytes.get(..4).unwrap_or_default();
            let end = 4 + protocol::frame_length(prefix, "control_frame")?;
            ensure(bytes.len() >= end, "truncated frame")?;
            let value = schema().decode("Request", &bytes[4..end])?;
            json!({"canonical": schema().encode("Request", &value)?, "rest": bytes.len() - end})
        }
        "negotiate" => {
            json!({"agreed": protocol::negotiate(at(i, "offered"), at(i, "supported"))?})
        }
        "handshake" => {
            let hello = typed("ClientHello", i, "hello")?;
            let challenge = typed("ServerChallenge", i, "challenge")?;
            let proof = typed("ClientProof", i, "proof")?;
            let exporter = optional(i, "exporter")?;
            let exporter = exporter.as_deref();
            ensure(
                *text(i, "service")? == digest_hex(&field(&challenge, "server")?)?,
                "service",
            )?;
            let message = protocol::proof_message(&hello, &challenge, exporter)?;
            verify(
                &field(&hello, "subject")?,
                &message,
                &field(&proof, "signature")?,
            )?;
            let binding = protocol::session_binding(&message, exporter)?;
            json!({"binding": hex(&binding), "agreed": at(&challenge, "capabilities")})
        }
        "data-proof" => {
            let proof = typed("DataProof", i, "proof")?;
            let challenge = typed("StreamChallenge", i, "challenge")?;
            let outer = at(&proof, "ticket");
            let message = protocol::data_message(
                &challenge,
                outer,
                optional(i, "exporter")?.as_deref(),
                at(&proof, "epochs") == true,
            )?;
            verify(
                &field(at(outer, "ticket"), "subject")?,
                &message,
                &field(&proof, "signature")?,
            )?;
            json!({"binding": digest_hex(&message)?})
        }
        "ticket" => {
            let outer = typed("DataTicket", i, "ticket")?;
            let (what, t) = protocol::ticket(&outer, &compact(i, "service")?, now()?)?;
            if what == "stream" {
                json!({"kind": what, "service": at(t, "service_id")})
            } else {
                json!({"kind": what, "purpose": at(t, "purpose"), "offset": at(t, "offset"), "length": at(t, "length")})
            }
        }
        "ticket-replay" => {
            let steps: Vec<([u8; 24], u64, u64)> = serde_json::from_value(at(i, "steps").clone())?;
            let mut seen = BTreeMap::new();
            let consumed: Vec<bool> = steps
                .into_iter()
                .take(256)
                .map(|(id, expires, now)| {
                    now < expires && {
                        seen.retain(|_, end| now < *end);
                        seen.insert(id, expires).is_none()
                    }
                })
                .collect();
            json!({"consumed": consumed})
        }
        "authorization" => {
            let rule = typed("CapabilityRule", i, "rule")?;
            protocol::check_rule(&rule)?;
            protocol::resource_id(text(i, "id")?)?;
            let capability = typed("IntegrationCapability", i, "capability")?;
            let what = typed("ResourceKind", i, "kind")?;
            let allowed = *at(&rule, "capability") == capability
                && list(at(&rule, "resources"))?
                    .iter()
                    .any(|s| protocol::covers(s, &what, at(i, "id")));
            json!({"allowed": allowed})
        }
        "attenuation" => {
            let wanted = rules(i, "requested")?;
            protocol::narrow(&rules(i, "parent")?, &wanted)?;
            json!({"rules": wanted})
        }
        "grant" => {
            json!({"id": protocol::grant(&typed("Grant", i, "grant")?, &compact(i, "owner")?, now()?)?})
        }
        "pairing" => {
            let approval = typed("PairingApproval", i, "approval")?;
            let id = protocol::approval(&approval, &compact(i, "owner")?, now()?)?;
            json!({"id": id, "code": protocol::pairing_code(at(&approval, "transcript"))?})
        }
        "revocation" => {
            let record = typed("RevocationEpoch", i, "record")?;
            typed("GrantId", i, "grant")?;
            let (seen, revokes) =
                protocol::revocation(&record, &compact(i, "owner")?, at(i, "grant"))?;
            let previous = optional_record(i, "previous")?;
            if !previous.is_null() {
                protocol::follows(&record, &previous)?;
            }
            json!({"digest": seen, "revokes": revokes})
        }
        "epoch-notice" => {
            let trust = Trust {
                owner: hexed(i, "owner")?,
                service: hexed(i, "service")?,
                grant: text(i, "grant")?.into(),
            };
            let notice = typed("EpochNotice", i, "notice")?;
            let body = protocol::notice_body(&trust, &notice, &hexed(i, "binding")?)?;
            json!({"epoch": at(&body, "epoch"), "revoked": at(&body, "revoked")})
        }
        "epoch-advance" => {
            let held = at(i, "mark");
            let mut mark = Mark {
                epoch: num(held, "epoch")?,
                record: at(held, "record").clone(),
                unsigned: list(at(held, "unsigned"))?.to_vec(),
            };
            let changed = mark.advance(num(i, "epoch")?, at(i, "record"), num(i, "floor")?)?;
            json!({"changed": changed, "epoch": mark.epoch})
        }
        "owner-command" => {
            let command = typed("SignedCommand", i, "command")?;
            let sequence =
                protocol::command(&command, &hexed(i, "owner")?, &hexed(i, "service")?, now()?)?;
            json!({"sequence": sequence})
        }
        "directory" => {
            let directory = typed("DeviceDirectory", i, "directory")?;
            let mark = governance::directory(&directory)?;
            let (expires, now) = (num(at(&directory, "body"), "expires_at")?, now()?);
            ensure(
                now < expires && expires - now <= 366 * 86_400 + 300,
                "stale directory",
            )?;
            mark
        }
        "directory-advance" => {
            let (held, next) = (
                typed("DirectoryMark", i, "held")?,
                typed("DirectoryMark", i, "next")?,
            );
            json!({"advanced": governance::succeeds(&held, &next)?})
        }
        "directory-locator" => json!({"mark": governance::locator(text(i, "locator")?)?}),
        "device-request" => {
            let request = typed("DeviceRequest", i, "request")?;
            let id =
                governance::confirm(&request, text(i, "fingerprint")?, flag(i, "allow_node")?)?;
            json!({"key_id": id})
        }
        "field-policy" => {
            let declared = typed("ResourceSchema", i, "schema")?;
            let change = typed("ChangeRequest", i, "change")?;
            typed("ResourceKind", i, "kind")?;
            json!({"approval": governance::needs_approval(&declared, text(i, "kind")?, &change)?})
        }
        "operation-decision" => {
            let approved = governance::decision(
                &typed("OperationDecision", i, "decision")?,
                &hexed(i, "owner")?,
                &hexed(i, "service")?,
                &typed("PendingOperation", i, "pending")?,
                now()?,
            )?;
            json!({"approved": approved})
        }
        "relay-frame" => json!({"roundtrip": hex(&relay::frame(&hexed(i, "bytes")?)?)}),
        "relay-window" => {
            let size: u32 = serde_json::from_value(at(i, "window").clone())?;
            json!({"results": relay::window(u64::from(size), list(at(i, "steps"))?)?})
        }
        "relay-target" => {
            let via: Option<String> = serde_json::from_value(at(i, "node").clone())?;
            json!({"resource": relay::target(text(i, "service_id")?, via.as_deref())?})
        }
        "relay-path" => {
            let report = relay::path(at(i, "legs"), at(i, "fast_path"), flag(i, "complete")?)?;
            let wants = typed("PathRequirements", i, "requires")?;
            json!({"refusal": relay::refusal(&report, &wants)?, "path": report})
        }
        "relay-keys" => {
            let (shared, seen) = (hexed(i, "shared")?, fixed(&hexed(i, "transcript")?)?);
            let key = |label| relay::derive(&shared, &seen, label).map(|k| hex(&k));
            json!({"caller": key("caller")?, "host": key("host")?, "export": key("export")?})
        }
        _ => return Ok(None),
    }))
}

/// Explains why a vector was refused.
#[must_use]
pub fn refusal(kind: &str, input: &Value) -> Option<Refused> {
    run(kind, input).err()
}

/// Compares every client-visible vector in a published document and
/// returns how many ran.
pub fn check(document: &[u8]) -> Outcome<usize> {
    let document: Value = serde_json::from_slice(document)?;
    let mut count = 0;
    let mut failures = Vec::new();
    for case in list(at(&document, "vectors"))? {
        let (id, kind, input) = (text(case, "id")?, text(case, "kind")?, at(case, "input"));
        if SERVER_ONLY.contains(&kind) {
            continue;
        }
        count += 1;
        match evaluate(kind, input) {
            Some(got) if got == *at(case, "expected") => {}
            Some(got) => failures.push(format!(
                "{id}: got {} {:?}",
                got.to_string().chars().take(400).collect::<String>(),
                refusal(kind, input)
            )),
            None => failures.push(format!("{id}: unknown kind {kind}")),
        }
    }
    ensure(failures.is_empty(), &failures.join("\n"))?;
    Ok(count)
}
