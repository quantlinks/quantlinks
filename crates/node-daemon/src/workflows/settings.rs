// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Typed settings, presets, guided setup, and saved profiles.

#[path = "settings/bridge.rs"]
mod bridge;
#[path = "settings/change.rs"]
mod change;
#[path = "settings/setup.rs"]
mod setup;

use std::sync::{Arc, Mutex};

use net_config::preset::{ALL_PRESETS, NetworkMode, preset_spec, preset_violations};
use net_config::settings::{
    SettingSpec, SettingsMap, edit_settings, parse_profile_patch, setting_specs, settings_map,
    settings_patch_toml,
};
use net_config::{ConfigDocument, ConfigPatch, MAX_CONFIG_BYTES};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use self::bridge::{BootFailure, Current, Guard};
pub(crate) use self::bridge::{check_transition, deferring, desired_document};
use self::change::{Draft, Warning, needs_restart};
use super::util::*;
use super::{Ctx, Feature, Reply, unknown};
use crate::error::DaemonError;
use crate::workspace::{
    MAX_PROFILE_DESCRIPTION_BYTES, MAX_PROFILE_NAME_BYTES, MAX_PROFILE_TOML_BYTES,
    MAX_WORKSPACE_PROFILES,
};

const STORE: &str = "settings";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
struct Onboarding {
    completed: bool,
    /// `setup`, `existing`, or empty while incomplete.
    source: String,
    completed_at_ms: u64,
    generation: u64,
    dismissed: bool,
}

/// Written before a setup apply so a crash in between still completes.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct SetupIntentRecord {
    generation: u64,
    digest: String,
    at_ms: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Stored {
    onboarding: Option<Onboarding>,
    pending_setup: Option<SetupIntentRecord>,
}

struct Settings {
    /// Serializes read-modify-apply sequences.
    writer: Mutex<()>,
    state: Mutex<Stored>,
    running: Mutex<Running>,
    specs: Vec<SettingSpec>,
}

/// What the running services use for restart-required settings.
struct Running {
    document: ConfigDocument,
    values: SettingsMap,
    /// Values this feature deferred to the next start.
    deferred: SettingsMap,
}

impl Running {
    /// Adopts radio changes that integration access applied live.
    fn sync(&mut self, config: &ConfigDocument) -> WfResult<()> {
        let mut live = SettingsMap::new();
        for (key, value) in settings_map(config)? {
            if key.starts_with("radio.")
                && self.values.get(&key) != Some(&value)
                && self.deferred.get(&key) != Some(&value)
            {
                live.insert(key, value);
            }
        }
        if !live.is_empty() {
            self.document = edit_settings(&self.document, &live)?;
            for key in live.keys() {
                self.deferred.remove(key);
            }
            self.values.extend(live);
        }
        Ok(())
    }
}

fn fingerprint(document: &ConfigDocument) -> WfResult<String> {
    let bytes = serde_json::to_vec(document).map_err(|_| storage("cannot encode config"))?;
    digest_hex(&bytes)
}

pub(crate) fn open(ctx: &Ctx) -> WfResult<Vec<Arc<dyn Feature>>> {
    let current = ctx.daemon.settings_current()?;
    let mut stored: Stored = ctx.load(STORE).unwrap_or_else(|error| {
        ctx.log("warn", &format!("settings state ignored: {error}"));
        Stored::default()
    });
    if let Some(record) = stored.pending_setup.take() {
        if current.generation >= record.generation && fingerprint(&current.config)? == record.digest
        {
            stored.onboarding = Some(completed(record.at_ms, record.generation));
        }
        drop(ctx.save(STORE, &stored));
    }
    if stored.onboarding.is_none() {
        stored.onboarding = Some(if setup::already_configured(ctx, &current) {
            Onboarding {
                completed: true,
                source: "existing".into(),
                completed_at_ms: 0,
                generation: current.generation,
                dismissed: false,
            }
        } else {
            Onboarding::default()
        });
    }
    let mut running = current.config;
    running.messaging = ctx.daemon.transport_config.clone();
    running.dns = ctx.daemon.dns_config.clone();
    if let Some(failure) = bridge::load_guard(ctx.daemon.state_dir.as_deref()).failure {
        ctx.log(
            "warn",
            &format!("deferred settings were undone: {}", failure.reason),
        );
    }
    Ok(vec![Arc::new(Settings {
        writer: Mutex::new(()),
        state: Mutex::new(stored),
        running: Mutex::new(Running {
            values: settings_map(&running)?,
            document: running,
            deferred: SettingsMap::new(),
        }),
        specs: setting_specs()?,
    })])
}

