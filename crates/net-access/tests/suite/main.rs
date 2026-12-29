// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Shared fixtures for in-process access service tests.
#![allow(
    clippy::redundant_pub_crate,
    clippy::many_single_char_names,
    clippy::manual_is_multiple_of,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::assert_is_empty,
    clippy::cast_possible_truncation,
    clippy::clone_on_ref_ptr,
    clippy::disallowed_methods,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::items_after_statements,
    clippy::missing_docs_in_private_items,
    clippy::needless_pass_by_value,
    clippy::panic,
    clippy::redundant_clone,
    clippy::shadow_reuse,
    clippy::shadow_unrelated,
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::arbitrary_source_item_ordering,
    clippy::doc_markdown,
    clippy::single_match_else,
    clippy::map_unwrap_or,
    clippy::missing_panics_doc,
    clippy::match_same_arms,
    clippy::implicit_clone,
    clippy::redundant_closure,
    clippy::uninlined_format_args,
    clippy::cloned_instead_of_copied,
    clippy::match_wildcard_for_single_variants,
    clippy::needless_collect,
    clippy::if_not_else,
    clippy::str_to_string,
    clippy::shadow_same,
    clippy::significant_drop_tightening,
    clippy::significant_drop_in_scrutinee,
    clippy::missing_const_for_fn,
    clippy::let_underscore_must_use,
    clippy::used_underscore_binding,
    clippy::similar_names,
    clippy::manual_let_else,
    clippy::wildcard_imports,
    clippy::integer_division,
    clippy::large_futures,
    clippy::struct_field_names,
    clippy::option_if_let_else,
    clippy::too_many_arguments,
    clippy::let_underscore_untyped,
    clippy::float_cmp,
    clippy::unused_self,
    clippy::struct_excessive_bools,
    clippy::empty_line_after_doc_comments,
    clippy::needless_raw_string_hashes,
    clippy::redundant_closure_for_method_calls,
    unused_qualifications,
    reason = "integration tests use concise fixtures and assertions"
)]

mod contract;
mod delivery;
mod foundations;
mod identities;
mod presence;
mod relay;
mod revocation;
mod transport;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use net_access::*;

const NOW: u64 = 1_800_000_000;

type Shared = Arc<Mutex<AccessService>>;

fn rule(capability: IntegrationCapability, kind: ResourceKind) -> CapabilityRule {
    CapabilityRule {
        capability,
        resources: vec![ResourceSelector::kind(kind)],
    }
}

fn all_rules() -> Vec<CapabilityRule> {
    use IntegrationCapability as C;
    use ResourceKind as K;
    [
        (C::NetworkObserve, K::Node),
        (C::InterfaceRead, K::Interface),
        (C::InterfaceConfigure, K::Interface),
        (C::RadioRead, K::Radio),
        (C::RadioConfigure, K::Radio),
        (C::PeerRead, K::Peer),
        (C::ContactManage, K::Peer),
        (C::PathRead, K::Path),
        (C::ServiceRead, K::Service),
        (C::ServiceRegister, K::Service),
        (C::ObjectList, K::Mailbox),
        (C::ObjectTransfer, K::Object),
        (C::ObjectSend, K::Object),
        (C::DirectoryResolve, K::Mailbox),
        (C::DirectoryPublish, K::Mailbox),
        (C::AccessRequest, K::Node),
    ]
    .into_iter()
    .map(|(capability, kind)| rule(capability, kind))
    .collect()
}

fn local_pair() -> (Channel, Channel) {
    net_access::local::pair().unwrap()
}

fn temp_dir() -> PathBuf {
    let name = net_access::key::hex_bytes_for_platform(&net_crypto::random_array::<8>().unwrap());
    let dir = std::env::temp_dir().join(format!("ql-suite-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn seal(device: &EncryptionKeyPair, mailbox: &str, bytes: &[u8], created: u64) -> ObjectDocument {
    ObjectDocument::seal(
        &KeyPair::generate().unwrap(),
        Recipient {
            mode: ContentMode::PersonalEndpoint,
            mailbox: mailbox.into(),
        },
        &[RecipientKey {
            key_id: device.key_id().into(),
            key: device.public_key().unwrap(),
        }],
        ObjectMetadata {
            filename: "a.bin".into(),
            media_type: "application/octet-stream".into(),
            length: bytes.len() as u64,
        },
        bytes,
        created,
        created + 1000,
    )
    .unwrap()
}

fn interface_schema() -> ResourceSchema {
    ResourceSchema::declare(&["enabled"], &[])
}

fn resources() -> ResourceStore {
    let mut store = ResourceStore::default();
    store
        .register(
            ResourceKind::Interface,
            ResourceId::new("iface").unwrap(),
            interface_schema(),
            BTreeMap::from([("enabled".to_owned(), false.into())]),
            BTreeMap::new(),
        )
        .unwrap();
    store
}

fn enable(service: &Shared) -> ChangeRequest {
    let guard = service.lock().unwrap();
    let id = ResourceId::new("iface").unwrap();
    let revision = guard
        .public_snapshot()
        .unwrap()
        .resources
        .into_iter()
        .find(|record| record.snapshot.id == id)
        .unwrap()
        .snapshot
        .revision;
    ChangeRequest {
        resource: id,
        expected_revision: revision,
        set: BTreeMap::from([("enabled".to_owned(), true.into())]),
    }
}

fn memory_service(owner: &KeyPair) -> Shared {
    Arc::new(Mutex::new(
        AccessService::new(
            owner.duplicate().unwrap(),
            resources(),
            ObjectStore::default(),
        )
        .unwrap(),
    ))
}

fn grant(service: &Shared, owner: &KeyPair, app: &KeyPair, rules: Vec<CapabilityRule>) -> Grant {
    let grant = Grant::issue(owner, app.public_key(), rules, NOW - 10, NOW + 100_000).unwrap();
    service
        .lock()
        .unwrap()
        .register_grant(grant.clone(), NOW)
        .unwrap();
    grant
}

fn connect(
    service: &Shared,
    grant: &Grant,
    app: &KeyPair,
) -> Result<ServerConnection, AccessError> {
    let handshake = Handshake::new(grant.id()?, &app.public_key())?;
    let mut connection = ServerConnection::new(service.clone());
    let challenge = connection.challenge(handshake.hello())?;
    let proof = handshake.answer(&grant.body.issuer, &challenge, app)?;
    connection.complete(handshake.hello(), &challenge, &proof, NOW, 3600)?;
    Ok(connection)
}

fn session(service: &Shared, owner: &KeyPair, rules: Vec<CapabilityRule>) -> ServerConnection {
    let app = KeyPair::generate().unwrap();
    let grant = grant(service, owner, &app, rules);
    connect(service, &grant, &app).unwrap()
}

fn allowed(result: &Result<Response, AccessError>) -> bool {
    !matches!(
        result,
        Err(AccessError::Denied
            | AccessError::Revoked
            | AccessError::Authentication
            | AccessError::Expired)
            | Ok(Response::Error { .. })
    )
}

#[test]
fn published_vectors_match() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/vectors/access-v2.json"
    );
    // The published crate does not carry the repository's vector directory.
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let document: serde_json::Value = serde_json::from_str(&text).unwrap();
    for vector in document["vectors"].as_array().unwrap() {
        if let Err(error) = conformance::check(
            vector["kind"].as_str().unwrap(),
            &vector["input"],
            &vector["expected"],
        ) {
            panic!("{}: {error}", vector["id"]);
        }
    }
}
