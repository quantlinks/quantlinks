// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic four-layer configuration resolution with restrict-only policy
//! enforcement and per-key provenance.

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use net_envelope::PresetRequest;
use serde_json::Value;

use crate::error::ConfigError;
use crate::patch::ConfigPatch;
use crate::policy::{ConfigPolicy, SignedConfigPolicy, VerifiedConfigPolicy};
use crate::provenance::{
    ConfigLayer, ConfigProvenanceEntry, CryptoExplainView, ExplainValue, PolicyExplainView,
    ResilienceExplainView,
};
use crate::schema::ConfigDocument;

/// One named system-policy layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigPolicyLayer {
    /// Source label (signed bundle, MDM, GPO, etc.).
    pub source: String,
    /// Signed restrict-only policy.
    pub signed: SignedConfigPolicy,
}

/// One verified system-policy layer retained by the resolver.
#[derive(Debug, Clone, PartialEq, Eq)]
struct VerifiedPolicyLayer {
    /// Source label (policy issuer DID, MDM, GPO, etc.).
    source: String,
    /// Trusted, already-verified signed policy.
    signed: VerifiedConfigPolicy,
}

/// Resolver input layers in precedence order.
#[derive(Debug, Clone)]
pub struct ConfigResolver {
    /// Compiled defaults.
    defaults: ConfigDocument,
    /// Verified system policy layers in application order.
    policies: Vec<VerifiedPolicyLayer>,
    /// User configuration patch.
    user: Option<ConfigPatch>,
    /// Session override patch.
    session: Option<ConfigPatch>,
}

impl ConfigResolver {
    /// Creates a resolver starting from compiled defaults.
    ///
    /// # Errors
    ///
    /// Returns validation errors for the defaults document.
    pub fn new(defaults: ConfigDocument) -> Result<Self, ConfigError> {
        defaults.validate()?;
        Ok(Self {
            defaults,
            policies: Vec::new(),
            user: None,
            session: None,
        })
    }

    /// Adds a signed system policy layer.
    ///
    /// # Errors
    ///
    /// Returns signature/validation errors.
    pub fn with_signed_policy(self, signed: SignedConfigPolicy) -> Result<Self, ConfigError> {
        let source = alloc::format!("system-policy:{}", signed.issuer());
        self.with_named_policy(&source, signed)
    }

    /// Adds a named system policy layer (for example MDM/GPO).
    ///
    /// # Errors
    ///
    /// Returns signature/validation errors.
    pub fn with_named_policy(
        self,
        source: &str,
        signed: SignedConfigPolicy,
    ) -> Result<Self, ConfigError> {
        let verified = VerifiedConfigPolicy::verify(signed)?;
        Ok(self.with_verified_policy(source, verified))
    }

    /// Adds a system policy layer that was already verified by the loader.
    pub(crate) fn with_verified_signed_policy(self, signed: VerifiedConfigPolicy) -> Self {
        let source = alloc::format!("system-policy:{}", signed.issuer());
        self.with_verified_policy(&source, signed)
    }

    /// Adds a named policy layer that already passed signature verification.
    fn with_verified_policy(mut self, source: &str, signed: VerifiedConfigPolicy) -> Self {
        self.policies.push(VerifiedPolicyLayer {
            source: String::from(source),
            signed,
        });
        self
    }

    /// Adds a user configuration patch.
    #[must_use]
    pub fn with_user_patch(mut self, patch: ConfigPatch) -> Self {
        self.user = Some(patch);
        self
    }

    /// Adds a session override patch.
    #[must_use]
    pub fn with_session_patch(mut self, patch: ConfigPatch) -> Self {
        self.session = Some(patch);
        self
    }

