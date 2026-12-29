// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Store atomicity, crash recovery, garbage collection, and the transfer
//! authorization matrix.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use net_access::protocol::LegacyState;
use net_access::store::{AccessStore, Batch, BlobStore, Records, RedbStore, Table};

use super::*;

struct Flaky(RedbStore, Arc<AtomicBool>);

impl AccessStore for Flaky {
    fn load(&self) -> Result<Records, AccessError> {
        self.0.load()
    }
    fn commit(&mut self, batch: &Batch) -> Result<(), AccessError> {
        if self.1.load(Ordering::SeqCst) {
            return Err(AccessError::Storage("disk full".into()));
        }
        self.0.commit(batch)
    }
    fn close(&mut self) {
        self.0.close();
    }
    fn blobs(&self) -> BlobStore {
        self.0.blobs()
    }
}

fn open(dir: &Path, owner: &KeyPair) -> AccessService {
    AccessService::open_store(
        owner.public_key(),
        owner.duplicate().unwrap(),
        Box::new(RedbStore::open(dir).unwrap()),
        NOW,
        || Ok(LegacyState::default()),
    )
    .unwrap()
}

fn blob_count(dir: &Path) -> usize {
    std::fs::read_dir(dir.join("blobs")).unwrap().count()
}

#[test]
fn failed_commits_leave_memory_and_disk_unchanged() {
    let dir = temp_dir();
    let owner = KeyPair::generate().unwrap();
    let failing = Arc::new(AtomicBool::new(false));
    let store = Flaky(RedbStore::open(&dir).unwrap(), failing.clone());
    let mut service = AccessService::open_store(
        owner.public_key(),
        owner.duplicate().unwrap(),
        Box::new(store),
        NOW,
        || Ok(LegacyState::default()),
    )
    .unwrap();
    *service.resources_mut() = resources();
    let service = Arc::new(Mutex::new(service));
    let mut client = session(&service, &owner, all_rules());
    let device = EncryptionKeyPair::generate().unwrap();
    let send = Request::SendObject {
        destination: "peer".into(),
        object: Box::new(seal(&device, "mail", b"hello", NOW)),
    };
    let change = Request::ApplyChange {
        change: enable(&service),
        idempotency_key: Some("k".into()),
    };

    failing.store(true, Ordering::SeqCst);
    assert!(client.request(send.clone(), NOW).is_err());
    assert!(client.request(change.clone(), NOW).is_err());
    let other = Grant::issue(
        &owner,
        KeyPair::generate().unwrap().public_key(),
        all_rules(),
        NOW,
        NOW + 99,
    )
    .unwrap();
    {
        let mut guard = service.lock().unwrap();
        assert!(guard.register_grant(other, NOW).is_err());
        assert_eq!(guard.objects().used_bytes(), 0);
        assert!(guard.outbox().is_empty());
        assert_eq!(guard.snapshot().unwrap().grants.len(), 1);
    }
    assert_eq!(blob_count(&dir), 0);

    failing.store(false, Ordering::SeqCst);
    client.request(send, NOW).unwrap();
    let Response::Change { outcome } = client.request(change, NOW).unwrap() else {
        panic!("expected change");
    };
    assert!(!outcome.replayed);
    drop((client, service));

    let reopened = open(&dir, &owner);
    assert_eq!(reopened.outbox().len(), 1);
    assert_eq!(reopened.objects().list("mail").len(), 1);
    assert_eq!(reopened.snapshot().unwrap().operations.len(), 1);
    drop(reopened);

    let mut raw = RedbStore::open(&dir).unwrap();
    let record = (Table::Revocations, "state".to_owned());
    raw.commit(&vec![(record, None)]).unwrap();
    assert_eq!(
        AccessService::open_store(
            owner.public_key(),
            owner.duplicate().unwrap(),
            Box::new(raw),
            NOW,
            || Ok(LegacyState::default()),
        )
        .unwrap_err(),
        AccessError::Authentication
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn collection_honors_pins_and_live_reads() {
    let dir = temp_dir();
    let owner = KeyPair::generate().unwrap();
    let device = EncryptionKeyPair::generate().unwrap();
    let mut service = open(&dir, &owner);
    let pinned = seal(&device, "mail", b"one", NOW);
    let leased = seal(&device, "mail", b"two", NOW);
    let free = seal(&device, "mail", b"three", NOW);
    for object in [&pinned, &leased, &free] {
        service.receive_object(object.clone(), NOW).unwrap();
    }
    service.objects_mut().pin_range(&pinned.id, NOW + 2000);
    let lease = service.objects().source(&leased.id).unwrap();
    assert_eq!(service.collect_garbage(NOW + 1000).unwrap(), vec![free.id]);
    assert_eq!(lease.bytes().unwrap(), leased.encode().unwrap());
    drop(lease);
    assert_eq!(service.collect_garbage(NOW + 1000).unwrap().len(), 1);
    assert_eq!(service.collect_garbage(NOW + 2000).unwrap().len(), 1);
    assert_eq!(blob_count(&dir), 0);
    drop(service);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn legacy_state_migrates_once() {
    let dir = temp_dir();
    let owner = KeyPair::generate().unwrap();
    let service = memory_service(&owner);
    let app = KeyPair::generate().unwrap();
    let kept = grant(&service, &owner, &app, all_rules());
    let revoked = grant(&service, &owner, &app, all_rules()).id().unwrap();
    let record = RevocationEpoch::create(&owner, 3, vec![revoked.clone()], NOW).unwrap();
    service
        .lock()
        .unwrap()
        .apply_revocation_epoch(&record, NOW)
        .unwrap();
    let snapshot = service.lock().unwrap().snapshot().unwrap();
    let body = serde_json::to_string(&snapshot)
        .unwrap()
        .replace("\"objects\":[]", "\"objects\":[{\"body\":{\"chunks\":[]}}]");
    let mut message = b"quantlinks.integration.state.v1\0".to_vec();
    message.extend_from_slice(body.as_bytes());
    let signature = serde_json::to_string(&owner.sign(&message).unwrap()).unwrap();
    let file = StateFile::new(dir.join("state.json"));
    std::fs::write(
        file.path(),
        format!("{{\"snapshot\":{body},\"signature\":{signature}}}"),
    )
    .unwrap();

    let (snapshot, dropped) = file.read_for_migration(&owner.public_key()).unwrap();
    assert_eq!(dropped, 1);
    let store = dir.join("store");
    drop(
        AccessService::open_store(
            owner.public_key(),
            owner.duplicate().unwrap(),
            Box::new(RedbStore::open(&store).unwrap()),
            NOW,
            || {
                Ok(LegacyState {
                    snapshot: Some(snapshot),
                    service_keys: vec![("svc".into(), EncryptionKeyPair::generate()?)],
                })
            },
        )
        .unwrap(),
    );
    let reopened = AccessService::open_store(
        owner.public_key(),
        owner.duplicate().unwrap(),
        Box::new(RedbStore::open(&store).unwrap()),
        NOW,
        || panic!("migration ran twice"),
    )
    .unwrap();
    let restored = reopened.snapshot().unwrap();
    assert_eq!(restored.revocation_epoch, 3);
    assert!(restored.grants.contains(&kept));
    assert!(restored.revoked.contains(&revoked));
    assert_eq!(reopened.service_public_keys().len(), 1);
    drop(reopened);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn transfer_authorization_matrix() {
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
    let elsewhere = ResourceId::new("elsewhere").unwrap();
    let scoped = |capability, id: &ResourceId| CapabilityRule {
        capability,
        resources: vec![ResourceSelector::one(ResourceKind::Object, id.clone())],
    };
    use IntegrationCapability::{ObjectList, ObjectSend, ObjectTransfer};

    let read = |mailbox: &str| Request::RequestRead {
        object_id: object.id.clone(),
        mailbox: mailbox.into(),
        offset: 0,
        length: 10,
    };
    let write = Request::RequestWrite {
        object_id: object.id.clone(),
        mailbox: "mail".into(),
        length: 10,
        destination: None,
    };
    let send = Request::SendObject {
        destination: "peer".into(),
        object: Box::new(object.clone()),
    };
    for (granted, can_read, can_write) in [
        (rule(ObjectList, ResourceKind::Mailbox), false, false),
        (rule(ObjectTransfer, ResourceKind::Object), true, false),
        (rule(ObjectSend, ResourceKind::Object), false, true),
        (scoped(ObjectTransfer, &target), true, false),
        (scoped(ObjectTransfer, &elsewhere), false, false),
        (scoped(ObjectSend, &target), false, true),
        (scoped(ObjectSend, &elsewhere), false, false),
    ] {
        let app = KeyPair::generate().unwrap();
        let issued = grant(&service, &owner, &app, vec![granted]);
        let mut client = connect(&service, &issued, &app).unwrap();
        assert_eq!(allowed(&client.request(read("mail"), NOW)), can_read);
        assert!(!allowed(&client.request(read("other"), NOW)));
        assert_eq!(allowed(&client.request(write.clone(), NOW)), can_write);
        assert_eq!(allowed(&client.request(send.clone(), NOW)), can_write);

        let request = if can_read {
            read("mail")
        } else {
            write.clone()
        };
        let ticket = client.request(request, NOW);
        service
            .lock()
            .unwrap()
            .revoke_grant(&issued.id().unwrap())
            .unwrap();
        if let Ok(Response::Ticket { ticket }) = ticket {
            assert!(
                service
                    .lock()
                    .unwrap()
                    .consume_ticket(&ticket, NOW)
                    .is_err()
            );
        }
        assert!(!allowed(&client.request(write.clone(), NOW)));
    }
}

#[cfg(feature = "crash-test")]
struct External {
    path: PathBuf,
    store: ResourceStore,
    generation: u64,
    enabled: bool,
}

#[cfg(feature = "crash-test")]
impl External {
    fn open(dir: &Path) -> Self {
        let path = dir.join("external.json");
        let (generation, enabled) = std::fs::read(&path)
            .map(|bytes| serde_json::from_slice(&bytes).unwrap())
            .unwrap_or((1, false));
        let mut external = Self {
            path,
            store: ResourceStore::default(),
            generation,
            enabled,
        };
        external.sync();
        external
    }
    fn sync(&mut self) {
        self.store
            .synchronize(
                ResourceKind::Interface,
                ResourceId::new("iface").unwrap(),
                interface_schema(),
                BTreeMap::from([("enabled".to_owned(), self.enabled.into())]),
                BTreeMap::new(),
            )
            .unwrap();
    }
}

#[cfg(feature = "crash-test")]
impl ResourceProvider for External {
    fn snapshot(&self, id: &ResourceId) -> Option<ResourceSnapshot> {
        self.store.snapshot(id).cloned()
    }
    fn list(&self, kind: ResourceKind) -> Vec<ResourceSnapshot> {
        self.store.list(kind)
    }
    fn apply(
        &mut self,
        request: &ChangeRequest,
        _: Option<&str>,
    ) -> Result<ChangeOutcome, AccessError> {
        self.generation += 1;
        self.enabled = true;
        net_access::store::write_durable(
            &self.path,
            &serde_json::to_vec(&(self.generation, true))?,
        )?;
        self.sync();
        let snapshot = self.store.snapshot(&request.resource).unwrap().clone();
        Ok(ChangeOutcome {
            revision: snapshot.revision,
            snapshot,
            replayed: false,
        })
    }
    fn store_write_only(
        &mut self,
        _: &ResourceId,
        _: &str,
        _: Vec<u8>,
    ) -> Result<usize, AccessError> {
        Err(AccessError::Denied)
    }
    fn filtered_changes(
        &self,
        _: u64,
        _: &dyn Fn(ResourceKind, &ResourceId) -> bool,
    ) -> WatchResult {
        WatchResult::Events(Vec::new())
    }
    fn sequence(&self) -> u64 {
        0
    }
    fn export_state(&self) -> Option<Vec<ResourceRecordState>> {
        Some(self.store.export_state())
    }
    fn config_generation(&self) -> Option<u64> {
        Some(self.generation)
    }
}

#[cfg(feature = "crash-test")]
mod crash_harness {
    use net_access::store::crash;

    use super::*;

    fn attach(dir: &Path) -> (KeyPair, Shared) {
        let owner = KeyPair::decode_secret(&std::fs::read(dir.join("owner")).unwrap()).unwrap();
        let mut service =
            open(&dir.join("store"), &owner).with_resource_provider(Box::new(External::open(dir)));
        service.reconcile_intent().unwrap();
        (owner, Arc::new(Mutex::new(service)))
    }

    fn load(dir: &Path) -> (KeyPair, Grant, Vec<u8>) {
        (
            KeyPair::decode_secret(&std::fs::read(dir.join("app")).unwrap()).unwrap(),
            serde_json::from_slice(&std::fs::read(dir.join("grant")).unwrap()).unwrap(),
            std::fs::read(dir.join("object")).unwrap(),
        )
    }

    #[test]
    fn child() {
        let dir = std::env::current_dir().unwrap();
        let Ok(target) = std::fs::read_to_string(dir.join("crash-at")) else {
            return;
        };
        let (owner, service) = attach(&dir);
        let (_, victim, object) = load(&dir);
        let (writer_key, writer, _) = load(&dir.join("writer"));
        let mut client = connect(&service, &writer, &writer_key).unwrap();
        let change = enable(&service);
        crash::arm(target.parse().unwrap());
        client
            .request(
                Request::SendObject {
                    destination: "peer".into(),
                    object: Box::new(ObjectDocument::decode(&object).unwrap()),
                },
                NOW,
            )
            .unwrap();
        let record = RevocationEpoch::create(&owner, 1, vec![victim.id().unwrap()], NOW).unwrap();
        service
            .lock()
            .unwrap()
            .apply_revocation_epoch(&record, NOW)
            .unwrap();
        client
            .request(
                Request::ApplyChange {
                    change,
                    idempotency_key: Some("k".into()),
                },
                NOW,
            )
            .unwrap();
        service.lock().unwrap().collect_garbage(NOW + 1000).unwrap();
        std::fs::write(dir.join("passed"), crash::passed().to_string()).unwrap();
    }

    fn run(dir: &Path, target: u64) -> Option<i32> {
        std::fs::write(dir.join("crash-at"), target.to_string()).unwrap();
        std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "foundations::crash_harness::child"])
            .current_dir(dir)
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap()
            .code()
    }

    fn prepare() -> PathBuf {
        let dir = temp_dir();
        let owner = KeyPair::generate().unwrap();
        std::fs::write(dir.join("owner"), owner.encode_secret().unwrap()).unwrap();
        let (_, service) = attach(&dir);
        let device = EncryptionKeyPair::generate().unwrap();
        let object = seal(&device, "mail", b"durable", NOW).encode().unwrap();
        for place in [dir.clone(), dir.join("writer")] {
            std::fs::create_dir_all(&place).unwrap();
            let app = KeyPair::generate().unwrap();
            let issued = grant(&service, &owner, &app, all_rules());
            std::fs::write(place.join("app"), app.encode_secret().unwrap()).unwrap();
            std::fs::write(place.join("grant"), serde_json::to_vec(&issued).unwrap()).unwrap();
            std::fs::write(place.join("object"), &object).unwrap();
        }
        dir
    }

    #[test]
    fn state_is_consistent_after_a_crash_at_every_failpoint() {
        let dry = prepare();
        assert_eq!(run(&dry, u64::MAX), Some(0));
        let points: u64 = std::fs::read_to_string(dry.join("passed"))
            .unwrap()
            .parse()
            .unwrap();
        assert!(points > 20);
        std::fs::remove_dir_all(dry).unwrap();

        std::thread::scope(|scope| {
            for lane in 0..6 {
                scope.spawn(move || {
                    for target in (lane..points).step_by(6) {
                        let dir = prepare();
                        assert_eq!(run(&dir, target), Some(crash::EXIT_CODE));
                        let (_, service) = attach(&dir);
                        let restored = service.lock().unwrap().snapshot().unwrap();
                        let objects = restored.objects.len();
                        assert_eq!(restored.outbox.len(), objects);
                        assert_eq!(blob_count(&dir.join("store")), objects);
                        assert_eq!(restored.revoked.len() as u64, restored.revocation_epoch);
                        let applied = External::open(&dir).enabled;
                        assert_eq!(restored.operations.len(), usize::from(applied));
                        if restored.revocation_epoch == 0 {
                            assert!(!applied);
                        }
                        drop(service);
                        std::fs::remove_dir_all(dir).unwrap();
                    }
                });
            }
        });
    }
}
