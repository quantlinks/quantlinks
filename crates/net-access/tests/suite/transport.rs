// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Attack, stall, load, and platform coverage for both carriers.

use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use net_access::admission::*;
use net_access::channel::{
    DataProof, DataReply, DataTicket, read_transfer, unix_now, write_transfer,
};
use net_access::command::{OwnerCommand, SignedCommand};
use net_access::local::{LocalControlClient, LocalHandoffServer};
use net_access::remote::*;

use super::revocation::guard;
use super::*;

fn wait_for(what: &str, mut probe: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !probe() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(20));
    }
}

fn certificate() -> (Vec<u8>, Vec<u8>) {
    let made = rcgen::generate_simple_self_signed(vec![tls_server_name().to_owned()]).unwrap();
    (made.cert.der().to_vec(), made.signing_key.serialize_der())
}

struct Pairing {
    owner: PublicKey,
    registry: Mutex<PairingRegistry>,
}

impl RemotePairingHandler for Pairing {
    fn submit_remote_pairing(
        &self,
        invitation: &PairingInvitation,
        _secret: &[u8; 32],
        request: &PairingRequest,
    ) -> Result<PendingPairing, AccessError> {
        invitation.verify(&self.owner, unix_now())?;
        self.registry
            .lock()
            .unwrap()
            .submit(&self.owner, request, unix_now(), 60)
    }

    fn poll_remote_pairing(&self, _id: &[u8; 24]) -> Result<Option<Grant>, AccessError> {
        Ok(None)
    }
}

struct Host {
    owner: KeyPair,
    service: Shared,
    app: KeyPair,
    grant: Grant,
}

impl Host {
    fn new() -> Self {
        let owner = KeyPair::generate().unwrap();
        let service = memory_service(&owner);
        let app = KeyPair::generate().unwrap();
        let grant = enroll(&service, &owner, &app, all_rules());
        let mut control = ServerConnection::new(service.clone());
        let hello = Handshake::new(grant.id().unwrap(), &app.public_key()).unwrap();
        let challenge = control.challenge(hello.hello()).unwrap();
        let proof = hello.answer(&owner.public_key(), &challenge, &app).unwrap();
        control
            .complete(hello.hello(), &challenge, &proof, unix_now(), 60)
            .unwrap();
        control
            .request(
                Request::RegisterService {
                    service_id: "echo".into(),
                    mode: ServiceStreamMode::Echo,
                },
                unix_now(),
            )
            .unwrap();
        Self {
            owner,
            service,
            app,
            grant,
        }
    }

    fn hello(&self) -> Handshake {
        Handshake::new(self.grant.id().unwrap(), &self.app.public_key()).unwrap()
    }

    fn store(&self, length: usize) -> ObjectDocument {
        let device = EncryptionKeyPair::generate().unwrap();
        let object = seal(&device, "mail", &vec![b'x'; length], unix_now() - 5);
        self.service
            .lock()
            .unwrap()
            .receive_object(object.clone(), unix_now())
            .unwrap();
        object
    }

    fn sessions(&self) -> usize {
        self.service.lock().unwrap().session_count()
    }

    fn remote(&self) -> Remote {
        self.remote_with(AdmissionLimits::default())
    }

    fn remote_with(&self, limits: AdmissionLimits) -> Remote {
        let (certificate, key) = certificate();
        let server = RemoteAccessServer::bind_with(
            "127.0.0.1:0".parse().unwrap(),
            certificate.clone(),
            key,
            self.service.clone(),
            Arc::new(Pairing {
                owner: self.owner.public_key(),
                registry: Mutex::default(),
            }),
            limits,
        )
        .unwrap();
        let dialer =
            RemoteDialer::new(server.local_addr(), tls_server_name(), &certificate).unwrap();
        Remote {
            server,
            dialer,
            certificate,
            hello_key: self.app.duplicate().unwrap(),
            grant: self.grant.clone(),
        }
    }

    fn local(&self, limits: AdmissionLimits) -> Local {
        let name =
            net_access::key::hex_bytes_for_platform(&net_crypto::random_array::<6>().unwrap());
        let root = if cfg!(unix) {
            PathBuf::from("/tmp")
        } else {
            std::env::temp_dir()
        };
        let path = root.join(format!("qlt-{name}"));
        Local(LocalHandoffServer::bind_with(path, self.service.clone(), limits).unwrap())
    }

    fn connect_local(&self, local: &Local) -> Result<LocalControlClient, AccessError> {
        LocalControlClient::connect(
            local.0.control_path(),
            &self.grant,
            &self.app,
            &self.hello(),
        )
    }
}

fn enroll(service: &Shared, owner: &KeyPair, app: &KeyPair, rules: Vec<CapabilityRule>) -> Grant {
    let now = unix_now();
    let grant = Grant::issue(owner, app.public_key(), rules, now - 5, now + 600).unwrap();
    service
        .lock()
        .unwrap()
        .register_grant(grant.clone(), now)
        .unwrap();
    grant
}

struct Local(LocalHandoffServer);

struct Remote {
    server: RemoteAccessServer,
    dialer: RemoteDialer,
    certificate: Vec<u8>,
    hello_key: KeyPair,
    grant: Grant,
}

impl Remote {
    fn raw(&self, alpn: &[u8]) -> Channel {
        let channel = self.dialer.open_with(alpn).unwrap();
        channel.set_timeout(Some(Duration::from_secs(15)));
        channel
    }

    fn connect(&self) -> Result<RemoteControlClient, AccessError> {
        let hello = Handshake::new(self.grant.id()?, &self.hello_key.public_key())?
            .guarded(guard(&self.grant));
        RemoteControlClient::connect_with(
            self.server.local_addr(),
            tls_server_name(),
            &self.certificate,
            &self.grant,
            &self.hello_key,
            &hello,
        )
    }

