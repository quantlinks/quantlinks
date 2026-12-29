// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Delivery reliability, admission, and mailbox-scoped authorization.

use net_access::command::{IngressPolicy, OwnerCommand, SignedCommand};
use net_access::delivery::{
    DeliveryEngine, DeliveryEvent, DeliveryHost, DeliveryState, Envelope, OfferDecision, Refusal,
    TransferClass, backoff_ms, object_transfer_id,
};

use super::*;

struct Host(Shared);

impl Host {
    fn key(id: &ObjectId) -> [u8; 48] {
        id.as_bytes().try_into().unwrap()
    }
}

impl DeliveryHost for Host {
    fn offer(&mut self, peer: &str, object: &ObjectId, total: u64) -> OfferDecision {
        self.0.lock().unwrap().offer_ingress(peer, object, total)
    }
    fn commit(&mut self, peer: &str, object: &ObjectId, bytes: &[u8]) -> Result<(), AccessError> {
        let document = ObjectDocument::decode(bytes)?;
        if document.id != *object {
            return Err(AccessError::Authentication);
        }
        let header = document.checked(NOW)?;
        self.0
            .lock()
            .unwrap()
            .admit_ingress(peer, &document, header, NOW)
            .map(drop)
    }
    fn load(&mut self, object: &ObjectId) -> Option<Vec<u8>> {
        self.0
            .lock()
            .unwrap()
            .objects()
            .source(object)
            .map(|source| source.bytes().unwrap())
    }
    fn length(&mut self, object: &ObjectId) -> Option<u64> {
        self.0
            .lock()
            .unwrap()
            .objects()
            .header(object)
            .map(|header| header.layout().total_len())
    }
    fn delivered(&mut self, peer: &str, object: &ObjectId) -> Result<(), AccessError> {
        self.0.lock().unwrap().complete_delivery(peer, object)
    }
}

fn hosting(mailboxes: &[&str]) -> IngressPolicy {
    IngressPolicy {
        mailboxes: mailboxes.iter().map(|name| (*name).to_owned()).collect(),
        ..IngressPolicy::default()
    }
}

struct Side {
    owner: KeyPair,
    service: Shared,
    engine: DeliveryEngine,
    sequence: u64,
    name: &'static str,
}

impl Side {
    fn new(name: &'static str) -> Self {
        let owner = KeyPair::generate().unwrap();
        Self {
            service: memory_service(&owner),
            owner,
            engine: DeliveryEngine::new(7),
            sequence: 0,
            name,
        }
    }

    fn command(&mut self, action: OwnerCommand) -> SignedCommand {
        self.sequence += 1;
        let service = self.owner.public_key();
        SignedCommand::create(&self.owner, &service, self.sequence, NOW + 60, action).unwrap()
    }

    fn policy(&mut self, policy: IngressPolicy) {
        let command = self.command(OwnerCommand::SetIngress { policy });
        self.service
            .lock()
            .unwrap()
            .apply_command(&command, NOW)
            .unwrap();
    }

    fn queue(&self, to: &str, object: &ObjectDocument) -> ServerConnection {
        let mut client = session(&self.service, &self.owner, all_rules());
        client
            .request(
                Request::SendObject {
                    destination: to.into(),
                    object: Box::new(object.clone()),
                },
                NOW,
            )
            .unwrap();
        client
    }

    fn stored(&self, object: &ObjectDocument) -> bool {
        self.service
            .lock()
            .unwrap()
            .objects()
            .header(&object.id)
            .is_some()
    }

    fn queued(&self) -> usize {
        self.service.lock().unwrap().outbox().len()
    }
}

struct Net {
    a: Side,
    b: Side,
    now: u64,
    count: u64,
}

fn pump(from: &mut Side, to: &mut Side, now: u64, lossy: &mut dyn FnMut() -> bool) -> usize {
    let entries: Vec<_> = from
        .service
        .lock()
        .unwrap()
        .outbox()
        .iter()
        .map(|entry| (entry.destination.clone(), entry.object_id.clone()))
        .collect();
    from.engine
        .sync_outbox(&entries, &mut Host(from.service.clone()), now);
    from.engine.poll(now);
    let frames = from.engine.take_wire();
    let sent = frames.len();
    for (_, frame) in frames {
        if !lossy() {
            to.engine
                .receive(from.name, &frame, &mut Host(to.service.clone()), now);
        }
    }
    sent
}

