// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Cross-platform loopback, sharding, pacing, buffer, worker, and runtime tests.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::shadow_reuse,
    clippy::shadow_same,
    clippy::similar_names,
    clippy::shadow_unrelated,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration test fixtures assert deterministic loopback and pure policy behavior"
)]

use core::net::{Ipv4Addr, SocketAddr};
use core::time::Duration;
use std::net::UdpSocket;
use std::sync::mpsc;
use std::thread;

use net_transport_io::{
    BufferPool, BulkFlowSet, BulkWorkerKind, ConstrainedPathInputs, ControlCommand, ControlEvent,
    ControlPlane, EcnCodepoint, IoError, OffloadCapabilities, OffloadPlan, OffloadRequest,
    OutboundDatagram, PacingConfig, PlatformDriver, ShardConfig, ShardId, SocketBuffers,
    SocketConfig, TokenBucketPacer, TransportPolicy, UdpDriver, WorkerPool,
    parse_kernel_major_minor, plan_striped_chunks, rmem_max_guidance, select_bulk_worker,
    supports_io_uring, supports_udp_gso,
};
use net_transport_proto::{CongestionAlgorithm, TransportTuning};

fn loopback(port: u16) -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, port))
}

fn test_config() -> SocketConfig {
    SocketConfig::default()
        .with_buffers(SocketBuffers::constrained())
        .with_read_timeout_ms(Some(5_000))
        .with_offload(true)
}

fn bind_receiver() -> PlatformDriver {
    PlatformDriver::bind(loopback(0), &test_config()).unwrap()
}

fn recv_at_least(
    driver: &mut PlatformDriver,
    expected: usize,
) -> Vec<net_transport_io::ReceivedDatagram> {
    let mut received = Vec::new();
    let mut guard = 0;
    while received.len() < expected && guard < expected * 4 + 8 {
        guard += 1;
        let mut batch = driver.recv_batch(expected - received.len()).unwrap();
        received.append(&mut batch);
    }
    assert!(received.len() >= expected);
    received
}

#[test]
fn loopback_driver_sends_and_receives_batches() {
    let mut receiver = bind_receiver();
    let receiver_addr = receiver.local_addr().unwrap();
    let sender = PlatformDriver::bind(loopback(0), &test_config()).unwrap();
    let sender_addr = sender.local_addr().unwrap();

    let payloads: Vec<Vec<u8>> = vec![
        b"alpha".to_vec(),
        vec![0x11; 1200],
        vec![0x22; 1200],
        vec![0x33; 500],
    ];
    let outbound: Vec<OutboundDatagram<'_>> = payloads
        .iter()
        .map(|payload| OutboundDatagram::new(receiver_addr, payload))
        .collect();
    let sent = sender.send_batch(&outbound).unwrap();
    assert_eq!(sent, payloads.len());

    let received = recv_at_least(&mut receiver, payloads.len());
    assert_eq!(received.len(), payloads.len());
    for datagram in &received {
        assert_eq!(datagram.source, sender_addr);
    }
    let mut actual: Vec<Vec<u8>> = received.into_iter().map(|d| d.payload).collect();
    let mut expected = payloads;
    actual.sort();
    expected.sort();
    assert_eq!(actual, expected);

    // The offload plan must only enable capabilities reported by the socket.
    let caps = sender.offload_capabilities();
    let plan = sender.offload_plan();
    assert!(!plan.gso || caps.gso);
    assert!(!plan.gro || caps.gro);
    assert!(!plan.sendmmsg || caps.sendmmsg);
    assert!(!plan.recvmmsg || caps.recvmmsg);

    // IPv6 loopback is exercised when the host has IPv6 enabled.
    if let Ok(mut v6_receiver) = PlatformDriver::bind("[::1]:0".parse().unwrap(), &test_config()) {
        let v6_addr = v6_receiver.local_addr().unwrap();
        let v6_sender = PlatformDriver::bind("[::1]:0".parse().unwrap(), &test_config()).unwrap();
        let payload = b"ipv6-loopback";
        let sent = v6_sender
            .send_batch(&[OutboundDatagram::new(v6_addr, payload)])
            .unwrap();
        assert_eq!(sent, 1);
        let received = recv_at_least(&mut v6_receiver, 1);
        assert_eq!(received[0].payload, payload);
        assert_eq!(received[0].source, v6_sender.local_addr().unwrap());
    }
}

