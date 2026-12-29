// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Directory rules, cross-node exchange, and identity authorization.

use net_access::delivery::{DeliveryEvent, Refusal, TransferClass};
use net_access::exchange::{CatalogHost, DirectoryExchange, ExchangeMessage};
use net_access::identity::{DeviceRequest, DirectoryHost, DirectoryMark, DirectoryTerms};
use net_access::offline::{AdminBundle, AdminExport};
use net_access::protocol::IdentityRecord;

use super::*;

fn entry(name: &str) -> DeviceEntry {
    DeviceEntry {
        device_id: name.into(),
        encryption_key: EncryptionKeyPair::generate().unwrap().public_key().unwrap(),
    }
}

fn directory(root: &KeyPair, host: &str, version: u64, device: &DeviceEntry) -> DeviceDirectory {
    DeviceDirectory::issue(
        root,
        DirectoryTerms {
            version,
            expires_at: NOW + 1000,
            host: Some(DirectoryHost {
                endpoint: host.into(),
                mailbox: "home".into(),
            }),
            devices: vec![device.clone()],
            node_devices: Vec::new(),
        },
    )
    .unwrap()
}

/// Unsigned catalogs; the daemon supplies real signatures.
struct Plain;

impl CatalogHost for Plain {
    fn publish(&mut self, marks: &[DirectoryMark]) -> Option<Vec<u8>> {
        Some(serde_json::to_vec(marks).unwrap())
    }
    fn accept(&mut self, _: &str, catalog: &[u8]) -> Result<Vec<DirectoryMark>, AccessError> {
        Ok(serde_json::from_slice(catalog)?)
    }
}

struct Node {
    name: &'static str,
    owner: KeyPair,
    service: Shared,
    exchange: DirectoryExchange,
    client: ServerConnection,
}

struct Net {
    nodes: [Node; 2],
    now: u64,
    counter: u8,
    lose: usize,
}

impl Node {
    fn new(name: &'static str, peer: &str) -> Self {
        let owner = KeyPair::generate().unwrap();
        let service = memory_service(&owner);
        service
            .lock()
            .unwrap()
            .set_route_limit(Some(name.into()), Arc::new(|_| None));
        let client = session(&service, &owner, all_rules());
        let mut node = Self {
            name,
            owner,
            service,
            exchange: DirectoryExchange::default(),
            client,
        };
        node.event(DeliveryEvent::Linked(peer.into()), 0);
        node
    }

    fn event(&mut self, event: DeliveryEvent, now: u64) {
        self.exchange
            .handle(event, &self.service, &mut Plain, now, NOW);
    }

    fn receive(&mut self, from: &str, message: ExchangeMessage, now: u64) {
        self.event(
            DeliveryEvent::Received {
                peer: from.into(),
                class: TransferClass::Directory,
                bytes: message.encode().unwrap(),
            },
            now,
        );
    }

    fn host(&self, directory: &DeviceDirectory) -> Result<u64, AccessError> {
        let binding =
            DirectoryBinding::create(&self.owner, "home", directory.body.identity.clone(), NOW)
                .unwrap();
        self.service.lock().unwrap().publish_device_directory_owner(
            "home",
            directory,
            Some(&binding),
        )
    }

    fn lookup(&mut self, identity: &str) -> IdentityRecord {
        match self
            .client
            .request(
                Request::ResolveIdentity {
                    identity: identity.into(),
                },
                NOW,
            )
            .unwrap()
        {
            Response::Identity { record } => *record,
            other => panic!("{other:?}"),
        }
    }

    fn poll(&mut self, now: u64, id: [u8; 16]) -> Option<Vec<u8>> {
        let mut sent = None;
        self.exchange
            .poll(&self.service, &mut Plain, now, NOW, |_, bytes| {
                sent = Some(bytes);
                Some(id)
            });
        sent
    }
}

impl Net {
    fn new() -> Self {
        Self {
            nodes: [Node::new("a", "b"), Node::new("b", "a")],
            now: 0,
            counter: 0,
            lose: 0,
        }
    }

    fn step(&mut self) {
        self.now += 500;
        for from in 0..2 {
            let to = 1 - from;
            self.counter = self.counter.wrapping_add(1);
            let (source, target, id) = (
                self.nodes[from].name,
                self.nodes[to].name,
                [self.counter; 16],
            );
            let Some(bytes) = self.nodes[from].poll(self.now, id) else {
                continue;
            };
            let failure = if self.lose > 0 {
                self.lose -= 1;
                Some(Refusal::Busy)
            } else {
                self.nodes[to].event(
                    DeliveryEvent::Received {
                        peer: source.into(),
                        class: TransferClass::Directory,
                        bytes,
                    },
                    self.now,
                );
                None
            };
            self.nodes[from].event(
                DeliveryEvent::Finished {
                    peer: target.into(),
                    id,
                    failure,
                },
                self.now,
            );
        }
    }

    fn run(&mut self) {
        for _ in 0..80 {
            self.step();
        }
    }
}