impl Net {
    fn new() -> Self {
        let mut net = Self {
            a: Side::new("a"),
            b: Side::new("b"),
            now: 1000,
            count: 0,
        };
        net.link(1);
        net
    }

    fn link(&mut self, generation: u64) {
        self.a
            .engine
            .set_links(&BTreeMap::from([("b".into(), generation)]), self.now);
        self.b
            .engine
            .set_links(&BTreeMap::from([("a".into(), generation)]), self.now);
    }

    fn run(&mut self, millis: u64, drop_every: u64) {
        let end = self.now + millis;
        while self.now < end {
            self.now += 10;
            let count = &mut self.count;
            let mut lossy = || {
                *count += 1;
                drop_every > 0 && *count % drop_every == 0
            };
            pump(&mut self.a, &mut self.b, self.now, &mut lossy);
            pump(&mut self.b, &mut self.a, self.now, &mut lossy);
        }
    }
}

fn object(length: usize) -> ObjectDocument {
    seal(
        &EncryptionKeyPair::generate().unwrap(),
        "mail",
        &vec![9; length],
        NOW,
    )
}

fn status(client: &mut ServerConnection, to: &str, object: &ObjectDocument) -> DeliveryState {
    let request = Request::DeliveryStatus {
        destination: to.into(),
        object_id: object.id.clone(),
    };
    match client.request(request, NOW).unwrap() {
        Response::DeliveryStatus { status } => status.state,
        other => panic!("{other:?}"),
    }
}

#[test]
fn delivery_survives_loss_and_restarts() {
    let mut net = Net::new();
    net.b.policy(hosting(&["mail"]));
    let object = object(700_000);
    let mut client = net.a.queue("b", &object);
    assert_eq!(status(&mut client, "b", &object), DeliveryState::Queued);
    net.run(100, 5);
    assert!(net.a.engine.status("b", &object.id).sent > 0);
    net.b.engine = DeliveryEngine::new(8);
    net.link(2);
    net.run(100, 5);
    net.a.engine = DeliveryEngine::new(9);
    net.link(3);
    net.run(20_000, 5);
    assert!(net.b.stored(&object));
    assert_eq!(net.a.queued(), 0);
    assert_eq!(status(&mut client, "b", &object), DeliveryState::Delivered);
    assert_eq!(status(&mut client, "c", &object), DeliveryState::Unknown);
    // Offering it again is answered with a receipt and no second copy.
    net.a.queue("b", &object);
    net.run(500, 0);
    assert_eq!(net.a.queued(), 0);
}

#[test]
fn refusals_back_off_and_retry() {
    let mut net = Net::new();
    let object = object(5_000);
    net.a.queue("b", &object);
    net.run(1_000, 0);
    let report = net.a.engine.status("b", &object.id);
    assert_eq!(report.refusal, Some(Refusal::Denied));
    assert_eq!(report.attempts, 1);
    assert!(!net.b.stored(&object));
    net.b.policy(hosting(&["mail"]));
    net.run(10_000, 0);
    assert!(net.b.stored(&object));
    assert!(backoff_ms(2, None) > backoff_ms(1, None));
    assert_eq!(backoff_ms(200, None), backoff_ms(100, None));
    assert!(backoff_ms(100, Some(Refusal::Denied)) > backoff_ms(100, None));
}

