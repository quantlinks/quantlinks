// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! CRC-16 helpers for serial/RNode/Pipe and AX.25 FCS framing.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "CRC loops operate over fixed 16-bit polynomials and bounded byte slices"
)]

/// Builds the non-reflected CRC-16/CCITT-FALSE lookup table.
const fn build_crc16_ccitt_table() -> [u16; 256] {
    let mut table = [0_u16; 256];
    let mut index = 0_usize;
    let mut byte_value = 0_u16;
    while index < 256 {
        let mut crc = byte_value << 8;
        let mut bit = 0;
        while bit < 8 {
            if crc & 0x8000 != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
            bit += 1;
        }
        table[index] = crc;
        index += 1;
        byte_value += 1;
    }
    table
}

/// Builds the reflected CRC-16/X.25 lookup table.
const fn build_crc16_ax25_table() -> [u16; 256] {
    let mut table = [0_u16; 256];
    let mut index = 0_usize;
    let mut byte_value = 0_u16;
    while index < 256 {
        let mut crc = byte_value;
        let mut bit = 0;
        while bit < 8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0x8408;
            } else {
                crc >>= 1;
            }
            bit += 1;
        }
        table[index] = crc;
        index += 1;
        byte_value += 1;
    }
    table
}

/// Precomputed CRC-16/CCITT-FALSE table.
static CRC16_CCITT_TABLE: [u16; 256] = build_crc16_ccitt_table();
/// Precomputed CRC-16/X.25 table.
static CRC16_AX25_TABLE: [u16; 256] = build_crc16_ax25_table();

/// Updates a CRC-16/CCITT-FALSE state with additional bytes.
pub(crate) fn crc16_ccitt_update(mut crc: u16, data: &[u8]) -> u16 {
    for byte in data {
        let index = usize::from((crc >> 8) ^ u16::from(*byte));
        let table_value = CRC16_CCITT_TABLE[index];
        crc = (crc << 8) ^ table_value;
    }
    crc
}

/// CRC-16/CCITT-FALSE (poly 0x1021, init 0xFFFF, no reflection).
#[must_use]
pub fn crc16_ccitt(data: &[u8]) -> u16 {
    crc16_ccitt_update(0xFFFF_u16, data)
}

/// AX.25 FCS CRC-16/X.25 (reflected poly 0x8408, init/xorout 0xFFFF).
#[must_use]
pub fn crc16_ax25(data: &[u8]) -> u16 {
    let mut crc = 0xFFFF_u16;
    for byte in data {
        let index = usize::from((crc ^ u16::from(*byte)) & 0x00ff);
        let table_value = CRC16_AX25_TABLE[index];
        crc = (crc >> 8) ^ table_value;
    }
    !crc
}
