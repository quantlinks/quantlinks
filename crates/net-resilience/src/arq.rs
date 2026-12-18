//! NACK-only ARQ state (no retransmit-first policy on high-loss links).
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    reason = "NACK gap range arithmetic is bounded by validated sequence ranges and max retransmits"
)]

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use crate::error::ResilienceError;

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

    /// Observes a received sequence.
    pub fn observe(&mut self, sequence: u64) {
        let _inserted = self.received.insert(sequence);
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
        let mut ranges = Vec::new();
        let mut current: Option<NackRange> = None;
        for sequence in self.expected_start..=highest {
            let missing = !self.received.contains(&sequence)
                && self.retransmit_counts.get(&sequence).copied().unwrap_or(0)
                    < self.max_retransmits;
            if missing {
                if let Some(range) = &mut current {
                    range.len = range.len.saturating_add(1);
                } else {
                    current = Some(NackRange {
                        start: sequence,
                        len: 1,
                    });
                }
            } else if let Some(range) = current.take() {
                ranges.push(range);
            }
        }
        if let Some(range) = current {
            ranges.push(range);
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
        let mut retransmit = Vec::new();
        for range in &message.ranges {
            if range.len == 0 || range.len > 1_024 {
                return Err(ResilienceError::Arq("invalid NACK range length"));
            }
            for offset in 0..range.len {
                let sequence = range.start.saturating_add(offset);
                let count = self.retransmit_counts.get(&sequence).copied().unwrap_or(0);
                if count >= self.max_retransmits {
                    return Err(ResilienceError::Arq("NACK retransmit limit reached"));
                }
                let _inserted = self
                    .retransmit_counts
                    .insert(sequence, count.saturating_add(1));
                retransmit.push(sequence);
            }
        }
        Ok(retransmit)
    }
}
