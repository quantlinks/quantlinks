// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Errors for workload lifecycle, restarts, governors, and emergency stop.

use alloc::string::String;
use core::fmt;

/// Error returned by `net-supervisor`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SupervisorError {
    /// Invalid configuration or parameters.
    InvalidConfig(&'static str),
    /// Unknown workload identifier.
    UnknownWorkload(String),
    /// Workload identifier already registered.
    DuplicateWorkload(String),
    /// Invalid state-machine transition.
    InvalidTransition {
        /// Current state name.
        from: &'static str,
        /// Requested state name.
        to: &'static str,
    },
    /// Governor hook failed.
    Governor(&'static str),
    /// Emergency stop hook failed.
    Hook(&'static str),
    /// Operation failed.
    Operation(String),
}

impl fmt::Display for SupervisorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(reason) => write!(f, "invalid supervisor config: {reason}"),
            Self::UnknownWorkload(id) => write!(f, "unknown workload: {id}"),
            Self::DuplicateWorkload(id) => write!(f, "duplicate workload: {id}"),
            Self::InvalidTransition { from, to } => {
                write!(f, "invalid workload transition: {from} -> {to}")
            }
            Self::Governor(reason) => write!(f, "resource governor error: {reason}"),
            Self::Hook(reason) => write!(f, "emergency stop hook error: {reason}"),
            Self::Operation(reason) => write!(f, "supervisor operation error: {reason}"),
        }
    }
}

impl core::error::Error for SupervisorError {}
