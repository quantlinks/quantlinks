// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! The published JSON Schema of the access protocol.

use alloc::borrow::Cow;
use std::collections::BTreeMap;

use net_crypto::suite::{
    ML_DSA_87_PUBLIC_KEY_LEN, ML_DSA_87_SIGNATURE_LEN, ML_KEM_1024_PUBLIC_KEY_LEN,
};
use schemars::{JsonSchema, Schema, SchemaGenerator, generate::SchemaSettings, json_schema};
use serde_json::{Map, Value, json};

use crate::AccessError;
use crate::{channel, command, content, epoch, identity, offline, presence, protocol, relay};

/// Sources whose declaration order is the canonical field order. The
/// derived encoders read the same declarations.
const SOURCES: &[&str] = &[
    include_str!("capability.rs"),
    include_str!("channel.rs"),
    include_str!("command.rs"),
    include_str!("content.rs"),
    include_str!("delivery.rs"),
    include_str!("epoch.rs"),
    include_str!("exchange.rs"),
    include_str!("grant.rs"),
    include_str!("identity.rs"),
    include_str!("offline.rs"),
    include_str!("owner.rs"),
    include_str!("pairing.rs"),
    include_str!("presence.rs"),
    include_str!("protocol.rs"),
    include_str!("protocol/identities.rs"),
    include_str!("protocol/ingress.rs"),
    include_str!("relay.rs"),
    include_str!("relay/path.rs"),
    include_str!("relay/secure.rs"),
    include_str!("remote.rs"),
    include_str!("resource.rs"),
    include_str!("session.rs"),
    include_str!("stream.rs"),
    include_str!("transfer.rs"),
];

fn byte_array(length: usize, what: &str) -> Schema {
    json_schema!({
        "description": what,
        "type": "array",
        "items": {"type": "integer", "minimum": 0, "maximum": 255},
        "minItems": length,
        "maxItems": length,
    })
}

fn base64(length: Option<usize>, what: &str) -> Schema {
    let mut schema = json_schema!({
        "description": format!("{what} Unpadded base64url."),
        "type": "string",
        "contentEncoding": "base64url",
        "pattern": "^[A-Za-z0-9_-]*$",
    });
    if let Some(length) = length {
        let encoded = length.saturating_mul(4).div_ceil(3);
        drop(schema.insert("minLength".into(), encoded.into()));
        drop(schema.insert("maxLength".into(), encoded.into()));
    }
    schema
}

pub(crate) fn bytes(_: &mut SchemaGenerator) -> Schema {
    base64(None, "Bytes.")
}
pub(crate) fn public_key(_: &mut SchemaGenerator) -> Schema {
    base64(Some(ML_DSA_87_PUBLIC_KEY_LEN), "ML-DSA-87 public key.")
}
pub(crate) fn signature(_: &mut SchemaGenerator) -> Schema {
    base64(Some(ML_DSA_87_SIGNATURE_LEN), "ML-DSA-87 signature.")
}
pub(crate) fn encryption_key(_: &mut SchemaGenerator) -> Schema {
    base64(Some(ML_KEM_1024_PUBLIC_KEY_LEN), "ML-KEM-1024 public key.")
}

macro_rules! named {
    ($kind:ty, $name:literal, $schema:expr) => {
        impl JsonSchema for $kind {
            fn schema_name() -> Cow<'static, str> {
                Cow::Borrowed($name)
            }
            fn schema_id() -> Cow<'static, str> {
                Cow::Borrowed(concat!("net_access::", $name))
            }
            fn json_schema(_: &mut SchemaGenerator) -> Schema {
                $schema
            }
        }
    };
}

named!(
    crate::PublicKey,
    "PublicKey",
    byte_array(ML_DSA_87_PUBLIC_KEY_LEN, "ML-DSA-87 public key as bytes.")
);
named!(
    crate::SignatureBytes,
    "SignatureBytes",
    byte_array(ML_DSA_87_SIGNATURE_LEN, "ML-DSA-87 signature as bytes.")
);
named!(
    crate::EncryptionKey,
    "EncryptionKey",
    byte_array(
        ML_KEM_1024_PUBLIC_KEY_LEN,
        "ML-KEM-1024 public key as bytes."
    )
);
named!(
    crate::ObjectId,
    "ObjectId",
    base64(Some(48), "SHA-384 object identifier.")
);
named!(
    crate::ObjectDocument,
    "ObjectDocument",
    base64(None, "A complete QLO2 object container.")
);

/// One declared struct or enum.
#[derive(Default)]
struct Declared {
    tag: Option<String>,
    content: Option<String>,
    /// Field order by variant; structs use the empty name.
    orders: BTreeMap<String, Vec<String>>,
}

fn quoted(line: &str, key: &str) -> Option<String> {
    let start = format!("{key} = \"");
    let (_, rest) = line.split_once(start.as_str())?;
    rest.split_once('"').map(|(value, _)| value.to_owned())
}

fn kebab(name: &str) -> String {
    let mut out = String::new();
    for (index, character) in name.chars().enumerate() {
        if character.is_ascii_uppercase() && index > 0 {
            out.push('-');
        }
        out.push(character.to_ascii_lowercase());
    }
    out
}

