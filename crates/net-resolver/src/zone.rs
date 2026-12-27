// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Local per-peer zones and canonical DNS record types.

use alloc::collections::BTreeMap;
use alloc::string::String;
use core::net::{Ipv4Addr, Ipv6Addr};

use net_auth::DidKey;

use crate::error::ResolverError;

/// Supported DNS record types.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RecordType {
    /// IPv4 A record.
    A,
    /// IPv6 AAAA record.
    Aaaa,
    /// Text TXT record.
    Txt,
}

/// DNS record value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DnsRecord {
    /// IPv4 address.
    A(Ipv4Addr),
    /// IPv6 address.
    Aaaa(Ipv6Addr),
    /// Text value.
    Txt(String),
}

impl DnsRecord {
    /// Returns the record type.
    #[must_use]
    pub const fn record_type(&self) -> RecordType {
        match self {
            Self::A(_) => RecordType::A,
            Self::Aaaa(_) => RecordType::Aaaa,
            Self::Txt(_) => RecordType::Txt,
        }
    }
}

/// Canonicalizes a DNS name (lowercase, single trailing dot removed).
///
/// # Errors
///
/// Returns [`ResolverError::InvalidConfig`] for empty, overlong, or invalid labels.
pub fn canonical_name(name: &str) -> Result<String, ResolverError> {
    let trimmed = name.trim_end_matches('.');
    if trimmed.is_empty() || trimmed.len() > 253 {
        return Err(ResolverError::InvalidConfig("DNS name length invalid"));
    }
    let mut out = String::with_capacity(trimmed.len());
    for label in trimmed.split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err(ResolverError::InvalidConfig("DNS label length invalid"));
        }
        if !label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        {
            return Err(ResolverError::InvalidConfig(
                "DNS label contains invalid characters",
            ));
        }
        if !out.is_empty() {
            out.push('.');
        }
        out.push_str(&label.to_ascii_lowercase());
    }
    Ok(out)
}

/// Local per-peer zone mapping names to records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerZone {
    /// Peer identity owning the zone.
    peer: DidKey,
    /// Records keyed by canonical name + record type.
    records: BTreeMap<(String, RecordType), DnsRecord>,
}

impl PeerZone {
    /// Creates an empty peer zone.
    #[must_use]
    pub const fn new(peer: DidKey) -> Self {
        Self {
            peer,
            records: BTreeMap::new(),
        }
    }

    /// Returns the peer identity.
    #[must_use]
    pub const fn peer(&self) -> &DidKey {
        &self.peer
    }

    /// Inserts a record under a canonical name.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid names.
    pub fn insert(&mut self, name: &str, record: DnsRecord) -> Result<(), ResolverError> {
        let canonical = canonical_name(name)?;
        let _previous = self
            .records
            .insert((canonical, record.record_type()), record);
        Ok(())
    }

    /// Resolves a name/record type in this zone.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid names.
    pub fn resolve(
        &self,
        name: &str,
        record_type: RecordType,
    ) -> Result<Option<&DnsRecord>, ResolverError> {
        let canonical = canonical_name(name)?;
        Ok(self.records.get(&(canonical, record_type)))
    }

    /// Iterates records keyed by canonical name and record type.
    pub(crate) fn entries(&self) -> impl Iterator<Item = (&(String, RecordType), &DnsRecord)> {
        self.records.iter()
    }

    /// Returns the number of records.
    #[must_use]
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// Returns whether the zone is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }
}
