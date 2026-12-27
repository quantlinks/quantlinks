// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Tests for `PolicyBundle` validation, restrict-only merge, signing, and provenance.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::doc_markdown,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::redundant_clone,
    clippy::semicolon_if_nothing_returned,
    clippy::shadow_reuse,
    clippy::shadow_unrelated,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::type_complexity,
    clippy::unnested_or_patterns,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic policy fixtures"
)]

use net_crypto::identity::identity_from_seed;
use net_policy::{
    DistributionPolicy, EffectivePolicy, FeaturePolicy, LocalePolicy, PolicyBundle, PolicyError,
    PolicyLayer, REFERENCE_CONSTRAINT_CLASSES, ResidencyPolicy, SignedPolicyBundle, SpectrumPolicy,
};

fn base_bundle() -> PolicyBundle {
    PolicyBundle {
        version: 1,
        bundle_id: "base".into(),
        constraint_class: Some("test".into()),
        spectrum: Some(SpectrumPolicy {
            allowed_bands: Some(vec!["band-a".into(), "band-b".into()]),
            max_duty_cycle_permille: Some(500),
            max_dwell_time_ms: Some(4000),
            max_tx_power_dbm: Some(20),
            lbt_required: Some(true),
            max_channel_width_khz: Some(250),
        }),
        residency: Some(ResidencyPolicy {
            allowed_regions: Some(vec!["region-a".into(), "region-b".into()]),
            restricted_data_classes: Some(vec!["identity".into()]),
        }),
        features: Some(FeaturePolicy {
            enabled_features: Some(vec!["chat".into(), "files".into()]),
            disabled_features: Some(vec!["plugin_runtime".into()]),
            allowed_routing_profiles: Some(vec!["direct".into(), "mesh".into()]),
        }),
        distribution: Some(DistributionPolicy {
            update_channels: Some(vec!["stable".into(), "beta".into()]),
            mirrors: Some(vec!["mirror-a".into(), "mirror-b".into()]),
            legal_notices: Some(vec!["notice-a".into()]),
        }),
        locale: Some(LocalePolicy {
            allowed_languages: Some(vec!["en".into(), "fr".into()]),
            default_language: Some("en".into()),
            fallback_languages: Some(vec!["en".into(), "fr".into()]),
            time_zone: Some("UTC".into()),
            units: Some("metric".into()),
        }),
        suite_floor: Some(1),
    }
}

fn narrowed_bundle() -> PolicyBundle {
    PolicyBundle {
        version: 1,
        bundle_id: "child".into(),
        constraint_class: None,
        spectrum: Some(SpectrumPolicy {
            allowed_bands: Some(vec!["band-a".into()]),
            max_duty_cycle_permille: Some(100),
            max_dwell_time_ms: Some(2000),
            max_tx_power_dbm: Some(10),
            lbt_required: Some(true),
            max_channel_width_khz: Some(125),
        }),
        residency: Some(ResidencyPolicy {
            allowed_regions: Some(vec!["region-a".into()]),
            restricted_data_classes: Some(vec!["identity".into(), "messages".into()]),
        }),
        features: Some(FeaturePolicy {
            enabled_features: Some(vec!["chat".into()]),
            disabled_features: Some(vec!["plugin_runtime".into(), "dht".into()]),
            allowed_routing_profiles: Some(vec!["direct".into()]),
        }),
        distribution: Some(DistributionPolicy {
            update_channels: Some(vec!["stable".into()]),
            mirrors: Some(vec!["mirror-a".into()]),
            legal_notices: Some(vec!["notice-a".into(), "notice-b".into()]),
        }),
        locale: Some(LocalePolicy {
            allowed_languages: Some(vec!["en".into()]),
            default_language: Some("en".into()),
            fallback_languages: Some(vec!["en".into()]),
            time_zone: Some("UTC".into()),
            units: Some("metric".into()),
        }),
        suite_floor: Some(2),
    }
}

