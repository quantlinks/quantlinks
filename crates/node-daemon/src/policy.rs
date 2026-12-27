// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Signed deployment policy enforcement and airtime/regulatory refusal.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use std::fs;
use std::io::Read;
use std::path::Path;

use net_air::RegulatoryProfile;
use net_api::PolicyProvenanceEvent;
use net_config::{ConfigDocument, PresetName, RoutingProfileName};
use net_policy::{PolicyBundle, SignedPolicyBundle};

use crate::error::DaemonError;
use crate::role::{NodeRole, RoleProfile};

/// Maximum serialized signed policy bundle size in bytes.
pub const MAX_SIGNED_POLICY_BUNDLE_BYTES: u64 = 1_048_576;

/// Reads, parses, and verifies one signed policy bundle from a bounded file.
///
/// # Errors
///
/// Returns [`DaemonError::Io`] for unreadable files, or
/// [`DaemonError::InvalidConfig`] / [`DaemonError::PolicyRefused`] for
/// non-regular, oversized, malformed, or invalidly signed bundles.
pub fn load_signed_policy_bundle(path: &Path) -> Result<SignedPolicyBundle, DaemonError> {
    let file = fs::File::open(path).map_err(|error| {
        DaemonError::Io(format!(
            "cannot open policy bundle {}: {error}",
            path.display()
        ))
    })?;
    let metadata = file.metadata().map_err(|error| {
        DaemonError::Io(format!(
            "cannot inspect policy bundle {}: {error}",
            path.display()
        ))
    })?;
    if !metadata.is_file() {
        return Err(DaemonError::InvalidConfig(format!(
            "policy bundle {} must be a regular file",
            path.display()
        )));
    }
    if metadata.len() > MAX_SIGNED_POLICY_BUNDLE_BYTES {
        return Err(DaemonError::InvalidConfig(format!(
            "policy bundle {} exceeds {MAX_SIGNED_POLICY_BUNDLE_BYTES} bytes",
            path.display()
        )));
    }
    let mut bytes = Vec::new();
    let mut bounded = file.take(MAX_SIGNED_POLICY_BUNDLE_BYTES.saturating_add(1));
    bounded.read_to_end(&mut bytes).map_err(|error| {
        DaemonError::Io(format!(
            "cannot read policy bundle {}: {error}",
            path.display()
        ))
    })?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_SIGNED_POLICY_BUNDLE_BYTES {
        return Err(DaemonError::InvalidConfig(format!(
            "policy bundle {} exceeds {MAX_SIGNED_POLICY_BUNDLE_BYTES} bytes",
            path.display()
        )));
    }
    let bundle: SignedPolicyBundle = serde_json::from_slice(&bytes).map_err(|error| {
        DaemonError::InvalidConfig(format!("policy bundle JSON {}: {error}", path.display()))
    })?;
    bundle.verify().map_err(DaemonError::from)?;
    Ok(bundle)
}

/// Result of enforcing signed policy bundles on a configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyEvaluation {
    /// Policy provenance summary for `NodeStatus`.
    pub provenance: Vec<PolicyProvenanceEvent>,
    /// Regulatory profile derived from spectrum policy, when present.
    pub regulatory: Option<RegulatoryProfile>,
    /// Effective merged bundle identifier when bundles were supplied.
    pub bundle_id: Option<String>,
}

/// Verifies and enforces signed deployment policy bundles.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PolicyEnforcer {
    /// Signed bundles applied in supplied order.
    bundles: Vec<SignedPolicyBundle>,
}

impl PolicyEnforcer {
    /// Creates an enforcer from signed bundles.
    #[must_use]
    pub const fn new(bundles: Vec<SignedPolicyBundle>) -> Self {
        Self { bundles }
    }

