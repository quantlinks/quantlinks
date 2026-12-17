//! `PolicyBundle` schema, validation, and restrict-only merge rules.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::PolicyError;

/// Current `PolicyBundle` schema version.
pub const POLICY_BUNDLE_VERSION: u32 = 1;
/// Maximum spectrum duty cycle in permille (1000 = 100%).
pub const MAX_DUTY_CYCLE_PERMILLE: u16 = 1000;

/// Signed, versioned deployment `PolicyBundle`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PolicyBundle {
    /// Schema version (must be 1).
    pub version: u32,
    /// Unique bundle identifier.
    pub bundle_id: String,
    /// Constraint class name (for example `restricted-egress`).
    pub constraint_class: Option<String>,
    /// Spectrum constraints.
    pub spectrum: Option<SpectrumPolicy>,
    /// Data residency constraints.
    pub residency: Option<ResidencyPolicy>,
    /// Feature and routing-profile constraints.
    pub features: Option<FeaturePolicy>,
    /// Distribution and update constraints.
    pub distribution: Option<DistributionPolicy>,
    /// Locale constraints.
    pub locale: Option<LocalePolicy>,
    /// Minimum suite ID; bundles may only raise the global floor.
    pub suite_floor: Option<u16>,
}

impl Default for PolicyBundle {
    fn default() -> Self {
        Self {
            version: POLICY_BUNDLE_VERSION,
            bundle_id: String::new(),
            constraint_class: None,
            spectrum: None,
            residency: None,
            features: None,
            distribution: None,
            locale: None,
            suite_floor: None,
        }
    }
}

/// Spectrum, duty-cycle, dwell-time, LBT, and channel-width constraints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default, deny_unknown_fields)]
pub struct SpectrumPolicy {
    /// Allowed band identifiers (data, not country branches).
    pub allowed_bands: Option<Vec<String>>,
    /// Maximum duty cycle in permille (1000 = 100%).
    pub max_duty_cycle_permille: Option<u16>,
    /// Maximum dwell time in milliseconds.
    pub max_dwell_time_ms: Option<u32>,
    /// Maximum transmit power in dBm.
    pub max_tx_power_dbm: Option<i16>,
    /// Whether listen-before-talk is mandatory.
    pub lbt_required: Option<bool>,
    /// Maximum channel width in kHz.
    pub max_channel_width_khz: Option<u32>,
}

/// Data residency constraints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default, deny_unknown_fields)]
pub struct ResidencyPolicy {
    /// Allowed storage/relay regions.
    pub allowed_regions: Option<Vec<String>>,
    /// Data classes restricted from leaving allowed regions.
    pub restricted_data_classes: Option<Vec<String>>,
}

/// Feature and routing-profile constraints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default, deny_unknown_fields)]
pub struct FeaturePolicy {
    /// Explicitly enabled feature identifiers.
    pub enabled_features: Option<Vec<String>>,
    /// Features denied by policy.
    pub disabled_features: Option<Vec<String>>,
    /// Allowed routing profile identifiers.
    pub allowed_routing_profiles: Option<Vec<String>>,
}

/// Distribution and update constraints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default, deny_unknown_fields)]
pub struct DistributionPolicy {
    /// Allowed update channels.
    pub update_channels: Option<Vec<String>>,
    /// Allowed mirror identifiers.
    pub mirrors: Option<Vec<String>>,
    /// Legal notice identifiers to ship.
    pub legal_notices: Option<Vec<String>>,
}

/// Locale, language, and formatting constraints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default, deny_unknown_fields)]
pub struct LocalePolicy {
    /// Allowed language tags.
    pub allowed_languages: Option<Vec<String>>,
    /// Default language tag.
    pub default_language: Option<String>,
    /// Fallback language chain.
    pub fallback_languages: Option<Vec<String>>,
    /// Default time zone identifier.
    pub time_zone: Option<String>,
    /// Preferred unit system identifier.
    pub units: Option<String>,
}

/// Validates that a required string is non-empty.
fn validate_nonempty(value: &str, field: &'static str) -> Result<(), PolicyError> {
    if value.trim().is_empty() {
        return Err(PolicyError::InvalidBundle(field));
    }
    Ok(())
}

#[allow(
    clippy::ref_option,
    reason = "call sites pass schema struct fields directly"
)]
/// Validates that a string list contains no empty entries.
fn validate_list(values: &Option<Vec<String>>, field: &'static str) -> Result<(), PolicyError> {
    if let Some(items) = values {
        for item in items {
            if item.trim().is_empty() {
                return Err(PolicyError::InvalidBundle(field));
            }
        }
    }
    Ok(())
}

