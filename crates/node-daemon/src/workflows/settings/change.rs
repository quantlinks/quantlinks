// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Composition and checking of settings changes.

use std::net::SocketAddr;
use std::path::PathBuf;

use net_config::preset::{
    PresetViolation, check_preset_transition, expand_preset, preset_from_key, preset_spec,
    repair_preset,
};
use net_config::settings::{SettingsMap, changed_settings, edit_settings, settings_map};
use net_config::{ConfigDocument, ConfigPatch, DnsMode, PresetName};
use serde::Serialize;
use serde_json::Value;

use super::super::Ctx;
use super::super::util::*;
use super::bridge::{Current, preflight};
use crate::role::Surface;

pub(crate) const MAX_BATCH: usize = 128;
pub(crate) const MAX_LIST_ITEMS: usize = 256;
/// The address the transport binds when `messaging.udp_bind` is unset.
pub(crate) const DEFAULT_UDP_BIND: &str = "0.0.0.0:0";

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Warning {
    pub(crate) code: &'static str,
    pub(crate) key: String,
    pub(crate) message: String,
}

impl Warning {
    pub(crate) fn new(code: &'static str, key: &str, message: impl Into<String>) -> Self {
        Self {
            code,
            key: key.to_owned(),
            message: message.into(),
        }
    }
}

impl From<PresetViolation> for Warning {
    fn from(v: PresetViolation) -> Self {
        Self::new(v.code, v.key, v.message)
    }
}

/// A candidate configuration and what composing it adjusted.
pub(crate) struct Draft {
    pub(crate) document: ConfigDocument,
    pub(crate) warnings: Vec<Warning>,
}

pub(crate) fn needs_restart(key: &str) -> bool {
    key.starts_with("radio.")
        || key.starts_with("messaging.")
        || key.starts_with("dns.")
        || key.starts_with("telemetry.ingest_")
}

pub(crate) fn read_only(key: &str) -> bool {
    matches!(key, "version" | "node.role")
}

pub(crate) fn gate_for(key: &str) -> Option<&'static str> {
    match key {
        "vpn.enabled" => Some("vpn"),
        "media.ptt_enabled" | "media.video_enabled" => Some("media"),
        _ => None,
    }
}

pub(crate) fn parse_preset(key: &str) -> WfResult<PresetName> {
    preset_from_key(key).ok_or_else(|| invalid(format!("unknown preset {key}")))
}

pub(crate) fn constrained(preset: PresetName) -> bool {
    !preset_spec(preset).dht_supported
}

pub(crate) fn store_dir(ctx: &Ctx, document: &ConfigDocument) -> Option<PathBuf> {
    if !ctx.supports(Surface::ParcelE0) {
        return None;
    }
    let root = ctx.daemon.state_dir.as_ref();
    match &document.store_forward.location {
        Some(location) => {
            let path = PathBuf::from(location);
            if path.is_absolute() {
                Some(path)
            } else {
                root.map(|root| root.join(path))
            }
        }
        None => root.map(|root| root.join("workloads").join("dtn")),
    }
}

/// Expands a preset, dropping optional defaults that role or policy forbid.
pub(crate) fn expand(current: &Current, draft: &mut Draft, preset: PresetName) {
    let document = &mut draft.document;
    let adjusted = expand_preset(document, preset);
    draft.warnings.extend(
        adjusted
            .into_iter()
            .map(|v| Warning::new(v.code, v.key, format!("adjusted: {}", v.message))),
    );
    if document.routing.allow_relay && !preset_spec(preset).requires_garlic {
        let mut probe = current.config.clone();
        probe.routing.allow_relay = true;
        if current.accepts(&probe).is_err() {
            document.routing.allow_relay = false;
        }
    }
    if document.network.enable_dht {
        let mut probe = current.config.clone();
        probe.network.enable_dht = true;
        if current.accepts(&probe).is_err() {
            document.network.enable_dht = false;
        }
    }
}

fn normalize(key: &str, value: &Value) -> WfResult<Value> {
    if read_only(key) {
        return Err(denied(format!("{key} cannot be changed")));
    }
    if let Value::Array(items) = value
        && items.len() > MAX_LIST_ITEMS
    {
        return Err(invalid(format!(
            "{key} has more than {MAX_LIST_ITEMS} entries"
        )));
    }
    Ok(match (key, value) {
        ("vpn.exit_node", Value::String(text)) => Value::String(text.trim().to_ascii_lowercase()),
        ("vpn.routes", Value::Array(items)) => Value::Array(
            items
                .iter()
                .map(|item| match item {
                    Value::String(text) => Value::String(text.trim().to_owned()),
                    other => other.clone(),
                })
                .collect(),
        ),
        ("node.display_name" | "store_forward.location", Value::String(text)) => {
            Value::String(text.trim().to_owned())
        }
        _ => value.clone(),
    })
}