#[test]
fn reference_bundles_parse_validate_and_have_schema() {
    for class in REFERENCE_CONSTRAINT_CLASSES {
        let bundle = net_policy::reference_bundle(class).unwrap();
        assert_eq!(bundle.version, 1);
        assert_eq!(bundle.constraint_class.as_deref(), Some(*class));
        bundle.validate().unwrap();
        assert!(net_policy::reference_bundle_json(class).is_some());
        // Reference bundles are named by constraint class, not by a country table.
        assert!(class.chars().all(|c| c.is_ascii_lowercase() || c == '-'));
    }
    assert!(matches!(
        net_policy::reference_bundle("unknown-class"),
        Err(PolicyError::InvalidBundle(_))
    ));
    let schema = serde_json::to_value(schemars::schema_for!(PolicyBundle)).unwrap();
    let properties = schema.get("properties").unwrap();
    assert!(properties.get("version").is_some());
    assert!(properties.get("spectrum").is_some());
    assert!(properties.get("suite_floor").is_some());
    assert!(properties.get("crypto").is_none());

    // Unknown fields are rejected (strict parser).
    let bad = r#"{"version":1,"bundle_id":"x","unknown":true}"#;
    assert!(serde_json::from_str::<PolicyBundle>(bad).is_err());
}

#[test]
fn bundle_validation_rejects_invalid_values() {
    let mut bundle = base_bundle();
    bundle.version = 2;
    assert_eq!(bundle.validate(), Err(PolicyError::UnsupportedVersion(2)));
    bundle.version = 1;
    bundle.bundle_id.clear();
    assert!(matches!(
        bundle.validate(),
        Err(PolicyError::InvalidBundle(_))
    ));
    bundle.bundle_id = "x".into();
    bundle.suite_floor = Some(0);
    assert!(matches!(
        bundle.validate(),
        Err(PolicyError::InvalidBundle(_))
    ));
    bundle.suite_floor = Some(1);
    bundle.spectrum.as_mut().unwrap().max_duty_cycle_permille = Some(1001);
    assert!(matches!(
        bundle.validate(),
        Err(PolicyError::InvalidBundle(_))
    ));
    let mut bundle = base_bundle();
    bundle.spectrum.as_mut().unwrap().max_duty_cycle_permille = Some(1000);
    bundle.spectrum.as_mut().unwrap().max_dwell_time_ms = Some(0);
    assert!(matches!(
        bundle.validate(),
        Err(PolicyError::InvalidBundle(_))
    ));
    let mut bundle = base_bundle();
    bundle.features.as_mut().unwrap().disabled_features = Some(vec!["chat".into()]);
    assert!(matches!(
        bundle.validate(),
        Err(PolicyError::InvalidBundle(_))
    ));
    let mut bundle = base_bundle();
    bundle.locale.as_mut().unwrap().allowed_languages = Some(vec!["fr".into()]);
    assert!(matches!(
        bundle.validate(),
        Err(PolicyError::InvalidBundle(_))
    ));
}

