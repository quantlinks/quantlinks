// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Helper used by `scripts/netns-smoke.sh` to send/receive through a netns.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::print_stdout,
    clippy::similar_names,
    clippy::unwrap_used,
    reason = "netns helper CLI reports probe counts and exits nonzero on mismatch"
)]

use core::net::SocketAddr;
use core::time::Duration;

use net_transport_io::{OutboundDatagram, PlatformDriver, SocketBuffers, SocketConfig, UdpDriver};

fn main() -> Result<(), Box<dyn core::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map_or("", String::as_str);
    let addr: SocketAddr = args
        .get(2)
        .ok_or("missing bind/destination address")?
        .parse()?;
    let config = SocketConfig::default()
        .with_buffers(SocketBuffers::constrained())
        .with_read_timeout_ms(Some(5_000))
        .with_offload(true);
    let count = 16_usize;
    match mode {
        "server" => {
            let mut receiver = PlatformDriver::bind(addr, &config)?;
            let mut received = 0_usize;
            let mut errors = 0_usize;
            while received < count && errors < 32 {
                match receiver.recv_batch(count - received) {
                    Ok(batch) => received += batch.len(),
                    Err(_) => errors += 1,
                }
            }
            println!("netns_probe: received={received}/{count}");
            if received == 0 {
                return Err("received no datagrams".into());
            }
        }
        "client" => {
            let sender = PlatformDriver::bind("0.0.0.0:0".parse()?, &config)?;
            let payload = [0x5a_u8; 1_000];
            let mut sent = 0_usize;
            for _ in 0..count {
                let datagram = [OutboundDatagram::new(addr, &payload)];
                sent += sender.send_batch(&datagram)?;
                std::thread::sleep(Duration::from_millis(1));
            }
            println!("netns_probe: sent={sent}/{count}");
            if sent != count {
                return Err("failed to send all probe datagrams".into());
            }
        }
        _ => return Err("usage: netns_probe <server|client> <addr>".into()),
    }
    Ok(())
}