/// Builds the candidate for a set of typed edits.
pub(crate) fn compose(current: &Current, edits: &SettingsMap) -> WfResult<Draft> {
    if edits.is_empty() {
        return Err(invalid("no settings given"));
    }
    if edits.len() > MAX_BATCH {
        return Err(invalid("too many settings in one change"));
    }
    let mut edits = edits
        .iter()
        .map(|(key, value)| Ok((key.clone(), normalize(key, value)?)))
        .collect::<WfResult<SettingsMap>>()?;
    let mut draft = Draft {
        document: current.config.clone(),
        warnings: Vec::new(),
    };
    if let Some(value) = edits.remove("node.preset") {
        let preset = if value.is_null() {
            ConfigDocument::defaults().node.preset
        } else {
            parse_preset(
                value
                    .as_str()
                    .ok_or_else(|| invalid("node.preset must be a string"))?,
            )?
        };
        // Reselecting the active preset repairs it but keeps choices.
        if preset != current.config.node.preset
            || !net_config::preset::preset_violations(&current.config).is_empty()
        {
            expand(current, &mut draft, preset);
        }
    }
    let mut document = edit_settings(&draft.document, &edits)?;
    let has = |key: &str| edits.contains_key(key);
    if has("routing.allow_garlic") && document.routing.allow_garlic && !has("routing.allow_relay") {
        document.routing.allow_relay = true;
    }
    if has("routing.allow_relay") && !document.routing.allow_relay && !has("routing.allow_garlic") {
        document.routing.allow_garlic = false;
    }
    if has("routing.default_profile")
        && !has("network.allowed_routing_profiles")
        && !document
            .network
            .allowed_routing_profiles
            .contains(&document.routing.default_profile)
    {
        let profile = document.routing.default_profile;
        document.network.allowed_routing_profiles.push(profile);
    }
    draft.document = document;
    Ok(draft)
}

/// Builds the candidate for a TOML patch or saved profile.
pub(crate) fn compose_patch(
    current: &Current,
    patch: &ConfigPatch,
    profile: bool,
) -> WfResult<Draft> {
    let mut patched = current.config.clone();
    let touched = patch.apply_to(&mut patched)?;
    if let Some(key) = touched.iter().find(|key| *key == "node.role") {
        return Err(denied(format!("{key} cannot be changed")));
    }
    let has = |key: &str| touched.iter().any(|t| t == key);
    let mut draft = Draft {
        document: current.config.clone(),
        warnings: Vec::new(),
    };
    let preset = patched.node.preset;
    if has("node.preset") && preset != current.config.node.preset {
        expand(current, &mut draft, preset);
    }
    patch.apply_to(&mut draft.document)?;
    if profile && has("node.preset") {
        // Profiles saved by older clients carry broader routing lists.
        let adjusted = repair_preset(&mut draft.document);
        draft.warnings.extend(
            adjusted
                .into_iter()
                .map(|v| Warning::new(v.code, v.key, format!("adjusted: {}", v.message))),
        );
    }
    Ok(draft)
}

fn held_sockets(ctx: &Ctx) -> Vec<SocketAddr> {
    let mut held = Vec::new();
    if let Some(transport) = locked(&ctx.daemon.transport).as_ref()
        && let Some(address) = transport.status().udp_bound.and_then(|a| a.parse().ok())
    {
        held.push(address);
    }
    if let Some(stub) = locked(&ctx.daemon.dns_stub).as_ref()
        && let Ok(address) = stub.status().listen.parse()
    {
        held.push(address);
    }
    held
}

/// Runs every check that applies to a typed change and adds warnings.
pub(crate) fn check(
    ctx: &Ctx,
    current: &Current,
    running: &ConfigDocument,
    draft: &mut Draft,
) -> WfResult<Vec<String>> {
    let before = &current.config;
    let after = &draft.document;
    after.validate()?;
    check_preset_transition(before, after)?;
    let changed = changed_settings(before, after)?;
    let has = |key: &str| changed.iter().any(|k| k == key);
    if !after.vpn.exit_node.is_empty()
        && (has("vpn.exit_node") || (has("vpn.enabled") && after.vpn.enabled))
        && ctx.is_blocked(&after.vpn.exit_node)
    {
        return Err(denied("vpn.exit_node is a blocked identity"));
    }
    if has("telemetry.public_submit_url")
        && let Some(url) = &after.telemetry.public_submit_url
    {
        net_telemetry_collector::CollectorEndpoint::parse(url)
            .map_err(|error| invalid(format!("telemetry.public_submit_url: {error}")))?;
    }
    if changed.iter().any(|key| needs_restart(key)) {
        if ctx.daemon.state_dir.is_none() {
            return Err(unavailable(
                "settings that need a restart cannot be saved without a state directory",
            ));
        }
        preflight(
            current.role,
            &current.policy,
            ctx.daemon.state_dir.as_deref(),
            running,
            after,
            &held_sockets(ctx),
        )?;
    }
    let warnings = &mut draft.warnings;
    if after.vpn.enabled
        && after.vpn.dns_mode == DnsMode::Disabled
        && (has("vpn.enabled") || has("vpn.dns_mode"))
    {
        warnings.push(Warning::new(
            "vpn_without_dns",
            "vpn.dns_mode",
            "VPN is on with tunnel DNS disabled; DNS queries may bypass the tunnel",
        ));
    }
    if after.vpn.kill_switch && !after.vpn.enabled && has("vpn.kill_switch") {
        warnings.push(Warning::new(
            "kill_switch_inactive",
            "vpn.kill_switch",
            "the kill switch takes effect only while VPN is on",
        ));
    }
    let values = settings_map(after)?;
    for key in &changed {
        if let Some(capability) = gate_for(key)
            && values.get(key) == Some(&Value::Bool(true))
        {
            let gate = ctx.gate(capability);
            if !gate.open {
                warnings.push(Warning::new("gate_closed", key, gate.reason));
            }
        }
    }
    if has("node.preset")
        && ctx.supports(Surface::Broadband)
        && constrained(after.node.preset) == ctx.daemon.transport_lan_discovery
    {
        warnings.push(Warning::new(
            "lan_discovery_after_restart",
            "node.preset",
            "LAN discovery follows this preset after the next restart",
        ));
    }
    Ok(changed)
}
