// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Node-side telemetry enrollment and public-submission runtime helpers.
//!
//! The daemon stores a rotating ephemeral credential and submits only the
//! consent-projected public-safe observation fields to the configured
//! authenticated collector endpoint.

#![allow(
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    clippy::needless_pass_by_value,
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    reason = "telemetry export validates bounded owner inputs and maps collector client errors"
)]

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use std::fs;

use net_crypto::{identity_from_seed, random_array};
use net_telemetry::{PublicObservation, PublicTelemetrySnapshot};
use net_telemetry_collector::{
    ADMIN_TOKEN_BYTES, CollectorHttpClient, CredentialId, decode_admin_token_hex,
};

use crate::error::DaemonError;
use crate::telemetry::PublicTelemetryCredential;

const MAX_ADMIN_TOKEN_FILE_BYTES: u64 = 4_096;

/// Loads a 64-character hexadecimal admin token from a bounded file.
pub fn load_admin_token_file(path: &str) -> Result<[u8; ADMIN_TOKEN_BYTES], DaemonError> {
    let metadata = fs::metadata(path).map_err(|error| {
        DaemonError::InvalidConfig(format!(
            "cannot inspect telemetry admin token file: {error}"
        ))
    })?;
    if !metadata.is_file() || metadata.len() > MAX_ADMIN_TOKEN_FILE_BYTES {
        return Err(DaemonError::InvalidConfig(String::from(
            "telemetry admin token file must be a small regular file",
        )));
    }
    let text = fs::read_to_string(path).map_err(|error| {
        DaemonError::InvalidConfig(format!("cannot read telemetry admin token file: {error}"))
    })?;
    decode_admin_token_hex(&text)
        .map_err(|_| DaemonError::InvalidConfig(String::from("invalid telemetry admin token")))
}

/// Enrolls a fresh rotating unlinkable credential with the collector.
pub fn enroll_unlinkable(
    endpoint_url: &str,
    admin_token: &[u8; ADMIN_TOKEN_BYTES],
    expires_at_ms: u64,
) -> Result<PublicTelemetryCredential, DaemonError> {
    let client = CollectorHttpClient::from_url(endpoint_url).map_err(|error| {
        DaemonError::InvalidConfig(format!("invalid telemetry endpoint: {error}"))
    })?;
    let seed: [u8; 32] = random_array::<32>()
        .map_err(|error| DaemonError::Operation(format!("credential seed generation: {error}")))?;
    let identity = identity_from_seed(&seed)
        .map_err(|error| DaemonError::Operation(format!("credential key generation: {error}")))?;
    let receipt = client
        .enroll_unlinkable(admin_token, identity.public_key().as_bytes(), expires_at_ms)
        .map_err(|error| DaemonError::Operation(format!("telemetry enrollment failed: {error}")))?;
    let mut credential_id = [0_u8; 16];
    credential_id.copy_from_slice(receipt.credential_id.as_bytes());
    Ok(PublicTelemetryCredential {
        credential_id,
        seed,
        expires_at_ms,
        next_sequence: 1,
    })
}

/// Builds the minimized public observation from a consent projection.
///
/// Fields not selected by the owner scope are left empty and are excluded
/// from collector aggregates.
#[must_use]
pub fn observation_from_projection(snapshot: &PublicTelemetrySnapshot) -> PublicObservation {
    let mut path_types = alloc::collections::BTreeSet::new();
    for path in &snapshot.path_types {
        path_types.insert(path.clone());
    }
    let placeholder = || String::from("unspecified");
    PublicObservation {
        protocol_version: snapshot
            .protocol_version
            .clone()
            .unwrap_or_else(placeholder),
        platform_family: snapshot.platform_family.clone().unwrap_or_else(placeholder),
        interface_class: snapshot.interface_class.clone().unwrap_or_else(placeholder),
        radio_band: snapshot.radio_band.clone(),
        uptime_secs: 0,
        peer_count: 0,
        path_types,
        delivered: snapshot.delivered.unwrap_or(0),
        dropped: snapshot.dropped.unwrap_or(0),
        coarse_cell: snapshot.coarse_cell.clone(),
    }
}

/// Submits one minimized public observation using the stored credential.
pub fn submit_public_observation(
    endpoint_url: &str,
    credential: &PublicTelemetryCredential,
    sequence: u64,
    submitted_at_ms: u64,
    observations: Vec<PublicObservation>,
) -> Result<(), DaemonError> {
    let client = CollectorHttpClient::from_url(endpoint_url).map_err(|error| {
        DaemonError::InvalidConfig(format!("invalid telemetry endpoint: {error}"))
    })?;
    let identity = identity_from_seed(&credential.seed)
        .map_err(|error| DaemonError::Operation(format!("credential key load: {error}")))?;
    let credential_id = CredentialId::from_bytes(credential.credential_id);
    client
        .submit_observations(
            credential_id,
            &identity,
            sequence,
            submitted_at_ms,
            observations,
        )
        .map_err(|error| DaemonError::Operation(format!("telemetry submission failed: {error}")))
}
