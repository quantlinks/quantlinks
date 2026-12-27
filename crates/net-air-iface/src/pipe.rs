// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Pipe/mock driver length-prefixed framing.
#![allow(
    clippy::arithmetic_side_effects,
    reason = "pipe frame length prefix arithmetic is bounded by max frame size"
)]

use alloc::vec::Vec;

use crate::error::IfaceError;

/// Maximum pipe frame payload bytes.
pub const MAX_PIPE_FRAME: usize = 4_096;
/// Pipe length prefix bytes.
pub const PIPE_LENGTH_PREFIX_LEN: usize = 4;

/// Pipe framer with a 4-byte big-endian length prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PipeFramer {
    /// Maximum payload bytes.
    max_frame: usize,
}

impl Default for PipeFramer {
    fn default() -> Self {
        Self {
            max_frame: MAX_PIPE_FRAME,
        }
    }
}

impl PipeFramer {
    /// Creates a pipe framer.
    ///
    /// # Errors
    ///
    /// Returns [`IfaceError::InvalidConfig`] for zero or oversized limits.
    pub const fn new(max_frame: usize) -> Result<Self, IfaceError> {
        if max_frame == 0 || max_frame > MAX_PIPE_FRAME {
            return Err(IfaceError::InvalidConfig(
                "pipe max frame must be in 1..=4096",
            ));
        }
        Ok(Self { max_frame })
    }

    /// Encodes payload with a 4-byte big-endian length prefix.
    ///
    /// # Errors
    ///
    /// Returns [`IfaceError::FrameTooLarge`] if payload exceeds the limit.
    pub fn encode(&self, payload: &[u8]) -> Result<Vec<u8>, IfaceError> {
        if payload.len() > self.max_frame {
            return Err(IfaceError::FrameTooLarge);
        }
        let len = u32::try_from(payload.len()).map_err(|_| IfaceError::FrameTooLarge)?;
        let mut out = Vec::with_capacity(payload.len().saturating_add(PIPE_LENGTH_PREFIX_LEN));
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(payload);
        Ok(out)
    }

    /// Decodes a pipe frame strictly.
    ///
    /// # Errors
    ///
    /// Returns encoding or frame-size errors.
    pub fn decode(&self, wire: &[u8]) -> Result<Vec<u8>, IfaceError> {
        if wire.len() < PIPE_LENGTH_PREFIX_LEN {
            return Err(IfaceError::InvalidEncoding("truncated pipe length prefix"));
        }
        let len_bytes: [u8; 4] = wire
            .get(..PIPE_LENGTH_PREFIX_LEN)
            .ok_or(IfaceError::InvalidEncoding("truncated pipe length prefix"))?
            .try_into()
            .map_err(|_| IfaceError::InvalidEncoding("truncated pipe length prefix"))?;
        let len = usize::try_from(u32::from_be_bytes(len_bytes))
            .map_err(|_| IfaceError::InvalidEncoding("pipe length overflow"))?;
        if len > self.max_frame {
            return Err(IfaceError::FrameTooLarge);
        }
        if wire.len() != PIPE_LENGTH_PREFIX_LEN.saturating_add(len) {
            return Err(IfaceError::InvalidEncoding(
                "pipe frame length does not match prefix",
            ));
        }
        Ok(wire
            .get(PIPE_LENGTH_PREFIX_LEN..)
            .ok_or(IfaceError::InvalidEncoding("truncated pipe payload"))?
            .to_vec())
    }
}
