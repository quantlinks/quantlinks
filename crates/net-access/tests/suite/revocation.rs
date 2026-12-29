// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
use net_access::channel::ChannelWatch;
use net_access::epoch::{EpochGuard, EpochMark, EpochNotice, Guard};
use net_access::protocol::CAP_EPOCH;

use super::*;

fn id(text: &str) -> GrantId {
    GrantId::from_stored(text).unwrap()
}

#[test]
fn records_are_cumulative_and_unique_per_epoch() {
    let owner = KeyPair::generate().unwrap();
    let key = owner.public_key();
    let app = KeyPair::generate().unwrap();
    let mut authority = SessionAuthority::new(key.clone());
    let mut register = || {
        let issued = Grant::issue(&owner, app.public_key(), all_rules(), NOW - 1, NOW + 100);
        authority.register_grant(issued.unwrap(), NOW).unwrap()
    };
    let (a, b) = (register(), register());
    let record =
        |epoch, list: Vec<GrantId>| RevocationEpoch::create(&owner, epoch, list, NOW).unwrap();

    let first = record(1, vec![a.clone()]);
    authority.apply_revocation_epoch(&first, &key, NOW).unwrap();
    // A fresh signature over the same content is the same record.
    authority
        .apply_revocation_epoch(&record(1, vec![a.clone()]), &key, NOW)
        .unwrap();
    assert_eq!(
        authority.apply_revocation_epoch(&record(1, vec![b.clone()]), &key, NOW),
        Err(AccessError::Conflict)
    );
    assert_eq!(
        authority.apply_revocation_epoch(&record(2, vec![b.clone()]), &key, NOW),
        Err(AccessError::Rollback)
    );
    assert!(
        authority
            .apply_revocation_epoch(&record(2, vec![a.clone(), b.clone(), id("ff")]), &key, NOW)
            .is_err()
    );
    assert!(!authority.is_revoked(&b));
    assert_eq!(authority.revocation_epoch(), 1);
    authority
        .apply_revocation_epoch(&record(2, vec![a, b.clone()]), &key, NOW)
        .unwrap();
    assert!(authority.is_revoked(&b));
}

#[test]
fn client_marks_only_move_forward() {
    let owner = KeyPair::generate().unwrap();
    let one = RevocationEpoch::create(&owner, 1, vec![id("aa")], NOW).unwrap();
    let fork = RevocationEpoch::create(&owner, 1, vec![id("bb")], NOW).unwrap();
    let drop_one = RevocationEpoch::create(&owner, 2, vec![id("bb")], NOW).unwrap();
    let two = RevocationEpoch::create(&owner, 2, vec![id("aa"), id("bb")], NOW).unwrap();

    let mut mark = EpochMark::default();
    assert!(mark.advance(1, Some(&one), None, 0).unwrap());
    assert!(!mark.advance(1, Some(&one), None, 1).unwrap());
    assert_eq!(mark.advance(0, None, None, 1), Err(AccessError::Rollback));
    assert_eq!(mark.advance(2, None, None, 1), Err(AccessError::Rollback));
    assert_eq!(
        mark.advance(1, Some(&fork), None, 1),
        Err(AccessError::Conflict)
    );
    assert_eq!(
        mark.advance(2, Some(&drop_one), None, 1),
        Err(AccessError::Rollback)
    );
    assert!(mark.advance(2, Some(&two), None, 1).unwrap());
    // A reply that raced a concurrent advance is ignored.
    assert!(!mark.advance(1, Some(&one), None, 1).unwrap());
    assert_eq!(mark.epoch, 2);
    assert!(mark.revokes(&id("bb")));
}

struct Recorder {
    owner: PublicKey,
    grant: GrantId,
}

impl EpochGuard for Recorder {
    fn floor(&self) -> u64 {
        0
    }
    fn observe(&self, notice: &EpochNotice, binding: &[u8], _: u64) -> Result<(), AccessError> {
        let body = notice.verify(&self.owner, &self.owner, &self.grant, binding)?;
        if body.revoked {
            return Err(AccessError::Revoked);
        }
        Ok(())
    }
    fn attach(&self, _: ChannelWatch) -> Result<(), AccessError> {
        Ok(())
    }
    fn check(&self) -> Result<(), AccessError> {
        Ok(())
    }
}

