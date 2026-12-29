// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Localized static documentation site builder, generated API/config
//! references, policy-asset validation, and in-app docs build-pinning checks.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::ReleaseError;

/// Docs-site launch locales.
pub const DOCS_SITE_LOCALES: [&str; 5] = ["en", "fr", "zh-CN", "ar", "es"];

/// Strings every docs-site locale catalog must provide.
pub const REQUIRED_SITE_STRINGS: [&str; 74] = [
    "site_title",
    "site_tagline",
    "skip_content",
    "nav_label",
    "language_label",
    "nav_runbooks",
    "nav_documentation",
    "nav_get_started",
    "nav_use_cases",
    "nav_guides",
    "nav_reference",
    "page-home",
    "page-comparison",
    "page-api-reference",
    "page-config-reference",
    "page-policy",
    "page-roles",
    "page-update-signing",
    "page-release-engineering",
    "page-release-process",
    "page-threat-model",
    "page-runbook-relay-operation",
    "page-runbook-identity-rotation",
    "page-runbook-orphaned-route-recovery",
    "page-runbook-incident-response",
    "page-ui-guide",
    "page-quickstart",
    "page-two-node-tutorial",
    "page-app-guide",
    "page-install",
    "page-user-guide",
    "page-operator-guide",
    "page-cli-reference",
    "page-configuration-guide",
    "page-troubleshooting",
    "page-documentation-guide",
    "page-programs",
    "page-features",
    "page-settings-reference",
    "page-networking-guide",
    "page-mesh-links-design",
    "page-access-protocol",
    "page-access-reference",
    "page-content-guide",
    "page-plugins-guide",
    "page-constrained-guide",
    "page-radio-hardware",
    "page-use-cases",
    "page-use-case-encrypted-chat",
    "page-use-case-file-transfer",
    "page-use-case-decentralized-web",
    "page-use-case-private-group-vpn",
    "page-use-case-sandboxed-services",
    "page-use-case-voice-and-video",
    "page-use-case-constrained-and-dtn",
    "page-mesh-network-guide",
    "page-identity-guide",
    "page-observability-guide",
    "page-limits",
    "page-security",
    "page-verification",
    "ui_menu",
    "ui_theme",
    "ui_search",
    "ui_search_empty",
    "ui_search_results",
    "ui_table_scroll",
    "ui_toc",
    "ui_copy",
    "ui_copied",
    "ui_repository",
    "footer_version",
    "footer_human_translation",
    "footer_machine_translation",
];

/// Required operational runbooks.
pub const REQUIRED_RUNBOOKS: [(&str, &str); 6] = [
    (
        "runbook-relay-operation",
        "docs/runbooks/relay-operation.md",
    ),
    (
        "runbook-identity-rotation",
        "docs/runbooks/identity-rotation.md",
    ),
    (
        "runbook-orphaned-route-recovery",
        "docs/runbooks/orphaned-route-recovery.md",
    ),
    (
        "runbook-incident-response",
        "docs/runbooks/incident-response.md",
    ),
    (
        "runbook-telemetry-collector",
        "docs/runbooks/telemetry-collector.md",
    ),
    (
        "runbook-support-sharing",
        "docs/runbooks/support-sharing.md",
    ),
];

/// Docs-site locale catalog loaded from `docs/i18n/<locale>.json`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteLocale {
    /// Locale identifier.
    pub locale: String,
    /// Native language display name.
    pub language_name: String,
    /// `ltr` or `rtl`.
    pub direction: String,
    /// Whether translated strings are machine-generated pending review.
    pub machine_generated: bool,
    /// Localized site strings keyed by message id.
    pub strings: BTreeMap<String, String>,
}

/// One static documentation page.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocPageSpec {
    /// Output path slug relative to a locale directory, without `.html`
    /// (`home` writes `index.html`).
    pub slug: &'static str,
    /// Localization key for the page title/navigation label.
    pub title_key: &'static str,
    /// Whether this page belongs to the runbook navigation group.
    pub runbook: bool,
}

/// Pages emitted into every localized docs site.
pub const DOC_PAGES: [DocPageSpec; 52] = [
    DocPageSpec {
        slug: "home",
        title_key: "page-home",
        runbook: false,
    },
    DocPageSpec {
        slug: "comparison",
        title_key: "page-comparison",
        runbook: false,
    },
    DocPageSpec {
        slug: "api-reference",
        title_key: "page-api-reference",
        runbook: false,
    },
    DocPageSpec {
        slug: "config-reference",
        title_key: "page-config-reference",
        runbook: false,
    },
    DocPageSpec {
        slug: "policy",
        title_key: "page-policy",
        runbook: false,
    },
    DocPageSpec {
        slug: "roles",
        title_key: "page-roles",
        runbook: false,
    },
    DocPageSpec {
        slug: "update-signing",
        title_key: "page-update-signing",
        runbook: false,
    },
    DocPageSpec {
        slug: "release-engineering",
        title_key: "page-release-engineering",
        runbook: false,
    },
    DocPageSpec {
        slug: "release-process",
        title_key: "page-release-process",
        runbook: false,
    },
    DocPageSpec {
        slug: "threat-model",
        title_key: "page-threat-model",
        runbook: false,
    },
    DocPageSpec {
        slug: "runbooks/relay-operation",
        title_key: "page-runbook-relay-operation",
        runbook: true,
    },
    DocPageSpec {
        slug: "runbooks/identity-rotation",
        title_key: "page-runbook-identity-rotation",
        runbook: true,
    },
    DocPageSpec {
        slug: "runbooks/orphaned-route-recovery",
        title_key: "page-runbook-orphaned-route-recovery",
        runbook: true,
    },
    DocPageSpec {
        slug: "runbooks/incident-response",
        title_key: "page-runbook-incident-response",
        runbook: true,
    },
    DocPageSpec {
        slug: "runbooks/telemetry-collector",
        title_key: "page-runbook-telemetry-collector",
        runbook: true,
    },
    DocPageSpec {
        slug: "runbooks/support-sharing",
        title_key: "page-runbook-support-sharing",
        runbook: true,
    },
    DocPageSpec {
        slug: "use-cases",
        title_key: "page-use-cases",
        runbook: false,
    },
    DocPageSpec {
        slug: "use-cases/encrypted-chat",
        title_key: "page-use-case-encrypted-chat",
        runbook: false,
    },
    DocPageSpec {
        slug: "use-cases/file-transfer",
        title_key: "page-use-case-file-transfer",
        runbook: false,
    },
    DocPageSpec {
        slug: "use-cases/decentralized-web",
        title_key: "page-use-case-decentralized-web",
        runbook: false,
    },
    DocPageSpec {
        slug: "use-cases/private-group-vpn",
        title_key: "page-use-case-private-group-vpn",
        runbook: false,
    },
    DocPageSpec {
        slug: "use-cases/sandboxed-services",
        title_key: "page-use-case-sandboxed-services",
        runbook: false,
    },
    DocPageSpec {
        slug: "use-cases/voice-and-video",
        title_key: "page-use-case-voice-and-video",
        runbook: false,
    },
    DocPageSpec {
        slug: "use-cases/constrained-and-dtn",
        title_key: "page-use-case-constrained-and-dtn",
        runbook: false,
    },
    DocPageSpec {
        slug: "mesh-network-guide",
        title_key: "page-mesh-network-guide",
        runbook: false,
    },
    DocPageSpec {
        slug: "ui-guide",
        title_key: "page-ui-guide",
        runbook: false,
    },
    DocPageSpec {
        slug: "quickstart",
        title_key: "page-quickstart",
        runbook: false,
    },
    DocPageSpec {
        slug: "two-node-tutorial",
        title_key: "page-two-node-tutorial",
        runbook: false,
    },
    DocPageSpec {
        slug: "app-guide",
        title_key: "page-app-guide",
        runbook: false,
    },
    DocPageSpec {
        slug: "install",
        title_key: "page-install",
        runbook: false,
    },
    DocPageSpec {
        slug: "user-guide",
        title_key: "page-user-guide",
        runbook: false,
    },
    DocPageSpec {
        slug: "operator-guide",
        title_key: "page-operator-guide",
        runbook: false,
    },
    DocPageSpec {
        slug: "cli-reference",
        title_key: "page-cli-reference",
        runbook: false,
    },
    DocPageSpec {
        slug: "configuration-guide",
        title_key: "page-configuration-guide",
        runbook: false,
    },
    DocPageSpec {
        slug: "troubleshooting",
        title_key: "page-troubleshooting",
        runbook: false,
    },
    DocPageSpec {
        slug: "documentation-guide",
        title_key: "page-documentation-guide",
        runbook: false,
    },
    DocPageSpec {
        slug: "programs",
        title_key: "page-programs",
        runbook: false,
    },
    DocPageSpec {
        slug: "features",
        title_key: "page-features",
        runbook: false,
    },
    DocPageSpec {
        slug: "settings-reference",
        title_key: "page-settings-reference",
        runbook: false,
    },
    DocPageSpec {
        slug: "networking-guide",
        title_key: "page-networking-guide",
        runbook: false,
    },
    DocPageSpec {
        slug: "access-protocol",
        title_key: "page-access-protocol",
        runbook: false,
    },
    DocPageSpec {
        slug: "access-reference",
        title_key: "page-access-reference",
        runbook: false,
    },
    DocPageSpec {
        slug: "mesh-links-design",
        title_key: "page-mesh-links-design",
        runbook: false,
    },
    DocPageSpec {
        slug: "content-guide",
        title_key: "page-content-guide",
        runbook: false,
    },
    DocPageSpec {
        slug: "plugins-guide",
        title_key: "page-plugins-guide",
        runbook: false,
    },
    DocPageSpec {
        slug: "constrained-guide",
        title_key: "page-constrained-guide",
        runbook: false,
    },
    DocPageSpec {
        slug: "radio-hardware",
        title_key: "page-radio-hardware",
        runbook: false,
    },
    DocPageSpec {
        slug: "identity-guide",
        title_key: "page-identity-guide",
        runbook: false,
    },
    DocPageSpec {
        slug: "observability-guide",
        title_key: "page-observability-guide",
        runbook: false,
    },
    DocPageSpec {
        slug: "limits",
        title_key: "page-limits",
        runbook: false,
    },
    DocPageSpec {
        slug: "security",
        title_key: "page-security",
        runbook: false,
    },
    DocPageSpec {
        slug: "verification",
        title_key: "page-verification",
        runbook: false,
    },
];

/// Returns the generated API reference markdown from the proto3 IDL.
#[must_use]
pub fn generated_api_reference() -> String {
    net_api::reference_markdown()
}

/// Returns the generated config JSON Schema pretty JSON.
///
/// # Errors
///
/// Returns serialization errors.
pub fn generated_config_schema_json() -> Result<String, ReleaseError> {
    let schema = net_config::ConfigDocument::json_schema();
    let value = serde_json::to_value(schema)
        .map_err(|error| ReleaseError::Serialization(error.to_string()))?;
    let mut text = serde_json::to_string_pretty(&value)
        .map_err(|error| ReleaseError::Serialization(error.to_string()))?;
    text.push('\n');
    Ok(text)
}

/// Returns generated markdown describing the configuration schema.
///
/// # Errors
///
/// Returns serialization/schema parsing errors.
pub fn generated_config_reference() -> Result<String, ReleaseError> {
    let schema = net_config::ConfigDocument::json_schema();
    let value = serde_json::to_value(schema)
        .map_err(|error| ReleaseError::Serialization(error.to_string()))?;
    Ok(config_reference_from_schema(&value))
}

