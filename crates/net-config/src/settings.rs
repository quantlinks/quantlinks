// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Typed per-key settings access, settings metadata, and parsing of saved
//! connection profiles.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use serde_json::{Map, Value};

use crate::error::ConfigError;
use crate::patch::ConfigPatch;
use crate::schema::{CONFIG_SCHEMA_VERSION, ConfigDocument, MAX_CONFIG_BYTES};

/// Flat view of a document keyed by `section.field`.
pub type SettingsMap = BTreeMap<String, Value>;

/// Description of one editable setting, derived from the JSON Schema.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingSpec {
    /// Dotted key.
    pub key: String,
    /// Section the key belongs to.
    pub section: String,
    /// Value kind: `boolean`, `integer`, `string`, `enum`, `list`, or `objects`.
    pub kind: &'static str,
    /// Whether the value may be unset.
    pub nullable: bool,
    /// Built-in default.
    pub default: Value,
    /// Schema description.
    pub description: String,
    /// Allowed values for enums and enum lists.
    pub options: Vec<String>,
    /// Inclusive lower bound for integers.
    pub minimum: Option<i64>,
    /// Inclusive upper bound for integers.
    pub maximum: Option<i64>,
    /// Minimum string length in bytes (per item for lists).
    pub min_length: Option<u64>,
    /// Maximum string length in bytes (per item for lists).
    pub max_length: Option<u64>,
    /// Minimum list length.
    pub min_items: Option<u64>,
    /// Maximum list length.
    pub max_items: Option<u64>,
}

/// Wraps a serde failure.
fn encoding(error: &serde_json::Error) -> ConfigError {
    ConfigError::Serialization(error.to_string())
}

/// Flattens a document into typed values.
///
/// # Errors
///
/// Returns [`ConfigError::Serialization`] when the document cannot be encoded.
pub fn settings_map(document: &ConfigDocument) -> Result<SettingsMap, ConfigError> {
    let value = serde_json::to_value(document).map_err(|error| encoding(&error))?;
    let mut out = SettingsMap::new();
    if let Value::Object(root) = value {
        for (section, body) in root {
            if let Value::Object(fields) = body {
                for (field, item) in fields {
                    let _previous = out.insert(format!("{section}.{field}"), item);
                }
            } else {
                let _previous = out.insert(section, body);
            }
        }
    }
    Ok(out)
}

/// Rebuilds a nested JSON object from flat settings.
fn nest<'a>(entries: impl Iterator<Item = (&'a String, &'a Value)>) -> Value {
    let mut root = Map::new();
    for (key, value) in entries {
        if let Some((section, field)) = key.split_once('.') {
            let body = root
                .entry(section)
                .or_insert_with(|| Value::Object(Map::new()));
            if let Value::Object(fields) = body {
                let _previous = fields.insert(field.to_string(), value.clone());
            }
        } else {
            let _previous = root.insert(key.clone(), value.clone());
        }
    }
    Value::Object(root)
}

/// Applies typed edits to a document without cross-field validation.
///
/// A `null` value restores the built-in default, which unsets optional
/// settings. The caller validates the result.
///
/// # Errors
///
/// Returns [`ConfigError::UnknownKey`] for unknown keys and
/// [`ConfigError::InvalidValue`] for values of the wrong type.
pub fn edit_settings(
    document: &ConfigDocument,
    edits: &SettingsMap,
) -> Result<ConfigDocument, ConfigError> {
    let mut map = settings_map(document)?;
    let defaults = settings_map(&ConfigDocument::defaults())?;
    for (key, value) in edits {
        let (Some(slot), Some(default)) = (map.get_mut(key), defaults.get(key)) else {
            return Err(ConfigError::UnknownKey(key.clone()));
        };
        let next = if value.is_null() { default } else { value };
        if next
            .as_u64()
            .is_some_and(|number| i64::try_from(number).is_err())
        {
            return Err(ConfigError::InvalidValue(format!("{key} is too large")));
        }
        let single = nest(core::iter::once((key, next)));
        let _typed: ConfigDocument = serde_json::from_value(single)
            .map_err(|error| ConfigError::InvalidValue(format!("{key}: {error}")))?;
        slot.clone_from(next);
    }
    serde_json::from_value(nest(map.iter()))
        .map_err(|error| ConfigError::InvalidValue(error.to_string()))
}

