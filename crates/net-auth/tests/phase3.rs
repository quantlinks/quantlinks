// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Tests for pq-ucan delegation, attenuation, leases, revocation, and carriage.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::redundant_clone,
    clippy::shadow_reuse,
    clippy::shadow_same,
    clippy::shadow_unrelated,
    clippy::similar_names,
    clippy::std_instead_of_core,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic capability fixtures"
)]

use net_auth::capability::Capability;
use net_auth::{
    AuthError, BLOB_ROOT_HASH_LEN, CarriageMode, Delegation, DidKey, E0_GRANT_HANDLE_LEN,
    E0_GRANT_MAC_LEN, E0Grant, EnvelopeClass, InvocationBinding, Lease, MAX_CHAIN_LEN,
    MAX_REVOCATION_BUNDLE_AGE_SECS, RevocationBundle, RevocationState, TimeConfidence,
    decode_e1_session_chain, encode_e1_session_chain, mint_session_admin_token,
    per_message_chain_allowed, validate_carriage, verify_attenuation, verify_chain,
};
use net_crypto::SignatureKeyPair;
use net_crypto::identity::identity_from_seed;

fn identity(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

fn did(key: &SignatureKeyPair) -> DidKey {
    DidKey::from_verifying_key(key.public_key().clone())
}

fn time(point: u64, uncertainty: u64) -> TimeConfidence {
    TimeConfidence::new(point, uncertainty).unwrap()
}

fn base_lease() -> Lease {
    Lease::new(Some(100), 10_000).unwrap()
}

#[test]
fn did_key_round_trip_and_rejects_invalid_forms() {
    let key = identity(1);
    let did = did(&key);
    let text = did.to_did_string();
    assert!(text.starts_with("did:key:z"));
    let parsed = DidKey::parse(&text).unwrap();
    assert_eq!(parsed, did);
    assert_eq!(text.parse::<DidKey>().unwrap(), did);
    assert_eq!(parsed.verifying_key(), key.public_key());
    assert_eq!(format!("{did}"), text);

    assert!(matches!(
        DidKey::parse("did:web:example.com"),
        Err(AuthError::InvalidDid(_))
    ));
    assert!(matches!(
        DidKey::parse("did:key:z"),
        Err(AuthError::InvalidDid(_))
    ));
    assert!(matches!(
        DidKey::parse("did:key:z0OIl"),
        Err(AuthError::InvalidDid(_))
    ));
    // Wrong multicodec: encode an Ed25519-ish prefix.
    let wrong = format!(
        "did:key:z{}",
        bs58::encode([0xed, 0x01, 1, 2, 3]).into_string()
    );
    assert!(matches!(
        DidKey::parse(&wrong),
        Err(AuthError::InvalidDid(_))
    ));
}

#[test]
fn capability_encoding_round_trip_and_validation() {
    let site = did(&identity(2));
    let caps = vec![
        Capability::MsgSend {
            room: "lobby".into(),
        },
        Capability::MsgModerate {
            room: "lobby".into(),
        },
        Capability::MediaSend {
            room: "lobby".into(),
        },
        Capability::MediaReceive {
            room: "lobby".into(),
        },
        Capability::VpnForward {
            prefix: "2001:db8::/32".into(),
        },
        Capability::BlobRead {
            root_hash: [7_u8; BLOB_ROOT_HASH_LEN],
            offset: 10,
            length: Some(50),
        },
        Capability::BlobRead {
            root_hash: [7_u8; BLOB_ROOT_HASH_LEN],
            offset: 10,
            length: None,
        },
        Capability::SiteWrite {
            site,
            path_prefix: "/docs/".into(),
        },
        Capability::PluginInvoke {
            plugin_id: "plugin-a".into(),
            resource: "chat/*".into(),
        },
        Capability::AdminSession {
            scope: "session:*".into(),
        },
    ];
    for cap in &caps {
        let mut encoded = Vec::new();
        cap.encode(&mut encoded).unwrap();
        let mut reader = net_auth::codec::Reader::new(&encoded);
        let decoded = Capability::decode(&mut reader).unwrap();
        reader.finish().unwrap();
        assert_eq!(&decoded, cap);
        assert_ne!(cap.ability_name(), "");
    }

    assert!(matches!(
        Capability::BlobRead {
            root_hash: [0; BLOB_ROOT_HASH_LEN],
            offset: 10,
            length: Some(0),
        }
        .validate(),
        Err(AuthError::InvalidByteRange)
    ));
    assert!(matches!(
        Capability::VpnForward {
            prefix: "not-a-cidr".into(),
        }
        .validate(),
        Err(AuthError::InvalidEncoding(_))
    ));
    assert!(matches!(
        Capability::SiteWrite {
            site: did(&identity(2)),
            path_prefix: "no-slash".into(),
        }
        .validate(),
        Err(AuthError::InvalidEncoding(_))
    ));
    for bad in [
        "/docs/../secret",
        "/docs/./guide",
        "/docs//guide",
        "/docs/..",
    ] {
        assert!(matches!(
            Capability::SiteWrite {
                site: did(&identity(2)),
                path_prefix: bad.into(),
            }
            .validate(),
            Err(AuthError::InvalidEncoding(_))
        ));
    }
    let unknown_tag = [99_u8];
    assert!(Capability::decode(&mut net_auth::codec::Reader::new(&unknown_tag)).is_err());
}

#[test]
fn attenuation_property_allows_narrowing_and_rejects_expansion() {
    let site = did(&identity(3));
    let hash = [0x11_u8; BLOB_ROOT_HASH_LEN];
    let parent_caps = [
        Capability::MsgSend {
            room: "lobby".into(),
        },
        Capability::MediaReceive {
            room: "lobby".into(),
        },
        Capability::VpnForward {
            prefix: "2001:db8::/32".into(),
        },
        Capability::VpnForward {
            prefix: "10.0.0.0/8".into(),
        },
        Capability::BlobRead {
            root_hash: hash,
            offset: 100,
            length: Some(500),
        },
        Capability::BlobRead {
            root_hash: hash,
            offset: 0,
            length: None,
        },
        Capability::SiteWrite {
            site: site.clone(),
            path_prefix: "/docs/".into(),
        },
        Capability::SiteWrite {
            site: site.clone(),
            path_prefix: "/".into(),
        },
        Capability::PluginInvoke {
            plugin_id: "p".into(),
            resource: "chat/*".into(),
        },
        Capability::AdminSession {
            scope: "session:*".into(),
        },
    ];
    let narrowed = [
        Capability::MsgSend {
            room: "lobby".into(),
        },
        Capability::MediaReceive {
            room: "lobby".into(),
        },
        Capability::VpnForward {
            prefix: "2001:db8:1::/48".into(),
        },
        Capability::VpnForward {
            prefix: "10.1.0.0/16".into(),
        },
        Capability::BlobRead {
            root_hash: hash,
            offset: 150,
            length: Some(100),
        },
        Capability::BlobRead {
            root_hash: hash,
            offset: 5,
            length: Some(1),
        },
        Capability::SiteWrite {
            site: site.clone(),
            path_prefix: "/docs/guide/".into(),
        },
        Capability::SiteWrite {
            site: site.clone(),
            path_prefix: "/any".into(),
        },
        Capability::PluginInvoke {
            plugin_id: "p".into(),
            resource: "chat/room1".into(),
        },
        Capability::AdminSession {
            scope: "session:read".into(),
        },
    ];
    for (parent, child) in parent_caps.iter().zip(narrowed.iter()) {
        assert!(
            child.check_attenuates(parent).is_ok(),
            "expected {} to be covered by {}",
            child.ability_name(),
            parent.ability_name()
        );
        assert!(
            verify_attenuation(std::slice::from_ref(parent), std::slice::from_ref(child)).is_ok()
        );
    }

    let expansions = [
        (
            Capability::MsgSend {
                room: "other".into(),
            },
            parent_caps[0].clone(),
        ),
        (
            Capability::MsgModerate {
                room: "lobby".into(),
            },
            parent_caps[0].clone(),
        ),
        (
            Capability::MediaSend {
                room: "lobby".into(),
            },
            parent_caps[1].clone(),
        ),
        (
            Capability::VpnForward {
                prefix: "2001:db8::/16".into(),
            },
            parent_caps[2].clone(),
        ),
        (
            Capability::VpnForward {
                prefix: "10.0.0.0/7".into(),
            },
            parent_caps[3].clone(),
        ),
        (
            Capability::VpnForward {
                prefix: "192.168.0.0/16".into(),
            },
            parent_caps[3].clone(),
        ),
        (
            Capability::BlobRead {
                root_hash: [0x22; BLOB_ROOT_HASH_LEN],
                offset: 100,
                length: Some(10),
            },
            parent_caps[4].clone(),
        ),
        (
            Capability::BlobRead {
                root_hash: hash,
                offset: 99,
                length: Some(10),
            },
            parent_caps[4].clone(),
        ),
        (
            Capability::BlobRead {
                root_hash: hash,
                offset: 100,
                length: Some(501),
            },
            parent_caps[4].clone(),
        ),
        (
            Capability::SiteWrite {
                site: site.clone(),
                path_prefix: "/docs2/".into(),
            },
            parent_caps[6].clone(),
        ),
        (
            Capability::SiteWrite {
                site: did(&identity(4)),
                path_prefix: "/docs/".into(),
            },
            parent_caps[6].clone(),
        ),
        (
            Capability::PluginInvoke {
                plugin_id: "other".into(),
                resource: "chat/x".into(),
            },
            parent_caps[8].clone(),
        ),
        (
            Capability::PluginInvoke {
                plugin_id: "p".into(),
                resource: "blobs/x".into(),
            },
            parent_caps[8].clone(),
        ),
        (
            Capability::AdminSession {
                scope: "admin".into(),
            },
            parent_caps[9].clone(),
        ),
    ];
    for (child, parent) in &expansions {
        assert!(matches!(
            child.check_attenuates(parent),
            Err(AuthError::CapabilityExpansion(_))
        ));
        assert!(
            verify_attenuation(std::slice::from_ref(parent), std::slice::from_ref(child)).is_err()
        );
    }
}

fn build_root(
    owner: &SignatureKeyPair,
    delegate: &SignatureKeyPair,
    caps: Vec<Capability>,
) -> Delegation {
    Delegation::issue(owner, did(delegate), did(owner), caps, base_lease(), None).unwrap()
}

#[test]
fn delegation_chain_attenuation_and_signature_round_trip() {
    let owner = identity(10);
    let delegate = identity(11);
    let sub = identity(12);
    let root = build_root(
        &owner,
        &delegate,
        vec![Capability::BlobRead {
            root_hash: [5_u8; BLOB_ROOT_HASH_LEN],
            offset: 0,
            length: Some(1000),
        }],
    );
    let leaf = root
        .attenuate(
            &delegate,
            did(&sub),
            vec![Capability::BlobRead {
                root_hash: [5_u8; BLOB_ROOT_HASH_LEN],
                offset: 10,
                length: Some(100),
            }],
            Lease::new(Some(100), 5000).unwrap(),
        )
        .unwrap();
    let encoded = root.encode().unwrap();
    let decoded = Delegation::decode(&encoded).unwrap();
    assert_eq!(decoded, root);
    assert_eq!(decoded.id().unwrap(), root.id().unwrap());

    let state = RevocationState::new();
    let verified = verify_chain(&[root.clone(), leaf.clone()], &time(500, 10), &state).unwrap();
    assert_eq!(verified.subject(), &did(&owner));
    assert_eq!(verified.leaf_audience(), &did(&sub));
    assert_eq!(verified.token_ids().len(), 2);
    assert_eq!(verified.leaf().unwrap(), &leaf);
    assert_eq!(verified.capabilities(), leaf.capabilities());

    // Expanded capability can be issued by a malicious delegate but fails verification.
    let expanded = Delegation::issue(
        &delegate,
        did(&sub),
        did(&owner),
        vec![Capability::BlobRead {
            root_hash: [5_u8; BLOB_ROOT_HASH_LEN],
            offset: 0,
            length: Some(2000),
        }],
        Lease::new(Some(100), 5000).unwrap(),
        Some(root.id().unwrap()),
    )
    .unwrap();
    assert!(matches!(
        verify_chain(&[root.clone(), expanded], &time(500, 10), &state),
        Err(AuthError::CapabilityExpansion(_))
    ));

    // Lease expansion is rejected even when capability is attenuated.
    let expanded_lease = Delegation::issue(
        &delegate,
        did(&sub),
        did(&owner),
        leaf.capabilities().to_vec(),
        Lease::new(Some(100), 20_000).unwrap(),
        Some(root.id().unwrap()),
    )
    .unwrap();
    assert_eq!(
        verify_chain(&[root.clone(), expanded_lease], &time(500, 10), &state),
        Err(AuthError::LeaseExpansion)
    );

    // Wrong proof link / wrong issuer / changed subject.
    let bad_parent = Delegation::issue(
        &delegate,
        did(&sub),
        did(&owner),
        leaf.capabilities().to_vec(),
        Lease::new(Some(100), 5000).unwrap(),
        Some(net_auth::TokenId::from_bytes([9_u8; 48])),
    )
    .unwrap();
    assert_eq!(
        verify_chain(&[root.clone(), bad_parent], &time(500, 10), &state),
        Err(AuthError::InvalidProofLink)
    );
    let bad_root = Delegation::issue(
        &owner,
        did(&delegate),
        did(&sub),
        vec![Capability::MsgSend {
            room: "lobby".into(),
        }],
        base_lease(),
        None,
    )
    .unwrap();
    assert_eq!(
        verify_chain(&[bad_root], &time(500, 10), &state),
        Err(AuthError::RootIssuerNotSubject)
    );
    assert_eq!(
        verify_chain(&[], &time(500, 10), &state),
        Err(AuthError::EmptyChain)
    );

    // Chain depth limit.
    let mut deep = vec![root.clone()];
    let mut signer = delegate;
    for index in 0_u8..u8::try_from(MAX_CHAIN_LEN).unwrap() {
        let next = identity(20_u8.wrapping_add(index));
        let prev = deep.last().unwrap();
        let child = Delegation::issue(
            &signer,
            did(&next),
            did(&owner),
            prev.capabilities().to_vec(),
            Lease::new(Some(100), 5000).unwrap(),
            Some(prev.id().unwrap()),
        )
        .unwrap();
        deep.push(child);
        signer = next;
    }
    assert!(deep.len() > MAX_CHAIN_LEN);
    assert_eq!(
        verify_chain(&deep, &time(500, 10), &state),
        Err(AuthError::ChainTooDeep)
    );
}

#[test]
fn leases_fail_closed_under_poor_time_confidence() {
    let owner = identity(30);
    let delegate = identity(31);
    let token = Delegation::issue(
        &owner,
        did(&delegate),
        did(&owner),
        vec![Capability::MsgSend {
            room: "lobby".into(),
        }],
        Lease::new(Some(100), 200).unwrap(),
        None,
    )
    .unwrap();
    let state = RevocationState::new();
    assert!(verify_chain(std::slice::from_ref(&token), &time(150, 0), &state).is_ok());
    assert_eq!(
        verify_chain(std::slice::from_ref(&token), &time(250, 0), &state),
        Err(AuthError::TokenExpired)
    );
    assert_eq!(
        verify_chain(std::slice::from_ref(&token), &time(50, 0), &state),
        Err(AuthError::TokenNotYetValid)
    );
    // Uncertainty spanning expiry fails closed.
    assert_eq!(
        verify_chain(std::slice::from_ref(&token), &time(150, 60), &state),
        Err(AuthError::InsufficientTimeConfidence)
    );
    // Uncertainty spanning not_before fails closed.
    assert_eq!(
        verify_chain(std::slice::from_ref(&token), &time(110, 20), &state),
        Err(AuthError::InsufficientTimeConfidence)
    );
    // Enough confidence inside the window succeeds.
    assert!(verify_chain(std::slice::from_ref(&token), &time(150, 20), &state).is_ok());
    assert!(matches!(
        Lease::new(Some(200), 200),
        Err(AuthError::InvalidLease(_))
    ));
    assert!(matches!(
        Lease::new(None, 0),
        Err(AuthError::InvalidLease(_))
    ));
    assert!(matches!(
        TimeConfidence::from_interval(10, 5),
        Err(AuthError::InvalidLease(_))
    ));
    // No not_before: wide confidence crossing expiry fails closed.
    let open_start = Delegation::issue(
        &owner,
        did(&delegate),
        did(&owner),
        vec![Capability::MsgSend {
            room: "lobby".into(),
        }],
        Lease::new(None, 200).unwrap(),
        None,
    )
    .unwrap();
    assert_eq!(
        verify_chain(std::slice::from_ref(&open_start), &time(190, 20), &state),
        Err(AuthError::InsufficientTimeConfidence)
    );
}

#[test]
fn revocation_epoch_bundles_and_replay_rejection() {
    let owner = identity(40);
    let delegate = identity(41);
    let authority = identity(42);
    let expected_authority = did(&authority);
    let token = build_root(
        &owner,
        &delegate,
        vec![Capability::MsgSend {
            room: "lobby".into(),
        }],
    );
    let token_id = token.id().unwrap();
    let mut state = RevocationState::new();
    let now = time(1_000, 10);

    let bundle1 = RevocationBundle::issue(&authority, 1, 900, vec![token_id]).unwrap();
    assert_eq!(bundle1.epoch(), 1);
    assert_eq!(bundle1.issued_at(), 900);
    assert_eq!(bundle1.revoked(), &[token_id]);
    assert_eq!(bundle1.issuer(), &expected_authority);
    bundle1.verify().unwrap();
    let encoded = bundle1.encode().unwrap();
    let decoded = RevocationBundle::decode(&encoded).unwrap();
    assert_eq!(decoded, bundle1);

    assert_eq!(
        state.apply_bundle(&bundle1, &did(&owner), &now),
        Err(AuthError::UntrustedRevocationIssuer)
    );
    state
        .apply_bundle(&bundle1, &expected_authority, &now)
        .unwrap();
    assert_eq!(state.epoch(), 1);
    assert!(state.is_revoked(&token_id));
    assert_eq!(
        verify_chain(std::slice::from_ref(&token), &time(500, 10), &state),
        Err(AuthError::Revoked)
    );

    // Replay of same epoch and older epoch rejected.
    assert_eq!(
        state.apply_bundle(&bundle1, &expected_authority, &now),
        Err(AuthError::RevocationReplay)
    );
    let stale_epoch = RevocationBundle::issue(&authority, 1, 950, Vec::new()).unwrap();
    assert_eq!(
        state.apply_bundle(&stale_epoch, &expected_authority, &now),
        Err(AuthError::RevocationReplay)
    );
    let older = RevocationBundle::issue(&authority, 0, 950, Vec::new());
    assert!(matches!(older, Err(AuthError::InvalidEncoding(_))));

    // Newer epoch clears tokens not listed.
    let bundle2 = RevocationBundle::issue(&authority, 2, 990, Vec::new()).unwrap();
    state
        .apply_bundle(&bundle2, &expected_authority, &now)
        .unwrap();
    assert_eq!(state.epoch(), 2);
    assert!(!state.is_revoked(&token_id));
    assert!(verify_chain(std::slice::from_ref(&token), &time(500, 10), &state).is_ok());

    // Time checks for future/stale bundles.
    let future = RevocationBundle::issue(&authority, 3, 2_000, Vec::new()).unwrap();
    assert!(matches!(
        state.apply_bundle(&future, &expected_authority, &time(1_000, 10)),
        Err(AuthError::RevocationLeaseInvalid(_))
    ));
    let stale = RevocationBundle::issue(&authority, 3, 10, Vec::new()).unwrap();
    let old_now = time(MAX_REVOCATION_BUNDLE_AGE_SECS + 1_000, 10);
    assert!(matches!(
        state.apply_bundle(&stale, &expected_authority, &old_now),
        Err(AuthError::RevocationLeaseInvalid(_))
    ));

    // Tampered signature fails verification.
    let mut tampered = encoded.clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 1;
    let bad = RevocationBundle::decode(&tampered).unwrap();
    assert_eq!(bad.verify(), Err(AuthError::InvalidSignature));
}

#[test]
fn invocation_binding_and_envelope_carriage() {
    let owner = identity(50);
    let delegate = identity(51);
    let leaf_did = did(&delegate);
    let root = build_root(
        &owner,
        &delegate,
        vec![Capability::MsgSend {
            room: "lobby".into(),
        }],
    );
    let leaf = root
        .attenuate(
            &delegate,
            leaf_did.clone(),
            vec![Capability::MsgSend {
                room: "lobby".into(),
            }],
            Lease::new(Some(100), 9000).unwrap(),
        )
        .unwrap();
    let session_binding = [0x44_u8; 48];
    let invocation = InvocationBinding::sign(
        &leaf,
        &delegate,
        Capability::MsgSend {
            room: "lobby".into(),
        },
        session_binding,
        Lease::new(Some(100), 8000).unwrap(),
    )
    .unwrap();
    assert_eq!(invocation.token_id(), leaf.id().unwrap());
    invocation
        .verify(&leaf, &session_binding, &time(500, 10))
        .unwrap();
    assert_eq!(
        invocation.verify(&leaf, &[0x45_u8; 48], &time(500, 10)),
        Err(AuthError::InvalidProofLink)
    );
    assert_eq!(
        invocation.verify(&leaf, &session_binding, &time(9000, 0)),
        Err(AuthError::TokenExpired)
    );

    // A self-signed invocation that is not bound to the leaf audience is rejected.
    let attacker = identity(99);
    let attacker_did = did(&attacker);
    let attacker_leaf = Delegation::issue(
        &attacker,
        attacker_did,
        did(&attacker),
        vec![Capability::MsgSend {
            room: "lobby".into(),
        }],
        Lease::new(Some(100), 9000).unwrap(),
        None,
    )
    .unwrap();
    let forged = InvocationBinding::sign(
        &attacker_leaf,
        &attacker,
        Capability::MsgSend {
            room: "lobby".into(),
        },
        session_binding,
        Lease::new(Some(100), 8000).unwrap(),
    )
    .unwrap();
    assert!(
        forged
            .verify(&leaf, &session_binding, &time(500, 10))
            .is_err()
    );
    assert!(
        invocation
            .verify(&attacker_leaf, &session_binding, &time(500, 10))
            .is_err()
    );
    let encoded = invocation.encode().unwrap();
    let decoded = InvocationBinding::decode(&encoded).unwrap();
    assert_eq!(decoded, invocation);
    assert_eq!(decoded.token_id(), invocation.token_id());

    // Expanded invocation capability is rejected at signing time.
    assert!(matches!(
        InvocationBinding::sign(
            &leaf,
            &delegate,
            Capability::MsgSend {
                room: "other".into()
            },
            session_binding,
            Lease::new(Some(100), 8000).unwrap()
        ),
        Err(AuthError::CapabilityExpansion(_))
    ));

    // E0 grant: 8-byte handle + 8-byte MAC.
    let mac_key = [0x77_u8; 32];
    let grant = E0Grant::mint(&root, &mac_key).unwrap();
    assert_eq!(grant.handle().len(), E0_GRANT_HANDLE_LEN);
    assert_eq!(grant.mac().len(), E0_GRANT_MAC_LEN);
    grant.verify(&root, &mac_key).unwrap();
    assert_eq!(
        grant.verify(&root, &[0x78_u8; 32]),
        Err(AuthError::InvalidSignature)
    );
    assert_eq!(
        grant.verify(&leaf, &mac_key),
        Err(AuthError::InvalidSignature)
    );
    let encoded_grant = grant.encode().unwrap();
    assert_eq!(encoded_grant.len(), 16);
    let decoded_grant = E0Grant::decode(&encoded_grant).unwrap();
    assert_eq!(decoded_grant, grant);
    assert_eq!(decoded_grant.verify(&root, &mac_key), Ok(()));
    assert!(matches!(
        E0Grant::mint(&root, &[1_u8; 8]),
        Err(AuthError::InvalidEncoding(_))
    ));
    assert!(E0Grant::decode(&[0_u8; 15]).is_err());

    // E1 per-session chain.
    let encoded_chain = encode_e1_session_chain(&[root.clone(), leaf.clone()]).unwrap();
    let decoded_chain = decode_e1_session_chain(&encoded_chain).unwrap();
    assert_eq!(decoded_chain, vec![root.clone(), leaf.clone()]);
    assert!(decode_e1_session_chain(&[]).is_err());

    // Carriage policy.
    assert!(validate_carriage(EnvelopeClass::E0, CarriageMode::E0SessionGrant).is_ok());
    assert!(validate_carriage(EnvelopeClass::E1, CarriageMode::E1SessionChain).is_ok());
    assert!(validate_carriage(EnvelopeClass::E2Plus, CarriageMode::E2PlusFullChain).is_ok());
    assert!(matches!(
        validate_carriage(EnvelopeClass::E0, CarriageMode::E1SessionChain),
        Err(AuthError::EnvelopeNotAllowed(_))
    ));
    assert!(matches!(
        validate_carriage(EnvelopeClass::E1, CarriageMode::E2PlusFullChain),
        Err(AuthError::EnvelopeNotAllowed(_))
    ));
    assert!(!per_message_chain_allowed(EnvelopeClass::E0));
    assert!(!per_message_chain_allowed(EnvelopeClass::E1));
    assert!(per_message_chain_allowed(EnvelopeClass::E2Plus));
}

#[test]
fn admin_session_token_and_management_commands() {
    let daemon = identity(60);
    let session = identity(61);
    let session_did = did(&session);
    let admin = mint_session_admin_token(
        &daemon,
        session_did.clone(),
        Lease::new(Some(100), 5000).unwrap(),
    )
    .unwrap();
    let state = RevocationState::new();
    let verified = verify_chain(std::slice::from_ref(&admin), &time(500, 10), &state).unwrap();
    assert_eq!(verified.subject(), &did(&daemon));
    assert_eq!(verified.leaf_audience(), &session_did);
    assert_eq!(verified.capabilities(), admin.capabilities());

    let ops = identity(62);
    let scoped = admin
        .attenuate(
            &session,
            did(&ops),
            vec![Capability::AdminSession {
                scope: "session:read".into(),
            }],
            Lease::new(Some(100), 4000).unwrap(),
        )
        .unwrap();
    let verified = verify_chain(&[admin, scoped], &time(500, 10), &state).unwrap();
    assert_eq!(verified.token_ids().len(), 2);

    // Subject change is rejected.
    let changed = Delegation::issue(
        &session,
        did(&ops),
        did(&ops),
        vec![Capability::AdminSession {
            scope: "session:read".into(),
        }],
        Lease::new(Some(100), 4000).unwrap(),
        Some(verified.token_ids()[0]),
    )
    .unwrap();
    assert_eq!(
        verify_chain(
            &[verified.chain()[0].clone(), changed],
            &time(500, 10),
            &state
        ),
        Err(AuthError::SubjectChanged)
    );
}
