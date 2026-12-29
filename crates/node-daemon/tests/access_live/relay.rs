// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Application streams through headless `netd` relays.

use std::io::Read;
use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use net_access::channel::{Carrier, ChannelControl};
use net_access::command::OwnerCommand;
use net_access::relay::{ApplicationEndpoint, RelayPolicy, RelayRequest};
use net_access::{Channel, Handshake, Request, Response};
use net_access_client::*;

use super::delivery::{configure, free_port, linked, report};
use super::revocation::revoke;
use super::*;

const WAIT: Duration = Duration::from_secs(20);
const SECRET: &[u8] = b"the rendezvous is at the north pier";

fn rules() -> Vec<CapabilityRule> {
    vec![
        rule(IntegrationCapability::ServiceRead, ResourceKind::Service),
        rule(
            IntegrationCapability::ServiceRegister,
            ResourceKind::Service,
        ),
    ]
}

fn ended(reason: EndReason) -> AccessError {
    AccessError::Relay(reason)
}

fn endpoint(name: &str, host: &App, kind: ServiceType) -> ApplicationEndpoint {
    ApplicationEndpoint {
        service_id: name.into(),
        host: host.key.public_key().identifier(),
        kind,
        limits: None,
        shared: true,
    }
}

fn connect(
    caller: &mut AccessClient,
    host: &mut AccessClient,
    listener: &mut RelayListener,
    node: Option<&str>,
    options: ConnectOptions,
) -> (RelayStream, RelayStream) {
    let name = listener.endpoint().service_id.clone();
    let pending = caller.begin_call(&name, node, options).unwrap();
    let dial = thread::spawn(move || pending.finish());
    let call = listener.next(Some(WAIT)).unwrap().unwrap();
    assert_eq!(call.via.as_deref().is_some(), node.is_some());
    let accepted = host
        .begin_accept(listener, &call)
        .unwrap()
        .finish()
        .unwrap();
    (dial.join().unwrap().unwrap(), accepted)
}

fn exchange(left: &mut RelayStream, right: &mut RelayStream) {
    left.sender().send(SECRET).unwrap();
    assert_eq!(right.receiver().recv().unwrap().unwrap(), SECRET);
    right.sender().send(b"received").unwrap();
    assert_eq!(left.receiver().recv().unwrap().unwrap(), b"received");
}

/// Records what the relay hands to one application.
struct Tap<T>(T, Arc<Mutex<Vec<u8>>>);

impl<T: Read> Read for Tap<T> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let count = self.0.read(buffer)?;
        self.1.lock().unwrap().extend_from_slice(&buffer[..count]);
        Ok(count)
    }
}

struct Shared(net_access::channel::ChannelCloser);

impl ChannelControl for Shared {
    fn set_timeout(&self, _: Option<Duration>) {}
    fn shutdown(&self) {
        self.0.close();
    }
    fn carrier(&self) -> Carrier {
        Carrier::Local
    }
}

