// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! The remote listener of a real `netd`, driven by a separate client process.

use std::fs;
use std::io::Write as _;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::path::Path;

use net_access::command::{OwnerCommand, SignedCommand};
use net_access::remote::{ALPN_CONTROL, RemoteDialer, tls_server_name};
use net_access::{PairingInvitation, PairingRequest, Request, Response, ServiceStreamMode};
use net_access_client::{AccessClientState, Endpoint, RemotePairingSession};

use super::revocation::revoke;
use super::*;

const PEER: &str = "QL_ACCESS_PEER_DIR";
/// Host side of a link into another network namespace.
const HOST: &str = "QL_ACCESS_NETNS_HOST";
/// Program and leading arguments that run a command inside that namespace.
const ENTER: &str = "QL_ACCESS_NETNS_ENTER";

fn rules() -> Vec<CapabilityRule> {
    let mut rules = object_rules();
    rules.push(rule(
        IntegrationCapability::ServiceRead,
        ResourceKind::Service,
    ));
    rules.push(rule(
        IntegrationCapability::ServiceRegister,
        ResourceKind::Service,
    ));
    rules
}

fn listening(node: &Node) -> Option<SocketAddr> {
    match node.admin(AdminRequest::RemoteStatus) {
        AdminResponse::RemoteStatus { enabled, listen } => {
            assert_eq!(enabled, listen.is_some());
            listen.map(|text| text.parse().unwrap())
        }
        other => panic!("{other:?}"),
    }
}

fn enable(node: &Node, address: SocketAddr) -> Result<AdminResponse, AccessError> {
    let command = SignedCommand::create(
        &node.owner,
        &node.service,
        node.settings().sequence + 1,
        unix_now() + 600,
        OwnerCommand::SetRemote {
            listen: Some(address.to_string()),
        },
    )
    .unwrap();
    node.try_admin(AdminRequest::SubmitCommand { command })
}

fn endpoint(address: SocketAddr, certificate: &[u8]) -> Endpoint {
    Endpoint::Remote {
        address,
        server_name: tls_server_name().into(),
        certificate_der: certificate.to_vec(),
    }
}

fn free(ip: IpAddr) -> SocketAddr {
    UdpSocket::bind((ip, 0)).unwrap().local_addr().unwrap()
}

fn read_request(id: &net_access::ObjectId) -> Request {
    Request::RequestRead {
        object_id: id.clone(),
        mailbox: "mail".into(),
        offset: 0,
        length: 0,
    }
}

#[test]
fn listener_follows_the_latest_owner_command_across_restarts() {
    let mut node = Node::start();
    let app = node.app(rules());
    assert_eq!(listening(&node), None);
    node.kill();
    node.boot();
    assert_eq!(listening(&node), None);

    let taken = UdpSocket::bind("127.0.0.1:0").unwrap();
    assert!(enable(&node, taken.local_addr().unwrap()).is_err());
    drop(taken);
    node.kill();
    node.boot();
    assert_eq!(listening(&node), None);

    let address = free([127, 0, 0, 1].into());
    enable(&node, address).unwrap();
    let device = EncryptionKeyPair::generate().unwrap();
    let bytes = content(1_500_000, 4);
    let object = seal(&device, ContentMode::PersonalEndpoint, "mail", &bytes);
    let mut client = node.remote_client(address, &app);
    client.upload(&object, None, |_| true).unwrap();
    let Response::Ticket { ticket } = client.request(read_request(&object.id)).unwrap() else {
        panic!("no ticket");
    };

    node.kill();
    wait_for("the old session to end", || {
        client.list_objects("mail").err()
    });
    node.boot();
    assert_eq!(listening(&node), Some(address));
    let mut client = node.remote_client(address, &app);
    assert!(client.download_ticket(&ticket).is_err());
    assert_eq!(
        client
            .download(&object.id, "mail", Some(&device))
            .unwrap()
            .plaintext,
        bytes
    );

    // Silent and malformed peers leave established and new sessions usable.
    let dialer = RemoteDialer::new(address, tls_server_name(), &node.certificate).unwrap();
    let mut stalled: Vec<_> = (0..6)
        .map(|_| dialer.open_with(ALPN_CONTROL).unwrap())
        .collect();
    stalled[0].write_all(&[0, 1, 0, 0, b'{']).unwrap();
    let mut bad = dialer.open_with(ALPN_CONTROL).unwrap();
    bad.write_all(&u32::MAX.to_be_bytes()).unwrap();
    bad.set_timeout(Some(Duration::from_secs(8)));
    assert!(net_access::read_frame::<Response, _>(&mut bad).is_err());
    node.remote_client(address, &app)
        .list_objects("mail")
        .unwrap();
    client.list_objects("mail").unwrap();
    drop(stalled);

    node.command(OwnerCommand::SetRemote { listen: None });
    assert!(client.list_objects("mail").is_err());
    node.kill();
    node.boot();
    assert_eq!(listening(&node), None);
}

