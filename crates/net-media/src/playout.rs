// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Adaptive playout jitter buffer sized from RTT + jitter under virtual time.
#![allow(
    clippy::arithmetic_side_effects,
    reason = "virtual-time playout arithmetic uses saturating timestamp operations"
)]

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use crate::error::MediaError;

/// Queued playout packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayoutPacket {
    /// Media sequence number.
    pub sequence: u32,
    /// Arrival time in virtual milliseconds.
    pub arrival_ms: u64,
    /// Scheduled playout time in virtual milliseconds.
    pub playout_at_ms: u64,
    /// Media payload bytes.
    pub payload: Vec<u8>,
}

/// Playout buffer statistics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlayoutStats {
    /// Packets accepted.
    pub accepted: u64,
    /// Duplicate packets suppressed.
    pub duplicates: u64,
    /// Packets emitted.
    pub played: u64,
    /// Late packets (arrival after scheduled playout) observed.
    pub late: u64,
}

/// Sliding replay window for duplicate/late sequence suppression.
pub const PLAYOUT_REPLAY_WINDOW: u32 = 128;

/// Adaptive playout buffer sized from RTT + jitter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayoutBuffer {
    /// Target delay in milliseconds (RTT + jitter).
    target_delay_ms: u64,
    /// Pending packets keyed by sequence.
    packets: BTreeMap<u32, PlayoutPacket>,
    /// Seen sequences inside the replay window.
    seen: BTreeSet<u32>,
    /// Highest accepted sequence, if any.
    highest_seq: Option<u32>,
    /// Stats.
    stats: PlayoutStats,
}

impl PlayoutBuffer {
    /// Creates a playout buffer sized from RTT + jitter.
    #[must_use]
    pub fn new(rtt_ms: u64, jitter_ms: u64) -> Self {
        Self {
            target_delay_ms: rtt_ms.saturating_add(jitter_ms),
            packets: BTreeMap::new(),
            seen: BTreeSet::new(),
            highest_seq: None,
            stats: PlayoutStats::default(),
        }
    }

    /// Returns the current target playout delay.
    #[must_use]
    pub const fn target_delay_ms(&self) -> u64 {
        self.target_delay_ms
    }

    /// Returns pending packet count.
    #[must_use]
    pub fn pending_len(&self) -> usize {
        self.packets.len()
    }

    /// Returns playout stats.
    #[must_use]
    pub const fn stats(&self) -> PlayoutStats {
        self.stats
    }

    /// Adapts target delay to new RTT+jitter and reschedules pending packets.
    pub fn adapt(&mut self, rtt_ms: u64, jitter_ms: u64) {
        self.target_delay_ms = rtt_ms.saturating_add(jitter_ms);
        for packet in self.packets.values_mut() {
            packet.playout_at_ms = packet.arrival_ms.saturating_add(self.target_delay_ms);
        }
    }

    /// Pushes a received packet; duplicates are suppressed.
    ///
    /// # Errors
    ///
    /// Returns [`MediaError::Playout`] for empty payloads.
    pub fn push(
        &mut self,
        sequence: u32,
        arrival_ms: u64,
        payload: Vec<u8>,
    ) -> Result<bool, MediaError> {
        if payload.is_empty() {
            return Err(MediaError::Playout("empty media packet"));
        }
        if let Some(highest) = self.highest_seq
            && sequence < highest
            && highest.saturating_sub(sequence) >= PLAYOUT_REPLAY_WINDOW
        {
            self.stats.duplicates = self.stats.duplicates.saturating_add(1);
            return Ok(false);
        }
        if !self.seen.insert(sequence) {
            self.stats.duplicates = self.stats.duplicates.saturating_add(1);
            return Ok(false);
        }
        let highest = self
            .highest_seq
            .map_or(sequence, |current| current.max(sequence));
        self.highest_seq = Some(highest);
        self.seen
            .retain(|seen| highest.saturating_sub(*seen) < PLAYOUT_REPLAY_WINDOW);
        let playout_at_ms = arrival_ms.saturating_add(self.target_delay_ms);
        let _previous = self.packets.insert(
            sequence,
            PlayoutPacket {
                sequence,
                arrival_ms,
                playout_at_ms,
                payload,
            },
        );
        self.stats.accepted = self.stats.accepted.saturating_add(1);
        Ok(true)
    }

    /// Pops packets whose scheduled playout time is due, ordered by playout time
    /// then sequence. Late packets are counted but still emitted.
    pub fn pop_due(&mut self, now_ms: u64) -> Vec<PlayoutPacket> {
        let mut due_sequences = Vec::new();
        for (sequence, packet) in &self.packets {
            if packet.playout_at_ms <= now_ms {
                due_sequences.push(*sequence);
            }
        }
        due_sequences.sort_unstable_by_key(|sequence| {
            self.packets
                .get(sequence)
                .map_or((u64::MAX, *sequence), |packet| {
                    (packet.playout_at_ms, packet.sequence)
                })
        });
        let mut out = Vec::with_capacity(due_sequences.len());
        for sequence in due_sequences {
            if let Some(packet) = self.packets.remove(&sequence) {
                if packet.arrival_ms > packet.playout_at_ms {
                    self.stats.late = self.stats.late.saturating_add(1);
                }
                self.stats.played = self.stats.played.saturating_add(1);
                out.push(packet);
            }
        }
        out
    }
}
