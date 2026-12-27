// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Optional Linux compio `io_uring` completion worker for disk-to-socket bulk
//! transfers.

use core::cell::RefCell;
use core::net::SocketAddr;
use std::path::Path;

use compio::BufResult;
use compio::fs::File;
use compio::io::AsyncReadAt;
use compio::net::UdpSocket;
use compio::runtime::Runtime;

use crate::driver::MAX_UDP_PAYLOAD_BYTES;
use crate::error::IoError;

thread_local! {
    /// Per-thread compio runtime reused across bulk worker invocations.
    static COMPIO_RUNTIME: RefCell<Option<Runtime>> = const { RefCell::new(None) };
}

/// Runs a closure on the thread-local compio runtime, creating it lazily once.
fn with_runtime<T>(operation: impl FnOnce(&Runtime) -> Result<T, IoError>) -> Result<T, IoError> {
    COMPIO_RUNTIME.with(|cell| {
        let mut runtime_slot = cell.borrow_mut();
        if runtime_slot.is_none() {
            *runtime_slot = Some(Runtime::new().map_err(IoError::Io)?);
        }
        let Some(runtime) = runtime_slot.as_ref() else {
            return Err(IoError::Io(std::io::Error::other(
                "compio runtime unavailable",
            )));
        };
        operation(runtime)
    })
}

/// Configuration for the compio disk-to-socket bulk worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompioBulkConfig {
    /// Maximum payload bytes per datagram.
    pub chunk_size: usize,
}

impl Default for CompioBulkConfig {
    fn default() -> Self {
        Self { chunk_size: 1_200 }
    }
}

impl CompioBulkConfig {
    /// Validates bulk transfer sizing.
    ///
    /// # Errors
    ///
    /// Returns [`IoError::InvalidConfig`] for zero or oversized chunks.
    pub const fn validate(&self) -> Result<(), IoError> {
        if self.chunk_size == 0 || self.chunk_size > MAX_UDP_PAYLOAD_BYTES {
            return Err(IoError::InvalidConfig(
                "compio chunk size must be between 1 and 65535 bytes",
            ));
        }
        Ok(())
    }
}

/// Reads a file from disk with compio `io_uring` and sends its bytes as UDP
/// datagrams to `destination` from an ephemeral local socket.
///
/// Returns the number of payload bytes sent.
///
/// # Errors
///
/// Returns configuration errors, compio runtime initialization failures, or
/// file/socket I/O errors.
pub fn run_disk_to_socket_worker(
    path: &Path,
    destination: SocketAddr,
    config: CompioBulkConfig,
) -> Result<u64, IoError> {
    config.validate()?;
    with_runtime(|runtime| {
        runtime.block_on(async move {
            let file = File::open(path).await.map_err(IoError::Io)?;
            let metadata = file.metadata().await.map_err(IoError::Io)?;
            let total = metadata.len();
            let socket = UdpSocket::bind("0.0.0.0:0").await.map_err(IoError::Io)?;
            let mut offset = 0_u64;
            let mut buffer = Vec::with_capacity(config.chunk_size);
            while offset < total {
                let BufResult(read_result, read_buffer) = file.read_at(buffer, offset).await;
                buffer = read_buffer;
                let read = read_result.map_err(IoError::Io)?;
                if read == 0 {
                    break;
                }
                buffer.truncate(read);
                let BufResult(send_result, sent_buffer) = socket.send_to(buffer, destination).await;
                buffer = sent_buffer;
                let sent = send_result.map_err(IoError::Io)?;
                offset = offset.saturating_add(u64::try_from(sent).unwrap_or(0));
            }
            Ok(offset)
        })
    })
}