fn guard(grant: &Grant) -> Guard {
    Guard(Arc::new(Recorder {
        owner: grant.body.issuer.clone(),
        grant: grant.id().unwrap(),
    }))
}

fn watched(
    service: &Shared,
    grant: &Grant,
    app: &KeyPair,
) -> Result<(ServerConnection, Welcome, [u8; 48]), AccessError> {
    let handshake = Handshake::new(grant.id()?, &app.public_key())?.guarded(guard(grant));
    let mut connection = ServerConnection::new(service.clone());
    let challenge = connection.challenge(handshake.hello())?;
    let proof = handshake.answer(&grant.body.issuer, &challenge, app)?;
    let welcome = connection.complete(handshake.hello(), &challenge, &proof, NOW, 3600)?;
    Ok((connection, welcome, handshake.binding(&challenge)?))
}

#[test]
fn epoch_authorization_matrix() {
    let owner = KeyPair::generate().unwrap();
    let key = owner.public_key();
    let service = memory_service(&owner);
    let (app, victim_app) = (KeyPair::generate().unwrap(), KeyPair::generate().unwrap());
    let kept = grant(&service, &owner, &app, all_rules());
    let victim = grant(&service, &owner, &victim_app, all_rules());
    let (kept_id, victim_id) = (kept.id().unwrap(), victim.id().unwrap());
    let watch = || Request::WatchEpoch {
        after: 0,
        wait_millis: 0,
    };

    let mut legacy = connect(&service, &kept, &app).unwrap();
    assert_eq!(
        legacy.request(watch(), NOW).unwrap(),
        Response::Error {
            code: ErrorCode::Unsupported
        }
    );
    assert!(
        !Handshake::new(kept_id.clone(), &app.public_key())
            .unwrap()
            .hello()
            .capabilities
            .contains(&CAP_EPOCH.to_owned())
    );

    let (mut keeper, welcome, kept_binding) = watched(&service, &kept, &app).unwrap();
    let (mut doomed, _, doomed_binding) = watched(&service, &victim, &victim_app).unwrap();
    let notice = welcome.epoch.unwrap();
    let body = notice.verify(&key, &key, &kept_id, &kept_binding).unwrap();
    assert_eq!((body.epoch, body.revoked), (0, false));
    assert_eq!(
        notice.verify(&key, &key, &kept_id, &doomed_binding),
        Err(AccessError::BindingMismatch)
    );
    assert_eq!(
        notice.verify(&key, &key, &victim_id, &kept_binding),
        Err(AccessError::Authentication)
    );
    assert_eq!(
        notice.verify(&key, &app.public_key(), &kept_id, &kept_binding),
        Err(AccessError::Authentication)
    );

    service.lock().unwrap().revoke_grant(&victim_id).unwrap();
    let requests = [
        Request::ListResources {
            kind: ResourceKind::Node,
        },
        Request::GetResource {
            id: ResourceId::new("iface").unwrap(),
        },
        Request::ApplyChange {
            change: enable(&service),
            idempotency_key: None,
        },
        Request::SetSecret {
            resource: ResourceId::new("iface").unwrap(),
            field: "x".into(),
            value: vec![1],
        },
        Request::Watch {
            kind: ResourceKind::Node,
            after: 0,
        },
        Request::ListObjects {
            mailbox: "mail".into(),
        },
        Request::RegisterService {
            service_id: "s".into(),
            mode: ServiceStreamMode::Echo,
        },
        Request::OpenService {
            service_id: "s".into(),
        },
        Request::RequestOperationApproval {
            change: enable(&service),
        },
        Request::GetOperationApproval {
            id: victim_binding_id(),
        },
        Request::ResolveDirectory {
            mailbox: "mail".into(),
        },
        Request::GetRevocationEpoch,
        Request::RequestRead {
            object_id: ObjectId::from_bytes(vec![1; 48]).unwrap(),
            mailbox: "mail".into(),
            offset: 0,
            length: 0,
        },
        Request::Close,
        watch(),
    ];
    for (index, request) in requests.into_iter().enumerate() {
        if index > 0 {
            // Each case needs its own live session.
            let other = grant(&service, &owner, &victim_app, all_rules());
            let other_id = other.id().unwrap();
            let (mut session, _, binding) = watched(&service, &other, &victim_app).unwrap();
            service.lock().unwrap().revoke_grant(&other_id).unwrap();
            expect_notice(session.request(request, NOW), &key, &other_id, &binding);
            continue;
        }
        expect_notice(
            doomed.request(request, NOW),
            &key,
            &victim_id,
            &doomed_binding,
        );
        assert!(doomed.request(watch(), NOW).is_err());
    }
    let Response::EpochNotice { notice } = keeper.request(watch(), NOW).unwrap() else {
        panic!("expected notice");
    };
    let body = notice.verify(&key, &key, &kept_id, &kept_binding).unwrap();
    assert!(!body.revoked && body.epoch >= 1);
    // Only the holder of the grant learns that it was revoked.
    assert_eq!(
        watched(&service, &victim, &app).err(),
        Some(AccessError::Authentication)
    );
    assert_eq!(
        watched(&service, &victim, &victim_app).err(),
        Some(AccessError::Revoked)
    );

    fn expect_notice(
        response: Result<Response, AccessError>,
        key: &PublicKey,
        grant: &GrantId,
        binding: &[u8],
    ) {
        let Response::EpochNotice { notice } = response.unwrap() else {
            panic!("expected notice");
        };
        assert!(notice.verify(key, key, grant, binding).unwrap().revoked);
    }
    fn victim_binding_id() -> [u8; 24] {
        net_crypto::random_array().unwrap()
    }
}