#[test]
fn receipts_and_data_are_bound_to_their_peer() {
    let mut net = Net::new();
    net.b.policy(hosting(&["mail"]));
    let object = object(5_000);
    net.a.queue("b", &object);
    net.run(40, 1);
    let id = Host::key(&object.id);
    let mut host = Host(net.a.service.clone());
    net.a
        .engine
        .receive("mallory", &Envelope::Receipt(id).encode(), &mut host, 2000);
    assert_eq!(net.a.queued(), 1);

    // Data without an accepted offer, and data under another object's id.
    let mut host = Host(net.b.service.clone());
    let data = Envelope::Data {
        id: object_transfer_id(&id),
        class: TransferClass::Object,
        total: 3,
        index: 0,
        bytes: vec![1, 2, 3],
    };
    net.b.engine.receive("a", &data.encode(), &mut host, 2000);
    assert_eq!(
        Envelope::decode(&net.b.engine.take_wire()[0].1).unwrap(),
        Envelope::Unknown(object_transfer_id(&id))
    );
    let other = [4; 48];
    let bytes = object.encode().unwrap();
    let total = bytes.len() as u32;
    net.b.engine.receive(
        "a",
        &Envelope::Offer {
            object: other,
            total,
        }
        .encode(),
        &mut host,
        2000,
    );
    for (index, part) in bytes
        .chunks(net_access::delivery::SEGMENT_BYTES)
        .enumerate()
    {
        let frame = Envelope::Data {
            id: object_transfer_id(&other),
            class: TransferClass::Object,
            total,
            index: index as u32,
            bytes: part.to_vec(),
        };
        net.b.engine.receive("a", &frame.encode(), &mut host, 2000);
    }
    assert!(!net.b.stored(&object));
}

#[test]
fn other_transfers_are_reliable() {
    let mut net = Net::new();
    let body = vec![3; 100_000];
    let id = net
        .a
        .engine
        .start("b", TransferClass::Directory, body.clone(), net.now)
        .unwrap();
    assert!(
        net.a
            .engine
            .start("b", TransferClass::Object, body.clone(), net.now)
            .is_err()
    );
    net.run(8_000, 4);
    assert!(
        net.b
            .engine
            .take_events()
            .contains(&DeliveryEvent::Received {
                peer: "a".into(),
                class: TransferClass::Directory,
                bytes: body,
            })
    );
    assert!(
        net.a
            .engine
            .take_events()
            .contains(&DeliveryEvent::Finished {
                peer: "b".into(),
                id,
                failure: None,
            })
    );
    let id = net
        .a
        .engine
        .start("b", TransferClass::Control, vec![1], net.now)
        .unwrap();
    net.run(30_000, 1);
    assert!(
        net.a
            .engine
            .take_events()
            .contains(&DeliveryEvent::Finished {
                peer: "b".into(),
                id,
                failure: Some(Refusal::Unavailable),
            })
    );
}

#[test]
fn admission_matrix() {
    let mut side = Side::new("b");
    let device = EncryptionKeyPair::generate().unwrap();
    let admit = |side: &Side, peer: &str, object: &ObjectDocument| {
        side.service
            .lock()
            .unwrap()
            .admit_ingress(peer, object, object.checked(NOW).unwrap(), NOW)
    };
    let first = seal(&device, "mail", &vec![b'x'; 1000], NOW);
    let size = first.encode().unwrap().len() as u64;
    assert_eq!(admit(&side, "a", &first), Err(AccessError::Denied));

    let mut policy = hosting(&["mail"]);
    policy.peers = Some(BTreeSet::from(["a".to_owned()]));
    policy.peer_quota_bytes = size + size / 2;
    side.policy(policy.clone());
    assert_eq!(admit(&side, "c", &first), Err(AccessError::Denied));
    admit(&side, "a", &first).unwrap();
    admit(&side, "a", &first).unwrap();
    let second = seal(&device, "mail", &vec![b'x'; 1000], NOW);
    assert_eq!(
        Refusal::from(&admit(&side, "a", &second).unwrap_err()),
        Refusal::Quota
    );
    assert_eq!(
        side.service
            .lock()
            .unwrap()
            .offer_ingress("a", &second.id, size),
        OfferDecision::Refuse(Refusal::Quota)
    );

    let mut policy = hosting(&["mail"]);
    policy.senders = Some(BTreeSet::from([first.body.sender.identifier()]));
    side.policy(policy);
    assert_eq!(admit(&side, "a", &second), Err(AccessError::Denied));

    // A bound directory hosts its mailbox for its own devices only.
    side.policy(IngressPolicy::default());
    let directory = DeviceDirectory::create(
        &KeyPair::generate().unwrap(),
        1,
        vec![DeviceEntry {
            device_id: "phone".into(),
            encryption_key: device.public_key().unwrap(),
        }],
    )
    .unwrap();
    let binding =
        DirectoryBinding::create(&side.owner, "home", directory.body.identity.clone(), NOW)
            .unwrap();
    side.service
        .lock()
        .unwrap()
        .publish_device_directory_owner("home", &directory, Some(&binding))
        .unwrap();
    let stranger = EncryptionKeyPair::generate().unwrap();
    assert!(admit(&side, "a", &seal(&stranger, "home", b"x", NOW)).is_err());
    admit(&side, "a", &seal(&device, "home", b"x", NOW)).unwrap();
}