/// Renders markdown tables from a schemars-generated JSON schema value.
#[must_use]
pub fn config_reference_from_schema(schema: &serde_json::Value) -> String {
    let mut out = String::from("# quantlinks configuration reference\n\n");
    out.push_str("Generated from `ConfigDocument::json_schema()` (`crates/net-config`).\n\n");
    out.push_str(&format!(
        "Schema version: `{}`.\n\n",
        net_config::CONFIG_SCHEMA_VERSION
    ));
    if let Some(title) = schema.get("title").and_then(serde_json::Value::as_str) {
        out.push_str(&format!("Root type: `{title}`.\n\n"));
    }
    if let Some(description) = schema
        .get("description")
        .and_then(serde_json::Value::as_str)
    {
        out.push_str(description);
        out.push_str("\n\n");
    }
    if let Some(properties) = schema
        .get("properties")
        .and_then(serde_json::Value::as_object)
    {
        out.push_str("## Top-level fields\n\n");
        out.push_str(
            "| Field | Type | Description | Constraints | Default |\n| --- | --- | --- | --- | --- |\n",
        );
        let mut keys: Vec<&String> = properties.keys().collect();
        keys.sort_unstable();
        for key in keys {
            if let Some(property) = properties.get(key) {
                out.push_str(&format!(
                    "| `{}` | {} | {} | {} | {} |\n",
                    escape_markdown_cell(key),
                    escape_markdown_cell(&schema_type(property)),
                    escape_markdown_cell(
                        property
                            .get("description")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("")
                    ),
                    escape_markdown_cell(&schema_constraints(property, schema)),
                    escape_markdown_cell(&schema_default(property)),
                ));
            }
        }
        out.push('\n');
    }
    if let Some(defs) = schema.get("$defs").and_then(serde_json::Value::as_object) {
        out.push_str("## Defined types\n\n");
        let mut names: Vec<&String> = defs.keys().collect();
        names.sort_unstable();
        for name in names {
            let Some(definition) = defs.get(name) else {
                continue;
            };
            out.push_str(&format!("### `{name}`\n\n"));
            if let Some(description) = definition
                .get("description")
                .and_then(serde_json::Value::as_str)
            {
                out.push_str(description);
                out.push_str("\n\n");
            }
            let choices = schema_enum_choices(definition);
            if !choices.is_empty() {
                out.push_str("| Value | Description |\n| --- | --- |\n");
                for (value, description) in choices {
                    out.push_str(&format!(
                        "| `{}` | {} |\n",
                        escape_markdown_cell(&value),
                        escape_markdown_cell(&description)
                    ));
                }
                out.push('\n');
            }
            if let Some(properties) = definition
                .get("properties")
                .and_then(serde_json::Value::as_object)
            {
                out.push_str(
                    "| Field | Type | Description | Constraints | Default |\n| --- | --- | --- | --- | --- |\n",
                );
                let mut fields: Vec<&String> = properties.keys().collect();
                fields.sort_unstable();
                for field in fields {
                    if let Some(property) = properties.get(field) {
                        out.push_str(&format!(
                            "| `{}` | {} | {} | {} | {} |\n",
                            escape_markdown_cell(field),
                            escape_markdown_cell(&schema_type(property)),
                            escape_markdown_cell(
                                property
                                    .get("description")
                                    .and_then(serde_json::Value::as_str)
                                    .unwrap_or("")
                            ),
                            escape_markdown_cell(&schema_constraints(property, schema)),
                            escape_markdown_cell(&schema_default(property)),
                        ));
                    }
                }
                out.push('\n');
            }
        }
    }
    out.push_str(&validation_rules_markdown());
    out
}

/// Renders cross-field validation rules not expressible per field.
fn validation_rules_markdown() -> String {
    let mut out = String::from("## Validation and cross-field rules\n\n");
    for rule in [
        "`version` must be `1`; legacy v0 documents using `crypto.min_suite` or `network.dht` are migrated.",
        "`routing.allow_garlic = true` requires `routing.allow_relay = true`.",
        "`vpn.routes` entries must be non-empty CIDR-like `address/prefix` strings; host route programming re-validates them as IPv4/IPv6 CIDRs before running OS commands.",
        "`messaging.udp_bind` is an optional `host:port` or `ip:port` UDP bind address (`null` disables UDP transport); `messaging.udp_peers` entries are `host:port` addresses and `messaging.udp_peer_ids` must contain one 32-hex-character endpoint id per peer for authenticated sessions. `poll_interval_ms` is 1-5,000 and `max_frames_per_poll` is 1-1,024; messaging transport changes require a netd restart.",
        "`store_forward.location` is an optional 1-4096 printable-byte directory path; relative paths resolve under the daemon state directory and `null` uses `<state-dir>/workloads/dtn`.",
        "`store_forward.max_bytes`/`max_sneakernet_bytes` are 1 B-1 TiB, `max_entries` is 1-1,000,000, `max_sneakernet_bundles` is 1-65,535, and `message_expiry_secs` is 1 second-365 days. Location/quota/expiry changes apply live and migrate queued custody to a new location.",
        "`secrets.node_key_handle` and `secrets.user_identity_handle` must be `keystore:<handle>` references (1-119 handle characters from `A-Z`, `a-z`, `0-9`, `.`, `_`, `-`; total at most 128 bytes). Raw key material is rejected.",
        "Configuration documents are limited to 1,048,576 bytes and reject unknown keys.",
        "System config policy layers may only restrict these values (allow-lists, deny-lists, maximum bounds, minimum suite floor).",
    ] {
        out.push_str(&format!("- {rule}\n"));
    }
    out.push('\n');
    out
}

fn schema_enum_choices(definition: &serde_json::Value) -> Vec<(String, String)> {
    let mut choices = Vec::new();
    if let Some(values) = definition
        .get("oneOf")
        .and_then(serde_json::Value::as_array)
    {
        for item in values {
            if let Some(value) = item.get("const").and_then(serde_json::Value::as_str) {
                let description = item
                    .get("description")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                choices.push((String::from(value), String::from(description)));
            }
        }
    }
    choices
}

fn resolve_schema_ref<'a>(
    value: &'a serde_json::Value,
    root: &'a serde_json::Value,
) -> &'a serde_json::Value {
    value
        .get("$ref")
        .and_then(serde_json::Value::as_str)
        .and_then(|reference| reference.rsplit('/').next())
        .and_then(|name| root.get("$defs").and_then(|defs| defs.get(name)))
        .unwrap_or(value)
}

fn scalar_text(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(text) => Some(text.clone()),
        serde_json::Value::Number(number) => Some(number.to_string()),
        serde_json::Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn schema_constraints(value: &serde_json::Value, root: &serde_json::Value) -> String {
    let resolved = resolve_schema_ref(value, root);
    let any_of_branch = value
        .get("anyOf")
        .or_else(|| resolved.get("anyOf"))
        .and_then(serde_json::Value::as_array)
        .and_then(|variants| {
            variants.iter().find(|variant| {
                variant.get("type").and_then(serde_json::Value::as_str) != Some("null")
            })
        });
    if let Some(branch) = any_of_branch {
        return schema_constraints(branch, root);
    }
    let mut parts: Vec<String> = Vec::new();
    if let Some(constant) = value
        .get("const")
        .or_else(|| resolved.get("const"))
        .and_then(scalar_text)
    {
        parts.push(format!("must be `{constant}`"));
    }
    if let Some(choices) = enum_choice_names(resolved)
        && !choices.is_empty()
    {
        parts.push(format!("one of: {}", choices.join(", ")));
    }
    if let Some(choices) = enum_choice_names(value)
        && !choices.is_empty()
        && parts.is_empty()
    {
        parts.push(format!("one of: {}", choices.join(", ")));
    }
    let minimum = value
        .get("minimum")
        .or_else(|| resolved.get("minimum"))
        .and_then(serde_json::Value::as_i64);
    let maximum = value
        .get("maximum")
        .or_else(|| resolved.get("maximum"))
        .and_then(serde_json::Value::as_i64);
    match (minimum, maximum) {
        (Some(min), Some(max)) => parts.push(format!("range {min}-{max}")),
        (Some(min), None) => parts.push(format!("minimum {min}")),
        (None, Some(max)) => parts.push(format!("maximum {max}")),
        (None, None) => {}
    }
    let min_length = value
        .get("minLength")
        .or_else(|| resolved.get("minLength"))
        .and_then(serde_json::Value::as_u64);
    let max_length = value
        .get("maxLength")
        .or_else(|| resolved.get("maxLength"))
        .and_then(serde_json::Value::as_u64);
    match (min_length, max_length) {
        (Some(min), Some(max)) => parts.push(format!("length {min}-{max}")),
        (Some(min), None) => parts.push(format!("minimum length {min}")),
        (None, Some(max)) => parts.push(format!("maximum length {max}")),
        (None, None) => {}
    }
    if let Some(pattern) = value
        .get("pattern")
        .or_else(|| resolved.get("pattern"))
        .and_then(serde_json::Value::as_str)
    {
        parts.push(format!("pattern `{pattern}`"));
    }
    if let Some(min_items) = value.get("minItems").and_then(serde_json::Value::as_u64) {
        parts.push(format!("at least {min_items} item(s)"));
    }
    if value
        .get("uniqueItems")
        .and_then(serde_json::Value::as_bool)
        == Some(true)
    {
        parts.push(String::from("unique items"));
    }
    if let Some(items) = value.get("items") {
        let item_rules = schema_constraints(items, root);
        if !item_rules.is_empty() {
            parts.push(format!("each item: {item_rules}"));
        }
    }
    parts.join("; ")
}

fn enum_choice_names(value: &serde_json::Value) -> Option<Vec<String>> {
    if let Some(enum_values) = value.get("enum").and_then(serde_json::Value::as_array) {
        let names: Vec<String> = enum_values
            .iter()
            .filter_map(serde_json::Value::as_str)
            .map(|name| format!("`{name}`"))
            .collect();
        if !names.is_empty() {
            return Some(names);
        }
    }
    let one_of = value.get("oneOf").and_then(serde_json::Value::as_array)?;
    let names: Vec<String> = one_of
        .iter()
        .filter_map(|item| item.get("const").and_then(serde_json::Value::as_str))
        .map(|name| format!("`{name}`"))
        .collect();
    if names.is_empty() { None } else { Some(names) }
}

fn schema_type(value: &serde_json::Value) -> String {
    if let Some(reference) = value.get("$ref").and_then(serde_json::Value::as_str) {
        let short = reference.rsplit('/').next().unwrap_or(reference);
        return format!("`{short}`");
    }
    if let Some(kind) = value.get("type").and_then(serde_json::Value::as_str) {
        return format!("`{kind}`");
    }
    if let Some(types) = value.get("type").and_then(serde_json::Value::as_array) {
        let names: Vec<String> = types
            .iter()
            .filter_map(serde_json::Value::as_str)
            .map(|name| format!("`{name}`"))
            .collect();
        return names.join(" or ");
    }
    if let Some(any_of) = value.get("anyOf").and_then(serde_json::Value::as_array) {
        let names: Vec<String> = any_of.iter().map(schema_type).collect();
        return names.join(" or ");
    }
    if let Some(values) = value.get("enum").and_then(serde_json::Value::as_array) {
        let names: Vec<String> = values
            .iter()
            .filter_map(serde_json::Value::as_str)
            .map(|name| format!("`{name}`"))
            .collect();
        if !names.is_empty() {
            return format!("enum: {}", names.join(", "));
        }
    }
    if value.get("type").and_then(serde_json::Value::as_str) == Some("array")
        && let Some(items) = value.get("items")
    {
        return format!("array of {}", schema_type(items));
    }
    String::from("`unknown`")
}

fn schema_default(value: &serde_json::Value) -> String {
    match value.get("default") {
        Some(default) => match default {
            serde_json::Value::String(text) => format!("`{text}`"),
            other => format!("`{other}`"),
        },
        None => String::new(),
    }
}

fn escape_markdown_cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

/// Loads and validates docs-site locale catalogs.
///
/// # Errors
///
/// Returns [`ReleaseError::Validation`] listing missing locales, keys, markers,
/// or direction mismatches.
pub fn validate_site_locales(root: &Path) -> Result<BTreeMap<String, SiteLocale>, ReleaseError> {
    let mut locales = BTreeMap::new();
    let mut errors = Vec::new();
    for locale_id in DOCS_SITE_LOCALES {
        let path = root.join("docs/i18n").join(format!("{locale_id}.json"));
        let text = fs::read_to_string(&path).map_err(|error| {
            ReleaseError::Validation(format!(
                "missing docs locale catalog {}: {error}",
                path.display()
            ))
        })?;
        let locale: SiteLocale = serde_json::from_str(&text).map_err(|error| {
            ReleaseError::Validation(format!(
                "malformed docs locale catalog {}: {error}",
                path.display()
            ))
        })?;
        if locale.locale != locale_id {
            errors.push(format!(
                "docs locale file {} declares locale {}",
                path.display(),
                locale.locale
            ));
        }
        let expected_direction = if locale_id == "ar" { "rtl" } else { "ltr" };
        if locale.direction != expected_direction {
            errors.push(format!(
                "docs locale {locale_id} direction must be {expected_direction}"
            ));
        }
        if locale_id != "en" && !locale.machine_generated {
            errors.push(format!(
                "docs locale {locale_id} must mark machine-generated translations"
            ));
        }
        if locale_id == "en" && locale.machine_generated {
            errors.push(String::from("docs locale en cannot be machine-generated"));
        }
        if locale.language_name.trim().is_empty() {
            errors.push(format!("docs locale {locale_id} has empty language_name"));
        }
        let _inserted = locales.insert(String::from(locale_id), locale);
    }
    if let Some(english) = locales.get("en") {
        for locale_id in DOCS_SITE_LOCALES {
            let Some(locale) = locales.get(locale_id) else {
                continue;
            };
            for key in REQUIRED_SITE_STRINGS {
                match locale.strings.get(key) {
                    Some(value) if !value.trim().is_empty() => {}
                    _ => errors.push(format!(
                        "docs locale {locale_id} is missing required string {key}"
                    )),
                }
            }
            if locale
                .strings
                .get("footer_version")
                .is_some_and(|value| !value.contains("{version}"))
            {
                errors.push(format!(
                    "docs locale {locale_id} footer_version must contain {{version}}"
                ));
            }
            for key in english.strings.keys() {
                if !locale.strings.contains_key(key) {
                    errors.push(format!("docs locale {locale_id} is missing string {key}"));
                }
            }
            for key in locale.strings.keys() {
                if !english.strings.contains_key(key) {
                    errors.push(format!("docs locale {locale_id} has unknown string {key}"));
                }
            }
        }
    }
    match fs::read_to_string(root.join("docs/i18n/review-status.json")) {
        Ok(text) => match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(review) => {
                if review.get("schema").and_then(serde_json::Value::as_str)
                    != Some("quantlinks-locale-review-v1")
                {
                    errors.push(String::from(
                        "docs/i18n/review-status.json schema must be quantlinks-locale-review-v1",
                    ));
                }
                let entries = review.get("locales").and_then(serde_json::Value::as_object);
                if entries.is_none() {
                    errors.push(String::from(
                        "docs/i18n/review-status.json must contain locales object",
                    ));
                }
                if let Some(entries) = entries {
                    for locale_id in DOCS_SITE_LOCALES {
                        let expected_status = match locale_id {
                            "en" => "source",
                            _ => "machine-generated-pending-human-review",
                        };
                        let status = entries
                            .get(locale_id)
                            .and_then(|entry| entry.get("status"))
                            .and_then(serde_json::Value::as_str);
                        if status != Some(expected_status) {
                            errors.push(format!(
                                "docs locale {locale_id} review status must be {expected_status}"
                            ));
                        }
                        if expected_status == "machine-generated-pending-human-review" {
                            let reviewed = entries
                                .get(locale_id)
                                .and_then(|entry| entry.get("reviewer"))
                                .is_some_and(|reviewer| !reviewer.is_null());
                            if reviewed {
                                errors.push(format!(
                                    "docs locale {locale_id} is marked pending review but has a reviewer"
                                ));
                            }
                        }
                    }
                    for key in entries.keys() {
                        if !DOCS_SITE_LOCALES.contains(&key.as_str()) {
                            errors.push(format!("unknown locale in review-status.json: {key}"));
                        }
                    }
                }
            }
            Err(error) => errors.push(format!("invalid docs/i18n/review-status.json: {error}")),
        },
        Err(error) => errors.push(format!("missing docs/i18n/review-status.json: {error}")),
    }
    if errors.is_empty() {
        Ok(locales)
    } else {
        Err(ReleaseError::Validation(errors.join("; ")))
    }
}