    fn idle(&self) {
        wait_for("remote capacity", || self.server.stats().connections == 0);
    }
}

fn ping() -> Request {
    Request::ListObjects {
        mailbox: "mail".into(),
    }
}

fn read(object: &ObjectDocument) -> Request {
    Request::RequestRead {
        object_id: object.id.clone(),
        mailbox: "mail".into(),
        offset: 0,
        length: 0,
    }
}

fn echo() -> Request {
    Request::OpenService {
        service_id: "echo".into(),
    }
}

fn ticket(response: Response) -> TransferTicket {
    let Response::Ticket { ticket } = response else {
        panic!("expected a ticket, got {response:?}");
    };
    ticket
}

fn stream_ticket(response: Response) -> ServiceTicket {
    let Response::ServiceTicket { ticket, .. } = response else {
        panic!("expected a stream ticket, got {response:?}");
    };
    ticket
}

fn bounce(mut stream: ServiceChannel, key: &[u8]) -> ServiceChannel {
    stream.send(key.to_vec()).unwrap();
    assert_eq!(stream.recv().unwrap().unwrap(), key);
    stream
}

/// Runs a raw control handshake, letting `tamper` change what is sent.
fn raw_handshake(
    host: &Host,
    remote: &Remote,
    hello: impl FnOnce(&mut ClientHello),
    answer: impl FnOnce(&Handshake, &ServerChallenge, &[u8; 48]) -> ClientProof,
) -> Result<(Channel, ClientProof), AccessError> {
    let handshake = host.hello();
    let mut channel = remote.raw(ALPN_CONTROL);
    let mut offered = handshake.hello().clone();
    hello(&mut offered);
    write_frame(&mut channel, &offered)?;
    let challenge: ServerChallenge = read_frame(&mut channel)?;
    let proof = answer(&handshake, &challenge, &channel.exporter().unwrap());
    write_frame(&mut channel, &proof)?;
    read_frame::<Welcome, _>(&mut channel)?;
    Ok((channel, proof))
}

fn prove(
    host: &Host,
    handshake: &Handshake,
    challenge: &ServerChallenge,
    exporter: Option<&[u8; 48]>,
) -> ClientProof {
    let owner = host.owner.public_key();
    handshake
        .answer_for_service_with_exporter(&owner, &owner, challenge, &host.app, exporter)
        .unwrap()
}

fn raw_data(
    remote: &Remote,
    key: &KeyPair,
    ticket: &TransferTicket,
    bind: impl FnOnce([u8; 48]) -> Option<[u8; 48]>,
) -> (Channel, DataProof, DataReply) {
    let mut channel = remote.raw(ALPN_DATA);
    let challenge: StreamChallenge = read_frame(&mut channel).unwrap();
    let bound = bind(channel.exporter().unwrap());
    let proof = DataProof::create(
        key,
        &challenge,
        DataTicket::Transfer(ticket.clone()),
        bound.as_ref(),
    )
    .unwrap();
    write_frame(&mut channel, &proof).unwrap();
    let reply = read_frame(&mut channel).unwrap();
    (channel, proof, reply)
}

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn tight() -> AdmissionLimits {
    AdmissionLimits {
        connections: 6,
        reserved_control: 2,
        pairing: 1,
        per_source: 6,
        reserved_per_source: 2,
        handshakes: 4,
        handshakes_per_source: 4,
        ..AdmissionLimits::default()
    }
}

#[test]
fn sources_are_addresses_or_ipv6_prefixes() {
    assert_eq!(ip("192.0.2.9"), source_of(ip("192.0.2.9")));
    assert_eq!(source_of(ip("::ffff:192.0.2.9")), ip("192.0.2.9"));
    assert_eq!(
        source_of(ip("2001:db8:1:2:aaaa::1")),
        source_of(ip("2001:db8:1:2:ffff::ffff"))
    );
    assert_ne!(
        source_of(ip("2001:db8:1:2::1")),
        source_of(ip("2001:db8:1:3::1"))
    );
    let mut table = AdmissionTable::new(AdmissionLimits {
        handshakes_per_source: 2,
        ..AdmissionLimits::default()
    });
    table.begin(ip("2001:db8::1"), 0).unwrap();
    table.begin(ip("2001:db8::2"), 0).unwrap();
    assert_eq!(table.begin(ip("2001:db8::3"), 0), Err(Refusal::Busy));
    table.begin(ip("2001:db8:0:1::1"), 0).unwrap();
}

#[test]
fn admission_budgets_refill_and_reserve_control() {
    let limits = AdmissionLimits {
        handshake_rate: 10,
        handshake_rate_per_source: 3,
        signature_rate: 5,
        burst_secs: 1,
        connections: 20,
        per_source: 10,
        handshakes: 20,
        handshakes_per_source: 10,
        ..tight()
    };
    limits.validate().unwrap();
    AdmissionLimits::default().validate().unwrap();
    AdmissionLimits::local().validate().unwrap();
    for broken in [
        AdmissionLimits {
            reserved_control: 0,
            ..limits
        },
        AdmissionLimits {
            reserved_per_source: 10,
            ..limits
        },
        AdmissionLimits {
            handshakes: 0,
            ..limits
        },
        AdmissionLimits {
            signature_workers: 0,
            ..limits
        },
        AdmissionLimits {
            handshake_millis: 0,
            ..limits
        },
        AdmissionLimits {
            pairing: 18,
            ..limits
        },
    ] {
        assert!(broken.validate().is_err());
    }
    let mut table = AdmissionTable::new(limits);
    let a = ip("198.51.100.1");
    for _ in 0..3 {
        table.begin(a, 0).unwrap();
    }
    assert_eq!(table.begin(a, 100), Err(Refusal::Budget));
    table.begin(a, 400).unwrap();
    table.assign(a, Purpose::Pairing).unwrap();
    assert_eq!(table.assign(a, Purpose::Pairing), Err(Refusal::Reserved));
    table.spend(5, 0).unwrap();
    assert_eq!(table.spend(1, 0), Err(Refusal::Budget));
    table.spend(1, 200).unwrap();
    assert_eq!(table.stats().refused, 3);

    for size in [0, MAX_HANDSHAKE_FRAME + 1] {
        let prefix = u32::try_from(size).unwrap().to_be_bytes();
        assert!(protocol::frame_length(prefix, MAX_HANDSHAKE_FRAME).is_err());
    }
}

