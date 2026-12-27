// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Linux compio `io_uring` disk-to-socket worker integration test.
#![cfg(all(target_os = "linux", feature = "compio"))]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::integer_division_remainder_used,
    clippy::similar_names,
    reason = "integration test validates disk-to-socket transfer and skips when io_uring is unavailable"
)]

use core::net::SocketAddr;
use core::time::Duration;
use std::net::UdpSocket;

use net_transport_io::compio_worker::{CompioBulkConfig, run_disk_to_socket_worker};
use net_transport_io::{IoError, PlatformDriver, SocketBuffers, SocketConfig, UdpDriver};

#[test]
fn compio_disk_to_socket_worker_transfers_bulk_file() {
    let config = SocketConfig::default()
        .with_buffers(SocketBuffers::constrained())
        .with_read_timeout_ms(Some(5_000))
        .with_offload(true);
    let Ok(probe) = PlatformDriver::bind(SocketAddr::from(([127, 0, 0, 1], 0)), &config) else {
        return;
    };
    if !probe.offload_capabilities().io_uring {
        return;
    }
    let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
    receiver
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let destination = receiver.local_addr().unwrap();
    let payload: Vec<u8> = (0..5_000_u32)
        .map(|value| u8::try_from(value % 251).unwrap())
        .collect();
    let file_path =
        std::env::temp_dir().join(format!("quantlinks-compio-bulk-{}.bin", std::process::id()));
    std::fs::write(&file_path, &payload).unwrap();

    let result = run_disk_to_socket_worker(
        &file_path,
        destination,
        CompioBulkConfig { chunk_size: 1_200 },
    );
    std::fs::remove_file(&file_path).unwrap();

    let sent = match result {
        Ok(bytes) => bytes,
        Err(IoError::Io(error))
            if matches!(error.raw_os_error(), Some(libc::EPERM | libc::ENOSYS)) =>
        {
            return;
        }
        Err(error) => panic!("compio worker failed: {error}"),
    };
    assert_eq!(sent, u64::try_from(payload.len()).unwrap());

    let mut received = Vec::new();
    let mut buffer = [0_u8; 4096];
    let mut guard = 0;
    while received.len() < payload.len() && guard < 64 {
        guard += 1;
        let (length, source) = receiver.recv_from(&mut buffer).unwrap();
        assert_eq!(source.ip().to_string(), "127.0.0.1");
        received.extend_from_slice(&buffer[..length]);
    }
    assert_eq!(received, payload);
}