/// Validates generated reference files, policy assets, runbooks, and in-app UI
/// docs build pinning.
///
/// # Errors
///
/// Returns [`ReleaseError::Validation`] describing every failed asset check.
pub fn validate_docs_assets(root: &Path) -> Result<(), ReleaseError> {
    let mut errors = Vec::new();

    let api_expected = generated_api_reference();
    check_file_text(
        root,
        "docs/api-reference.md",
        &api_expected,
        "API reference is out of date; regenerate from net-api IDL",
        &mut errors,
    );

    let schema_expected = generated_config_schema_json().map_err(|error| {
        ReleaseError::Validation(format!("config schema generation failed: {error}"))
    })?;
    check_file_text(
        root,
        "docs/config-schema.json",
        &schema_expected,
        "config schema is out of date; regenerate from net_config schema",
        &mut errors,
    );

    let config_expected = generated_config_reference().map_err(|error| {
        ReleaseError::Validation(format!("config reference generation failed: {error}"))
    })?;
    check_file_text(
        root,
        "docs/config-reference.md",
        &config_expected,
        "config reference is out of date; regenerate from net_config schema",
        &mut errors,
    );

    let access = crate::access_docs::generated_access_docs().map_err(|error| {
        ReleaseError::Validation(format!("access schema generation failed: {error}"))
    })?;
    for (relative, expected) in &access {
        check_file_text(
            root,
            relative,
            expected,
            "access reference is out of date; regenerate from the net-access schema",
            &mut errors,
        );
    }

    let policy_path = root.join("docs/policy.md");
    match fs::read_to_string(&policy_path) {
        Ok(text) => {
            for class in net_policy::REFERENCE_CONSTRAINT_CLASSES {
                if net_policy::reference_bundle(class).is_err() {
                    errors.push(format!("policy reference bundle {class} failed validation"));
                }
                if !text.contains(class) {
                    errors.push(format!(
                        "docs/policy.md does not document policy class {class}"
                    ));
                }
            }
        }
        Err(error) => errors.push(format!("missing docs/policy.md: {error}")),
    }

    for (key, relative) in REQUIRED_RUNBOOKS {
        let path = root.join(relative);
        match fs::read_to_string(&path) {
            Ok(text) if !text.trim().is_empty() => {}
            Ok(_empty) => errors.push(format!("runbook {relative} is empty")),
            Err(error) => errors.push(format!("missing runbook {relative} for {key}: {error}")),
        }
    }

    for (key, relative) in [
        ("site-home", "docs/home.md"),
        ("documentation-guide", "docs/README.md"),
        ("roles", "docs/roles.md"),
        ("update-signing", "docs/update-signing.md"),
        ("release-engineering", "docs/release-engineering.md"),
        ("release-process", "docs/release-process.md"),
        ("threat-model", "docs/threat-model.md"),
        ("quickstart", "docs/quickstart.md"),
        ("two-node-tutorial", "docs/two-node-tutorial.md"),
        ("app-guide", "docs/app-guide.md"),
        ("install", "docs/install.md"),
        ("user-guide", "docs/user-guide.md"),
        ("operator-guide", "docs/operator-guide.md"),
        ("cli-reference", "docs/cli-reference.md"),
        ("configuration-guide", "docs/configuration-guide.md"),
        ("troubleshooting", "docs/troubleshooting.md"),
        ("programs", "docs/programs.md"),
        ("features", "docs/features.md"),
        ("settings-reference", "docs/settings-reference.md"),
        ("networking-guide", "docs/networking-guide.md"),
        ("design", "docs/mesh-links-design.md"),
        ("access", "docs/access-protocol.md"),
        ("content-guide", "docs/content-guide.md"),
        ("plugins-guide", "docs/plugins-guide.md"),
        ("constrained-guide", "docs/constrained-guide.md"),
        ("radio-hardware", "docs/radio-hardware.md"),
        ("mesh-network-guide", "docs/mesh-network-guide.md"),
        ("use-cases", "docs/use-cases.md"),
        (
            "use-case-encrypted-chat",
            "docs/use-cases/encrypted-chat.md",
        ),
        ("use-case-file-transfer", "docs/use-cases/file-transfer.md"),
        (
            "use-case-decentralized-web",
            "docs/use-cases/decentralized-web.md",
        ),
        (
            "use-case-private-group-vpn",
            "docs/use-cases/private-group-vpn.md",
        ),
        (
            "use-case-sandboxed-services",
            "docs/use-cases/sandboxed-services.md",
        ),
        (
            "use-case-voice-and-video",
            "docs/use-cases/voice-and-video.md",
        ),
        (
            "use-case-constrained-and-dtn",
            "docs/use-cases/constrained-and-dtn.md",
        ),
        ("identity-guide", "docs/identity-guide.md"),
        ("observability-guide", "docs/observability-guide.md"),
        ("limits", "docs/limits.md"),
        ("security", "SECURITY.md"),
        ("verification", "docs/verification.md"),
    ] {
        let path = root.join(relative);
        if !path.is_file() {
            errors.push(format!("missing {key} document {relative}"));
        }
    }

    let docs_root = root.join("docs");
    match walk_files(&docs_root) {
        Ok(entries) => {
            for relative in entries {
                if !relative.ends_with(".md") {
                    continue;
                }
                let path = docs_root.join(&relative);
                let Ok(text) = fs::read_to_string(&path) else {
                    continue;
                };
                for line in text.lines() {
                    let Some(image) = parse_image_line(line.trim()) else {
                        continue;
                    };
                    let src = image.src.trim();
                    if src.starts_with("http://")
                        || src.starts_with("https://")
                        || src.starts_with("data:")
                    {
                        continue;
                    }
                    let target = src.split('#').next().unwrap_or(src);
                    let resolved = path.parent().unwrap_or(&docs_root).join(target);
                    if !resolved.is_file() {
                        errors.push(format!("docs/{relative} references missing image {src}"));
                    }
                }
            }
        }
        Err(error) => errors.push(format!("cannot scan docs images: {error}")),
    }

    let ui_guide = net_ui::UI_GUIDE_MARKDOWN;
    if let Err(error) = net_ui::validate_sections(ui_guide) {
        errors.push(format!("in-app docs pinning failed: {error}"));
    }
    if net_ui::docs_version() != env!("CARGO_PKG_VERSION") {
        errors.push(String::from(
            "in-app docs version differs from release tooling version",
        ));
    }
    let mut catalogs = BTreeMap::new();
    for locale in ["en", "fr", "zh-CN", "ar", "es", "pseudo"] {
        let path = root
            .join("crates/net-ui/web/locales")
            .join(format!("{locale}.ftl"));
        match fs::read_to_string(&path) {
            Ok(text) => {
                let _inserted = catalogs.insert(String::from(locale), text);
            }
            Err(error) => errors.push(format!(
                "missing UI locale catalog {}: {error}",
                path.display()
            )),
        }
    }
    if catalogs.len() == 6
        && let Err(catalog_errors) = net_ui::validate_catalogs(&catalogs)
    {
        errors.extend(catalog_errors);
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(ReleaseError::Validation(errors.join("; ")))
    }
}

