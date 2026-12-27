// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Plan/apply typed configuration diffs, blast radius, and generation checks.

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use crate::error::ConfigError;
use crate::resolver::EffectiveConfig;

/// Typed change kind.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    /// Key added.
    Added,
    /// Key removed.
    Removed,
    /// Key value changed.
    Changed,
}

/// Change class derived from key path.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeClass {
    /// General/node key.
    General,
    /// Network key.
    Network,
    /// Crypto key.
    Crypto,
    /// Routing key.
    Routing,
    /// VPN key.
    Vpn,
    /// Media key.
    Media,
    /// Plugin key.
    Plugins,
    /// Resilience key.
    Resilience,
    /// Radio hardware key.
    Radio,
    /// Store-and-forward custody key.
    StoreForward,
    /// Live messaging transport key.
    Messaging,
    /// Bandwidth shaping or storage contribution key.
    Contribution,
    /// Local DNS stub/forwarder key.
    Dns,
    /// Telemetry export/ingest key.
    Telemetry,
    /// Secret handle reference key.
    Secrets,
}

/// One typed configuration diff entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigChange {
    /// Dotted key path.
    pub key: String,
    /// Change class.
    pub class: ChangeClass,
    /// Added/removed/changed kind.
    pub kind: ChangeKind,
    /// Previous value, if any.
    pub old_value: Option<String>,
    /// New value, if any.
    pub new_value: Option<String>,
}

/// Blast radius flags for a configuration plan.
#[allow(
    clippy::struct_excessive_bools,
    reason = "blast radius is a capability-flag matrix consumed by the control plane"
)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlastRadius {
    /// Network settings changed.
    pub network_changed: bool,
    /// Crypto settings changed.
    pub crypto_changed: bool,
    /// Routing settings changed.
    pub routing_changed: bool,
    /// VPN settings changed.
    pub vpn_changed: bool,
    /// Media settings changed.
    pub media_changed: bool,
    /// Plugin settings changed.
    pub plugins_changed: bool,
    /// Resilience settings changed.
    pub resilience_changed: bool,
    /// Radio settings changed.
    pub radio_changed: bool,
    /// Store-and-forward storage/expiry settings changed.
    pub store_forward_changed: bool,
    /// Live messaging transport settings changed.
    pub messaging_changed: bool,
    /// Bandwidth shaping or storage contribution settings changed.
    pub contribution_changed: bool,
    /// Local DNS stub/forwarder settings changed.
    pub dns_changed: bool,
    /// Whether daemon restart is required.
    pub restart_required: bool,
}

/// Predicted airtime cost for a configuration change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AirtimeImpact {
    /// Predicted extra airtime in milliseconds per day.
    pub extra_airtime_ms_per_day: u64,
    /// Human-readable rationale.
    pub rationale: String,
}

/// Complete plan/apply diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigPlan {
    /// Generation the plan was computed against.
    pub expected_generation: u64,
    /// Generation after successful apply.
    pub next_generation: u64,
    /// Typed changes.
    pub changes: Vec<ConfigChange>,
    /// Blast radius flags.
    pub blast_radius: BlastRadius,
    /// Sessions torn down by this plan.
    pub torn_down_sessions: Vec<String>,
    /// Tunnels torn down by this plan.
    pub torn_down_tunnels: Vec<String>,
    /// Predicted airtime cost.
    pub predicted_airtime_cost: AirtimeImpact,
    /// Operating envelopes affected.
    pub envelopes_affected: Vec<String>,
    /// Suite/policy implications.
    pub suite_policy_implications: Vec<String>,
    /// Contact-plan implications.
    pub contact_plan_implications: Vec<String>,
}

/// Applied configuration result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppliedConfig {
    /// New active generation.
    pub generation: u64,
    /// Applied change keys.
    pub changed_keys: Vec<String>,
}

/// Plan/apply engine for configuration changes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ConfigPlanner;