#[test]
fn directories_propagate_despite_failed_transfers() {
    let mut net = Net::new();
    net.lose = 3;
    let root = KeyPair::generate().unwrap();
    let id = root.public_key().identifier();
    let device = entry("phone");
    let first = directory(&root, "a", 1, &device);
    assert_eq!(net.nodes[1].host(&first), Err(AccessError::BindingMismatch));
    net.nodes[0].host(&first).unwrap();
    net.run();
    assert!(net.nodes[0].lookup(&id).local);
    let learned = net.nodes[1].lookup(&id);
    assert!(!learned.local);
    assert_eq!(learned.usable(&id).unwrap(), first);

    // An advertisement ahead of the held copy is stale until fetched.
    let second = directory(&root, "a", 2, &device);
    net.nodes[0].host(&second).unwrap();
    net.step();
    assert_eq!(
        net.nodes[1].lookup(&id).usable(&id),
        Err(AccessError::Expired)
    );
    net.run();
    assert_eq!(net.nodes[1].lookup(&id).usable(&id).unwrap(), second);

    // Later steps are quiet.
    assert!(net.nodes[0].poll(net.now, [0; 16]).is_none());
    assert!(net.nodes[1].poll(net.now, [0; 16]).is_none());
}

#[test]
fn peers_cannot_plant_directories() {
    let mut node = Node::new("b", "a");
    let root = KeyPair::generate().unwrap();
    let id = root.public_key().identifier();
    let device = entry("phone");
    let good = directory(&root, "a", 2, &device);
    let body = |directory: &DeviceDirectory| ExchangeMessage::Body {
        directory: Box::new(directory.clone()),
    };
    let advertise = |node: &mut Node, from: &str, directory: &DeviceDirectory| {
        node.receive(
            from,
            ExchangeMessage::Catalog {
                catalog: Plain.publish(&[directory.mark().unwrap()]).unwrap(),
            },
            10,
        );
    };

    node.receive("a", body(&good), 1);
    assert_eq!(node.lookup(&id).directory, None, "unrequested");

    let elsewhere = directory(&root, "c", 2, &device);
    advertise(&mut node, "a", &elsewhere);
    node.receive("a", body(&elsewhere), 11);
    assert_eq!(node.lookup(&id).directory, None, "signed for another host");

    let third = directory(&root, "a", 3, &device);
    advertise(&mut node, "a", &third);
    node.receive("a", body(&good), 12);
    assert_eq!(node.lookup(&id).directory, None, "older than advertised");
    let mut forged = third.clone();
    forged.signature = good.signature.clone();
    node.receive("a", body(&forged), 13);
    assert_eq!(node.lookup(&id).directory, None, "forged");
    node.receive("a", body(&third), 14);
    assert_eq!(node.lookup(&id).directory, Some(third.clone()));

    // The identity moves to another host only with a newer version.
    node.event(DeliveryEvent::Linked("c".into()), 20);
    advertise(&mut node, "c", &elsewhere);
    node.receive("c", body(&elsewhere), 21);
    assert_eq!(node.lookup(&id).directory, Some(third));
    let moved = directory(&root, "c", 4, &device);
    advertise(&mut node, "c", &moved);
    node.receive("c", body(&moved), 22);
    assert_eq!(node.lookup(&id).directory, Some(moved));

    // Catalogs are bounded.
    let many: Vec<_> = (0..50)
        .map(|index| DirectoryMark {
            identity: format!("{index:096x}"),
            version: 1,
            digest: "0".repeat(96),
        })
        .collect();
    assert!(
        node.service
            .lock()
            .unwrap()
            .learn_advertised("a", many)
            .is_err()
    );

    // Only hosted directories are served.
    node.receive("a", ExchangeMessage::Fetch { identity: id }, 30);
    node.poll(40, [1; 16]).unwrap();
    node.event(
        DeliveryEvent::Finished {
            peer: "a".into(),
            id: [1; 16],
            failure: None,
        },
        41,
    );
    assert!(node.poll(50, [2; 16]).is_none());
}

