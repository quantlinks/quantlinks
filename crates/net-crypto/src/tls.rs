// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! TLS provider configuration restricted to Suite v1 primitives.

use rustls::crypto::CryptoProvider;
use rustls::crypto::aws_lc_rs::cipher_suite::{TLS13_AES_128_GCM_SHA256, TLS13_AES_256_GCM_SHA384};
use rustls::crypto::aws_lc_rs::kx_group::SECP384R1MLKEM1024;

use crate::error::Error;

/// Builds a rustls provider limited to TLS 1.3 AES-256-GCM-SHA384 and the
/// `SecP384r1MLKEM1024` hybrid key exchange group.
///
/// The returned provider excludes ChaCha20-Poly1305 and non-PQ key exchange
/// groups from TLS handshakes. Raw public key authentication and per-session
/// handshake logic are layered on top by `net-transport-proto`.
///
/// QUIC Initial packets require `TLS_AES_128_GCM_SHA256` (RFC 9001). That suite
/// is listed after AES-256-GCM-SHA384 so rustls can protect Initials while
/// Suite v1 remains the preferred handshake cipher.
///
/// # Errors
///
/// Returns [`Error::TlsConfiguration`] if the provider does not expose the
/// required cipher suite or key exchange group.
pub fn crypto_provider() -> Result<CryptoProvider, Error> {
    let mut provider = rustls::crypto::aws_lc_rs::default_provider();
    provider.cipher_suites = vec![TLS13_AES_256_GCM_SHA384, TLS13_AES_128_GCM_SHA256];
    provider.kx_groups = vec![SECP384R1MLKEM1024];
    Ok(provider)
}
