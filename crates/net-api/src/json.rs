//! JSON transcoding for local webview clients over the same proto3 messages.

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::ApiError;
use crate::messages::{ApiEvent, ConfigPlanResponse, NodeStatus};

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

/// Serializes a push event for webview consumption.
///
/// # Errors
///
/// Returns [`ApiError::Serialization`] on failure.
pub fn event_to_json(event: &ApiEvent) -> Result<String, ApiError> {
    to_json(event)
}

/// Deserializes a push event from webview JSON.
///
/// # Errors
///
/// Returns [`ApiError::Serialization`] on malformed JSON.
pub fn event_from_json(text: &str) -> Result<ApiEvent, ApiError> {
    from_json(text)
}

/// Serializes node status for webview consumption.
///
/// # Errors
///
/// Returns [`ApiError::Serialization`] on failure.
pub fn node_status_to_json(status: &NodeStatus) -> Result<String, ApiError> {
    to_json(status)
}

/// Serializes a config plan for webview consumption.
///
/// # Errors
///
/// Returns [`ApiError::Serialization`] on failure.
pub fn config_plan_to_json(plan: &ConfigPlanResponse) -> Result<String, ApiError> {
    to_json(plan)
}
