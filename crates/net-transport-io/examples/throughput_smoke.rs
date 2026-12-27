// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Non-gating loopback UDP throughput smoke benchmark.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::disallowed_methods,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::float_arithmetic,
    clippy::missing_docs_in_private_items,
    clippy::print_stdout,
    clippy::similar_names,
    clippy::unwrap_used,
    reason = "non-gating baseline benchmark CLI measures throughput with wall-clock timing"
)]

use core::net::{Ipv4Addr, SocketAddr};
use std::time::Instant;

use net_transport_io::{OutboundDatagram, PlatformDriver, SocketBuffers, SocketConfig, UdpDriver};

fn main() {
    let destination = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
    let config = SocketConfig::default()
        .with_buffers(SocketBuffers::high_bdp())
        .with_read_timeout_ms(Some(5_000))
        .with_offload(true);
    let mut receiver = PlatformDriver::bind(destination, &config).unwrap();
    let receiver_addr = receiver.local_addr().unwrap();
    let sender = PlatformDriver::bind(destination, &config).unwrap();
    let payload = vec![0x5a_u8; 1_200];
    let packets = 20_000_usize;
    let batch_size = 32_usize;
    let start = Instant::now();
    let mut sent = 0;
    let mut received = 0;
    while sent < packets {
        let count = batch_size.min(packets - sent);
        let batch: Vec<OutboundDatagram<'_>> = (0..count)
            .map(|_| OutboundDatagram::new(receiver_addr, &payload))
            .collect();
        let sent_now = sender.send_batch(&batch).unwrap();
        sent += sent_now;
        let mut received_now = 0;
        while received_now < sent_now {
            let received_batch = receiver
                .recv_batch((sent_now - received_now).min(32))
                .unwrap();
            if received_batch.is_empty() {
                break;
            }
            received_now += received_batch.len();
            received += received_batch.len();
        }
        if received_now < sent_now {
            break;
        }
    }
    let elapsed = start.elapsed();
    let seconds = elapsed.as_secs_f64();
    let received_bytes = u32::try_from(received * payload.len()).unwrap();
    let bytes = f64::from(received_bytes);
    let mib_per_sec = bytes / 1_048_576.0 / seconds;
    let received_count = u32::try_from(received).unwrap();
    let packets_per_sec = f64::from(received_count) / seconds;
    println!(
        "throughput_smoke: packets={received}/{packets} elapsed_ms={:.2} throughput_mib_s={mib_per_sec:.2} packets_per_sec={packets_per_sec:.0}",
        seconds * 1000.0
    );
    assert_eq!(received, packets);
}
