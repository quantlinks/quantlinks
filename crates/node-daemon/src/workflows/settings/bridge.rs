// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Carries typed settings changes through the daemon's plan/apply path.

use std::cell::RefCell;
use std::net::{SocketAddr, TcpListener, ToSocketAddrs, UdpSocket};
use std::path::{Path, PathBuf};

use net_api::{ApiError, ApiStateSource, ConfigPlanResponse};
use net_config::preset::{check_preset_transition, introduced_violations, preset_spec};
use net_config::settings::{SettingsMap, edit_settings, settings_map};
use net_config::{ConfigDocument, ConfigPatch};
use serde::{Deserialize, Serialize};

use super::super::DaemonState;
use super::super::util::*;
use crate::error::DaemonError;
use crate::journal::JournalStore;
use crate::policy::PolicyEnforcer;
use crate::role::{NodeRole, Surface};

/// Marker passed as the patch text while a typed document is staged.
const STAGED_MARKER: &str = "# typed settings change\n";

thread_local! {
    static STAGED: RefCell<Option<ConfigDocument>> = const { RefCell::new(None) };
}

struct Staged;

impl Staged {
    fn hold(document: &ConfigDocument) -> Self {
        STAGED.with(|slot| *slot.borrow_mut() = Some(document.clone()));
        Self
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        STAGED.with(|slot| *slot.borrow_mut() = None);
    }
}

/// Whether this thread is applying a typed change, which may defer
/// restart-required settings to the next start.
pub(crate) fn deferring() -> bool {
    STAGED.with(|slot| slot.borrow().is_some())
}

/// Computes the desired document for `evaluate_locked`.
pub(crate) fn desired_document(
    current: &ConfigDocument,
    desired_toml: &str,
) -> WfResult<ConfigDocument> {
    if desired_toml == STAGED_MARKER
        && let Some(document) = STAGED.with(|slot| slot.borrow().clone())
    {
        return Ok(document);
    }
    let patch = ConfigPatch::from_toml(desired_toml)?;
    let mut desired = current.clone();
    let touched = patch.apply_to(&mut desired)?;
    let names_profile = touched
        .iter()
        .any(|key| key == "routing.default_profile" || key == "network.allowed_routing_profiles");
    if desired.node.preset != current.node.preset && !names_profile {
        // A bare preset change selects that preset's routing.
        let spec = preset_spec(desired.node.preset);
        desired.routing.default_profile = spec.profile;
        desired.network.allowed_routing_profiles = vec![spec.profile];
        if spec.requires_garlic {
            desired.routing.allow_relay = true;
            desired.routing.allow_garlic = true;
        }
    }
    Ok(desired)
}

/// Rejects changes that introduce preset inconsistencies. Raw patches are
/// held to the routing pairing only, which older clients already satisfy.
pub(crate) fn check_transition(current: &ConfigDocument, desired: &ConfigDocument) -> WfResult<()> {
    if deferring() {
        return Ok(check_preset_transition(current, desired)?);
    }
    match introduced_violations(current, desired)
        .into_iter()
        .find(|v| matches!(v.code, "profile_mismatch" | "garlic_required"))
    {
        Some(v) => Err(invalid(format!("{}: {}", v.key, v.message))),
        None => Ok(()),
    }
}

fn from_api(error: ApiError) -> DaemonError {
    match error {
        ApiError::GenerationMismatch { expected, actual } => {
            DaemonError::GenerationMismatch { expected, actual }
        }
        ApiError::InvalidRequest(message) => invalid(message),
        ApiError::State(message) => DaemonError::Journal(message),
        other => missing(other.to_string()),
    }
}

/// Snapshot of the daemon's configuration state.
pub(crate) struct Current {
    pub(crate) generation: u64,
    pub(crate) config: ConfigDocument,
    pub(crate) role: NodeRole,
    pub(crate) policy: PolicyEnforcer,
}

impl Current {
    /// Whether role and policy accept `document`.
    pub(crate) fn accepts(&self, document: &ConfigDocument) -> WfResult<()> {
        document.validate()?;
        self.role.profile().check_document(document)?;
        self.policy.enforce(self.role, document)?;
        Ok(())
    }
}