#[test]
fn remote_handshakes_resist_impersonation_tampering_replay_and_downgrade() {
    let host = Host::new();
    let remote = host.remote();
    let thief = KeyPair::generate().unwrap();

    let (channel, recorded) = raw_handshake(
        &host,
        &remote,
        |_| {},
        |h, c, e| prove(&host, h, c, Some(e)),
    )
    .unwrap();
    assert!(remote.server.stats().retries >= 1);
    assert_eq!(host.sessions(), 1);
    channel.shutdown();
    drop(channel);
    wait_for("session cleanup", || host.sessions() == 0);

    // A wrong certificate, a wrong pinned key, and a wrong client key.
    let (stranger, _) = certificate();
    let address = remote.server.local_addr();
    assert_eq!(
        RemoteControlClient::connect(
            address,
            tls_server_name(),
            &stranger,
            &host.grant,
            &host.app
        )
        .err(),
        Some(AccessError::Authentication)
    );
    let now = unix_now();
    let foreign = Grant::issue(&thief, host.app.public_key(), all_rules(), now, now + 60).unwrap();
    assert!(ControlSession::open(remote.raw(ALPN_CONTROL), &foreign, &host.app).is_err());
    assert!(ControlSession::open(remote.raw(ALPN_CONTROL), &host.grant, &thief).is_err());

    let with = |e: &[u8; 48], h: &Handshake, c: &ServerChallenge| prove(&host, h, c, Some(e));
    let fallback = recorded.clone();
    let forged = |h: &Handshake, c: &ServerChallenge, e: &[u8; 48]| {
        let owner = host.owner.public_key();
        h.answer_for_service_with_exporter(&owner, &owner, c, &host.app, Some(e))
            .unwrap_or_else(|_| fallback.clone())
    };
    let attempts = [
        // Replay of a recorded proof.
        raw_handshake(&host, &remote, |_| {}, |_, _, _| recorded.clone()),
        // Proof not bound, or bound to another connection.
        raw_handshake(&host, &remote, |_| {}, |h, c, _| prove(&host, h, c, None)),
        raw_handshake(&host, &remote, |_| {}, |h, c, _| with(&[7; 48], h, c)),
        // Another key for a known grant.
        raw_handshake(&host, &remote, |h| h.subject = thief.public_key(), forged),
        // Downgraded version and stripped capabilities.
        raw_handshake(&host, &remote, |h| h.version = 1, |h, c, e| with(e, h, c)),
        raw_handshake(&host, &remote, |h| h.version = 0, |h, c, e| with(e, h, c)),
        raw_handshake(&host, &remote, |h| drop(h.capabilities.pop()), forged),
        // A modified challenge.
        raw_handshake(
            &host,
            &remote,
            |_| {},
            |h, _, e| {
                let mut other = ServerConnection::new(host.service.clone());
                with(e, h, &other.challenge(h.hello()).unwrap())
            },
        ),
    ];
    for (index, attempt) in attempts.into_iter().enumerate() {
        assert!(attempt.is_err(), "attempt {index} succeeded");
    }
    assert_eq!(host.sessions(), 0);

    // Stripping capabilities from a genuine challenge.
    let mut channel = remote.raw(ALPN_CONTROL);
    let hello = host.hello();
    write_frame(&mut channel, hello.hello()).unwrap();
    let mut challenge: ServerChallenge = read_frame(&mut channel).unwrap();
    challenge.capabilities.clear();
    assert!(
        hello
            .answer(&host.owner.public_key(), &challenge, &host.app)
            .is_err()
    );
    drop(channel);

    for alpn in [
        &b"quantlinks/access-control/1"[..],
        b"quantlinks/access-pairing/1",
        b"h3",
    ] {
        assert!(remote.dialer.open_with(alpn).is_err());
    }
    // A data connection cannot carry control, and the reverse.
    let mut mixed = remote.raw(ALPN_DATA);
    write_frame(&mut mixed, host.hello().hello()).unwrap();
    assert!(read_frame::<ServerChallenge, _>(&mut mixed).is_err());
    let other_guard = host.hello().guarded(guard(&host.grant)).offering(&[]);
    assert!(
        ControlSession::open_with(
            remote.raw(ALPN_CONTROL),
            &host.grant,
            &host.app,
            &other_guard
        )
        .is_err()
    );
    remote.idle();
}

