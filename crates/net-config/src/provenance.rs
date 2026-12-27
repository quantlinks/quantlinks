// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Provenance chain, explain views, and layer ordering.

use alloc::string::String;
use alloc::vec::Vec;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::policy::ConfigPolicy;

/// Configuration resolution layer, in precedence order.
#[non_exhaustive]
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ConfigLayer {
    /// Layer 1: compiled defaults.
    CompiledDefaults,
    /// Layer 2: signed system policy / MDM / GPO.
    SystemPolicy,
    /// Layer 3: user config.
    UserConfiguration,
    /// Layer 4: session overrides.
    SessionOverride,
}

impl ConfigLayer {
    /// Returns the layer name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::CompiledDefaults => "compiled_defaults",
            Self::SystemPolicy => "system_policy",
            Self::UserConfiguration => "user_configuration",
            Self::SessionOverride => "session_override",
        }
    }
}

/// One provenance record in a key's chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfigProvenanceEntry {
    /// Layer that contributed.
    pub layer: ConfigLayer,
    /// Human-readable source identifier.
    pub source: String,
    /// Optional policy issuer or detail.
    pub detail: Option<String>,
}

/// Effective value plus complete provenance chain for one key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExplainValue {
    /// Dotted key path.
    pub key: String,
    /// Effective value rendered as JSON/string.
    pub value: String,
    /// Ordered provenance chain from lowest to highest precedence.
    pub provenance: Vec<ConfigProvenanceEntry>,
}

/// Separate policy explain view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyExplainView {
    /// Effective merged policy.
    pub policy: ConfigPolicy,
    /// Policy-layer provenance entries.
    pub provenance: Vec<ConfigProvenanceEntry>,
}

/// Separate crypto status explain view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CryptoExplainView {
    /// Effective suite floor.
    pub suite_floor: ExplainValue,
    /// Effective post-quantum requirement.
    pub require_post_quantum: ExplainValue,
    /// Effective rotation interval.
    pub rotation_months: ExplainValue,
}

/// Separate resilience explain view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResilienceExplainView {
    /// Effective deep-space mode.
    pub deep_space_mode: ExplainValue,
    /// Effective contact-plan id.
    pub contact_plan_id: ExplainValue,
    /// Effective max RTT.
    pub max_rtt_ms: ExplainValue,
}
