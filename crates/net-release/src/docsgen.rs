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
use crate::release::{parse_channel, parse_stateful_scheme};

/// Docs-site launch locales plus pseudo-locale.
pub const DOCS_SITE_LOCALES: [&str; 6] = ["en", "fr", "zh-CN", "ar", "es", "pseudo"];

/// Strings every docs-site locale catalog must provide.
pub const REQUIRED_SITE_STRINGS: [&str; 29] = [
    "site_title",
    "site_tagline",
    "skip_content",
    "nav_label",
    "language_label",
    "nav_runbooks",
    "page-home",
    "page-api-reference",
    "page-config-reference",
    "page-policy",
    "page-roles",
    "page-update-signing",
    "page-release-engineering",
    "page-threat-model",
    "page-runbook-relay-operation",
    "page-runbook-identity-rotation",
    "page-runbook-orphaned-route-recovery",
    "page-runbook-incident-response",
    "page-ui-guide",
    "page-quickstart",
    "page-install",
    "page-user-guide",
    "page-operator-guide",
    "page-cli-reference",
    "page-configuration-guide",
    "page-troubleshooting",
    "footer_version",
    "footer_human_translation",
    "footer_machine_translation",
];

/// Required operational runbooks.
pub const REQUIRED_RUNBOOKS: [(&str, &str); 4] = [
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
pub const DOC_PAGES: [DocPageSpec; 20] = [
    DocPageSpec {
        slug: "home",
        title_key: "page-home",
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
        out.push_str("| Field | Type | Description | Default |\n| --- | --- | --- | --- |\n");
        let mut keys: Vec<&String> = properties.keys().collect();
        keys.sort_unstable();
        for key in keys {
            if let Some(property) = properties.get(key) {
                out.push_str(&format!(
                    "| `{}` | {} | {} | {} |\n",
                    escape_markdown_cell(key),
                    escape_markdown_cell(&schema_type(property)),
                    escape_markdown_cell(
                        property
                            .get("description")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("")
                    ),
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
            if let Some(properties) = definition
                .get("properties")
                .and_then(serde_json::Value::as_object)
            {
                out.push_str(
                    "| Field | Type | Description | Default |\n| --- | --- | --- | --- |\n",
                );
                let mut fields: Vec<&String> = properties.keys().collect();
                fields.sort_unstable();
                for field in fields {
                    if let Some(property) = properties.get(field) {
                        out.push_str(&format!(
                            "| `{}` | {} | {} | {} |\n",
                            escape_markdown_cell(field),
                            escape_markdown_cell(&schema_type(property)),
                            escape_markdown_cell(
                                property
                                    .get("description")
                                    .and_then(serde_json::Value::as_str)
                                    .unwrap_or("")
                            ),
                            escape_markdown_cell(&schema_default(property)),
                        ));
                    }
                }
                out.push('\n');
            }
        }
    }
    out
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
                            "pseudo" => "pseudo",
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
        ("site-home", "docs/README.md"),
        ("roles", "docs/roles.md"),
        ("update-signing", "docs/update-signing.md"),
        ("release-engineering", "docs/release-engineering.md"),
        ("threat-model", "docs/threat-model.md"),
        ("quickstart", "docs/quickstart.md"),
        ("install", "docs/install.md"),
        ("user-guide", "docs/user-guide.md"),
        ("operator-guide", "docs/operator-guide.md"),
        ("cli-reference", "docs/cli-reference.md"),
        ("configuration-guide", "docs/configuration-guide.md"),
        ("troubleshooting", "docs/troubleshooting.md"),
    ] {
        let path = root.join(relative);
        if !path.is_file() {
            errors.push(format!("missing {key} document {relative}"));
        }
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
    let _nojekyll = files.insert(String::from(".nojekyll"), Vec::new());

    let mut locale_links = String::new();
    for locale_id in DOCS_SITE_LOCALES {
        if let Some(locale) = locales.get(locale_id) {
            locale_links.push_str(&format!(
                "<li><a href=\"{}/index.html\" lang=\"{}\">{}</a></li>\n",
                escape_html(locale_id),
                escape_html(locale_id),
                escape_html(&locale.language_name)
            ));
        }
    }
    let root_html = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>quantlinks documentation</title><link rel=\"stylesheet\" href=\"site.css\"></head>\n<body><main><h1>quantlinks documentation</h1><p>Choose a language:</p><ul>{locale_links}</ul></main></body>\n</html>\n"
    );
    let _root = files.insert(String::from("index.html"), root_html.into_bytes());

    for locale_id in DOCS_SITE_LOCALES {
        let Some(locale) = locales.get(locale_id) else {
            continue;
        };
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
    drop(pages.insert("home", read_doc(root, "docs/README.md")?));
    drop(pages.insert("api-reference", generated_api_reference()));
    drop(pages.insert("config-reference", generated_config_reference()?));
    drop(pages.insert("policy", read_doc(root, "docs/policy.md")?));
    drop(pages.insert("roles", read_doc(root, "docs/roles.md")?));
    drop(pages.insert("update-signing", read_doc(root, "docs/update-signing.md")?));
    drop(pages.insert(
        "release-engineering",
        read_doc(root, "docs/release-engineering.md")?,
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
    drop(pages.insert("ui-guide", String::from(net_ui::UI_GUIDE_MARKDOWN)));
    drop(pages.insert("quickstart", read_doc(root, "docs/quickstart.md")?));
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
    Ok(pages)
}

fn read_doc(root: &Path, relative: &str) -> Result<String, ReleaseError> {
    let path = root.join(relative);
    fs::read_to_string(&path).map_err(|error| {
        ReleaseError::Validation(format!("cannot read {}: {error}", path.display()))
    })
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
    let site_title = strings
        .get("site_title")
        .map_or("quantlinks documentation", String::as_str);
    let tagline = strings.get("site_tagline").map_or("", String::as_str);
    let nav_label = strings
        .get("nav_label")
        .map_or("Documentation", String::as_str);
    let skip = strings
        .get("skip_content")
        .map_or("Skip to content", String::as_str);
    let language_label = strings
        .get("language_label")
        .map_or("Language", String::as_str);

    let mut nav = String::new();
    let mut runbook_nav = String::new();
    for page in &DOC_PAGES {
        let label = strings
            .get(page.title_key)
            .map_or(page.slug, String::as_str);
        let href = if page.slug == "home" {
            format!("{root_prefix}{locale_id}/index.html")
        } else {
            format!("{root_prefix}{locale_id}/{}.html", page.slug)
        };
        let current_attr = if page.slug == current.slug {
            " aria-current=\"page\""
        } else {
            ""
        };
        let link = format!(
            "<li><a href=\"{}\"{}>{}</a></li>\n",
            escape_html(&href),
            current_attr,
            escape_html(label)
        );
        if page.runbook {
            runbook_nav.push_str(&link);
        } else {
            nav.push_str(&link);
        }
    }

    let mut languages = String::new();
    for locale_id in DOCS_SITE_LOCALES {
        let Some(entry) = locales.get(locale_id) else {
            continue;
        };
        let target = if current.slug == "home" {
            format!("{root_prefix}{locale_id}/index.html")
        } else {
            format!("{root_prefix}{locale_id}/{}.html", current.slug)
        };
        let current_attr = if locale_id == locale.locale {
            " aria-current=\"true\""
        } else {
            ""
        };
        languages.push_str(&format!(
            "<li><a href=\"{}\" lang=\"{}\"{}>{}</a></li>",
            escape_html(&target),
            escape_html(locale_id),
            current_attr,
            escape_html(&entry.language_name)
        ));
    }

    let translation_notice = if locale.machine_generated {
        strings.get("footer_machine_translation").map_or(
            "Machine-generated translation; pending human review.",
            String::as_str,
        )
    } else {
        strings
            .get("footer_human_translation")
            .map_or("Reviewed translation.", String::as_str)
    };
    let footer_version = strings
        .get("footer_version")
        .map_or("Version {version}", String::as_str)
        .replace("{version}", version);
    let body = rewrite_site_links(&markdown_to_html(markdown), current);
    format!(
        "<!doctype html>\n<html lang=\"{lang}\" dir=\"{dir}\" data-machine-translation=\"{machine}\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{page_title} — {site_title}</title>\n<link rel=\"stylesheet\" href=\"{prefix}site.css\">\n</head>\n<body>\n<a class=\"skip\" href=\"#content\">{skip}</a>\n<header><p class=\"tagline\">{tagline}</p><nav aria-label=\"{nav_label}\"><ul>{nav}<li class=\"group\">{runbook_group}<ul>{runbook_nav}</ul></li></ul></nav><nav class=\"languages\" aria-label=\"{language_label}\"><ul>{languages}</ul></nav></header>\n<main id=\"content\">\n{body}\n</main>\n<footer><p>{footer_version}</p><p>{translation_notice}</p></footer>\n</body>\n</html>\n",
        lang = escape_html(locale_id),
        dir = escape_html(&locale.direction),
        machine = locale.machine_generated,
        page_title = escape_html(title),
        site_title = escape_html(site_title),
        prefix = root_prefix,
        skip = escape_html(skip),
        tagline = escape_html(tagline),
        nav_label = escape_html(nav_label),
        nav = nav,
        runbook_group = escape_html(
            strings
                .get("nav_runbooks")
                .map_or("Runbooks", String::as_str)
        ),
        runbook_nav = runbook_nav,
        language_label = escape_html(language_label),
        languages = languages,
        body = body,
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
    "body{margin:0;font-family:system-ui,sans-serif;line-height:1.55;color:#172033;background:#f5f7fb}header,footer{background:#fff;border-block-end:1px solid #cbd5e4;padding:1rem 1.5rem}footer{border-block-start:1px solid #cbd5e4;border-block-end:0;margin-block-start:2rem;color:#4a5870}main{max-width:68rem;margin:1.5rem auto;padding:0 1.25rem}nav ul{display:flex;flex-wrap:wrap;gap:.35rem 1rem;list-style:none;margin:.5rem 0;padding:0}nav a{color:#0d5bd7}nav a[aria-current]{font-weight:700;color:#172033}.tagline{font-weight:700;font-size:1.2rem}table{border-collapse:collapse;width:100%;font-size:.92rem}th,td{border:1px solid #cbd5e4;padding:.4rem .55rem;text-align:start;vertical-align:top}th{background:#eef2f8}code{background:#eef2f8;padding:.05rem .25rem;border-radius:4px}pre{overflow:auto;background:#172033;color:#f5f7fb;padding:.85rem;border-radius:8px}pre code{background:none;padding:0}img{max-width:100%}.skip{position:absolute;inset-block-start:-4rem}.skip:focus{inset-block-start:.5rem;background:#fff;padding:.4rem}html[dir=rtl] body{text-align:start}"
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

/// Maps a local `.md` link to the corresponding generated site page if known.
fn rewrite_doc_link(value: &str, current: &DocPageSpec) -> Option<String> {
    if value.starts_with("http://")
        || value.starts_with("https://")
        || value.starts_with("mailto:")
        || value.starts_with('#')
        || !value.ends_with(".md")
    {
        return None;
    }
    let without_suffix = value.trim_end_matches(".md");
    let normalized = without_suffix.trim_start_matches("./");
    let basename = normalized.rsplit('/').next().unwrap_or(normalized);
    let target = if let Some(runbook) = DOC_PAGES
        .iter()
        .find(|page| page.slug == format!("runbooks/{basename}"))
    {
        runbook
    } else if let Some(page) = DOC_PAGES.iter().find(|page| page.slug == basename) {
        page
    } else if normalized.starts_with("docs/")
        && let Some(page) = DOC_PAGES.iter().find(|page| page.slug == basename)
    {
        page
    } else {
        return None;
    };
    let target_file = if target.slug == "home" {
        String::from("index.html")
    } else {
        format!("{}.html", target.slug)
    };
    if current.slug == target.slug {
        return Some(target_file);
    }
    let depth = current.slug.matches('/').count();
    if depth == 0 {
        Some(target_file)
    } else {
        Some(format!("{}{target_file}", "../".repeat(depth)))
    }
}

/// Renders a practical safe subset of Markdown into HTML.
#[must_use]
pub fn markdown_to_html(markdown: &str) -> String {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut out = String::new();
    let mut index = 0_usize;
    while let Some(line) = lines.get(index) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            index = index.saturating_add(1);
            continue;
        }
        if let Some(fence) = trimmed.strip_prefix("```") {
            let language = fence.trim();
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
            if language.is_empty() {
                out.push_str("<pre><code>");
            } else {
                out.push_str(&format!(
                    "<pre><code class=\"language-{}\">",
                    escape_html(language)
                ));
            }
            out.push_str(&escape_html(&code));
            out.push_str("</code></pre>\n");
            continue;
        }
        if trimmed.starts_with('#') {
            let level = trimmed
                .chars()
                .take_while(|ch| *ch == '#')
                .count()
                .clamp(1, 6);
            let text = trimmed.trim_start_matches('#').trim();
            out.push_str(&format!("<h{level}>{}</h{level}>\n", inline_markdown(text)));
            index = index.saturating_add(1);
            continue;
        }
        if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
            out.push_str("<ul>\n");
            let mut cursor = index;
            while let Some(item_line) = lines.get(cursor) {
                let item_trimmed = item_line.trim();
                if let Some(item) = item_trimmed
                    .strip_prefix("- ")
                    .or_else(|| item_trimmed.strip_prefix("* "))
                {
                    out.push_str(&format!("<li>{}</li>\n", inline_markdown(item)));
                    cursor = cursor.saturating_add(1);
                } else {
                    break;
                }
            }
            out.push_str("</ul>\n");
            index = cursor;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("> ") {
            out.push_str(&format!(
                "<blockquote><p>{}</p></blockquote>\n",
                inline_markdown(rest)
            ));
            index = index.saturating_add(1);
            continue;
        }
        if trimmed.starts_with('|')
            && lines
                .get(index.saturating_add(1))
                .is_some_and(|next| next.contains("---"))
        {
            let headers = split_table_row(trimmed);
            out.push_str("<table><thead><tr>");
            for header in headers {
                out.push_str(&format!("<th>{}</th>", inline_markdown(&header)));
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
            out.push_str("</tbody></table>\n");
            index = cursor;
            continue;
        }
        let mut paragraph = String::from(*line);
        index = index.saturating_add(1);
        while let Some(next) = lines.get(index) {
            let next_trimmed = next.trim();
            if next_trimmed.is_empty()
                || next_trimmed.starts_with('#')
                || next_trimmed.starts_with("```")
                || next_trimmed.starts_with("- ")
                || next_trimmed.starts_with("* ")
                || next_trimmed.starts_with('|')
            {
                break;
            }
            paragraph.push(' ');
            paragraph.push_str(next_trimmed);
            index = index.saturating_add(1);
        }
        out.push_str(&format!("<p>{}</p>\n", inline_markdown(&paragraph)));
    }
    out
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
                    out.push_str(&escape_html(&strong));
                    out.push_str("</strong>");
                    index = end.saturating_add(2);
                } else {
                    out.push_str("*");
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

/// Parses a trust root JSON file into a
/// [`TrustRootDocument`](crate::release::TrustRootDocument).
///
/// # Errors
///
/// Returns serialization errors.
pub fn parse_trust_root_document(
    text: &str,
) -> Result<crate::release::TrustRootDocument, ReleaseError> {
    serde_json::from_str(text).map_err(|error| ReleaseError::Serialization(error.to_string()))
}

/// Parses CLI channel/scheme helper values for docs or release commands.
///
/// # Errors
///
/// Returns usage errors for unsupported values.
pub fn parse_release_options(
    channel: &str,
    scheme: &str,
) -> Result<(net_update::UpdateChannel, net_update::StatefulScheme), ReleaseError> {
    Ok((parse_channel(channel)?, parse_stateful_scheme(scheme)?))
}
