// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Error types for DTN contact plans, bundles, custody, authority, and simulation.

use core::fmt;

/// Error returned by `net-dtn`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DtnError {
    /// Invalid configuration or parameters.
    InvalidConfig(&'static str),
    /// Malformed binary/JSON encoding.
    InvalidEncoding(&'static str),
    /// Policy or deep-space constraint refusal.
    PolicyRejected(&'static str),
    /// Contact plan signature or issuer verification failed.
    SignatureInvalid,
    /// Contact plan provenance is invalid.
    ProvenanceInvalid(&'static str),
    /// Contact definition is invalid.
    ContactInvalid(&'static str),
    /// Bundle metadata/body is invalid.
    BundleInvalid(&'static str),
    /// Bundle expired before delivery.
    BundleExpired,
    /// No feasible route/contact exists.
    NoRoute,
    /// Lease/authority check failed.
    LeaseRejected(&'static str),
    /// Revocation bundle/epoch check failed.
    RevocationRejected(&'static str),
    /// Replay window rejected the sequence.
    ReplayRejected(&'static str),
    /// Custody transfer rejected.
    CustodyRejected(&'static str),
    /// DSN/LunaNet import failed.
    Import(&'static str),
    /// Simulator assertion failed.
    SimulatorAssertion(&'static str),
}

impl fmt::Display for DtnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(reason) => write!(f, "invalid DTN config: {reason}"),
            Self::InvalidEncoding(reason) => write!(f, "invalid DTN encoding: {reason}"),
            Self::PolicyRejected(reason) => write!(f, "DTN policy rejected: {reason}"),
            Self::SignatureInvalid => f.write_str("contact plan signature invalid"),
            Self::ProvenanceInvalid(reason) => {
                write!(f, "contact plan provenance invalid: {reason}")
            }
            Self::ContactInvalid(reason) => write!(f, "contact invalid: {reason}"),
            Self::BundleInvalid(reason) => write!(f, "bundle invalid: {reason}"),
            Self::BundleExpired => f.write_str("bundle expired"),
            Self::NoRoute => f.write_str("no feasible contact route"),
            Self::LeaseRejected(reason) => write!(f, "lease rejected: {reason}"),
            Self::RevocationRejected(reason) => write!(f, "revocation rejected: {reason}"),
            Self::ReplayRejected(reason) => write!(f, "replay rejected: {reason}"),
            Self::CustodyRejected(reason) => write!(f, "custody rejected: {reason}"),
            Self::Import(reason) => write!(f, "contact plan import failed: {reason}"),
            Self::SimulatorAssertion(reason) => write!(f, "DTN simulator assertion: {reason}"),
        }
    }
}

impl From<net_constrained::ConstrainedError> for DtnError {
    fn from(_error: net_constrained::ConstrainedError) -> Self {
        Self::InvalidEncoding("constrained wire encoding error")
    }
}

impl core::error::Error for DtnError {}