impl PolicyBundle {
    /// Validates schema version and field constraints.
    ///
    /// # Errors
    ///
    /// Returns [`PolicyError::UnsupportedVersion`] or
    /// [`PolicyError::InvalidBundle`] when validation fails.
    pub fn validate(&self) -> Result<(), PolicyError> {
        if self.version != POLICY_BUNDLE_VERSION {
            return Err(PolicyError::UnsupportedVersion(self.version));
        }
        validate_nonempty(&self.bundle_id, "bundle_id")?;
        if let Some(class) = &self.constraint_class {
            validate_nonempty(class, "constraint_class")?;
        }
        if self.suite_floor == Some(0) {
            return Err(PolicyError::InvalidBundle("suite_floor must be non-zero"));
        }
        if let Some(spectrum) = &self.spectrum {
            validate_list(&spectrum.allowed_bands, "spectrum.allowed_bands")?;
            if let Some(duty) = spectrum.max_duty_cycle_permille
                && duty > MAX_DUTY_CYCLE_PERMILLE
            {
                return Err(PolicyError::InvalidBundle(
                    "spectrum.max_duty_cycle_permille exceeds 1000",
                ));
            }
            if spectrum.max_dwell_time_ms == Some(0) {
                return Err(PolicyError::InvalidBundle(
                    "spectrum.max_dwell_time_ms must be non-zero",
                ));
            }
            if spectrum.max_channel_width_khz == Some(0) {
                return Err(PolicyError::InvalidBundle(
                    "spectrum.max_channel_width_khz must be non-zero",
                ));
            }
        }
        if let Some(residency) = &self.residency {
            validate_list(&residency.allowed_regions, "residency.allowed_regions")?;
            validate_list(
                &residency.restricted_data_classes,
                "residency.restricted_data_classes",
            )?;
        }
        if let Some(features) = &self.features {
            validate_list(&features.enabled_features, "features.enabled_features")?;
            validate_list(&features.disabled_features, "features.disabled_features")?;
            validate_list(
                &features.allowed_routing_profiles,
                "features.allowed_routing_profiles",
            )?;
            if let (Some(enabled), Some(disabled)) =
                (&features.enabled_features, &features.disabled_features)
                && enabled.iter().any(|item| disabled.contains(item))
            {
                return Err(PolicyError::InvalidBundle(
                    "feature cannot be both enabled and disabled",
                ));
            }
        }
        if let Some(distribution) = &self.distribution {
            validate_list(
                &distribution.update_channels,
                "distribution.update_channels",
            )?;
            validate_list(&distribution.mirrors, "distribution.mirrors")?;
            validate_list(&distribution.legal_notices, "distribution.legal_notices")?;
        }
        if let Some(locale) = &self.locale {
            validate_list(&locale.allowed_languages, "locale.allowed_languages")?;
            validate_list(&locale.fallback_languages, "locale.fallback_languages")?;
            if let Some(default) = &locale.default_language {
                validate_nonempty(default, "locale.default_language")?;
                if let Some(allowed) = &locale.allowed_languages
                    && !allowed.contains(default)
                {
                    return Err(PolicyError::InvalidBundle(
                        "locale.default_language is not in allowed_languages",
                    ));
                }
            }
            if let Some(tz) = &locale.time_zone {
                validate_nonempty(tz, "locale.time_zone")?;
            }
            if let Some(units) = &locale.units {
                validate_nonempty(units, "locale.units")?;
            }
        }
        Ok(())
    }
}

/// Merges an upper scalar bound where smaller is stricter.
fn merge_max_bound<T: Ord + Copy>(
    parent: Option<T>,
    child: Option<T>,
    field: &'static str,
) -> Result<Option<T>, PolicyError> {
    match (parent, child) {
        (None, None) => Ok(None),
        (Some(p), None) => Ok(Some(p)),
        (None, Some(c)) => Ok(Some(c)),
        (Some(p), Some(c)) => {
            if c > p {
                Err(PolicyError::PolicyLoosened(field))
            } else {
                Ok(Some(c))
            }
        }
    }
}

/// Merges a boolean where `true` is stricter.
fn merge_required_bool(
    parent: Option<bool>,
    child: Option<bool>,
    field: &'static str,
) -> Result<Option<bool>, PolicyError> {
    if parent == Some(true) && child == Some(false) {
        return Err(PolicyError::PolicyLoosened(field));
    }
    let effective = if parent == Some(true) || child == Some(true) {
        Some(true)
    } else if parent.is_some() || child.is_some() {
        Some(false)
    } else {
        None
    };
    Ok(effective)
}

