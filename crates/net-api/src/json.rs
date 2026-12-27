// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! JSON transcoding for local webview clients over the same proto3 messages.

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::ApiError;

/// Serializes any API message to JSON.
///
/// # Errors
///
/// Returns [`ApiError::Serialization`] on failure.
pub fn to_json<T: Serialize>(value: &T) -> Result<String, ApiError> {
    serde_json::to_string(value).map_err(|error| ApiError::Serialization(error.to_string()))
}

/// Deserializes any API message from JSON.
///
/// # Errors
///
/// Returns [`ApiError::Serialization`] on malformed JSON.
pub fn from_json<T: DeserializeOwned>(text: &str) -> Result<T, ApiError> {
    serde_json::from_str(text).map_err(|error| ApiError::Serialization(error.to_string()))
}