fn check_file_text(
    root: &Path,
    relative: &str,
    expected: &str,
    message: &str,
    errors: &mut Vec<String>,
) {
    let path = root.join(relative);
    match fs::read_to_string(&path) {
        Ok(actual) if actual == expected => {}
        Ok(_different) => errors.push(format!("{relative}: {message}")),
        Err(error) => errors.push(format!("missing {relative}: {error}")),
    }
}

/// Builds every file of the localized static docs site in memory.
///
/// # Errors
///
/// Returns validation, generation, or serialization errors.
pub fn build_docs_site(root: &Path) -> Result<BTreeMap<String, Vec<u8>>, ReleaseError> {
    validate_docs_assets(root)?;
    let locales = validate_site_locales(root)?;
    let version = env!("CARGO_PKG_VERSION");
    let pages = page_markdown(root)?;
    let mut files = BTreeMap::new();

    let _css = files.insert(String::from("site.css"), site_css().as_bytes().to_vec());
    let _js = files.insert(String::from("site.js"), site_js().as_bytes().to_vec());
    let _logo = files.insert(
        String::from("assets/logo.svg"),
        site_logo_svg().as_bytes().to_vec(),
    );
    let _nojekyll = files.insert(String::from(".nojekyll"), Vec::new());
    let docs_assets = root.join("docs/assets");
    match walk_files(&docs_assets) {
        Ok(entries) => {
            for relative in entries {
                let path = docs_assets.join(&relative);
                let bytes = fs::read(&path).map_err(|error| {
                    ReleaseError::Io(format!("cannot read {}: {error}", path.display()))
                })?;
                let _inserted = files.insert(format!("assets/{relative}"), bytes);
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(ReleaseError::Io(format!(
                "cannot read {}: {error}",
                docs_assets.display()
            )));
        }
    }

    let mut locale_links = String::new();
    for locale_id in DOCS_SITE_LOCALES {
        if let Some(locale) = locales.get(locale_id) {
            locale_links.push_str(&format!(
                "<li><a class=\"locale-card\" href=\"{id}/index.html\" lang=\"{id}\" hreflang=\"{id}\"><span class=\"locale-code\">{code}</span><span class=\"locale-name\">{name}</span><span class=\"locale-arrow\" aria-hidden=\"true\">&rarr;</span></a></li>\n",
                id = escape_html(locale_id),
                code = escape_html(&locale_id.to_uppercase()),
                name = escape_html(&locale.language_name)
            ));
        }
    }
    let root_html = format!(
        r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="dark light">
<meta name="referrer" content="no-referrer">
<meta http-equiv="Content-Security-Policy" content="default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'none'">
<meta name="description" content="Post-quantum peer-to-peer network and service stack documentation.">
<title>quantlinks documentation</title>
<link rel="stylesheet" href="site.css">
<link rel="icon" href="assets/logo.svg" type="image/svg+xml">
<script defer src="site.js"></script>
</head>
<body class="ql-root">
<a class="skip" href="#content">Skip to content</a>
<main class="root-shell" id="content" tabindex="-1">
  <section class="root-hero">
    <img class="root-logo" src="assets/logo.svg" alt="quantlinks" width="88" height="88">
    <h1>quantlinks</h1>
    <p class="root-tagline">Post-quantum peer-to-peer network and service stack. Choose a language to read the documentation.</p>
    <a class="btn btn-primary" href="en/index.html">English documentation</a>
  </section>
  <section class="locale-section">
    <h2>Choose a language</h2>
    <ul class="locale-grid">{locale_links}</ul>
  </section>
  <footer class="root-footer"><p>quantlinks documentation</p></footer>
</main>
</body>
</html>
"##
    );
    let _root = files.insert(String::from("index.html"), root_html.into_bytes());

    for locale_id in DOCS_SITE_LOCALES {
        let Some(locale) = locales.get(locale_id) else {
            continue;
        };
        let search_index = build_search_index(locale, &pages)?;
        let _search_inserted = files.insert(
            format!("{locale_id}/search-index.js"),
            search_index.into_bytes(),
        );
        for page in &DOC_PAGES {
            let Some(markdown) = pages.get(page.slug) else {
                continue;
            };
            let path = if page.slug == "home" {
                format!("{locale_id}/index.html")
            } else {
                format!("{locale_id}/{}.html", page.slug)
            };
            let depth = path.matches('/').count();
            let root_prefix = "../".repeat(depth);
            let title = locale
                .strings
                .get(page.title_key)
                .map_or_else(|| page.slug.to_string(), String::clone);
            let html = render_page(
                locale_id,
                locale,
                &title,
                page,
                markdown,
                &root_prefix,
                version,
                &locales,
            );
            let _inserted = files.insert(path, html.into_bytes());
        }
    }
    Ok(files)
}

fn page_markdown(root: &Path) -> Result<BTreeMap<&'static str, String>, ReleaseError> {
    let mut pages = BTreeMap::new();
    drop(pages.insert("home", read_doc(root, "docs/home.md")?));
    drop(pages.insert("comparison", read_doc(root, "docs/comparison.md")?));
    drop(pages.insert("documentation-guide", read_doc(root, "docs/README.md")?));
    drop(pages.insert("api-reference", generated_api_reference()));
    drop(pages.insert("config-reference", generated_config_reference()?));
    drop(pages.insert("policy", read_doc(root, "docs/policy.md")?));
    drop(pages.insert("roles", read_doc(root, "docs/roles.md")?));
    drop(pages.insert("update-signing", read_doc(root, "docs/update-signing.md")?));
    drop(pages.insert(
        "release-engineering",
        read_doc(root, "docs/release-engineering.md")?,
    ));
    drop(pages.insert(
        "release-process",
        read_doc(root, "docs/release-process.md")?,
    ));
    drop(pages.insert("threat-model", read_doc(root, "docs/threat-model.md")?));
    drop(pages.insert(
        "runbooks/relay-operation",
        read_doc(root, "docs/runbooks/relay-operation.md")?,
    ));
    drop(pages.insert(
        "runbooks/identity-rotation",
        read_doc(root, "docs/runbooks/identity-rotation.md")?,
    ));
    drop(pages.insert(
        "runbooks/orphaned-route-recovery",
        read_doc(root, "docs/runbooks/orphaned-route-recovery.md")?,
    ));
    drop(pages.insert(
        "runbooks/incident-response",
        read_doc(root, "docs/runbooks/incident-response.md")?,
    ));
    drop(pages.insert(
        "runbooks/telemetry-collector",
        read_doc(root, "docs/runbooks/telemetry-collector.md")?,
    ));
    drop(pages.insert(
        "runbooks/support-sharing",
        read_doc(root, "docs/runbooks/support-sharing.md")?,
    ));
    drop(pages.insert("ui-guide", String::from(net_ui::UI_GUIDE_MARKDOWN)));
    drop(pages.insert("quickstart", read_doc(root, "docs/quickstart.md")?));
    drop(pages.insert(
        "two-node-tutorial",
        read_doc(root, "docs/two-node-tutorial.md")?,
    ));
    drop(pages.insert("app-guide", read_doc(root, "docs/app-guide.md")?));
    drop(pages.insert("install", read_doc(root, "docs/install.md")?));
    drop(pages.insert("user-guide", read_doc(root, "docs/user-guide.md")?));
    drop(pages.insert("operator-guide", read_doc(root, "docs/operator-guide.md")?));
    drop(pages.insert("cli-reference", read_doc(root, "docs/cli-reference.md")?));
    drop(pages.insert(
        "configuration-guide",
        read_doc(root, "docs/configuration-guide.md")?,
    ));
    drop(pages.insert(
        "troubleshooting",
        read_doc(root, "docs/troubleshooting.md")?,
    ));
    drop(pages.insert("programs", read_doc(root, "docs/programs.md")?));
    drop(pages.insert("features", read_doc(root, "docs/features.md")?));
    drop(pages.insert(
        "settings-reference",
        read_doc(root, "docs/settings-reference.md")?,
    ));
    drop(pages.insert(
        "networking-guide",
        read_doc(root, "docs/networking-guide.md")?,
    ));
    drop(pages.insert(
        "mesh-links-design",
        read_doc(root, "docs/mesh-links-design.md")?,
    ));
    drop(pages.insert(
        "access-protocol",
        read_doc(root, "docs/access-protocol.md")?,
    ));
    drop(pages.insert("access-reference", crate::access_docs::access_reference()?));
    drop(pages.insert("content-guide", read_doc(root, "docs/content-guide.md")?));
    drop(pages.insert("plugins-guide", read_doc(root, "docs/plugins-guide.md")?));
    drop(pages.insert(
        "constrained-guide",
        read_doc(root, "docs/constrained-guide.md")?,
    ));
    drop(pages.insert("radio-hardware", read_doc(root, "docs/radio-hardware.md")?));
    drop(pages.insert(
        "mesh-network-guide",
        read_doc(root, "docs/mesh-network-guide.md")?,
    ));
    drop(pages.insert("use-cases", read_doc(root, "docs/use-cases.md")?));
    drop(pages.insert(
        "use-cases/encrypted-chat",
        read_doc(root, "docs/use-cases/encrypted-chat.md")?,
    ));
    drop(pages.insert(
        "use-cases/file-transfer",
        read_doc(root, "docs/use-cases/file-transfer.md")?,
    ));
    drop(pages.insert(
        "use-cases/decentralized-web",
        read_doc(root, "docs/use-cases/decentralized-web.md")?,
    ));
    drop(pages.insert(
        "use-cases/private-group-vpn",
        read_doc(root, "docs/use-cases/private-group-vpn.md")?,
    ));
    drop(pages.insert(
        "use-cases/sandboxed-services",
        read_doc(root, "docs/use-cases/sandboxed-services.md")?,
    ));
    drop(pages.insert(
        "use-cases/voice-and-video",
        read_doc(root, "docs/use-cases/voice-and-video.md")?,
    ));
    drop(pages.insert(
        "use-cases/constrained-and-dtn",
        read_doc(root, "docs/use-cases/constrained-and-dtn.md")?,
    ));
    drop(pages.insert("identity-guide", read_doc(root, "docs/identity-guide.md")?));
    drop(pages.insert(
        "observability-guide",
        read_doc(root, "docs/observability-guide.md")?,
    ));
    drop(pages.insert("limits", read_doc(root, "docs/limits.md")?));
    drop(pages.insert("security", read_doc(root, "SECURITY.md")?));
    drop(pages.insert("verification", read_doc(root, "docs/verification.md")?));
    Ok(pages)
}

fn read_doc(root: &Path, relative: &str) -> Result<String, ReleaseError> {
    let path = root.join(relative);
    fs::read_to_string(&path).map_err(|error| {
        ReleaseError::Validation(format!("cannot read {}: {error}", path.display()))
    })
}

