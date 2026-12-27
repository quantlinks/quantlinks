// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Structured CLI errors, exit codes, and JSON error rendering.

use alloc::string::String;
use core::fmt;

use serde::Serialize;

/// Stable CLI error classification.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CliErrorKind {
    /// Invalid command line usage.
    Usage,
    /// Destructive action was not explicitly confirmed.
    ConfirmationRequired,
    /// Local socket/pipe connection or transport failed.
    Connection,
    /// Local peer credential validation failed.
    PeerAuthentication,
    /// Session credential file was missing, malformed, or insecure.
    Credentials,
    /// Authentication/authorization was rejected by the API.
    Unauthorized,
    /// API call returned a structured request error.
    Api,
    /// Output serialization or internal CLI failure.
    Internal,
}

impl CliErrorKind {
    /// Returns the stable machine-readable kind string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Usage => "usage",
            Self::ConfirmationRequired => "confirmation_required",
            Self::Connection => "connection",
            Self::PeerAuthentication => "peer_authentication",
            Self::Credentials => "credentials",
            Self::Unauthorized => "unauthorized",
            Self::Api => "api",
            Self::Internal => "internal",
        }
    }

    /// Returns the process exit code for this error class.
    #[must_use]
    pub const fn exit_code(self) -> u8 {
        match self {
            Self::Usage | Self::ConfirmationRequired => 2,
            Self::Connection | Self::Credentials | Self::PeerAuthentication => 3,
            Self::Unauthorized => 5,
            Self::Api => 4,
            Self::Internal => 1,
        }
    }
}

/// Structured CLI error returned by parsing, client, or command execution.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliError {
    /// Stable error class.
    pub kind: CliErrorKind,
    /// Human-readable message.
    pub message: String,
}

impl CliError {
    /// Constructs an error with a message.
    #[must_use]
    pub fn new(kind: CliErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    /// Returns the process exit code.
    #[must_use]
    pub const fn exit_code(&self) -> u8 {
        self.kind.exit_code()
    }

    /// Returns the structured JSON error payload.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::json!({
            "ok": false,
            "error": {
                "kind": self.kind.as_str(),
                "message": self.message,
                "exit_code": self.exit_code(),
            }
        })
        .to_string()
    }

    /// Builds a usage error.
    #[must_use]
    pub fn usage(message: impl Into<String>) -> Self {
        Self::new(CliErrorKind::Usage, message)
    }

    /// Builds a confirmation-required error.
    #[must_use]
    pub fn confirmation(command: &str) -> Self {
        Self::new(
            CliErrorKind::ConfirmationRequired,
            alloc::format!(
                "destructive command `{command}` requires --confirm (or --yes) after review"
            ),
        )
    }

    /// Maps an API error text from local IPC to a structured CLI error.
    #[must_use]
    pub fn from_api_message(message: impl Into<String>) -> Self {
        let text = message.into();
        let lower = text.to_ascii_lowercase();
        let kind = if lower.contains("unauthorized")
            || lower.contains("invalid launch bearer")
            || lower.contains("session lacks")
            || lower.contains("auth error")
            || lower.contains("expired")
            || lower.contains("revoked")
        {
            CliErrorKind::Unauthorized
        } else {
            CliErrorKind::Api
        };
        Self::new(kind, text)
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind.as_str(), self.message)
    }
}

impl core::error::Error for CliError {}