impl DaemonState {
    pub(crate) fn settings_current(&self) -> WfResult<Current> {
        let inner = self.lock()?;
        Ok(Current {
            generation: inner.generation,
            config: inner.config.clone(),
            role: inner.role,
            policy: inner.policy.clone(),
        })
    }

    pub(crate) fn settings_plan(
        &self,
        generation: u64,
        document: &ConfigDocument,
    ) -> WfResult<ConfigPlanResponse> {
        let inner = self.lock()?;
        let _staged = Staged::hold(document);
        Ok(Self::evaluate_locked(&inner, generation, STAGED_MARKER)?.response)
    }

    pub(crate) fn settings_apply(
        &self,
        generation: u64,
        document: &ConfigDocument,
    ) -> WfResult<u64> {
        // Surface typed errors before the API layer flattens them.
        self.require_emergency_stop_cleared()?;
        self.settings_plan(generation, document)?;
        let _staged = Staged::hold(document);
        ApiStateSource::apply_config(self, generation, STAGED_MARKER)
            .map(|applied| applied.generation)
            .map_err(from_api)
    }

    /// Checks settings that only take effect at the next start, before
    /// `DaemonState::bootstrap` consumes them.
    pub(crate) fn guard_deferred_settings(
        role: NodeRole,
        journal: &dyn JournalStore,
        policy: &PolicyEnforcer,
        state_dir: Option<&Path>,
    ) {
        let Some(dir) = state_dir else { return };
        let path = guard_path(dir);
        let Some(mut guard) = read_guard(&path) else {
            return;
        };
        if guard.previous.is_empty() {
            return;
        }
        let Ok(Some(mut entry)) = journal.read() else {
            return;
        };
        let Some(document) = entry.config.clone() else {
            return;
        };
        let Ok(now) = settings_map(&document) else {
            return;
        };
        // Only roll back values this feature wrote.
        let mut restore = SettingsMap::new();
        for (key, before) in &guard.previous {
            if now.get(key) == guard.deferred.get(key) {
                restore.insert(key.clone(), before.clone());
            }
        }
        guard.previous.clear();
        guard.deferred.clear();
        if !restore.is_empty()
            && let Ok(fallback) = edit_settings(&document, &restore)
            && let Err(error) = preflight(role, policy, Some(dir), &fallback, &document, &[])
        {
            entry.config = Some(fallback);
            entry.generation = entry.generation.saturating_add(1);
            if journal.write(&entry).is_ok() {
                guard.failure = Some(BootFailure {
                    keys: restore.into_keys().collect(),
                    reason: error.to_string(),
                });
            }
        }
        drop(store_guard(&path, &guard));
    }
}

/// Deferred changes that could not be used at start and were undone.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct BootFailure {
    pub(crate) keys: Vec<String>,
    pub(crate) reason: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Guard {
    pub(crate) previous: SettingsMap,
    pub(crate) deferred: SettingsMap,
    pub(crate) failure: Option<BootFailure>,
}

fn guard_path(dir: &Path) -> PathBuf {
    dir.join("workflows").join("settings-restart.json")
}

fn read_guard(path: &Path) -> Option<Guard> {
    let bytes = read_file(path, 4 * 1024 * 1024).ok()??;
    serde_json::from_slice(&bytes).ok()
}

fn store_guard(path: &Path, guard: &Guard) -> WfResult<()> {
    if guard.previous.is_empty() && guard.failure.is_none() {
        remove_file(path);
        return Ok(());
    }
    let bytes = serde_json::to_vec(guard).map_err(|_| storage("cannot encode state"))?;
    write_file(path, &bytes)
}

pub(crate) fn load_guard(dir: Option<&Path>) -> Guard {
    dir.and_then(|dir| read_guard(&guard_path(dir)))
        .unwrap_or_default()
}

pub(crate) fn save_guard(dir: Option<&Path>, guard: &Guard) -> WfResult<()> {
    dir.map_or(Ok(()), |dir| store_guard(&guard_path(dir), guard))
}