/// Returns the keys whose values differ between two documents.
///
/// # Errors
///
/// Returns [`ConfigError::Serialization`] when a document cannot be encoded.
pub fn changed_settings(
    before: &ConfigDocument,
    after: &ConfigDocument,
) -> Result<Vec<String>, ConfigError> {
    let old = settings_map(before)?;
    Ok(settings_map(after)?
        .into_iter()
        .filter(|(key, value)| old.get(key) != Some(value))
        .map(|(key, _)| key)
        .collect())
}

/// Renders the selected keys of a document as a TOML patch. Unset optional
/// values cannot be expressed in a patch and are omitted.
///
/// # Errors
///
/// Returns [`ConfigError::Serialization`] when encoding fails.
pub fn settings_patch_toml(
    document: &ConfigDocument,
    keys: &[String],
) -> Result<String, ConfigError> {
    let map = settings_map(document)?;
    let nested = nest(
        map.iter()
            .filter(|(key, value)| !value.is_null() && keys.contains(key)),
    );
    let patch: ConfigPatch = serde_json::from_value(nested).map_err(|error| encoding(&error))?;
    toml::to_string(&patch).map_err(|error| ConfigError::Serialization(error.to_string()))
}

/// Follows a local `$ref`.
fn resolve<'a>(root: &'a Value, node: &'a Value) -> &'a Value {
    node.get("$ref")
        .and_then(Value::as_str)
        .and_then(|reference| reference.strip_prefix("#/$defs/"))
        .and_then(|name| root.get("$defs").and_then(|defs| defs.get(name)))
        .unwrap_or(node)
}

/// Collects enum values from a schema node.
fn enum_options(node: &Value) -> Vec<String> {
    if let Some(values) = node.get("enum").and_then(Value::as_array) {
        return values
            .iter()
            .filter_map(Value::as_str)
            .map(String::from)
            .collect();
    }
    node.get("oneOf")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |variants| {
            variants
                .iter()
                .filter_map(|variant| variant.get("const").and_then(Value::as_str))
                .map(String::from)
                .collect()
        })
}

/// Returns the non-null type name of a schema node and whether null is allowed.
fn type_of(node: &Value) -> (&str, bool) {
    match node.get("type") {
        Some(Value::String(name)) => (name.as_str(), false),
        Some(Value::Array(names)) => {
            let nullable = names.iter().any(|name| name == "null");
            let name = names
                .iter()
                .filter_map(Value::as_str)
                .find(|name| *name != "null")
                .unwrap_or("string");
            (name, nullable)
        }
        _ => ("string", false),
    }
}

/// Builds the description of one setting.
fn describe(root: &Value, section: &str, field: &str, node: &Value, default: Value) -> SettingSpec {
    let mut nullable = false;
    let mut target = resolve(root, node);
    if let Some(branches) = node.get("anyOf").and_then(Value::as_array) {
        for branch in branches {
            if branch.get("type").and_then(Value::as_str) == Some("null") {
                nullable = true;
            } else {
                target = resolve(root, branch);
            }
        }
    }
    let (name, optional) = type_of(target);
    nullable |= optional;
    let items = target.get("items").map(|items| resolve(root, items));
    let options = enum_options(items.unwrap_or(target));
    let kind = match (name, items) {
        ("array", Some(item)) if type_of(item).0 == "object" => "objects",
        ("array", _) => "list",
        _ if !options.is_empty() => "enum",
        ("boolean", _) => "boolean",
        ("integer", _) => "integer",
        _ => "string",
    };
    let sized = items.unwrap_or(target);
    let key = format!("{section}.{field}");
    let mut spec = SettingSpec {
        key,
        section: section.to_string(),
        kind,
        nullable,
        default,
        description: node
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .replace('\n', " "),
        options,
        minimum: target.get("minimum").and_then(Value::as_i64),
        maximum: target.get("maximum").and_then(Value::as_i64),
        min_length: sized.get("minLength").and_then(Value::as_u64),
        max_length: sized.get("maxLength").and_then(Value::as_u64),
        min_items: target.get("minItems").and_then(Value::as_u64),
        max_items: target.get("maxItems").and_then(Value::as_u64),
    };
    if kind == "integer" && spec.maximum.is_none() {
        spec.maximum = Some(i64::MAX);
    }
    if spec.key == "vpn.exit_node" {
        spec.max_length = Some(32);
    }
    spec
}

