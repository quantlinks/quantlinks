// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! NACK-only ARQ state (no retransmit-first policy on high-loss links).
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    reason = "NACK gap range arithmetic is bounded by validated sequence ranges and max retransmits"
)]

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use crate::error::ResilienceError;

/// Maximum receive/NACK window ahead of the first expected sequence.
const MAX_ARQ_WINDOW: u64 = 1_024;
/// Maximum NACK ranges accepted in one message.
const MAX_NACK_RANGES: usize = 64;
/// Maximum total missing sequences accepted in one NACK message.
const MAX_NACK_SEQUENCES: u64 = 4_096;
/// Maximum retransmit-count entries retained across the ARQ window.
const MAX_RETRANSMIT_COUNTS: usize = 1_024;

/// Contiguous missing sequence range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NackRange {
    /// First missing sequence.
    pub start: u64,
    /// Number of missing sequences.
    pub len: u64,
}

/// NACK-only retransmission request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NackMessage {
    /// Missing ranges.
    pub ranges: Vec<NackRange>,
}

/// Retransmission policy choice.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetransmissionPolicy {
    /// NACK-only repair requests (no ACK/timer-driven retransmit-first).
    NackOnly,
    /// Retransmit-first policy (not allowed on high-loss/contact links).
    RetransmitFirst,
}

/// NACK-only ARQ receiver state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NackOnlyArq {
    /// First expected sequence.
    expected_start: u64,
    /// Maximum retransmit requests per sequence.
    max_retransmits: u8,
    /// Received sequences.
    received: BTreeSet<u64>,
    /// Retransmit request counts.
    retransmit_counts: BTreeMap<u64, u8>,
}

impl NackOnlyArq {
    /// Creates a NACK-only ARQ state.
    ///
    /// # Errors
    ///
    /// Returns config errors for zero `max_retransmits`.
    pub const fn new(expected_start: u64, max_retransmits: u8) -> Result<Self, ResilienceError> {
        if max_retransmits == 0 {
            return Err(ResilienceError::InvalidConfig(
                "NACK max retransmits must be non-zero",
            ));
        }
        Ok(Self {
            expected_start,
            max_retransmits,
            received: BTreeSet::new(),
            retransmit_counts: BTreeMap::new(),
        })
    }

    /// Returns the first expected sequence.
    #[must_use]
    pub const fn expected_start(&self) -> u64 {
        self.expected_start
    }

    /// Observes a received sequence within the bounded replay window.
    pub fn observe(&mut self, sequence: u64) {
        if sequence < self.expected_start
            || sequence >= self.expected_start.saturating_add(MAX_ARQ_WINDOW)
        {
            return;
        }
        let _inserted = self.received.insert(sequence);
        let previous_start = self.expected_start;
        while self.received.remove(&self.expected_start) {
            let _removed = self.retransmit_counts.remove(&self.expected_start);
            self.expected_start = self.expected_start.saturating_add(1);
        }
        if self.expected_start != previous_start {
            self.prune_retransmit_counts();
        }
    }

    /// Drops retransmit counts outside the active bounded ARQ window.
    ///
    /// Only out-of-range entries at either end are removed, avoiding a full
    /// window scan on every received packet.
    fn prune_retransmit_counts(&mut self) {
        let window_start = self.expected_start;
        while self
            .retransmit_counts
            .first_key_value()
            .is_some_and(|(sequence, _)| *sequence < window_start)
        {
            let _removed = self.retransmit_counts.pop_first();
        }
        let window_end = window_start.saturating_add(MAX_ARQ_WINDOW);
        while self
            .retransmit_counts
            .last_key_value()
            .is_some_and(|(sequence, _)| *sequence >= window_end)
        {
            let _removed = self.retransmit_counts.pop_last();
        }
    }

    /// Returns whether a sequence has been received.
    #[must_use]
    pub fn is_received(&self, sequence: u64) -> bool {
        self.received.contains(&sequence)
    }

    /// Builds a NACK message for missing sequences up to the highest received.
    #[must_use]
    pub fn build_nack(&self) -> Option<NackMessage> {
        let highest = *self.received.last()?;
        if highest < self.expected_start {
            return None;
        }
        let bounded_highest = highest.min(
            self.expected_start
                .saturating_add(MAX_ARQ_WINDOW)
                .saturating_sub(1),
        );
        let mut ranges = Vec::new();
        let mut received = self
            .received
            .range(self.expected_start..=bounded_highest)
            .copied()
            .peekable();
        let mut exhausted = self
            .retransmit_counts
            .range(self.expected_start..=bounded_highest)
            .filter_map(|(&sequence, &count)| (count >= self.max_retransmits).then_some(sequence))
            .peekable();
        let mut cursor = self.expected_start;
        loop {
            let received_next = received.peek().copied();
            let exhausted_next = exhausted.peek().copied();
            let Some(sequence) = (match (received_next, exhausted_next) {
                (Some(left), Some(right)) => Some(left.min(right)),
                (Some(sequence), None) | (None, Some(sequence)) => Some(sequence),
                (None, None) => None,
            }) else {
                break;
            };
            if sequence > cursor {
                ranges.push(NackRange {
                    start: cursor,
                    len: sequence.saturating_sub(cursor),
                });
            }
            if received_next == Some(sequence) {
                let _consumed = received.next();
            }
            if exhausted_next == Some(sequence) {
                let _consumed = exhausted.next();
            }
            cursor = sequence.saturating_add(1);
        }
        if cursor <= bounded_highest {
            ranges.push(NackRange {
                start: cursor,
                len: bounded_highest.saturating_sub(cursor).saturating_add(1),
            });
        }
        if ranges.is_empty() {
            None
        } else {
            Some(NackMessage { ranges })
        }
    }

