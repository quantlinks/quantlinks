// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Error types for split-DNS resolution, `DoQ` upstreams, cache, and resolv.conf.

use core::fmt;

/// Error returned by `net-resolver`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolverError {
    /// Invalid configuration or name.
    InvalidConfig(&'static str),
    /// Malformed encoding or record.
    InvalidEncoding(&'static str),
    /// Resolver traffic is forbidden on E0 air.
    E0AirForbidden,
    /// No explicit upstream is configured.
    NoUpstream,
    /// Record not found.
    NotFound,
    /// Name or a parent label suffix is blocked by the configured blocklist.
    Blocked,
    /// Backend query failed.
    Backend(&'static str),
    /// Host resolv.conf ownership/restore error.
    ResolvConf(&'static str),
}

impl fmt::Display for ResolverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(reason) => write!(f, "invalid resolver config: {reason}"),
            Self::InvalidEncoding(reason) => write!(f, "invalid resolver encoding: {reason}"),
            Self::E0AirForbidden => f.write_str("resolver traffic is forbidden on E0 air"),
            Self::NoUpstream => f.write_str("no explicit DoQ upstream configured"),
            Self::NotFound => f.write_str("resolver record not found"),
            Self::Blocked => f.write_str("resolver record blocked by local blocklist"),
            Self::Backend(reason) => write!(f, "resolver backend error: {reason}"),
            Self::ResolvConf(reason) => write!(f, "resolv.conf management error: {reason}"),
        }
    }
}

impl core::error::Error for ResolverError {}
