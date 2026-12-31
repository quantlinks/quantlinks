// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Dedicated scopes for support consumption and authorization workflows.
#![allow(
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    clippy::missing_const_for_fn,
    clippy::shadow_reuse,
    clippy::option_if_let_else,
    reason = "small internal helpers around session scope checks"
)]

use alloc::string::{String, ToString};

use net_auth::{Capability, VerifiedChain};

use crate::auth::{SCOPE_CONFIG, SCOPE_READ, SCOPE_TELEMETRY, SessionAuthority, scope_covers};
use crate::error::ApiError;

/// Dedicated scope required to consume a support bundle read.
///
/// `support:consume:<reader>` limits the holder to one reader.
pub const SCOPE_SUPPORT_CONSUME: &str = "support:consume";

fn scopes(chain: &VerifiedChain) -> impl Iterator<Item = &str> {
    chain
        .capabilities()
        .iter()
        .filter_map(|capability| match capability {
            Capability::AdminSession { scope } => Some(scope.as_str()),
            _ => None,
        })
}

fn reader_of(scope: &str) -> Option<&str> {
    let reader = scope
        .strip_prefix(SCOPE_SUPPORT_CONSUME)?
        .strip_prefix(':')?;
    (reader.len() == 32
        && reader
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
    .then_some(reader)
}

/// Returns the single reader a chain is limited to, when its consume scope
/// names one.
#[must_use]
pub fn support_consume_reader(chain: &VerifiedChain) -> Option<String> {
    if scopes(chain).any(|scope| scope_covers(scope, SCOPE_SUPPORT_CONSUME)) {
        return None;
    }
    scopes(chain).find_map(reader_of).map(ToString::to_string)
}

/// Authorizes a chain to consume a read, optionally for a named reader.
pub(crate) fn authorize_consume(
    authority: &SessionAuthority,
    session_chain: &[u8],
    reader: Option<&str>,
) -> Result<VerifiedChain, ApiError> {
    let refusal = match authority.authorize(session_chain, SCOPE_SUPPORT_CONSUME) {
        Ok(chain) => return Ok(chain),
        Err(error @ ApiError::Unauthorized(_)) => error,
        Err(error) => return Err(error),
    };
    let named = net_auth::decode_e1_session_chain(session_chain)
        .ok()
        .and_then(|chain| {
            chain.last().and_then(|leaf| {
                leaf.capabilities()
                    .iter()
                    .find_map(|capability| match capability {
                        Capability::AdminSession { scope } => {
                            reader_of(scope).map(|_| scope.clone())
                        }
                        _ => None,
                    })
            })
        });
    let Some(scope) = named else {
        return Err(refusal);
    };
    if let Some(reader) = reader
        && reader_of(&scope) != Some(reader.trim().to_ascii_lowercase().as_str())
    {
        return Err(ApiError::Unauthorized(String::from(
            "session may not consume reads for this support reader",
        )));
    }
    authority.authorize(session_chain, &scope)
}

/// Whether a workflow operation's result depends on the calling session.
pub(crate) fn caller_bound(operation: &str) -> bool {
    operation.starts_with("support.") || operation.starts_with("telemetry.")
}

/// Authorizes one workflow operation.
pub(crate) fn authorize_workflow(
    authority: &SessionAuthority,
    session_chain: &[u8],
    operation: &str,
    read_only: bool,
) -> Result<VerifiedChain, ApiError> {
    if read_only {
        return authority.authorize(session_chain, SCOPE_READ);
    }
    if operation == "support.consume" {
        return authorize_consume(authority, session_chain, None);
    }
    let chain = authority.authorize(session_chain, SCOPE_CONFIG)?;
    let extra = if operation.starts_with("telemetry.") {
        Some(SCOPE_TELEMETRY)
    } else if matches!(operation, "support.authorize" | "support.invite") {
        Some(SCOPE_SUPPORT_CONSUME)
    } else {
        None
    };
    match extra {
        Some(scope) => authority.authorize(session_chain, scope),
        None => Ok(chain),
    }
}
