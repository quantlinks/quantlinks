// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Envelope/suite transcript pinning and downgrade-state visibility.
#![allow(
    clippy::shadow_reuse,
    clippy::shadow_unrelated,
    reason = "sequential decoder cursor bindings"
)]

use net_crypto::SuiteId;

use crate::envelope::Envelope;
use crate::error::EnvelopeError;

/// Visibility state for transport security posture.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecurityState {
    /// Envelope and suite are both fully post-quantum on the wire.
    FullyPostQuantum {
        /// Pinned envelope.
        envelope: Envelope,
        /// Pinned suite.
        suite: SuiteId,
    },
    /// Classical transport carrying post-quantum end-to-end payloads.
    ClassicalTransportPqEndToEnd {
        /// Pinned envelope.
        envelope: Envelope,
        /// Pinned end-to-end suite.
        suite: SuiteId,
    },
}

/// Policy expectations bound into a session transcript.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranscriptPolicy {
    /// Minimum acceptable envelope; lower envelopes are downgrade failures.
    pub required_envelope: Envelope,
    /// Minimum acceptable suite.
    pub suite_floor: SuiteId,
    /// Allowed suites; empty means any suite at or above the floor.
    pub allowed_suites: Vec<SuiteId>,
    /// Whether a classical-transport/PQ-end-to-end session is permitted.
    pub allow_classical_transport_pq: bool,
}

impl TranscriptPolicy {
    /// Returns whether a suite is permitted by this policy.
    #[must_use]
    pub fn allows_suite(&self, suite: SuiteId) -> bool {
        suite >= self.suite_floor
            && (self.allowed_suites.is_empty() || self.allowed_suites.contains(&suite))
    }
}

/// Negotiated envelope and suite pinned into a session transcript.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NegotiatedTranscript {
    /// Selected operating envelope.
    envelope: Envelope,
    /// Selected cryptographic suite.
    suite: SuiteId,
    /// Suite floor at negotiation time.
    suite_floor: SuiteId,
    /// Allowed suites at negotiation time.
    allowed_suites: Vec<SuiteId>,
    /// Explicit classical transport with PQ end-to-end payload state.
    classical_transport: bool,
}

impl NegotiatedTranscript {
    /// Negotiates and validates pinned parameters against a policy.
    ///
    /// # Errors
    ///
    /// Returns [`EnvelopeError::Downgrade`] if the envelope, suite, or
    /// transport mode violates the policy.
    pub fn negotiate(
        envelope: Envelope,
        suite: SuiteId,
        policy: &TranscriptPolicy,
        classical_transport: bool,
    ) -> Result<Self, EnvelopeError> {
        if envelope < policy.required_envelope {
            return Err(EnvelopeError::Downgrade(
                "envelope below required policy envelope",
            ));
        }
        if !policy.allows_suite(suite) {
            return Err(EnvelopeError::Downgrade(
                "suite below floor or not allowed by policy",
            ));
        }
        if classical_transport && !policy.allow_classical_transport_pq {
            return Err(EnvelopeError::Downgrade(
                "classical transport not permitted by policy",
            ));
        }
        Ok(Self {
            envelope,
            suite,
            suite_floor: policy.suite_floor,
            allowed_suites: policy.allowed_suites.clone(),
            classical_transport,
        })
    }

    /// Returns the pinned envelope.
    #[must_use]
    pub const fn envelope(&self) -> Envelope {
        self.envelope
    }

    /// Returns the pinned suite.
    #[must_use]
    pub const fn suite(&self) -> SuiteId {
        self.suite
    }

    /// Returns the pinned suite floor.
    #[must_use]
    pub const fn suite_floor(&self) -> SuiteId {
        self.suite_floor
    }

    /// Returns whether classical transport is explicitly in use.
    #[must_use]
    pub const fn is_classical_transport(&self) -> bool {
        self.classical_transport
    }

    /// Returns the explicit security posture for UI/status display.
    #[must_use]
    pub const fn security_state(&self) -> SecurityState {
        if self.classical_transport {
            SecurityState::ClassicalTransportPqEndToEnd {
                envelope: self.envelope,
                suite: self.suite,
            }
        } else {
            SecurityState::FullyPostQuantum {
                envelope: self.envelope,
                suite: self.suite,
            }
        }
    }

