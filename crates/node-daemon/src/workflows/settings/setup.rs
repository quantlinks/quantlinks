// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Guided setup: user intent in, configuration out.

use std::path::Path;

use net_config::preset::{NetworkMode, preset_spec};
use net_config::settings::settings_patch_toml;
use net_config::{ConfigDocument, DnsMode, PresetName};
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use super::super::Ctx;
use super::super::util::*;
use super::bridge::Current;
use super::change::{Draft, expand, parse_preset, store_dir};
use crate::role::{NodeRole, Surface};

pub(crate) const PROFILE_NAME: &str = "Guided setup";
pub(crate) const PROFILE_DESCRIPTION: &str = "Created by the guided first-run wizard";

/// Distinguishes an absent field from an explicit null.
fn present<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(d).map(Some)
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct SetupIntent {
    #[serde(deserialize_with = "present")]
    display_name: Option<Option<String>>,
    network_mode: Option<String>,
    preset: Option<String>,
    relay: Option<bool>,
    discovery: Option<bool>,
    #[serde(deserialize_with = "present")]
    storage_location: Option<Option<String>>,
    vpn: VpnIntent,
    pub(crate) save_profile: Option<bool>,
    pub(crate) expected_generation: Option<u64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct VpnIntent {
    enabled: Option<bool>,
    routing_mode: Option<String>,
    #[serde(deserialize_with = "present")]
    exit_node: Option<Option<String>>,
    dns_mode: Option<DnsMode>,
    kill_switch: Option<bool>,
}

fn clean(value: Option<String>) -> Option<String> {
    value
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

fn choose_preset(current: &Current, intent: &SetupIntent) -> WfResult<PresetName> {
    let active = current.config.node.preset;
    let mode = intent
        .network_mode
        .as_deref()
        .map(|key| {
            NetworkMode::from_key(key).ok_or_else(|| invalid(format!("unknown network mode {key}")))
        })
        .transpose()?;
    if let Some(key) = &intent.preset {
        let preset = parse_preset(key)?;
        if let Some(mode) = mode
            && preset_spec(preset).network_mode != mode
        {
            return Err(invalid(format!(
                "preset {key} does not belong to network mode {}",
                mode.key()
            )));
        }
        return Ok(preset);
    }
    Ok(match mode {
        Some(mode) if preset_spec(active).network_mode != mode => mode.default_preset(),
        _ => active,
    })
}

/// Applies user intent on top of the current configuration.
pub(crate) fn compose(
    ctx: &Ctx,
    current: &Current,
    intent: &SetupIntent,
    first_run: bool,
) -> WfResult<Draft> {
    let mut draft = Draft {
        document: current.config.clone(),
        warnings: Vec::new(),
    };
    let preset = choose_preset(current, intent)?;
    if first_run || preset != current.config.node.preset {
        expand(current, &mut draft, preset);
    }
    let spec = preset_spec(preset);
    let document = &mut draft.document;
    if let Some(name) = &intent.display_name {
        let name = clean(name.clone());
        let echoed =
            document.node.display_name.is_none() && name.as_deref() == Some(current.role.key());
        if !echoed {
            document.node.display_name = name;
        }
    }
    if let Some(relay) = intent.relay {
        if !relay && spec.requires_garlic {
            return Err(invalid(format!("preset {} requires relay", preset.key())));
        }
        document.routing.allow_relay = relay;
        document.routing.allow_garlic &= relay;
    }
    if let Some(discovery) = intent.discovery {
        document.network.enable_dht = discovery;
    }
    if let Some(location) = &intent.storage_location {
        let location = clean(location.clone());
        // Echoing the effective path back is not a change.
        let same = match (&location, store_dir(ctx, document)) {
            (Some(given), Some(effective)) => Path::new(given) == effective,
            _ => false,
        };
        if !same {
            document.store_forward.location = location;
        }
    }
    let vpn = &mut document.vpn;
    let wanted = &intent.vpn;
    if let Some(enabled) = wanted.enabled {
        if enabled && !vpn.enabled && vpn.dns_mode == DnsMode::Disabled {
            vpn.dns_mode = DnsMode::Remote;
        }
        vpn.enabled = enabled;
    }
    if let Some(mode) = wanted.dns_mode {
        let seeded = !vpn.enabled && vpn.dns_mode == DnsMode::Disabled && mode == DnsMode::Remote;
        if !seeded {
            vpn.dns_mode = mode;
        }
    }
    if let Some(mode) = &wanted.routing_mode {
        vpn.split_tunnel = match mode.as_str() {
            "split" => true,
            "full" => false,
            other => return Err(invalid(format!("unknown routing mode {other}"))),
        };
    }
    if let Some(exit) = &wanted.exit_node {
        vpn.exit_node = clean(exit.clone()).unwrap_or_default().to_ascii_lowercase();
    }
    if let Some(kill) = wanted.kill_switch {
        vpn.kill_switch = kill;
    }
    Ok(draft)
}

/// The intent that describes `document`, for seeding a setup form.
pub(crate) fn describe(ctx: &Ctx, role: NodeRole, document: &ConfigDocument) -> Value {
    let preset = document.node.preset;
    let exit = &document.vpn.exit_node;
    // Seed a usable tunnel DNS choice for a VPN that is still off.
    let dns = if !document.vpn.enabled && document.vpn.dns_mode == DnsMode::Disabled {
        DnsMode::Remote
    } else {
        document.vpn.dns_mode
    };
    json!({
        "display_name": document.node.display_name.clone().unwrap_or_else(|| role.key().to_owned()),
        "network_mode": preset_spec(preset).network_mode.key(),
        "preset": preset.key(),
        "relay": document.routing.allow_relay,
        "discovery": document.network.enable_dht,
        "storage_location": store_dir(ctx, document).map(|dir| dir.display().to_string()),
        "vpn": {
            "enabled": document.vpn.enabled,
            "routing_mode": if document.vpn.split_tunnel { "split" } else { "full" },
            "exit_node": if exit.is_empty() { Value::Null } else { json!(exit) },
            "dns_mode": dns,
            "kill_switch": document.vpn.kill_switch,
        },
    })
}

/// Renders the settings setup governs as a reusable profile.
pub(crate) fn profile_toml(document: &ConfigDocument) -> WfResult<String> {
    let keys: Vec<String> = [
        "node.preset",
        "network.enable_dht",
        "network.allowed_routing_profiles",
        "routing.default_profile",
        "routing.allow_relay",
        "routing.allow_garlic",
        "vpn.enabled",
        "vpn.split_tunnel",
        "vpn.dns_mode",
        "vpn.kill_switch",
        "vpn.exit_node",
    ]
    .iter()
    .map(|key| (*key).to_owned())
    .collect();
    Ok(settings_patch_toml(document, &keys)?)
}

/// Whether a node seen for the first time was configured before.
pub(crate) fn already_configured(ctx: &Ctx, current: &Current) -> bool {
    if current.role != NodeRole::Desktop || current.generation > 0 {
        return true;
    }
    let mut pristine = ConfigDocument::defaults();
    pristine.node.role = current.role.to_config_role();
    current.config != pristine || !locked(&ctx.daemon.profiles).profiles().is_empty()
}

pub(crate) fn exit_nodes(ctx: &Ctx) -> Vec<Value> {
    let contacts = locked(&ctx.daemon.contacts);
    contacts
        .contacts()
        .iter()
        .filter_map(|contact| {
            let id = contact.identity()?;
            (!contact.blocked && !contacts.is_blocked(&id)).then(|| {
                let name = if contact.petname.is_empty() {
                    &contact.peer
                } else {
                    &contact.petname
                };
                json!({ "endpoint": id, "name": name })
            })
        })
        .collect()
}

pub(crate) fn vpn_available(ctx: &Ctx, document: &ConfigDocument) -> bool {
    ctx.supports(Surface::TunVpn) && preset_spec(document.node.preset).vpn_supported
}
