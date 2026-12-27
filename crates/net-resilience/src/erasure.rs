// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Erasure-coded transfers across simulated failed contacts using the
//! E0 fountain-profile codec from `net-constrained` (non-RFC-6330; ADR 0014).

use alloc::vec::Vec;

use net_constrained::{FountainDecoder, FountainEncoder, FountainSymbol};

use crate::error::ResilienceError;

/// Erasure transfer report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErasureTransferReport {
    /// Total generated symbols/contacts.
    pub total_symbols: usize,
    /// Failed contact count (unique failed indices within range).
    pub failed_contacts: usize,
    /// Surviving symbols delivered.
    pub surviving_symbols: usize,
    /// Recovered object byte length.
    pub recovered_bytes: usize,
}

/// Encodes an object into fountain symbols for contact erasure coding.
///
/// # Errors
///
/// Returns config/erasure errors for invalid sizes or insufficient symbol count.
pub fn encode_erasure_symbols(
    payload: &[u8],
    symbol_size: usize,
    symbol_count: usize,
) -> Result<Vec<FountainSymbol>, ResilienceError> {
    let encoder = FountainEncoder::new(payload, symbol_size)
        .map_err(|_| ResilienceError::InvalidConfig("invalid fountain parameters"))?;
    if symbol_count < encoder.source_symbol_count() {
        return Err(ResilienceError::InvalidConfig(
            "symbol count below source symbol count",
        ));
    }
    let mut symbols = Vec::with_capacity(symbol_count);
    for id in 1..=symbol_count {
        let id_u32 =
            u32::try_from(id).map_err(|_| ResilienceError::InvalidConfig("symbol id overflow"))?;
        symbols.push(
            encoder
                .symbol(id_u32)
                .map_err(|_| ResilienceError::Erasure("fountain symbol generation failed"))?,
        );
    }
    Ok(symbols)
}

/// Decodes surviving fountain symbols and verifies the object hash.
///
/// # Errors
///
/// Returns erasure errors if symbols are insufficient or hash verification fails.
pub fn decode_erasure_symbols(
    symbols: &[FountainSymbol],
    object_hash: [u8; 48],
    total_len: usize,
    symbol_size: usize,
) -> Result<Vec<u8>, ResilienceError> {
    let mut decoder = FountainDecoder::new(object_hash, total_len, symbol_size)
        .map_err(|_| ResilienceError::InvalidConfig("invalid fountain decoder parameters"))?;
    for symbol in symbols {
        let decoded_payload = decoder
            .add_symbol(symbol)
            .map_err(|_| ResilienceError::Erasure("fountain decode verification failed"))?;
        if let Some(payload) = decoded_payload {
            return Ok(payload);
        }
    }
    Err(ResilienceError::Erasure(
        "insufficient surviving symbols to reconstruct object",
    ))
}

/// Simulates an erasure-coded transfer across contacts, dropping failed indices.
///
/// # Errors
///
/// Returns config/erasure errors if reconstruction fails.
pub fn simulate_contact_erasure(
    payload: &[u8],
    symbol_size: usize,
    symbol_count: usize,
    failed_contacts: &[usize],
) -> Result<(Vec<u8>, ErasureTransferReport), ResilienceError> {
    let encoder = FountainEncoder::new(payload, symbol_size)
        .map_err(|_| ResilienceError::InvalidConfig("invalid fountain parameters"))?;
    let object_hash = encoder.object_hash();
    let symbols = encode_erasure_symbols(payload, symbol_size, symbol_count)?;
    let mut surviving = Vec::new();
    let mut failed = 0_usize;
    for (index, symbol) in symbols.iter().enumerate() {
        if failed_contacts.contains(&index) {
            failed = failed.saturating_add(1);
        } else {
            surviving.push(symbol.clone());
        }
    }
    let recovered = decode_erasure_symbols(&surviving, object_hash, payload.len(), symbol_size)?;
    let report = ErasureTransferReport {
        total_symbols: symbol_count,
        failed_contacts: failed,
        surviving_symbols: surviving.len(),
        recovered_bytes: recovered.len(),
    };
    Ok((recovered, report))
}