/// Describes every setting in a document, excluding `version`.
///
/// # Errors
///
/// Returns [`ConfigError::Serialization`] when the schema cannot be encoded.
pub fn setting_specs() -> Result<Vec<SettingSpec>, ConfigError> {
    let root =
        serde_json::to_value(ConfigDocument::json_schema()).map_err(|error| encoding(&error))?;
    let defaults = settings_map(&ConfigDocument::defaults())?;
    let mut out = Vec::new();
    let Some(sections) = root.get("properties").and_then(Value::as_object) else {
        return Ok(out);
    };
    for (section, node) in sections {
        let Some(fields) = resolve(&root, node)
            .get("properties")
            .and_then(Value::as_object)
        else {
            continue;
        };
        for (field, property) in fields {
            let default = defaults
                .get(&format!("{section}.{field}"))
                .cloned()
                .unwrap_or(Value::Null);
            out.push(describe(&root, section, field, property, default));
        }
    }
    out.sort_by(|left, right| left.key.cmp(&right.key));
    Ok(out)
}

/// Parses a saved connection profile with the TOML parser.
///
/// Profiles are configuration patches. They may not carry secrets or change
/// the node role, however those keys are spelled. Field ranges are checked
/// here; cross-field rules are checked when the profile is applied.
///
/// # Errors
///
/// Returns syntax, unknown-key, forbidden-key, or range errors.
pub fn parse_profile_patch(text: &str) -> Result<ConfigPatch, ConfigError> {
    if text.len() > MAX_CONFIG_BYTES {
        return Err(ConfigError::InvalidConfig(
            "configuration exceeds size limit",
        ));
    }
    let table: toml::Table =
        toml::from_str(text).map_err(|error| ConfigError::InvalidToml(error.to_string()))?;
    for (key, value) in &table {
        let section = key.to_ascii_lowercase();
        if section == "secrets" || section.starts_with("secrets.") {
            return Err(ConfigError::InvalidConfig(
                "profiles cannot contain secrets",
            ));
        }
        let changes_role = section == "node"
            && value.as_table().is_some_and(|fields| {
                fields
                    .keys()
                    .any(|field| field.eq_ignore_ascii_case("role"))
            });
        if changes_role || section == "role" || section == "node.role" {
            return Err(ConfigError::InvalidConfig(
                "profiles cannot change node role",
            ));
        }
    }
    let patch = ConfigPatch::from_toml(text)?;
    if let Some(version) = patch.version
        && version != CONFIG_SCHEMA_VERSION
    {
        return Err(ConfigError::UnsupportedVersion(version));
    }
    let mut probe = ConfigDocument::defaults();
    let touched = patch.apply_to(&mut probe)?;
    if touched.iter().all(|key| key == "version") {
        return Err(ConfigError::InvalidConfig("profile sets no settings"));
    }
    // Supply prerequisites the profile may rely on from the running config.
    if probe.routing.allow_garlic {
        probe.routing.allow_relay = true;
    }
    if probe.radio.enabled {
        probe.radio.enabled = false;
    }
    if probe.telemetry.ingest_enabled {
        probe.telemetry.ingest_enabled = false;
    }
    if probe.messaging.udp_peer_ids.len() != probe.messaging.udp_peers.len() {
        let paired = patch.messaging.as_ref().is_some_and(|messaging| {
            messaging.udp_peers.is_some() && messaging.udp_peer_ids.is_some()
        });
        if !paired {
            let count = probe
                .messaging
                .udp_peers
                .len()
                .max(probe.messaging.udp_peer_ids.len());
            probe
                .messaging
                .udp_peers
                .resize(count, String::from("127.0.0.1:1"));
            probe.messaging.udp_peer_ids.resize(count, "0".repeat(32));
        }
    }
    probe.validate()?;
    Ok(patch)
}
