// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Cross-node delivery between two `netd` processes over a lossy UDP path.

use std::net::UdpSocket;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use net_access::command::IngressPolicy;
use net_access::command::OwnerCommand;
use net_access::delivery::DeliveryState;
use net_access::protocol::DeliveryReport;

use super::*;

/// Forwards datagrams between two nodes and impairs the path on demand.
struct Path {
    port: u16,
    /// Drop one in this many datagrams; zero drops none.
    loss: Arc<AtomicU64>,
    /// 0 forwards, 1 trickles, 3 stops the thread.
    mode: Arc<AtomicU64>,
    dropped: Arc<AtomicU64>,
}

impl Path {
    fn between(left: u16, right: u16) -> Self {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket
            .set_read_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        let path = Self {
            port: socket.local_addr().unwrap().port(),
            loss: Arc::default(),
            mode: Arc::default(),
            dropped: Arc::default(),
        };
        let (loss, mode, dropped) = (path.loss.clone(), path.mode.clone(), path.dropped.clone());
        std::thread::spawn(move || {
            let mut buffer = vec![0; 65_536];
            let mut count = 0_u64;
            loop {
                let current = mode.load(Ordering::Relaxed);
                if current == 3 {
                    return;
                }
                let Ok((length, from)) = socket.recv_from(&mut buffer) else {
                    continue;
                };
                count += 1;
                let every = loss.load(Ordering::Relaxed);
                if every > 0 && count.is_multiple_of(every) {
                    dropped.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
                if current == 1 && length > 1000 {
                    std::thread::sleep(Duration::from_millis(4));
                }
                let to = if from.port() == left { right } else { left };
                drop(socket.send_to(&buffer[..length], ("127.0.0.1", to)));
            }
        });
        path
    }
}

impl Drop for Path {
    fn drop(&mut self) {
        self.mode.store(3, Ordering::Relaxed);
    }
}

pub(super) fn free_port() -> u16 {
    UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

pub(super) fn report(node: &Node) -> DeliveryReport {
    match node.admin(AdminRequest::DeliveryReport) {
        AdminResponse::DeliveryReport { report } => report,
        other => panic!("{other:?}"),
    }
}

pub(super) fn configure(node: &mut Node, port: u16, via: u16, peer: &str) {
    node.kill();
    let mut document = net_config::ConfigDocument::defaults();
    document.messaging.udp_bind = Some(format!("127.0.0.1:{port}"));
    document.messaging.udp_peers = vec![format!("127.0.0.1:{via}")];
    document.messaging.udp_peer_ids = vec![peer.to_owned()];
    document.messaging.poll_interval_ms = 5;
    std::fs::write(node.dir.join("config.toml"), document.to_toml().unwrap()).unwrap();
    node.boot();
}

pub(super) fn linked(node: &Node) {
    wait_for("mesh link", || {
        report(node)
            .links
            .iter()
            .any(|link| link.reachable)
            .then_some(())
    });
}

pub(super) fn mailbox_rules(mailbox: &str) -> Vec<CapabilityRule> {
    [
        IntegrationCapability::ObjectList,
        IntegrationCapability::ObjectSend,
        IntegrationCapability::ObjectTransfer,
    ]
    .into_iter()
    .map(|capability| CapabilityRule {
        capability,
        resources: vec![ResourceSelector::one(
            ResourceKind::Mailbox,
            net_access::ResourceId::new(mailbox).unwrap(),
        )],
    })
    .collect()
}

#[test]
fn objects_cross_a_lossy_path_through_restarts() {
    let (mut alpha, mut beta) = (Node::start(), Node::start());
    let alpha_id = report(&alpha).endpoint.unwrap();
    let beta_id = report(&beta).endpoint.unwrap();
    let (left, right) = (free_port(), free_port());
    let path = Path::between(left, right);
    configure(&mut alpha, left, path.port, &beta_id);
    configure(&mut beta, right, path.port, &alpha_id);
    linked(&alpha);
    linked(&beta);

    // Delivery travels over mesh-link sessions, so observers see them as routes.
    let observer = alpha.app(vec![
        rule(IntegrationCapability::PathRead, ResourceKind::Path),
        rule(IntegrationCapability::NetworkObserve, ResourceKind::Link),
    ]);
    let mut watching = alpha.client(&observer);
    for (kind, prefix) in [(ResourceKind::Path, "path"), (ResourceKind::Link, "link")] {
        let routes = watching.list_resources(kind).unwrap();
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].id.as_str(), format!("{prefix}:{beta_id}"));
        assert_eq!(routes[0].observed["carrier"], "mesh-link");
    }

    let sender = alpha.app(mailbox_rules("home"));
    let receiver = beta.app(mailbox_rules("home"));
    let device = EncryptionKeyPair::generate().unwrap();
    let bytes = content(3_000_000, 11);
    let object = seal(&device, ContentMode::PersonalEndpoint, "home", &bytes);

    let mut client = alpha.client(&sender);
    client.upload(&object, Some(&beta_id), |_| true).unwrap();
    // Nothing is admitted until the receiving owner hosts the mailbox.
    wait_for("refusal", || {
        let status = client.delivery_status(&beta_id, &object.id).unwrap();
        (status.refusal == Some(net_access::delivery::Refusal::Denied)).then_some(())
    });
    path.mode.store(1, Ordering::Relaxed);
    beta.command(OwnerCommand::SetIngress {
        policy: IngressPolicy {
            mailboxes: ["home".to_owned()].into(),
            ..IngressPolicy::default()
        },
    });
    let underway = |client: &mut AccessClient| {
        wait_for("progress", || {
            let status = client.delivery_status(&beta_id, &object.id).unwrap();
            assert_ne!(status.state, DeliveryState::Delivered);
            (status.sent > 100_000).then_some(())
        });
    };
    underway(&mut client);

    // Interrupt each side in turn so both link roles recover.
    beta.kill();
    beta.boot();
    linked(&beta);
    underway(&mut client);
    alpha.kill();
    drop(client);
    path.loss.store(23, Ordering::Relaxed);
    path.mode.store(0, Ordering::Relaxed);
    alpha.boot();
    let mut client = alpha.client(&sender);
    let deadline = Instant::now() + Duration::from_secs(120);
    while client.delivery_status(&beta_id, &object.id).unwrap().state != DeliveryState::Delivered {
        assert!(
            Instant::now() < deadline,
            "delivery stalled: {:?}",
            report(&alpha)
        );
        pause(100);
    }
    assert!(path.dropped.load(Ordering::Relaxed) > 0);
    assert!(report(&alpha).queued.is_empty());
    linked(&beta);
    let mut inbox = beta.client(&receiver);
    assert_eq!(inbox.list_objects("home").unwrap().len(), 1);
    assert_eq!(
        inbox
            .download(&object.id, "home", Some(&device))
            .unwrap()
            .plaintext,
        bytes
    );

    // The same path works in the other direction and records survive.
    path.loss.store(0, Ordering::Relaxed);
    alpha.command(OwnerCommand::SetIngress {
        policy: IngressPolicy {
            mailboxes: ["home".to_owned()].into(),
            peers: Some([beta_id.clone()].into()),
            ..IngressPolicy::default()
        },
    });
    let reply = seal(&device, ContentMode::PersonalEndpoint, "home", b"thanks");
    inbox.upload(&reply, Some(&alpha_id), |_| true).unwrap();
    wait_for("reply", || {
        (inbox.delivery_status(&alpha_id, &reply.id).unwrap().state == DeliveryState::Delivered)
            .then_some(())
    });
    alpha.kill();
    alpha.boot();
    assert_eq!(report(&alpha).delivered.len(), 1);
}