#[test]
fn offload_feature_detection_falls_back_gracefully() {
    let none = OffloadCapabilities::none();
    let plan = OffloadPlan::resolve(OffloadRequest::all(), none);
    assert!(plan.fell_back);
    assert!(!plan.gso && !plan.gro && !plan.sendmmsg && !plan.recvmmsg);
    assert!(!plan.io_uring && !plan.iocp);

    let partial = OffloadCapabilities {
        gso: true,
        sendmmsg: true,
        recvmmsg: true,
        ..OffloadCapabilities::none()
    };
    let partial_plan = OffloadPlan::resolve(OffloadRequest::all(), partial);
    assert!(partial_plan.gso);
    assert!(!partial_plan.gro);
    assert!(partial_plan.sendmmsg && partial_plan.recvmmsg);

    let conservative = OffloadPlan::resolve(OffloadRequest::conservative(), partial);
    assert!(!conservative.gso && !conservative.sendmmsg && !conservative.fell_back);

    assert_eq!(parse_kernel_major_minor("6.8.0-45-generic"), Some((6, 8)));
    assert_eq!(parse_kernel_major_minor("5.6"), Some((5, 6)));
    assert_eq!(parse_kernel_major_minor("garbage"), None);
    assert!(supports_udp_gso(4, 18));
    assert!(!supports_udp_gso(4, 17));
    assert!(supports_io_uring(5, 6));
    assert!(!supports_io_uring(5, 5));

    let driver = bind_receiver();
    let caps = driver.offload_capabilities();
    let plan = driver.offload_plan();
    assert_eq!(plan.gso, caps.gso);
    assert_eq!(plan.gro, caps.gro);
    assert_eq!(plan.sendmmsg, caps.sendmmsg);
    assert_eq!(plan.recvmmsg, caps.recvmmsg);
    assert_eq!(plan.io_uring, caps.io_uring);
    assert_eq!(plan.iocp, caps.iocp);
    // Conservative binding must not claim offload features it did not request.
    let conservative =
        PlatformDriver::bind(loopback(0), &test_config().with_offload(false)).unwrap();
    let conservative_plan = conservative.offload_plan();
    assert!(!conservative_plan.gso && !conservative_plan.gro);
    assert!(!conservative_plan.sendmmsg && !conservative_plan.recvmmsg);
}

#[test]
fn sharding_uses_independent_sockets_and_workers() {
    let connections = 3;
    let chunk_size = 4;
    let mut receivers: Vec<PlatformDriver> = (0..connections).map(|_| bind_receiver()).collect();
    let destinations: Vec<SocketAddr> = receivers
        .iter()
        .map(|driver| driver.local_addr().unwrap())
        .collect();
    let config = ShardConfig {
        connections,
        chunk_size,
        socket: test_config(),
    };
    let mut flows = BulkFlowSet::bind(config.clone(), loopback(0), destinations).unwrap();
    let local_addrs = flows.local_addrs();
    assert_eq!(local_addrs.len(), connections);
    for (index, local) in local_addrs.iter().enumerate() {
        assert_eq!(local.ip(), Ipv4Addr::LOCALHOST);
        for (other_index, other) in local_addrs.iter().enumerate() {
            if index != other_index {
                assert_ne!(local.port(), other.port());
            }
        }
    }
    let slots = flows.worker_slots();
    assert_eq!(slots.len(), connections);
    for (index, slot) in slots.iter().enumerate() {
        assert_eq!(slot.shard, ShardId::new(u32::try_from(index).unwrap()));
        assert_eq!(slot.worker_index, index);
    }
    for shard_index in 0..connections {
        let shard = ShardId::new(u32::try_from(shard_index).unwrap());
        assert!(flows.shard_capabilities(shard).is_some());
        assert!(flows.shard_plan(shard).is_some());
    }

    // 10 chunks across 3 shards: shard 0 gets chunks 0,3,6,9.
    let payload: Vec<u8> = (0..40_u8).collect();
    let plans = plan_striped_chunks(payload.len(), &config).unwrap();
    assert_eq!(plans.len(), 10);
    for (index, plan) in plans.iter().enumerate() {
        assert_eq!(plan.chunk_index, index);
        assert_eq!(plan.offset, index * chunk_size);
        assert_eq!(
            plan.shard,
            ShardId::new(u32::try_from(index % connections).unwrap())
        );
    }

    let report = flows.send_payload(&payload).unwrap();
    assert_eq!(report.chunks_sent, 10);
    assert_eq!(report.bytes_sent, payload.len());
    assert_eq!(report.shards.len(), connections);
    let expected_per_shard = [4_usize, 3, 3];
    let mut total = 0;
    for (index, shard_report) in report.shards.iter().enumerate() {
        assert_eq!(
            shard_report.shard,
            ShardId::new(u32::try_from(index).unwrap())
        );
        assert_eq!(shard_report.local_addr, local_addrs[index]);
        assert_eq!(shard_report.chunks_sent, expected_per_shard[index]);
        total += shard_report.chunks_sent;
    }
    assert_eq!(total, 10);

    for (index, receiver) in receivers.iter_mut().enumerate() {
        let received = recv_at_least(receiver, expected_per_shard[index]);
        assert_eq!(received.len(), expected_per_shard[index]);
        for datagram in &received {
            assert_eq!(datagram.source, local_addrs[index]);
            assert_eq!(datagram.payload.len(), chunk_size);
        }
        let actual: Vec<Vec<u8>> = received.into_iter().map(|d| d.payload).collect();
        let expected: Vec<Vec<u8>> = plans
            .iter()
            .filter(|plan| plan.shard == ShardId::new(u32::try_from(index).unwrap()))
            .map(|plan| payload[plan.offset..plan.offset + plan.length].to_vec())
            .collect();
        assert_eq!(actual, expected);
    }
}

