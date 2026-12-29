// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Evaluators behind the published access vectors and the fuzz target.

mod contract;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::channel::{DataProof, DataReply};
use crate::error::AccessError;
use crate::key::{PublicKey, hex};

fn bad(name: &str) -> AccessError {
    AccessError::Invalid(format!("vector input {name} is malformed"))
}

fn text<'a>(input: &'a Value, name: &str) -> Result<&'a str, AccessError> {
    input
        .get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| bad(name))
}

fn number(input: &Value, name: &str) -> Result<u64, AccessError> {
    input
        .get(name)
        .and_then(Value::as_u64)
        .ok_or_else(|| bad(name))
}

fn typed<T: DeserializeOwned>(input: &Value, name: &str) -> Result<T, AccessError> {
    Ok(serde_json::from_value(
        input.get(name).cloned().ok_or_else(|| bad(name))?,
    )?)
}

fn unhex(text: &str) -> Result<Vec<u8>, AccessError> {
    if !text.len().is_multiple_of(2)
        || !text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(bad("hex"));
    }
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            core::str::from_utf8(pair)
                .ok()
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
                .ok_or_else(|| bad("hex"))
        })
        .collect()
}

fn bytes(input: &Value, name: &str) -> Result<Vec<u8>, AccessError> {
    unhex(text(input, name)?)
}

fn accepted(mut fields: Value) -> Value {
    if let Some(map) = fields.as_object_mut() {
        map.insert("accepted".into(), Value::Bool(true));
    }
    fields
}

fn layout_fields(layout: &crate::ChunkLayout) -> Result<Value, AccessError> {
    let spans = (0..layout.count())
        .map(|index| layout.span(index))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({"header_length": layout.header_len(), "chunks": spans}))
}