    /// Resolves all layers deterministically and returns effective config.
    ///
    /// # Errors
    ///
    /// Returns policy signature/loosening/violation or config validation errors.
    pub fn resolve(&self) -> Result<EffectiveConfig, ConfigError> {
        let mut document = self.defaults.clone();
        let mut policy_entries: BTreeMap<String, Vec<ConfigProvenanceEntry>> = BTreeMap::new();

        let mut effective_policy = ConfigPolicy::default();
        let mut policy_provenance = Vec::new();
        for layer in &self.policies {
            let policy = layer.signed.policy();
            effective_policy = effective_policy.merge_restrictive(policy)?;
            let entry = ConfigProvenanceEntry {
                layer: ConfigLayer::SystemPolicy,
                source: layer.source.clone(),
                detail: Some(layer.signed.issuer().to_string()),
            };
            policy_provenance.push(entry.clone());
            let touched = policy.enforce_on(&mut document)?;
            append_provenance(&mut policy_entries, touched, core::slice::from_ref(&entry));
        }

        if let Some(user) = &self.user {
            let touched = user.apply_to(&mut document)?;
            let entry = ConfigProvenanceEntry {
                layer: ConfigLayer::UserConfiguration,
                source: String::from("user-config"),
                detail: None,
            };
            append_provenance(
                &mut policy_entries,
                touched.clone(),
                core::slice::from_ref(&entry),
            );
            let policy_touched = effective_policy.enforce_on(&mut document)?;
            append_provenance(
                &mut policy_entries,
                overlapping_keys(policy_touched, &touched),
                &policy_provenance,
            );
            document.validate()?;
        }
        if let Some(session) = &self.session {
            let touched = session.apply_to(&mut document)?;
            let entry = ConfigProvenanceEntry {
                layer: ConfigLayer::SessionOverride,
                source: String::from("session-override"),
                detail: None,
            };
            append_provenance(
                &mut policy_entries,
                touched.clone(),
                core::slice::from_ref(&entry),
            );
            let policy_touched = effective_policy.enforce_on(&mut document)?;
            append_provenance(
                &mut policy_entries,
                overlapping_keys(policy_touched, &touched),
                &policy_provenance,
            );
            document.validate()?;
        }
        document.validate()?;

        // Flatten once and reuse the map as the EffectiveConfig cache and as
        // the key set for compiled-default provenance entries.
        let flattened = flatten_document(&document)?;
        let default_entry = ConfigProvenanceEntry {
            layer: ConfigLayer::CompiledDefaults,
            source: String::from("compiled-defaults"),
            detail: None,
        };
        let mut provenance: BTreeMap<String, Vec<ConfigProvenanceEntry>> = BTreeMap::new();
        for key in flattened.keys() {
            provenance.insert(key.clone(), vec![default_entry.clone()]);
        }
        for (key, entries) in policy_entries {
            provenance.entry(key).or_default().extend(entries);
        }

        Ok(EffectiveConfig {
            document,
            policy: effective_policy,
            provenance,
            policy_provenance,
            flattened,
        })
    }
}

/// Effective resolved configuration with provenance and explain views.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveConfig {
    /// Effective document.
    document: ConfigDocument,
    /// Effective merged system policy.
    policy: ConfigPolicy,
    /// Per-key provenance chains.
    provenance: BTreeMap<String, Vec<ConfigProvenanceEntry>>,
    /// Policy-layer provenance.
    policy_provenance: Vec<ConfigProvenanceEntry>,
    /// Cached flattened key/value view of the effective document.
    flattened: BTreeMap<String, String>,
}

impl EffectiveConfig {
    /// Returns the effective document.
    #[must_use]
    pub const fn document(&self) -> &ConfigDocument {
        &self.document
    }

    /// Returns the effective system policy.
    #[must_use]
    pub const fn policy(&self) -> &ConfigPolicy {
        &self.policy
    }

    /// Returns all per-key provenance chains.
    #[must_use]
    pub const fn provenance(&self) -> &BTreeMap<String, Vec<ConfigProvenanceEntry>> {
        &self.provenance
    }

    /// Returns flattened effective key/value pairs.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::Serialization`] when the document cannot be encoded.
    pub fn flattened(&self) -> Result<BTreeMap<String, String>, ConfigError> {
        Ok(self.flattened.clone())
    }