/// Navigation groups shown in the localized docs sidebar.
const NAV_GROUPS: [(&str, &[&str]); 6] = [
    (
        "nav_get_started",
        &[
            "home",
            "comparison",
            "quickstart",
            "app-guide",
            "install",
            "two-node-tutorial",
        ],
    ),
    (
        "nav_use_cases",
        &[
            "use-cases",
            "use-cases/encrypted-chat",
            "use-cases/file-transfer",
            "use-cases/decentralized-web",
            "use-cases/private-group-vpn",
            "use-cases/sandboxed-services",
            "use-cases/voice-and-video",
            "use-cases/constrained-and-dtn",
            "mesh-network-guide",
        ],
    ),
    (
        "nav_guides",
        &[
            "user-guide",
            "features",
            "settings-reference",
            "networking-guide",
            "identity-guide",
            "content-guide",
            "plugins-guide",
            "constrained-guide",
            "radio-hardware",
            "observability-guide",
            "troubleshooting",
            "policy",
            "limits",
            "roles",
        ],
    ),
    (
        "nav_reference",
        &[
            "cli-reference",
            "configuration-guide",
            "config-reference",
            "api-reference",
            "access-protocol",
            "access-reference",
            "ui-guide",
        ],
    ),
    (
        "nav_runbooks",
        &[
            "runbooks/relay-operation",
            "runbooks/identity-rotation",
            "runbooks/orphaned-route-recovery",
            "runbooks/incident-response",
            "runbooks/telemetry-collector",
            "runbooks/support-sharing",
        ],
    ),
    (
        "nav_documentation",
        &[
            "operator-guide",
            "programs",
            "verification",
            "threat-model",
            "security",
            "update-signing",
            "release-engineering",
            "release-process",
            "mesh-links-design",
            "documentation-guide",
        ],
    ),
];

fn localized<'a>(strings: &'a BTreeMap<String, String>, key: &str, fallback: &'a str) -> &'a str {
    strings.get(key).map_or(fallback, String::as_str)
}

fn page_href(root_prefix: &str, locale_id: &str, slug: &str) -> String {
    let file = if slug == "home" {
        String::from("index.html")
    } else {
        format!("{slug}.html")
    };
    format!("{root_prefix}{locale_id}/{file}")
}

fn strip_leading_h1(markdown: &str) -> String {
    let mut out = String::new();
    let mut skipped = false;
    for line in markdown.lines() {
        if !skipped && line.trim_start().starts_with("# ") {
            skipped = true;
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn build_search_index(
    locale: &SiteLocale,
    pages: &BTreeMap<&'static str, String>,
) -> Result<String, ReleaseError> {
    let mut entries = Vec::new();
    for page in &DOC_PAGES {
        let Some(markdown) = pages.get(page.slug) else {
            continue;
        };
        let title = locale
            .strings
            .get(page.title_key)
            .map_or(page.slug, String::as_str);
        let href = if page.slug == "home" {
            String::from("index.html")
        } else {
            format!("{}.html", page.slug)
        };
        let (headings, text) = search_fields(markdown);
        entries.push(serde_json::json!({
            "title": title,
            "href": href,
            "headings": headings,
            "text": text,
        }));
    }
    let json = serde_json::to_string(&entries)
        .map_err(|error| ReleaseError::Serialization(error.to_string()))?;
    Ok(format!("window.__QL_SEARCH_INDEX__ = {json};\n"))
}

fn search_fields(markdown: &str) -> (Vec<String>, String) {
    let mut headings = Vec::new();
    let mut text = String::new();
    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("```") || parse_image_line(trimmed).is_some() {
            continue;
        }
        if trimmed.starts_with('#') {
            let heading = trimmed.trim_start_matches('#').trim();
            if !heading.is_empty() {
                headings.push(heading_plain_text(heading));
            }
        }
        let cleaned = search_clean(trimmed);
        if !cleaned.is_empty() {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(&cleaned);
        }
    }
    (headings, text)
}

fn search_clean(text: &str) -> String {
    let mut out = String::new();
    let mut pending_space = false;
    for ch in text.chars() {
        if ch.is_alphanumeric() || matches!(ch, '-' | '_' | '.' | '/' | ':' | '+' | '@') {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
        } else {
            pending_space = true;
        }
    }
    out
}

fn render_home_hero(
    locale_id: &str,
    root_prefix: &str,
    strings: &BTreeMap<String, String>,
) -> String {
    let site_title = localized(strings, "site_title", "quantlinks documentation");
    let tagline = localized(strings, "site_tagline", "");
    let quickstart = localized(strings, "page-quickstart", "Quick start");
    let install = localized(strings, "page-install", "Install");
    let repository = localized(strings, "ui_repository", "Repository");
    format!(
        "<section class=\"hero\">\n<div class=\"hero-mark\"><img src=\"{prefix}assets/logo.svg\" alt=\"\" width=\"64\" height=\"64\"></div>\n<h1>{site_title}</h1>\n<p class=\"hero-lede\">{tagline}</p>\n<div class=\"hero-actions\"><a class=\"btn btn-primary\" href=\"{quick_href}\">{quickstart}</a><a class=\"btn\" href=\"{install_href}\">{install}</a><a class=\"btn btn-quiet\" href=\"https://github.com/quantlinks/quantlinks\">{repository}</a></div>\n</section>\n",
        prefix = escape_html(root_prefix),
        site_title = escape_html(site_title),
        tagline = escape_html(tagline),
        quick_href = escape_html(&page_href(root_prefix, locale_id, "quickstart")),
        quickstart = escape_html(quickstart),
        install_href = escape_html(&page_href(root_prefix, locale_id, "install")),
        install = escape_html(install),
        repository = escape_html(repository),
    )
}

fn render_page(
    locale_id: &str,
    locale: &SiteLocale,
    title: &str,
    current: &DocPageSpec,
    markdown: &str,
    root_prefix: &str,
    version: &str,
    locales: &BTreeMap<String, SiteLocale>,
) -> String {
    let strings = &locale.strings;
    let site_title = localized(strings, "site_title", "quantlinks documentation");
    let tagline = localized(strings, "site_tagline", "");
    let nav_label = localized(strings, "nav_label", "Documentation");
    let skip = localized(strings, "skip_content", "Skip to content");
    let language_label = localized(strings, "language_label", "Language");
    let menu = localized(strings, "ui_menu", "Menu");
    let theme = localized(strings, "ui_theme", "Toggle color theme");
    let search = localized(strings, "ui_search", "Search documentation");
    let search_empty = localized(strings, "ui_search_empty", "No matching pages.");
    let search_results = localized(strings, "ui_search_results", "Results: {count}");
    let table_scroll = localized(strings, "ui_table_scroll", "Scrollable table");
    let toc_label = localized(strings, "ui_toc", "On this page");
    let copy_label = localized(strings, "ui_copy", "Copy");
    let copied_label = localized(strings, "ui_copied", "Copied!");
    let repository = localized(strings, "ui_repository", "Repository");
    let home_href = page_href(root_prefix, locale_id, "home");

    let mut nav_sections = String::new();
    for (group_key, slugs) in NAV_GROUPS {
        let group_label = localized(strings, group_key, group_key);
        let mut items = String::new();
        for slug in slugs {
            let Some(page) = DOC_PAGES.iter().find(|page| page.slug == *slug) else {
                continue;
            };
            let label = localized(strings, page.title_key, page.slug);
            let href = page_href(root_prefix, locale_id, page.slug);
            let current_attr = if page.slug == current.slug {
                " aria-current=\"page\""
            } else {
                ""
            };
            items.push_str(&format!(
                "<li><a class=\"nav-link\" href=\"{}\"{}>{}</a></li>\n",
                escape_html(&href),
                current_attr,
                escape_html(label)
            ));
        }
        nav_sections.push_str(&format!(
            "<section class=\"nav-section\"><p class=\"section-label\">{}</p><ul class=\"nav-list\">{items}</ul></section>\n",
            escape_html(group_label)
        ));
    }

    let mut languages = String::new();
    for entry_id in DOCS_SITE_LOCALES {
        let Some(entry) = locales.get(entry_id) else {
            continue;
        };
        let target = page_href(root_prefix, entry_id, current.slug);
        let current_attr = if entry_id == locale.locale {
            " aria-current=\"true\""
        } else {
            ""
        };
        languages.push_str(&format!(
            "<li><a class=\"language-link\" href=\"{}\" lang=\"{}\"{}>{}</a></li>\n",
            escape_html(&target),
            escape_html(entry_id),
            current_attr,
            escape_html(&entry.language_name)
        ));
    }

    let translation_notice = if locale.locale == "en" {
        localized(
            strings,
            "footer_human_translation",
            "Source language (English).",
        )
    } else if locale.machine_generated {
        localized(
            strings,
            "footer_machine_translation",
            "Machine-generated UI translation; article text remains in English pending human review.",
        )
    } else {
        localized(strings, "footer_human_translation", "Reviewed translation.")
    };
    let footer_version =
        localized(strings, "footer_version", "Version {version}").replace("{version}", version);
    let markdown_body = if current.slug == "home" {
        strip_leading_h1(markdown)
    } else {
        markdown.to_string()
    };
    let rendered = render_markdown(&markdown_body, copy_label, table_scroll);
    let linked = rewrite_site_links(&rendered.html, current);
    let body = rewrite_site_assets(&linked, root_prefix);
    let mut toc_items = String::new();
    for entry in &rendered.toc {
        let class = if entry.level >= 3 {
            "toc-link toc-link-sub"
        } else {
            "toc-link"
        };
        toc_items.push_str(&format!(
            "<li><a class=\"{}\" href=\"#{}\">{}</a></li>\n",
            class,
            escape_html(&entry.id),
            escape_html(&entry.label)
        ));
    }
    let toc_aside = if toc_items.is_empty() {
        String::new()
    } else {
        format!(
            "<nav class=\"toc\" aria-label=\"{label}\"><p class=\"toc-title\">{label}</p><ul class=\"toc-list\">{toc_items}</ul></nav>",
            label = escape_html(toc_label),
        )
    };
    let content_class = if toc_aside.is_empty() {
        "content-wrap no-toc"
    } else {
        "content-wrap"
    };
    let hero = if current.slug == "home" {
        render_home_hero(locale_id, root_prefix, strings)
    } else {
        String::new()
    };
    let machine_alert = if locale.locale != "en" && locale.machine_generated {
        format!(
            "<div class=\"site-alert\" role=\"note\"><span class=\"site-alert-icon\" aria-hidden=\"true\">i</span><p>{}</p></div>\n",
            escape_html(translation_notice)
        )
    } else {
        String::new()
    };
    let search_script = format!("{root_prefix}{locale_id}/search-index.js");
    format!(
        r##"<!doctype html>
<html lang="{lang}" dir="{dir}" data-machine-translation="{machine}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="dark light">
<meta name="referrer" content="no-referrer">
<meta http-equiv="Content-Security-Policy" content="default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'none'">
<meta name="description" content="{tagline}">
<title>{page_title} — {site_title}</title>
<link rel="stylesheet" href="{prefix}site.css">
<link rel="icon" href="{prefix}assets/logo.svg" type="image/svg+xml">
<script defer src="{search_script}"></script>
<script defer src="{prefix}site.js"></script>
</head>
<body class="ql-docs" data-page="{page_slug}" data-copy="{copy_label}" data-copied="{copied_label}" data-search-empty="{search_empty}" data-search-results="{search_results}">
<a class="skip" href="#content">{skip}</a>
<header class="site-header" role="banner">
  <div class="header-inner">
    <button class="icon-btn nav-toggle" type="button" aria-label="{menu}" aria-controls="site-sidebar" aria-expanded="false">
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 6h16v2H4zm0 5h16v2H4zm0 5h16v2H4z"/></svg>
    </button>
    <a class="brand" href="{home_href}">
      <img class="brand-logo" src="{prefix}assets/logo.svg" alt="" width="38" height="38">
      <span class="brand-copy"><span class="brand-title">{site_title}</span><span class="brand-tagline">{tagline}</span></span>
    </a>
    <div class="header-actions">
      <div class="search" role="search">
        <svg class="search-icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M9.5 3A6.5 6.5 0 0 1 16 9.5c0 1.61-.59 3.09-1.56 4.23l.27.27h.79l5 5-1.5 1.5-5-5v-.79l-.27-.27A6.52 6.52 0 0 1 9.5 16 6.5 6.5 0 0 1 3 9.5 6.5 6.5 0 0 1 9.5 3m0 2C7 5 5 7 5 9.5S7 14 9.5 14 14 12 14 9.5 12 5 9.5 5"/></svg>
        <label class="sr-only" for="site-search">{search_label}</label>
        <input id="site-search" class="search-input" type="search" placeholder="{search_label}" aria-label="{search_label}" aria-keyshortcuts="/ Control+K Meta+K" aria-controls="search-results" autocomplete="off" spellcheck="false">
        <kbd class="search-shortcut" aria-hidden="true">/</kbd>
        <div id="search-results" class="search-results" hidden></div>
        <div id="search-status" class="sr-only" role="status" aria-live="polite"></div>
      </div>
      <button class="icon-btn theme-toggle" type="button" aria-label="{theme}" title="{theme}" aria-pressed="false">
        <svg class="icon-sun" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 17a5 5 0 1 1 0-10 5 5 0 0 1 0 10m0-15h1v3h-2V2zm0 17h1v3h-2v-3zM2 11h3v2H2zm17 0h3v2h-3zM4.93 4.93l1.41-1.41 2.12 2.12-1.41 1.41zm11.03 11.03 1.41-1.41 2.12 2.12-1.41 1.41zM4.93 19.07l2.12-2.12 1.41 1.41-2.12 2.12zm11.03-11.03 2.12-2.12 1.41 1.41-2.12 2.12z"/></svg>
        <svg class="icon-moon" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 18c-.89 0-1.74-.2-2.5-.55C11.56 16.5 13 14.42 13 12s-1.44-4.5-3.5-5.45C10.26 6.2 11.11 6 12 6a6 6 0 0 1 6 6 6 6 0 0 1-6 6m8-9.31V4h-4.69L12 .69 8.69 4H4v4.69L.69 12 4 15.31V20h4.69L12 23.31 15.31 20H20v-4.69L23.31 12z"/></svg>
      </button>
      <a class="icon-btn repo-link" href="https://github.com/quantlinks/quantlinks" aria-label="{repository}" title="{repository}">
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82a7.42 7.42 0 0 1 4 0c1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8"/></svg>
      </a>
    </div>
  </div>
</header>
<div class="sidebar-overlay"></div>
<div class="site-layout">
  <aside class="sidebar" id="site-sidebar">
    <nav class="sidebar-nav" aria-label="{nav_label}">
{nav_sections}
    </nav>
    <div class="sidebar-footer">
      <nav class="languages" aria-label="{language_label}">
        <p class="section-label">{language_label}</p>
        <ul class="language-list">{languages}</ul>
      </nav>
    </div>
  </aside>
  <main class="main" id="content" tabindex="-1">
    {machine_alert}<div class="{content_class}">
      <article class="article" lang="en" dir="ltr">
{hero}{body}
      </article>
      {toc_aside}
    </div>
  </main>
</div>
<footer class="site-footer">
  <div class="footer-inner">
    <div class="footer-meta">
      <a class="footer-brand" href="{home_href}"><img src="{prefix}assets/logo.svg" alt="" width="22" height="22"><span>{site_title}</span></a>
      <p>{footer_version}</p>
    </div>
    <p class="translation-note">{translation_notice}</p>
  </div>
</footer>
<div id="copy-status" class="sr-only" role="status" aria-live="polite"></div>
</body>
</html>
"##,
        lang = escape_html(locale_id),
        dir = escape_html(&locale.direction),
        machine = locale.machine_generated,
        page_title = escape_html(title),
        site_title = escape_html(site_title),
        tagline = escape_html(tagline),
        prefix = escape_html(root_prefix),
        search_script = escape_html(&search_script),
        page_slug = escape_html(current.slug),
        copy_label = escape_html(copy_label),
        copied_label = escape_html(copied_label),
        search_empty = escape_html(search_empty),
        search_results = escape_html(search_results),
        skip = escape_html(skip),
        menu = escape_html(menu),
        home_href = escape_html(&home_href),
        search_label = escape_html(search),
        theme = escape_html(theme),
        repository = escape_html(repository),
        nav_label = escape_html(nav_label),
        nav_sections = nav_sections,
        language_label = escape_html(language_label),
        languages = languages,
        content_class = content_class,
        machine_alert = machine_alert,
        hero = hero,
        body = body,
        toc_aside = toc_aside,
        footer_version = escape_html(&footer_version),
        translation_notice = escape_html(translation_notice),
    )
}

/// Writes the generated site into an output directory.
///
/// # Errors
///
/// Returns validation or I/O errors.
pub fn write_docs_site(root: &Path, output: &Path) -> Result<(), ReleaseError> {
    let files = build_docs_site(root)?;
    if output.exists() {
        fs::remove_dir_all(output).map_err(|error| {
            ReleaseError::Io(format!("cannot clear {}: {error}", output.display()))
        })?;
    }
    for (relative, bytes) in files {
        let path = output.join(&relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                ReleaseError::Io(format!("cannot create {}: {error}", parent.display()))
            })?;
        }
        fs::write(&path, bytes).map_err(|error| {
            ReleaseError::Io(format!("cannot write {}: {error}", path.display()))
        })?;
    }
    Ok(())
}

