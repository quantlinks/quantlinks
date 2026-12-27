// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic sans-io session engine: handshake, resumption, migration,
//! capability binding, 0-RTT guards, and qlog event generation.

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

use net_auth::{Delegation, InvocationBinding, RevocationState, TimeConfidence, verify_chain};
use net_crypto::{SuiteId, VerifyingKey};
use net_envelope::{Envelope, HardCutoff, NegotiatedTranscript, TranscriptPolicy, enforce_cutoff};

/// Maximum retained 0-RTT replay nonces per session.
const MAX_REPLAY_NONCES: usize = 1_024;
/// Maximum retained qlog events per session.
const MAX_SESSION_EVENTS: usize = 1_024;

use crate::alpn::Plane;
use crate::auth::{BoundCapability, SessionAuthMode};
use crate::config::SessionConfig;
use crate::control::negotiate_versions;
use crate::error::TransportError;
use crate::qlog::{QlogEvent, auth_mode_name};

/// Maximum encoded PQ handshake authentication material (key + signature bytes).
pub const PQ_AUTH_MATERIAL_BYTES: u64 = 7_219;
/// RFC 9000 §8.1 anti-amplification factor.
pub const ANTI_AMPLIFICATION_FACTOR: u64 = 3;

/// Sans-io path identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PathId(u32);

impl PathId {
    /// Creates a path identifier.
    #[must_use]
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// Returns the raw identifier.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// Session lifecycle phase.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionPhase {
    /// No handshake started.
    Idle,
    /// Handshake negotiation in progress.
    Handshaking,
    /// Fresh handshake completed.
    Established,
    /// Resumed from a ticket.
    Resumed,
    /// Session closed or failed.
    Closed,
}

/// Resumption ticket bound to a peer and protocol version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumptionTicket {
    /// Peer verifying key.
    peer: VerifyingKey,
    /// Protocol version.
    version: u32,
    /// Opaque ticket identifier derived from exporter hash.
    ticket_id: [u8; 16],
}

impl ResumptionTicket {
    /// Returns the peer key bound to this ticket.
    #[must_use]
    pub const fn peer(&self) -> &VerifyingKey {
        &self.peer
    }

    /// Returns the protocol version.
    #[must_use]
    pub const fn version(&self) -> u32 {
        self.version
    }

    /// Returns the opaque ticket identifier.
    #[must_use]
    pub const fn ticket_id(&self) -> &[u8; 16] {
        &self.ticket_id
    }
}

/// Operations classified for 0-RTT early-data admission.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZeroRttOperation {
    /// Idempotent verified blob range request.
    BlobRangeRequest {
        /// Requested offset.
        offset: u64,
        /// Requested length.
        length: u64,
    },
    /// Capability invocation (forbidden in 0-RTT).
    CapabilityInvocation,
    /// CRDT mutation (forbidden in 0-RTT).
    CrdtMutation,
    /// Chat send (forbidden in 0-RTT).
    ChatSend,
    /// Resolver update (forbidden in 0-RTT).
    ResolverUpdate,
    /// Any control-plane mutation (forbidden in 0-RTT).
    ControlMutation,
}

/// Result of beginning a handshake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandshakePlan {
    /// Negotiated protocol version.
    pub version: u32,
    /// Whether resumption is preferred.
    pub prefer_resumption: bool,
    /// Whether certificate compression hook is enabled.
    pub certificate_compression: bool,
    /// Expected PQ authentication material bytes.
    pub pq_auth_material_bytes: u64,
}

