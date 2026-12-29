// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
#![cfg(unix)]
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use net_access::channel::{DataProof, DataReply, DataTicket, serve_data, unix_now};
use net_access::command::{OwnerCommand, SignedCommand};
use net_access::delivery::PeerLink;
use net_access::relay::link::{self, LinkStream, Packet};
use net_access::relay::path::*;
use net_access::relay::secure::{self, Calling, Record};
use net_access::relay::*;

use super::*;
use IntegrationCapability::{ServiceRead, ServiceRegister};

const WAIT: Duration = Duration::from_secs(10);

fn ended(reason: EndReason) -> AccessError {
    AccessError::Relay(reason)
}

fn endpoint(name: &str, host: &KeyPair) -> ApplicationEndpoint {
    ApplicationEndpoint {
        service_id: name.into(),
        host: host.public_key().identifier(),
        kind: ServiceType::Generic,
        limits: None,
        shared: true,
    }
}

fn only(capability: IntegrationCapability, name: &str) -> CapabilityRule {
    CapabilityRule {
        capability,
        resources: vec![ResourceSelector::one(
            ResourceKind::Service,
            ResourceId::new(format!("service:{name}")).unwrap(),
        )],
    }
}

fn open(name: &str, node: Option<&str>, requires: PathRequirements) -> RelayRequest {
    RelayRequest::Open {
        service_id: name.into(),
        node: node.map(Into::into),
        requires,
    }
}

fn host_op(name: &str) -> RelayRequest {
    RelayRequest::Host {
        service_id: name.into(),
    }
}

struct Node {
    owner: KeyPair,
    service: Shared,
}

struct App {
    service: Shared,
    key: KeyPair,
    grant: Grant,
    control: ServerConnection,
}

fn pair() -> (Channel, Channel) {
    let (a, b) = std::os::unix::net::UnixStream::pair().unwrap();
    (Channel::unix(a).unwrap(), Channel::unix(b).unwrap())
}

impl Node {
    fn new(name: &str) -> Self {
        let owner = KeyPair::generate().unwrap();
        let service = memory_service(&owner);
        service
            .lock()
            .unwrap()
            .set_route_limit(Some(name.into()), Arc::new(|_| None));
        Self { owner, service }
    }

    fn try_policy(&self, policy: RelayPolicy) -> Result<u64, AccessError> {
        let mut service = self.service.lock().unwrap();
        let now = unix_now();
        let command = SignedCommand::create(
            &self.owner,
            &service.server_key(),
            service.settings().sequence + 1,
            now + 60,
            OwnerCommand::SetRelay { policy },
        )
        .unwrap();
        service.apply_command(&command, now)
    }

    fn policy(&self, endpoints: Vec<ApplicationEndpoint>, peers: &[&str]) {
        self.try_policy(RelayPolicy {
            endpoints,
            peers: peers.iter().map(|peer| (*peer).to_owned()).collect(),
        })
        .unwrap();
    }

    fn app(&self, rules: Vec<CapabilityRule>) -> App {
        self.app_for(rules, 600)
    }

    fn app_for(&self, rules: Vec<CapabilityRule>, life: u64) -> App {
        let key = KeyPair::generate().unwrap();
        let now = unix_now();
        let grant =
            Grant::issue(&self.owner, key.public_key(), rules, now - 5, now + life).unwrap();
        self.service
            .lock()
            .unwrap()
            .register_grant(grant.clone(), now)
            .unwrap();
        let handshake = Handshake::new(grant.id().unwrap(), &key.public_key()).unwrap();
        let mut control = ServerConnection::new(self.service.clone());
        let challenge = control.challenge(handshake.hello()).unwrap();
        let proof = handshake
            .answer(&grant.body.issuer, &challenge, &key)
            .unwrap();
        control
            .complete(handshake.hello(), &challenge, &proof, now, 300)
            .unwrap();
        App {
            service: self.service.clone(),
            key,
            grant,
            control,
        }
    }

    fn links(&self, peer: &str, rtt: Option<u64>) {
        let links = rtt
            .map(|rtt| PeerLink {
                peer: peer.into(),
                rtt_ms: Some(rtt),
                reachable: true,
            })
            .into_iter()
            .collect();
        self.service
            .lock()
            .unwrap()
            .publish_delivery(links, Vec::new());
    }

    fn revoke(&self, app: &App) {
        self.service
            .lock()
            .unwrap()
            .revoke_grant(&app.grant.id().unwrap())
            .unwrap();
    }
}

fn both() -> Vec<CapabilityRule> {
    vec![
        rule(ServiceRead, ResourceKind::Service),
        rule(ServiceRegister, ResourceKind::Service),
    ]
}

type Dial = Box<dyn FnOnce() -> Result<RelayStream, AccessError> + Send>;

impl App {
    fn ask(&mut self, request: RelayRequest) -> Result<Response, AccessError> {
        self.control.request(Request::Relay { request }, unix_now())
    }

