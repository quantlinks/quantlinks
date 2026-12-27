// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 26 live `DoQ` tests: a real TLS 1.3/QUIC `noq` endpoint exchanges
//! RFC 9250 length-prefixed DNS messages over loopback with `LiveDoqClient`.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests run deterministic loopback DoQ fixtures with bounded channels"
)]

use core::net::{Ipv4Addr, SocketAddr};
use core::time::Duration;
use std::sync::mpsc;
use std::thread;

use net_resolver::{DnsRecord, DoqQueryBackend, DoqUpstream, RecordType};
use net_transport_io::{
    DOQ_ALPN, LiveDoqClient, build_server_config_with_alpn, root_store_from_certificates,
};
use net_transport_proto::TransportTuning;
use noq::rustls::pki_types::PrivatePkcs8KeyDer;

fn loopback(port: u16) -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, port))
}

fn dns_a_response(query: &[u8], address: [u8; 4]) -> Vec<u8> {
    let mut question_end = 12_usize;
    loop {
        let length = usize::from(query[question_end]);
        question_end += 1;
        if length == 0 {
            break;
        }
        question_end += length;
    }
    question_end += 4;
    let question = &query[12..question_end];
    let mut response = Vec::new();
    response.extend_from_slice(&query[0..2]);
    response.extend_from_slice(&0x8180_u16.to_be_bytes());
    response.extend_from_slice(&1_u16.to_be_bytes());
    response.extend_from_slice(&1_u16.to_be_bytes());
    response.extend_from_slice(&0_u16.to_be_bytes());
    response.extend_from_slice(&0_u16.to_be_bytes());
    response.extend_from_slice(question);
    response.extend_from_slice(&[0xc0, 0x0c]);
    response.extend_from_slice(&1_u16.to_be_bytes());
    response.extend_from_slice(&1_u16.to_be_bytes());
    response.extend_from_slice(&60_u32.to_be_bytes());
    response.extend_from_slice(&4_u16.to_be_bytes());
    response.extend_from_slice(&address);
    response
}

#[test]
fn live_doq_client_queries_local_noq_server_and_reuses_endpoint() {
    let cert = rcgen::generate_simple_self_signed(vec![String::from("doq.test")]).unwrap();
    let cert_der = cert.cert.der().clone();
    let key = PrivatePkcs8KeyDer::from(cert.signing_key.serialize_der());
    let server_config = build_server_config_with_alpn(
        vec![cert_der.clone()],
        key.into(),
        &[DOQ_ALPN.to_vec()],
        &TransportTuning::default(),
    )
    .unwrap();
    let roots = root_store_from_certificates(&[cert_der]).unwrap();

    let (addr_tx, addr_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let server_thread = thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async move {
            let endpoint = noq::Endpoint::server(server_config, loopback(0)).unwrap();
            addr_tx.send(endpoint.local_addr().unwrap()).unwrap();
            let incoming = endpoint.accept().await.unwrap();
            let connection = incoming.accept().unwrap().await.unwrap();
            for _ in 0..2 {
                let (mut send, mut recv) = connection.accept_bi().await.unwrap();
                let mut length_bytes = [0_u8; 2];
                recv.read_exact(&mut length_bytes).await.unwrap();
                let length = usize::from(u16::from_be_bytes(length_bytes));
                let mut query = vec![0_u8; length];
                recv.read_exact(&mut query).await.unwrap();
                let response = dns_a_response(&query, [192, 0, 2, 77]);
                let response_len = u16::try_from(response.len()).unwrap();
                let mut framed = Vec::new();
                framed.extend_from_slice(&response_len.to_be_bytes());
                framed.extend_from_slice(&response);
                send.write_all(&framed).await.unwrap();
                send.finish().unwrap();
            }
            let _drained =
                tokio::time::timeout(Duration::from_millis(250), connection.closed()).await;
            done_tx.send(()).unwrap();
        });
    });
    let address = addr_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let upstream = DoqUpstream::new("doq.test", address).unwrap();
    let mut client = LiveDoqClient::new(roots).unwrap();
    assert_eq!(client.timeout(), Duration::from_secs(5));
    assert_ne!(client.local_addr().unwrap().port(), 0);
    for name in ["host.doq.test", "second.doq.test"] {
        let result = client.query(&upstream, name, RecordType::A).unwrap();
        assert_eq!(result, Some(DnsRecord::A(Ipv4Addr::new(192, 0, 2, 77))));
    }
    done_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    server_thread.join().unwrap();
    assert!(root_store_from_certificates(&[]).is_err());
    assert!(client.with_timeout(Duration::ZERO).is_err());
}