fn resolve(key: &str, text: &str) -> WfResult<SocketAddr> {
    text.to_socket_addrs()
        .map_err(|error| invalid(format!("{key} {text} cannot be resolved: {error}")))?
        .next()
        .ok_or_else(|| invalid(format!("{key} {text} resolved to no addresses")))
}

fn probe_udp(key: &str, address: SocketAddr, held: &[SocketAddr]) -> WfResult<()> {
    if address.port() == 0 || held.iter().any(|own| own.port() == address.port()) {
        return Ok(());
    }
    UdpSocket::bind(address)
        .map(drop)
        .map_err(|error| invalid(format!("{key} cannot bind {address}: {error}")))
}

/// Verifies ahead of time that start-time settings changed between `before`
/// and `after` can be brought up. `held` lists sockets this daemon owns.
pub(crate) fn preflight(
    role: NodeRole,
    policy: &PolicyEnforcer,
    state_dir: Option<&Path>,
    before: &ConfigDocument,
    after: &ConfigDocument,
    held: &[SocketAddr],
) -> WfResult<()> {
    if after.messaging.udp_bind != before.messaging.udp_bind
        && let Some(bind) = &after.messaging.udp_bind
    {
        let address = resolve("messaging.udp_bind", bind)?;
        probe_udp("messaging.udp_bind", address, held)?;
    }
    if after.messaging.udp_peers != before.messaging.udp_peers {
        for peer in &after.messaging.udp_peers {
            resolve("messaging.udp_peers", peer)?;
        }
    }
    if after.dns != before.dns && after.dns.stub_enabled {
        let address = resolve("dns.stub_listen", &after.dns.stub_listen)?;
        if let Some(upstream) = &after.dns.upstream {
            resolve("dns.upstream", upstream)?;
        }
        probe_udp("dns.stub_listen", address, held)?;
    }
    let telemetry = &after.telemetry;
    if *telemetry != before.telemetry && telemetry.ingest_enabled {
        let file = telemetry
            .ingest_admin_token_file
            .as_deref()
            .ok_or_else(|| invalid("telemetry.ingest_admin_token_file is required"))?;
        crate::telemetry_export::load_admin_token_file(file)?;
        net_telemetry_collector::TelemetryCollector::new(
            telemetry.ingest_window_ms,
            telemetry.ingest_threshold,
        )
        .map_err(|error| invalid(format!("telemetry ingest settings: {error}")))?;
        let address = resolve("telemetry.ingest_listen", &telemetry.ingest_listen)?;
        let own = before.telemetry.ingest_enabled
            && before.telemetry.ingest_listen == telemetry.ingest_listen;
        if !own && address.port() != 0 {
            TcpListener::bind(address).map(drop).map_err(|error| {
                invalid(format!(
                    "telemetry.ingest_listen cannot bind {address}: {error}"
                ))
            })?;
        }
    }
    if after.radio != before.radio && after.radio.enabled {
        role.profile().authorize_surface(Surface::ParcelE0)?;
        if state_dir.is_none() && after.store_forward.location.is_none() {
            return Err(unavailable("radio needs a state directory"));
        }
        let profile = policy.enforce(role, after)?.regulatory.ok_or_else(|| {
            DaemonError::RegulatoryRefused(
                "radio operation requires a signed spectrum policy bundle".into(),
            )
        })?;
        crate::radio::RadioModemSettings::from_config(&after.radio)?;
        let parameters = after
            .radio
            .effective_parameters()
            .ok_or_else(|| invalid("radio parameters are incomplete"))?;
        let refusal = if profile.max_duty_cycle_permille() == 0 {
            Some("spectrum policy disables all transmit duty cycle")
        } else if i16::from(parameters.tx_power_dbm) > profile.max_tx_power_dbm() {
            Some("radio.tx_power_dbm exceeds spectrum policy max_tx_power_dbm")
        } else if u32::from(parameters.bandwidth_khz) > profile.max_channel_width_khz() {
            Some("radio.bandwidth_khz exceeds spectrum policy max_channel_width_khz")
        } else {
            None
        };
        if let Some(refusal) = refusal {
            return Err(DaemonError::RegulatoryRefused(refusal.into()));
        }
    }
    Ok(())
}