fn evaluate(kind: &str, input: &Value) -> Option<Result<Value, AccessError>> {
    Some(match kind {
        "base64" => (|| {
            let decoded = crate::wire::decode_base64(text(input, "text")?)?;
            Ok(json!({"bytes": hex(&decoded)}))
        })(),
        "container-preamble" => (|| {
            Ok(json!({"header_length": crate::content::header_length(&bytes(input, "bytes")?)?}))
        })(),
        "object" => (|| {
            let object = crate::ObjectDocument::decode(&bytes(input, "bytes")?)?;
            object.body.check_time(number(input, "now")?)?;
            let mut fields = layout_fields(&object.layout()?)?;
            if let Some(map) = fields.as_object_mut() {
                map.insert("object_id".into(), json!(hex(object.id.as_bytes())));
                map.insert("mailbox".into(), json!(object.body.recipient.mailbox));
                map.insert("length".into(), json!(object.body.length));
            }
            Ok(fields)
        })(),
        "object-header" => (|| {
            let header =
                crate::ObjectHeader::verify(&bytes(input, "bytes")?, number(input, "now")?)?;
            layout_fields(header.layout())
        })(),
        "service-delivery" => (|| {
            let service = PublicKey::new(bytes(input, "service")?)?;
            let delivery = crate::ServiceObjectDelivery::decode(&bytes(input, "bytes")?, &service)?;
            Ok(
                json!({"object_id": hex(delivery.object_id.as_bytes()), "plaintext": hex(&delivery.plaintext)}),
            )
        })(),
        "request" => (|| {
            let request: crate::Request = serde_json::from_str(text(input, "json")?)?;
            Ok(json!({
                "canonical": serde_json::to_string(&request)?,
                "capability": request.required_capability(),
            }))
        })(),
        "response" => (|| {
            let response: crate::Response = serde_json::from_str(text(input, "json")?)?;
            Ok(json!({"canonical": serde_json::to_string(&response)?}))
        })(),
        "negotiate" => (|| {
            let offered: Vec<String> = typed(input, "offered")?;
            let supported: Vec<String> = typed(input, "supported")?;
            Ok(json!({"agreed": crate::protocol::negotiate(&offered, &supported)?}))
        })(),
        "authorization" => (|| {
            let rule: crate::CapabilityRule = typed(input, "rule")?;
            rule.validate()?;
            let id = crate::ResourceId::new(text(input, "id")?)?;
            Ok(
                json!({"allowed": rule.allows(typed(input, "capability")?, typed(input, "kind")?, &id)}),
            )
        })(),
        "config-intent" => (|| {
            let intent: crate::protocol::ChangeIntent = typed(input, "intent")?;
            Ok(
                json!({"applied": intent.applied(number(input, "generation")?, &typed(input, "current")?)}),
            )
        })(),
        "store-key" => (|| {
            let (table, key) = crate::store::decode_key(text(input, "key")?)?;
            Ok(json!({"table": table.name(), "key": key}))
        })(),
        "delivery-envelope" => (|| {
            let envelope = crate::delivery::Envelope::decode(&bytes(input, "bytes")?)?;
            Ok(json!({"roundtrip": hex(&envelope.encode())}))
        })(),
        "ingress" => (|| {
            let policy: crate::command::IngressPolicy = typed(input, "policy")?;
            policy.validate()?;
            let verdict = policy.admit(
                text(input, "peer")?,
                text(input, "mailbox")?,
                text(input, "sender")?,
                number(input, "size")?,
                number(input, "used")?,
                typed(input, "hosted")?,
            );
            Ok(
                json!({"refusal": verdict.err().map(|error| crate::delivery::Refusal::from(&error))}),
            )
        })(),
        "owner-command" => (|| {
            let command: crate::command::SignedCommand = typed(input, "command")?;
            let body = command.verify(
                &PublicKey::new(bytes(input, "owner")?)?,
                &PublicKey::new(bytes(input, "service")?)?,
                number(input, "now")?,
            )?;
            Ok(json!({"sequence": body.sequence}))
        })(),
        "epoch-notice" => (|| {
            let notice: crate::epoch::EpochNotice = typed(input, "notice")?;
            let body = notice.verify(
                &PublicKey::new(bytes(input, "owner")?)?,
                &PublicKey::new(bytes(input, "service")?)?,
                &typed(input, "grant")?,
                &bytes(input, "binding")?,
            )?;
            Ok(json!({"epoch": body.epoch, "revoked": body.revoked}))
        })(),
        "epoch-advance" => (|| {
            let mut mark: crate::epoch::EpochMark = typed(input, "mark")?;
            let record: Option<crate::RevocationEpoch> = typed(input, "record")?;
            let changed = mark.advance(
                number(input, "epoch")?,
                record.as_ref(),
                None,
                number(input, "floor")?,
            )?;
            Ok(json!({"changed": changed, "epoch": mark.epoch}))
        })(),
        "directory" => (|| {
            let directory: crate::DeviceDirectory = typed(input, "directory")?;
            directory.verify()?;
            directory.check_fresh(number(input, "now")?)?;
            let mark = directory.mark()?;
            Ok(json!({"identity": mark.identity, "version": mark.version, "digest": mark.digest}))
        })(),
        "directory-advance" => (|| {
            let held: crate::identity::DirectoryMark = typed(input, "held")?;
            let next: crate::identity::DirectoryMark = typed(input, "next")?;
            held.validate()?;
            next.validate()?;
            Ok(json!({"advanced": held.succeeds(&next)?}))
        })(),
        "directory-locator" => (|| {
            let mark = crate::identity::DirectoryMark::from_locator(text(input, "locator")?)?;
            Ok(json!({"mark": mark}))
        })(),
        "device-request" => (|| {
            let request: crate::identity::DeviceRequest = typed(input, "request")?;
            let entry =
                request.confirm(text(input, "fingerprint")?, typed(input, "allow_node")?)?;
            Ok(json!({"key_id": entry.encryption_key.key_id()?}))
        })(),
        "exchange-message" => (|| {
            let message =
                crate::exchange::ExchangeMessage::decode(text(input, "json")?.as_bytes())?;
            Ok(json!({"canonical": serde_json::to_string(&message)?}))
        })(),
        "field-policy" => (|| {
            let schema: crate::ResourceSchema = typed(input, "schema")?;
            let change: crate::ChangeRequest = typed(input, "change")?;
            Ok(json!({"approval": schema.needs_approval(typed(input, "kind")?, &change)?}))
        })(),
        "operation-review" => (|| {
            let pending: crate::presence::PendingOperation = typed(input, "pending")?;
            Ok(json!({"review": pending.review()?}))
        })(),
        "operation-decision" => (|| {
            let decision: crate::presence::OperationDecision = typed(input, "decision")?;
            decision.verify(
                &PublicKey::new(bytes(input, "owner")?)?,
                &PublicKey::new(bytes(input, "service")?)?,
                &typed(input, "pending")?,
                number(input, "now")?,
            )?;
            Ok(json!({"approved": decision.body.approved}))
        })(),
        "relay-frame" => (|| {
            let frame = crate::relay::RelayFrame::decode(&bytes(input, "bytes")?)?;
            Ok(json!({"roundtrip": hex(&frame.encode())}))
        })(),
        "relay-link" => (|| {
            let packet = crate::relay::link::Packet::decode(&bytes(input, "bytes")?)?;
            Ok(json!({"roundtrip": hex(&packet.encode())}))
        })(),
        "relay-policy" => (|| {
            let policy: crate::relay::RelayPolicy = typed(input, "policy")?;
            policy.validate()?;
            let limits: Vec<_> = policy
                .endpoints
                .iter()
                .map(crate::relay::ApplicationEndpoint::bounds)
                .collect();
            Ok(json!({"limits": limits}))
        })(),
        "relay-window" => (|| {
            let mut window = crate::relay::Window::new(typed(input, "window")?);
            let steps: Vec<(bool, u32)> = typed(input, "steps")?;
            let mut results = Vec::new();
            for (credit, value) in steps.into_iter().take(1024) {
                let ok = if credit {
                    window.give(value)
                } else {
                    window.take(usize::try_from(value).unwrap_or(usize::MAX))
                };
                results.push((ok, window.available()));
            }
            Ok(json!({"results": results}))
        })(),
        "relay-target" => (|| {
            let node: Option<String> = typed(input, "node")?;
            Ok(
                json!({"resource": crate::relay::target_resource(text(input, "service_id")?, node.as_deref())?}),
            )
        })(),
        "relay-path" => (|| {
            let path = crate::relay::PathReport::build(
                typed(input, "legs")?,
                typed(input, "fast_path")?,
                typed(input, "complete")?,
            );
            path.validate()?;
            let requires: crate::relay::PathRequirements = typed(input, "requires")?;
            Ok(json!({"path": path, "refusal": requires.check(&path).err()}))
        })(),
        "relay-keys" => (|| {
            let transcript = bytes(input, "transcript")?
                .try_into()
                .map_err(|_| bad("transcript"))?;
            let [forward, backward, exported] =
                crate::relay::secure::derive(&bytes(input, "shared")?, &transcript)?;
            Ok(json!({"caller": hex(&forward), "host": hex(&backward), "export": hex(&exported)}))
        })(),
        "frame-length" => (|| {
            let prefix = bytes(input, "prefix")?
                .try_into()
                .map_err(|_| bad("prefix"))?;
            let limit = match text(input, "stage")? {
                "handshake" => crate::admission::MAX_HANDSHAKE_FRAME,
                "established" => crate::protocol::MAX_CONTROL_FRAME,
                _ => return Err(bad("stage")),
            };
            Ok(json!({"length": crate::protocol::frame_length(prefix, limit)?}))
        })(),
        "admission-source" => (|| {
            let address: core::net::IpAddr = text(input, "address")?
                .parse()
                .map_err(|_| bad("address"))?;
            Ok(json!({"source": crate::admission::source_of(address).to_string()}))
        })(),
        "admission" => (|| {
            let steps: Vec<crate::admission::AdmissionStep> = typed(input, "steps")?;
            Ok(json!({"refusals": crate::admission::replay(typed(input, "limits")?, &steps)?}))
        })(),
        "data-proof" => (|| {
            let proof: DataProof = typed(input, "proof")?;
            let challenge = typed(input, "challenge")?;
            let exporter: Option<String> = typed(input, "exporter")?;
            let exporter: Option<[u8; 48]> = exporter
                .map(|text| unhex(&text)?.try_into().map_err(|_| bad("exporter")))
                .transpose()?;
            proof.verify(&challenge, exporter.as_ref())?;
            Ok(json!({"binding": hex(&proof.binding(&challenge, exporter.as_ref())?)}))
        })(),
        _ => return contract::evaluate(kind, input),
    })
}