fn completed(at_ms: u64, generation: u64) -> Onboarding {
    Onboarding {
        completed: true,
        source: "setup".into(),
        completed_at_ms: at_ms,
        generation,
        dismissed: false,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetArgs {
    key: String,
    value: Value,
    #[serde(default)]
    expected_generation: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BatchArgs {
    changes: SettingsMap,
    #[serde(default)]
    expected_generation: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PresetArgs {
    preset: String,
    #[serde(default)]
    expected_generation: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TomlArgs {
    toml: String,
    #[serde(default)]
    expected_generation: Option<u64>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct PreviewArgs {
    changes: Option<SettingsMap>,
    preset: Option<String>,
    toml: Option<String>,
    profile: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NameArgs {
    name: String,
    #[serde(default)]
    expected_generation: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SaveArgs {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    toml: Option<String>,
}

fn current_at(ctx: &Ctx, expected: Option<u64>) -> WfResult<Current> {
    let current = ctx.daemon.settings_current()?;
    match expected {
        Some(expected) if expected != current.generation => Err(DaemonError::GenerationMismatch {
            expected,
            actual: current.generation,
        }),
        _ => Ok(current),
    }
}

fn limits() -> Value {
    json!({
        "max_batch": change::MAX_BATCH,
        "max_list_items": change::MAX_LIST_ITEMS,
        "max_toml_bytes": MAX_CONFIG_BYTES,
        "max_profiles": MAX_WORKSPACE_PROFILES,
        "max_profile_name_bytes": MAX_PROFILE_NAME_BYTES,
        "max_profile_description_bytes": MAX_PROFILE_DESCRIPTION_BYTES,
        "max_profile_toml_bytes": MAX_PROFILE_TOML_BYTES,
        "max_display_name_bytes": 64,
        "max_storage_location_bytes": 4096,
        "max_route_bytes": 64,
    })
}

fn apply_mode(key: &str) -> &'static str {
    if needs_restart(key) {
        "restart"
    } else {
        "live"
    }
}

fn preset_draft(current: &Current, key: &str) -> WfResult<Draft> {
    let mut draft = Draft {
        document: current.config.clone(),
        warnings: Vec::new(),
    };
    change::expand(current, &mut draft, change::parse_preset(key)?);
    Ok(draft)
}

fn toml_draft(current: &Current, text: &str) -> WfResult<Draft> {
    if text.len() > MAX_CONFIG_BYTES {
        return Err(invalid("configuration exceeds size limit"));
    }
    change::compose_patch(current, &ConfigPatch::from_toml(text)?, false)
}

fn profile_draft(ctx: &Ctx, current: &Current, name: &str) -> WfResult<Draft> {
    let name = crate::workspace::validate_profile_name(name)?;
    let text = ctx
        .daemon
        .profiles_snapshot()?
        .into_iter()
        .find(|p| p.name == name)
        .ok_or_else(|| missing("no such profile"))?
        .toml;
    change::compose_patch(current, &parse_profile_patch(&text)?, true)
}

fn presets(current: &Current) -> Vec<Value> {
    ALL_PRESETS
        .into_iter()
        .map(|preset| {
            let spec = preset_spec(preset);
            let mut draft = Draft {
                document: current.config.clone(),
                warnings: Vec::new(),
            };
            change::expand(current, &mut draft, preset);
            let verdict = current.accepts(&draft.document);
            let doc = &draft.document;
            json!({
                "id": preset.key(),
                "label_key": spec.label_key,
                "protects": spec.protects,
                "exposes": spec.exposes,
                "envelope": spec.envelope,
                "network_mode": spec.network_mode.key(),
                "active": preset == current.config.node.preset,
                "available": verdict.is_ok(),
                "unavailable_reason": verdict.err().map(|e| e.to_string()),
                "default_profile": spec.profile.key(),
                "allowed_profiles": doc.network.allowed_routing_profiles,
                "allow_relay": doc.routing.allow_relay,
                "allow_garlic": doc.routing.allow_garlic,
                "enable_dht": doc.network.enable_dht,
                "relay_required": spec.requires_garlic,
                "supports": {
                    "discovery": spec.dht_supported,
                    "vpn": spec.vpn_supported,
                    "ptt": spec.ptt_supported,
                    "video": spec.video_supported,
                },
                "adjustments": draft.warnings,
            })
        })
        .collect()
}

fn effective(ctx: &Ctx, current: &Current) -> WfResult<Value> {
    let host = ctx.daemon.lock()?.host.snapshot().ok();
    let transport = locked(&ctx.daemon.transport).as_ref().map(|t| t.status());
    let dns = locked(&ctx.daemon.dns_stub).as_ref().map(|d| d.status());
    Ok(json!({
        "display_name": current.config.node.display_name.clone()
            .unwrap_or_else(|| current.role.key().to_owned()),
        "storage_location": change::store_dir(ctx, &current.config).map(|d| d.display().to_string()),
        "udp_bound": transport.as_ref().and_then(|t| t.udp_bound.clone()),
        "default_udp_bind": change::DEFAULT_UDP_BIND,
        "lan_discovery": transport.as_ref().is_some_and(|t| t.lan_discovery),
        "dns_stub_listening": dns.filter(|d| d.enabled).map(|d| d.listen),
        "host": host.map(|h| json!({
            "kill_switch_armed": h.firewall_enabled,
            "dns_mode": h.resolver,
            "routes": h.routes,
            "exit_node": h.exit_node,
        })),
    }))
}

fn profiles(ctx: &Ctx) -> WfResult<Value> {
    let list: Vec<Value> = ctx
        .daemon
        .profiles_snapshot()?
        .into_iter()
        .map(|p| {
            let verdict = parse_profile_patch(&p.toml);
            json!({
                "name": p.name,
                "description": p.description,
                "toml": p.toml,
                "updated_at_ms": p.updated_at_ms,
                "valid": verdict.is_ok(),
                "error": verdict.err().map(|e| e.to_string()),
            })
        })
        .collect();
    Ok(json!({ "profiles": list, "limits": limits() }))
}

impl Settings {
    /// Values in effect now and values waiting for a restart.
    fn split(&self, config: &ConfigDocument) -> WfResult<(SettingsMap, SettingsMap)> {
        let mut state = locked(&self.running);
        state.sync(config)?;
        let mut values = settings_map(config)?;
        let mut pending = SettingsMap::new();
        for (key, value) in &mut values {
            if needs_restart(key)
                && let Some(running) = state.values.get(key)
                && running != value
            {
                pending.insert(key.clone(), std::mem::replace(value, running.clone()));
            }
        }
        Ok((values, pending))
    }

    /// The configuration the running services use.
    fn running(&self, current: &Current) -> WfResult<ConfigDocument> {
        let mut state = locked(&self.running);
        state.sync(&current.config)?;
        Ok(state.document.clone())
    }

    /// Running values for the given keys.
    fn restore(&self, pending: &SettingsMap) -> SettingsMap {
        let state = locked(&self.running);
        pending
            .keys()
            .filter_map(|k| Some((k.clone(), state.values.get(k)?.clone())))
            .collect()
    }

    fn onboarding(stored: &Stored) -> Value {
        let o = stored.onboarding.clone().unwrap_or_default();
        json!({
            "completed": o.completed,
            "needed": !o.completed && !o.dismissed,
            "source": if o.source.is_empty() { Value::Null } else { json!(o.source) },
            "completed_at_ms": o.completed_at_ms,
            "generation": o.generation,
            "dismissed": o.dismissed,
        })
    }

    fn view(&self, ctx: &Ctx, stored: &Stored) -> WfResult<Value> {
        let current = ctx.daemon.settings_current()?;
        let (values, pending) = self.split(&current.config)?;
        let issues: Vec<Warning> = preset_violations(&current.config)
            .into_iter()
            .map(Warning::from)
            .collect();
        let failure: Option<BootFailure> =
            bridge::load_guard(ctx.daemon.state_dir.as_deref()).failure;
        Ok(json!({
            "generation": current.generation,
            "values": values,
            "restart_required": !pending.is_empty(),
            "pending": pending,
            "restart_failure": failure,
            "preset": current.config.node.preset.key(),
            "consistent": issues.is_empty(),
            "issues": issues,
            "effective": effective(ctx, &current)?,
            "onboarding": Self::onboarding(stored),
        }))
    }

    fn describe(&self, ctx: &Ctx) -> WfResult<Value> {
        let current = ctx.daemon.settings_current()?;
        let spec = preset_spec(current.config.node.preset);
        let list: Vec<Value> = self
            .specs
            .iter()
            .map(|s| {
                let options = match s.key.as_str() {
                    "routing.default_profile" | "network.allowed_routing_profiles" => {
                        vec![spec.profile.key().to_owned()]
                    }
                    _ => s.options.clone(),
                };
                let locked_reason = match s.key.as_str() {
                    "routing.allow_relay" | "routing.allow_garlic" if spec.requires_garlic => {
                        Some("required by the active preset")
                    }
                    "network.enable_dht" if !spec.dht_supported => {
                        Some("unavailable under the active preset")
                    }
                    "vpn.enabled" if !spec.vpn_supported => {
                        Some("unavailable under the active preset")
                    }
                    "media.ptt_enabled" if !spec.ptt_supported => {
                        Some("unavailable under the active preset")
                    }
                    "media.video_enabled" if !spec.video_supported => {
                        Some("unavailable under the active preset")
                    }
                    _ => None,
                };
                let mut default = s.default.clone();
                if s.key == "node.role" {
                    default = json!(current.role.key());
                }
                json!({
                    "key": s.key,
                    "section": s.section,
                    "kind": s.kind,
                    "nullable": s.nullable,
                    "default": default,
                    "description": s.description,
                    "options": options,
                    "minimum": s.minimum,
                    "maximum": s.maximum,
                    "min_length": s.min_length,
                    "max_length": s.max_length,
                    "min_items": s.min_items,
                    "max_items": if matches!(s.kind, "list" | "objects") {
                        Some(s.max_items.unwrap_or(change::MAX_LIST_ITEMS as u64))
                    } else { None },
                    "apply": apply_mode(&s.key),
                    "read_only": change::read_only(&s.key),
                    "locked_reason": locked_reason,
                    "gate": change::gate_for(&s.key).map(|g| ctx.gate(g)),
                })
            })
            .collect();
        Ok(json!({ "generation": current.generation, "settings": list, "limits": limits() }))
    }

    fn diff(current: &Current, next: &ConfigDocument, keys: &[String]) -> WfResult<Vec<Value>> {
        let old = settings_map(&current.config)?;
        let new = settings_map(next)?;
        Ok(keys
            .iter()
            .map(|key| json!({ "key": key, "old": old.get(key), "new": new.get(key), "apply": apply_mode(key) }))
            .collect())
    }

    fn preview(&self, ctx: &Ctx, current: &Current, draft: WfResult<Draft>) -> WfResult<Value> {
        let checked = draft.and_then(|mut draft| {
            let keys = change::check(ctx, current, &self.running(current)?, &mut draft)?;
            let plan = ctx
                .daemon
                .settings_plan(current.generation, &draft.document)?;
            Ok((draft, keys, plan))
        });
        match checked {
            Ok((draft, keys, plan)) => Ok(json!({
                "valid": true,
                "error": null,
                "generation": current.generation,
                "changes": Self::diff(current, &draft.document, &keys)?,
                "restart_required": keys.iter().any(|k| needs_restart(k)),
                "warnings": draft.warnings,
                "toml": settings_patch_toml(&draft.document, &keys)?,
                "plan": to_value(&plan)?,
                "resolved": setup::describe(ctx, current.role, &draft.document),
            })),
            Err(error) => Ok(json!({
                "valid": false,
                "error": error.to_string(),
                "generation": current.generation,
                "changes": [],
                "restart_required": false,
                "warnings": [],
                "toml": "",
                "plan": null,
                "resolved": null,
            })),
        }
    }

    /// Records the values to fall back to if deferred settings fail at start.
    fn guard(&self, ctx: &Ctx, pending: &SettingsMap) -> WfResult<()> {
        let previous = self.restore(pending);
        bridge::save_guard(
            ctx.daemon.state_dir.as_deref(),
            &Guard {
                previous,
                deferred: pending.clone(),
                failure: None,
            },
        )
    }

    fn commit(
        &self,
        ctx: &Ctx,
        current: &Current,
        next: &ConfigDocument,
        keys: &[String],
    ) -> WfResult<u64> {
        if keys.is_empty() {
            return Ok(current.generation);
        }
        let deferred = keys.iter().any(|k| needs_restart(k));
        let dir = ctx.daemon.state_dir.as_deref();
        if !deferred {
            return ctx.daemon.settings_apply(current.generation, next);
        }
        let (_, mut pending) = self.split(&current.config)?;
        let values = settings_map(next)?;
        let state = locked(&self.running);
        for key in keys.iter().filter(|k| needs_restart(k)) {
            match values.get(key) {
                Some(value) if state.values.get(key) != Some(value) => {
                    pending.insert(key.clone(), value.clone());
                }
                _ => {
                    pending.remove(key);
                }
            }
        }
        drop(state);
        let earlier = bridge::load_guard(dir);
        self.guard(ctx, &pending)?;
        let generation = ctx
            .daemon
            .settings_apply(current.generation, next)
            .inspect_err(|_| drop(bridge::save_guard(dir, &earlier)))?;
        locked(&self.running).deferred = pending;
        Ok(generation)
    }

    fn apply(&self, ctx: &Ctx, current: &Current, mut draft: Draft) -> WfResult<Reply> {
        let stored = locked(&self.state);
        let keys = change::check(ctx, current, &self.running(current)?, &mut draft)?;
        if !keys.is_empty() && stored.onboarding.as_ref().is_some_and(|o| !o.completed) {
            // Remember that setup is still open across restarts.
            ctx.save(STORE, &*stored)?;
        }
        let generation = self.commit(ctx, current, &draft.document, &keys)?;
        let mut out = self.view(ctx, &stored)?;
        out["applied_generation"] = json!(generation);
        out["changes"] = json!(Self::diff(current, &draft.document, &keys)?);
        out["warnings"] = to_value(&draft.warnings)?;
        Ok(out.into())
    }

    fn setup_view(&self, ctx: &Ctx) -> WfResult<Value> {
        let stored = locked(&self.state).clone();
        let current = ctx.daemon.settings_current()?;
        let first_run = !stored.onboarding.as_ref().is_some_and(|o| o.completed);
        let draft = setup::compose(ctx, &current, &setup::SetupIntent::default(), first_run)?;
        let list = presets(&current);
        let modes: Vec<Value> = [
            NetworkMode::Internet,
            NetworkMode::Lan,
            NetworkMode::Constrained,
        ]
        .into_iter()
        .map(|mode| {
            let id = mode.default_preset().key();
            let entry = list
                .iter()
                .find(|p| p["id"] == id)
                .cloned()
                .unwrap_or_default();
            json!({
                "id": mode.key(),
                "preset": id,
                "available": entry["available"],
                "unavailable_reason": entry["unavailable_reason"],
            })
        })
        .collect();
        Ok(json!({
            "onboarding": Self::onboarding(&stored),
            "generation": current.generation,
            "defaults": setup::describe(ctx, current.role, &draft.document),
            "network_modes": modes,
            "presets": list,
            "exit_nodes": setup::exit_nodes(ctx),
            "vpn_available": setup::vpn_available(ctx, &draft.document),
            "vpn_gate": ctx.gate("vpn"),
            "state_dir": ctx.daemon.state_dir.as_ref().map(|d| d.display().to_string()),
            "limits": limits(),
        }))
    }

    fn run_setup(&self, ctx: &Ctx, intent: &setup::SetupIntent) -> WfResult<Reply> {
        let mut stored = locked(&self.state);
        let current = current_at(ctx, intent.expected_generation)?;
        let first_run = !stored.onboarding.as_ref().is_some_and(|o| o.completed);
        let mut draft = setup::compose(ctx, &current, intent, first_run)?;
        let keys = change::check(ctx, &current, &self.running(&current)?, &mut draft)?;
        ctx.daemon
            .settings_plan(current.generation, &draft.document)?;
        let now = ctx.now();
        let mut next = stored.clone();
        if !keys.is_empty() {
            next.pending_setup = Some(SetupIntentRecord {
                generation: current.generation.saturating_add(1),
                digest: fingerprint(&draft.document)?,
                at_ms: now,
            });
            ctx.save(STORE, &next)?;
        }
        let generation = match self.commit(ctx, &current, &draft.document, &keys) {
            Ok(generation) => generation,
            Err(error) => {
                if next.pending_setup.is_some() {
                    drop(ctx.save(STORE, &*stored));
                }
                return Err(error);
            }
        };
        next.pending_setup = None;
        next.onboarding = Some(completed(now, generation));
        if let Err(error) = ctx.save(STORE, &next) {
            if keys.is_empty() {
                return Err(error);
            }
            // The intent record on disk completes setup at the next start.
            ctx.log("warn", &format!("setup completion not finalized: {error}"));
        }
        *stored = next;
        let mut saved = Value::Null;
        if intent.save_profile.unwrap_or(true) {
            let result = setup::profile_toml(&draft.document).and_then(|toml| {
                ctx.daemon.save_workspace_profile(
                    setup::PROFILE_NAME,
                    setup::PROFILE_DESCRIPTION,
                    &toml,
                    now,
                )
            });
            match result {
                Ok(_) => saved = json!(setup::PROFILE_NAME),
                Err(error) => {
                    draft
                        .warnings
                        .push(Warning::new("profile_not_saved", "", error.to_string()))
                }
            }
        }
        let mut out = self.view(ctx, &stored)?;
        out["applied_generation"] = json!(generation);
        out["changes"] = json!(Self::diff(&current, &draft.document, &keys)?);
        out["warnings"] = to_value(&draft.warnings)?;
        out["profile"] = saved;
        Ok(out.into())
    }
}

impl Feature for Settings {
    fn name(&self) -> &'static str {
        "settings"
    }

    fn snapshot(&self, ctx: &Ctx) -> Value {
        let stored = locked(&self.state).clone();
        let Ok(current) = ctx.daemon.settings_current() else {
            return Value::Null;
        };
        let pending = self
            .split(&current.config)
            .map(|(_, p)| p)
            .unwrap_or_default();
        json!({
            "generation": current.generation,
            "preset": current.config.node.preset.key(),
            "onboarding": Self::onboarding(&stored),
            "restart_required": !pending.is_empty(),
            "pending_keys": pending.keys().collect::<Vec<_>>(),
        })
    }

    fn call(&self, ctx: &Ctx, op: &str, args: Value, _payload: &[u8]) -> WfResult<Reply> {
        let _writer = (!net_api::workflow_operation_is_read_only(op)).then(|| locked(&self.writer));
        match op {
            "get" => {
                let stored = locked(&self.state).clone();
                let mut view = self.view(ctx, &stored)?;
                if let Some(key) = args.get("key").and_then(Value::as_str) {
                    let value = view["values"]
                        .get(key)
                        .cloned()
                        .ok_or_else(|| invalid(format!("unknown setting {key}")))?;
                    let pending = view["pending"].get(key).cloned();
                    view = json!({
                        "key": key,
                        "value": value,
                        "pending": pending.is_some(),
                        "pending_value": pending,
                        "apply": apply_mode(key),
                        "generation": view["generation"],
                    });
                }
                Ok(view.into())
            }
            "list" => Ok(self.describe(ctx)?.into()),
            "set" => {
                let a: SetArgs = parse(args)?;
                let current = current_at(ctx, a.expected_generation)?;
                let draft = change::compose(&current, &SettingsMap::from([(a.key, a.value)]))?;
                self.apply(ctx, &current, draft)
            }
            "set_many" => {
                let a: BatchArgs = parse(args)?;
                let current = current_at(ctx, a.expected_generation)?;
                let draft = change::compose(&current, &a.changes)?;
                self.apply(ctx, &current, draft)
            }
            "apply_toml" => {
                let a: TomlArgs = parse(args)?;
                let current = current_at(ctx, a.expected_generation)?;
                let draft = toml_draft(&current, &a.toml)?;
                self.apply(ctx, &current, draft)
            }
            "preview" => {
                let a: PreviewArgs = parse(args)?;
                let current = ctx.daemon.settings_current()?;
                let draft = match (a.changes, a.preset, a.toml, a.profile) {
                    (Some(c), None, None, None) => change::compose(&current, &c),
                    (None, Some(p), None, None) => preset_draft(&current, &p),
                    (None, None, Some(t), None) => toml_draft(&current, &t),
                    (None, None, None, Some(n)) => profile_draft(ctx, &current, &n),
                    _ => {
                        return Err(invalid(
                            "give exactly one of changes, preset, toml, profile",
                        ));
                    }
                };
                Ok(self.preview(ctx, &current, draft)?.into())
            }
            "presets.list" => {
                let current = ctx.daemon.settings_current()?;
                Ok(json!({
                    "active": current.config.node.preset.key(),
                    "generation": current.generation,
                    "presets": presets(&current),
                })
                .into())
            }
            "preset.apply" => {
                let a: PresetArgs = parse(args)?;
                let current = current_at(ctx, a.expected_generation)?;
                let draft = preset_draft(&current, &a.preset)?;
                self.apply(ctx, &current, draft)
            }
            "restart.discard" => {
                let current =
                    current_at(ctx, args.get("expected_generation").and_then(Value::as_u64))?;
                let (_, pending) = self.split(&current.config)?;
                let restore = self.restore(&pending);
                let document = edit_settings(&current.config, &restore)?;
                self.apply(
                    ctx,
                    &current,
                    Draft {
                        document,
                        warnings: Vec::new(),
                    },
                )
            }
            "setup.get" => Ok(self.setup_view(ctx)?.into()),
            "setup.preview" => {
                let intent: setup::SetupIntent = parse(args)?;
                let current = current_at(ctx, intent.expected_generation)?;
                let first_run = !locked(&self.state)
                    .onboarding
                    .as_ref()
                    .is_some_and(|o| o.completed);
                let draft = setup::compose(ctx, &current, &intent, first_run);
                Ok(self.preview(ctx, &current, draft)?.into())
            }
            "setup" => self.run_setup(ctx, &parse(args)?),
            "setup.dismiss" => {
                let dismissed = args
                    .get("dismissed")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let mut stored = locked(&self.state);
                let mut next = stored.clone();
                next.onboarding
                    .get_or_insert_with(Onboarding::default)
                    .dismissed = dismissed;
                ctx.save(STORE, &next)?;
                *stored = next;
                Ok(json!({ "onboarding": Self::onboarding(&stored) }).into())
            }
            "profiles.list" => Ok(profiles(ctx)?.into()),
            "profile.save" => {
                let a: SaveArgs = parse(args)?;
                let toml = match a.toml {
                    Some(toml) => toml,
                    None => setup::profile_toml(&ctx.config()?)?,
                };
                crate::workspace::validate_profile_toml(&toml)
                    .map_err(|e| invalid(e.to_string()))?;
                let replaced = ctx
                    .daemon
                    .save_workspace_profile(&a.name, &a.description, &toml, ctx.now())
                    .map_err(|e| match e {
                        DaemonError::Operation(m) => invalid(m),
                        other => other,
                    })?;
                let mut out = profiles(ctx)?;
                out["replaced"] = json!(replaced);
                Ok(out.into())
            }
            "profile.apply" => {
                let a: NameArgs = parse(args)?;
                let current = current_at(ctx, a.expected_generation)?;
                let draft = profile_draft(ctx, &current, &a.name)?;
                self.apply(ctx, &current, draft)
            }
            "profile.delete" => {
                let a: NameArgs = parse(args)?;
                if !ctx.daemon.delete_workspace_profile(&a.name)? {
                    return Err(missing("no such profile"));
                }
                Ok(profiles(ctx)?.into())
            }
            _ => Err(unknown(op)),
        }
    }
}