#[test]
fn owner_commands_apply_once_to_one_node() {
    let mut side = Side::new("b");
    let command = side.command(OwnerCommand::SetIngress {
        policy: hosting(&["mail"]),
    });
    let mut service = side.service.lock().unwrap();
    let action = || OwnerCommand::SetIngress {
        policy: hosting(&["evil"]),
    };
    let me = side.owner.public_key();
    let mallory = KeyPair::generate().unwrap();
    for forged in [
        SignedCommand::create(&mallory, &me, 1, NOW + 60, action()).unwrap(),
        SignedCommand::create(&side.owner, &mallory.public_key(), 1, NOW + 60, action()).unwrap(),
        SignedCommand::create(&side.owner, &me, 1, NOW, action()).unwrap(),
        SignedCommand::create(&side.owner, &me, 1, NOW + 30 * 86400, action()).unwrap(),
    ] {
        assert!(service.apply_command(&forged, NOW).is_err());
    }
    assert_eq!(service.apply_command(&command, NOW), Ok(1));
    assert_eq!(
        service.apply_command(&command, NOW),
        Err(AccessError::Conflict)
    );
    assert_eq!(service.settings().ingress, hosting(&["mail"]));

    service.set_route_limit(None, Arc::new(|_| Some(100)));
    drop(service);
    let mut client = session(&side.service, &side.owner, all_rules());
    let result = client.request(
        Request::SendObject {
            destination: "radio".into(),
            object: Box::new(object(10)),
        },
        NOW,
    );
    assert!(matches!(result, Err(AccessError::Invalid(_))));
}

#[test]
fn mailbox_authorization_matrix() {
    use IntegrationCapability::{ObjectList, ObjectSend, ObjectTransfer};
    let side = Side::new("a");
    let object = object(100);
    side.service
        .lock()
        .unwrap()
        .receive_object(object.clone(), NOW)
        .unwrap();
    side.queue("b", &object);
    let scope = |capability, kind, id: &str| CapabilityRule {
        capability,
        resources: vec![ResourceSelector::one(kind, ResourceId::new(id).unwrap())],
    };
    let target = transfer::object_resource_id(&object.id).unwrap();
    let (mail, obj) = (ResourceKind::Mailbox, ResourceKind::Object);
    for (granted, read, send) in [
        (scope(ObjectTransfer, mail, "mail"), true, false),
        (rule(ObjectTransfer, mail), true, false),
        (scope(ObjectTransfer, mail, "other"), false, false),
        (scope(ObjectSend, mail, "mail"), false, true),
        (scope(ObjectSend, mail, "other"), false, false),
        (scope(ObjectList, mail, "mail"), false, false),
        (scope(ObjectTransfer, obj, target.as_str()), true, false),
        (scope(ObjectSend, obj, target.as_str()), false, true),
    ] {
        let mut client = session(&side.service, &side.owner, vec![granted]);
        let read_request = |mailbox: &str| Request::RequestRead {
            object_id: object.id.clone(),
            mailbox: mailbox.into(),
            offset: 0,
            length: 0,
        };
        let result = client.request(read_request("mail"), NOW);
        assert_eq!(allowed(&result), read);
        if let Ok(Response::Ticket { ticket }) = result {
            side.service
                .lock()
                .unwrap()
                .consume_ticket(&ticket, NOW)
                .unwrap();
        }
        assert!(!allowed(&client.request(read_request("other"), NOW)));
        for request in [
            Request::SendObject {
                destination: "b".into(),
                object: Box::new(object.clone()),
            },
            Request::RequestWrite {
                object_id: object.id.clone(),
                mailbox: "mail".into(),
                length: 50,
                destination: Some("b".into()),
            },
            Request::DeliveryStatus {
                destination: "b".into(),
                object_id: object.id.clone(),
            },
        ] {
            let result = client.request(request, NOW);
            assert_eq!(allowed(&result), send, "{result:?}");
        }
    }
}