/// Verifies a committed docs-site output matches a fresh build.
///
/// # Errors
///
/// Returns [`ReleaseError::Validation`] listing missing, stale, or extra files.
pub fn check_docs_site(root: &Path, output: &Path) -> Result<(), ReleaseError> {
    let files = build_docs_site(root)?;
    let mut errors = Vec::new();
    let mut expected_paths = BTreeSet::new();
    for (relative, bytes) in &files {
        let _inserted = expected_paths.insert(relative.clone());
        let path = output.join(relative);
        match fs::read(&path) {
            Ok(actual) if &actual == bytes => {}
            Ok(_different) => errors.push(format!("stale docs site file {relative}")),
            Err(error) => errors.push(format!("missing docs site file {relative}: {error}")),
        }
    }
    if let Ok(entries) = walk_files(output) {
        for relative in entries {
            if relative.ends_with(".html") && !expected_paths.contains(&relative) {
                errors.push(format!("unexpected docs site file {relative}"));
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(ReleaseError::Validation(errors.join("; ")))
    }
}

fn walk_files(root: &Path) -> Result<Vec<String>, std::io::Error> {
    let mut out = Vec::new();
    fn visit(base: &Path, dir: &Path, out: &mut Vec<String>) -> std::io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                visit(base, &path, out)?;
            } else if let Ok(relative) = path.strip_prefix(base) {
                out.push(
                    relative
                        .components()
                        .map(|component| component.as_os_str().to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("/"),
                );
            }
        }
        Ok(())
    }
    visit(root, root, &mut out)?;
    out.sort();
    Ok(out)
}

fn site_css() -> &'static str {
    include_str!("../assets/docs/site.css")
}

fn site_js() -> &'static str {
    include_str!("../assets/docs/site.js")
}

fn site_logo_svg() -> &'static str {
    include_str!("../assets/docs/logo.svg")
}

/// Rewrites local Markdown cross-links to generated HTML site pages.
fn rewrite_site_links(html: &str, current: &DocPageSpec) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(index) = rest.find("href=\"") {
        let (before, after_prefix) = rest.split_at(index);
        out.push_str(before);
        out.push_str("href=\"");
        let after_prefix = after_prefix.trim_start_matches("href=\"");
        let Some(end) = after_prefix.find('"') else {
            out.push_str(after_prefix);
            return out;
        };
        let (value, tail) = after_prefix.split_at(end);
        if let Some(rewritten) = rewrite_doc_link(value, current) {
            out.push_str(&rewritten);
        } else {
            out.push_str(value);
        }
        out.push('"');
        rest = tail.trim_start_matches('"');
    }
    out.push_str(rest);
    out
}

/// Rewrites local image sources to the docs-site asset root for the page depth.
fn rewrite_site_assets(html: &str, root_prefix: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(index) = rest.find("src=\"") {
        let (before, after_prefix) = rest.split_at(index);
        out.push_str(before);
        out.push_str("src=\"");
        let after_prefix = after_prefix.trim_start_matches("src=\"");
        let Some(end) = after_prefix.find('"') else {
            out.push_str(after_prefix);
            return out;
        };
        let (value, tail) = after_prefix.split_at(end);
        let stripped = value
            .trim_start_matches("./")
            .trim_start_matches("../")
            .trim_start_matches("../");
        let is_local = !(value.is_empty()
            || value.starts_with("http://")
            || value.starts_with("https://")
            || value.starts_with("data:")
            || value.starts_with('/')
            || value.starts_with('#'));
        if is_local {
            out.push_str(root_prefix);
            out.push_str(stripped);
        } else {
            out.push_str(value);
        }
        out.push('"');
        rest = tail.trim_start_matches('"');
    }
    out.push_str(rest);
    out
}

/// Parses a standalone Markdown image line with optional quoted caption.
fn parse_image_line(line: &str) -> Option<ParsedImage<'_>> {
    let rest = line.strip_prefix("![")?;
    let (alt, after_alt) = rest.split_once("](")?;
    let inside = after_alt.strip_suffix(')')?;
    if inside.is_empty() {
        return None;
    }
    let mut src = inside.trim();
    let mut caption = None;
    if let Some((before, quoted)) = src.split_once(" \"") {
        src = before.trim();
        caption = Some(quoted.strip_suffix('"')?);
    } else if let Some((before, quoted)) = src.split_once(" '") {
        src = before.trim();
        caption = Some(quoted.strip_suffix('\'')?);
    }
    if src.is_empty() || src.contains(char::is_whitespace) {
        return None;
    }
    Some(ParsedImage { alt, src, caption })
}

/// Parsed Markdown image line.
struct ParsedImage<'a> {
    /// Alternative text and fallback description.
    alt: &'a str,
    /// Image source path or URL.
    src: &'a str,
    /// Optional visible caption.
    caption: Option<&'a str>,
}

/// Maps a local `.md` link to the corresponding generated site page if known.
fn rewrite_doc_link(value: &str, current: &DocPageSpec) -> Option<String> {
    if value.starts_with("http://")
        || value.starts_with("https://")
        || value.starts_with("mailto:")
        || value.starts_with('#')
    {
        return None;
    }
    let (path, anchor) = value
        .split_once('#')
        .map_or((value, None), |(path, anchor)| (path, Some(anchor)));
    if !path.ends_with(".md") {
        return None;
    }
    let without_suffix = path.trim_end_matches(".md");
    let normalized = without_suffix.trim_start_matches("./");
    let basename = normalized.rsplit('/').next().unwrap_or(normalized);
    let mut relative_parts: alloc::vec::Vec<&str> = current
        .slug
        .rsplit_once('/')
        .map_or_else(alloc::vec::Vec::new, |(parent, _)| {
            parent.split('/').collect()
        });
    for part in normalized.split('/') {
        if part == ".." {
            let _popped = relative_parts.pop();
        } else if part != "." && !part.is_empty() {
            relative_parts.push(part);
        }
    }
    let relative_slug = relative_parts.join("/");
    let target = if basename.eq_ignore_ascii_case("security") {
        DOC_PAGES.iter().find(|page| page.slug == "security")
    } else if let Some(page) = DOC_PAGES.iter().find(|page| page.slug == relative_slug) {
        Some(page)
    } else if let Some(runbook) = DOC_PAGES
        .iter()
        .find(|page| page.slug == format!("runbooks/{basename}"))
    {
        Some(runbook)
    } else if let Some(page) = DOC_PAGES.iter().find(|page| page.slug == basename) {
        Some(page)
    } else if let Some(stripped) = normalized.strip_prefix("docs/")
        && let Some(page) = DOC_PAGES.iter().find(|page| page.slug == stripped)
    {
        Some(page)
    } else {
        None
    };
    let target = target?;
    let target_file = if target.slug == "home" {
        String::from("index.html")
    } else {
        format!("{}.html", target.slug)
    };
    let rewritten = if current.slug == target.slug {
        target_file
    } else {
        let depth = current.slug.matches('/').count();
        if depth == 0 {
            target_file
        } else {
            format!("{}{target_file}", "../".repeat(depth))
        }
    };
    Some(match anchor {
        Some(anchor) if !anchor.is_empty() => format!("{rewritten}#{anchor}"),
        _ => rewritten,
    })
}

