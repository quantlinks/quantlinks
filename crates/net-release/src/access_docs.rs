// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Generated schema and reference for the third-party access protocol.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use serde_json::Value;

use crate::error::ReleaseError;

const SCHEMA_PATH: &str = "docs/access-schema.json";
const REFERENCE_PATH: &str = "docs/access-reference.md";

fn schema() -> Result<Value, ReleaseError> {
    net_access::schema::document().map_err(|error| ReleaseError::Serialization(error.to_string()))
}

/// Returns the generated access schema and reference with their paths.
pub fn generated_access_docs() -> Result<[(&'static str, String); 2], ReleaseError> {
    let schema = schema()?;
    let mut text = serde_json::to_string_pretty(&schema)
        .map_err(|error| ReleaseError::Serialization(error.to_string()))?;
    text.push('\n');
    Ok([(SCHEMA_PATH, text), (REFERENCE_PATH, reference(&schema))])
}

pub(crate) fn access_reference() -> Result<String, ReleaseError> {
    Ok(reference(&schema()?))
}

fn get<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap_or(&Value::Null)
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    get(value, key).as_array().map_or(&[], Vec::as_slice)
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    get(value, key).as_str().unwrap_or("")
}

fn entries<'a>(value: &'a Value, key: &str) -> Vec<(&'a str, &'a Value)> {
    get(value, key).as_object().map_or_else(Vec::new, |map| {
        map.iter().map(|(k, v)| (k.as_str(), v)).collect()
    })
}

fn prose(value: &Value) -> String {
    text(value, "description")
        .replace("[`", "`")
        .replace("`]", "`")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('|', "\\|")
}