#[cfg(unix)]
mod live {
    use std::os::unix::net::UnixStream;

    use net_access::channel::{read_transfer, serve_control, serve_data, unix_now, write_transfer};

    use super::*;

    struct Fixture {
        owner: KeyPair,
        service: Shared,
        app: KeyPair,
        grant: Grant,
        control: ControlSession,
    }

    fn pair() -> (Channel, Channel) {
        let (a, b) = UnixStream::pair().unwrap();
        (Channel::unix(a).unwrap(), Channel::unix(b).unwrap())
    }

    fn dial(service: &Shared, grant: &Grant, app: &KeyPair) -> Result<ControlSession, AccessError> {
        let (client, mut server) = pair();
        let service = service.clone();
        std::thread::spawn(move || drop(serve_control(&mut server, &service, |_| Ok(()))));
        let handshake = Handshake::new(grant.id()?, &app.public_key())?.guarded(guard(grant));
        ControlSession::open_with(client, grant, app, &handshake)
    }

    fn fixture() -> Fixture {
        let owner = KeyPair::generate().unwrap();
        let service = memory_service(&owner);
        let app = KeyPair::generate().unwrap();
        let now = unix_now();
        let grant =
            Grant::issue(&owner, app.public_key(), all_rules(), now - 5, now + 600).unwrap();
        service
            .lock()
            .unwrap()
            .register_grant(grant.clone(), now)
            .unwrap();
        let control = dial(&service, &grant, &app).unwrap();
        Fixture {
            owner,
            service,
            app,
            grant,
            control,
        }
    }

    fn data(f: &Fixture) -> Channel {
        let (client, server) = pair();
        let service = f.service.clone();
        std::thread::spawn(move || drop(serve_data(server, &service)));
        client.guarded(guard(&f.grant))
    }

    fn ticket(control: &mut ControlSession, request: &Request) -> TransferTicket {
        let Response::Ticket { ticket } = control.request(request).unwrap() else {
            panic!("expected ticket");
        };
        ticket
    }

    fn stream(f: &mut Fixture, mode: ServiceStreamMode) -> ServiceTicket {
        let service_id = "svc".to_owned();
        f.control
            .request(&Request::RegisterService {
                service_id: service_id.clone(),
                mode,
            })
            .unwrap();
        let Response::ServiceTicket { ticket, .. } = f
            .control
            .request(&Request::OpenService { service_id })
            .unwrap()
        else {
            panic!("expected ticket");
        };
        ticket
    }