/// Deterministic sans-io session engine.
#[derive(Debug)]
pub struct SessionEngine {
    /// Session policy/config.
    config: SessionConfig,
    /// Lifecycle phase.
    phase: SessionPhase,
    /// Active path id.
    active_path: Option<PathId>,
    /// Known paths.
    paths: BTreeSet<PathId>,
    /// Authenticated peer key.
    peer: Option<VerifyingKey>,
    /// Negotiated transcript binding.
    transcript: Option<NegotiatedTranscript>,
    /// Negotiated protocol version.
    version: Option<u32>,
    /// Selected plane.
    plane: Option<Plane>,
    /// Exporter/transcript hash.
    exporter_binding: Option<[u8; 48]>,
    /// Bound capability (only valid on its bound path).
    capability: Option<BoundCapability>,
    /// Accepted 0-RTT nonces.
    replay_cache: BTreeSet<[u8; 16]>,
    /// Bytes received in client initial flight.
    client_flight_bytes: u64,
    /// Bytes sent in server flight.
    server_flight_bytes: u64,
    /// Recorded qlog-style events.
    events: Vec<QlogEvent>,
}

impl SessionEngine {
    /// Creates a new session engine in the Idle phase.
    ///
    /// # Errors
    ///
    /// Returns policy validation errors.
    pub fn new(config: SessionConfig) -> Result<Self, TransportError> {
        config.validate()?;
        Ok(Self {
            config,
            phase: SessionPhase::Idle,
            active_path: None,
            paths: BTreeSet::new(),
            peer: None,
            transcript: None,
            version: None,
            plane: None,
            exporter_binding: None,
            capability: None,
            replay_cache: BTreeSet::new(),
            client_flight_bytes: 0,
            server_flight_bytes: 0,
            events: Vec::new(),
        })
    }

    /// Returns the current session phase.
    #[must_use]
    pub const fn phase(&self) -> SessionPhase {
        self.phase
    }

    /// Returns the negotiated protocol version.
    #[must_use]
    pub const fn version(&self) -> Option<u32> {
        self.version
    }

    /// Returns the authenticated peer key.
    #[must_use]
    pub const fn peer(&self) -> Option<&VerifyingKey> {
        self.peer.as_ref()
    }

    /// Returns the negotiated transcript binding.
    #[must_use]
    pub const fn transcript(&self) -> Option<&NegotiatedTranscript> {
        self.transcript.as_ref()
    }

    /// Returns the active path.
    #[must_use]
    pub const fn active_path(&self) -> Option<PathId> {
        self.active_path
    }

    /// Returns recorded events.
    #[must_use]
    pub fn events(&self) -> &[QlogEvent] {
        &self.events
    }