fn field_name(line: &str) -> Option<&str> {
    let line = line
        .strip_prefix("pub(crate) ")
        .or_else(|| line.strip_prefix("pub(super) "))
        .or_else(|| line.strip_prefix("pub "))
        .unwrap_or(line);
    let (name, _) = line.split_once(':')?;
    (!name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'))
    .then_some(name)
}

fn declarations() -> BTreeMap<String, Declared> {
    let mut all = BTreeMap::new();
    for source in SOURCES {
        let mut lines = source.lines();
        while let Some(line) = lines.next() {
            if !line.contains("derive(schemars::JsonSchema)") {
                continue;
            }
            let mut declared = Declared::default();
            let mut renamed = None;
            for line in lines.by_ref() {
                if line.starts_with("#[") {
                    if line.contains("schemars(rename") {
                        renamed = quoted(line, "rename");
                    }
                    declared.tag = quoted(line, "tag").or(declared.tag);
                    declared.content = quoted(line, "content").or(declared.content);
                    continue;
                }
                let is_enum = line.contains("enum ");
                let name: String = line
                    .split_once("struct ")
                    .or_else(|| line.split_once("enum "))
                    .map(|(_, rest)| rest)
                    .unwrap_or_default()
                    .chars()
                    .take_while(char::is_ascii_alphanumeric)
                    .collect();
                if !line.ends_with('{') {
                    break;
                }
                let mut current = String::new();
                let mut skipped = false;
                let mut variant_rename = None;
                for body in lines.by_ref() {
                    if body == "}" {
                        break;
                    }
                    let trimmed = body.trim_start();
                    if trimmed == "#[serde(skip)]" {
                        skipped = true;
                    } else if trimmed.starts_with("#[serde(rename =") {
                        variant_rename = quoted(trimmed, "rename");
                    } else if is_enum && body.starts_with("    ") && body.ends_with(" {") {
                        current = variant_rename
                            .take()
                            .unwrap_or_else(|| kebab(trimmed.trim_end_matches(" {")));
                    } else if let Some(field) = field_name(trimmed)
                        && !core::mem::take(&mut skipped)
                    {
                        declared
                            .orders
                            .entry(current.clone())
                            .or_default()
                            .push(field.to_owned());
                    }
                }
                drop(all.insert(renamed.unwrap_or(name), declared));
                break;
            }
        }
    }
    all
}

fn annotate(schema: &mut Value, declared: &Declared, name: &str) -> Result<(), AccessError> {
    let Some(object) = schema.as_object_mut() else {
        return Ok(());
    };
    for choice in ["oneOf", "anyOf"] {
        if let Some(variants) = object.get_mut(choice).and_then(Value::as_array_mut) {
            for variant in variants {
                annotate(variant, declared, name)?;
            }
            return Ok(());
        }
    }
    let Some(properties) = object.get("properties").and_then(Value::as_object) else {
        return Ok(());
    };
    let order = match (&declared.tag, &declared.content) {
        (Some(tag), Some(content)) => vec![tag.clone(), content.clone()],
        (Some(tag), None) => {
            let variant = properties
                .get(tag)
                .and_then(|value| value.get("const"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            let mut order = vec![tag.clone()];
            order.extend(declared.orders.get(variant).into_iter().flatten().cloned());
            order
        }
        (None, _) => declared
            .orders
            .get("")
            .cloned()
            .unwrap_or_else(|| properties.keys().cloned().collect()),
    };
    if order.len() != properties.len() || !order.iter().all(|key| properties.contains_key(key)) {
        return Err(AccessError::Invalid(format!(
            "field order of {name} does not match its schema"
        )));
    }
    drop(object.insert("x-order".into(), json!(order)));
    Ok(())
}

fn ascii(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn domains() -> Vec<String> {
    let mut found = Vec::new();
    for source in SOURCES {
        for piece in source.split("b\"").skip(1) {
            if let Some((text, _)) = piece.split_once('"')
                && let Some(domain) = text.strip_suffix("\\0")
                && domain.starts_with("quantlinks.")
            {
                found.push(domain.to_owned());
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

type Groups = (Map<String, Value>, Map<String, Value>);

fn generate(settings: SchemaSettings) -> Groups {
    let mut generator = settings.into_generator();
    let mut groups = Map::new();
    macro_rules! group {
        ($name:literal: $($kind:ty),* $(,)?) => {
            drop(groups.insert(
                $name.into(),
                Value::Array(vec![$(generator.subschema_for::<$kind>().to_value()),*]),
            ));
        };
    }
    group!("authority": crate::Grant, crate::RevocationEpoch, epoch::EpochNotice, epoch::EpochBody);
    group!("control": crate::ClientHello, crate::ServerChallenge, crate::ClientProof,
        crate::Welcome, crate::Request, crate::Response, crate::ErrorCode);
    group!("data": crate::StreamChallenge, channel::DataProof, channel::DataReply);
    group!("pairing": crate::PairingClientRequest, crate::PairingClientResponse,
        crate::remote::RemotePairingHello, crate::PairingApproval);
    group!("streams": crate::StreamFrame, crate::ServiceStreamMode, relay::RelayRequest,
        relay::RelayReply, relay::Established, relay::ApplicationEndpoint,
        relay::IncomingCall, relay::PathReport, relay::EndReason,
        relay::secure::Hello, relay::secure::Reply);
    group!("resources": crate::ResourceSnapshot, crate::ResourceSchema, crate::ChangeRequest,
        crate::ChangeOutcome, crate::ResourceEvent, crate::WatchResult);
    group!("content": content::ObjectBody, content::ObjectMetadata, content::DeliveryBody);
    group!("identities": crate::DeviceDirectory, identity::DeviceRequest,
        identity::DirectoryMark);
    group!("presence": presence::PendingOperation, presence::OperationDecision,
        presence::Review, presence::DirectoryConsent);
    group!("admin": crate::AdminRequest, crate::AdminResponse, command::SignedCommand,
        command::CommandBody, offline::AdminExport, offline::AdminBundle);
    group!("mesh": relay::LinkCall, crate::exchange::ExchangeMessage);

    (groups, generator.take_definitions(true))
}

/// Copies the values receivers assume for absent fields.
fn merge_defaults(encoded: &mut Value, decoded: &Value) {
    for choice in ["oneOf", "anyOf", "prefixItems"] {
        if let (Some(left), Some(right)) = (
            encoded.get_mut(choice).and_then(Value::as_array_mut),
            decoded.get(choice).and_then(Value::as_array),
        ) {
            for (left, right) in left.iter_mut().zip(right) {
                merge_defaults(left, right);
            }
        }
    }
    for inner in ["items", "additionalProperties"] {
        if let (Some(left), Some(right)) = (encoded.get_mut(inner), decoded.get(inner)) {
            merge_defaults(left, right);
        }
    }
    let Some(properties) = encoded.get_mut("properties").and_then(Value::as_object_mut) else {
        return;
    };
    for (name, property) in properties {
        let Some(source) = decoded.get("properties").and_then(|all| all.get(name)) else {
            continue;
        };
        if let (Some(default), Some(target)) = (source.get("default"), property.as_object_mut()) {
            drop(target.insert("default".into(), default.clone()));
        }
        merge_defaults(property, source);
    }
}

/// Builds the schema document. `$defs` holds every message type, each object
/// lists its canonical field order in `x-order`, and `x-quantlinks` names the
/// roots of each channel together with limits and registries.
pub fn document() -> Result<Value, AccessError> {
    let (groups, mut definitions) = generate(SchemaSettings::draft2020_12().for_serialize());
    let (_, decoded) = generate(SchemaSettings::draft2020_12().for_deserialize());
    let declared = declarations();
    for (name, schema) in &mut definitions {
        if let Some(entry) = declared.get(name) {
            annotate(schema, entry, name)?;
            if let Some(source) = decoded.get(name) {
                merge_defaults(schema, source);
            }
        } else if has_object(schema) {
            return Err(AccessError::Invalid(format!(
                "{name} has no known field order"
            )));
        }
    }
    let gated: BTreeMap<&str, &str> = protocol::GATED_METHODS.iter().copied().collect();
    Ok(json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "quantlinks access protocol",
        "x-quantlinks": {
            "version": protocol::PROTOCOL_VERSION,
            "capabilities": protocol::CAPABILITIES,
            "gated_methods": gated,
            "messages": groups,
            "domains": domains(),
            "transport": {
                "alpn_control": ascii(crate::remote::ALPN_CONTROL),
                "alpn_data": ascii(crate::remote::ALPN_DATA),
                "alpn_pairing": ascii(crate::remote::ALPN_PAIRING),
                "exporter_label": ascii(crate::remote::EXPORTER_LABEL),
                "exporter_context": ascii(crate::remote::EXPORTER_CONTEXT),
                "tls_name": crate::remote::tls_server_name(),
            },
            "limits": {
                "control_frame": protocol::MAX_CONTROL_FRAME,
                "handshake_frame": crate::admission::MAX_HANDSHAKE_FRAME,
                "poll_frame": crate::admission::MAX_POLL_FRAME,
                "session_seconds": channel::SESSION_LIFETIME_SECS,
                "transfer_segment": channel::TRANSFER_SEGMENT,
                "stream_frame": crate::MAX_STREAM_FRAME_BYTES,
                "container": content::MAX_CONTAINER_BYTES,
                "content": content::MAX_OBJECT_BYTES,
                "chunk": content::OBJECT_CHUNK_BYTES,
                "header": content::MAX_HEADER_BYTES,
                "grant_seconds": crate::grant::MAX_GRANT_LIFETIME_SECS,
                "narrowed_rules": crate::capability::MAX_NARROWED_RULES,
                "selectors_per_rule": crate::capability::MAX_NARROWED_RULES,
            },
        },
        "$defs": definitions,
    }))
}

fn has_object(schema: &Value) -> bool {
    schema.get("properties").is_some()
        || ["oneOf", "anyOf"].iter().any(|choice| {
            schema
                .get(choice)
                .and_then(Value::as_array)
                .is_some_and(|variants| variants.iter().any(has_object))
        })
}