#[test]
fn headless_relay_carries_opaque_isolated_streams() {
    let mut node = Node::start();
    let (host_app, caller_app) = (node.app(rules()), node.app(rules()));
    let mut host = node.client(&host_app);
    assert_eq!(host.host_endpoint("chat").unwrap_err(), AccessError::Denied);
    let policy = RelayPolicy {
        endpoints: vec![
            endpoint("chat", &host_app, ServiceType::Generic),
            endpoint("side", &host_app, ServiceType::Control),
        ],
        ..RelayPolicy::default()
    };
    node.command(OwnerCommand::SetRelay {
        policy: policy.clone(),
    });
    drop(host);
    // Approval is durable.
    node.kill();
    node.boot();
    assert_eq!(node.settings().relay, policy);

    let mut host = node.client(&host_app);
    let mut caller = node.remote_client(node.remote(), &caller_app);
    assert_eq!(
        caller
            .connect_endpoint("chat", None, ConnectOptions::default())
            .unwrap_err(),
        ended(EndReason::Unavailable)
    );
    let mut listener = host.host_endpoint("chat").unwrap();
    assert!(caller.endpoints().unwrap().iter().any(|e| e.hosted));

    let options = ConnectOptions {
        host: Some(host_app.key.public_key().identifier()),
        requires: PathRequirements {
            max_rtt_ms: Some(5_000),
            widest: PathScope::Remote,
            ..PathRequirements::default()
        },
    };
    let (mut left, mut right) = connect(&mut caller, &mut host, &mut listener, None, options);
    let path = left.info().path.clone();
    assert_eq!(path.scope, PathScope::Remote);
    assert_eq!(path.protection, Protection::EndToEnd);
    let kinds: Vec<_> = path
        .legs
        .iter()
        .map(|leg| (leg.kind, leg.transport))
        .collect();
    assert_eq!(
        kinds,
        [
            (LegKind::HeadlessRelay, LegTransport::Quic),
            (LegKind::ApplicationData, LegTransport::Ipc)
        ]
    );
    assert!(path.rtt_ms.is_some());
    assert_eq!(path.bottleneck, Some(0));
    exchange(&mut left, &mut right);

    let strict = ConnectOptions {
        host: None,
        requires: PathRequirements {
            widest: PathScope::Local,
            ..PathRequirements::default()
        },
    };
    assert_eq!(
        caller.connect_endpoint("chat", None, strict).unwrap_err(),
        ended(EndReason::Unsuitable)
    );
    assert!(report(&node).queued.is_empty());

    // What crosses the relay does not contain the message.
    let handshake =
        Handshake::new(host_app.grant.id().unwrap(), &host_app.key.public_key()).unwrap();
    let mut raw = net_access::local::LocalControlClient::connect(
        &node.control(),
        &host_app.grant,
        &host_app.key,
        &handshake,
    )
    .unwrap();
    let pending = caller
        .begin_call("chat", None, ConnectOptions::default())
        .unwrap();
    let dial = thread::spawn(move || pending.finish());
    let call = listener.next(Some(WAIT)).unwrap().unwrap().call;
    let request = RelayRequest::Accept {
        service_id: "chat".into(),
        call: call.clone(),
    };
    let (Response::ServiceTicket { ticket, .. }, Some(channel)) =
        raw.call(&Request::Relay { request }).unwrap()
    else {
        panic!("no channel");
    };
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (reader, writer, closer) = channel.split();
    let tapped = Channel::new(Tap(reader, seen.clone()), writer, Shared(closer));
    let mut observed =
        RelayStream::accept(tapped, &ticket, &host_app.key, &call, |_| true).unwrap();
    let mut watched = dial.join().unwrap().unwrap();
    exchange(&mut watched, &mut observed);
    let bytes = seen.lock().unwrap().clone();
    assert!(bytes.windows(32).any(|w| w == call.as_bytes()));
    assert!(!bytes.windows(10).any(|w| w == &SECRET[..10]));
    drop((watched, observed));

    // One stalled receiver delays neither control nor another service.
    let writer = left.sender().clone();
    let stalled = thread::spawn(move || {
        for _ in 0..200 {
            if let Err(error) = writer.send(&[1; 8000]) {
                return error;
            }
        }
        panic!("the stalled stream never pushed back");
    });
    pause(300);
    assert!(!stalled.is_finished());
    assert_eq!(caller.endpoints().unwrap().len(), 2);
    let mut side = host.host_endpoint("side").unwrap();
    let (mut other_left, mut other_right) = connect(
        &mut caller,
        &mut host,
        &mut side,
        None,
        ConnectOptions::default(),
    );
    exchange(&mut other_left, &mut other_right);

    // Disconnect ends the other side.
    drop(other_right);
    assert_eq!(
        other_left.receiver().recv(),
        Err(ended(EndReason::Disconnected))
    );
    assert!(other_left.sender().send(b"late").is_err());

    // Revocation stops future frames on every stream of that grant.
    let (mut third, mut third_right) = connect(
        &mut caller,
        &mut host,
        &mut side,
        None,
        ConnectOptions::default(),
    );
    exchange(&mut third, &mut third_right);
    third.sender().send(b"delivered").unwrap();
    let kept = third_right.receiver().recv().unwrap().unwrap();
    revoke(&node, &caller_app);
    assert_eq!(third.receiver().recv(), Err(AccessError::Revoked));
    assert_eq!(stalled.join().unwrap(), AccessError::Revoked);
    assert_eq!(
        third_right.receiver().recv(),
        Err(ended(EndReason::Revoked))
    );
    assert!(third_right.sender().send(b"late").is_err());
    assert_eq!(kept, b"delivered");
    loop {
        match right.receiver().recv() {
            Ok(Some(_)) => {}
            other => {
                assert_eq!(other, Err(ended(EndReason::Revoked)));
                break;
            }
        }
    }
}

