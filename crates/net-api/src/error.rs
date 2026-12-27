// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Structured API errors and tonic status mapping.

use alloc::string::String;
use core::fmt;

use net_auth::AuthError;
use tonic::Code;

/// Structured API error cause.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiError {
    /// Invalid request parameters.
    InvalidRequest(String),
    /// Missing or insufficient admin session authority.
    Unauthorized(String),
    /// Expected generation did not match current generation.
    GenerationMismatch {
        /// Expected generation.
        expected: u64,
        /// Actual current generation.
        actual: u64,
    },
    /// Idempotency key reused with a different request.
    IdempotencyConflict(String),
    /// Requested resource not found.
    NotFound(String),
    /// Admin session chain/auth error.
    Auth(AuthError),
    /// Backend state source error.
    State(String),
    /// Serialization/transcoding error.
    Serialization(String),
    /// Internal error.
    Internal(String),
}

impl ApiError {
    /// Maps this error to a tonic status with a structured message.
    #[must_use]
    pub fn to_status(&self) -> tonic::Status {
        let code = match self {
            Self::InvalidRequest(_) | Self::Serialization(_) => Code::InvalidArgument,
            Self::Unauthorized(_) | Self::Auth(_) => Code::PermissionDenied,
            Self::GenerationMismatch { .. } => Code::FailedPrecondition,
            Self::IdempotencyConflict(_) => Code::AlreadyExists,
            Self::NotFound(_) => Code::NotFound,
            Self::State(_) | Self::Internal(_) => Code::Internal,
        };
        tonic::Status::new(code, self.to_string())
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRequest(reason) => write!(f, "invalid request: {reason}"),
            Self::Unauthorized(reason) => write!(f, "unauthorized: {reason}"),
            Self::GenerationMismatch { expected, actual } => {
                write!(
                    f,
                    "generation mismatch: expected {expected}, current {actual}"
                )
            }
            Self::IdempotencyConflict(key) => {
                write!(f, "idempotency key conflict for {key}")
            }
            Self::NotFound(reason) => write!(f, "not found: {reason}"),
            Self::Auth(error) => write!(f, "session auth error: {error}"),
            Self::State(reason) => write!(f, "state source error: {reason}"),
            Self::Serialization(reason) => write!(f, "serialization error: {reason}"),
            Self::Internal(reason) => write!(f, "internal API error: {reason}"),
        }
    }
}

impl core::error::Error for ApiError {}

impl From<AuthError> for ApiError {
    fn from(error: AuthError) -> Self {
        Self::Auth(error)
    }
}