/// Renders a practical safe subset of Markdown into HTML.
#[must_use]
pub fn markdown_to_html(markdown: &str) -> String {
    render_markdown(markdown, "Copy", "Scrollable table").html
}

/// One table-of-contents entry extracted while rendering Markdown.
struct TocEntry {
    /// Heading depth (2 or 3).
    level: u8,
    /// Stable HTML id assigned to the heading.
    id: String,
    /// Plain-text heading label.
    label: String,
}

/// Markdown output plus extracted table-of-contents entries.
struct RenderedMarkdown {
    /// Rendered HTML.
    html: String,
    /// Section headings for the page table of contents.
    toc: Vec<TocEntry>,
}

/// One list marker kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListKind {
    /// Bulleted list.
    Unordered,
    /// Numbered list.
    Ordered,
}

fn render_markdown(markdown: &str, copy_label: &str, table_label: &str) -> RenderedMarkdown {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut out = String::new();
    let mut toc = Vec::new();
    let mut heading_ids = BTreeMap::new();
    let mut index = 0_usize;
    while let Some(line) = lines.get(index) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            index = index.saturating_add(1);
            continue;
        }
        if trimmed.starts_with("```") {
            let language = trimmed.trim_start_matches("```").trim();
            let mut code = String::new();
            index = index.saturating_add(1);
            while let Some(code_line) = lines.get(index) {
                if code_line.trim().starts_with("```") {
                    index = index.saturating_add(1);
                    break;
                }
                code.push_str(code_line);
                code.push('\n');
                index = index.saturating_add(1);
            }
            let language_label = if language.is_empty() {
                "code"
            } else {
                language
            };
            out.push_str("<div class=\"code-block\"><div class=\"code-toolbar\"><span class=\"code-language\">");
            out.push_str(&escape_html(language_label));
            out.push_str("</span><button type=\"button\" class=\"copy-button\" data-copy-button aria-label=\"");
            out.push_str(&escape_html(copy_label));
            out.push_str("\"><svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M16 1H4a2 2 0 0 0-2 2v14h2V3h12zm3 4H8a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2m0 16H8V7h11z\"/></svg><span class=\"copy-label\">");
            out.push_str(&escape_html(copy_label));
            out.push_str("</span></button></div><pre tabindex=\"0\"><code");
            if !language.is_empty() {
                out.push_str(" class=\"language-");
                out.push_str(&escape_html(language));
                out.push('"');
            }
            out.push('>');
            out.push_str(&crate::highlight::highlight_code(language, &code));
            out.push_str("</code></pre></div>\n");
            continue;
        }
        if trimmed.starts_with('#') {
            let level = trimmed
                .chars()
                .take_while(|ch| *ch == '#')
                .count()
                .clamp(1, 6);
            let text = trimmed.trim_start_matches('#').trim();
            let (visible, _explicit_anchor) = split_heading_anchor(text);
            let inline = inline_markdown(visible);
            if level == 1 {
                out.push_str("<h1>");
                out.push_str(&inline);
                out.push_str("</h1>\n");
            } else {
                let id = unique_heading_id(text, &mut heading_ids);
                out.push_str(&format!(
                    "<h{level} id=\"{}\">{inline}</h{level}>\n",
                    escape_html(&id)
                ));
                if level <= 3 {
                    toc.push(TocEntry {
                        level: u8::try_from(level).unwrap_or(2),
                        id,
                        label: heading_plain_text(text),
                    });
                }
            }
            index = index.saturating_add(1);
            continue;
        }
        if matches!(trimmed, "---" | "***" | "___") {
            out.push_str("<hr>\n");
            index = index.saturating_add(1);
            continue;
        }
        if trimmed.starts_with('>') {
            let mut quote_lines: Vec<String> = Vec::new();
            while let Some(quote_line) = lines.get(index) {
                let quote_trimmed = quote_line.trim();
                let Some(rest) = quote_trimmed.strip_prefix('>') else {
                    break;
                };
                let rest = rest.trim();
                if !rest.is_empty() {
                    quote_lines.push(String::from(rest));
                }
                index = index.saturating_add(1);
            }
            if let Some((kind, label, body)) = callout_parts(&quote_lines) {
                out.push_str(&format!(
                    "<aside class=\"callout callout-{kind}\" role=\"note\"><p class=\"callout-title\">{label}</p><p>{}</p></aside>\n",
                    inline_markdown(&body)
                ));
            } else {
                let quote = quote_lines.join(" ");
                out.push_str(&format!(
                    "<blockquote><p>{}</p></blockquote>\n",
                    inline_markdown(&quote)
                ));
            }
            continue;
        }
        if trimmed.starts_with('|')
            && lines
                .get(index.saturating_add(1))
                .is_some_and(|next| next.contains("---"))
        {
            let headers = split_table_row(trimmed);
            out.push_str(&format!(
                "<div class=\"table-wrap\" role=\"region\" aria-label=\"{}\" tabindex=\"0\"><table><thead><tr>",
                escape_html(table_label)
            ));
            for header in headers {
                out.push_str(&format!(
                    "<th scope=\"col\">{}</th>",
                    inline_markdown(&header)
                ));
            }
            out.push_str("</tr></thead><tbody>\n");
            let mut cursor = index.saturating_add(2);
            while let Some(row_line) = lines.get(cursor) {
                let row = row_line.trim();
                if !row.starts_with('|') {
                    break;
                }
                out.push_str("<tr>");
                for cell in split_table_row(row) {
                    out.push_str(&format!("<td>{}</td>", inline_markdown(&cell)));
                }
                out.push_str("</tr>\n");
                cursor = cursor.saturating_add(1);
            }
            out.push_str("</tbody></table></div>\n");
            index = cursor;
            continue;
        }
        if let Some((kind, indent, _)) = parse_list_marker(line) {
            out.push_str(&render_list(&lines, &mut index, kind, indent));
            continue;
        }
        if let Some(image) = parse_image_line(trimmed) {
            out.push_str("<figure class=\"doc-figure\"><img src=\"");
            out.push_str(&escape_html(image.src));
            out.push_str("\" alt=\"");
            out.push_str(&escape_html(image.alt));
            out.push_str("\" loading=\"lazy\" decoding=\"async\">");
            if let Some(caption) = image.caption {
                out.push_str("<figcaption>");
                out.push_str(&escape_html(caption));
                out.push_str("</figcaption>");
            }
            out.push_str("</figure>\n");
            index = index.saturating_add(1);
            continue;
        }
        let mut paragraph = String::from(line.trim());
        index = index.saturating_add(1);
        while let Some(next) = lines.get(index) {
            if starts_block(&lines, index) {
                break;
            }
            paragraph.push(' ');
            paragraph.push_str(next.trim());
            index = index.saturating_add(1);
        }
        out.push_str(&format!("<p>{}</p>\n", inline_markdown(&paragraph)));
    }
    RenderedMarkdown { html: out, toc }
}

/// Parses a `> [!NOTE]`-style callout block into kind, label, and body text.
fn callout_parts(lines: &[String]) -> Option<(&'static str, &'static str, String)> {
    let first = lines.first()?;
    let rest = first.strip_prefix("[!")?;
    let close = rest.find(']')?;
    let (kind, label) = match rest[..close].trim().to_ascii_lowercase().as_str() {
        "note" => ("note", "Note"),
        "tip" => ("tip", "Tip"),
        "warning" => ("warning", "Warning"),
        "important" => ("important", "Important"),
        _ => return None,
    };
    let mut parts = Vec::new();
    let tail = rest[close + 1..].trim();
    if !tail.is_empty() {
        parts.push(String::from(tail));
    }
    for line in &lines[1..] {
        parts.push(line.clone());
    }
    Some((kind, label, parts.join(" ")))
}

fn leading_spaces(line: &str) -> usize {
    line.chars().take_while(|ch| *ch == ' ').count()
}

fn parse_list_marker(line: &str) -> Option<(ListKind, usize, &str)> {
    let indent = leading_spaces(line);
    let body = line.trim_start_matches(' ');
    if let Some(rest) = body
        .strip_prefix("- ")
        .or_else(|| body.strip_prefix("* "))
        .or_else(|| body.strip_prefix("+ "))
    {
        return Some((ListKind::Unordered, indent, rest.trim_start()));
    }
    let digits = body.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 {
        let rest = body.get(digits..)?;
        if let Some(item) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some((ListKind::Ordered, indent, item.trim_start()));
        }
    }
    None
}

fn starts_block(lines: &[&str], index: usize) -> bool {
    let Some(line) = lines.get(index) else {
        return true;
    };
    let trimmed = line.trim();
    if trimmed.is_empty()
        || parse_image_line(trimmed).is_some()
        || trimmed.starts_with("```")
        || trimmed.starts_with('#')
        || trimmed.starts_with('>')
        || matches!(trimmed, "---" | "***" | "___")
        || parse_list_marker(line).is_some()
    {
        return true;
    }
    trimmed.starts_with('|')
        && lines
            .get(index.saturating_add(1))
            .is_some_and(|next| next.contains("---"))
}

fn render_list(lines: &[&str], index: &mut usize, kind: ListKind, base_indent: usize) -> String {
    let tag = match kind {
        ListKind::Unordered => "ul",
        ListKind::Ordered => "ol",
    };
    let mut html = format!("<{tag}>\n");
    while let Some(line) = lines.get(*index) {
        if line.trim().is_empty() {
            let mut look = index.saturating_add(1);
            while lines.get(look).is_some_and(|next| next.trim().is_empty()) {
                look = look.saturating_add(1);
            }
            let Some(next) = lines.get(look) else {
                break;
            };
            if leading_spaces(next) == base_indent
                && parse_list_marker(next).is_some_and(|(next_kind, _, _)| next_kind == kind)
            {
                *index = look;
                continue;
            }
            break;
        }
        let Some((marker_kind, indent, first_text)) = parse_list_marker(line) else {
            break;
        };
        if marker_kind != kind || indent != base_indent {
            break;
        }
        *index = index.saturating_add(1);
        let mut content = String::from(first_text.trim());
        let mut nested = String::new();
        while let Some(next) = lines.get(*index) {
            if next.trim().is_empty() {
                let mut look = index.saturating_add(1);
                while lines
                    .get(look)
                    .is_some_and(|candidate| candidate.trim().is_empty())
                {
                    look = look.saturating_add(1);
                }
                if let Some(nonblank) = lines.get(look)
                    && leading_spaces(nonblank) > base_indent
                {
                    *index = look;
                    continue;
                }
                break;
            }
            let next_indent = leading_spaces(next);
            if next_indent <= base_indent {
                break;
            }
            if let Some((nested_kind, nested_indent, _)) = parse_list_marker(next) {
                if nested.is_empty() {
                    nested.push('\n');
                }
                nested.push_str(&render_list(lines, index, nested_kind, nested_indent));
                continue;
            }
            if !content.is_empty() {
                content.push(' ');
            }
            content.push_str(next.trim());
            *index = index.saturating_add(1);
        }
        html.push_str("<li>");
        html.push_str(&inline_markdown(&content));
        if !nested.is_empty() {
            html.push_str(&nested);
        }
        html.push_str("</li>\n");
    }
    html.push_str(&format!("</{tag}>\n"));
    html
}

