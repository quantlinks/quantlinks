// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Stable error codes carried inside workflow error messages.

use net_api::ApiError;

use crate::error::DaemonError;

/// Every stable code with a short description.
pub(crate) const CODES: [(&str, &str); 24] = [
    ("invalid_argument", "The request arguments are invalid."),
    (
        "unknown_operation",
        "The daemon does not offer this operation.",
    ),
    ("permission_denied", "Policy refuses this action."),
    ("role_denied", "This node's role does not allow the action."),
    (
        "regulatory_refused",
        "Radio or airtime rules refuse the action.",
    ),
    ("unauthorized", "The session or authorization is not valid."),
    ("not_found", "The requested item does not exist."),
    ("failed", "The operation could not be completed."),
    ("unavailable", "The capability is not available here."),
    ("peer_offline", "The peer is not connected."),
    ("peer_unsupported", "The peer runs an incompatible version."),
    ("blocked", "The identity is blocked."),
    ("expired", "The item has expired."),
    (
        "conflict",
        "The state changed or conflicts with the request.",
    ),
    (
        "limit_exceeded",
        "A size, count, or rate limit was reached.",
    ),
    (
        "confirmation_required",
        "The action needs explicit confirmation.",
    ),
    ("emergency_stopped", "Emergency stop is latched."),
    ("shutting_down", "The node is shutting down."),
    (
        "workload_stopped",
        "The workload behind this action is stopped.",
    ),
    ("workload_required", "This workload cannot be stopped."),
    ("storage", "Reading or writing stored state failed."),
    ("identity", "The node's identity keys are unavailable."),
    ("time_unavailable", "Trusted time is unavailable."),
    ("internal", "The daemon hit an internal error."),
];

pub(crate) fn known(code: &str) -> Option<&'static str> {
    CODES
        .iter()
        .map(|(name, _)| *name)
        .find(|name| *name == code)
}

fn reason_mut(error: &mut DaemonError) -> Option<&mut String> {
    match error {
        DaemonError::AlreadyRunning(r)
        | DaemonError::Io(r)
        | DaemonError::Journal(r)
        | DaemonError::InvalidConfig(r)
        | DaemonError::RoleDenied(r)
        | DaemonError::PolicyRefused(r)
        | DaemonError::RegulatoryRefused(r)
        | DaemonError::UnauthorizedPeer(r)
        | DaemonError::UnauthorizedSession(r)
        | DaemonError::LocalIpc(r)
        | DaemonError::WebHardening(r)
        | DaemonError::Identity(r)
        | DaemonError::TimeUnavailable(r)
        | DaemonError::Supervisor(r)
        | DaemonError::Config(r)
        | DaemonError::Auth(r)
        | DaemonError::Operation(r)
        | DaemonError::Update(r)
        | DaemonError::Unsupported(r)
        | DaemonError::Observability(r) => Some(r),
        _ => None,
    }
}

fn split(reason: &str) -> Option<(&'static str, &str)> {
    let (code, rest) = reason.strip_prefix("[code:")?.split_once("] ")?;
    Some((known(code)?, rest))
}

/// Attaches a specific stable code to an error raised by a feature.
pub(crate) fn coded(code: &'static str, mut error: DaemonError) -> DaemonError {
    if let Some(reason) = reason_mut(&mut error) {
        let body = split(reason).map_or(reason.as_str(), |(_, rest)| rest);
        *reason = format!("[code:{code}] {body}");
    }
    error
}

fn refine(base: &'static str, reason: &str) -> &'static str {
    let text = reason.to_ascii_lowercase();
    let has = |needle: &str| text.contains(needle);
    match base {
        "invalid_argument" | "permission_denied" | "failed" | "unavailable" => {}
        _ => return base,
    }
    if has("unknown operation") {
        "unknown_operation"
    } else if has("emergency stop is latched") {
        "emergency_stopped"
    } else if has("workload ") && has(" is stopped") {
        "workload_stopped"
    } else if has("workload ") && has("cannot be stopped") {
        "workload_required"
    } else if has("lock poisoned") {
        "internal"
    } else if has("is not connected") {
        "peer_offline"
    } else if has("older version") {
        "peer_unsupported"
    } else if has("is blocked") {
        "blocked"
    } else if has("expired") {
        "expired"
    } else if has("limit reached") || has("too many") || has("exceeds") || has("is full") {
        "limit_exceeded"
    } else if has("already exists") || has("conflict") {
        "conflict"
    } else if base == "failed" && (has("not found") || has("unknown ") || has("no such")) {
        "not_found"
    } else {
        base
    }
}

/// Returns the stable code for a daemon error.
pub(crate) fn code_of(error: &DaemonError) -> &'static str {
    let mut copy = error.clone();
    let reason = reason_mut(&mut copy).map(|r| r.clone()).unwrap_or_default();
    if let Some((code, _)) = split(&reason) {
        return code;
    }
    let base = match error {
        DaemonError::AlreadyRunning(_) | DaemonError::GenerationMismatch { .. } => "conflict",
        DaemonError::Io(_) | DaemonError::Journal(_) => "storage",
        DaemonError::InvalidConfig(_) | DaemonError::Config(_) => "invalid_argument",
        DaemonError::RoleDenied(_) => "role_denied",
        DaemonError::PolicyRefused(_) | DaemonError::WebHardening(_) => "permission_denied",
        DaemonError::RegulatoryRefused(_) => "regulatory_refused",
        DaemonError::UnauthenticatedPeer
        | DaemonError::UnauthorizedPeer(_)
        | DaemonError::UnauthorizedSession(_)
        | DaemonError::Auth(_) => "unauthorized",
        DaemonError::Identity(_) => "identity",
        DaemonError::TimeUnavailable(_) => "time_unavailable",
        DaemonError::Unsupported(_) | DaemonError::WebDisabled => "unavailable",
        _ => "failed",
    };
    refine(base, &reason)
}

fn mark(code: &str, message: &str) -> String {
    format!("[code:{code}] {message}")
}

/// Converts a daemon error into an API error that carries its code.
pub(crate) fn to_api(mut error: DaemonError) -> ApiError {
    let code = code_of(&error);
    if let Some(reason) = reason_mut(&mut error)
        && let Some((_, rest)) = split(reason)
    {
        *reason = rest.to_owned();
    }
    match ApiError::from(error) {
        ApiError::InvalidRequest(m) => ApiError::InvalidRequest(mark(code, &m)),
        ApiError::NotFound(m) => ApiError::NotFound(mark(code, &m)),
        ApiError::State(m) => ApiError::State(mark(code, &m)),
        ApiError::Unauthorized(m) => ApiError::Unauthorized(mark(code, &m)),
        other @ ApiError::GenerationMismatch { .. } => {
            ApiError::InvalidRequest(mark(code, &other.to_string()))
        }
        other => other,
    }
}

pub(crate) fn invalid_api(message: &str) -> ApiError {
    ApiError::InvalidRequest(mark("invalid_argument", message))
}
