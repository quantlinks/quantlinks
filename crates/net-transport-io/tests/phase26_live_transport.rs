// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 26 live transport tests: real `noq-proto` QUIC handshake, ALPN
//! plane enforcement, stream/datagram I/O, and bounded UDP reactor batching.
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::field_reassign_with_default,
    clippy::missing_docs_in_private_items,
    clippy::shadow_reuse,
    clippy::shadow_unrelated,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests use deterministic loopback QUIC fixtures and bounded timeouts"
)]

use core::net::{Ipv4Addr, SocketAddr};
use core::time::Duration;

use net_transport_io::{
    DatagramHandler, IoError, LiveEndpoint, OutboundDatagram, OwnedOutboundDatagram,
    PlatformDriver, SocketConfig, UdpDriver, UdpReactor, build_client_config, build_server_config,
    root_store_from_certificates,
};
use net_transport_proto::{Plane, TransportTuning};
use noq::rustls::pki_types::PrivatePkcs8KeyDer;

fn loopback(port: u16) -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, port))
}

fn test_tuning() -> TransportTuning {
    TransportTuning::default()
}

fn endpoint_pair(
    server_plane: Plane,
    client_plane: Plane,
) -> Result<(LiveEndpoint, LiveEndpoint), IoError> {
    let cert = rcgen::generate_simple_self_signed(vec![String::from("quantlinks.test")])
        .map_err(|error| IoError::Io(std::io::Error::other(error.to_string())))?;
    let cert_der = cert.cert.der().clone();
    let key = PrivatePkcs8KeyDer::from(cert.signing_key.serialize_der());
    let tuning = test_tuning();
    let server_config =
        build_server_config(vec![cert_der.clone()], key.into(), &[server_plane], &tuning)?;
    let roots = root_store_from_certificates(&[cert_der])?;
    let client_config = build_client_config(roots, &[client_plane], &tuning)?;
    let server = LiveEndpoint::server(loopback(0), server_config, &[server_plane])?;
    let client = LiveEndpoint::client(loopback(0), client_config, &[client_plane])?;
    Ok((client, server))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_noq_handshake_stream_and_datagram_over_loopback() {
    let (client, server) = endpoint_pair(Plane::Control, Plane::Control).unwrap();
    assert_eq!(client.allowed_planes(), &[Plane::Control]);
    let server_addr = server.local_addr().unwrap();
    assert_ne!(server_addr.port(), 0);
    let (connected, accepted) = tokio::time::timeout(Duration::from_secs(5), async {
        tokio::join!(
            client.connect(server_addr, "quantlinks.test"),
            server.accept()
        )
    })
    .await
    .unwrap();
    let connected = connected.unwrap();
    let accepted = accepted.unwrap();
    assert_eq!(connected.plane(), Plane::Control);
    assert_eq!(accepted.plane(), Plane::Control);
    assert_eq!(accepted.remote_address(), client.local_addr().unwrap());

    let mut client_stream = tokio::time::timeout(Duration::from_secs(5), connected.open_bi())
        .await
        .unwrap()
        .unwrap();
    client_stream.write_all(b"phase26-control").await.unwrap();
    client_stream.finish().unwrap();
    let mut server_stream = tokio::time::timeout(Duration::from_secs(5), accepted.accept_bi())
        .await
        .unwrap()
        .unwrap();
    let request = tokio::time::timeout(Duration::from_secs(5), server_stream.read_to_end(4_096))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(request, b"phase26-control");
    server_stream.write_all(b"ok").await.unwrap();
    server_stream.finish().unwrap();
    let response = tokio::time::timeout(Duration::from_secs(5), client_stream.read_to_end(4_096))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(response, b"ok");

    assert!(connected.max_datagram_size().is_some());
    connected.send_datagram(b"vpn-datagram").await.unwrap();
    let datagram = tokio::time::timeout(Duration::from_secs(5), accepted.read_datagram())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(datagram, b"vpn-datagram");
    connected.close(0, b"done").unwrap();
    client.close(0, b"shutdown").unwrap();
    server.close(0, b"shutdown").unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_noq_rejects_mismatched_alpn_planes() {
    let (client, server) = endpoint_pair(Plane::Chat, Plane::Control).unwrap();
    let server_addr = server.local_addr().unwrap();
    let result = tokio::time::timeout(Duration::from_secs(5), async {
        let accept_task = tokio::spawn({
            let server = server.clone();
            async move { server.accept().await }
        });
        let connect_result = client.connect(server_addr, "quantlinks.test").await;
        let accept_result = accept_task.await.unwrap();
        (connect_result, accept_result)
    })
    .await
    .unwrap();
    assert!(result.0.is_err() || result.1.is_err());
}

#[test]
fn live_config_helpers_validate_inputs() {
    let tuning = TransportTuning::default();
    assert!(root_store_from_certificates(&[]).is_err());
    assert!(build_client_config(noq::rustls::RootCertStore::empty(), &[], &tuning).is_err());
}

struct EchoHandler {
    outbound: Vec<OwnedOutboundDatagram>,
}

impl DatagramHandler for EchoHandler {
    fn drain_outbound(&mut self, out: &mut Vec<OwnedOutboundDatagram>) {
        out.append(&mut self.outbound);
    }

    fn handle_datagram(&mut self, source: SocketAddr, payload: &[u8]) -> Result<(), IoError> {
        self.outbound
            .push(OwnedOutboundDatagram::new(source, payload.to_vec()));
        Ok(())
    }
}

#[test]
fn udp_reactor_batches_loopback_datagrams_and_tracks_stats() {
    let receiver_config = SocketConfig::default()
        .with_nonblocking(true)
        .with_offload(false);
    let receiver = PlatformDriver::bind(loopback(0), &receiver_config).unwrap();
    let receiver_addr = receiver.local_addr().unwrap();
    let sender_config = SocketConfig::default()
        .with_offload(false)
        .with_read_timeout_ms(Some(2_000));
    let mut sender = PlatformDriver::bind(loopback(0), &sender_config).unwrap();
    let mut reactor = UdpReactor::new(receiver, 8).unwrap();
    assert!(
        UdpReactor::new(
            PlatformDriver::bind(loopback(0), &receiver_config).unwrap(),
            0
        )
        .is_err()
    );

    let sent = sender
        .send_batch(&[
            OutboundDatagram::new(receiver_addr, b"ping-one"),
            OutboundDatagram::new(receiver_addr, b"ping-two"),
        ])
        .unwrap();
    assert_eq!(sent, 2);

    let mut handler = EchoHandler {
        outbound: Vec::new(),
    };
    let mut poll_attempts = 0_usize;
    while reactor.stats().datagrams_received < 2 || reactor.stats().datagrams_sent < 2 {
        poll_attempts = poll_attempts.saturating_add(1);
        assert!(
            poll_attempts <= 2_000,
            "reactor did not receive/echo both loopback datagrams within bounded attempts"
        );
        let tick = reactor.poll_once(&mut handler).unwrap();
        if tick.idle {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    let mut payloads: Vec<Vec<u8>> = Vec::new();
    let mut recv_attempts = 0_usize;
    while payloads.len() < 2 {
        recv_attempts = recv_attempts.saturating_add(1);
        assert!(
            recv_attempts <= 8,
            "sender did not receive both echoed loopback datagrams within bounded attempts"
        );
        let echoed = sender.recv_batch(2).unwrap();
        payloads.extend(echoed.into_iter().map(|d| d.payload));
    }
    payloads.sort();
    assert_eq!(payloads, vec![b"ping-one".to_vec(), b"ping-two".to_vec()]);
    let stats = reactor.stats();
    assert_eq!(stats.datagrams_received, 2);
    assert_eq!(stats.datagrams_sent, 2);
    assert_eq!(
        stats.bytes_received,
        u64::try_from(b"ping-oneping-two".len()).unwrap()
    );
    assert_eq!(stats.bytes_sent, stats.bytes_received);
    assert_eq!(reactor.driver().local_addr().unwrap(), receiver_addr);
}
