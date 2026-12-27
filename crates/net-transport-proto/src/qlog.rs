// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic qlog-style event model for session tests and snapshots.

use serde::{Deserialize, Serialize};

use crate::alpn::Plane;
use crate::auth::SessionAuthMode;

/// Deterministic session event suitable for qlog-style snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum QlogEvent {
    /// A handshake started with the given version and auth mode.
    HandshakeStarted {
        /// Negotiated protocol version.
        version: u32,
        /// Selected auth mode.
        auth_mode: String,
        /// Whether resumption is preferred.
        prefer_resumption: bool,
    },
    /// Handshake completed (fresh or resumed).
    HandshakeComplete {
        /// Protocol version bound into the transcript.
        version: u32,
        /// Suite identifier.
        suite: u16,
        /// Whether the session was resumed.
        resumed: bool,
        /// Whether classical transport is explicitly in use.
        classical_transport: bool,
    },
    /// An application plane ALPN was selected.
    PlaneSelected {
        /// Selected plane name.
        plane: String,
    },
    /// A path was added.
    PathAdded {
        /// New path identifier.
        path_id: u32,
    },
    /// Active path changed (migration or multipath switch).
    PathMigrated {
        /// Previous active path.
        from: u32,
        /// New active path.
        to: u32,
        /// Whether a previously bound capability was cleared.
        capability_cleared: bool,
    },
    /// A capability was bound to a path and exporter hash.
    CapabilityBound {
        /// Bound path.
        path_id: u32,
        /// Capability ability name.
        ability: String,
    },
    /// A bound capability was cleared.
    CapabilityCleared {
        /// Reason for clearing.
        reason: String,
    },
    /// 0-RTT early data was accepted for an idempotent blob range.
    ZeroRttAccepted {
        /// Nonce hex.
        nonce: String,
        /// Requested byte range offset.
        offset: u64,
        /// Requested byte range length.
        length: u64,
    },
    /// 0-RTT early data was rejected.
    ZeroRttRejected {
        /// Reason for rejection.
        reason: String,
    },
    /// Session failed with an explicit cause.
    SessionFailed {
        /// Failure reason.
        reason: String,
    },
}

/// Selects a plane name for qlog events.
#[must_use]
pub const fn plane_name(plane: Plane) -> &'static str {
    match plane {
        Plane::Control => "control",
        Plane::Chat => "chat",
        Plane::Blobs => "blobs",
        Plane::Web => "web",
        Plane::Media => "media",
        Plane::VpnDatagrams => "vpn-datagrams",
    }
}

/// Formats an auth mode name for qlog events.
#[must_use]
pub const fn auth_mode_name(mode: SessionAuthMode) -> &'static str {
    match mode {
        SessionAuthMode::RawPublicKey => "raw_public_key",
        SessionAuthMode::SelfSignedX509 => "self_signed_x509",
        SessionAuthMode::ApplicationDidKeyControlStream => "application_did_key_control_stream",
    }
}