impl ConfigPlanner {
    /// Builds a typed diff plan against the expected generation.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::GenerationMismatch`] when expected != current, or
    /// [`ConfigError::Serialization`] when a document cannot be encoded.
    pub fn plan(
        current: &EffectiveConfig,
        desired: &EffectiveConfig,
        expected_generation: u64,
        current_generation: u64,
    ) -> Result<ConfigPlan, ConfigError> {
        if expected_generation != current_generation {
            return Err(ConfigError::GenerationMismatch {
                expected: expected_generation,
                actual: current_generation,
            });
        }
        let current_values = current.flattened_map();
        let desired_values = desired.flattened_map();
        let keys: BTreeSet<&String> = current_values.keys().chain(desired_values.keys()).collect();
        let mut changes = Vec::new();
        for key in keys {
            let old_value = current_values.get(key).cloned();
            let new_value = desired_values.get(key).cloned();
            if old_value == new_value {
                continue;
            }
            let kind = match (&old_value, &new_value) {
                (None, Some(_)) => ChangeKind::Added,
                (Some(_), None) => ChangeKind::Removed,
                (Some(_), Some(_)) => ChangeKind::Changed,
                (None, None) => continue,
            };
            changes.push(ConfigChange {
                key: key.clone(),
                class: classify_key(key),
                kind,
                old_value,
                new_value,
            });
        }
        let blast_radius = blast_radius(&changes);
        let torn_down_sessions = torn_down_sessions(&changes);
        let torn_down_tunnels = torn_down_tunnels(&changes);
        let predicted_airtime_cost = airtime_impact(&changes);
        let envelopes_affected = envelopes_affected(current, desired, &changes);
        let suite_policy_implications = suite_implications(&changes);
        let contact_plan_implications = contact_plan_implications(&changes);
        let next_generation =
            expected_generation
                .checked_add(1)
                .ok_or(ConfigError::InvalidConfig(
                    "configuration generation overflow",
                ))?;
        Ok(ConfigPlan {
            expected_generation,
            next_generation,
            changes,
            blast_radius,
            torn_down_sessions,
            torn_down_tunnels,
            predicted_airtime_cost,
            envelopes_affected,
            suite_policy_implications,
            contact_plan_implications,
        })
    }

    /// Applies a plan after checking generation, returning the new generation.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::GenerationMismatch`] when current generation differs.
    pub fn apply(plan: &ConfigPlan, current_generation: u64) -> Result<AppliedConfig, ConfigError> {
        if plan.expected_generation != current_generation {
            return Err(ConfigError::GenerationMismatch {
                expected: plan.expected_generation,
                actual: current_generation,
            });
        }
        Ok(AppliedConfig {
            generation: plan.next_generation,
            changed_keys: plan
                .changes
                .iter()
                .map(|change| change.key.clone())
                .collect(),
        })
    }
}

/// Classifies a dotted key path.
fn classify_key(key: &str) -> ChangeClass {
    if key.starts_with("network.") {
        ChangeClass::Network
    } else if key.starts_with("crypto.") {
        ChangeClass::Crypto
    } else if key.starts_with("routing.") {
        ChangeClass::Routing
    } else if key.starts_with("vpn.") {
        ChangeClass::Vpn
    } else if key.starts_with("media.") {
        ChangeClass::Media
    } else if key.starts_with("plugins.") {
        ChangeClass::Plugins
    } else if key.starts_with("resilience.") {
        ChangeClass::Resilience
    } else if key.starts_with("radio.") {
        ChangeClass::Radio
    } else if key.starts_with("store_forward.") {
        ChangeClass::StoreForward
    } else if key.starts_with("messaging.") {
        ChangeClass::Messaging
    } else if key.starts_with("contribution.") {
        ChangeClass::Contribution
    } else if key.starts_with("dns.") {
        ChangeClass::Dns
    } else if key.starts_with("telemetry.") {
        ChangeClass::Telemetry
    } else if key.starts_with("secrets.") {
        ChangeClass::Secrets
    } else {
        ChangeClass::General
    }
}

/// Computes blast-radius flags.
fn blast_radius(changes: &[ConfigChange]) -> BlastRadius {
    let has = |class: ChangeClass| changes.iter().any(|change| change.class == class);
    let network_changed = has(ChangeClass::Network);
    let crypto_changed = has(ChangeClass::Crypto);
    let routing_changed = has(ChangeClass::Routing);
    let vpn_changed = has(ChangeClass::Vpn);
    let media_changed = has(ChangeClass::Media);
    let plugins_changed = has(ChangeClass::Plugins);
    let resilience_changed = has(ChangeClass::Resilience);
    let radio_changed = has(ChangeClass::Radio);
    let store_forward_changed = has(ChangeClass::StoreForward);
    let messaging_changed = has(ChangeClass::Messaging);
    let contribution_changed = has(ChangeClass::Contribution);
    let dns_changed = has(ChangeClass::Dns);
    let telemetry_changed = has(ChangeClass::Telemetry);
    let interfaces_changed = changes.iter().any(|change| {
        change.key == "network.interfaces" || change.key.starts_with("network.interfaces.")
    });
    BlastRadius {
        network_changed,
        crypto_changed,
        routing_changed,
        vpn_changed,
        media_changed,
        plugins_changed,
        resilience_changed,
        radio_changed,
        store_forward_changed,
        messaging_changed,
        contribution_changed,
        dns_changed,
        restart_required: crypto_changed
            || plugins_changed
            || resilience_changed
            || radio_changed
            || messaging_changed
            || dns_changed
            || telemetry_changed
            || interfaces_changed,
    }
}