#[test]
fn data_channels_enforce_binding_single_use_and_scope() {
    let host = Host::new();
    let remote = host.remote();
    let object = host.store(20_000);
    let mut control = remote.connect().unwrap();

    let first = ticket(control.request(read(&object)).unwrap());
    let (_, _, reply) = raw_data(&remote, &host.app, &first, |_| None);
    assert!(matches!(reply, DataReply::Error { .. }));
    let (_, _, reply) = raw_data(&remote, &host.app, &first, |_| Some([9; 48]));
    assert!(matches!(reply, DataReply::Error { .. }));
    let thief = KeyPair::generate().unwrap();
    let (_, _, reply) = raw_data(&remote, &thief, &first, Some);
    assert!(matches!(reply, DataReply::Error { .. }));
    let mut widened = first.clone();
    widened.length -= 1;
    let (_, _, reply) = raw_data(&remote, &host.app, &widened, Some);
    assert!(matches!(reply, DataReply::Error { .. }));
    let mut stolen = first.clone();
    stolen.subject = thief.public_key();
    let (_, _, reply) = raw_data(&remote, &thief, &stolen, Some);
    assert!(matches!(reply, DataReply::Error { .. }));

    let (mut used, proof, reply) = raw_data(&remote, &host.app, &first, Some);
    assert!(matches!(reply, DataReply::Ready { .. }));
    let mut bytes = vec![0; first.length as usize];
    used.read_exact(&mut bytes).unwrap();
    assert_eq!(bytes, object.encode().unwrap());

    let mut replay = remote.raw(ALPN_DATA);
    read_frame::<StreamChallenge, _>(&mut replay).unwrap();
    write_frame(&mut replay, &proof).unwrap();
    assert!(matches!(
        read_frame(&mut replay).unwrap(),
        DataReply::Error { .. }
    ));
    let (_, _, reply) = raw_data(&remote, &host.app, &first, Some);
    assert!(matches!(reply, DataReply::Error { .. }));

    // Authorization matrix across both carriers.
    let local = host.local(AdmissionLimits::local());
    use IntegrationCapability as C;
    use ResourceKind as K;
    for (capability, kind, reads, lists, streams) in [
        (C::ObjectTransfer, K::Object, true, false, false),
        (C::ObjectList, K::Mailbox, false, true, false),
        (C::ServiceRead, K::Service, false, false, true),
        (C::NetworkObserve, K::Node, false, false, false),
    ] {
        let key = KeyPair::generate().unwrap();
        let grant = enroll(
            &host.service,
            &host.owner,
            &key,
            vec![rule(capability, kind)],
        );
        let mut near = LocalControlClient::connect(
            local.0.control_path(),
            &grant,
            &key,
            &Handshake::new(grant.id().unwrap(), &key.public_key()).unwrap(),
        )
        .unwrap();
        let mut far = RemoteControlClient::connect(
            remote.server.local_addr(),
            tls_server_name(),
            &remote.certificate,
            &grant,
            &key,
        )
        .unwrap();
        for (request, expected) in [(read(&object), reads), (ping(), lists), (echo(), streams)] {
            let (response, handed) = near.call(&request).unwrap();
            assert_eq!(handed.is_some(), response.needs_channel());
            assert_eq!(
                allowed(&Ok(response)),
                expected,
                "{capability:?} {request:?}"
            );
            assert_eq!(allowed(&far.request(request)), expected);
        }
    }
}

#[test]
fn pairing_proofs_are_bound_to_one_connection() {
    let host = Host::new();
    let remote = host.remote();
    let now = unix_now();
    let address = remote.server.local_addr();
    let invitation = PairingInvitation::issue_remote(
        &host.owner,
        host.owner.public_key(),
        remote.certificate.clone(),
        format!("quic://{address}"),
        now,
        60,
    )
    .unwrap();
    let applicant = KeyPair::generate().unwrap();
    let request = PairingRequest::new("applicant", applicant.public_key()).unwrap();
    assert!(PairingProof::create(&invitation, request.clone(), &host.app, &[0; 48]).is_err());

    let heard = remote.raw(ALPN_PAIRING);
    let proof = PairingProof::create(
        &invitation,
        request.clone(),
        &applicant,
        &heard.exporter().unwrap(),
    )
    .unwrap();
    let mut elsewhere = remote.raw(ALPN_PAIRING);
    proof.send(&mut elsewhere).unwrap();
    assert!(matches!(
        read_frame(&mut elsewhere).unwrap(),
        PairingClientResponse::Notice { .. }
    ));
    let mut genuine = heard;
    proof.send(&mut genuine).unwrap();
    assert!(matches!(
        read_frame(&mut genuine).unwrap(),
        PairingClientResponse::Pending { .. }
    ));
    write_frame(
        &mut genuine,
        &PairingClientRequest::Poll {
            id: net_crypto::random_array().unwrap(),
        },
    )
    .unwrap();
    assert!(matches!(
        read_frame(&mut genuine).unwrap(),
        PairingClientResponse::Notice { .. }
    ));

    let applicant = KeyPair::generate().unwrap();
    let mut session = RemotePairingClient::begin(
        address,
        tls_server_name(),
        &remote.certificate,
        &invitation,
        PairingRequest::new("second", applicant.public_key()).unwrap(),
        &applicant,
        now,
    )
    .unwrap();
    assert!(session.poll(now).unwrap().is_none());
}

