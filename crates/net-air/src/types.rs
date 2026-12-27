// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Shared airtime/regulatory request and plan types.

use alloc::string::String;

/// 8-byte air node identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AirNodeId([u8; 8]);

impl AirNodeId {
    /// Creates a node id from raw bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 8]) -> Self {
        Self(bytes)
    }

    /// Creates a node id from a numeric value.
    #[must_use]
    pub const fn from_u64(value: u64) -> Self {
        Self(value.to_be_bytes())
    }

    /// Borrows the raw node id bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 8] {
        &self.0
    }
}

/// Interface identifier within a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InterfaceId(u16);

impl InterfaceId {
    /// Creates an interface id.
    #[must_use]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    /// Returns the raw interface id.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }
}

/// Per-node/interface/channel ledger key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LedgerKey {
    /// Transmitting node.
    pub node: AirNodeId,
    /// Radio interface.
    pub interface: InterfaceId,
    /// Channel identifier.
    pub channel: u16,
}

impl LedgerKey {
    /// Creates a ledger key.
    #[must_use]
    pub const fn new(node: AirNodeId, interface: InterfaceId, channel: u16) -> Self {
        Self {
            node,
            interface,
            channel,
        }
    }
}

/// Request to transmit one frame on an air interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransmitRequest {
    /// Transmitting node.
    pub node: AirNodeId,
    /// Radio interface.
    pub interface: InterfaceId,
    /// Channel identifier.
    pub channel: u16,
    /// Regulatory band identifier (data, not a country branch).
    pub band: String,
    /// Requested channel width in kHz.
    pub channel_width_khz: u32,
    /// Requested transmit power in dBm.
    pub tx_power_dbm: i16,
    /// Frame length in bytes.
    pub frame_bytes: usize,
    /// Whether listen-before-talk clear-channel assessment succeeded.
    pub lbt_clear: bool,
}

impl TransmitRequest {
    /// Returns the ledger key for this request.
    #[must_use]
    pub const fn key(&self) -> LedgerKey {
        LedgerKey::new(self.node, self.interface, self.channel)
    }
}

/// Predicted transmit cost before transmitting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransmitPlan {
    /// Ledger key.
    pub key: LedgerKey,
    /// Frame length in bytes.
    pub frame_bytes: usize,
    /// Predicted airtime in milliseconds.
    pub airtime_ms: u64,
    /// Predicted transmit energy in microjoules.
    pub energy_uj: u64,
    /// Projected duty cycle in permille after this transmission.
    pub duty_cycle_after_permille: u16,
}

/// Receipt for a committed transmission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TxReceipt {
    /// Monotonic ledger sequence.
    pub sequence: u64,
    /// Committed transmit plan.
    pub plan: TransmitPlan,
    /// Virtual transmit time in milliseconds.
    pub at_ms: u64,
}