    /// Handles a NACK message and returns the sequences to retransmit.
    ///
    /// # Errors
    ///
    /// Returns ARQ errors for oversized/invalid ranges or retransmit exhaustion.
    pub fn on_nack(&mut self, message: &NackMessage) -> Result<Vec<u64>, ResilienceError> {
        if message.ranges.is_empty() {
            return Err(ResilienceError::Arq("empty NACK message"));
        }
        if message.ranges.len() > MAX_NACK_RANGES {
            return Err(ResilienceError::Arq("too many NACK ranges"));
        }
        self.prune_retransmit_counts();
        let window_end = self.expected_start.saturating_add(MAX_ARQ_WINDOW);
        let mut total_sequences = 0_u64;
        let mut unique = BTreeSet::new();
        for range in &message.ranges {
            if range.len == 0 || range.len > 1_024 {
                return Err(ResilienceError::Arq("invalid NACK range length"));
            }
            total_sequences = total_sequences.saturating_add(range.len);
            if total_sequences > MAX_NACK_SEQUENCES {
                return Err(ResilienceError::Arq("NACK sequence span exceeds limit"));
            }
            let range_end = range
                .start
                .checked_add(range.len)
                .ok_or(ResilienceError::Arq("NACK range overflow"))?;
            if range.start < self.expected_start {
                return Err(ResilienceError::Arq("NACK range before ARQ window"));
            }
            if range_end > window_end {
                return Err(ResilienceError::Arq("NACK range beyond ARQ window"));
            }
            for offset in 0..range.len {
                let sequence = range.start.saturating_add(offset);
                let count = self.retransmit_counts.get(&sequence).copied().unwrap_or(0);
                if count >= self.max_retransmits {
                    return Err(ResilienceError::Arq("NACK retransmit limit reached"));
                }
                let _inserted = unique.insert(sequence);
            }
        }
        let new_entries = unique
            .iter()
            .filter(|sequence| !self.retransmit_counts.contains_key(sequence))
            .count();
        if self.retransmit_counts.len().saturating_add(new_entries) > MAX_RETRANSMIT_COUNTS {
            return Err(ResilienceError::Arq("NACK retransmit state limit reached"));
        }
        let mut retransmit = Vec::with_capacity(unique.len());
        for sequence in unique {
            let count = self.retransmit_counts.get(&sequence).copied().unwrap_or(0);
            let _inserted = self
                .retransmit_counts
                .insert(sequence, count.saturating_add(1));
            retransmit.push(sequence);
        }
        Ok(retransmit)
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::missing_docs_in_private_items,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "ARQ window regression tests assert deterministic retransmit bounds"
    )]

    use alloc::vec;

    use super::*;

    #[test]
    fn on_nack_rejects_out_of_window_ranges_and_bounds_state() {
        let mut arq = NackOnlyArq::new(1, 3).unwrap();
        let full_window = NackMessage {
            ranges: vec![NackRange {
                start: 1,
                len: 1_024,
            }],
        };
        let retransmit = arq.on_nack(&full_window).unwrap();
        assert_eq!(retransmit.len(), 1_024);
        assert!(arq.retransmit_counts.len() <= MAX_RETRANSMIT_COUNTS);

        assert!(matches!(
            arq.on_nack(&NackMessage {
                ranges: vec![NackRange {
                    start: 1_025,
                    len: 1_024,
                }],
            }),
            Err(ResilienceError::Arq(_))
        ));
        assert!(matches!(
            arq.on_nack(&NackMessage {
                ranges: vec![NackRange {
                    start: 2_049,
                    len: 1_024,
                }],
            }),
            Err(ResilienceError::Arq(_))
        ));
        assert_eq!(arq.retransmit_counts.len(), 1_024);

        // Ranges before expected_start are rejected and progress prunes state.
        arq.observe(1);
        assert_eq!(arq.expected_start(), 2);
        assert!(!arq.retransmit_counts.contains_key(&1));
        assert!(matches!(
            arq.on_nack(&NackMessage {
                ranges: vec![NackRange { start: 1, len: 1 }],
            }),
            Err(ResilienceError::Arq(_))
        ));
    }

    #[test]
    fn on_nack_deduplicates_overlapping_ranges() {
        let mut arq = NackOnlyArq::new(10, 2).unwrap();
        let overlapping = NackMessage {
            ranges: vec![
                NackRange { start: 10, len: 2 },
                NackRange { start: 11, len: 2 },
            ],
        };
        assert_eq!(arq.on_nack(&overlapping).unwrap(), vec![10, 11, 12]);
        assert_eq!(arq.retransmit_counts.get(&11), Some(&1));
        assert_eq!(arq.retransmit_counts.len(), 3);
    }

    #[test]
    fn build_nack_merges_received_and_exhausted_sequences() {
        let mut arq = NackOnlyArq::new(10, 1).unwrap();
        arq.observe(12);
        arq.observe(13);
        arq.observe(16);
        assert_eq!(
            arq.build_nack().map(|nack| nack.ranges),
            Some(vec![
                NackRange { start: 10, len: 2 },
                NackRange { start: 14, len: 2 },
            ])
        );
        let retransmit = arq
            .on_nack(&NackMessage {
                ranges: vec![NackRange { start: 10, len: 2 }],
            })
            .unwrap();
        assert_eq!(retransmit, vec![10, 11]);
        assert_eq!(
            arq.build_nack().map(|nack| nack.ranges),
            Some(vec![NackRange { start: 14, len: 2 }])
        );
    }
}