    /// Returns whether a plane is allowed and selects it for ALPN.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::PlaneNotAllowed`] if policy denies the plane.
    pub fn select_plane(&mut self, plane: Plane) -> Result<&'static [u8], TransportError> {
        if !self.config.allows_plane(plane) {
            return Err(TransportError::PlaneNotAllowed);
        }
        self.plane = Some(plane);
        self.push_event(QlogEvent::PlaneSelected {
            plane: crate::qlog::plane_name(plane).into(),
        });
        Ok(plane.alpn())
    }

    /// Validates time confidence against the session uncertainty budget.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::TimeConfidenceInsufficient`] when the
    /// confidence interval is wider than allowed.
    pub const fn validate_time(&self, time: &TimeConfidence) -> Result<(), TransportError> {
        let width = time.latest().saturating_sub(time.earliest());
        if width > self.config.max_time_uncertainty_secs {
            return Err(TransportError::TimeConfidenceInsufficient);
        }
        Ok(())
    }

    /// Adds a path to the session.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::InvalidEncoding`] for duplicate path ids.
    pub fn add_path(&mut self, path_id: PathId) -> Result<(), TransportError> {
        if !self.paths.insert(path_id) {
            return Err(TransportError::InvalidEncoding("duplicate path id"));
        }
        if self.active_path.is_none() {
            self.active_path = Some(path_id);
        }
        self.push_event(QlogEvent::PathAdded {
            path_id: path_id.get(),
        });
        Ok(())
    }

    /// Begins a fresh handshake with version and auth-mode negotiation.
    ///
    /// # Errors
    ///
    /// Rejects E0, poor time confidence, envelope policy mismatches, version
    /// mismatches, and disallowed auth modes.
    pub fn begin_handshake(
        &mut self,
        time: &TimeConfidence,
        offered_min_version: u32,
        offered_max_version: u32,
        auth_mode: SessionAuthMode,
    ) -> Result<HandshakePlan, TransportError> {
        if self.config.envelope == Envelope::E0 {
            self.push_event(QlogEvent::SessionFailed {
                reason: "no handshake at E0".into(),
            });
            self.phase = SessionPhase::Closed;
            return Err(TransportError::NoHandshakeAtE0);
        }
        if enforce_cutoff(self.config.envelope, HardCutoff::QuicTransport).is_err() {
            return Err(TransportError::EnvelopeNotAllowed(
                "QUIC requires E1 or above",
            ));
        }
        if self.config.envelope < self.config.transcript_policy.required_envelope {
            return Err(TransportError::EnvelopeNotAllowed(
                "envelope below transcript policy requirement",
            ));
        }
        if self.phase != SessionPhase::Idle {
            return Err(TransportError::InvalidState("handshake already started"));
        }
        if let Err(error) = self.validate_time(time) {
            self.push_event(QlogEvent::SessionFailed {
                reason: "time confidence insufficient".into(),
            });
            self.phase = SessionPhase::Closed;
            return Err(error);
        }
        if !self.config.auth_policy.allows(auth_mode) {
            return Err(TransportError::AuthModeNotAllowed);
        }
        let version = negotiate_versions(
            self.config.min_protocol_version,
            self.config.max_protocol_version,
            offered_min_version,
            offered_max_version,
        )?;
        self.version = Some(version);
        self.phase = SessionPhase::Handshaking;
        let prefer_resumption = self.config.auth_policy.prefer_resumption
            && self.config.auth_policy.constrained_profile;
        let certificate_compression = self.config.auth_policy.certificate_compression;
        self.push_event(QlogEvent::HandshakeStarted {
            version,
            auth_mode: auth_mode_name(auth_mode).into(),
            prefer_resumption,
        });
        Ok(HandshakePlan {
            version,
            prefer_resumption,
            certificate_compression,
            pq_auth_material_bytes: PQ_AUTH_MATERIAL_BYTES,
        })
    }

    /// Records bytes received in a client initial flight.
    pub const fn record_client_flight_bytes(&mut self, bytes: u64) {
        self.client_flight_bytes = self.client_flight_bytes.saturating_add(bytes);
    }

    /// Authorizes a server flight under the 3x anti-amplification budget.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::AntiAmplificationBlocked`] if sending would
    /// exceed three times the received client bytes.
    pub const fn authorize_server_flight(
        &mut self,
        flight_bytes: u64,
    ) -> Result<(), TransportError> {
        let allowed = self
            .client_flight_bytes
            .saturating_mul(ANTI_AMPLIFICATION_FACTOR);
        let projected = self.server_flight_bytes.saturating_add(flight_bytes);
        if projected > allowed {
            return Err(TransportError::AntiAmplificationBlocked);
        }
        self.server_flight_bytes = projected;
        Ok(())
    }

    /// Completes a fresh handshake with peer authentication and suite binding.
    ///
    /// # Errors
    ///
    /// Rejects invalid phase, time confidence, suite floor/allowed-suite
    /// violations, envelope requirements, and missing active path.
    pub fn complete_handshake(
        &mut self,
        time: &TimeConfidence,
        peer: VerifyingKey,
        suite: SuiteId,
        exporter_binding: [u8; 48],
        classical_transport: bool,
    ) -> Result<(), TransportError> {
        if self.phase != SessionPhase::Handshaking {
            return Err(TransportError::InvalidState("no handshake in progress"));
        }
        self.validate_time(time)?;
        if self.active_path.is_none() {
            return Err(TransportError::InvalidState("no active path"));
        }
        let transcript = self
            .create_transcript(suite, classical_transport)
            .map_err(|_| TransportError::SuiteFloorRejected)?;
        let version = self
            .version
            .ok_or(TransportError::InvalidState("version negotiation missing"))?;
        self.peer = Some(peer);
        self.transcript = Some(transcript);
        self.exporter_binding = Some(exporter_binding);
        self.phase = SessionPhase::Established;
        self.capability = None;
        self.push_event(QlogEvent::HandshakeComplete {
            version,
            suite: suite.get(),
            resumed: false,
            classical_transport,
        });
        Ok(())
    }

    /// Negotiates the transcript binding through net-envelope policy checks.
    fn create_transcript(
        &self,
        suite: SuiteId,
        classical_transport: bool,
    ) -> Result<NegotiatedTranscript, TransportError> {
        let policy: &TranscriptPolicy = &self.config.transcript_policy;
        NegotiatedTranscript::negotiate(self.config.envelope, suite, policy, classical_transport)
            .map_err(|_| TransportError::SuiteFloorRejected)
    }

    /// Mints a resumption ticket from the current established session.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::InvalidState`] when not established.
    pub fn mint_resumption_ticket(&self) -> Result<ResumptionTicket, TransportError> {
        if !matches!(
            self.phase,
            SessionPhase::Established | SessionPhase::Resumed
        ) {
            return Err(TransportError::InvalidState("session not established"));
        }
        let peer = self
            .peer
            .clone()
            .ok_or(TransportError::InvalidState("no authenticated peer"))?;
        let version = self
            .version
            .ok_or(TransportError::InvalidState("no negotiated version"))?;
        let binding = self
            .exporter_binding
            .ok_or(TransportError::InvalidState("no exporter binding"))?;
        Ok(ResumptionTicket {
            peer,
            version,
            ticket_id: ticket_id_from_exporter(&binding)?,
        })
    }

    /// Resumes a session from a ticket, re-evaluating version/suite/time policy.
    ///
    /// Resumption clears any prior capability, forcing re-evaluation.
    ///
    /// # Errors
    ///
    /// Rejects mismatched tickets, invalid state, poor time confidence, and
    /// suite/envelope policy downgrades.
    pub fn resume(
        &mut self,
        time: &TimeConfidence,
        ticket: &ResumptionTicket,
        suite: SuiteId,
        exporter_binding: [u8; 48],
        classical_transport: bool,
    ) -> Result<(), TransportError> {
        if !matches!(self.phase, SessionPhase::Idle | SessionPhase::Closed) {
            return Err(TransportError::InvalidState("session already active"));
        }
        self.validate_time(time)?;
        if ticket.version < self.config.min_protocol_version
            || ticket.version > self.config.max_protocol_version
        {
            return Err(TransportError::InvalidResumptionTicket);
        }
        if ticket.ticket_id != ticket_id_from_exporter(&exporter_binding)? {
            return Err(TransportError::InvalidResumptionTicket);
        }
        let transcript = self
            .create_transcript(suite, classical_transport)
            .map_err(|_| TransportError::SuiteFloorRejected)?;
        self.peer = Some(ticket.peer.clone());
        self.version = Some(ticket.version);
        self.transcript = Some(transcript);
        self.exporter_binding = Some(exporter_binding);
        self.phase = SessionPhase::Resumed;
        self.capability = None;
        self.push_event(QlogEvent::HandshakeComplete {
            version: ticket.version,
            suite: suite.get(),
            resumed: true,
            classical_transport,
        });
        Ok(())
    }

    /// Migrates/switches the active path and clears any path-bound capability.
    ///
    /// # Errors
    ///
    /// Rejects unknown path or invalid state/time confidence.
    pub fn migrate_path(
        &mut self,
        time: &TimeConfidence,
        new_path: PathId,
    ) -> Result<(), TransportError> {
        if !matches!(
            self.phase,
            SessionPhase::Established | SessionPhase::Resumed
        ) {
            return Err(TransportError::InvalidState("session not established"));
        }
        self.validate_time(time)?;
        if !self.paths.contains(&new_path) {
            return Err(TransportError::UnknownPath);
        }
        let previous = self
            .active_path
            .ok_or(TransportError::InvalidState("no active path"))?;
        let capability_cleared = self.capability.take().is_some();
        if capability_cleared {
            self.push_event(QlogEvent::CapabilityCleared {
                reason: "path migration".into(),
            });
        }
        self.active_path = Some(new_path);
        self.push_event(QlogEvent::PathMigrated {
            from: previous.get(),
            to: new_path.get(),
            capability_cleared,
        });
        Ok(())
    }

    /// Binds a capability invocation to a path and session exporter hash.
    ///
    /// # Errors
    ///
    /// Rejects invalid state/time, wrong path/exporter, peer mismatch, or
    /// invalid invocation/delegation.
    pub fn bind_capability(
        &mut self,
        time: &TimeConfidence,
        invocation: InvocationBinding,
        chain: &[Delegation],
        revocations: &RevocationState,
        path_id: PathId,
        exporter_binding: &[u8; 48],
    ) -> Result<(), TransportError> {
        if !matches!(
            self.phase,
            SessionPhase::Established | SessionPhase::Resumed
        ) {
            return Err(TransportError::InvalidState("session not established"));
        }
        self.validate_time(time)?;
        if self.active_path != Some(path_id) || !self.paths.contains(&path_id) {
            return Err(TransportError::CapabilityNotBound);
        }
        let expected = self
            .exporter_binding
            .as_ref()
            .ok_or(TransportError::CapabilityNotBound)?;
        if expected != exporter_binding {
            return Err(TransportError::CapabilityRejected(
                "exporter binding mismatch",
            ));
        }
        let peer = self
            .peer
            .as_ref()
            .ok_or(TransportError::InvalidState("no authenticated peer"))?;
        if invocation.invoker().verifying_key() != peer {
            return Err(TransportError::CapabilityRejected(
                "invocation invoker is not the session peer",
            ));
        }
        let verified = verify_chain(chain, time, revocations).map_err(|_| {
            TransportError::CapabilityRejected("delegation chain verification failed")
        })?;
        let leaf = verified
            .leaf()
            .ok_or(TransportError::CapabilityRejected("delegation chain empty"))?;
        invocation
            .verify(leaf, exporter_binding, time)
            .map_err(|_| TransportError::CapabilityRejected("invocation verification failed"))?;
        let encoded = invocation
            .encode()
            .map_err(|_| TransportError::CapabilityRejected("invocation encoding failed"))?;
        self.enforce_max_chain_bytes(encoded.len())?;
        let ability = invocation.capability().ability_name();
        self.capability = Some(BoundCapability::new(path_id, invocation, *exporter_binding));
        self.push_event(QlogEvent::CapabilityBound {
            path_id: path_id.get(),
            ability: ability.into(),
        });
        Ok(())
    }

    /// Returns the capability binding only when queried for its bound path.
    #[must_use]
    pub fn capability_for_path(&self, path_id: PathId) -> Option<&InvocationBinding> {
        self.capability
            .as_ref()
            .filter(|bound| bound.path_id() == path_id)
            .map(BoundCapability::invocation)
    }

    /// Rejects an encoded capability chain that exceeds `AuthPolicy.max_chain_bytes`.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::ChainCapExceeded`] when a configured cap is exceeded.
    pub fn enforce_max_chain_bytes(&self, chain_bytes: usize) -> Result<(), TransportError> {
        if let Some(max_chain_bytes) = self.config.auth_policy.max_chain_bytes {
            let max = usize::try_from(max_chain_bytes).unwrap_or(usize::MAX);
            if chain_bytes > max {
                return Err(TransportError::ChainCapExceeded);
            }
        }
        Ok(())
    }

    /// Clears any bound capability explicitly.
    pub fn clear_capability(&mut self, reason: &str) {
        if self.capability.take().is_some() {
            self.push_event(QlogEvent::CapabilityCleared {
                reason: String::from(reason),
            });
        }
    }

    /// Evaluates 0-RTT early-data admission for an operation and nonce.
    ///
    /// Only idempotent blob range requests are allowed, only on E2+, only when
    /// policy enables 0-RTT, and never on Profile C/anonymous sessions.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::ZeroRttForbidden`], [`TransportError::ReplayDetected`],
    /// [`TransportError::TimeConfidenceInsufficient`], or state errors.
    pub fn check_0rtt(
        &mut self,
        time: &TimeConfidence,
        operation: &ZeroRttOperation,
        nonce: [u8; 16],
    ) -> Result<(), TransportError> {
        if !matches!(
            self.phase,
            SessionPhase::Established | SessionPhase::Resumed
        ) {
            return Err(TransportError::InvalidState("session not established"));
        }
        if let Err(error) = self.validate_time(time) {
            self.push_event(QlogEvent::ZeroRttRejected {
                reason: "time confidence insufficient".into(),
            });
            return Err(error);
        }
        if !self.config.allow_0rtt {
            self.push_event(QlogEvent::ZeroRttRejected {
                reason: "disabled by policy".into(),
            });
            return Err(TransportError::ZeroRttForbidden("disabled by policy"));
        }
        if self.config.profile_anonymous {
            self.push_event(QlogEvent::ZeroRttRejected {
                reason: "Profile C".into(),
            });
            return Err(TransportError::ZeroRttForbidden("Profile C disables 0-RTT"));
        }
        if self.config.envelope < Envelope::E2 {
            self.push_event(QlogEvent::ZeroRttRejected {
                reason: "envelope below E2".into(),
            });
            return Err(TransportError::ZeroRttForbidden(
                "0-RTT requires E2 or above",
            ));
        }
        let (offset, length) = match operation {
            ZeroRttOperation::BlobRangeRequest { offset, length } => (*offset, *length),
            other => {
                let reason = match other {
                    ZeroRttOperation::CapabilityInvocation => "capability invocation",
                    ZeroRttOperation::CrdtMutation => "CRDT mutation",
                    ZeroRttOperation::ChatSend => "chat send",
                    ZeroRttOperation::ResolverUpdate => "resolver update",
                    ZeroRttOperation::ControlMutation => "control mutation",
                    ZeroRttOperation::BlobRangeRequest { .. } => "blob range",
                };
                self.push_event(QlogEvent::ZeroRttRejected {
                    reason: reason.into(),
                });
                return Err(TransportError::ZeroRttForbidden("operation not idempotent"));
            }
        };
        if self.replay_cache.contains(&nonce) {
            self.push_event(QlogEvent::ZeroRttRejected {
                reason: "replay nonce".into(),
            });
            return Err(TransportError::ReplayDetected);
        }
        if self.replay_cache.len() >= MAX_REPLAY_NONCES {
            self.push_event(QlogEvent::ZeroRttRejected {
                reason: "replay cache full".into(),
            });
            return Err(TransportError::ZeroRttForbidden("0-RTT replay cache full"));
        }
        let _inserted = self.replay_cache.insert(nonce);
        self.push_event(QlogEvent::ZeroRttAccepted {
            nonce: hex16(nonce),
            offset,
            length,
        });
        Ok(())
    }

    /// Appends a qlog event, dropping the oldest entry when the log is full.
    fn push_event(&mut self, event: QlogEvent) {
        if self.events.len() >= MAX_SESSION_EVENTS {
            let _dropped = self.events.remove(0);
        }
        self.events.push(event);
    }
}

/// Derives the opaque resumption ticket identifier from an exporter binding.
fn ticket_id_from_exporter(exporter_binding: &[u8; 48]) -> Result<[u8; 16], TransportError> {
    let digest = net_crypto::hash::sha384(exporter_binding)
        .map_err(|_| TransportError::InvalidEncoding("exporter hash failed"))?;
    digest
        .get(..16)
        .ok_or(TransportError::InvalidEncoding("exporter digest too short"))?
        .try_into()
        .map_err(|_| TransportError::InvalidEncoding("exporter digest too short"))
}

/// Formats a 16-byte nonce as lowercase hex.
fn hex16(bytes: [u8; 16]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(32);
    for byte in bytes {
        let high = usize::from(byte.wrapping_shr(4));
        let low = usize::from(byte & 0x0f);
        if let (Some(h), Some(l)) = (HEX.get(high), HEX.get(low)) {
            out.push(char::from(*h));
            out.push(char::from(*l));
        }
    }
    out
}