/// Lists sessions torn down by the plan.
fn torn_down_sessions(changes: &[ConfigChange]) -> Vec<String> {
    let mut sessions = Vec::new();
    let classes: BTreeSet<ChangeClass> = changes.iter().map(|change| change.class).collect();
    if classes.contains(&ChangeClass::Routing) || classes.contains(&ChangeClass::Network) {
        sessions.push(String::from("active-routing-sessions"));
    }
    if classes.contains(&ChangeClass::Crypto) {
        sessions.push(String::from("renegotiate-crypto-sessions"));
    }
    if classes.contains(&ChangeClass::Media) {
        sessions.push(String::from("active-media-sessions"));
    }
    sessions
}

/// Lists tunnels torn down by the plan.
fn torn_down_tunnels(changes: &[ConfigChange]) -> Vec<String> {
    if changes
        .iter()
        .any(|change| change.class == ChangeClass::Vpn || change.class == ChangeClass::Routing)
    {
        vec![String::from("active-vpn-tunnels")]
    } else {
        Vec::new()
    }
}

/// Predicts airtime impact from risky changes.
fn airtime_impact(changes: &[ConfigChange]) -> AirtimeImpact {
    let mut extra_ms = 0_u64;
    let mut reasons = Vec::new();
    for change in changes {
        match change.class {
            ChangeClass::Routing | ChangeClass::Network => {
                extra_ms = extra_ms.saturating_add(500);
                reasons.push(change.key.as_str());
            }
            ChangeClass::Vpn => {
                extra_ms = extra_ms.saturating_add(250);
                reasons.push(change.key.as_str());
            }
            ChangeClass::Media | ChangeClass::Radio => {
                extra_ms = extra_ms.saturating_add(1_000);
                reasons.push(change.key.as_str());
            }
            ChangeClass::Resilience => {
                extra_ms = extra_ms.saturating_add(750);
                reasons.push(change.key.as_str());
            }
            _ => {}
        }
    }
    let rationale = if reasons.is_empty() {
        String::from("no airtime-affecting changes")
    } else {
        alloc::format!("changed airtime-affecting keys: {}", reasons.join(", "))
    };
    AirtimeImpact {
        extra_airtime_ms_per_day: extra_ms,
        rationale,
    }
}

/// Lists envelopes affected by preset/network/routing/VPN/media changes.
fn envelopes_affected(
    current: &EffectiveConfig,
    desired: &EffectiveConfig,
    changes: &[ConfigChange],
) -> Vec<String> {
    let mut envelopes = BTreeSet::new();
    let network_related = changes.iter().any(|change| {
        matches!(
            change.class,
            ChangeClass::Network
                | ChangeClass::Routing
                | ChangeClass::Vpn
                | ChangeClass::Resilience
                | ChangeClass::Radio
                | ChangeClass::StoreForward
                | ChangeClass::Messaging
                | ChangeClass::General
        )
    });
    if network_related {
        for envelope in ["e0", "e1", "e2", "e3"] {
            envelopes.insert(String::from(envelope));
        }
    }
    if changes
        .iter()
        .any(|change| change.class == ChangeClass::Media)
    {
        envelopes.insert(String::from(
            desired
                .document()
                .node
                .preset
                .to_intent_preset()
                .default_envelope()
                .name(),
        ));
        envelopes.insert(String::from(
            current
                .document()
                .node
                .preset
                .to_intent_preset()
                .default_envelope()
                .name(),
        ));
    }
    envelopes.into_iter().collect()
}

/// Suite/policy implications from crypto changes.
fn suite_implications(changes: &[ConfigChange]) -> Vec<String> {
    if changes
        .iter()
        .any(|change| change.class == ChangeClass::Crypto)
    {
        vec![String::from(
            "suite floor/post-quantum changes require renegotiating active sessions",
        )]
    } else {
        Vec::new()
    }
}

/// Contact-plan implications from resilience changes.
fn contact_plan_implications(changes: &[ConfigChange]) -> Vec<String> {
    if changes
        .iter()
        .any(|change| change.class == ChangeClass::Resilience)
    {
        vec![String::from(
            "contact-plan or deep-space changes may invalidate active contact windows",
        )]
    } else {
        Vec::new()
    }
}