#[test]
fn identity_requests_follow_the_authorization_matrix() {
    let root = KeyPair::generate().unwrap();
    let id = root.public_key().identifier();
    let owner = KeyPair::generate().unwrap();
    let service = memory_service(&owner);
    let request = || Request::ResolveIdentity {
        identity: id.clone(),
    };
    for candidate in all_rules() {
        let expected = candidate.capability == IntegrationCapability::DirectoryResolve;
        let mut client = session(&service, &owner, vec![candidate.clone()]);
        assert_eq!(
            allowed(&client.request(request(), NOW)),
            expected,
            "{candidate:?}"
        );
    }
    for (scope, expected) in [(id.as_str(), true), ("home", false)] {
        let scoped = CapabilityRule {
            capability: IntegrationCapability::DirectoryResolve,
            resources: vec![ResourceSelector::one(
                ResourceKind::Mailbox,
                ResourceId::new(scope).unwrap(),
            )],
        };
        let mut client = session(&service, &owner, vec![scoped]);
        assert_eq!(allowed(&client.request(request(), NOW)), expected);
    }
    let app = KeyPair::generate().unwrap();
    let grant = grant(&service, &owner, &app, all_rules());
    let handshake = Handshake::new(grant.id().unwrap(), &app.public_key())
        .unwrap()
        .offering(&[]);
    let mut connection = ServerConnection::new(service.clone());
    let challenge = connection.challenge(handshake.hello()).unwrap();
    let proof = handshake
        .answer(&grant.body.issuer, &challenge, &app)
        .unwrap();
    connection
        .complete(handshake.hello(), &challenge, &proof, NOW, 3600)
        .unwrap();
    assert!(matches!(
        connection.request(request(), NOW),
        Ok(Response::Error {
            code: ErrorCode::Unsupported
        })
    ));
}

#[test]
fn enrollment_and_succession_rules() {
    let root = KeyPair::generate().unwrap();
    let device = entry("phone");
    let mut request = DeviceRequest {
        device: device.clone(),
        node: false,
    };
    let shown = request.fingerprint().unwrap();
    assert!(request.confirm("", false).is_err());
    assert!(request.confirm(&shown[..9], false).is_err());
    assert_eq!(
        request
            .confirm(&shown.replace('-', " ").to_uppercase(), false)
            .unwrap(),
        device
    );
    request.node = true;
    assert_eq!(
        request.confirm(&shown, true),
        Err(AccessError::Authentication)
    );
    let shown = request.fingerprint().unwrap();
    assert!(request.confirm(&shown, false).is_err());
    assert!(request.confirm(&shown, true).is_ok());

    let first = directory(&root, "a", 1, &device);
    let second = directory(&root, "a", 2, &device);
    let fork = directory(&root, "a", 2, &entry("other"));
    let mark = second.mark().unwrap();
    assert_eq!(DirectoryMark::from_locator(&mark.locator()).unwrap(), mark);
    assert!(DirectoryMark::from_locator(&mark.locator().replace("/2/", "/02/")).is_err());
    assert_eq!(
        mark.succeeds(&first.mark().unwrap()),
        Err(AccessError::Rollback)
    );
    assert_eq!(
        mark.succeeds(&fork.mark().unwrap()),
        Err(AccessError::Conflict)
    );
    assert_eq!(mark.succeeds(&mark), Ok(false));
    assert_eq!(second.check_fresh(NOW + 1000), Err(AccessError::Expired));

    let mut terms = second.terms();
    terms.node_devices = vec!["ghost".into()];
    assert!(DeviceDirectory::issue(&root, terms).is_err());
    let renewed = DeviceDirectory::issue(
        &root,
        DirectoryTerms {
            node_devices: vec!["phone".into()],
            ..second.terms()
        },
    )
    .unwrap();
    let next = renewed
        .with_added_device(&root, 3, entry("laptop"))
        .unwrap();
    assert!(next.is_node("phone") && next.body.host == second.body.host);
    assert!(
        next.with_removed_device(&root, 4, "phone")
            .unwrap()
            .body
            .node_devices
            .is_empty()
    );
}

#[test]
fn offline_bundles_carry_only_signed_requests_for_one_node() {
    let (owner, service) = (KeyPair::generate().unwrap(), KeyPair::generate().unwrap());
    let export = AdminExport::capture(|_| {
        Ok::<_, AccessError>(AdminResponse::Info {
            owner: owner.public_key(),
            service: service.public_key(),
            revocation_epoch: 0,
            local_control: String::new(),
            remote_certificate: Vec::new(),
            remote_tls_fingerprint: [0; 32],
        })
    })
    .unwrap();
    export.check(&owner.public_key()).unwrap();
    assert!(export.check(&service.public_key()).is_err());
    let mut bundle = export.bundle().unwrap();
    assert!(bundle.clone().open(&service.public_key()).is_err());
    assert!(
        bundle
            .push(AdminRequest::DenyPairing { id: [0; 24] })
            .is_err()
    );
    assert!(
        bundle
            .push(AdminRequest::DenyPairing { id: [0; 24] })
            .is_err()
    );
    let record = RevocationEpoch::create(&owner, 1, Vec::new(), NOW).unwrap();
    bundle
        .push(AdminRequest::SubmitRevocation { record })
        .unwrap();
    assert_eq!(
        bundle.clone().open(&owner.public_key()),
        Err(AccessError::BindingMismatch)
    );
    let mut tampered = serde_json::to_value(&bundle).unwrap();
    tampered["requests"][0] =
        serde_json::to_value(AdminRequest::DenyPairing { id: [0; 24] }).unwrap();
    let tampered: AdminBundle = serde_json::from_value(tampered).unwrap();
    assert!(tampered.open(&service.public_key()).is_err());
    assert_eq!(bundle.open(&service.public_key()).unwrap().len(), 1);
}
