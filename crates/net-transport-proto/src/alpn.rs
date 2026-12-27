// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! ALPN identifiers for the six application planes.

use crate::error::TransportError;

/// Application plane selected by ALPN.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Plane {
    /// Control/management/invocation plane.
    Control,
    /// Chat CRDT/log plane.
    Chat,
    /// Blob verified-streaming plane.
    Blobs,
    /// Web/site gateway plane.
    Web,
    /// Media plane.
    Media,
    /// RFC 9221 VPN datagrams plane.
    VpnDatagrams,
}

impl Plane {
    /// All six application planes.
    pub const ALL: [Self; 6] = [
        Self::Control,
        Self::Chat,
        Self::Blobs,
        Self::Web,
        Self::Media,
        Self::VpnDatagrams,
    ];

    /// Returns the wire ALPN byte string.
    #[must_use]
    pub const fn alpn(self) -> &'static [u8] {
        match self {
            Self::Control => b"quantlinks/control/1",
            Self::Chat => b"quantlinks/chat/1",
            Self::Blobs => b"quantlinks/blobs/1",
            Self::Web => b"quantlinks/web/1",
            Self::Media => b"quantlinks/media/1",
            Self::VpnDatagrams => b"quantlinks/vpn-datagrams/1",
        }
    }

    /// Parses an ALPN byte string strictly.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::InvalidEncoding`] for unknown ALPN values.
    pub fn from_alpn(alpn: &[u8]) -> Result<Self, TransportError> {
        for plane in Self::ALL {
            if plane.alpn() == alpn {
                return Ok(plane);
            }
        }
        Err(TransportError::InvalidEncoding("unknown ALPN plane"))
    }
}
