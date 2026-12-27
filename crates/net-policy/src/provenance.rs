// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Policy layer provenance and explain output types.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::bundle::PolicyBundle;
use crate::error::PolicyError;

/// Resolution layer for policy values.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PolicyLayer {
    /// Layer 1: compiled defaults.
    CompiledDefaults,
    /// Layer 2: signed system policy bundle / MDM / GPO.
    SystemPolicy,
    /// Layer 3: per-user configuration.
    UserConfiguration,
    /// Layer 4: ephemeral session overrides.
    SessionOverride,
}

/// One provenance record in the policy resolution chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProvenanceEntry {
    /// Layer that supplied the policy.
    pub layer: PolicyLayer,
    /// Human-readable source identifier.
    pub source: String,
    /// Bundle identifier, if the layer was a bundle.
    pub bundle_id: Option<String>,
    /// Signer DID, if signed.
    pub signer: Option<String>,
}

/// Ordered provenance chain from lowest to highest precedence.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyProvenance {
    /// Ordered provenance entries.
    pub entries: Vec<ProvenanceEntry>,
}

/// Effective value plus the provenance chain that produced it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExplainValue {
    /// Policy key being explained.
    pub key: String,
    /// Effective value rendered as a string.
    pub value: String,
    /// Full provenance chain.
    pub provenance: PolicyProvenance,
}

/// Effective policy after restrict-only layer resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectivePolicy {
    /// Effective merged bundle.
    bundle: PolicyBundle,
    /// Provenance chain.
    provenance: PolicyProvenance,
}

impl EffectivePolicy {
    /// Creates an effective policy from a single base bundle/layer.
    ///
    /// # Errors
    ///
    /// Returns policy validation errors.
    pub fn new(
        bundle: PolicyBundle,
        layer: PolicyLayer,
        source: impl Into<String>,
        signer: Option<String>,
    ) -> Result<Self, PolicyError> {
        bundle.validate()?;
        let entry = ProvenanceEntry {
            layer,
            source: source.into(),
            bundle_id: Some(bundle.bundle_id.clone()),
            signer,
        };
        Ok(Self {
            bundle,
            provenance: PolicyProvenance {
                entries: vec![entry],
            },
        })
    }

    /// Applies a child layer using restrict-only merge.
    ///
    /// # Errors
    ///
    /// Returns validation or [`PolicyError::PolicyLoosened`] errors.
    pub fn apply_layer(
        &self,
        layer: PolicyLayer,
        source: impl Into<String>,
        signer: Option<String>,
        child: &PolicyBundle,
    ) -> Result<Self, PolicyError> {
        let merged = PolicyBundle::merge_restrictive(&self.bundle, child)?;
        let mut entries = self.provenance.entries.clone();
        entries.push(ProvenanceEntry {
            layer,
            source: source.into(),
            bundle_id: Some(child.bundle_id.clone()),
            signer,
        });
        Ok(Self {
            bundle: merged,
            provenance: PolicyProvenance { entries },
        })
    }

    /// Returns the effective bundle.
    #[must_use]
    pub const fn bundle(&self) -> &PolicyBundle {
        &self.bundle
    }

    /// Returns the provenance chain.
    #[must_use]
    pub const fn provenance(&self) -> &PolicyProvenance {
        &self.provenance
    }

    /// Explains the effective suite floor.
    #[must_use]
    pub fn explain_suite_floor(&self) -> ExplainValue {
        ExplainValue {
            key: "suite_floor".into(),
            value: self
                .bundle
                .suite_floor
                .map_or_else(|| "unset".into(), |floor| floor.to_string()),
            provenance: self.provenance.clone(),
        }
    }

    /// Explains the effective maximum duty cycle.
    #[must_use]
    pub fn explain_max_duty_cycle(&self) -> ExplainValue {
        ExplainValue {
            key: "spectrum.max_duty_cycle_permille".into(),
            value: self
                .bundle
                .spectrum
                .as_ref()
                .and_then(|spectrum| spectrum.max_duty_cycle_permille)
                .map_or_else(|| "unset".into(), |duty| duty.to_string()),
            provenance: self.provenance.clone(),
        }
    }
}
