// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Typed errors for airtime accounting, regulatory checks, and air interfaces.

use core::fmt;

/// Error returned by `net-air`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AirError {
    /// Invalid configuration or parameters.
    InvalidConfig(&'static str),
    /// Malformed encoding or snapshot.
    InvalidEncoding(&'static str),
    /// Policy or regulatory refusal.
    PolicyRejected(&'static str),
    /// Requested band is not allowed by the regulatory profile.
    BandNotAllowed,
    /// Requested channel width exceeds the regulatory limit.
    ChannelWidthExceeded,
    /// Requested transmit power exceeds the regulatory limit.
    TxPowerExceeded,
    /// Transmit would exceed the duty-cycle limit.
    DutyCycleExceeded,
    /// Transmit would exceed the maximum dwell time.
    DwellTimeExceeded,
    /// Listen-before-talk is required and not satisfied.
    LbtRequired,
    /// Transmit would exceed the configured byte budget.
    TxBudgetExceeded,
    /// Frame exceeds the configured MTU or frame budget.
    FrameTooLarge,
    /// Transmit queue is full or empty.
    QueueFull,
    /// Fragment sequence or reassembly error.
    FragmentInvalid(&'static str),
    /// Persistence hook failure.
    Persistence(&'static str),
    /// Simulator/gate assertion failure.
    SimulatorAssertion(&'static str),
}

impl fmt::Display for AirError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(reason) => write!(f, "invalid air configuration: {reason}"),
            Self::InvalidEncoding(reason) => write!(f, "invalid air encoding: {reason}"),
            Self::PolicyRejected(reason) => write!(f, "air policy rejected: {reason}"),
            Self::BandNotAllowed => f.write_str("band is not allowed by regulatory profile"),
            Self::ChannelWidthExceeded => f.write_str("channel width exceeds regulatory profile"),
            Self::TxPowerExceeded => f.write_str("transmit power exceeds regulatory profile"),
            Self::DutyCycleExceeded => f.write_str("transmit exceeds duty-cycle limit"),
            Self::DwellTimeExceeded => f.write_str("transmit exceeds maximum dwell time"),
            Self::LbtRequired => f.write_str("listen-before-talk is required"),
            Self::TxBudgetExceeded => f.write_str("transmit exceeds byte budget"),
            Self::FrameTooLarge => f.write_str("frame exceeds MTU or budget"),
            Self::QueueFull => f.write_str("transmit queue is full or empty"),
            Self::FragmentInvalid(reason) => write!(f, "invalid fragment: {reason}"),
            Self::Persistence(reason) => write!(f, "ledger persistence error: {reason}"),
            Self::SimulatorAssertion(reason) => write!(f, "air simulator assertion: {reason}"),
        }
    }
}

impl core::error::Error for AirError {}
