//! Errors for envelope selection, cutoffs, budgets, transcripts, and presets.

use core::fmt;

/// Error returned by `net-envelope` operations.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnvelopeError {
    /// A hard cutoff forbids the requested operation on this envelope or path.
    HardCutoff(&'static str),
    /// No operating envelope matches the path profile.
    UnsupportedPath(&'static str),
    /// A path profile field was invalid.
    InvalidPath(&'static str),
    /// A budget regression exceeded the baseline.
    BudgetExceeded {
        /// Feature name.
        feature: String,
        /// Envelope name.
        envelope: String,
        /// Baseline byte budget.
        baseline_bytes: u64,
        /// Current byte budget.
        current_bytes: u64,
    },
    /// A wire-cost baseline file was malformed or unsupported.
    InvalidBudgetBaseline(&'static str),
    /// Serialization or parsing of a cost baseline failed.
    Serialization(String),
    /// A transcript or policy binding violated downgrade pinning.
    Downgrade(&'static str),
    /// A preset cannot be honoured with the requested combination.
    PresetRejected(&'static str),
    /// Encoding of a transcript failed.
    Encoding(&'static str),
}

impl fmt::Display for EnvelopeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HardCutoff(reason) => write!(f, "hard cutoff: {reason}"),
            Self::UnsupportedPath(reason) => write!(f, "unsupported path: {reason}"),
            Self::InvalidPath(reason) => write!(f, "invalid path: {reason}"),
            Self::BudgetExceeded {
                feature,
                envelope,
                baseline_bytes,
                current_bytes,
            } => write!(
                f,
                "wire-cost regression for {envelope}/{feature}: baseline {baseline_bytes} bytes, current {current_bytes} bytes"
            ),
            Self::InvalidBudgetBaseline(reason) => write!(f, "invalid budget baseline: {reason}"),
            Self::Serialization(reason) => write!(f, "serialization error: {reason}"),
            Self::Downgrade(reason) => write!(f, "downgrade rejected: {reason}"),
            Self::PresetRejected(reason) => write!(f, "preset rejected: {reason}"),
            Self::Encoding(reason) => write!(f, "encoding error: {reason}"),
        }
    }
}

impl core::error::Error for EnvelopeError {}