/// Publishes a message for the other process.
fn tell(dir: &Path, name: &str, bytes: &[u8]) {
    let part = dir.join(format!("{name}.part"));
    fs::write(&part, bytes).unwrap();
    fs::rename(part, dir.join(name)).unwrap();
}

fn hear(dir: &Path, name: &str) -> Vec<u8> {
    wait_for(name, || fs::read(dir.join(name)).ok())
}

fn hear_from(child: &mut Child, dir: &Path, name: &str) {
    wait_for(name, || {
        if dir.join(name).exists() {
            return Some(());
        }
        if let Some(status) = child.try_wait().unwrap() {
            assert!(
                dir.join(name).exists(),
                "peer exited {status}: {}",
                fs::read_to_string(dir.join("peer.log")).unwrap()
            );
        }
        None
    });
}

/// Client half of the test below. It runs only when that test starts it.
#[test]
fn peer_process() {
    let Ok(dir) = std::env::var(PEER) else {
        return;
    };
    let dir = PathBuf::from(dir);
    let invitation: PairingInvitation = serde_json::from_slice(&hear(&dir, "invitation")).unwrap();
    let address: SocketAddr = invitation
        .endpoint
        .strip_prefix("quic://")
        .unwrap()
        .parse()
        .unwrap();
    let certificate = invitation.certificate_der.clone().unwrap();
    if let Ok(host) = std::env::var(HOST) {
        let host: IpAddr = host.parse().unwrap();
        assert!(
            UdpSocket::bind((host, 0)).is_err(),
            "the peer shares the node's network"
        );
    }

    let key = KeyPair::generate().unwrap();
    let state = AccessClientState::open(dir.join("state")).unwrap();
    let mut pairing = RemotePairingSession::begin(
        address,
        tls_server_name(),
        &invitation,
        PairingRequest::new("peer", key.public_key()).unwrap(),
        &key,
        unix_now(),
        &state,
    )
    .unwrap();
    tell(&dir, "requested", b"");
    let grant = wait_for("approval", || pairing.poll(unix_now()).unwrap());
    drop(pairing);
    let target = endpoint(address, &certificate);
    let dial = |state: &AccessClientState| target.connect(&grant, key.duplicate().unwrap(), state);

    let mut client = dial(&state).unwrap();
    client
        .request(Request::RegisterService {
            service_id: "echo".into(),
            mode: ServiceStreamMode::Echo,
        })
        .unwrap();
    let device = EncryptionKeyPair::generate().unwrap();
    let bytes = content(1_000_000, 9);
    let object = seal(&device, ContentMode::PersonalEndpoint, "mail", &bytes);
    client.upload(&object, None, |_| true).unwrap();
    assert_eq!(
        client
            .download(&object.id, "mail", Some(&device))
            .unwrap()
            .plaintext,
        bytes
    );
    drop(client);
    tell(&dir, "stored", b"");

    hear(&dir, "restarted");
    let mut client = dial(&state).unwrap();
    client
        .request(Request::RegisterService {
            service_id: "echo".into(),
            mode: ServiceStreamMode::Echo,
        })
        .unwrap();
    let mut stream = client.open_service("echo").unwrap();
    stream.send(b"across".to_vec()).unwrap();
    assert_eq!(stream.recv().unwrap().unwrap(), b"across");
    assert_eq!(client.list_objects("mail").unwrap().len(), 1);
    tell(&dir, "ready", b"");

    assert_eq!(stream.recv(), Err(AccessError::Revoked));
    assert_eq!(dial(&state).err(), Some(AccessError::Revoked));
    let fresh = AccessClientState::open(dir.join("fresh")).unwrap();
    fresh.enroll(&grant).unwrap();
    assert_eq!(dial(&fresh).err(), Some(AccessError::Revoked));
    tell(&dir, "done", b"");
}

struct Peer(Child);

impl Drop for Peer {
    fn drop(&mut self) {
        drop(self.0.kill());
        drop(self.0.wait());
    }
}

