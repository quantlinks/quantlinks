// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Error types for transport I/O, configuration, and runtime workers.

use core::fmt;
use std::io;

/// Error returned by `net-transport-io`.
#[derive(Debug)]
pub enum IoError {
    /// Operating-system I/O failure.
    Io(io::Error),
    /// Invalid socket, shard, pacing, or buffer configuration.
    InvalidConfig(&'static str),
    /// The requested capability is unavailable on this platform or kernel.
    Unsupported(&'static str),
    /// A worker or shard index is out of range.
    WorkerUnavailable(usize),
    /// The control plane or worker channel is closed.
    ChannelClosed,
}

impl fmt::Display for IoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "io error: {error}"),
            Self::InvalidConfig(reason) => write!(f, "invalid io configuration: {reason}"),
            Self::Unsupported(reason) => write!(f, "unsupported transport capability: {reason}"),
            Self::WorkerUnavailable(index) => write!(f, "worker {index} is unavailable"),
            Self::ChannelClosed => f.write_str("worker channel is closed"),
        }
    }
}

impl core::error::Error for IoError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::InvalidConfig(_)
            | Self::Unsupported(_)
            | Self::WorkerUnavailable(_)
            | Self::ChannelClosed => None,
        }
    }
}

impl From<io::Error> for IoError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
