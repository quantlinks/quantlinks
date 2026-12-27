// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Error types for air-interface drivers and framing codecs.

use core::fmt;

/// Error returned by `net-air-iface`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IfaceError {
    /// Invalid configuration or parameters.
    InvalidConfig(&'static str),
    /// Malformed encoding or frame.
    InvalidEncoding(&'static str),
    /// Frame exceeds driver/framer MTU.
    FrameTooLarge,
    /// CRC/FCS verification failed.
    CrcMismatch,
    /// Escaping rule violation.
    Escaping(&'static str),
    /// Driver is detached.
    DriverDetached,
    /// Driver failed.
    DriverFailed(&'static str),
    /// Hot-plug operation failed.
    Hotplug(&'static str),
    /// Unsupported operation or command.
    Unsupported(&'static str),
}

impl fmt::Display for IfaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(reason) => write!(f, "invalid air interface config: {reason}"),
            Self::InvalidEncoding(reason) => write!(f, "invalid air interface encoding: {reason}"),
            Self::FrameTooLarge => f.write_str("air interface frame exceeds MTU"),
            Self::CrcMismatch => f.write_str("air interface CRC/FCS mismatch"),
            Self::Escaping(reason) => write!(f, "air interface escaping error: {reason}"),
            Self::DriverDetached => f.write_str("air interface driver detached"),
            Self::DriverFailed(reason) => write!(f, "air interface driver failed: {reason}"),
            Self::Hotplug(reason) => write!(f, "air interface hotplug error: {reason}"),
            Self::Unsupported(reason) => write!(f, "air interface unsupported: {reason}"),
        }
    }
}

impl core::error::Error for IfaceError {}