    fn revoke(service: &Shared, grant: &Grant) {
        service
            .lock()
            .unwrap()
            .revoke_grant(&grant.id().unwrap())
            .unwrap();
    }

    fn object(length: usize) -> ObjectDocument {
        let device = EncryptionKeyPair::generate().unwrap();
        seal(&device, "mail", &vec![b'x'; length], unix_now() - 5)
    }

    fn read(object: &ObjectDocument) -> Request {
        Request::RequestRead {
            object_id: object.id.clone(),
            mailbox: "mail".into(),
            offset: 0,
            length: 0,
        }
    }

    #[test]
    fn refusal_and_watch_carry_signed_epochs() {
        let mut f = fixture();
        assert_eq!(
            f.control.request(&Request::GetRevocationEpoch).unwrap(),
            Response::RevocationEpoch { record: None }
        );
        service_publish(&f);
        let mut quiet = dial(&f.service, &f.grant, &f.app).unwrap();
        let waiting = std::thread::spawn(move || {
            quiet.request(&Request::WatchEpoch {
                after: 1,
                wait_millis: 20_000,
            })
        });
        std::thread::sleep(std::time::Duration::from_millis(100));
        revoke(&f.service, &f.grant);
        assert_eq!(waiting.join().unwrap(), Err(AccessError::Revoked));
        assert_eq!(
            f.control.request(&Request::Close),
            Err(AccessError::Revoked)
        );
        assert_eq!(
            dial(&f.service, &f.grant, &f.app).err(),
            Some(AccessError::Revoked)
        );

        fn service_publish(f: &Fixture) {
            f.service
                .lock()
                .unwrap()
                .publish_revocation_epoch(&f.owner, vec![], unix_now())
                .unwrap();
        }
    }

    #[test]
    fn revocation_ends_reads_and_writes_with_a_notice() {
        let mut f = fixture();
        let document = object(6_000_000);
        f.service
            .lock()
            .unwrap()
            .receive_object(document.clone(), unix_now())
            .unwrap();
        let spare = ticket(&mut f.control, &read(&document));
        let used = ticket(&mut f.control, &read(&document));
        let mut delivered = 0;
        let result = read_transfer(data(&f), &used, &f.app, |bytes| {
            if delivered == 0 {
                revoke(&f.service, &f.grant);
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
            delivered += bytes.len() as u64;
            Ok(())
        });
        assert_eq!(result, Err(AccessError::Revoked));
        assert!(delivered < used.length);
        assert_eq!(
            read_transfer(data(&f), &spare, &f.app, |_| Ok(())),
            Err(AccessError::Revoked)
        );

        let mut f = fixture();
        let bytes = document.encode().unwrap();
        let upload = ticket(
            &mut f.control,
            &Request::RequestWrite {
                object_id: document.id.clone(),
                mailbox: "mail".into(),
                length: bytes.len() as u64,
                destination: None,
            },
        );
        let result = write_transfer(data(&f), &upload, &f.app, &bytes, |_| {
            revoke(&f.service, &f.grant);
            Ok(())
        });
        // A notice may not fit beside an upload that is still being written.
        assert!(matches!(
            result,
            Err(AccessError::Revoked | AccessError::Transport(_))
        ));
        assert!(
            f.service
                .lock()
                .unwrap()
                .objects()
                .get(&document.id)
                .is_none()
        );
    }

    #[test]
    fn revocation_ends_idle_streams() {
        for mode in [ServiceStreamMode::Echo, ServiceStreamMode::Relay] {
            let mut f = fixture();
            let ticket = stream(&mut f, mode);
            let mut channel = ServiceChannel::open(data(&f), &ticket, &f.app).unwrap();
            let waiting = std::thread::spawn(move || channel.recv());
            std::thread::sleep(std::time::Duration::from_millis(100));
            revoke(&f.service, &f.grant);
            assert_eq!(waiting.join().unwrap(), Err(AccessError::Revoked));
        }
    }
}