    fn refusal(&mut self, request: RelayRequest) -> EndReason {
        match self.ask(request).unwrap() {
            Response::Relay { reply } => match *reply {
                RelayReply::Refused { reason } => reason,
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        }
    }

    fn ticket(&mut self, request: RelayRequest) -> (ServiceTicket, Channel) {
        let response = self.ask(request).unwrap();
        let Response::ServiceTicket { ticket, .. } = response else {
            panic!("{response:?}");
        };
        (ticket, self.data())
    }

    fn data(&self) -> Channel {
        let (client, server) = pair();
        let service = self.service.clone();
        thread::spawn(move || drop(serve_data(server, &service)));
        client
    }

    fn listen(&mut self, name: &str) -> RelayListener {
        let (ticket, channel) = self.ticket(host_op(name));
        RelayListener::open(channel, &ticket, &self.key).unwrap()
    }

    fn dial(&mut self, name: &str, node: Option<&str>, options: ConnectOptions) -> Dial {
        let (ticket, channel) = self.ticket(open(name, node, options.requires));
        let channel = channel.guarded(revocation::guard(&self.grant));
        let key = self.key.duplicate().unwrap();
        Box::new(move || RelayStream::connect(channel, &ticket, &key, &options))
    }

    fn accept(&mut self, name: &str, call: &IncomingCall) -> Dial {
        let (ticket, channel) = self.ticket(RelayRequest::Accept {
            service_id: name.into(),
            call: call.call.clone(),
        });
        let (key, id) = (self.key.duplicate().unwrap(), call.call.clone());
        Box::new(move || RelayStream::accept(channel, &ticket, &key, &id, |_| true))
    }

    fn raw(&mut self, request: RelayRequest) -> Channel {
        let (ticket, mut channel) = self.ticket(request);
        channel.set_timeout(Some(WAIT));
        let challenge: StreamChallenge = read_frame(&mut channel).unwrap();
        let proof =
            DataProof::create(&self.key, &challenge, DataTicket::Stream(ticket), None).unwrap();
        write_frame(&mut channel, &proof).unwrap();
        assert!(matches!(
            read_frame::<DataReply, _>(&mut channel).unwrap(),
            DataReply::Ready { .. }
        ));
        channel
    }
}

fn join(dial: Dial, host: &mut App, listener: &mut RelayListener) -> (RelayStream, RelayStream) {
    let caller = thread::spawn(dial);
    let call = listener.next(Some(WAIT)).unwrap().unwrap();
    let name = listener.endpoint().service_id.clone();
    let accepted = host.accept(&name, &call)().unwrap();
    (caller.join().unwrap().unwrap(), accepted)
}

fn connect(
    caller: &mut App,
    host: &mut App,
    listener: &mut RelayListener,
) -> (RelayStream, RelayStream) {
    let name = listener.endpoint().service_id.clone();
    join(
        caller.dial(&name, None, ConnectOptions::default()),
        host,
        listener,
    )
}

fn next(channel: &mut Channel) -> RelayFrame {
    RelayFrame::read(channel, 1 << 20).unwrap()
}

fn fixture() -> (Node, App, App, RelayListener) {
    let node = Node::new("a");
    let (mut host, caller) = (node.app(both()), node.app(both()));
    node.policy(vec![endpoint("svc", &host.key)], &["b"]);
    let listener = host.listen("svc");
    (node, host, caller, listener)
}

#[test]
fn relay_authorization_matrix() {
    let node = Node::new("a");
    node.links("b", Some(10));
    let mut host = node.app(vec![only(ServiceRegister, "svc")]);
    let mut other = node.app(both());
    let mut reader = node.app(vec![only(ServiceRead, "svc")]);
    let mut farther = node.app(vec![only(ServiceRead, "svc@b")]);
    let mut stranger = node.app(vec![rule(
        IntegrationCapability::PeerRead,
        ResourceKind::Peer,
    )]);
    assert_eq!(host.ask(host_op("svc")), Err(AccessError::Denied));
    let mut private = endpoint("two", &other.key);
    private.shared = false;
    node.policy(vec![endpoint("svc", &host.key), private], &["b"]);

    let call = "0".repeat(32);
    let accept = || RelayRequest::Accept {
        service_id: "svc".into(),
        call: call.clone(),
    };
    let decline = || RelayRequest::Decline {
        service_id: "svc".into(),
        call: call.clone(),
    };
    let probe = |name: &str, node: Option<&str>| RelayRequest::Probe {
        service_id: name.into(),
        node: node.map(Into::into),
    };
    let plain = PathRequirements::default;
    for app in [&mut reader, &mut stranger, &mut farther] {
        for request in [host_op("svc"), accept(), decline()] {
            assert_eq!(app.ask(request), Err(AccessError::Denied));
        }
        assert!(app.ask(open("two", None, plain())).is_err());
    }
    // Holding the capability is not enough without the owner's approval.
    for request in [
        host_op("svc"),
        accept(),
        decline(),
        host_op("nope"),
        probe("nope", None),
    ] {
        assert_eq!(other.ask(request), Err(AccessError::Denied));
    }
    assert_eq!(other.ask(probe("svc", Some("c"))), Err(AccessError::Denied));
    assert_eq!(
        reader.ask(probe("svc", Some("b"))),
        Err(AccessError::Denied)
    );
    assert_eq!(farther.ask(probe("svc", None)), Err(AccessError::Denied));
    assert_eq!(
        host.ask(open("svc", None, plain())),
        Err(AccessError::Denied)
    );
    assert!(matches!(
        farther.ask(probe("svc", Some("b"))),
        Ok(Response::Relay { .. })
    ));

    let listed = |app: &mut App| match app.ask(RelayRequest::List).unwrap() {
        Response::Relay { reply } => match *reply {
            RelayReply::Endpoints { endpoints } => endpoints.len(),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    };
    assert_eq!(
        (
            listed(&mut other),
            listed(&mut reader),
            listed(&mut stranger)
        ),
        (2, 1, 0)
    );

    assert_eq!(
        reader.refusal(open("svc", None, plain())),
        EndReason::Unavailable
    );
    assert_eq!(host.refusal(accept()), EndReason::Unavailable);
    assert_eq!(host.refusal(decline()), EndReason::Unavailable);
    // Legacy modes cannot impersonate or reach an application endpoint.
    assert_eq!(
        node.service.lock().unwrap().service_mode("svc"),
        Some(ServiceStreamMode::Application)
    );
    for (mode, name, error) in [
        (ServiceStreamMode::Relay, "svc", AccessError::Conflict),
        (
            ServiceStreamMode::Application,
            "new",
            AccessError::ApprovalRequired,
        ),
    ] {
        let request = Request::RegisterService {
            service_id: name.into(),
            mode,
        };
        assert_eq!(other.control.request(request, unix_now()), Err(error));
    }
    let legacy = Request::OpenService {
        service_id: "svc".into(),
    };
    assert_eq!(
        reader.control.request(legacy, unix_now()),
        Err(AccessError::Denied)
    );

    let mut listener = host.listen("svc");
    assert_eq!(host.ask(host_op("svc")), Err(AccessError::Conflict));
    assert_eq!(listed(&mut reader), 1);

    // A call belongs to the listener it was announced on.
    let _second = other.listen("two");
    let mut raw = reader.raw(open("svc", None, plain()));
    let incoming = listener.next(Some(WAIT)).unwrap().unwrap();
    let stolen = RelayRequest::Accept {
        service_id: "two".into(),
        call: incoming.call.clone(),
    };
    assert_eq!(other.refusal(stolen), EndReason::Unavailable);
    host.ask(RelayRequest::Decline {
        service_id: "svc".into(),
        call: incoming.call,
    })
    .unwrap();
    assert_eq!(next(&mut raw), RelayFrame::End(EndReason::Declined));

    // Tickets work once, and revocation lands between issue and use.
    let (ticket, channel) = reader.ticket(open("svc", None, plain()));
    node.revoke(&reader);
    assert!(
        RelayStream::connect(channel, &ticket, &reader.key, &ConnectOptions::default()).is_err()
    );
    assert!(!allowed(&reader.ask(RelayRequest::List)));

    let (ticket, channel) = farther.ticket(open("svc", Some("b"), plain()));
    let key = farther.key.duplicate().unwrap();
    let copy = ticket.clone();
    let first = thread::spawn(move || {
        RelayStream::connect(channel, &copy, &key, &ConnectOptions::default())
    });
    thread::sleep(Duration::from_millis(300));
    assert!(
        RelayStream::connect(
            farther.data(),
            &ticket,
            &farther.key,
            &ConnectOptions::default()
        )
        .is_err()
    );
    node.links("b", None);
    assert_eq!(
        first.join().unwrap().unwrap_err(),
        ended(EndReason::PathLost)
    );

    // Withdrawing approval ends the listener.
    node.policy(Vec::new(), &[]);
    assert_eq!(listener.next(Some(WAIT)), Err(ended(EndReason::Withdrawn)));
    assert_eq!(host.ask(host_op("svc")), Err(AccessError::Denied));

    let handshake = Handshake::new(other.grant.id().unwrap(), &other.key.public_key())
        .unwrap()
        .offering(&[]);
    let mut old = ServerConnection::new(node.service.clone());
    let challenge = old.challenge(handshake.hello()).unwrap();
    let proof = handshake
        .answer(&node.owner.public_key(), &challenge, &other.key)
        .unwrap();
    old.complete(handshake.hello(), &challenge, &proof, unix_now(), 300)
        .unwrap();
    assert_eq!(
        old.request(
            Request::Relay {
                request: RelayRequest::List
            },
            unix_now()
        ),
        Ok(Response::Error {
            code: ErrorCode::Unsupported
        })
    );
}

#[test]
fn streams_carry_ordered_data_and_close_cleanly() {
    let (_node, mut host, mut caller, mut listener) = fixture();
    let (left, mut right) = connect(&mut caller, &mut host, &mut listener);
    assert_eq!(left.peer(), &host.key.public_key());
    assert_eq!(right.peer(), &caller.key.public_key());
    assert_eq!(left.exported(), right.exported());
    assert_eq!(left.info().path.scope, PathScope::Local);
    let size = left.sender().max_payload();
    assert!(left.sender().send(&vec![0; size + 1]).is_err());
    let sender = left.sender().clone();
    let echo = thread::spawn(move || {
        while let Some(bytes) = right.receiver().recv().unwrap() {
            right.sender().send(&bytes).unwrap();
        }
    });
    let (tx, mut rx) = left.split();
    let writer = thread::spawn(move || {
        for index in 0..200_u32 {
            let mut bytes = vec![index as u8; 8000];
            bytes[0] = (index % 251) as u8;
            sender.send(&bytes).unwrap();
        }
    });
    for index in 0..200_u32 {
        assert_eq!(rx.recv().unwrap().unwrap()[0], (index % 251) as u8);
    }
    writer.join().unwrap();
    assert_eq!(rx.poll(Duration::from_millis(10)), Ok(Polled::Waiting));
    tx.close().unwrap();
    echo.join().unwrap();
}

#[test]
fn halves_progress_when_both_send() {
    let (_node, mut host, mut caller, mut listener) = fixture();
    let (left, right) = connect(&mut caller, &mut host, &mut listener);
    let (a_tx, mut a_rx) = left.split();
    let (b_tx, mut b_rx) = right.split();
    // Both writers fill their window before anyone reads.
    let writers: Vec<_> = [a_tx, b_tx]
        .into_iter()
        .map(|tx| {
            thread::spawn(move || {
                (0..100).for_each(|_| tx.send(&[7; 10_000]).unwrap());
                tx
            })
        })
        .collect();
    let reader = thread::spawn(move || {
        (0..100).for_each(|_| drop(b_rx.recv().unwrap().unwrap()));
        b_rx
    });
    (0..100).for_each(|_| drop(a_rx.recv().unwrap().unwrap()));
    let _kept: Vec<_> = writers.into_iter().map(|w| w.join().unwrap()).collect();
    drop(reader.join().unwrap());
}

#[test]
fn limits_cancellation_and_expiry() {
    let node = Node::new("a");
    let (mut host, mut caller) = (node.app(both()), node.app(both()));
    let mut config = endpoint("svc", &host.key);
    config.kind = ServiceType::Control;
    config.limits = Some(RelayLimits {
        max_clients: 3,
        idle_secs: 4,
        max_frame_bytes: 2048,
        ..ServiceType::Control.defaults()
    });
    node.policy(vec![config.clone()], &[]);
    let mut listener = host.listen("svc");
    let (a, mut b) = connect(&mut caller, &mut host, &mut listener);
    // A full window holds the sender back without harming other streams.
    while a
        .sender()
        .try_send(1500, Duration::from_millis(50), || Ok(vec![1; 1500]))
        .unwrap()
    {}
    let (c, mut d) = connect(&mut caller, &mut host, &mut listener);
    c.sender().send(b"free").unwrap();
    assert_eq!(d.receiver().recv().unwrap().unwrap(), b"free");
    let third = connect(&mut caller, &mut host, &mut listener);
    assert_eq!(
        caller.refusal(open("svc", None, PathRequirements::default())),
        EndReason::Busy
    );
    assert!(b.receiver().recv().unwrap().is_some());
    drop(third);
    drop(a);
    let outcome = loop {
        if let Err(error) = b.receiver().recv() {
            break error;
        }
    };
    assert_eq!(outcome, ended(EndReason::Disconnected));
    assert_eq!(d.receiver().recv(), Err(ended(EndReason::Idle)));

    let mut brief = node.app_for(both(), 2);
    let (_e, mut f) = connect(&mut brief, &mut host, &mut listener);
    assert_eq!(f.receiver().recv(), Err(ended(EndReason::Expired)));

    let (_g, mut h) = connect(&mut caller, &mut host, &mut listener);
    node.revoke(&caller);
    assert_eq!(h.receiver().recv(), Err(ended(EndReason::Revoked)));
    let mut again = node.app(both());
    let (mut i, _j) = connect(&mut again, &mut host, &mut listener);
    node.revoke(&again);
    assert_eq!(i.receiver().recv(), Err(AccessError::Revoked));

    // Withdrawal reaches pending calls too.
    let mut last = node.app(both());
    let dial = last.dial("svc", None, ConnectOptions::default());
    let waiting = thread::spawn(dial);
    listener.next(Some(WAIT)).unwrap().unwrap();
    listener.closer().close();
    assert_eq!(
        waiting.join().unwrap().unwrap_err(),
        ended(EndReason::Unavailable)
    );
}

#[test]
fn node_enforces_flow_and_framing() {
    let (_node, mut host, mut caller, mut listener) = fixture();
    let mut setup = || {
        let mut left = caller.raw(open("svc", None, PathRequirements::default()));
        let call = listener.next(Some(WAIT)).unwrap().unwrap().call;
        let mut right = host.raw(RelayRequest::Accept {
            service_id: "svc".into(),
            call,
        });
        let RelayFrame::Ready(ready) = next(&mut left) else {
            panic!()
        };
        assert_eq!(next(&mut right), RelayFrame::Ready(ready.clone()));
        (left, right, ready)
    };
    let window = ServiceType::Generic.defaults().window_bytes as usize;
    let cases: Vec<Vec<RelayFrame>> = vec![
        vec![RelayFrame::Credit(1)],
        vec![RelayFrame::Data(vec![0; 16_385])],
        vec![RelayFrame::Data(vec![0; 16_384]); window / 16_384 + 1],
        vec![RelayFrame::Notice(b"{}".to_vec())],
    ];
    for frames in cases {
        let (mut left, mut right, _) = setup();
        for frame in frames {
            drop(frame.write(&mut left));
        }
        assert_eq!(next(&mut left), RelayFrame::End(EndReason::Violation));
        let mut frame = next(&mut right);
        while matches!(frame, RelayFrame::Data(_)) {
            frame = next(&mut right);
        }
        assert_eq!(frame, RelayFrame::End(EndReason::Violation));
    }
    // An application cannot claim the node revoked someone.
    let (mut left, mut right, _) = setup();
    RelayFrame::End(EndReason::Revoked)
        .write(&mut left)
        .unwrap();
    assert_eq!(next(&mut right), RelayFrame::End(EndReason::Disconnected));

    // The node sees only ciphertext, and a forged orderly close is caught.
    let (c_ticket, channel) = caller.ticket(open("svc", None, PathRequirements::default()));
    let key = caller.key.duplicate().unwrap();
    let client = thread::spawn(move || {
        RelayStream::connect(channel, &c_ticket, &key, &ConnectOptions::default())
    });
    let call = listener.next(Some(WAIT)).unwrap().unwrap().call;
    let mut right = host.raw(RelayRequest::Accept {
        service_id: "svc".into(),
        call,
    });
    let RelayFrame::Ready(ready) = next(&mut right) else {
        panic!()
    };
    let read = |right: &mut Channel| loop {
        if let RelayFrame::Data(bytes) = next(right) {
            return bytes;
        }
    };
    let mut hello = Vec::new();
    loop {
        let part = read(&mut right);
        hello.extend_from_slice(&part[1..]);
        if part[0] == 0 {
            break;
        }
    }
    let (mut session, reply) = secure::answer(&host.key, &ready, &hello).unwrap();
    let parts: Vec<_> = reply.chunks(8000).collect();
    for (index, part) in parts.iter().enumerate() {
        RelayFrame::Data([&[u8::from(index + 1 < parts.len())][..], part].concat())
            .write(&mut right)
            .unwrap();
    }
    assert_eq!(
        session.receive.open(&read(&mut right)).unwrap(),
        Record::Confirm
    );
    RelayFrame::Data(session.send.seal(&Record::Confirm).unwrap())
        .write(&mut right)
        .unwrap();
    let mut stream = client.join().unwrap().unwrap();
    let secret = b"attack at dawn attack at dawn";
    stream.sender().send(secret).unwrap();
    let seen = read(&mut right);
    assert!(!seen.windows(6).any(|w| w == b"attack"));
    assert_eq!(
        session.receive.open(&seen).unwrap(),
        Record::Data(secret.to_vec())
    );
    RelayFrame::End(EndReason::Closed)
        .write(&mut right)
        .unwrap();
    assert_eq!(
        stream.receiver().recv(),
        Err(ended(EndReason::Disconnected))
    );
}

fn ready_for(caller: &KeyPair, host: &KeyPair) -> Established {
    let (c, h) = (
        caller.public_key().identifier(),
        host.public_key().identifier(),
    );
    Established {
        call: "1".repeat(32),
        service_id: "svc".into(),
        kind: ServiceType::Messages,
        limits: ServiceType::Messages.defaults(),
        path: PathReport::build(
            vec![
                PathLeg::application(None, None, &c, "n"),
                PathLeg::application(None, None, "n", &h),
            ],
            FastPath::NotApplicable,
            true,
        ),
        caller: c,
        host: h,
    }
}

#[test]
fn handshake_binds_both_keys_and_terms() {
    let (c, h, x) = (
        KeyPair::generate().unwrap(),
        KeyPair::generate().unwrap(),
        KeyPair::generate().unwrap(),
    );
    let ready = ready_for(&c, &h);
    let (_, hello) = Calling::start(&c, &ready).unwrap();
    for change in [
        |r: &mut Established| r.call = "2".repeat(32),
        |r: &mut Established| r.service_id = "other".into(),
        |r: &mut Established| r.limits.max_frame_bytes = 4096,
    ] {
        let mut other = ready.clone();
        change(&mut other);
        assert_eq!(
            secure::answer(&h, &other, &hello).unwrap_err(),
            AccessError::BindingMismatch
        );
    }
    let mut other = ready.clone();
    other.caller = x.public_key().identifier();
    assert_eq!(
        secure::answer(&h, &other, &hello).unwrap_err(),
        AccessError::BindingMismatch
    );
    let mut flipped = hello.clone();
    *flipped.last_mut().unwrap() ^= 1;
    assert!(secure::answer(&h, &ready, &flipped).is_err());
    assert!(secure::answer(&x, &ready, &hello).is_err());

    // A reply from another handshake fails.
    let (_, reply) = secure::answer(&h, &ready, &hello).unwrap();
    let (second, _) = Calling::start(&c, &ready).unwrap();
    assert_eq!(
        second.finish(&reply).unwrap_err(),
        AccessError::Authentication
    );

    let (calling, hello) = Calling::start(&c, &ready).unwrap();
    let (mut server, reply) = secure::answer(&h, &ready, &hello).unwrap();
    let mut client = calling.finish(&reply).unwrap();
    let one = client.send.seal(&Record::Data(b"1".to_vec())).unwrap();
    let two = client.send.seal(&Record::Close).unwrap();
    assert!(client.receive.open(&one).is_err());
    assert_eq!(
        server.receive.open(&one).unwrap(),
        Record::Data(b"1".to_vec())
    );
    assert_eq!(server.receive.open(&two).unwrap(), Record::Close);
    assert!(server.receive.open(&one).is_err());
}

#[test]
fn pinned_hosts_and_refused_callers() {
    let (_node, mut host, mut caller, mut listener) = fixture();
    let options = ConnectOptions {
        host: Some("0".repeat(96)),
        ..ConnectOptions::default()
    };
    let dial = thread::spawn(caller.dial("svc", None, options));
    let call = listener.next(Some(WAIT)).unwrap().unwrap();
    drop(host.accept("svc", &call)());
    assert_eq!(
        dial.join().unwrap().unwrap_err(),
        AccessError::Authentication
    );

    let dial = thread::spawn(caller.dial("svc", None, ConnectOptions::default()));
    let call = listener.next(Some(WAIT)).unwrap().unwrap().call;
    let (ticket, channel) = host.ticket(RelayRequest::Accept {
        service_id: "svc".into(),
        call: call.clone(),
    });
    let refused = RelayStream::accept(channel, &ticket, &host.key, &call, |_| false);
    assert_eq!(refused.unwrap_err(), ended(EndReason::Declined));
    assert_eq!(
        dial.join().unwrap().unwrap_err(),
        ended(EndReason::Declined)
    );
}

struct Wire {
    loss: Arc<AtomicU64>,
    stop: Arc<AtomicU64>,
}

impl Wire {
    fn between(a: &Node, b: &Node) -> Self {
        a.links("b", Some(20));
        b.links("a", Some(20));
        let left = a.service.lock().unwrap().relay_links();
        let right = b.service.lock().unwrap().relay_links();
        let wire = Self {
            loss: Arc::default(),
            stop: Arc::default(),
        };
        let (loss, stop) = (wire.loss.clone(), wire.stop.clone());
        thread::spawn(move || {
            let mut count = 0_u64;
            while stop.load(Ordering::Relaxed) == 0 {
                let every = loss.load(Ordering::Relaxed);
                let mut keep = || {
                    count += 1;
                    every == 0 || !count.is_multiple_of(every)
                };
                for (_, bytes) in left.poll() {
                    if keep() {
                        right.receive("a", &bytes);
                    }
                }
                for (_, bytes) in right.poll() {
                    if keep() {
                        left.receive("b", &bytes);
                    }
                }
                thread::sleep(Duration::from_millis(1));
            }
        });
        wire
    }
}

impl Drop for Wire {
    fn drop(&mut self) {
        self.stop.store(1, Ordering::Relaxed);
    }
}

#[test]
fn cross_node_streams_survive_loss_and_report_changes() {
    let (a, b) = (Node::new("a"), Node::new("b"));
    let (mut caller, mut host) = (a.app(both()), b.app(both()));
    let mut hidden = endpoint("hidden", &host.key);
    hidden.shared = false;
    a.policy(Vec::new(), &["b"]);
    b.policy(vec![endpoint("svc", &host.key), hidden], &["a"]);
    let plain = PathRequirements::default();
    assert_eq!(
        caller.refusal(open("svc", Some("b"), plain)),
        EndReason::NoPath
    );
    assert_eq!(a.service.lock().unwrap().outbox().len(), 0);
    let wire = Wire::between(&a, &b);
    let mut listener = host.listen("svc");
    let _hidden = host.listen("hidden");

    let fail = |caller: &mut App, name: &str, requires| {
        caller.dial(
            name,
            Some("b"),
            ConnectOptions {
                host: None,
                requires,
            },
        )()
        .unwrap_err()
    };
    assert_eq!(
        fail(&mut caller, "hidden", plain),
        ended(EndReason::Unavailable)
    );
    assert_eq!(
        fail(&mut caller, "absent", plain),
        ended(EndReason::Unavailable)
    );
    let strict = PathRequirements {
        max_rtt_ms: Some(100),
        end_on_degrade: true,
        ..plain
    };
    let wide = PathRequirements {
        max_rtt_ms: Some(10),
        ..plain
    };
    assert_eq!(
        caller.refusal(open("svc", Some("b"), wide)),
        EndReason::Unsuitable
    );
    let local = PathRequirements {
        widest: PathScope::Remote,
        ..plain
    };
    assert_eq!(
        caller.refusal(open("svc", Some("b"), local)),
        EndReason::Unsuitable
    );

    wire.loss.store(5, Ordering::Relaxed);
    let relaxed = ConnectOptions {
        host: None,
        requires: PathRequirements {
            max_rtt_ms: Some(100),
            ..plain
        },
    };
    let (mut left, right) = join(
        caller.dial("svc", Some("b"), relaxed),
        &mut host,
        &mut listener,
    );
    let path = left.info().path.clone();
    assert_eq!(
        (path.scope, path.rtt_ms, path.bottleneck),
        (PathScope::Relayed, Some(20), Some(1))
    );
    assert_eq!(path.relays, ["a", "b"]);
    assert_eq!(path.legs[1].kind, LegKind::Mesh);
    assert_eq!(path.fast_path, FastPath::Absent);
    let (mut firm_left, _firm_right) = join(
        caller.dial(
            "svc",
            Some("b"),
            ConnectOptions {
                host: None,
                requires: strict,
            },
        ),
        &mut host,
        &mut listener,
    );
    let (tx, mut rx) = right.split();
    let sender = left.sender().clone();
    let feed = thread::spawn(move || {
        for index in 0..60_u8 {
            sender.send(&vec![index; 6000]).unwrap();
        }
    });
    let pump = thread::spawn(move || {
        for index in 0..60_u8 {
            assert!(rx.recv().unwrap().unwrap() == vec![index; 6000]);
            tx.send(&[index]).unwrap();
        }
        (tx, rx)
    });
    for index in 0..60_u8 {
        assert_eq!(left.receiver().recv().unwrap().unwrap(), [index]);
    }
    feed.join().unwrap();
    let (_tx, mut rx) = pump.join().unwrap();
    wire.loss.store(0, Ordering::Relaxed);

    // Degradation is reported, or ends the stream when asked to.
    a.links("b", Some(400));
    let Ok(Some(RelayEvent::Path { path, suitable })) = left.receiver().event() else {
        panic!()
    };
    assert_eq!((path.rtt_ms, suitable), (Some(400), false));
    assert_eq!(
        firm_left.receiver().recv(),
        Err(ended(EndReason::Unsuitable))
    );

    a.service
        .lock()
        .unwrap()
        .set_route_probe(Arc::new(|_| RouteObservation {
            route: Some(ObservedRoute {
                next_hop: "b".into(),
                interface: 2,
                hops: 1,
            }),
            fast_path: FastPath::Direct,
        }));
    let started = Instant::now();
    loop {
        a.links("b", Some(400));
        match left.receiver().poll(Duration::from_millis(200)).unwrap() {
            Polled::Event(RelayEvent::Path { path, .. }) => {
                assert_eq!(path.fast_path, FastPath::Direct);
                assert_eq!(path.legs[1].route.as_ref().unwrap().interface, 2);
                break;
            }
            _ => assert!(started.elapsed() < WAIT),
        }
    }
    left.sender().send(b"bye").unwrap();
    left.sender().close().unwrap();
    assert_eq!(rx.recv().unwrap().unwrap(), b"bye");
    assert_eq!(rx.recv().unwrap(), None);

    let (_l, mut r) = join(
        caller.dial("svc", Some("b"), ConnectOptions::default()),
        &mut host,
        &mut listener,
    );
    a.revoke(&caller);
    assert_eq!(r.receiver().recv(), Err(ended(EndReason::Revoked)));
    let mut second = a.app(both());
    let (_l, mut r) = join(
        second.dial("svc", Some("b"), ConnectOptions::default()),
        &mut host,
        &mut listener,
    );
    b.links("a", None);
    assert_eq!(r.receiver().recv(), Err(ended(EndReason::PathLost)));
}

#[test]
fn forged_and_unapproved_link_traffic_is_refused() {
    let node = Node::new("b");
    let mut host = node.app(both());
    node.policy(vec![endpoint("svc", &host.key)], &["a"]);
    node.links("a", Some(5));
    let _listener = host.listen("svc");
    let hub = node.service.lock().unwrap().relay_links();
    let caller = "c".repeat(96);
    let call = |to: &str| {
        RelayFrame::Call(Box::new(LinkCall {
            service_id: "svc".into(),
            caller: caller.clone(),
            leg: PathLeg::application(None, None, &caller, to),
        }))
        .encode()
    };
    let answer = |peer: &str, id: u8, bytes: Vec<u8>| {
        hub.receive(peer, &Packet::Segment([id; 16], 0, bytes).encode());
        hub.poll()
            .into_iter()
            .map(|(_, b)| Packet::decode(&b).unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        answer("z", 1, call("z")),
        [Packet::Reset([1; 16], EndReason::Unavailable)]
    );
    assert_eq!(
        answer("a", 2, call("b")),
        [Packet::Reset([2; 16], EndReason::Violation)]
    );
    let mut extra = call("a");
    extra.extend(RelayFrame::Data(vec![1]).encode());
    assert_eq!(
        answer("a", 3, extra),
        [Packet::Reset([3; 16], EndReason::Violation)]
    );
    assert!(matches!(
        answer("a", 4, call("a"))[..],
        [Packet::Ack(_, 1, 0)]
    ));
    hub.receive(
        "a",
        &Packet::Segment([4; 16], 1, RelayFrame::Data(vec![1]).encode()).encode(),
    );
    assert_eq!(hub.poll().len(), 1);
}

#[test]
fn link_streams_reorder_and_recover() {
    let start = 0;
    let (mut a, mut b) = (
        LinkStream::new([1; 16], Some(10), start),
        LinkStream::new([1; 16], Some(10), start),
    );
    let body: Vec<u8> = (0..200_000_u32).map(|i| (i * 7 % 253) as u8).collect();
    a.push(&body);
    let (mut out, mut now, mut count) = (Vec::new(), 0, 0_u32);
    while !a.flushed() {
        let mut batch = Vec::new();
        while let Some(packet) = a.segment(now) {
            count += 1;
            if count % 4 != 0 {
                batch.push(packet.clone());
                if count % 6 == 0 {
                    batch.push(packet);
                }
            }
        }
        for packet in batch.into_iter().rev() {
            out.extend(b.receive(packet, now));
        }
        if let Some(ack) = b.control(now)
            && now % 150 != 0
        {
            a.receive(ack, now);
        }
        now += 50;
        assert!(now < 60_000);
    }
    assert_eq!(out, body);
    assert!(!a.dead(now) && a.dead(now + link::DEAD_MS + 1));
}

#[test]
fn scheduling_rotates_and_reports_are_consistent() {
    let mut turns = Rotation::default();
    for lane in [1, 2, 3, 1] {
        turns.want(lane);
    }
    let order: Vec<_> = (0..5).filter_map(|_| turns.next_lane()).collect();
    assert_eq!(order, [1, 2, 3, 1, 2]);
    turns.remove(3);
    assert_eq!(
        (turns.next_lane(), turns.next_lane(), turns.len()),
        (Some(1), Some(2), 2)
    );

    let quic = net_access::channel::Carrier::Quic { peer: "x".into() };
    let first = PathLeg::application(Some(&quic), Some(30), "c", "a");
    let route = ObservedRoute {
        next_hop: "m".into(),
        interface: 1,
        hops: 3,
    };
    let far = PathReport::build(
        vec![first.clone(), PathLeg::mesh("a", "b", None, Some(route))],
        FastPath::Absent,
        false,
    );
    assert_eq!((far.usable, far.unknown_hops), (false, true));
    assert_eq!(far.relays, ["a", "m", "b"]);
    assert_eq!(
        PathRequirements::default().check(&far),
        Err(EndReason::NoPath)
    );
    far.validate().unwrap();

    let mut near = PathReport::build(
        vec![first, PathLeg::application(None, None, "a", "h")],
        FastPath::Direct,
        true,
    );
    assert_eq!(
        (near.scope, near.fast_path, near.rtt_ms),
        (PathScope::Remote, FastPath::NotApplicable, Some(30))
    );
    let none = PathRequirements {
        max_relays: Some(0),
        ..PathRequirements::default()
    };
    assert_eq!(none.check(&near), Err(EndReason::Unsuitable));
    near.rtt_ms = Some(1);
    assert!(near.validate().is_err());
    let blind = PathReport::build(
        vec![PathLeg::application(Some(&quic), None, "c", "a")],
        FastPath::Absent,
        true,
    );
    let quick = PathRequirements {
        max_rtt_ms: Some(1000),
        ..PathRequirements::default()
    };
    assert_eq!(quick.check(&blind), Err(EndReason::Unsuitable));
}