#[test]
fn merge_is_restrict_only_for_every_dimension() {
    let parent = base_bundle();
    let child = narrowed_bundle();
    let merged = PolicyBundle::merge_restrictive(&parent, &child).unwrap();
    merged.validate().unwrap();
    assert_eq!(merged.suite_floor, Some(2));
    assert_eq!(
        merged.spectrum.as_ref().unwrap().max_duty_cycle_permille,
        Some(100)
    );
    assert_eq!(
        merged.spectrum.as_ref().unwrap().allowed_bands,
        Some(vec!["band-a".into()])
    );
    assert_eq!(
        merged.residency.as_ref().unwrap().restricted_data_classes,
        Some(vec!["identity".into(), "messages".into()])
    );
    assert_eq!(
        merged
            .features
            .as_ref()
            .unwrap()
            .disabled_features
            .as_deref()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        merged.locale.as_ref().unwrap().allowed_languages,
        Some(vec!["en".into()])
    );
    assert!(merged.bundle_id.contains('+'));

    // Property-style checks over every field: a child loosening any field must fail.
    let loosening: Vec<(&str, Box<dyn Fn(&mut PolicyBundle)>)> = vec![
        (
            "duty",
            Box::new(|b| b.spectrum.as_mut().unwrap().max_duty_cycle_permille = Some(501)),
        ),
        (
            "dwell",
            Box::new(|b| b.spectrum.as_mut().unwrap().max_dwell_time_ms = Some(4001)),
        ),
        (
            "tx_power",
            Box::new(|b| b.spectrum.as_mut().unwrap().max_tx_power_dbm = Some(21)),
        ),
        (
            "width",
            Box::new(|b| b.spectrum.as_mut().unwrap().max_channel_width_khz = Some(251)),
        ),
        (
            "lbt",
            Box::new(|b| b.spectrum.as_mut().unwrap().lbt_required = Some(false)),
        ),
        (
            "bands",
            Box::new(|b| b.spectrum.as_mut().unwrap().allowed_bands = Some(vec!["band-z".into()])),
        ),
        (
            "regions",
            Box::new(|b| {
                b.residency.as_mut().unwrap().allowed_regions = Some(vec!["region-z".into()])
            }),
        ),
        (
            "restricted_classes",
            Box::new(|b| b.residency.as_mut().unwrap().restricted_data_classes = Some(vec![])),
        ),
        (
            "enabled_features",
            Box::new(|b| {
                b.features.as_mut().unwrap().enabled_features = Some(vec!["other".into()])
            }),
        ),
        (
            "disabled_features",
            Box::new(|b| b.features.as_mut().unwrap().disabled_features = Some(vec![])),
        ),
        (
            "routing_profiles",
            Box::new(|b| {
                b.features.as_mut().unwrap().allowed_routing_profiles = Some(vec!["other".into()])
            }),
        ),
        (
            "channels",
            Box::new(|b| {
                b.distribution.as_mut().unwrap().update_channels = Some(vec!["nightly".into()])
            }),
        ),
        (
            "mirrors",
            Box::new(|b| b.distribution.as_mut().unwrap().mirrors = Some(vec!["mirror-z".into()])),
        ),
        (
            "legal_notices",
            Box::new(|b| b.distribution.as_mut().unwrap().legal_notices = Some(vec![])),
        ),
        (
            "languages",
            Box::new(|b| {
                b.locale.as_mut().unwrap().allowed_languages = Some(vec!["en".into(), "de".into()])
            }),
        ),
        (
            "default_language",
            Box::new(|b| {
                let locale = b.locale.as_mut().unwrap();
                locale.allowed_languages = Some(vec!["en".into(), "fr".into()]);
                locale.default_language = Some("fr".into());
            }),
        ),
        (
            "fallback_languages",
            Box::new(|b| b.locale.as_mut().unwrap().fallback_languages = Some(vec!["de".into()])),
        ),
        (
            "time_zone",
            Box::new(|b| b.locale.as_mut().unwrap().time_zone = Some("America/New_York".into())),
        ),
        (
            "units",
            Box::new(|b| b.locale.as_mut().unwrap().units = Some("imperial".into())),
        ),
    ];
    let mut parent_floor = base_bundle();
    parent_floor.suite_floor = Some(2);
    let mut child_floor = base_bundle();
    child_floor.suite_floor = Some(1);
    assert_eq!(
        PolicyBundle::merge_restrictive(&parent_floor, &child_floor),
        Err(PolicyError::PolicyLoosened("suite_floor"))
    );
    for (name, mutate) in &loosening {
        let mut bad_child = narrowed_bundle();
        mutate(&mut bad_child);
        let result = PolicyBundle::merge_restrictive(&parent, &bad_child);
        assert!(
            matches!(result, Err(PolicyError::PolicyLoosened(_))),
            "expected PolicyLoosened for loosening {name}, got {result:?}"
        );
    }

    // Exhaustive scalar grid: duty cycle child > parent always rejected.
    for parent_duty in [0_u16, 50, 100, 500, 1000] {
        for child_duty in [0_u16, 50, 100, 500, 1000] {
            let mut p = PolicyBundle::default();
            p.bundle_id = "p".into();
            p.spectrum = Some(SpectrumPolicy {
                max_duty_cycle_permille: Some(parent_duty),
                ..SpectrumPolicy::default()
            });
            let mut c = PolicyBundle::default();
            c.bundle_id = "c".into();
            c.spectrum = Some(SpectrumPolicy {
                max_duty_cycle_permille: Some(child_duty),
                ..SpectrumPolicy::default()
            });
            let result = PolicyBundle::merge_restrictive(&p, &c);
            assert_eq!(
                result.is_ok(),
                child_duty <= parent_duty,
                "{parent_duty}->{child_duty}"
            );
        }
    }
    // Suite floor grid: child may only raise.
    for parent_floor in 1_u16..=3 {
        for child_floor in 1_u16..=3 {
            let mut p = PolicyBundle::default();
            p.bundle_id = "p".into();
            p.suite_floor = Some(parent_floor);
            let mut c = PolicyBundle::default();
            c.bundle_id = "c".into();
            c.suite_floor = Some(child_floor);
            let result = PolicyBundle::merge_restrictive(&p, &c);
            assert_eq!(result.is_ok(), child_floor >= parent_floor);
        }
    }
}

