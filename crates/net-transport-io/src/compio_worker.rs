//! Optional Linux compio `io_uring` completion worker for disk-to-socket bulk
//! transfers.

use core::net::SocketAddr;
use std::path::Path;

use compio::BufResult;
use compio::fs::File;
use compio::io::AsyncReadAt;
use compio::net::UdpSocket;
use compio::runtime::Runtime;

use crate::driver::MAX_UDP_PAYLOAD_BYTES;
use crate::error::IoError;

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
    let runtime = Runtime::new().map_err(IoError::Io)?;
    runtime.block_on(async move {
        let file = File::open(path).await.map_err(IoError::Io)?;
        let metadata = file.metadata().await.map_err(IoError::Io)?;
        let total = metadata.len();
        let socket = UdpSocket::bind("0.0.0.0:0").await.map_err(IoError::Io)?;
        let mut offset = 0_u64;
        while offset < total {
            let buffer = Vec::with_capacity(config.chunk_size);
            let BufResult(read_result, mut read_buffer) = file.read_at(buffer, offset).await;
            let read = read_result.map_err(IoError::Io)?;
            if read == 0 {
                break;
            }
            read_buffer.truncate(read);
            let BufResult(send_result, _used) = socket.send_to(read_buffer, destination).await;
            let sent = send_result.map_err(IoError::Io)?;
            offset = offset.saturating_add(u64::try_from(sent).unwrap_or(0));
        }
        Ok(offset)
    })
}
