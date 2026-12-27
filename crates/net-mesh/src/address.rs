// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Identity-derived mesh endpoint addresses and opaque interface identifiers.

use core::fmt;

use net_crypto::hash::sha384;

use crate::error::MeshError;

/// Domain separator for endpoint identifiers.
const ENDPOINT_DOMAIN: &[u8] = b"quantlinks.mesh.endpoint.v1";
/// Length of a mesh endpoint identifier in bytes.
pub const ENDPOINT_ID_BYTES: usize = 16;

/// A 128-bit mesh endpoint identifier derived from an identity public key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EndpointId([u8; ENDPOINT_ID_BYTES]);

impl EndpointId {
    /// Derives an endpoint identifier from an identity public-key encoding.
    ///
    /// # Errors
    ///
    /// Returns an identity hash error if the cryptographic hash fails.
    pub fn from_public_key(public_key: &[u8]) -> Result<Self, MeshError> {
        let mut input = Vec::with_capacity(ENDPOINT_DOMAIN.len().saturating_add(public_key.len()));
        input.extend_from_slice(ENDPOINT_DOMAIN);
        input.extend_from_slice(public_key);
        let digest = sha384(&input).map_err(|_| MeshError::IdentityHashFailed)?;
        let bytes: [u8; ENDPOINT_ID_BYTES] = digest
            .get(..ENDPOINT_ID_BYTES)
            .ok_or(MeshError::IdentityHashFailed)?
            .try_into()
            .map_err(|_| MeshError::IdentityHashFailed)?;
        Ok(Self(bytes))
    }

    /// Creates an endpoint identifier from raw bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; ENDPOINT_ID_BYTES]) -> Self {
        Self(bytes)
    }

    /// Returns the raw identifier bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; ENDPOINT_ID_BYTES] {
        &self.0
    }
}

impl fmt::Display for EndpointId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(formatter, "{byte:02x}")?;
        }
        Ok(())
    }
}

/// Opaque local interface identifier used for route selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InterfaceId(pub u32);