#[test]
fn stalled_and_oversized_handshakes_are_cut_off() {
    let host = Host::new();
    let local = host.local(AdmissionLimits {
        pairing: 0,
        ..tight()
    });
    let mut near = host.connect_local(&local).unwrap();
    let unused: Vec<_> = (0..3).map(|_| near.call(&echo()).unwrap()).collect();
    if let Ok((used, extra)) = near.call(&echo()) {
        assert!(ServiceChannel::open(extra.unwrap(), &stream_ticket(used), &host.app).is_err());
    }
    assert_eq!(local.0.stats().refused, 1);
    host.connect_local(&local).unwrap();
    drop(unused);

    let limits = AdmissionLimits {
        handshake_millis: 1500,
        ..tight()
    };
    let remote = host.remote_with(limits);

    let mut huge = remote.raw(ALPN_CONTROL);
    huge.write_all(&u32::MAX.to_be_bytes()).unwrap();
    assert!(read_frame::<ServerChallenge, _>(&mut huge).is_err());

    // Dribbling bytes does not extend the overall deadline.
    let mut slow = remote.raw(ALPN_CONTROL);
    let mut encoded = Vec::new();
    write_frame(&mut encoded, host.hello().hello()).unwrap();
    slow.write_all(&encoded[..4]).unwrap();
    let started = Instant::now();
    let silent: Vec<Channel> = (0..3)
        .map(|index| remote.raw(if index == 0 { ALPN_DATA } else { ALPN_CONTROL }))
        .collect();
    assert_eq!(remote.server.stats().handshakes, 4);
    assert!(matches!(
        remote.dialer.open_with(ALPN_CONTROL),
        Err(AccessError::Transport(_))
    ));
    for byte in &encoded[4..] {
        if remote.server.stats().handshakes == 0 {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(8));
        drop(slow.write_all(&[*byte]));
        thread::sleep(Duration::from_millis(100));
    }
    remote.idle();
    drop(silent);
    remote.connect().unwrap();

    let spent = host.remote_with(AdmissionLimits {
        handshake_rate_per_source: 1,
        burst_secs: 1,
        ..tight()
    });
    let held = spent.raw(ALPN_CONTROL);
    assert!(matches!(
        spent.dialer.open_with(ALPN_CONTROL),
        Err(AccessError::Transport(_))
    ));
    drop(held);

    let starved = host.remote_with(AdmissionLimits {
        signature_rate: 2,
        burst_secs: 1,
        ..tight()
    });
    assert!(starved.connect().is_err());
    assert!(starved.server.stats().refused >= 1);
}

#[test]
fn stalled_transfers_leave_control_responsive() {
    let host = Host::new();
    let remote = host.remote_with(tight());
    let object = host.store(4_000_000);
    let mut control = remote.connect().unwrap();
    let mut stalled = Vec::new();
    for _ in 0..4 {
        let used = ticket(control.request(read(&object)).unwrap());
        let (channel, _, reply) = raw_data(&remote, &host.app, &used, Some);
        assert!(matches!(reply, DataReply::Ready { .. }));
        stalled.push(channel);
    }
    wait_for("four transfers", || remote.server.stats().data == 4);
    let mut refused = remote.dialer.data();
    assert!(refused.as_mut().map_or(true, |c| {
        c.set_timeout(Some(Duration::from_secs(10)));
        read_frame::<StreamChallenge, _>(c).is_err()
    }));
    let started = Instant::now();
    assert!(allowed(&control.request(ping())));
    let mut second = remote.connect().unwrap();
    assert!(allowed(&second.request(ping())));
    assert!(started.elapsed() < Duration::from_secs(10));
    assert!(matches!(remote.connect(), Err(AccessError::Transport(_))));
    drop(stalled);
    wait_for("released transfers", || remote.server.stats().data == 0);
    let again = ticket(control.request(read(&object)).unwrap());
    assert_eq!(
        control.download_range(&again, &host.app).unwrap(),
        object.encode().unwrap()
    );

    let local = host.local(AdmissionLimits {
        pairing: 0,
        ..tight()
    });
    let mut near = host.connect_local(&local).unwrap();
    let held: Vec<ServiceChannel> = (0..4)
        .map(|_| {
            let (used, data) = near.call(&echo()).unwrap();
            ServiceChannel::open(data.unwrap(), &stream_ticket(used), &host.app).unwrap()
        })
        .collect();
    wait_for("local transfers", || local.0.stats().data == 4);
    let spare = stream_ticket(control.request(echo()).unwrap());
    if let Ok((_, Some(extra))) = near.call(&echo()) {
        assert!(net_access::local::open_stream(extra, &spare, &host.app).is_err());
    }
    let mut other = host.connect_local(&local).unwrap();
    assert!(allowed(&Ok(other.call(&ping()).unwrap().0)));
    drop(held);
    wait_for("released local transfers", || local.0.stats().data == 0);
}

#[test]
fn concurrent_clients_share_a_listener() {
    let host = Host::new();
    let remote = host.remote_with(AdmissionLimits {
        handshake_rate_per_source: 128,
        ..AdmissionLimits::default()
    });
    let local = host.local(AdmissionLimits::local());
    let mut control = remote.connect().unwrap();
    thread::scope(|scope| {
        for index in 0..8u8 {
            let (host, remote, local) = (&host, &remote, &local);
            scope.spawn(move || {
                let mut far =
                    ControlSession::open(remote.raw(ALPN_CONTROL), &host.grant, &host.app).unwrap();
                let mut near = host.connect_local(local).unwrap();
                for round in 0..4u8 {
                    let payload = vec![index; 20_000];
                    let t = stream_ticket(far.request(&echo()).unwrap());
                    bounce(
                        ServiceChannel::open(remote.dialer.data().unwrap(), &t, &host.app).unwrap(),
                        &payload,
                    );
                    let (t, data) = near.call(&echo()).unwrap();
                    bounce(
                        net_access::local::open_stream(data.unwrap(), &stream_ticket(t), &host.app)
                            .unwrap(),
                        &[round; 4096],
                    );
                }
            });
        }
    });
    assert!(allowed(&control.request(ping())));
    drop((control, remote));
    wait_for("every session", || host.sessions() == 0);
}