    /// Verifies and merges bundles, then enforces restrictions on a document.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::PolicyRefused`] for signature/loosening/feature/
    /// suite violations and [`DaemonError::RegulatoryRefused`] when an E0 or
    /// constrained configuration lacks a valid spectrum/regulatory profile.
    pub fn enforce(
        &self,
        role: NodeRole,
        document: &ConfigDocument,
    ) -> Result<PolicyEvaluation, DaemonError> {
        let mut merged: Option<PolicyBundle> = None;
        let mut provenance = Vec::new();
        for signed in &self.bundles {
            signed.verify()?;
            let bundle = signed.bundle().clone();
            merged = Some(match merged {
                None => bundle,
                Some(parent) => PolicyBundle::merge_restrictive(&parent, &bundle)?,
            });
            provenance.push(PolicyProvenanceEvent {
                key: String::from("policy.bundle"),
                value: signed.bundle().bundle_id.clone(),
                layers: vec![format!("signed:{}", signed.issuer())],
            });
        }

        let Some(effective) = merged else {
            Self::require_regulatory(role, document, None)?;
            return Ok(PolicyEvaluation {
                provenance,
                regulatory: None,
                bundle_id: None,
            });
        };

        if let Some(floor) = effective.suite_floor
            && document.crypto.suite_floor < floor
        {
            return Err(DaemonError::PolicyRefused(format!(
                "crypto.suite_floor {} is below policy floor {floor}",
                document.crypto.suite_floor
            )));
        }
        if let Some(features) = &effective.features {
            if let Some(disabled) = &features.disabled_features {
                for feature in disabled {
                    if feature_enabled(document, feature) {
                        return Err(DaemonError::PolicyRefused(format!(
                            "feature {feature} is disabled by policy"
                        )));
                    }
                }
            }
            if let Some(allowed) = &features.allowed_routing_profiles {
                let default_key = document.routing.default_profile.key();
                if !allowed.iter().any(|profile| profile == default_key) {
                    return Err(DaemonError::PolicyRefused(format!(
                        "routing profile {default_key} is not allowed by policy"
                    )));
                }
                for profile in &document.network.allowed_routing_profiles {
                    let key = profile.key();
                    if !allowed.iter().any(|allowed_profile| allowed_profile == key) {
                        return Err(DaemonError::PolicyRefused(format!(
                            "routing profile {key} is not allowed by policy"
                        )));
                    }
                }
            }
        }

        let regulatory = if effective.spectrum.is_some() {
            Some(RegulatoryProfile::from_policy(&effective)?)
        } else {
            None
        };
        Self::require_regulatory(role, document, regulatory.as_ref())?;

        if let Some(floor) = effective.suite_floor {
            provenance.push(PolicyProvenanceEvent {
                key: String::from("crypto.suite_floor"),
                value: floor.to_string(),
                layers: vec![format!("policy:{}", effective.bundle_id)],
            });
        }
        if let Some(spectrum) = &effective.spectrum
            && let Some(duty) = spectrum.max_duty_cycle_permille
        {
            provenance.push(PolicyProvenanceEvent {
                key: String::from("spectrum.max_duty_cycle_permille"),
                value: duty.to_string(),
                layers: vec![format!("policy:{}", effective.bundle_id)],
            });
        }
        Ok(PolicyEvaluation {
            provenance,
            regulatory,
            bundle_id: Some(effective.bundle_id),
        })
    }

    /// Refuses field/constrained configurations without a valid spectrum policy.
    fn require_regulatory(
        role: NodeRole,
        document: &ConfigDocument,
        regulatory: Option<&RegulatoryProfile>,
    ) -> Result<(), DaemonError> {
        let profile = RoleProfile::for_role(role);
        let needs_spectrum = profile.e0_only
            || document.node.preset == PresetName::Field
            || document.routing.default_profile == RoutingProfileName::ConstrainedParcel;
        if !needs_spectrum {
            return Ok(());
        }
        let Some(reg_profile) = regulatory else {
            return Err(DaemonError::RegulatoryRefused(String::from(
                "E0/constrained operation requires a signed spectrum policy bundle",
            )));
        };
        if reg_profile.max_duty_cycle_permille() == 0 {
            return Err(DaemonError::RegulatoryRefused(String::from(
                "spectrum policy disables all transmit duty cycle",
            )));
        }
        Ok(())
    }
}

/// Returns whether a named feature is enabled/used in the config document.
fn feature_enabled(document: &ConfigDocument, feature: &str) -> bool {
    match feature {
        "plugins" => document.plugins.enabled,
        "vpn" => document.vpn.enabled,
        "media" => document.media.ptt_enabled || document.media.video_enabled,
        "video" => document.media.video_enabled,
        "ptt" => document.media.ptt_enabled,
        "dht" => document.network.enable_dht,
        "relay" => document.routing.allow_relay,
        "garlic" => document.routing.allow_garlic,
        "deep-space" => document.resilience.deep_space_mode,
        _ => false,
    }
}
