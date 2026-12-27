// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 17 config tests: TOML/schema/migration, secret handles, layered
//! policy resolution/provenance, restrict-only property tests, and plan diffs.
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::redundant_clone,
    clippy::shadow_unrelated,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic configuration/policy/provenance fixtures"
)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use net_config::{
    ChangeClass, ChangeKind, ConfigDocument, ConfigError, ConfigLayer, ConfigPatch, ConfigPlanner,
    ConfigPolicy, ConfigResolver, CryptoPatch, DnsMode, MediaPatch, NetworkPatch, NodePatch,
    NodeRoleName, PluginsPatch, PresetName, ResiliencePatch, RoutingPatch, RoutingProfileName,
    SecretRef, SignedConfigPolicy, VpnPatch, migrate_toml_str,
};
use net_crypto::{SignatureKeyPair, identity_from_seed};

fn key(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

fn signed_policy(policy: ConfigPolicy, key: &SignatureKeyPair) -> SignedConfigPolicy {
    SignedConfigPolicy::sign(policy, key).unwrap()
}

#[test]
fn toml_schema_migration_validation_and_secret_handles() {
    let defaults = ConfigDocument::defaults();
    defaults.validate().unwrap();
    assert_eq!(defaults.version, 1);
    let toml = defaults.to_toml().unwrap();
    let parsed = ConfigDocument::from_toml(&toml).unwrap();
    assert_eq!(parsed, defaults);
    let schema = serde_json::to_value(ConfigDocument::json_schema()).unwrap();
    assert!(schema.get("properties").is_some());
    assert!(schema["properties"].get("network").is_some());
    assert!(schema["properties"].get("secrets").is_some());
    assert_eq!(schema["properties"]["version"]["default"], 1);
    assert_eq!(schema["properties"]["version"]["const"], 1);
    assert_eq!(
        schema["$defs"]["NetworkConfig"]["properties"]["max_peers"]["minimum"],
        1
    );
    assert_eq!(
        schema["$defs"]["NetworkConfig"]["properties"]["max_peers"]["maximum"],
        4096
    );
    assert_eq!(
        schema["$defs"]["NodeConfig"]["properties"]["display_name"]["maxLength"],
        64
    );
    assert_eq!(
        schema["$defs"]["MediaConfig"]["properties"]["max_video_fps"]["maximum"],
        5
    );
    assert!(
        schema["$defs"]["SecretRef"]["pattern"]
            .as_str()
            .is_some_and(|pattern| pattern.starts_with("^keystore:"))
    );

    let unknown = "[network]\nunknown_key = 1\n";
    assert!(matches!(
        ConfigDocument::from_toml(unknown),
        Err(ConfigError::UnknownKey(_))
    ));
    let bad_value = "[network]\nmax_peers = 0\n";
    assert!(matches!(
        ConfigDocument::from_toml(bad_value),
        Err(ConfigError::InvalidValue(_))
    ));
    let bad_route = "[vpn]\nroutes = [\"not-a-prefix\"]\n";
    assert!(matches!(
        ConfigDocument::from_toml(bad_route),
        Err(ConfigError::InvalidValue(_))
    ));
    for default_route in [
        "[vpn]\nroutes = [\"0.0.0.0/0\"]\n",
        "[vpn]\nroutes = [\"::/0\"]\n",
    ] {
        assert!(matches!(
            ConfigDocument::from_toml(default_route),
            Err(ConfigError::InvalidValue(_))
        ));
    }
    let bad_garlic = "[routing]\nallow_garlic = true\nallow_relay = false\n";
    assert!(matches!(
        ConfigDocument::from_toml(bad_garlic),
        Err(ConfigError::InvalidValue(_))
    ));
    let bad_secret = "[secrets]\nnode_key_handle = \"raw-secret\"\n";
    assert!(matches!(
        ConfigDocument::from_toml(bad_secret),
        Err(ConfigError::SecretReferenceInvalid(_))
    ));
    let raw_handle = SecretRef::parse("PRIVATE KEY").unwrap_err();
    assert!(matches!(raw_handle, ConfigError::SecretReferenceInvalid(_)));
    assert!(SecretRef::parse("keystore:node-key").is_ok());
    assert!(SecretRef::parse("keystore:bad handle").is_err());

    let mut with_handles = ConfigDocument::defaults();
    with_handles.secrets.node_key_handle = Some(SecretRef::parse("keystore:node-key").unwrap());
    with_handles.secrets.user_identity_handle =
        Some(SecretRef::parse("keystore:user-identity").unwrap());
    let serialized = with_handles.to_toml().unwrap();
    assert!(serialized.contains("keystore:node-key"));
    assert!(serialized.contains("keystore:user-identity"));
    assert!(!serialized.contains("PRIVATE KEY"));
    assert!(!serialized.contains("seed"));
    let debug = format!("{with_handles:?}");
    assert!(debug.contains("keystore:node-key"));
    assert!(!debug.contains("PRIVATE KEY"));

    let legacy = r#"
[node]
preset = "fast-transfer"
[crypto]
min_suite = 2
[network]
dht = true
"#;
    let migrated = ConfigDocument::from_toml(legacy).unwrap();
    assert_eq!(migrated.version, 1);
    assert_eq!(migrated.crypto.suite_floor, 2);
    assert!(migrated.network.enable_dht);
    let migrated_text = migrate_toml_str(legacy).unwrap();
    assert!(migrated_text.contains("version = 1"));
    assert!(migrated_text.contains("suite_floor = 2"));
    assert!(migrated_text.contains("enable_dht = true"));
    let unsupported = "version = 2\n";
    assert!(matches!(
        ConfigDocument::from_toml(unsupported),
        Err(ConfigError::UnsupportedVersion(2))
    ));
    assert!(matches!(
        ConfigDocument::from_toml("[network\n"),
        Err(ConfigError::InvalidToml(_))
    ));
    let oversized = "a".repeat(net_config::MAX_CONFIG_BYTES + 1);
    assert!(matches!(
        ConfigDocument::from_toml(&oversized),
        Err(ConfigError::InvalidConfig(_))
    ));

    let mut deep_space = ConfigDocument::defaults();
    deep_space.node.preset = PresetName::DeepSpace;
    deep_space.node.role = NodeRoleName::Appliance;
    let request = deep_space.resolve_preset_request().unwrap();
    assert_eq!(request.envelope.name(), "e0");
    assert_eq!(request.media_mode, net_envelope::MediaMode::AsyncNotes);
    let mut fast = ConfigDocument::defaults();
    fast.node.preset = PresetName::FastTransfer;
    fast.node.link_rate_bps = Some(10_000_000);
    let request = fast.resolve_preset_request().unwrap();
    assert_eq!(request.envelope.name(), "e3");
    assert_eq!(
        request.routing_profile,
        net_envelope::RoutingProfile::DirectMultipath
    );
}

#[test]
fn layered_resolution_policy_enforcement_provenance_and_explain_views() {
    let policy_key = key(1);
    let policy = ConfigPolicy {
        allowed_roles: Some(vec![NodeRoleName::Desktop, NodeRoleName::HeadlessRelay]),
        allowed_presets: Some(vec![PresetName::FastTransfer, PresetName::PrivateBrowse]),
        allowed_routing_profiles: Some(vec![
            RoutingProfileName::DirectMultipath,
            RoutingProfileName::CompactSpanningMesh,
        ]),
        disable_dht: Some(true),
        disable_relay: Some(true),
        disable_garlic: Some(true),
        disable_vpn: Some(true),
        disable_plugins: Some(true),
        disable_video: Some(false),
        disable_ptt: Some(false),
        require_post_quantum: Some(true),
        max_peers: Some(16),
        max_hop_count: Some(4),
        min_suite_floor: Some(2),
        max_video_fps: Some(3),
        max_video_bitrate_bps: Some(400_000),
        max_memory_bytes: Some(8 * 1024 * 1024),
        max_fuel: Some(1_000_000),
        max_disk_bytes: Some(16 * 1024 * 1024),
        max_rtt_ms: Some(1_500),
    };
    let signed = signed_policy(policy.clone(), &policy_key);
    let encoded = signed.encode().unwrap();
    let decoded = SignedConfigPolicy::decode(&encoded).unwrap();
    assert_eq!(decoded, signed);
    let mut bad_sig = signed.clone();
    let replacement = if bad_sig.signature_hex.starts_with('0') {
        "1"
    } else {
        "0"
    };
    bad_sig.signature_hex.replace_range(0..1, replacement);
    assert_ne!(bad_sig.signature_hex, signed.signature_hex);
    assert_eq!(bad_sig.verify(), Err(ConfigError::PolicySignatureInvalid));
    let mut bad_bytes = encoded.clone();
    bad_bytes.push(b'x');
    assert!(SignedConfigPolicy::decode(&bad_bytes).is_err());

    let user = ConfigPatch {
        network: Some(NetworkPatch {
            max_peers: Some(64),
            enable_dht: Some(true),
            allowed_routing_profiles: Some(vec![
                RoutingProfileName::DirectMultipath,
                RoutingProfileName::CompactSpanningMesh,
            ]),
            ..NetworkPatch::default()
        }),
        crypto: Some(CryptoPatch {
            suite_floor: Some(1),
            ..CryptoPatch::default()
        }),
        routing: Some(RoutingPatch {
            default_profile: Some(RoutingProfileName::CompactSpanningMesh),
            max_hop_count: Some(12),
            ..RoutingPatch::default()
        }),
        vpn: Some(VpnPatch {
            enabled: Some(true),
            routes: Some(vec![String::from("10.0.0.0/8")]),
            ..VpnPatch::default()
        }),
        media: Some(MediaPatch {
            video_enabled: Some(true),
            max_video_fps: Some(5),
            max_video_bitrate_bps: Some(1_000_000),
            ..MediaPatch::default()
        }),
        plugins: Some(PluginsPatch {
            enabled: Some(true),
            max_memory_bytes: Some(64 * 1024 * 1024),
            max_fuel: Some(9_000_000),
            max_disk_bytes: Some(64 * 1024 * 1024),
        }),
        ..ConfigPatch::default()
    };
    let session = ConfigPatch {
        node: Some(NodePatch {
            display_name: Some(String::from("field-node")),
            ..NodePatch::default()
        }),
        network: Some(NetworkPatch {
            listen_port: Some(5_000),
            ..NetworkPatch::default()
        }),
        media: Some(MediaPatch {
            ptt_enabled: Some(true),
            ..MediaPatch::default()
        }),
        resilience: Some(ResiliencePatch {
            deep_space_mode: Some(true),
            contact_plan_id: Some(String::from("plan-1")),
            max_rtt_ms: Some(5_000),
        }),
        ..ConfigPatch::default()
    };
    let effective = ConfigResolver::new(ConfigDocument::defaults())
        .unwrap()
        .with_named_policy("mdm-profile", signed)
        .unwrap()
        .with_user_patch(user)
        .with_session_patch(session)
        .resolve()
        .unwrap();
    let doc = effective.document();
    assert_eq!(doc.network.max_peers, 16);
    assert!(!doc.network.enable_dht);
    assert_eq!(doc.crypto.suite_floor, 2);
    assert_eq!(doc.routing.max_hop_count, 4);
    assert!(!doc.vpn.enabled);
    assert!(!doc.plugins.enabled);
    assert_eq!(doc.plugins.max_memory_bytes, 8 * 1024 * 1024);
    assert_eq!(doc.plugins.max_fuel, 1_000_000);
    assert_eq!(doc.plugins.max_disk_bytes, 16 * 1024 * 1024);
    assert_eq!(doc.media.max_video_fps, 3);
    assert_eq!(doc.media.max_video_bitrate_bps, 400_000);
    assert_eq!(doc.resilience.max_rtt_ms, 1_500);
    assert!(doc.media.video_enabled);
    assert!(doc.media.ptt_enabled);
    assert_eq!(doc.node.display_name.as_deref(), Some("field-node"));
    assert_eq!(doc.network.listen_port, 5_000);
    assert_eq!(doc.resilience.contact_plan_id.as_deref(), Some("plan-1"));

    let peers = effective.explain("network.max_peers").unwrap().unwrap();
    assert_eq!(peers.value, "16");
    let layers: Vec<ConfigLayer> = peers.provenance.iter().map(|entry| entry.layer).collect();
    assert_eq!(
        layers,
        vec![
            ConfigLayer::CompiledDefaults,
            ConfigLayer::SystemPolicy,
            ConfigLayer::UserConfiguration,
            ConfigLayer::SystemPolicy,
        ]
    );
    assert!(
        peers
            .provenance
            .iter()
            .any(|entry| entry.source == "mdm-profile")
    );
    let ptt = effective.explain("media.ptt_enabled").unwrap().unwrap();
    assert_eq!(ptt.value, "true");
    assert_eq!(
        ptt.provenance
            .iter()
            .map(|entry| entry.layer)
            .collect::<Vec<_>>(),
        vec![ConfigLayer::CompiledDefaults, ConfigLayer::SessionOverride,]
    );
    let floor = effective.explain("crypto.suite_floor").unwrap().unwrap();
    assert_eq!(floor.value, "2");
    assert!(
        floor
            .provenance
            .iter()
            .any(|entry| entry.layer == ConfigLayer::SystemPolicy)
    );
    assert!(
        floor
            .provenance
            .iter()
            .any(|entry| entry.layer == ConfigLayer::UserConfiguration)
    );

    let policy_view = effective.explain_policy();
    assert_eq!(policy_view.policy, policy);
    assert!(!policy_view.provenance.is_empty());
    assert_eq!(policy_view.provenance[0].source, "mdm-profile");
    let crypto_view = effective.explain_crypto();
    assert_eq!(crypto_view.suite_floor.value, "2");
    assert_eq!(crypto_view.require_post_quantum.value, "true");
    assert_eq!(crypto_view.rotation_months.value, "12");
    let resilience_view = effective.explain_resilience();
    assert_eq!(resilience_view.deep_space_mode.value, "true");
    assert_eq!(resilience_view.contact_plan_id.value, "plan-1");
    assert_eq!(resilience_view.max_rtt_ms.value, "1500");

    let flattened = effective.flattened().unwrap();
    for key in flattened.keys() {
        let explained = effective.explain(key).unwrap().unwrap();
        assert!(
            !explained.provenance.is_empty(),
            "missing provenance for {key}"
        );
        assert_eq!(explained.provenance[0].layer, ConfigLayer::CompiledDefaults);
    }

    let violating = ConfigPatch {
        node: Some(NodePatch {
            role: Some(NodeRoleName::FieldRelay),
            ..NodePatch::default()
        }),
        ..ConfigPatch::default()
    };
    let err = ConfigResolver::new(ConfigDocument::defaults())
        .unwrap()
        .with_signed_policy(signed_policy(policy, &policy_key))
        .unwrap()
        .with_user_patch(violating)
        .resolve()
        .unwrap_err();
    assert!(matches!(err, ConfigError::PolicyViolation(_)));
}

#[test]
fn policy_merge_rejects_loosening_and_random_layers_never_loosen() {
    let parent = ConfigPolicy {
        allowed_roles: Some(vec![NodeRoleName::Desktop]),
        allowed_presets: Some(vec![PresetName::FastTransfer]),
        allowed_routing_profiles: Some(vec![RoutingProfileName::DirectMultipath]),
        disable_dht: Some(true),
        max_peers: Some(10),
        max_hop_count: Some(4),
        min_suite_floor: Some(2),
        max_video_fps: Some(2),
        max_video_bitrate_bps: Some(300_000),
        max_memory_bytes: Some(1_024),
        max_fuel: Some(1_000),
        max_disk_bytes: Some(2_048),
        max_rtt_ms: Some(1_000),
        ..ConfigPolicy::default()
    };
    let loosened = [
        ConfigPolicy {
            allowed_roles: Some(vec![NodeRoleName::Desktop, NodeRoleName::FieldRelay]),
            ..parent.clone()
        },
        ConfigPolicy {
            allowed_presets: Some(vec![PresetName::FastTransfer, PresetName::DeepSpace]),
            ..parent.clone()
        },
        ConfigPolicy {
            allowed_routing_profiles: Some(vec![RoutingProfileName::GarlicMixnet]),
            ..parent.clone()
        },
        ConfigPolicy {
            disable_dht: Some(false),
            ..parent.clone()
        },
        ConfigPolicy {
            max_peers: Some(20),
            ..parent.clone()
        },
        ConfigPolicy {
            max_hop_count: Some(8),
            ..parent.clone()
        },
        ConfigPolicy {
            min_suite_floor: Some(1),
            ..parent.clone()
        },
        ConfigPolicy {
            max_video_fps: Some(5),
            ..parent.clone()
        },
        ConfigPolicy {
            max_video_bitrate_bps: Some(500_000),
            ..parent.clone()
        },
        ConfigPolicy {
            max_memory_bytes: Some(2_048),
            ..parent.clone()
        },
        ConfigPolicy {
            max_fuel: Some(2_000),
            ..parent.clone()
        },
        ConfigPolicy {
            max_disk_bytes: Some(4_096),
            ..parent.clone()
        },
        ConfigPolicy {
            max_rtt_ms: Some(2_000),
            ..parent.clone()
        },
    ];
    for child in loosened {
        assert!(matches!(
            parent.merge_restrictive(&child),
            Err(ConfigError::PolicyLoosened(_))
        ));
    }
    let tighter = ConfigPolicy {
        max_peers: Some(5),
        max_hop_count: Some(2),
        min_suite_floor: Some(3),
        max_rtt_ms: Some(500),
        ..ConfigPolicy::default()
    };
    let merged = parent.merge_restrictive(&tighter).unwrap();
    assert_eq!(merged.max_peers, Some(5));
    assert_eq!(merged.max_hop_count, Some(2));
    assert_eq!(merged.min_suite_floor, Some(3));
    assert_eq!(merged.max_rtt_ms, Some(500));
    assert_eq!(merged.disable_dht, Some(true));

    let policy_key = key(2);
    let mut state = 0x1234_5678_9abc_def0_u64;
    for case in 0..120_u32 {
        state ^= state.wrapping_shl(13);
        state ^= state.wrapping_shr(7);
        state ^= state.wrapping_shl(17);
        let max_peers = u32::try_from(state % 20 + 1).unwrap();
        let max_hop = u8::try_from(state % 6 + 1).unwrap();
        let max_fps = u8::try_from(state % 4 + 1).unwrap();
        let floor = u16::try_from(state % 4 + 1).unwrap();
        let disable_vpn = state & 1 == 0;
        let disable_plugins = state & 2 == 0;
        let disable_dht = state & 4 == 0;
        let disable_video = state & 8 == 0;
        let policy = ConfigPolicy {
            allowed_roles: Some(vec![NodeRoleName::Desktop, NodeRoleName::HeadlessRelay]),
            allowed_presets: Some(vec![PresetName::FastTransfer, PresetName::PrivateBrowse]),
            allowed_routing_profiles: Some(vec![RoutingProfileName::DirectMultipath]),
            disable_dht: Some(disable_dht),
            disable_vpn: Some(disable_vpn),
            disable_plugins: Some(disable_plugins),
            disable_video: Some(disable_video),
            max_peers: Some(max_peers),
            max_hop_count: Some(max_hop),
            min_suite_floor: Some(floor),
            max_video_fps: Some(max_fps),
            max_video_bitrate_bps: Some(100_000 + u32::try_from(state % 4).unwrap() * 100_000),
            max_memory_bytes: Some(4_096),
            max_fuel: Some(4_096),
            max_disk_bytes: Some(4_096),
            max_rtt_ms: Some(1_000),
            ..ConfigPolicy::default()
        };
        let user = ConfigPatch {
            node: Some(NodePatch {
                role: Some(if case % 2 == 0 {
                    NodeRoleName::Desktop
                } else {
                    NodeRoleName::HeadlessRelay
                }),
                preset: Some(if case % 3 == 0 {
                    PresetName::PrivateBrowse
                } else {
                    PresetName::FastTransfer
                }),
                ..NodePatch::default()
            }),
            network: Some(NetworkPatch {
                max_peers: Some(100),
                enable_dht: Some(true),
                allowed_routing_profiles: Some(vec![RoutingProfileName::DirectMultipath]),
                ..NetworkPatch::default()
            }),
            crypto: Some(CryptoPatch {
                suite_floor: Some(1),
                ..CryptoPatch::default()
            }),
            routing: Some(RoutingPatch {
                default_profile: Some(RoutingProfileName::DirectMultipath),
                max_hop_count: Some(32),
                ..RoutingPatch::default()
            }),
            vpn: Some(VpnPatch {
                enabled: Some(true),
                ..VpnPatch::default()
            }),
            media: Some(MediaPatch {
                video_enabled: Some(true),
                ptt_enabled: Some(true),
                max_video_fps: Some(5),
                max_video_bitrate_bps: Some(2_000_000),
            }),
            plugins: Some(PluginsPatch {
                enabled: Some(true),
                max_memory_bytes: Some(1024 * 1024),
                max_fuel: Some(10_000_000),
                max_disk_bytes: Some(1024 * 1024),
            }),
            resilience: Some(ResiliencePatch {
                max_rtt_ms: Some(600_000),
                ..ResiliencePatch::default()
            }),
            ..ConfigPatch::default()
        };
        let session = ConfigPatch {
            node: Some(NodePatch {
                display_name: Some(format!("node-{case}")),
                ..NodePatch::default()
            }),
            media: Some(MediaPatch {
                ptt_enabled: Some(true),
                ..MediaPatch::default()
            }),
            ..ConfigPatch::default()
        };
        let effective = ConfigResolver::new(ConfigDocument::defaults())
            .unwrap()
            .with_signed_policy(signed_policy(policy.clone(), &policy_key))
            .unwrap()
            .with_user_patch(user)
            .with_session_patch(session)
            .resolve()
            .unwrap();
        let doc = effective.document();
        assert_eq!(doc.network.max_peers, max_peers);
        assert_eq!(doc.routing.max_hop_count, max_hop);
        assert_eq!(doc.crypto.suite_floor, floor);
        assert_eq!(doc.media.max_video_fps, max_fps);
        assert_eq!(doc.network.enable_dht, !disable_dht);
        assert_eq!(doc.vpn.enabled, !disable_vpn);
        assert_eq!(doc.plugins.enabled, !disable_plugins);
        assert_eq!(doc.media.video_enabled, !disable_video);
        assert!(doc.media.max_video_bitrate_bps <= policy.max_video_bitrate_bps.unwrap());
        assert!(doc.plugins.max_memory_bytes <= policy.max_memory_bytes.unwrap());
        assert!(doc.plugins.max_fuel <= policy.max_fuel.unwrap());
        assert!(doc.plugins.max_disk_bytes <= policy.max_disk_bytes.unwrap());
        assert!(doc.resilience.max_rtt_ms <= policy.max_rtt_ms.unwrap());
        for key in effective.flattened().unwrap().keys() {
            let explained = effective.explain(key).unwrap().unwrap();
            assert!(!explained.provenance.is_empty());
            assert_eq!(explained.provenance[0].layer, ConfigLayer::CompiledDefaults);
        }
        for key in [
            "network.max_peers",
            "routing.max_hop_count",
            "crypto.suite_floor",
            "media.max_video_fps",
            "media.max_video_bitrate_bps",
            "plugins.max_memory_bytes",
            "plugins.max_fuel",
            "plugins.max_disk_bytes",
            "resilience.max_rtt_ms",
        ] {
            let explained = effective.explain(key).unwrap().unwrap();
            assert!(
                explained
                    .provenance
                    .iter()
                    .any(|entry| entry.layer == ConfigLayer::SystemPolicy)
            );
            assert!(
                explained
                    .provenance
                    .iter()
                    .any(|entry| entry.layer == ConfigLayer::UserConfiguration)
            );
        }
        let ptt = effective.explain("media.ptt_enabled").unwrap().unwrap();
        assert!(
            ptt.provenance
                .iter()
                .any(|entry| entry.layer == ConfigLayer::SessionOverride)
        );
    }
}

#[test]
fn plan_apply_diff_covers_routing_vpn_risks_and_generation_mismatch() {
    let current = ConfigResolver::new(ConfigDocument::defaults())
        .unwrap()
        .resolve()
        .unwrap();
    let mut desired_patch = ConfigPatch::default();
    desired_patch.routing = Some(RoutingPatch {
        default_profile: Some(RoutingProfileName::CompactSpanningMesh),
        allow_relay: Some(true),
        max_hop_count: Some(6),
        ..RoutingPatch::default()
    });
    desired_patch.vpn = Some(VpnPatch {
        enabled: Some(true),
        split_tunnel: Some(true),
        routes: Some(vec![String::from("10.0.0.0/8")]),
        dns_mode: Some(DnsMode::LocalSplit),
        kill_switch: Some(true),
        exit_node: None,
    });
    desired_patch.crypto = Some(CryptoPatch {
        suite_floor: Some(2),
        ..CryptoPatch::default()
    });
    desired_patch.media = Some(MediaPatch {
        video_enabled: Some(true),
        ptt_enabled: Some(true),
        ..MediaPatch::default()
    });
    desired_patch.resilience = Some(ResiliencePatch {
        contact_plan_id: Some(String::from("plan-2")),
        deep_space_mode: Some(true),
        ..ResiliencePatch::default()
    });
    let desired = ConfigResolver::new(ConfigDocument::defaults())
        .unwrap()
        .with_user_patch(desired_patch)
        .resolve()
        .unwrap();
    let plan = ConfigPlanner::plan(&current, &desired, 5, 5).unwrap();
    assert_eq!(plan.expected_generation, 5);
    assert_eq!(plan.next_generation, 6);
    assert!(!plan.changes.is_empty());
    assert!(
        plan.changes
            .iter()
            .any(|change| change.class == ChangeClass::Routing
                && change.kind == ChangeKind::Changed
                && change.key == "routing.default_profile")
    );
    assert!(
        plan.changes
            .iter()
            .any(|change| change.class == ChangeClass::Vpn && change.key == "vpn.routes")
    );
    assert!(plan.blast_radius.routing_changed);
    assert!(plan.blast_radius.vpn_changed);
    assert!(plan.blast_radius.crypto_changed);
    assert!(plan.blast_radius.media_changed);
    assert!(plan.blast_radius.resilience_changed);
    assert!(plan.blast_radius.restart_required);
    assert!(
        plan.torn_down_sessions
            .iter()
            .any(|item| item == "active-routing-sessions")
    );
    assert!(
        plan.torn_down_sessions
            .iter()
            .any(|item| item == "renegotiate-crypto-sessions")
    );
    assert!(
        plan.torn_down_sessions
            .iter()
            .any(|item| item == "active-media-sessions")
    );
    assert!(
        plan.torn_down_tunnels
            .iter()
            .any(|item| item == "active-vpn-tunnels")
    );
    assert!(plan.predicted_airtime_cost.extra_airtime_ms_per_day > 0);
    assert!(
        plan.predicted_airtime_cost
            .rationale
            .contains("routing.default_profile")
    );
    assert!(plan.envelopes_affected.contains(&String::from("e0")));
    assert!(plan.envelopes_affected.contains(&String::from("e3")));
    assert!(!plan.suite_policy_implications.is_empty());
    assert!(!plan.contact_plan_implications.is_empty());
    let applied = ConfigPlanner::apply(&plan, 5).unwrap();
    assert_eq!(applied.generation, 6);
    assert_eq!(applied.changed_keys.len(), plan.changes.len());
    assert!(matches!(
        ConfigPlanner::plan(&current, &desired, 4, 5),
        Err(ConfigError::GenerationMismatch {
            expected: 4,
            actual: 5
        })
    ));
    assert!(matches!(
        ConfigPlanner::apply(&plan, 4),
        Err(ConfigError::GenerationMismatch {
            expected: 5,
            actual: 4
        })
    ));
    let no_change = ConfigPlanner::plan(&current, &current, 7, 7).unwrap();
    assert!(no_change.changes.is_empty());
    assert!(no_change.torn_down_sessions.is_empty());
    assert!(no_change.torn_down_tunnels.is_empty());
    assert_eq!(no_change.predicted_airtime_cost.extra_airtime_ms_per_day, 0);
    assert!(!no_change.blast_radius.restart_required);
    assert_eq!(no_change.next_generation, 8);
}

#[test]
fn vpn_exit_node_requires_a_bounded_mesh_endpoint() {
    let mut document = ConfigDocument::defaults();
    document.vpn.enabled = true;
    document.vpn.exit_node = String::from("2e7c9a1b4d5e6f708192a3b4c5d6e7f8");
    document.validate().unwrap();

    document.vpn.exit_node = String::from("not-an-endpoint");
    assert!(document.validate().is_err());

    document.vpn.exit_node = String::from("2E7C9A1B4D5E6F708192A3B4C5D6E7F8");
    assert!(document.validate().is_err());
}