#[test]
fn revocation_and_shutdown_end_live_channels_on_both_carriers() {
    for over_quic in [true, false] {
        let host = Host::new();
        let remote = host.remote();
        let local = host.local(AdmissionLimits::local());
        let object = host.store(6_000_000);
        let hello = host.hello().guarded(guard(&host.grant));
        enum Either {
            Near(LocalControlClient),
            Far(RemoteControlClient),
        }
        impl Either {
            fn call(&mut self, request: &Request) -> (TransferTicket, Channel) {
                match self {
                    Self::Near(c) => {
                        let (t, d) = c.call(request).unwrap();
                        (ticket(t), d.unwrap())
                    }
                    Self::Far(c) => (
                        ticket(c.request(request.clone()).unwrap()),
                        c.dialer().data().unwrap(),
                    ),
                }
            }
        }
        let mut client = if over_quic {
            Either::Far(remote.connect().unwrap())
        } else {
            Either::Near(
                LocalControlClient::connect(local.0.control_path(), &host.grant, &host.app, &hello)
                    .unwrap(),
            )
        };
        let (used, data) = client.call(&read(&object));
        let device = EncryptionKeyPair::generate().unwrap();
        let payload = vec![1_u8; 100_000];
        let upload = seal(&device, "mail", &payload, unix_now() - 5);
        let bytes = upload.encode().unwrap();
        let (write, up) = client.call(&Request::RequestWrite {
            object_id: upload.id.clone(),
            mailbox: "mail".into(),
            length: bytes.len() as u64,
            destination: None,
        });
        // An upload stalled halfway is cut off by the same revocation.
        let mut up = up;
        let challenge: StreamChallenge = read_frame(&mut up).unwrap();
        let proof = DataProof::create(
            &host.app,
            &challenge,
            DataTicket::Transfer(write.clone()),
            up.exporter().as_ref(),
        )
        .unwrap();
        write_frame(&mut up, &proof).unwrap();
        assert!(matches!(
            read_frame::<DataReply, _>(&mut up).unwrap(),
            DataReply::Ready { .. }
        ));
        up.write_all(&bytes[..1000]).unwrap();

        let mut delivered = 0;
        let result = read_transfer(data.guarded(guard(&host.grant)), &used, &host.app, |part| {
            if delivered == 0 {
                host.service
                    .lock()
                    .unwrap()
                    .revoke_grant(&host.grant.id().unwrap())
                    .unwrap();
                thread::sleep(Duration::from_millis(300));
            }
            delivered += part.len() as u64;
            Ok(())
        });
        assert_eq!(result, Err(AccessError::Revoked));
        assert!(delivered < used.length);
        up.set_timeout(Some(Duration::from_secs(20)));
        let ended = Instant::now();
        assert!(read_frame::<DataReply, _>(&mut up).is_err());
        assert!(ended.elapsed() < Duration::from_secs(10));
        assert!(
            host.service
                .lock()
                .unwrap()
                .objects()
                .get(&upload.id)
                .is_none()
        );
        assert!(
            write_transfer(
                remote.dialer.data().unwrap(),
                &write,
                &host.app,
                &bytes,
                |_| Ok(())
            )
            .is_err()
        );
    }

    let host = Host::new();
    let remote = host.remote();
    let local = host.local(AdmissionLimits::local());
    let mut far = remote.connect().unwrap();
    let t = stream_ticket(far.request(echo()).unwrap());
    let mut stream = bounce(far.open_service_stream(&t, &host.app).unwrap(), b"a");
    let mut near = host.connect_local(&local).unwrap();
    let (t, d) = near.call(&echo()).unwrap();
    let mut near_stream = bounce(
        net_access::local::open_stream(d.unwrap(), &stream_ticket(t), &host.app).unwrap(),
        b"b",
    );
    let stopped = Instant::now();
    remote.server.stop();
    drop(local);
    assert!(far.request(ping()).is_err());
    assert!(near.call(&ping()).is_err());
    assert!(!matches!(stream.recv(), Ok(Some(_))));
    assert!(!matches!(near_stream.recv(), Ok(Some(_))));
    assert!(stopped.elapsed() < Duration::from_secs(8));
    wait_for("sessions after shutdown", || host.sessions() == 0);
}

#[test]
fn remote_setting_needs_an_owner_command() {
    let host = Host::new();
    let mut service = host.service.lock().unwrap();
    assert_eq!(service.remote_setting(), None);
    let now = unix_now();
    let server = service.server_key();
    let command = |key: &KeyPair, sequence, listen: Option<&str>| {
        SignedCommand::create(
            key,
            &server,
            sequence,
            now + 60,
            OwnerCommand::SetRemote {
                listen: listen.map(Into::into),
            },
        )
        .unwrap()
    };
    assert!(
        service
            .apply_command(&command(&host.app, 1, Some("127.0.0.1:9")), now)
            .is_err()
    );
    assert_eq!(service.remote_setting(), None);
    service
        .apply_command(&command(&host.owner, 1, Some("127.0.0.1:9")), now)
        .unwrap();
    assert_eq!(
        service.remote_setting(),
        Some("127.0.0.1:9".parse().unwrap())
    );
    service
        .apply_command(&command(&host.owner, 2, None), now)
        .unwrap();
    assert_eq!(service.remote_setting(), None);
    service
        .apply_command(&command(&host.owner, 3, Some("127.0.0.1:9")), now)
        .unwrap();
    service.forget_remote_setting().unwrap();
    assert_eq!(service.remote_setting(), None);
}

fn early_client(certificate: &[u8]) -> noq::ClientConfig {
    use noq::rustls::pki_types::CertificateDer;
    let mut roots = noq::rustls::RootCertStore::empty();
    roots
        .add(CertificateDer::from(certificate.to_vec()))
        .unwrap();
    let mut tls = noq::rustls::ClientConfig::builder_with_provider(Arc::new(
        net_crypto::tls::crypto_provider().unwrap(),
    ))
    .with_protocol_versions(&[&noq::rustls::version::TLS13])
    .unwrap()
    .with_root_certificates(roots)
    .with_no_client_auth();
    tls.alpn_protocols = vec![ALPN_DATA.to_vec()];
    tls.enable_early_data = true;
    noq::ClientConfig::new(Arc::new(
        noq::crypto::rustls::QuicClientConfig::try_from(tls).unwrap(),
    ))
}