#[allow(
    clippy::ref_option,
    reason = "call sites pass schema struct fields directly"
)]
/// Merges an allow-list where the child must be a subset of the parent.
fn merge_allow_list(
    parent: &Option<Vec<String>>,
    child: &Option<Vec<String>>,
    field: &'static str,
) -> Result<Option<Vec<String>>, PolicyError> {
    match (parent, child) {
        (None, None) => Ok(None),
        (Some(p), None) => Ok(Some(p.clone())),
        (None, Some(c)) => Ok(Some(c.clone())),
        (Some(p), Some(c)) => {
            if c.iter().any(|item| !p.contains(item)) {
                Err(PolicyError::PolicyLoosened(field))
            } else {
                Ok(Some(c.clone()))
            }
        }
    }
}

/// Merges a deny-list where the child must retain all parent denials.
#[allow(
    clippy::ref_option,
    reason = "call sites pass schema struct fields directly"
)]
/// Merges a deny-list where the child must retain all parent denials.
fn merge_deny_list(
    parent: &Option<Vec<String>>,
    child: &Option<Vec<String>>,
    field: &'static str,
) -> Result<Option<Vec<String>>, PolicyError> {
    match (parent, child) {
        (None, None) => Ok(None),
        (Some(p), None) => Ok(Some(p.clone())),
        (None, Some(c)) => Ok(Some(c.clone())),
        (Some(p), Some(c)) => {
            if p.iter().any(|item| !c.contains(item)) {
                Err(PolicyError::PolicyLoosened(field))
            } else {
                Ok(Some(c.clone()))
            }
        }
    }
}

/// Merges a scalar option where the child may not change a parent-set value.
#[allow(
    clippy::ref_option,
    reason = "call sites pass schema struct fields directly"
)]
/// Merges a scalar option where the child may not change a parent-set value.
fn merge_fixed_string(
    parent: &Option<String>,
    child: &Option<String>,
    field: &'static str,
) -> Result<Option<String>, PolicyError> {
    match (parent, child) {
        (None, None) => Ok(None),
        (Some(p), None) => Ok(Some(p.clone())),
        (None, Some(c)) => Ok(Some(c.clone())),
        (Some(p), Some(c)) => {
            if p == c {
                Ok(Some(c.clone()))
            } else {
                Err(PolicyError::PolicyLoosened(field))
            }
        }
    }
}

/// Merges two optional nested sections when both are present.
fn merge_section<T: Clone>(
    parent: Option<&T>,
    child: Option<&T>,
    merge: impl FnOnce(&T, &T) -> Result<T, PolicyError>,
) -> Result<Option<T>, PolicyError> {
    match (parent, child) {
        (None, None) => Ok(None),
        (Some(p), None) => Ok(Some(p.clone())),
        (None, Some(c)) => Ok(Some(c.clone())),
        (Some(p), Some(c)) => Ok(Some(merge(p, c)?)),
    }
}

/// Merges spectrum restrictions.
fn merge_spectrum(
    parent: &SpectrumPolicy,
    child: &SpectrumPolicy,
) -> Result<SpectrumPolicy, PolicyError> {
    Ok(SpectrumPolicy {
        allowed_bands: merge_allow_list(
            &parent.allowed_bands,
            &child.allowed_bands,
            "spectrum.allowed_bands",
        )?,
        max_duty_cycle_permille: merge_max_bound(
            parent.max_duty_cycle_permille,
            child.max_duty_cycle_permille,
            "spectrum.max_duty_cycle_permille",
        )?,
        max_dwell_time_ms: merge_max_bound(
            parent.max_dwell_time_ms,
            child.max_dwell_time_ms,
            "spectrum.max_dwell_time_ms",
        )?,
        max_tx_power_dbm: merge_max_bound(
            parent.max_tx_power_dbm,
            child.max_tx_power_dbm,
            "spectrum.max_tx_power_dbm",
        )?,
        lbt_required: merge_required_bool(
            parent.lbt_required,
            child.lbt_required,
            "spectrum.lbt_required",
        )?,
        max_channel_width_khz: merge_max_bound(
            parent.max_channel_width_khz,
            child.max_channel_width_khz,
            "spectrum.max_channel_width_khz",
        )?,
    })
}