    /// Re-checks pinned parameters against the current policy (no silent downgrade).
    ///
    /// # Errors
    ///
    /// Returns [`EnvelopeError::Downgrade`] if the transcript is weaker than
    /// the supplied policy.
    pub fn verify_against(&self, policy: &TranscriptPolicy) -> Result<(), EnvelopeError> {
        if self.envelope < policy.required_envelope {
            return Err(EnvelopeError::Downgrade(
                "pinned envelope below policy envelope",
            ));
        }
        if self.suite < policy.suite_floor || !policy.allows_suite(self.suite) {
            return Err(EnvelopeError::Downgrade("pinned suite below policy floor"));
        }
        if self.suite_floor < policy.suite_floor {
            return Err(EnvelopeError::Downgrade(
                "transcript suite floor below policy floor",
            ));
        }
        if self.classical_transport && !policy.allow_classical_transport_pq {
            return Err(EnvelopeError::Downgrade(
                "classical transport not permitted by current policy",
            ));
        }
        Ok(())
    }

    /// Encodes the transcript binding canonically.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"quantlinks.transcript.v1");
        out.push(match self.envelope {
            Envelope::E0 => 0,
            Envelope::E1 => 1,
            Envelope::E2 => 2,
            Envelope::E3 => 3,
        });
        out.extend_from_slice(&self.suite.get().to_be_bytes());
        out.extend_from_slice(&self.suite_floor.get().to_be_bytes());
        let count = u16::try_from(self.allowed_suites.len()).unwrap_or(u16::MAX);
        out.extend_from_slice(&count.to_be_bytes());
        for suite in &self.allowed_suites {
            out.extend_from_slice(&suite.get().to_be_bytes());
        }
        out.push(u8::from(self.classical_transport));
        out
    }

    /// Decodes a transcript binding strictly.
    ///
    /// # Errors
    ///
    /// Returns [`EnvelopeError::Encoding`] for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, EnvelopeError> {
        let mut rest = bytes;
        let prefix = b"quantlinks.transcript.v1";
        let (head, tail) = rest
            .split_at_checked(prefix.len())
            .ok_or(EnvelopeError::Encoding("truncated transcript"))?;
        if head != prefix {
            return Err(EnvelopeError::Encoding("bad transcript domain"));
        }
        rest = tail;
        let (env_byte, tail) = rest
            .split_first()
            .ok_or(EnvelopeError::Encoding("missing envelope"))?;
        rest = tail;
        let envelope = match env_byte {
            0 => Envelope::E0,
            1 => Envelope::E1,
            2 => Envelope::E2,
            3 => Envelope::E3,
            _ => return Err(EnvelopeError::Encoding("unknown envelope")),
        };
        let (suite_raw, tail) = rest
            .split_at_checked(2)
            .ok_or(EnvelopeError::Encoding("truncated suite"))?;
        let suite_bytes: [u8; 2] = suite_raw
            .try_into()
            .map_err(|_| EnvelopeError::Encoding("truncated suite"))?;
        rest = tail;
        let (floor_raw, tail) = rest
            .split_at_checked(2)
            .ok_or(EnvelopeError::Encoding("truncated suite floor"))?;
        let floor_bytes: [u8; 2] = floor_raw
            .try_into()
            .map_err(|_| EnvelopeError::Encoding("truncated suite floor"))?;
        rest = tail;
        let (count_raw, tail) = rest
            .split_at_checked(2)
            .ok_or(EnvelopeError::Encoding("truncated suite count"))?;
        let count_bytes: [u8; 2] = count_raw
            .try_into()
            .map_err(|_| EnvelopeError::Encoding("truncated suite count"))?;
        rest = tail;
        let count = usize::from(u16::from_be_bytes(count_bytes));
        let mut allowed_suites = Vec::with_capacity(count);
        for _ in 0..count {
            let (raw, tail) = rest
                .split_at_checked(2)
                .ok_or(EnvelopeError::Encoding("truncated allowed suite"))?;
            let pair: [u8; 2] = raw
                .try_into()
                .map_err(|_| EnvelopeError::Encoding("truncated allowed suite"))?;
            allowed_suites.push(SuiteId::from_u16(u16::from_be_bytes(pair)));
            rest = tail;
        }
        let (classical, rest) = rest
            .split_first()
            .ok_or(EnvelopeError::Encoding("missing transport flag"))?;
        if !rest.is_empty() {
            return Err(EnvelopeError::Encoding("trailing transcript bytes"));
        }
        let classical_transport = match classical {
            0 => false,
            1 => true,
            _ => return Err(EnvelopeError::Encoding("invalid transport flag")),
        };
        Ok(Self {
            envelope,
            suite: SuiteId::from_u16(u16::from_be_bytes(suite_bytes)),
            suite_floor: SuiteId::from_u16(u16::from_be_bytes(floor_bytes)),
            allowed_suites,
            classical_transport,
        })
    }
}