#[test]
fn socket_config_pacing_and_constrained_path_policy() {
    let standard = SocketBuffers::standard();
    let high = SocketBuffers::high_bdp();
    let constrained = SocketBuffers::constrained();
    assert!(standard.recv_bytes >= 8 * 1024 * 1024);
    assert!(high.recv_bytes >= 16 * 1024 * 1024);
    assert!(constrained.recv_bytes <= standard.recv_bytes);
    assert!(standard.validate().is_ok());
    assert!(
        SocketBuffers {
            recv_bytes: 0,
            send_bytes: 1
        }
        .validate()
        .is_err()
    );
    assert!(rmem_max_guidance().contains("16777216"));

    let mut tuning = TransportTuning::default();
    tuning.congestion = CongestionAlgorithm::Cubic;
    tuning.ecn_enabled = false;
    tuning.high_bdp = true;
    let mut policy = TransportPolicy::new(tuning).unwrap();
    assert_eq!(policy.congestion(), CongestionAlgorithm::Cubic);
    assert!(!policy.ecn_enabled());
    assert_eq!(policy.socket_buffers, SocketBuffers::high_bdp());

    let normal_inputs = ConstrainedPathInputs::default();
    let normal_decision = policy.apply_constrained_path(&normal_inputs);
    assert!(!normal_decision.constrained);
    assert_eq!(normal_decision.window_bytes, 16_777_216);
    assert_eq!(policy.socket_buffers, SocketBuffers::high_bdp());

    let constrained_inputs = ConstrainedPathInputs {
        queue_delay_ms: 80,
        loss_ppm: 20_000,
        ecn_ce_ppm: 200_000,
        bandwidth_bps: 2_000_000,
        ..ConstrainedPathInputs::default()
    };
    let decision = policy.apply_constrained_path(&constrained_inputs);
    assert!(decision.constrained);
    assert_eq!(decision.window_bytes, 65_536);
    assert_eq!(decision.pacing_rate_bps, 2_000_000);
    assert!(decision.reasons.len() >= 4);
    assert!(policy.tuning.constrained);
    assert!(!policy.tuning.high_bdp);
    assert_eq!(policy.socket_buffers, SocketBuffers::constrained());
    assert!(policy.validate().is_ok());

    let bad = TransportTuning {
        max_idle_timeout_ms: Some(u64::MAX),
        ..TransportTuning::default()
    };
    assert!(matches!(
        TransportPolicy::new(bad),
        Err(IoError::InvalidConfig(_))
    ));

    let mut pacer = TokenBucketPacer::new(PacingConfig {
        enabled: true,
        rate_bps: 8 * 1_000_000,
        burst_bytes: 2_000,
    })
    .unwrap();
    assert!(pacer.is_enabled());
    assert!(pacer.try_acquire(1_500, 0));
    assert!(!pacer.try_acquire(1_000, 0));
    assert!(pacer.delay_until_available_ms(1_000, 0) > 0);
    assert!(pacer.try_acquire(1_000, 1_000));
    pacer.set_rate_bps(16 * 1_000_000);
    assert_eq!(pacer.rate_bps(), 16 * 1_000_000);

    assert_eq!(
        select_bulk_worker(OffloadCapabilities::none()),
        BulkWorkerKind::SyncFallback
    );
    assert_eq!(EcnCodepoint::from_tos_bits(3), EcnCodepoint::Ce);
    assert_eq!(EcnCodepoint::Ect1.to_tos_bits(), 1);
}