#[test]
fn effective_policy_provenance_and_explain_outputs() {
    let root_bundle = base_bundle();
    let system = EffectivePolicy::new(
        root_bundle,
        PolicyLayer::CompiledDefaults,
        "compiled-defaults",
        None,
    )
    .unwrap();
    let explained = system.explain_suite_floor();
    assert_eq!(explained.key, "suite_floor");
    assert_eq!(explained.value, "1");
    assert_eq!(explained.provenance.entries.len(), 1);
    assert_eq!(
        explained.provenance.entries[0].layer,
        PolicyLayer::CompiledDefaults
    );

    let system = system
        .apply_layer(
            PolicyLayer::SystemPolicy,
            "policy.toml",
            Some("did:key:test".into()),
            &narrowed_bundle(),
        )
        .unwrap();
    assert_eq!(system.bundle().suite_floor, Some(2));
    assert_eq!(system.provenance().entries.len(), 2);
    assert_eq!(system.explain_suite_floor().value, "2");
    assert_eq!(system.explain_max_duty_cycle().value, "100");
    assert_eq!(system.explain_max_duty_cycle().provenance.entries.len(), 2);

    let mut looser = narrowed_bundle();
    looser.suite_floor = Some(1);
    assert!(matches!(
        system.apply_layer(PolicyLayer::UserConfiguration, "user", None, &looser),
        Err(PolicyError::PolicyLoosened("suite_floor"))
    ));
}

#[test]
fn signed_policy_bundle_verifies_and_rejects_tampering() {
    let issuer = identity_from_seed(&[0x55; 32]).unwrap();
    let bundle = narrowed_bundle();
    let signed = SignedPolicyBundle::sign(bundle.clone(), &issuer).unwrap();
    assert_eq!(signed.bundle(), &bundle);
    assert!(signed.issuer().starts_with("did:key:z"));
    signed.verify().unwrap();
    let json = serde_json::to_string(&signed).unwrap();
    let parsed: SignedPolicyBundle = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed, signed);
    parsed.verify().unwrap();

    // Tampering the bundle breaks the signature.
    let mut tampered = signed.clone();
    let value: serde_json::Value = serde_json::to_value(&tampered).unwrap();
    let mut object = value.as_object().unwrap().clone();
    let mut bundle_value = object.get("bundle").unwrap().as_object().unwrap().clone();
    bundle_value.insert("suite_floor".into(), serde_json::json!(1));
    object.insert("bundle".into(), serde_json::Value::Object(bundle_value));
    tampered = serde_json::from_value(serde_json::Value::Object(object)).unwrap();
    assert_eq!(tampered.verify(), Err(PolicyError::InvalidSignature));

    // A different issuer key fails verification.
    let other = identity_from_seed(&[0x56; 32]).unwrap();
    let mut wrong_issuer = signed.clone();
    let value: serde_json::Value = serde_json::to_value(&wrong_issuer).unwrap();
    let mut object = value.as_object().unwrap().clone();
    let other_did =
        net_auth::DidKey::from_verifying_key(other.public_key().clone()).to_did_string();
    object.insert("issuer".into(), serde_json::Value::String(other_did));
    wrong_issuer = serde_json::from_value(serde_json::Value::Object(object)).unwrap();
    assert_eq!(wrong_issuer.verify(), Err(PolicyError::InvalidSignature));

    // Invalid bundle cannot be signed.
    let mut invalid = bundle;
    invalid.version = 99;
    assert!(matches!(
        SignedPolicyBundle::sign(invalid, &issuer),
        Err(PolicyError::UnsupportedVersion(99)) | Err(PolicyError::InvalidBundle(_))
    ));
}
