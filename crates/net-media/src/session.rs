#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::shadow_unrelated,
    clippy::missing_docs_in_private_items,
    clippy::missing_const_for_fn,
    reason = "bounded fragment headers are checked before indexing and counters are bounded"
)]
// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Live media channel: per-session direction keys, fragmentation, replay
//! protection, and playout admission for one peer session.

use alloc::collections::BTreeSet;
use alloc::vec::Vec;

use crate::codec::MediaClass;
use crate::error::MediaError;
use crate::fragment::{FragmentAssembler, fragment_payload};
use crate::frame::{MEDIA_FRAME_VERSION, MediaCipher, MediaDirection, MediaFrame, MediaKey};
use crate::playout::PlayoutBuffer;

const REPLAY_WINDOW: u32 = 128;

/// One direction-protected live media channel for a session.
#[derive(Debug)]
pub struct MediaChannel {
    uplink: MediaCipher,
    downlink: MediaCipher,
    next_sequence: u32,
    highest_sequence: Option<u32>,
    seen: BTreeSet<u32>,
    assembler: FragmentAssembler,
    playout: PlayoutBuffer,
}

impl MediaChannel {
    /// Derives per-direction keys from the session ratchet key.
    ///
    /// # Errors
    ///
    /// Returns key derivation errors for short session keys.
    pub fn new(
        session_key: &[u8],
        class: MediaClass,
        rtt_ms: u64,
        jitter_ms: u64,
    ) -> Result<Self, MediaError> {
        Self::with_direction(
            session_key,
            class,
            MediaDirection::Uplink,
            rtt_ms,
            jitter_ms,
        )
    }

    /// Creates a channel whose local sender uses `send_direction`.
    ///
    /// The initiator sends as [`MediaDirection::Uplink`]; the recipient sends
    /// as [`MediaDirection::Downlink`].
    ///
    /// # Errors
    ///
    /// Returns key derivation errors for short session keys.
    pub fn with_direction(
        session_key: &[u8],
        class: MediaClass,
        send_direction: MediaDirection,
        rtt_ms: u64,
        jitter_ms: u64,
    ) -> Result<Self, MediaError> {
        let other = match send_direction {
            MediaDirection::Uplink => MediaDirection::Downlink,
            MediaDirection::Downlink => MediaDirection::Uplink,
        };
        let send_key = MediaKey::derive(session_key, class, send_direction)?;
        let recv_key = MediaKey::derive(session_key, class, other)?;
        Ok(Self {
            uplink: MediaCipher::new(send_key, send_direction),
            downlink: MediaCipher::new(recv_key, other),
            next_sequence: 0,
            highest_sequence: None,
            seen: BTreeSet::new(),
            assembler: FragmentAssembler::default(),
            playout: PlayoutBuffer::new(rtt_ms, jitter_ms),
        })
    }

    /// Seals one encoded media payload into fragmented wire frames.
    ///
    /// # Errors
    ///
    /// Returns encoding/fragment errors.
    pub fn seal(
        &mut self,
        timestamp_ms: u32,
        aad: &[u8],
        payload: &[u8],
    ) -> Result<Vec<Vec<u8>>, MediaError> {
        let sequence = self.next_sequence;
        let pieces = fragment_payload(payload)?;
        let mut frames = Vec::with_capacity(pieces.len());
        for piece in pieces {
            let frame = self.uplink.seal(sequence, timestamp_ms, aad, &piece)?;
            frames.push(frame.encode()?);
            self.next_sequence = self.next_sequence.saturating_add(1);
        }
        Ok(frames)
    }

    /// Opens one received frame, suppresses replays, reassembles the payload,
    /// and admits it to the playout buffer.
    ///
    /// Returns `true` when a complete payload arrived.
    /// The caller drains playable payloads with [`Self::pop_due`].
    ///
    /// # Errors
    ///
    /// Returns tamper, replay, or encoding errors.
    pub fn open(
        &mut self,
        encoded: &[u8],
        aad: &[u8],
        arrival_ms: u64,
    ) -> Result<bool, MediaError> {
        let frame = MediaFrame::decode(encoded)?;
        if !self.accept_sequence(frame.sequence) {
            return Err(MediaError::TamperDetected);
        }
        let plain = self.downlink.open(&frame, aad)?;
        let Some(whole) = self.assembler.push(frame.sequence, &plain)? else {
            return Ok(false);
        };
        self.playout.push(frame.sequence, arrival_ms, whole)?;
        Ok(true)
    }

    /// Pops complete payloads whose playout time is due.
    pub fn pop_due(&mut self, now_ms: u64) -> Vec<Vec<u8>> {
        self.playout
            .pop_due(now_ms)
            .into_iter()
            .map(|packet| packet.payload)
            .collect()
    }

    /// Adapts the playout delay.
    pub fn adapt(&mut self, rtt_ms: u64, jitter_ms: u64) {
        self.playout.adapt(rtt_ms, jitter_ms);
    }

    /// Returns the number of pending playout payloads.
    #[must_use]
    pub fn pending(&self) -> usize {
        self.playout.pending_len()
    }

    fn accept_sequence(&mut self, sequence: u32) -> bool {
        if let Some(highest) = self.highest_sequence {
            if sequence < highest && highest - sequence >= REPLAY_WINDOW {
                return false;
            }
            if !self.seen.insert(sequence) {
                return false;
            }
            if sequence > highest {
                self.highest_sequence = Some(sequence);
            }
        } else {
            self.highest_sequence = Some(sequence);
            self.seen.insert(sequence);
        }
        let highest = self.highest_sequence.unwrap_or(sequence);
        self.seen
            .retain(|seen| highest.saturating_sub(*seen) < REPLAY_WINDOW);
        true
    }

    /// Wire frame version accepted by this channel.
    #[must_use]
    pub const fn version(&self) -> u8 {
        MEDIA_FRAME_VERSION
    }
}