#[test]
fn buffer_pool_reuses_and_worker_pool_isolates() {
    let pool = BufferPool::new(128, 2).unwrap();
    assert_eq!(pool.buffer_size(), 128);
    {
        let mut first = pool.acquire();
        first.as_mut_slice()[0] = 0xaa;
        assert_eq!(first.as_slice()[0], 0xaa);
        let second = pool.acquire();
        assert_eq!(second.len(), 128);
        assert!(!second.is_empty());
    }
    assert_eq!(pool.stats().checked_out, 0);
    assert_eq!(pool.stats().pooled, 2);
    let reused = pool.acquire();
    assert_eq!(reused.as_slice()[0], 0);
    assert_eq!(pool.stats().reused, 1);
    drop(reused);
    assert!(BufferPool::new(0, 1).is_err());

    let workers = WorkerPool::new(3, 256, 2).unwrap();
    assert_eq!(workers.worker_count(), 3);
    let (tx, rx) = mpsc::channel();
    for index in 0..3 {
        let tx = tx.clone();
        workers
            .spawn_on(index, move |context| {
                let mut buffer = context.buffers.acquire();
                let marker = u8::try_from(index).unwrap();
                buffer.as_mut_slice()[0] = marker;
                tx.send((
                    context.worker_index,
                    thread::current().id(),
                    buffer.len(),
                    buffer.as_slice()[0],
                ))
                .unwrap();
            })
            .unwrap();
    }
    drop(tx);
    let results: Vec<_> = rx.into_iter().take(3).collect();
    assert_eq!(results.len(), 3);
    let mut indices: Vec<usize> = results.iter().map(|item| item.0).collect();
    indices.sort_unstable();
    assert_eq!(indices, vec![0, 1, 2]);
    let mut threads: Vec<String> = results.iter().map(|item| format!("{:?}", item.1)).collect();
    threads.sort_unstable();
    threads.dedup();
    assert_eq!(threads.len(), 3);
    assert!(results.iter().all(|item| item.2 == 256));
    for item in &results {
        assert_eq!(item.3, u8::try_from(item.0).unwrap());
    }
    assert!(matches!(
        workers.spawn_on(99, |_| {}),
        Err(IoError::WorkerUnavailable(99))
    ));
}

#[test]
fn control_plane_handles_ping_tuning_and_shutdown() {
    let mut plane = ControlPlane::start(4).unwrap();
    assert_eq!(plane.wait_ready().unwrap(), ControlEvent::Ready);
    assert_eq!(
        plane.request(ControlCommand::Ping(7)).unwrap(),
        ControlEvent::Pong(7)
    );
    let mut tuning = TransportTuning::default();
    tuning.constrained = true;
    tuning.ecn_enabled = true;
    assert_eq!(
        plane
            .request(ControlCommand::RefreshTuning(tuning))
            .unwrap(),
        ControlEvent::TuningApplied {
            constrained: true,
            ecn_enabled: true
        }
    );
    let invalid = TransportTuning {
        max_idle_timeout_ms: Some(u64::MAX),
        ..TransportTuning::default()
    };
    assert!(matches!(
        plane
            .request(ControlCommand::RefreshTuning(invalid))
            .unwrap(),
        ControlEvent::TuningRejected { .. }
    ));
    plane.shutdown().unwrap();

    // Standard socket receiver interop check (for compio/worker parity).
    let direct = UdpSocket::bind(loopback(0)).unwrap();
    direct
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let sender = PlatformDriver::bind(
        loopback(0),
        &test_config().with_buffers(SocketBuffers::constrained()),
    )
    .unwrap();
    sender
        .send_batch(&[OutboundDatagram::new(
            direct.local_addr().unwrap(),
            b"interop",
        )])
        .unwrap();
    let mut buf = [0_u8; 32];
    let (length, source) = direct.recv_from(&mut buf).unwrap();
    assert_eq!(&buf[..length], b"interop");
    assert_eq!(source, sender.local_addr().unwrap());
}