async fn frame<T: serde::de::DeserializeOwned>(stream: &mut noq::RecvStream) -> T {
    let mut prefix = [0; 4];
    stream.read_exact(&mut prefix).await.unwrap();
    let mut bytes = vec![0; 4 + u32::from_be_bytes(prefix) as usize];
    bytes[..4].copy_from_slice(&prefix);
    stream.read_exact(&mut bytes[4..]).await.unwrap();
    read_frame(&mut bytes.as_slice()).unwrap()
}

async fn challenged(stream: &mut noq::SendStream) {
    stream.write_all(&[0]).await.unwrap();
}

#[test]
fn early_data_and_migration_are_refused() {
    let host = Host::new();
    let remote = host.remote();
    let address = remote.server.local_addr();
    let mut control = remote.connect().unwrap();
    let first = stream_ticket(control.request(echo()).unwrap());
    let socket = || UdpSocket::bind("127.0.0.1:0").unwrap();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let endpoint = noq::Endpoint::client("127.0.0.1:0".parse().unwrap()).unwrap();
        endpoint.set_default_client_config(early_client(&remote.certificate));
        for _ in 0..2 {
            let connecting = endpoint.connect(address, tls_server_name()).unwrap();
            let Err(connecting) = connecting.into_0rtt() else {
                panic!("the listener offered early data");
            };
            let connection = connecting.await.unwrap();
            let (mut send, mut recv) = connection.open_bi().await.unwrap();
            challenged(&mut send).await;
            frame::<StreamChallenge>(&mut recv).await;
            connection.close(0u32.into(), b"");
        }

        let connection = endpoint
            .connect(address, tls_server_name())
            .unwrap()
            .await
            .unwrap();
        let (mut send, mut recv) = connection.open_bi().await.unwrap();
        challenged(&mut send).await;
        let challenge: StreamChallenge = frame(&mut recv).await;
        let mut exported = [0; 48];
        connection
            .export_keying_material(&mut exported, EXPORTER_LABEL, EXPORTER_CONTEXT)
            .unwrap();
        let proof = DataProof::create(
            &host.app,
            &challenge,
            DataTicket::Stream(first),
            Some(&exported),
        )
        .unwrap();
        let mut bytes = Vec::new();
        write_frame(&mut bytes, &proof).unwrap();
        let mut data = Vec::new();
        write_frame(
            &mut data,
            &StreamFrame::Data {
                data: b"moved".to_vec(),
            },
        )
        .unwrap();
        send.write_all(&bytes).await.unwrap();
        assert!(matches!(frame(&mut recv).await, DataReply::Ready { .. }));
        send.write_all(&data).await.unwrap();
        frame::<StreamFrame>(&mut recv).await;

        endpoint.rebind(socket()).unwrap();
        drop(send.write_all(&data).await);
        let moved =
            tokio::time::timeout(Duration::from_millis(1500), recv.read(&mut [0u8; 1])).await;
        assert!(!matches!(moved, Ok(Ok(_))), "the connection migrated");
    });
    assert!(allowed(&control.request(ping())));
}

#[test]
fn garbage_datagrams_do_not_disturb_the_listener() {
    let host = Host::new();
    let remote = host.remote();
    let address: SocketAddr = remote.server.local_addr();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let flood = thread::spawn(move || {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        while !flag.load(Ordering::Relaxed) {
            drop(socket.send_to(&[0xc0; 1200], address));
            drop(socket.send_to(&[0x40; 200], address));
            thread::sleep(Duration::from_millis(1));
        }
    });
    let mut control = remote.connect().unwrap();
    assert!(allowed(&control.request(ping())));
    stop.store(true, Ordering::Relaxed);
    flood.join().unwrap();
}

#[test]
fn local_transfers_use_private_single_channels() {
    let host = Host::new();
    let local = host.local(AdmissionLimits::local());
    let object = host.store(300_000);
    let mut near = host.connect_local(&local).unwrap();
    let (t, d) = near.call(&echo()).unwrap();
    let _held = bounce(
        net_access::local::open_stream(d.unwrap(), &stream_ticket(t), &host.app).unwrap(),
        &vec![3; 60_000],
    );
    let (t, d) = near.call(&read(&object)).unwrap();
    assert_eq!(
        read_transfer(d.unwrap(), &ticket(t), &host.app, |_| Ok(())).unwrap(),
        object.encode().unwrap()
    );
    drop(near);
    wait_for("local session cleanup", || host.sessions() == 0);
}

