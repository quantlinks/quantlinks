// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Transmit queue, audit events, and emergency-stop semantics.

use alloc::collections::VecDeque;
use alloc::vec::Vec;

use crate::error::AirError;
use crate::ledger::{AirtimeLedger, LedgerSnapshot};
use crate::types::{TransmitRequest, TxReceipt};

/// Audit event recorded by the air controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditEvent {
    /// Request enqueued.
    Enqueued {
        /// Virtual time in milliseconds.
        at_ms: u64,
        /// Frame bytes.
        frame_bytes: usize,
    },
    /// Request transmitted.
    Transmitted {
        /// Virtual time in milliseconds.
        at_ms: u64,
        /// Ledger sequence.
        sequence: u64,
    },
    /// Request refused by policy/ledger.
    Refused {
        /// Virtual time in milliseconds.
        at_ms: u64,
        /// Typed refusal error.
        error: AirError,
    },
    /// Emergency stop cleared the queue.
    EmergencyStop {
        /// Virtual time in milliseconds.
        at_ms: u64,
        /// Number of queued requests dropped.
        dropped: usize,
    },
}

/// Bounded transmit queue cleared by emergency stop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransmitQueue {
    /// Pending requests.
    requests: VecDeque<TransmitRequest>,
    /// Maximum pending requests.
    capacity: usize,
}

impl TransmitQueue {
    /// Creates a bounded transmit queue.
    ///
    /// # Errors
    ///
    /// Returns [`AirError::InvalidConfig`] for zero capacity.
    pub const fn new(capacity: usize) -> Result<Self, AirError> {
        if capacity == 0 {
            return Err(AirError::InvalidConfig(
                "transmit queue capacity must be non-zero",
            ));
        }
        Ok(Self {
            requests: VecDeque::new(),
            capacity,
        })
    }

    /// Enqueues a request.
    ///
    /// # Errors
    ///
    /// Returns [`AirError::QueueFull`] when at capacity.
    pub fn push(&mut self, request: TransmitRequest) -> Result<(), AirError> {
        if self.requests.len() >= self.capacity {
            return Err(AirError::QueueFull);
        }
        self.requests.push_back(request);
        Ok(())
    }

    /// Pops the oldest request.
    pub fn pop(&mut self) -> Option<TransmitRequest> {
        self.requests.pop_front()
    }

    /// Returns pending request count.
    #[must_use]
    pub fn len(&self) -> usize {
        self.requests.len()
    }

    /// Returns whether the queue is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.requests.is_empty()
    }

    /// Clears all pending requests and returns the dropped count.
    pub fn clear(&mut self) -> usize {
        let dropped = self.requests.len();
        self.requests.clear();
        dropped
    }
}

/// Air controller combining a transmit queue, audit log, and regulatory ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AirController {
    /// Regulatory ledger.
    ledger: AirtimeLedger,
    /// Pending transmit queue.
    queue: TransmitQueue,
    /// Audit log.
    audit: Vec<AuditEvent>,
}

impl AirController {
    /// Creates an air controller.
    ///
    /// # Errors
    ///
    /// Returns config errors for an invalid queue capacity.
    pub fn new(ledger: AirtimeLedger, queue_capacity: usize) -> Result<Self, AirError> {
        Ok(Self {
            ledger,
            queue: TransmitQueue::new(queue_capacity)?,
            audit: Vec::new(),
        })
    }

    /// Returns the regulatory ledger.
    #[must_use]
    pub const fn ledger(&self) -> &AirtimeLedger {
        &self.ledger
    }

    /// Returns a mutable ledger reference for delivery/energy accounting.
    pub const fn ledger_mut(&mut self) -> &mut AirtimeLedger {
        &mut self.ledger
    }

    /// Returns the ledger audit snapshot.
    #[must_use]
    pub fn ledger_snapshot(&self) -> LedgerSnapshot {
        self.ledger.snapshot()
    }

    /// Returns recorded audit events.
    #[must_use]
    pub fn audit_events(&self) -> &[AuditEvent] {
        &self.audit
    }

    /// Returns pending queue length.
    #[must_use]
    pub fn queue_len(&self) -> usize {
        self.queue.len()
    }

    /// Enqueues a transmit request and records an audit event.
    ///
    /// # Errors
    ///
    /// Returns [`AirError::QueueFull`] when the queue is full.
    pub fn enqueue(&mut self, request: TransmitRequest, now_ms: u64) -> Result<(), AirError> {
        let frame_bytes = request.frame_bytes;
        self.queue.push(request)?;
        self.audit.push(AuditEvent::Enqueued {
            at_ms: now_ms,
            frame_bytes,
        });
        Ok(())
    }

    /// Plans and transmits the oldest queued request.
    ///
    /// # Errors
    ///
    /// Returns the typed ledger refusal error after recording it in the audit log.
    pub fn transmit_next(&mut self, now_ms: u64) -> Result<Option<TxReceipt>, AirError> {
        let Some(request) = self.queue.pop() else {
            return Ok(None);
        };
        match self.ledger.transmit(&request, now_ms) {
            Ok(receipt) => {
                self.audit.push(AuditEvent::Transmitted {
                    at_ms: now_ms,
                    sequence: receipt.sequence,
                });
                Ok(Some(receipt))
            }
            Err(error) => {
                self.audit.push(AuditEvent::Refused {
                    at_ms: now_ms,
                    error: error.clone(),
                });
                Err(error)
            }
        }
    }

    /// Emergency stop: clears the transmit queue and records an audit event,
    /// while preserving the regulatory ledger and its audit history.
    pub fn emergency_stop(&mut self, now_ms: u64) -> usize {
        let dropped = self.queue.clear();
        self.audit.push(AuditEvent::EmergencyStop {
            at_ms: now_ms,
            dropped,
        });
        dropped
    }
}
