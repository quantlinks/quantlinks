// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Session attenuation, negotiation strictness, and the published schema.

use net_access::IntegrationCapability as C;
use net_access::ResourceKind as K;
use net_access::capability::{capability_applies_to, narrow};

use super::*;

fn one(capability: C, kind: K, id: &str) -> CapabilityRule {
    CapabilityRule {
        capability,
        resources: vec![ResourceSelector::one(kind, ResourceId::new(id).unwrap())],
    }
}

fn attenuate(rules: &[CapabilityRule]) -> Request {
    Request::Attenuate {
        rules: rules.to_vec(),
    }
}

fn list() -> Request {
    Request::ListResources { kind: K::Interface }
}

fn visible(client: &mut ServerConnection) -> usize {
    match client.request(list(), NOW).unwrap() {
        Response::Resources { resources, .. } => resources.len(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn attenuation_narrows_one_session_and_never_widens() {
    let owner = KeyPair::generate().unwrap();
    let service = memory_service(&owner);
    let app = KeyPair::generate().unwrap();
    let issued = grant(&service, &owner, &app, all_rules());
    let mut client = connect(&service, &issued, &app).unwrap();
    let mut sibling = connect(&service, &issued, &app).unwrap();

    let kept = vec![one(C::InterfaceRead, K::Interface, "iface")];
    assert_eq!(
        client.request(attenuate(&kept), NOW).unwrap(),
        Response::Attenuated {
            rules: kept.clone()
        }
    );
    assert_eq!(visible(&mut client), 1);
    let change = Request::ApplyChange {
        change: enable(&service),
        idempotency_key: None,
    };
    assert!(!allowed(&client.request(change.clone(), NOW)));
    for wider in [
        vec![rule(C::InterfaceRead, K::Interface)],
        vec![one(C::InterfaceRead, K::Interface, "other")],
        vec![rule(C::InterfaceConfigure, K::Interface)],
    ] {
        assert!(matches!(
            client.request(attenuate(&wider), NOW),
            Err(AccessError::Denied)
        ));
    }
    assert_eq!(visible(&mut client), 1);
    assert!(client.request(attenuate(&kept), NOW).is_ok());
    client.request(attenuate(&[]), NOW).unwrap();
    assert_eq!(visible(&mut client), 0);
    assert!(client.request(Request::GetRevocationEpoch, NOW).is_ok());

    assert!(sibling.request(change, NOW).is_ok());
    assert_eq!(
        service.lock().unwrap().snapshot().unwrap().grants,
        vec![issued.clone()]
    );
    service
        .lock()
        .unwrap()
        .revoke_grant(&issued.id().unwrap())
        .unwrap();
    assert!(!allowed(&client.request(attenuate(&[]), NOW)));
    assert!(client.request(list(), NOW).is_err());
}

#[test]
fn attenuation_authorization_matrix() {
    let owner = KeyPair::generate().unwrap();
    let service = memory_service(&owner);
    let device = EncryptionKeyPair::generate().unwrap();
    let object = seal(&device, "mail", b"matrix", NOW);
    service
        .lock()
        .unwrap()
        .receive_object(object.clone(), NOW)
        .unwrap();
    let target = net_access::transfer::object_resource_id(&object.id).unwrap();
    let cases = [
        (
            C::InterfaceConfigure,
            K::Interface,
            "iface",
            Request::ApplyChange {
                change: enable(&service),
                idempotency_key: None,
            },
        ),
        (
            C::ObjectList,
            K::Mailbox,
            "mail",
            Request::ListObjects {
                mailbox: "mail".into(),
            },
        ),
        (
            C::ObjectTransfer,
            K::Object,
            target.as_str(),
            Request::RequestRead {
                object_id: object.id.clone(),
                mailbox: "mail".into(),
                offset: 0,
                length: 10,
            },
        ),
        (
            C::ObjectSend,
            K::Object,
            target.as_str(),
            Request::RequestWrite {
                object_id: object.id.clone(),
                mailbox: "mail".into(),
                length: 10,
                destination: None,
            },
        ),
        (
            C::DirectoryResolve,
            K::Mailbox,
            "mail",
            Request::ResolveDirectory {
                mailbox: "mail".into(),
            },
        ),
        (
            C::ServiceRegister,
            K::Service,
            "service:echo",
            Request::RegisterService {
                service_id: "echo".into(),
                mode: ServiceStreamMode::Echo,
            },
        ),
    ];
    for (capability, kind, id, request) in cases {
        for (kept, expected) in [
            (vec![rule(capability, kind)], true),
            (vec![one(capability, kind, id)], true),
            (vec![one(capability, kind, "elsewhere")], false),
            (vec![], false),
        ] {
            let mut client = session(&service, &owner, all_rules());
            client.request(attenuate(&kept), NOW).unwrap();
            assert_eq!(
                allowed(&client.request(request.clone(), NOW)),
                expected,
                "{capability:?}"
            );
        }
    }
}

#[test]
fn attenuation_scopes_pending_operations() {
    let owner = KeyPair::generate().unwrap();
    let service = memory_service(&owner);
    service
        .lock()
        .unwrap()
        .resources_mut()
        .register(
            K::Peer,
            ResourceId::new("peer").unwrap(),
            ResourceSchema::declare(&[], &["petname"]),
            BTreeMap::from([("petname".to_owned(), 1.into())]),
            BTreeMap::new(),
        )
        .unwrap();
    let revision = service
        .lock()
        .unwrap()
        .snapshot()
        .unwrap()
        .resources
        .into_iter()
        .find(|r| r.snapshot.id.as_str() == "peer")
        .unwrap()
        .snapshot
        .revision;
    let app = KeyPair::generate().unwrap();
    let issued = grant(&service, &owner, &app, all_rules());
    let mut client = connect(&service, &issued, &app).unwrap();
    let Response::Operation { operation } = client
        .request(
            Request::ApplyChange {
                change: ChangeRequest {
                    resource: ResourceId::new("peer").unwrap(),
                    expected_revision: revision,
                    set: BTreeMap::from([("petname".to_owned(), 2.into())]),
                },
                idempotency_key: None,
            },
            NOW,
        )
        .unwrap()
    else {
        panic!("expected a pending operation");
    };
    let id = operation.pending.body.id.clone();
    client
        .request(attenuate(&[one(C::ContactManage, K::Peer, "peer")]), NOW)
        .unwrap();
    assert!(
        client
            .request(Request::GetOperation { id: id.clone() }, NOW)
            .is_ok()
    );
    client.request(attenuate(&[]), NOW).unwrap();
    assert!(
        client
            .request(Request::CancelOperation { id: id.clone() }, NOW)
            .is_err()
    );
    assert_eq!(
        client.request(Request::ListOperations, NOW).unwrap(),
        Response::Operations { operations: vec![] }
    );
    let mut sibling = connect(&service, &issued, &app).unwrap();
    assert!(
        sibling
            .request(Request::CancelOperation { id }, NOW)
            .is_ok()
    );
}

#[test]
fn negotiated_narrowing_is_always_contained() {
    // Deterministic sweep over every pair of capability and kind.
    let capabilities: Vec<C> = all_rules().iter().map(|r| r.capability).collect();
    let kinds = [
        K::Node,
        K::Radio,
        K::Interface,
        K::Link,
        K::Peer,
        K::Path,
        K::Service,
        K::Mailbox,
        K::Object,
    ];
    let ids = ["a", "b"].map(|id| ResourceId::new(id).unwrap());
    let mut universe = Vec::new();
    for &capability in &capabilities {
        for kind in kinds {
            if capability_applies_to(capability, kind) {
                universe.push(rule(capability, kind));
                for id in &ids {
                    universe.push(one(capability, kind, id.as_str()));
                }
            }
        }
    }
    let points: Vec<_> = capabilities
        .iter()
        .flat_map(|&c| {
            kinds
                .iter()
                .flat_map(move |&k| (0..2).map(move |i| (c, k, i)))
        })
        .collect();
    let covers = |r: &CapabilityRule, (c, k, i): (C, K, usize)| r.allows(c, k, &ids[i]);
    for parent in &universe {
        for child in &universe {
            let contained = points
                .iter()
                .all(|&p| !covers(child, p) || covers(parent, p))
                && (parent.resources[0].id.is_none() || child.resources[0].id.is_some());
            let result = narrow(std::slice::from_ref(parent), std::slice::from_ref(child));
            assert_eq!(result.is_ok(), contained);
        }
    }
    assert!(narrow(&universe, &vec![universe[0].clone(); 65]).is_err());
    assert!(narrow(&universe, &[one(C::InterfaceRead, K::Interface, "a")]).is_ok());
    let blank: CapabilityRule = serde_json::from_value(serde_json::json!({
        "capability": "interface-read", "resources": [{"kind": "interface", "id": ""}]
    }))
    .unwrap();
    assert!(narrow(&universe, &[blank]).is_err());
}

#[test]
fn unagreed_capabilities_and_versions_fail_before_mutation() {
    let owner = KeyPair::generate().unwrap();
    let service = memory_service(&owner);
    let app = KeyPair::generate().unwrap();
    let issued = grant(&service, &owner, &app, all_rules());
    let hello = Handshake::new(issued.id().unwrap(), &app.public_key())
        .unwrap()
        .offering(&[]);
    let mut client = ServerConnection::new(service.clone());
    let mut newer = hello.hello().clone();
    newer.version += 1;
    assert!(client.challenge(&newer).is_err());
    let challenge = client.challenge(hello.hello()).unwrap();
    let proof = hello.answer(&owner.public_key(), &challenge, &app).unwrap();
    client
        .complete(hello.hello(), &challenge, &proof, NOW, 60)
        .unwrap();
    assert_eq!(
        client.request(attenuate(&[]), NOW).unwrap(),
        Response::Error {
            code: ErrorCode::Unsupported
        }
    );
    assert_eq!(visible(&mut client), 1);

    // A server that signs a capability nobody offered is refused.
    let mut forged = challenge.clone();
    forged.capabilities = vec!["delivery".into()];
    let mut message = b"quantlinks.integration.challenge.v1\0".to_vec();
    message.extend(
        serde_json::to_vec(&(
            hello.hello(),
            &forged.owner,
            &forged.server,
            (forged.server_nonce, &forged.capabilities),
        ))
        .unwrap(),
    );
    forged.signature = owner.sign(&message).unwrap();
    assert!(hello.answer(&owner.public_key(), &forged, &app).is_err());
}

fn resigned(object: &ObjectDocument, sender: &KeyPair, from: &str, to: &str) -> Vec<u8> {
    let body = serde_json::to_string(&object.body).unwrap();
    assert!(body.contains(from));
    let body = body.replace(from, to);
    let mut message = b"quantlinks.integration.object.v2\0".to_vec();
    message.extend(body.as_bytes());
    let signature = sender.sign(&message).unwrap();
    let mut out = b"QLO2".to_vec();
    out.extend((body.len() as u32).to_be_bytes());
    out.extend((signature.as_bytes().len() as u32).to_be_bytes());
    out.extend(body.as_bytes());
    out.extend(signature.as_bytes());
    for chunk in &object.chunks {
        out.extend(chunk);
    }
    out
}

#[test]
fn compressed_objects_are_rejected_even_when_signed() {
    let device = EncryptionKeyPair::generate().unwrap();
    let sender = KeyPair::generate().unwrap();
    let object = ObjectDocument::seal(
        &sender,
        Recipient {
            mode: ContentMode::PersonalEndpoint,
            mailbox: "mail".into(),
        },
        &[RecipientKey {
            key_id: device.key_id().into(),
            key: device.public_key().unwrap(),
        }],
        ObjectMetadata {
            filename: "a".into(),
            media_type: "text/plain".into(),
            length: 4,
        },
        b"aaaa",
        NOW,
        NOW + 60,
    )
    .unwrap();
    let plain = "\"encoding\":\"identity\"";
    assert!(ObjectDocument::decode(&resigned(&object, &sender, plain, plain)).is_ok());
    for encoding in ["gzip", "zstd", "deflate", "br", ""] {
        let bytes = resigned(
            &object,
            &sender,
            plain,
            &format!("\"encoding\":\"{encoding}\""),
        );
        assert!(ObjectDocument::decode(&bytes).is_err());
        let header = net_access::content::header_length(&bytes).unwrap();
        assert!(ObjectHeader::parse(&bytes[..header]).is_err());
    }
    // A declared length that disagrees with the sealed bytes is refused at sealing.
    let mut stretched = object.clone();
    stretched.body.length = 1_000;
    assert!(ObjectDocument::decode(&resigned(&stretched, &sender, plain, plain)).is_err());
}

#[cfg(feature = "schema")]
#[test]
fn schema_describes_every_method_in_canonical_order() {
    let schema = net_access::schema::document().unwrap();
    let defs = &schema["$defs"];
    assert_eq!(
        defs["Grant"]["x-order"],
        serde_json::json!(["body", "signature"])
    );
    assert_eq!(defs["GrantBody"]["x-order"][7], "pairing_id");
    assert!(
        !defs["GrantBody"]["required"]
            .as_array()
            .unwrap()
            .contains(&"server".into())
    );
    let methods: Vec<&str> = defs["Request"]["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            assert_eq!(v["x-order"][0], "method");
            v["properties"]["method"]["const"].as_str().unwrap()
        })
        .collect();
    for (method, capability) in net_access::protocol::GATED_METHODS {
        assert!(methods.contains(method), "{method}");
        assert!(net_access::protocol::CAPABILITIES.contains(capability));
    }
    let domains = schema["x-quantlinks"]["domains"].as_array().unwrap();
    assert!(domains.contains(&"quantlinks.integration.grant.v1".into()));
    for name in defs.as_object().unwrap().keys() {
        assert!(
            !name.ends_with(|c: char| c.is_ascii_digit()),
            "name clash {name}"
        );
    }
}
