//! CRC-16 helpers for serial/RNode/Pipe and AX.25 FCS framing.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "CRC loops operate over fixed 16-bit polynomials and bounded byte slices"
)]

/// CRC-16/CCITT-FALSE (poly 0x1021, init 0xFFFF, no reflection).
#[must_use]
pub fn crc16_ccitt(data: &[u8]) -> u16 {
    let mut crc = 0xFFFF_u16;
    for byte in data {
        crc ^= u16::from(*byte) << 8;
        for _ in 0..8 {
            if crc & 0x8000 != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

/// AX.25 FCS CRC-16/X.25 (reflected poly 0x8408, init/xorout 0xFFFF).
#[must_use]
pub fn crc16_ax25(data: &[u8]) -> u16 {
    let mut crc = 0xFFFF_u16;
    for byte in data {
        crc ^= u16::from(*byte);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0x8408;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}