/// Merges residency restrictions.
fn merge_residency(
    parent: &ResidencyPolicy,
    child: &ResidencyPolicy,
) -> Result<ResidencyPolicy, PolicyError> {
    Ok(ResidencyPolicy {
        allowed_regions: merge_allow_list(
            &parent.allowed_regions,
            &child.allowed_regions,
            "residency.allowed_regions",
        )?,
        restricted_data_classes: merge_deny_list(
            &parent.restricted_data_classes,
            &child.restricted_data_classes,
            "residency.restricted_data_classes",
        )?,
    })
}

/// Merges feature restrictions.
fn merge_features(
    parent: &FeaturePolicy,
    child: &FeaturePolicy,
) -> Result<FeaturePolicy, PolicyError> {
    Ok(FeaturePolicy {
        enabled_features: merge_allow_list(
            &parent.enabled_features,
            &child.enabled_features,
            "features.enabled_features",
        )?,
        disabled_features: merge_deny_list(
            &parent.disabled_features,
            &child.disabled_features,
            "features.disabled_features",
        )?,
        allowed_routing_profiles: merge_allow_list(
            &parent.allowed_routing_profiles,
            &child.allowed_routing_profiles,
            "features.allowed_routing_profiles",
        )?,
    })
}

/// Merges distribution restrictions.
fn merge_distribution(
    parent: &DistributionPolicy,
    child: &DistributionPolicy,
) -> Result<DistributionPolicy, PolicyError> {
    Ok(DistributionPolicy {
        update_channels: merge_allow_list(
            &parent.update_channels,
            &child.update_channels,
            "distribution.update_channels",
        )?,
        mirrors: merge_allow_list(&parent.mirrors, &child.mirrors, "distribution.mirrors")?,
        legal_notices: merge_deny_list(
            &parent.legal_notices,
            &child.legal_notices,
            "distribution.legal_notices",
        )?,
    })
}

/// Merges locale restrictions.
fn merge_locale(parent: &LocalePolicy, child: &LocalePolicy) -> Result<LocalePolicy, PolicyError> {
    Ok(LocalePolicy {
        allowed_languages: merge_allow_list(
            &parent.allowed_languages,
            &child.allowed_languages,
            "locale.allowed_languages",
        )?,
        default_language: merge_fixed_string(
            &parent.default_language,
            &child.default_language,
            "locale.default_language",
        )?,
        fallback_languages: merge_allow_list(
            &parent.fallback_languages,
            &child.fallback_languages,
            "locale.fallback_languages",
        )?,
        time_zone: merge_fixed_string(&parent.time_zone, &child.time_zone, "locale.time_zone")?,
        units: merge_fixed_string(&parent.units, &child.units, "locale.units")?,
    })
}

impl PolicyBundle {
    /// Merges a child layer over a parent layer using restrict-only rules.
    ///
    /// The child may narrow allow-lists, tighten numeric bounds, add deny-list
    /// entries, and raise (never lower) the suite floor. Attempts to loosen a
    /// parent restriction return [`PolicyError::PolicyLoosened`].
    ///
    /// # Errors
    ///
    /// Returns [`PolicyError::InvalidBundle`] if either bundle is invalid, or
    /// [`PolicyError::PolicyLoosened`] if the child loosens a parent field.
    pub fn merge_restrictive(parent: &Self, child: &Self) -> Result<Self, PolicyError> {
        parent.validate()?;
        child.validate()?;
        let suite_floor = match (parent.suite_floor, child.suite_floor) {
            (None, None) => None,
            (Some(p), None) => Some(p),
            (None, Some(c)) => Some(c),
            (Some(p), Some(c)) => {
                if c < p {
                    return Err(PolicyError::PolicyLoosened("suite_floor"));
                }
                Some(c)
            }
        };
        let bundle_id = if parent.bundle_id == child.bundle_id {
            parent.bundle_id.clone()
        } else {
            format!("{}+{}", parent.bundle_id, child.bundle_id)
        };
        let effective = Self {
            version: parent.version,
            bundle_id,
            constraint_class: child
                .constraint_class
                .clone()
                .or_else(|| parent.constraint_class.clone()),
            spectrum: merge_section(
                parent.spectrum.as_ref(),
                child.spectrum.as_ref(),
                merge_spectrum,
            )?,
            residency: merge_section(
                parent.residency.as_ref(),
                child.residency.as_ref(),
                merge_residency,
            )?,
            features: merge_section(
                parent.features.as_ref(),
                child.features.as_ref(),
                merge_features,
            )?,
            distribution: merge_section(
                parent.distribution.as_ref(),
                child.distribution.as_ref(),
                merge_distribution,
            )?,
            locale: merge_section(parent.locale.as_ref(), child.locale.as_ref(), merge_locale)?,
            suite_floor,
        };
        effective.validate()?;
        Ok(effective)
    }
}