#[cfg(unix)]
#[test]
fn unix_descriptors_pass_only_over_the_control_socket() {
    use std::os::fd::AsRawFd as _;
    use std::os::unix::fs::PermissionsExt as _;
    use std::os::unix::net::UnixStream;
    let (control, peer) = UnixStream::pair().unwrap();
    let (mut server, client) = UnixStream::pair().unwrap();
    net_access_platform::send_stream(&control, &client).unwrap();
    drop(client);
    let mut passed = net_access::local::receive_handoff(&peer).unwrap();
    assert_ne!(passed.as_raw_fd(), server.as_raw_fd());
    assert!(passed.local_addr().unwrap().is_unnamed());
    server.write_all(b"passed").unwrap();
    let mut seen = [0; 6];
    passed.read_exact(&mut seen).unwrap();
    assert_eq!(&seen, b"passed");
    (&control).write_all(&[0]).unwrap();
    assert!(net_access::local::receive_handoff(&peer).is_err());

    let host = Host::new();
    let local = host.local(AdmissionLimits::local());
    let mode = std::fs::metadata(local.0.control_path())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[cfg(windows)]
mod pipes {
    use super::*;
    use net_access_platform::{PIPE_DACL, WindowsPipeListener, WindowsPipeStream};

    const TARGET: &str = "QL_TEST_PIPE_TARGET";
    const REACHED: &str = "intruder-was-cut-off";

    /// Runs as the second process of the test below.
    #[test]
    fn intruder() {
        let Ok(name) = std::env::var(TARGET) else {
            return;
        };
        let mut pipe = WindowsPipeStream::connect(&name).unwrap();
        drop(pipe.write_all(&[0, 0, 0, 2, b'{', b'}']));
        pipe.set_timeouts(Some(Duration::from_secs(20)), None);
        let mut byte = [0];
        assert!(
            matches!(pipe.read(&mut byte), Ok(0)),
            "the intruder was served"
        );
        std::fs::write(std::env::temp_dir().join(&name), REACHED).unwrap();
    }

    fn intrude(name: &str) -> std::process::Child {
        std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "transport::pipes::intruder", "--nocapture"])
            .env(TARGET, name)
            .spawn()
            .unwrap()
    }

    fn was_cut_off(mut child: std::process::Child, name: &str) {
        assert!(child.wait().unwrap().success());
        let marker = std::env::temp_dir().join(name);
        assert_eq!(std::fs::read_to_string(&marker).unwrap(), REACHED);
        std::fs::remove_file(marker).unwrap();
    }

    fn name() -> String {
        format!(
            "ql-test-{}",
            net_access::key::hex_bytes_for_platform(&net_crypto::random_array::<8>().unwrap())
        )
    }

    fn assert_private(dacl: &str) {
        assert!(dacl.starts_with("D:P"), "{dacl}");
        assert_eq!(
            dacl.get(dacl.find('(').unwrap()..),
            PIPE_DACL.get(PIPE_DACL.find('(').unwrap()..),
            "{dacl}"
        );
    }

    #[test]
    fn another_process_cannot_use_a_transfer_pipe() {
        let host = Host::new();
        let local = host.local(AdmissionLimits::local());
        let mut near = host.connect_local(&local).unwrap();
        let (_, taken) = near.pending_offer(&echo()).unwrap();
        let (_, fresh) = near.pending_offer(&echo()).unwrap();
        assert_ne!(taken, fresh);
        let pipe = WindowsPipeStream::connect(&fresh).unwrap();
        assert_eq!(pipe.peer_process(), std::process::id());
        assert_private(&pipe.dacl().unwrap());
        assert!(
            WindowsPipeStream::connect(&fresh).is_err(),
            "a transfer pipe is single use"
        );
        drop(pipe);

        was_cut_off(intrude(&taken), &taken);

        let own = name();
        let listener = WindowsPipeListener::bind_once(&own).unwrap();
        let child = intrude(&own);
        let refused =
            net_access::local::accept_from(&listener, std::process::id(), Duration::from_secs(20));
        assert_eq!(refused.err(), Some(AccessError::Authentication));
        was_cut_off(child, &own);
    }

    #[test]
    fn pipes_are_owner_only_duplex_and_interruptible() {
        let host = Host::new();
        let local = host.local(AdmissionLimits::local());
        let control = net_access_platform::connect_control(local.0.control_path()).unwrap();
        assert_private(&control.dacl().unwrap());
        let control_name = net_access_platform::control_pipe_name(local.0.control_path());
        assert!(WindowsPipeListener::bind(&control_name).is_err());
        drop(control);

        let own = name();
        let listener = WindowsPipeListener::bind_once(&own).unwrap();
        assert_private(&listener.dacl().unwrap());
        let mut client = WindowsPipeStream::connect(&own).unwrap();
        let server = Arc::new(listener.accept().unwrap());
        server.set_timeouts(Some(Duration::from_millis(100)), None);
        let mut byte = [0u8; 1];
        assert_eq!(
            (&*server).read(&mut byte).unwrap_err().kind(),
            std::io::ErrorKind::TimedOut
        );
        server.set_timeouts(None, None);
        let reading = server.clone();
        let blocked = thread::spawn(move || {
            let mut byte = [0u8; 1];
            (&*reading).read_exact(&mut byte).unwrap();
            byte
        });
        thread::sleep(Duration::from_millis(100));
        (&*server).write_all(b"z").unwrap();
        client.read_exact(&mut byte).unwrap();
        assert_eq!(&byte, b"z");
        client.write_all(b"y").unwrap();
        assert_eq!(&blocked.join().unwrap(), b"y");
        let reading = server.clone();
        let blocked = thread::spawn(move || (&*reading).read(&mut [0u8; 1]).unwrap());
        thread::sleep(Duration::from_millis(100));
        server.shutdown();
        assert_eq!(blocked.join().unwrap(), 0);
        assert_eq!(client.read(&mut byte).unwrap(), 0);
        assert!(WindowsPipeStream::connect("..\\..\\c").is_err());
    }
}

#[test]
fn control_latency_holds_during_bulk_transfer() {
    let host = Host::new();
    let remote = host.remote();
    let object = host.store(8_000_000);
    let mut control = remote.connect().unwrap();
    let mut measure = || {
        let started = Instant::now();
        assert!(allowed(&control.request(ping())));
        started.elapsed()
    };
    let idle = (0..5).map(|_| measure()).min().unwrap();
    let mut other = remote.connect().unwrap();
    let used = ticket(other.request(read(&object)).unwrap());
    let channel = remote.dialer.data().unwrap();
    let key = host.app.duplicate().unwrap();
    let started = Instant::now();
    let total = used.length;
    let bulk = thread::spawn(move || {
        read_transfer(channel, &used, &key, |_| Ok(()))
            .unwrap()
            .len()
    });
    let mut worst = Duration::ZERO;
    while !bulk.is_finished() {
        worst = worst.max(measure());
    }
    assert_eq!(bulk.join().unwrap() as u64, total);
    let elapsed = started.elapsed();
    assert!(
        worst < (idle * 1000).max(Duration::from_secs(5))
            && worst < elapsed + Duration::from_secs(1),
        "{total} bytes in {elapsed:?}; control idle {idle:?}, loaded {worst:?}"
    );
}