    /// Returns the cached flattened map without cloning.
    pub(crate) const fn flattened_map(&self) -> &BTreeMap<String, String> {
        &self.flattened
    }

    /// Explains one key with effective value and provenance chain.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::Serialization`] when the document cannot be encoded.
    pub fn explain(&self, key: &str) -> Result<Option<ExplainValue>, ConfigError> {
        let Some(value) = self.flattened.get(key).cloned() else {
            return Ok(None);
        };
        let chain = self.provenance.get(key).cloned().unwrap_or_default();
        Ok(Some(ExplainValue {
            key: String::from(key),
            value,
            provenance: chain,
        }))
    }

    /// Returns a separate policy explain view.
    #[must_use]
    pub fn explain_policy(&self) -> PolicyExplainView {
        PolicyExplainView {
            policy: self.policy.clone(),
            provenance: self.policy_provenance.clone(),
        }
    }

    /// Returns a separate crypto status explain view.
    #[must_use]
    pub fn explain_crypto(&self) -> CryptoExplainView {
        CryptoExplainView {
            suite_floor: self.explain_or_default("crypto.suite_floor"),
            require_post_quantum: self.explain_or_default("crypto.require_post_quantum"),
            rotation_months: self.explain_or_default("crypto.rotation_months"),
        }
    }

    /// Returns a separate resilience explain view.
    #[must_use]
    pub fn explain_resilience(&self) -> ResilienceExplainView {
        ResilienceExplainView {
            deep_space_mode: self.explain_or_default("resilience.deep_space_mode"),
            contact_plan_id: self.explain_or_default("resilience.contact_plan_id"),
            max_rtt_ms: self.explain_or_default("resilience.max_rtt_ms"),
        }
    }

    /// Resolves the effective intent preset request.
    ///
    /// # Errors
    ///
    /// Returns preset/envelope validation errors.
    pub fn resolve_preset_request(&self) -> Result<PresetRequest, ConfigError> {
        self.document.resolve_preset_request()
    }

    /// Explains a key that is always present in the document.
    fn explain_or_default(&self, key: &str) -> ExplainValue {
        self.explain(key)
            .ok()
            .flatten()
            .unwrap_or_else(|| ExplainValue {
                key: String::from(key),
                value: String::from("null"),
                provenance: Vec::new(),
            })
    }
}

/// Appends provenance entries for each touched key.
fn append_provenance(
    provenance: &mut BTreeMap<String, Vec<ConfigProvenanceEntry>>,
    keys: Vec<String>,
    entries: &[ConfigProvenanceEntry],
) {
    for key in keys {
        provenance
            .entry(key)
            .or_default()
            .extend(entries.iter().cloned());
    }
}

/// Returns policy-touched keys that the preceding patch also wrote.
fn overlapping_keys(policy_touched: Vec<String>, patch_touched: &[String]) -> Vec<String> {
    policy_touched
        .into_iter()
        .filter(|key| patch_touched.iter().any(|patched| patched == key))
        .collect()
}

/// Flattens a document to dotted key paths with JSON-rendered values.
///
/// # Errors
///
/// Returns [`ConfigError::Serialization`] when the document cannot be encoded.
pub fn flatten_document(
    document: &ConfigDocument,
) -> Result<BTreeMap<String, String>, ConfigError> {
    let mut out = BTreeMap::new();
    let value = serde_json::to_value(document)
        .map_err(|error| ConfigError::Serialization(error.to_string()))?;
    flatten_value("", &value, &mut out);
    Ok(out)
}

/// Recursively flattens JSON objects into dotted keys.
fn flatten_value(prefix: &str, value: &Value, out: &mut BTreeMap<String, String>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                let path = if prefix.is_empty() {
                    key.clone()
                } else {
                    alloc::format!("{prefix}.{key}")
                };
                flatten_value(&path, child, out);
            }
        }
        other => {
            let rendered = match other {
                Value::String(text) => text.clone(),
                Value::Null => String::from("null"),
                scalar => scalar.to_string(),
            };
            let _previous = out.insert(String::from(prefix), rendered);
        }
    }
}