/// Runs over loopback, or across namespaces from `linux-integration.sh`.
#[test]
fn a_separate_client_process_pairs_transfers_and_is_revoked() {
    let mut node = Node::start();
    let host = std::env::var(HOST).ok();
    let address = free(host.as_deref().unwrap_or("127.0.0.1").parse().unwrap());
    enable(&node, address).unwrap();
    let invitation = PairingInvitation::issue_remote(
        &node.owner,
        node.service.clone(),
        node.certificate.clone(),
        format!("quic://{address}"),
        unix_now(),
        600,
    )
    .unwrap();
    node.admin(AdminRequest::RegisterInvitation {
        invitation: invitation.clone(),
    });
    let dir = node.dir.join("peer");
    fs::create_dir(&dir).unwrap();
    tell(
        &dir,
        "invitation",
        &serde_json::to_vec(&invitation).unwrap(),
    );

    let mut words: Vec<std::ffi::OsString> = std::env::var(ENTER)
        .unwrap_or_default()
        .split_whitespace()
        .map(Into::into)
        .collect();
    if !words.is_empty() {
        // `sudo` clears the environment.
        words.push("env".into());
        words.push(format!("{PEER}={}", dir.display()).into());
        words.push(format!("{HOST}={}", host.unwrap()).into());
    }
    words.push(std::env::current_exe().unwrap().into());
    let log = fs::File::create(dir.join("peer.log")).unwrap();
    let mut peer = Peer(
        Command::new(&words[0])
            .args(&words[1..])
            .args(["--exact", "transport::peer_process", "--nocapture"])
            .env(PEER, &dir)
            .stdin(Stdio::null())
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .spawn()
            .unwrap(),
    );

    hear_from(&mut peer.0, &dir, "requested");
    let AdminResponse::Pending { pending } = node.admin(AdminRequest::ListPending) else {
        panic!("no pending list");
    };
    let pending = pending.into_iter().next().unwrap();
    let now = unix_now();
    let approval = pending
        .ceremony
        .approve_bound(
            &node.owner,
            node.service.clone(),
            pending.id,
            rules(),
            now - 5,
            now + 600,
        )
        .unwrap();
    node.admin(AdminRequest::SubmitApproval {
        id: pending.id,
        approval: approval.clone(),
    });
    hear_from(&mut peer.0, &dir, "stored");
    node.kill();
    node.boot();
    tell(&dir, "restarted", b"");
    hear_from(&mut peer.0, &dir, "ready");
    revoke(
        &node,
        &App {
            key: KeyPair::generate().unwrap(),
            grant: approval.grant,
        },
    );
    hear_from(&mut peer.0, &dir, "done");
    assert!(peer.0.wait().unwrap().success());
}

#[test]
fn local_clients_stream_and_survive_restart() {
    let mut node = Node::start();
    let app = node.app(rules());
    for _ in 0..2 {
        let mut client = node.client(&app);
        client
            .request(Request::RegisterService {
                service_id: "echo".into(),
                mode: ServiceStreamMode::Echo,
            })
            .unwrap();
        let mut streams: Vec<_> = (0..3)
            .map(|_| client.open_service("echo").unwrap())
            .collect();
        for (index, stream) in streams.iter_mut().enumerate() {
            let payload = content(30_000, index as u8);
            stream.send(payload.clone()).unwrap();
            assert_eq!(stream.recv().unwrap().unwrap(), payload);
        }
        node.kill();
        assert!(!matches!(streams[0].recv(), Ok(Some(_))));
        node.boot();
    }
}

#[test]
fn installing_an_owner_key_starts_access_without_a_restart() {
    let mut node = Node::start();
    node.kill();
    drop(fs::remove_file(node.dir.join("netd-session.json")));
    fs::remove_dir_all(node.dir.join("access")).unwrap();
    node.child = Some(
        Command::new(env!("CARGO_BIN_EXE_netd"))
            .arg("--state-dir")
            .arg(&node.dir)
            .args(["--no-host-network", "--role", "desktop"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    wait_for("netd", || {
        node.dir.join("netd-session.json").exists().then_some(())
    });
    assert!(node.try_admin(AdminRequest::Info).is_err());
    assert!(!node.dir.join("access").exists());

    node_daemon::initialize_owner_public(&node.dir, &node.owner.public_key()).unwrap();
    let AdminResponse::Info { owner, service, .. } =
        wait_for("access", || node.try_admin(AdminRequest::Info).ok())
    else {
        panic!("no access info");
    };
    assert_eq!(owner, node.owner.public_key());
    // A client that hangs up before it is accepted must not end a listener.
    #[cfg(unix)]
    for socket in [
        node.dir.join("netd-desktop.sock"),
        node.dir.join("netd-access-admin.sock"),
        node.dir.join("netd-access-pairing.sock"),
        node.control(),
    ] {
        for _ in 0..20 {
            drop(std::os::unix::net::UnixStream::connect(&socket).unwrap());
        }
    }
    node.service = service;
    let app = node.app(vec![rule(
        IntegrationCapability::NetworkObserve,
        ResourceKind::Node,
    )]);
    assert_eq!(
        node.client(&app)
            .list_resources(ResourceKind::Node)
            .unwrap()
            .len(),
        1
    );
}
