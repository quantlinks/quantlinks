// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `DoQ` upstream configuration and deterministic mock query backend.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::net::SocketAddr;

use crate::error::ResolverError;
use crate::zone::{DnsRecord, RecordType, canonical_name};

/// Explicitly configured `DoQ` upstream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoqUpstream {
    /// TLS server name (SNI).
    server_name: String,
    /// Resolver socket address (UDP/QUIC).
    address: SocketAddr,
}

impl DoqUpstream {
    /// Creates a validated `DoQ` upstream.
    ///
    /// # Errors
    ///
    /// Returns config errors for empty server name or zero port.
    pub fn new(server_name: impl Into<String>, address: SocketAddr) -> Result<Self, ResolverError> {
        let server_name_text = server_name.into();
        if server_name_text.trim().is_empty() {
            return Err(ResolverError::InvalidConfig(
                "DoQ server name must be non-empty",
            ));
        }
        if address.port() == 0 {
            return Err(ResolverError::InvalidConfig("DoQ port must be non-zero"));
        }
        Ok(Self {
            server_name: server_name_text,
            address,
        })
    }

    /// Returns the TLS server name.
    #[must_use]
    pub fn server_name(&self) -> &str {
        &self.server_name
    }

    /// Returns the socket address.
    #[must_use]
    pub const fn address(&self) -> SocketAddr {
        self.address
    }
}

/// `DoQ` query backend trait (no ambient network in sans-io tests).
pub trait DoqQueryBackend {
    /// Queries an explicit upstream for a name/record type.
    ///
    /// # Errors
    ///
    /// Returns backend errors.
    fn query(
        &mut self,
        upstream: &DoqUpstream,
        name: &str,
        record_type: RecordType,
    ) -> Result<Option<DnsRecord>, ResolverError>;
}

/// Deterministic mock `DoQ` backend for tests.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MockDoqBackend {
    /// Responses keyed by server name + canonical name + record type.
    responses: BTreeMap<(String, String, RecordType), DnsRecord>,
    /// Upstream server names queried (diagnostics/test assertions).
    queried_upstreams: Vec<String>,
}

impl MockDoqBackend {
    /// Creates an empty mock backend.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            responses: BTreeMap::new(),
            queried_upstreams: Vec::new(),
        }
    }

    /// Inserts a response for an upstream server.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid names.
    pub fn insert_response(
        &mut self,
        server_name: &str,
        name: &str,
        record: DnsRecord,
    ) -> Result<(), ResolverError> {
        let canonical = canonical_name(name)?;
        let _previous = self.responses.insert(
            (String::from(server_name), canonical, record.record_type()),
            record,
        );
        Ok(())
    }

    /// Returns upstream server names queried.
    #[must_use]
    pub fn queried_upstreams(&self) -> &[String] {
        &self.queried_upstreams
    }
}

impl DoqQueryBackend for MockDoqBackend {
    fn query(
        &mut self,
        upstream: &DoqUpstream,
        name: &str,
        record_type: RecordType,
    ) -> Result<Option<DnsRecord>, ResolverError> {
        let canonical = canonical_name(name)?;
        self.queried_upstreams
            .push(String::from(upstream.server_name()));
        Ok(self
            .responses
            .get(&(String::from(upstream.server_name()), canonical, record_type))
            .cloned())
    }
}