fn kind(value: &Value) -> String {
    let reference = text(value, "$ref");
    if let Some(name) = reference.rsplit('/').next().filter(|n| !n.is_empty()) {
        return format!("`{name}`");
    }
    if let Some(constant) = get(value, "const").as_str() {
        return format!("`\"{constant}\"`");
    }
    let choices = [list(value, "anyOf"), list(value, "oneOf")].concat();
    if !choices.is_empty() {
        return choices.iter().map(kind).collect::<Vec<_>>().join(" or ");
    }
    let names: Vec<&str> = match get(value, "type") {
        Value::String(one) => alloc::vec![one.as_str()],
        Value::Array(many) => many.iter().filter_map(Value::as_str).collect(),
        _ => return String::from("any JSON value"),
    };
    names
        .into_iter()
        .map(|name| match name {
            "array" if !list(value, "prefixItems").is_empty() => format!(
                "({})",
                list(value, "prefixItems")
                    .iter()
                    .map(kind)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            "array" => {
                let items = kind(get(value, "items"));
                match get(value, "maxItems").as_u64() {
                    Some(n) if get(value, "minItems").as_u64() == Some(n) => {
                        format!("[{items}; {n}]")
                    }
                    _ => format!("list of {items}"),
                }
            }
            "object" if get(value, "additionalProperties").is_object() => {
                format!("map of {}", kind(get(value, "additionalProperties")))
            }
            "string" if text(value, "contentEncoding") == "base64url" => {
                String::from("`base64url`")
            }
            "integer" if !text(value, "format").is_empty() => {
                format!("`{}`", text(value, "format"))
            }
            other => format!("`{other}`"),
        })
        .collect::<Vec<_>>()
        .join(" or ")
}

fn order(value: &Value) -> Vec<&str> {
    list(value, "x-order")
        .iter()
        .filter_map(Value::as_str)
        .collect()
}

fn omissible(value: &Value, field: &str) -> bool {
    !list(value, "required")
        .iter()
        .any(|name| name.as_str() == Some(field))
}

fn reference(schema: &Value) -> String {
    let meta = get(schema, "x-quantlinks");
    let mut out = String::from("# Access protocol reference\n\n");
    out.push_str(&format!(
        "Generated from the message types in `crates/net-access`. The machine-readable form is `{SCHEMA_PATH}`. Behavior is specified in the [access protocol](access-protocol.md). Fields appear in canonical order, and `?` marks a field that may be absent.\n\n"
    ));
    out.push_str(&format!(
        "Protocol version: `{}`.\n\n## Capabilities\n\n| Capability | Methods it enables |\n| --- | --- |\n",
        get(meta, "version")
    ));
    for capability in list(meta, "capabilities").iter().filter_map(Value::as_str) {
        let methods: Vec<String> = entries(meta, "gated_methods")
            .into_iter()
            .filter(|(_, needs)| needs.as_str() == Some(capability))
            .map(|(method, _)| format!("`{method}`"))
            .collect();
        out.push_str(&format!("| `{capability}` | {} |\n", methods.join(", ")));
    }
    out.push_str("\n## Messages\n\n| Group | Types |\n| --- | --- |\n");
    for (group, roots) in entries(meta, "messages") {
        let roots = roots.as_array().map_or(&[][..], Vec::as_slice);
        let names: Vec<String> = roots.iter().map(kind).collect();
        out.push_str(&format!("| {group} | {} |\n", names.join(", ")));
    }
    for (title, key) in [("Transport", "transport"), ("Limits", "limits")] {
        out.push_str(&format!(
            "\n## {title}\n\n| Name | Value |\n| --- | --- |\n"
        ));
        for (name, value) in entries(meta, key) {
            let shown = value
                .as_str()
                .map_or_else(|| value.to_string(), String::from);
            out.push_str(&format!("| `{name}` | `{shown}` |\n"));
        }
    }
    out.push_str("\n## Domain separators\n\nEach is followed by one zero byte.\n\n");
    for domain in list(meta, "domains").iter().filter_map(Value::as_str) {
        out.push_str(&format!("- `{domain}`\n"));
    }
    out.push_str("\n## Types\n");
    for (name, definition) in entries(schema, "$defs") {
        out.push_str(&format!("\n### `{name}`\n\n"));
        let about = prose(definition);
        if !about.is_empty() {
            out.push_str(&format!("{about}\n\n"));
        }
        let variants = list(definition, "oneOf");
        if !variants.is_empty() {
            if variants.iter().all(|v| get(v, "properties").is_null()) {
                out.push_str("| Value | Meaning |\n| --- | --- |\n");
                for variant in variants {
                    out.push_str(&format!(
                        "| `{}` | {} |\n",
                        text(variant, "const"),
                        prose(variant)
                    ));
                }
                continue;
            }
            out.push_str("| Variant | Fields | Meaning |\n| --- | --- | --- |\n");
            for variant in variants {
                let properties = get(variant, "properties");
                let fields = order(variant);
                let Some((first, rest)) = fields.split_first() else {
                    continue;
                };
                let head = get(properties, first);
                let (label, body) = match get(head, "const").as_str() {
                    Some(label) => (format!("{first}={label}"), rest),
                    None => ((*first).to_string(), fields.as_slice()),
                };
                let body: Vec<String> = body
                    .iter()
                    .map(|field| {
                        let mark = if omissible(variant, field) { "?" } else { "" };
                        format!("{field}{mark}: {}", kind(get(properties, field)))
                    })
                    .collect();
                out.push_str(&format!(
                    "| `{label}` | {} | {} |\n",
                    body.join(", "),
                    prose(variant)
                ));
            }
        } else if get(definition, "properties").is_object() {
            out.push_str("| Field | Type | Meaning |\n| --- | --- | --- |\n");
            for field in order(definition) {
                let property = get(get(definition, "properties"), field);
                let mark = if omissible(definition, field) {
                    "?"
                } else {
                    ""
                };
                out.push_str(&format!(
                    "| `{field}{mark}` | {} | {} |\n",
                    kind(property),
                    prose(property)
                ));
            }
        } else {
            out.push_str(&format!("{}\n", kind(definition)));
        }
    }
    out
}