/// Computes the output of one vector. Returns `None` for an unknown kind.
#[must_use]
pub fn run(kind: &str, input: &Value) -> Option<Value> {
    evaluate(kind, input).map(|result| match result {
        Ok(fields) => accepted(fields),
        Err(_) => json!({"accepted": false}),
    })
}

/// Checks that one vector produces exactly `expected`.
pub fn check(kind: &str, input: &Value, expected: &Value) -> Result<(), String> {
    let actual = run(kind, input).ok_or_else(|| format!("unknown access vector kind {kind}"))?;
    if actual == *expected {
        Ok(())
    } else {
        Err(format!("expected {expected}, got {actual}"))
    }
}

fn parse<T: DeserializeOwned>(data: &[u8]) {
    drop(serde_json::from_slice::<T>(data));
}

/// Feeds untrusted bytes to every access decoder.
pub fn fuzz(data: &[u8]) {
    drop(crate::content::header_length(data));
    if let Ok(object) = crate::ObjectDocument::decode(data) {
        drop(object.encode());
    }
    drop(crate::ObjectHeader::parse(data));
    if let Ok(text) = core::str::from_utf8(data) {
        drop(crate::wire::decode_base64(text));
        drop(crate::store::decode_key(text));
    }
    let mut cursor = data;
    drop(crate::read_frame::<crate::Request, _>(&mut cursor));
    parse::<crate::Request>(data);
    parse::<crate::Response>(data);
    parse::<crate::ClientHello>(data);
    parse::<crate::ServerChallenge>(data);
    parse::<crate::Welcome>(data);
    parse::<crate::AdminRequest>(data);
    parse::<crate::PairingClientRequest>(data);
    parse::<DataProof>(data);
    if let Ok(envelope) = crate::delivery::Envelope::decode(data) {
        drop(envelope.encode());
    }
    crate::delivery::fuzz(data);
    crate::relay::fuzz(data);
    crate::admission::fuzz(data);
    contract::fuzz(data);
    let mut cursor = data;
    drop(crate::protocol::read_frame_within::<crate::ClientHello, _>(
        &mut cursor,
        crate::admission::MAX_HANDSHAKE_FRAME,
    ));
    parse::<crate::command::IngressPolicy>(data);
    if let Ok(command) = serde_json::from_slice::<crate::command::SignedCommand>(data) {
        drop(command.inspect());
    }
    parse::<DataReply>(data);
    if let Ok(notice) = serde_json::from_slice::<crate::epoch::EpochNotice>(data) {
        drop(notice.inspect());
    }
    parse::<crate::epoch::EpochBody>(data);
    if let Ok(mut mark) = serde_json::from_slice::<crate::epoch::EpochMark>(data) {
        let floor = mark.epoch;
        drop(mark.advance(floor.saturating_add(1), None, None, floor));
    }
    if let Ok(directory) = serde_json::from_slice::<crate::DeviceDirectory>(data) {
        drop(directory.check_fresh(u64::MAX >> 1));
        drop(directory.verify());
    }
    if let Ok(request) = serde_json::from_slice::<crate::identity::DeviceRequest>(data) {
        drop(request.confirm("", false));
    }
    if let Ok(record) = serde_json::from_slice::<crate::protocol::IdentityRecord>(data) {
        drop(record.usable(""));
    }
    drop(crate::exchange::ExchangeMessage::decode(data));
    if let Ok(locator) = core::str::from_utf8(data) {
        drop(crate::identity::DirectoryMark::from_locator(locator));
    }
    parse::<crate::offline::AdminBundle>(data);
    parse::<crate::offline::AdminExport>(data);
    parse::<crate::presence::Proposal>(data);
    parse::<crate::presence::OperationDecision>(data);
    parse::<crate::presence::PresencePolicy>(data);
    if let Ok(pending) = serde_json::from_slice::<crate::presence::PendingOperation>(data) {
        drop(pending.review());
    }
    if let Ok((schema, change)) =
        serde_json::from_slice::<(crate::ResourceSchema, crate::ChangeRequest)>(data)
    {
        drop(schema.needs_approval(crate::ResourceKind::Radio, &change));
    }
    parse::<crate::ObjectBody>(data);
    parse::<crate::protocol::ChangeIntent>(data);
    parse::<crate::protocol::OutboxEntry>(data);
    parse::<crate::protocol::QuotaRecord>(data);
    parse::<crate::transfer::ObjectIndexEntry>(data);
    if let Ok(frame) = serde_json::from_slice::<crate::StreamFrame>(data) {
        drop(frame.validate());
    }
}