fn split_heading_anchor(text: &str) -> (&str, Option<&str>) {
    let trimmed = text.trim();
    let Some((before, after_hash)) = trimmed.rsplit_once("{#") else {
        return (trimmed, None);
    };
    let Some(anchor) = after_hash.strip_suffix('}') else {
        return (trimmed, None);
    };
    if anchor.is_empty()
        || !anchor
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
    {
        return (trimmed, None);
    }
    let title = before.trim_end();
    if title.is_empty() {
        return (trimmed, None);
    }
    (title, Some(anchor))
}

fn heading_plain_text(text: &str) -> String {
    let (visible, _anchor) = split_heading_anchor(text);
    let mut out = String::new();
    for ch in visible.chars() {
        if !matches!(ch, '`' | '*') {
            out.push(ch);
        }
    }
    out
}

fn heading_slug(text: &str) -> String {
    let plain = heading_plain_text(text);
    let mut slug = String::new();
    let mut pending_dash = false;
    for ch in plain.chars() {
        if ch.is_alphanumeric() {
            if pending_dash && !slug.is_empty() {
                slug.push('-');
            }
            pending_dash = false;
            for lower in ch.to_lowercase() {
                slug.push(lower);
            }
        } else {
            pending_dash = true;
        }
    }
    if slug.is_empty() {
        String::from("section")
    } else {
        slug
    }
}

fn unique_heading_id(text: &str, seen: &mut BTreeMap<String, usize>) -> String {
    let (_visible, explicit) = split_heading_anchor(text);
    let base = match explicit {
        Some(anchor) => String::from(anchor),
        None => heading_slug(text),
    };
    let count = seen.get(&base).copied().unwrap_or(0);
    let _previous = seen.insert(base.clone(), count.saturating_add(1));
    if count == 0 {
        base
    } else {
        format!("{base}-{}", count.saturating_add(1))
    }
}

fn split_table_row(row: &str) -> Vec<String> {
    row.trim()
        .trim_start_matches('|')
        .trim_end_matches('|')
        .split('|')
        .map(|cell| cell.trim().to_string())
        .collect()
}

fn inline_markdown(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut index = 0_usize;
    while let Some(ch) = chars.get(index).copied() {
        match ch {
            '`' => {
                if let Some(end) = find_char(&chars, index.saturating_add(1), '`') {
                    let code: String = chars[index.saturating_add(1)..end].iter().collect();
                    out.push_str("<code>");
                    out.push_str(&escape_html(&code));
                    out.push_str("</code>");
                    index = end.saturating_add(1);
                } else {
                    out.push_str("`");
                    index = index.saturating_add(1);
                }
            }
            '*' if chars.get(index.saturating_add(1)) == Some(&'*') => {
                if let Some(end) = find_pair(&chars, index.saturating_add(2), '*') {
                    let strong: String = chars[index.saturating_add(2)..end].iter().collect();
                    out.push_str("<strong>");
                    out.push_str(&inline_markdown(&strong));
                    out.push_str("</strong>");
                    index = end.saturating_add(2);
                } else {
                    out.push_str("*");
                    index = index.saturating_add(1);
                }
            }
            '<' => {
                if let Some(end) = find_char(&chars, index.saturating_add(1), '>') {
                    let inner: String = chars[index.saturating_add(1)..end].iter().collect();
                    if inner.starts_with("http://") || inner.starts_with("https://") {
                        let escaped = escape_html(&inner);
                        out.push_str(&format!("<a href=\"{escaped}\">{escaped}</a>"));
                        index = end.saturating_add(1);
                    } else {
                        out.push_str("&lt;");
                        index = index.saturating_add(1);
                    }
                } else {
                    out.push_str("&lt;");
                    index = index.saturating_add(1);
                }
            }
            'h' => {
                if starts_with_url(&chars, index) {
                    let mut cursor = index;
                    let mut url = String::new();
                    while let Some(ch) = chars.get(cursor).copied() {
                        if ch.is_whitespace() || matches!(ch, '<' | '>' | '"' | '\'' | '`') {
                            break;
                        }
                        url.push(ch);
                        cursor = cursor.saturating_add(1);
                    }
                    let trimmed = url.trim_end_matches(|ch: char| {
                        matches!(ch, '.' | ',' | ';' | ':' | '!' | '?' | ')')
                    });
                    let consumed = trimmed.chars().count();
                    let escaped = escape_html(trimmed);
                    out.push_str(&format!("<a href=\"{escaped}\">{escaped}</a>"));
                    index = index.saturating_add(consumed);
                } else {
                    out.push_str("h");
                    index = index.saturating_add(1);
                }
            }
            '[' => {
                if let Some(close_label) = find_char(&chars, index.saturating_add(1), ']')
                    && chars.get(close_label.saturating_add(1)) == Some(&'(')
                    && let Some(close_url) = find_char(&chars, close_label.saturating_add(2), ')')
                {
                    let label: String =
                        chars[index.saturating_add(1)..close_label].iter().collect();
                    let url: String = chars[close_label.saturating_add(2)..close_url]
                        .iter()
                        .collect();
                    out.push_str(&format!(
                        "<a href=\"{}\">{}</a>",
                        escape_html(&url),
                        escape_html(&label)
                    ));
                    index = close_url.saturating_add(1);
                } else {
                    out.push_str("[");
                    index = index.saturating_add(1);
                }
            }
            other => {
                out.push_str(&escape_html(&other.to_string()));
                index = index.saturating_add(1);
            }
        }
    }
    out
}

fn starts_with_url(chars: &[char], start: usize) -> bool {
    for prefix in ["https://", "http://"] {
        let mut index = start;
        let mut matched = true;
        for needle in prefix.chars() {
            if chars.get(index) != Some(&needle) {
                matched = false;
                break;
            }
            index = index.saturating_add(1);
        }
        if matched {
            return true;
        }
    }
    false
}

fn find_char(chars: &[char], start: usize, needle: char) -> Option<usize> {
    let mut index = start;
    while let Some(ch) = chars.get(index).copied() {
        if ch == needle {
            return Some(index);
        }
        index = index.saturating_add(1);
    }
    None
}

fn find_pair(chars: &[char], start: usize, needle: char) -> Option<usize> {
    let mut index = start;
    while let Some(ch) = chars.get(index).copied() {
        if ch == needle && chars.get(index.saturating_add(1)) == Some(&needle) {
            return Some(index);
        }
        index = index.saturating_add(1);
    }
    None
}

/// Escapes HTML text and attribute content.
#[must_use]
pub fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{
        DocPageSpec, heading_plain_text, markdown_to_html, render_markdown, rewrite_doc_link,
        schema_constraints, search_fields,
    };

    #[test]
    fn heading_anchor_suffixes_are_stripped_from_titles_but_keep_ids() {
        let html = markdown_to_html("## Overview {#overview}\n\nBody.\n");
        assert!(html.contains("<h2 id=\"overview\">Overview</h2>"));
        assert!(!html.contains("{#overview}"));

        let rendered = render_markdown(
            "## Network and plan/apply {#network}\n",
            "Copy",
            "Scrollable table",
        );
        let entry = rendered
            .toc
            .first()
            .expect("anchored heading is in the TOC");
        assert_eq!(entry.id, "network");
        assert_eq!(entry.label, "Network and plan/apply");
        assert!(
            rendered
                .html
                .contains("<h2 id=\"network\">Network and plan/apply</h2>")
        );

        assert_eq!(
            heading_plain_text("In-app documentation {#docs}"),
            "In-app documentation"
        );
        let (headings, _text) = search_fields("## Overview {#overview}\n");
        assert_eq!(headings, ["Overview"]);
    }

    #[test]
    fn fenced_code_blocks_emit_highlight_spans_and_escape_html() {
        let html = markdown_to_html("```sh\nnetctl --json # <tag>\n```\n");
        assert!(
            html.contains("<code class=\"language-sh\"><span class=\"tok-command\">netctl</span>")
        );
        assert!(html.contains("<span class=\"tok-flag\">--json</span>"));
        assert!(html.contains("<span class=\"tok-comment\"># &lt;tag&gt;</span>"));
        let plain = markdown_to_html("```text\n<tag> & value\n```\n");
        assert!(plain.contains("<code class=\"language-text\">&lt;tag&gt; &amp; value\n</code>"));
    }

    #[test]
    fn callouts_render_as_notices_while_plain_blockquotes_remain_quotes() {
        let html = markdown_to_html("> [!NOTE]\n> Start the app and follow setup.\n");
        assert!(html.contains("<aside class=\"callout callout-note\" role=\"note\">"));
        assert!(html.contains("<p class=\"callout-title\">Note</p>"));
        assert!(html.contains("<p>Start the app and follow setup.</p>"));
        let warning = markdown_to_html("> [!WARNING] Check the radio policy.\n");
        assert!(warning.contains("callout-warning"));
        assert!(warning.contains("Check the radio policy."));
        let quote = markdown_to_html("> Plain quote stays a blockquote.\n");
        assert!(quote.contains("<blockquote><p>Plain quote stays a blockquote.</p></blockquote>"));
    }

    #[test]
    fn rewrite_doc_link_preserves_anchors_when_mapping_markdown_to_html() {
        let current = DocPageSpec {
            slug: "quickstart",
            title_key: "page-quickstart",
            runbook: false,
        };
        assert_eq!(
            rewrite_doc_link("install.md#packages", &current).as_deref(),
            Some("install.html#packages")
        );
        assert_eq!(
            rewrite_doc_link("install.md", &current).as_deref(),
            Some("install.html")
        );
        let runbook = DocPageSpec {
            slug: "runbooks/relay-operation",
            title_key: "page-runbook-relay-operation",
            runbook: true,
        };
        assert_eq!(
            rewrite_doc_link("../cli-reference.md#netctl", &runbook).as_deref(),
            Some("../cli-reference.html#netctl")
        );
    }

    #[test]
    fn markdown_images_render_as_figures_and_rewrite_assets() {
        let html = markdown_to_html(
            "![Overview](assets/screenshots/overview.png \"Control plane overview\")\n",
        );
        assert!(html.contains("<figure class=\"doc-figure\">"));
        assert!(html.contains("src=\"assets/screenshots/overview.png\""));
        assert!(html.contains("alt=\"Overview\""));
        assert!(html.contains("<figcaption>Control plane overview</figcaption>"));
        let rewritten = super::rewrite_site_assets(&html, "../");
        assert!(rewritten.contains("src=\"../assets/screenshots/overview.png\""));
    }

    #[test]
    fn schema_constraints_preserve_signed_bounds() {
        let root = serde_json::json!({
            "properties": {
                "tx_power_dbm": {
                    "type": ["integer", "null"],
                    "minimum": -20,
                    "maximum": 30
                },
                "negative_minimum": {
                    "type": ["integer", "null"],
                    "minimum": -5
                }
            }
        });
        let tx_power = &root["properties"]["tx_power_dbm"];
        assert_eq!(schema_constraints(tx_power, &root), "range -20-30");
        let negative_minimum = &root["properties"]["negative_minimum"];
        assert_eq!(schema_constraints(negative_minimum, &root), "minimum -5");
    }
}