/// UDP forwarder that delays and drops datagrams.
struct Link {
    port: u16,
    delay: Arc<AtomicU64>,
    loss: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
}

impl Link {
    fn between(left: u16, right: u16) -> Self {
        let socket = Arc::new(UdpSocket::bind("127.0.0.1:0").unwrap());
        socket
            .set_read_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        let link = Self {
            port: socket.local_addr().unwrap().port(),
            delay: Arc::default(),
            loss: Arc::default(),
            stop: Arc::default(),
        };
        let (delay, loss, stop) = (link.delay.clone(), link.loss.clone(), link.stop.clone());
        let (queue, held) = std::sync::mpsc::channel::<(Instant, u16, Vec<u8>)>();
        let out = socket.clone();
        thread::spawn(move || {
            for (due, to, bytes) in held {
                thread::sleep(due.saturating_duration_since(Instant::now()));
                drop(out.send_to(&bytes, ("127.0.0.1", to)));
            }
        });
        thread::spawn(move || {
            let (mut buffer, mut count) = (vec![0; 65_536], 0_u64);
            while !stop.load(Ordering::Relaxed) {
                let Ok((length, from)) = socket.recv_from(&mut buffer) else {
                    continue;
                };
                count += 1;
                let every = loss.load(Ordering::Relaxed);
                if every > 0 && count.is_multiple_of(every) {
                    continue;
                }
                let to = if from.port() == left { right } else { left };
                let due = Instant::now() + Duration::from_millis(delay.load(Ordering::Relaxed));
                drop(queue.send((due, to, buffer[..length].to_vec())));
            }
        });
        link
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[test]
fn streams_and_media_cross_between_nodes() {
    let (mut alpha, mut beta) = (Node::start(), Node::start());
    let alpha_id = report(&alpha).endpoint.unwrap();
    let beta_id = report(&beta).endpoint.unwrap();
    let caller_app = alpha.app(rules());
    let host_app = beta.app(rules());
    alpha.command(OwnerCommand::SetRelay {
        policy: RelayPolicy {
            endpoints: Vec::new(),
            peers: [beta_id.clone()].into(),
        },
    });
    beta.command(OwnerCommand::SetRelay {
        policy: RelayPolicy {
            endpoints: vec![
                endpoint("chat", &host_app, ServiceType::Generic),
                endpoint("voice", &host_app, ServiceType::LiveMedia),
            ],
            peers: [alpha_id.clone()].into(),
        },
    });
    let mut caller = alpha.client(&caller_app);
    let missing = caller.probe_path("chat", Some(&beta_id)).unwrap();
    assert!(!missing.usable && missing.unknown_hops);
    assert_eq!(
        caller
            .connect_endpoint("chat", Some(&beta_id), ConnectOptions::default())
            .unwrap_err(),
        ended(EndReason::NoPath)
    );
    assert!(report(&alpha).queued.is_empty());
    drop(caller);

    let (l, r) = (free_port(), free_port());
    let link = Link::between(l, r);
    configure(&mut alpha, l, link.port, &beta_id);
    configure(&mut beta, r, link.port, &alpha_id);
    linked(&alpha);
    linked(&beta);
    let mut caller = alpha.client(&caller_app);
    let mut host = beta.client(&host_app);
    let mut listener = host.host_endpoint("chat").unwrap();
    wait_for("measured path", || {
        caller.probe_path("chat", Some(&beta_id)).unwrap().legs[1].rtt_ms
    });

    let options = ConnectOptions {
        host: Some(host_app.key.public_key().identifier()),
        requires: PathRequirements {
            max_rtt_ms: Some(150),
            ..PathRequirements::default()
        },
    };
    let (mut left, mut right) = connect(
        &mut caller,
        &mut host,
        &mut listener,
        Some(&beta_id),
        options.clone(),
    );
    let path = left.info().path.clone();
    assert_eq!(path.scope, PathScope::Relayed);
    assert_eq!(path.relays, [alpha_id.clone(), beta_id.clone()]);
    assert_eq!(path.legs[1].transport, LegTransport::MeshLink);
    assert_eq!(
        (&path.legs[1].from, &path.legs[1].to),
        (&alpha_id, &beta_id)
    );
    assert_eq!(report(&alpha).links[0].peer, path.legs[1].to);
    assert_eq!(path.legs[2].to, host_app.key.public_key().identifier());
    assert_eq!(path.fast_path, FastPath::Absent);

    link.loss.store(11, Ordering::Relaxed);
    exchange(&mut left, &mut right);
    let body = content(200_000, 3);
    let sender = left.sender().clone();
    let copy = body.clone();
    let feed = thread::spawn(move || copy.chunks(10_000).for_each(|c| sender.send(c).unwrap()));
    let mut got = Vec::new();
    while got.len() < body.len() {
        got.extend(right.receiver().recv().unwrap().unwrap());
    }
    feed.join().unwrap();
    assert!(got == body);
    link.loss.store(0, Ordering::Relaxed);

    // A slower path is reported and refused for new strict streams.
    link.delay.store(200, Ordering::Relaxed);
    loop {
        let Some(RelayEvent::Path { path, suitable }) = left.receiver().event().unwrap() else {
            panic!("expected a path change");
        };
        if !suitable {
            assert!(path.rtt_ms.unwrap() > 150);
            assert_eq!(path.bottleneck, Some(1));
            break;
        }
    }
    assert_eq!(
        caller
            .connect_endpoint("chat", Some(&beta_id), options)
            .unwrap_err(),
        ended(EndReason::Unsuitable)
    );
    link.delay.store(0, Ordering::Relaxed);

    let mut voice = host.host_endpoint("voice").unwrap();
    let (a, b) = connect(
        &mut caller,
        &mut host,
        &mut voice,
        Some(&beta_id),
        ConnectOptions::default(),
    );
    let mut talk = LiveMedia::start(a, MediaClass::PushToTalk, 20).unwrap();
    let mut hear = LiveMedia::start(b, MediaClass::PushToTalk, 20).unwrap();
    for index in 0..20_u8 {
        assert!(
            talk.sender
                .send(u32::from(index) * 20, &[index; 300])
                .unwrap()
        );
    }
    let mut heard = Vec::new();
    wait_for("media", || {
        heard.extend(hear.receiver.poll(Duration::from_millis(20)).unwrap());
        (heard.len() >= 10).then_some(())
    });
    talk.sender.close().unwrap();
    while !hear.receiver.finished() {
        heard.extend(hear.receiver.poll(WAIT).unwrap());
    }
    assert_eq!(heard.len(), 20);
    for (index, packet) in heard.iter().enumerate() {
        assert_eq!(packet.payload, [index as u8; 300]);
    }

    // Losing the other node ends the stream.
    beta.kill();
    assert_eq!(left.receiver().recv(), Err(ended(EndReason::PathLost)));
}
