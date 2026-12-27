// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Wire-cost declarations, E0/E3 budget baseline, and regression checking.

use serde::{Deserialize, Serialize};

use crate::envelope::Envelope;
use crate::error::EnvelopeError;

/// Accounting scope for a wire-cost budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CostScope {
    /// Bytes added to every E0 message.
    PerMessage,
    /// Bytes added to an E3 flow.
    PerFlow,
}

/// One declared per-envelope byte budget.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireCost {
    /// Feature or field name.
    feature: String,
    /// Envelope the budget applies to.
    envelope: Envelope,
    /// Per-message or per-flow scope.
    scope: CostScope,
    /// Byte budget.
    bytes: u64,
}

impl WireCost {
    /// Creates a wire-cost declaration.
    #[must_use]
    pub fn new(
        feature: impl Into<String>,
        envelope: Envelope,
        scope: CostScope,
        bytes: u64,
    ) -> Self {
        Self {
            feature: feature.into(),
            envelope,
            scope,
            bytes,
        }
    }

    /// Returns the feature name.
    #[must_use]
    pub fn feature(&self) -> &str {
        &self.feature
    }

    /// Returns the envelope.
    #[must_use]
    pub const fn envelope(&self) -> Envelope {
        self.envelope
    }

    /// Returns the accounting scope.
    #[must_use]
    pub const fn scope(&self) -> CostScope {
        self.scope
    }

    /// Returns the byte budget.
    #[must_use]
    pub const fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Returns whether this declaration matches another by identity.
    #[must_use]
    pub fn same_key(&self, other: &Self) -> bool {
        self.feature == other.feature
            && self.envelope == other.envelope
            && self.scope == other.scope
    }
}

/// Returns the current compiled wire-cost declarations.
///
/// The E0 entries bound every per-message overhead field; the E3 entries bound
/// per-flow header/binding/window budgets. CI compares this list with
/// `budgets/baseline.json` and fails on any increase.
#[must_use]
pub fn baseline_costs() -> Vec<WireCost> {
    vec![
        WireCost::new("parcel_header", Envelope::E0, CostScope::PerMessage, 24),
        WireCost::new("parcel_schc_header", Envelope::E0, CostScope::PerMessage, 6),
        WireCost::new("raptorq_symbol_id", Envelope::E0, CostScope::PerMessage, 4),
        WireCost::new("ratchet_counter", Envelope::E0, CostScope::PerMessage, 2),
        WireCost::new("aead_tag", Envelope::E0, CostScope::PerMessage, 16),
        WireCost::new("short_handle", Envelope::E0, CostScope::PerMessage, 8),
        WireCost::new("node_id_dag", Envelope::E0, CostScope::PerMessage, 4),
        WireCost::new("service_id", Envelope::E0, CostScope::PerMessage, 2),
        WireCost::new("grant_handle", Envelope::E0, CostScope::PerMessage, 8),
        WireCost::new("grant_mac", Envelope::E0, CostScope::PerMessage, 8),
        WireCost::new("flow_quic_cid", Envelope::E3, CostScope::PerFlow, 8),
        WireCost::new(
            "flow_tls_exporter_binding",
            Envelope::E3,
            CostScope::PerFlow,
            48,
        ),
        WireCost::new("flow_path_id", Envelope::E3, CostScope::PerFlow, 4),
        WireCost::new(
            "flow_stream_window_bytes",
            Envelope::E3,
            CostScope::PerFlow,
            16_777_216,
        ),
    ]
}

/// Compares current wire costs with a baseline, failing on any increase.
///
/// # Errors
///
/// Returns [`EnvelopeError::BudgetExceeded`] for the first regression found.
pub fn check_budgets(current: &[WireCost], baseline: &[WireCost]) -> Result<(), EnvelopeError> {
    for cost in current {
        if let Some(base) = baseline.iter().find(|entry| entry.same_key(cost))
            && cost.bytes > base.bytes
        {
            return Err(EnvelopeError::BudgetExceeded {
                feature: cost.feature.clone(),
                envelope: cost.envelope.name().to_string(),
                baseline_bytes: base.bytes,
                current_bytes: cost.bytes,
            });
        }
    }
    Ok(())
}

/// Parses a budget baseline JSON document.
///
/// # Errors
///
/// Returns [`EnvelopeError::InvalidBudgetBaseline`] or
/// [`EnvelopeError::Serialization`] for malformed or unsupported input.
pub fn parse_baseline(json: &str) -> Result<Vec<WireCost>, EnvelopeError> {
    let costs: Vec<WireCost> = serde_json::from_str(json)
        .map_err(|error| EnvelopeError::Serialization(error.to_string()))?;
    if costs.is_empty() {
        return Err(EnvelopeError::InvalidBudgetBaseline("baseline is empty"));
    }
    for cost in &costs {
        let scope_ok = match cost.scope {
            CostScope::PerMessage => cost.envelope == Envelope::E0,
            CostScope::PerFlow => cost.envelope == Envelope::E3,
        };
        if !scope_ok {
            return Err(EnvelopeError::InvalidBudgetBaseline(
                "budget scope is not E0 per-message or E3 per-flow",
            ));
        }
    }
    Ok(costs)
}
