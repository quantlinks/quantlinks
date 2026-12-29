// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Application relay endpoints, their limits, frames, and end reasons.
//!
//! The owner approves each endpoint with a signed command. The application
//! named there hosts it and accepts several callers at once. Nodes forward
//! opaque frames under credit-based flow control, and [`secure`] encrypts
//! those frames end to end between the two applications.

#![allow(
    clippy::new_ret_no_self,
    clippy::shadow_same,
    clippy::redundant_pub_crate,
    clippy::suspicious_operation_groupings,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::integer_division_remainder_used,
    clippy::integer_division,
    reason = "offsets and counters are bounded by validated relay limits"
)]

mod client;
pub(crate) mod hub;
pub mod link;
pub mod path;
pub mod secure;

use std::collections::BTreeSet;
use std::io::{Read, Write};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

pub use client::{
    ConnectOptions, Polled, RelayEvent, RelayListener, RelayReceiver, RelaySender, RelayStream,
};
pub use hub::{RelayHub, RouteProbe};
pub use path::{PathReport, PathRequirements};

use crate::error::AccessError;
use crate::identity::is_digest;

/// Smallest and largest permitted data frame.
pub const FRAME_RANGE: (u32, u32) = (2048, 64 * 1024);
/// Smallest and largest permitted flow-control window.
pub const WINDOW_RANGE: (u32, u32) = (64 * 1024, 1024 * 1024);
/// Minimum credit charged for one data frame.
pub const MIN_FRAME_COST: u32 = 512;
/// Most endpoints one node approves.
pub const MAX_ENDPOINTS: usize = 64;
/// Most mesh peers one node shares endpoints with.
pub const MAX_PEERS: usize = 64;
/// Longest endpoint name accepted by an application endpoint.
pub const MAX_NAME: usize = 64;
const MAX_CONTROL: usize = 32 * 1024;
const MAX_NOTICE: usize = crate::protocol::MAX_CONTROL_FRAME;

fn invalid(message: &str) -> AccessError {
    AccessError::Invalid(message.into())
}

fn malformed() -> AccessError {
    AccessError::Encoding("malformed relay frame".into())
}

/// Credit charged for a data frame of `length` bytes.
#[must_use]
pub fn frame_cost(length: usize) -> u32 {
    u32::try_from(length)
        .unwrap_or(u32::MAX)
        .max(MIN_FRAME_COST)
}

/// Checks an application endpoint name.
pub fn validate_name(name: &str) -> Result<(), AccessError> {
    crate::stream::validate_service_id(name)?;
    if name.len() > MAX_NAME || name.contains('@') {
        return Err(invalid(
            "application endpoints have at most 64 bytes and no '@'",
        ));
    }
    Ok(())
}

/// Checks a mesh endpoint named in relay policy or targets.
pub fn validate_node(node: &str) -> Result<(), AccessError> {
    if node.is_empty()
        || node.len() > 48
        || !node
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return Err(invalid("invalid mesh endpoint"));
    }
    Ok(())
}

/// Resource a grant must cover to reach `service_id` on `node`.
pub fn target_resource(
    service_id: &str,
    node: Option<&str>,
) -> Result<crate::ResourceId, AccessError> {
    validate_name(service_id)?;
    match node {
        None => crate::stream::service_resource_id(service_id),
        Some(node) => {
            validate_node(node)?;
            crate::ResourceId::new(format!("service:{service_id}@{node}"))
        }
    }
}

/// Bounded class of interactive traffic an endpoint carries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum ServiceType {
    /// Unspecified interactive traffic.
    #[default]
    Generic,
    /// Chat and other short messages.
    Messages,
    /// Commands and their replies.
    Control,
    /// Live audio or video.
    LiveMedia,
}

impl ServiceType {
    /// Limits used when the owner states none.
    #[must_use]
    pub const fn defaults(self) -> RelayLimits {
        let (max_clients, max_frame_bytes, window_bytes, idle_secs) = match self {
            Self::Generic => (8, 16 * 1024, 256 * 1024, 120),
            Self::Messages => (16, 8 * 1024, 64 * 1024, 600),
            Self::Control => (4, 4 * 1024, 64 * 1024, 60),
            Self::LiveMedia => (8, 8 * 1024, 128 * 1024, 30),
        };
        RelayLimits {
            max_clients,
            max_frame_bytes,
            window_bytes,
            idle_secs,
            lifetime_secs: 3600,
        }
    }

    /// Largest window and longest idle time this type allows.
    const fn ceiling(self) -> (u32, u32) {
        match self {
            Self::Generic => (1024 * 1024, 3600),
            Self::Messages => (256 * 1024, 3600),
            Self::Control => (128 * 1024, 600),
            Self::LiveMedia => (512 * 1024, 120),
        }
    }
}

/// Per-endpoint and per-stream bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RelayLimits {
    /// Simultaneous streams on this endpoint.
    pub max_clients: u16,
    /// Largest data frame.
    pub max_frame_bytes: u32,
    /// Bytes in flight per direction before the receiver returns credit.
    pub window_bytes: u32,
    /// A stream carrying nothing for this long ends.
    pub idle_secs: u32,
    /// A stream ends after this long regardless of traffic.
    pub lifetime_secs: u32,
}

impl RelayLimits {
    /// Checks every bound for `kind`.
    pub fn validate(&self, kind: ServiceType) -> Result<(), AccessError> {
        let (window, idle) = kind.ceiling();
        if !(1..=64).contains(&self.max_clients)
            || !(FRAME_RANGE.0..=FRAME_RANGE.1).contains(&self.max_frame_bytes)
            || !(WINDOW_RANGE.0..=window).contains(&self.window_bytes)
            || self.max_frame_bytes > self.window_bytes / 2
            || !(1..=idle).contains(&self.idle_secs)
            || !(1..=86_400).contains(&self.lifetime_secs)
        {
            return Err(invalid("relay limits are outside the permitted range"));
        }
        Ok(())
    }
}

/// One owner-approved application endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ApplicationEndpoint {
    /// Endpoint name, unique on the node.
    pub service_id: String,
    /// Identifier of the only application key that may host it.
    pub host: String,
    /// Declared traffic class.
    #[serde(default)]
    pub kind: ServiceType,
    /// Bounds; the defaults of `kind` apply when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<RelayLimits>,
    /// Whether approved mesh peers may call it.
    #[serde(default)]
    pub shared: bool,
}

impl ApplicationEndpoint {
    /// Effective bounds.
    #[must_use]
    pub fn bounds(&self) -> RelayLimits {
        self.limits.unwrap_or_else(|| self.kind.defaults())
    }

    fn validate(&self) -> Result<(), AccessError> {
        validate_name(&self.service_id)?;
        if !is_digest(&self.host) {
            return Err(invalid("endpoint host must be a key identifier"));
        }
        self.bounds().validate(self.kind)
    }
}

/// Owner-approved relay configuration. The default approves nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct RelayPolicy {
    /// Endpoints hosted on this node.
    pub endpoints: Vec<ApplicationEndpoint>,
    /// Mesh nodes this node exchanges streams with in either direction.
    pub peers: BTreeSet<String>,
}

impl RelayPolicy {
    /// Checks sizes, names, and uniqueness.
    pub fn validate(&self) -> Result<(), AccessError> {
        if self.endpoints.len() > MAX_ENDPOINTS || self.peers.len() > MAX_PEERS {
            return Err(invalid("relay policy is too long"));
        }
        let mut seen = BTreeSet::new();
        for endpoint in &self.endpoints {
            endpoint.validate()?;
            if !seen.insert(&endpoint.service_id) {
                return Err(invalid("duplicate application endpoint"));
            }
        }
        self.peers.iter().try_for_each(|peer| validate_node(peer))
    }

    /// Finds an approved endpoint.
    #[must_use]
    pub fn endpoint(&self, service_id: &str) -> Option<&ApplicationEndpoint> {
        self.endpoints
            .iter()
            .find(|endpoint| endpoint.service_id == service_id)
    }
}

/// Why a stream ended or could not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum EndReason {
    /// One side closed it in an orderly way.
    Closed,
    /// The endpoint is not being hosted.
    Unavailable,
    /// A concurrency bound is reached.
    Busy,
    /// The host declined the call.
    Declined,
    /// Establishment took too long.
    TimedOut,
    /// No traffic within the idle limit.
    Idle,
    /// The stream or a grant reached the end of its lifetime.
    Expired,
    /// A side went away without closing.
    Disconnected,
    /// The other side lost its authorization.
    Revoked,
    /// The owner withdrew approval for the endpoint or peer.
    Withdrawn,
    /// A side broke the framing or flow-control rules.
    Violation,
    /// No interactive path leads to the target node.
    NoPath,
    /// The path cannot meet the declared requirements.
    Unsuitable,
    /// The carrying path was lost.
    PathLost,
}

impl EndReason {
    const ALL: [Self; 14] = [
        Self::Closed,
        Self::Unavailable,
        Self::Busy,
        Self::Declined,
        Self::TimedOut,
        Self::Idle,
        Self::Expired,
        Self::Disconnected,
        Self::Revoked,
        Self::Withdrawn,
        Self::Violation,
        Self::NoPath,
        Self::Unsuitable,
        Self::PathLost,
    ];

    pub(crate) const fn code(self) -> u8 {
        self as u8
    }

    pub(crate) fn from_code(code: u8) -> Result<Self, AccessError> {
        Self::ALL
            .get(usize::from(code))
            .copied()
            .ok_or_else(malformed)
    }

    const fn text(self) -> &'static str {
        match self {
            Self::Closed => "stream closed",
            Self::Unavailable => "application endpoint is not hosted",
            Self::Busy => "too many streams",
            Self::Declined => "the host declined the stream",
            Self::TimedOut => "stream establishment timed out",
            Self::Idle => "stream was idle too long",
            Self::Expired => "stream expired",
            Self::Disconnected => "the other side disconnected",
            Self::Revoked => "the other side's authorization was revoked",
            Self::Withdrawn => "the owner withdrew approval for this endpoint",
            Self::Violation => "stream violated the relay rules",
            Self::NoPath => "no interactive path to that node",
            Self::Unsuitable => "the path does not meet the declared requirements",
            Self::PathLost => "the path carrying the stream was lost",
        }
    }
}

impl core::fmt::Display for EndReason {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(self.text())
    }
}

impl From<EndReason> for AccessError {
    fn from(reason: EndReason) -> Self {
        Self::Relay(reason)
    }
}

/// Requests under the `application-relay` capability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "op", rename_all = "kebab-case", deny_unknown_fields)]
pub enum RelayRequest {
    /// Lists approved endpoints this grant may use.
    List,
    /// Asks for the listener channel of an endpoint.
    Host {
        /// Endpoint name.
        service_id: String,
    },
    /// Asks for the channel of one announced call.
    Accept {
        /// Endpoint name.
        service_id: String,
        /// Announced call.
        call: String,
    },
    /// Refuses one announced call.
    Decline {
        /// Endpoint name.
        service_id: String,
        /// Announced call.
        call: String,
    },
    /// Asks for a channel to an endpoint.
    Open {
        /// Endpoint name.
        service_id: String,
        /// Mesh node hosting it; absent for this node.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        node: Option<String>,
        /// Conditions the path must meet.
        #[serde(default)]
        requires: PathRequirements,
    },
    /// Reports the path an open would take now.
    Probe {
        /// Endpoint name.
        service_id: String,
        /// Mesh node hosting it; absent for this node.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        node: Option<String>,
    },
}

/// One endpoint visible to a caller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EndpointInfo {
    /// Approved configuration.
    pub endpoint: ApplicationEndpoint,
    /// Whether the host is listening now.
    pub hosted: bool,
    /// Streams in progress.
    pub active: u16,
}

/// Replies other than a stream ticket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "result", rename_all = "kebab-case")]
pub enum RelayReply {
    /// Visible endpoints.
    Endpoints {
        /// Entries.
        endpoints: Vec<EndpointInfo>,
    },
    /// Current path.
    Path {
        /// Report.
        path: Box<PathReport>,
    },
    /// The call was refused by its host.
    Declined,
    /// The request cannot be served. Nothing was stored for later.
    Refused {
        /// Cause.
        reason: EndReason,
    },
}

/// What both applications learn when a stream is established.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Established {
    /// Random identifier shared by both ends.
    pub call: String,
    /// Endpoint name.
    pub service_id: String,
    /// Traffic class.
    pub kind: ServiceType,
    /// Bounds.
    pub limits: RelayLimits,
    /// Caller key identifier claimed by the nodes.
    pub caller: String,
    /// Host key identifier claimed by the nodes.
    pub host: String,
    /// Path from caller to host.
    pub path: PathReport,
}

impl Established {
    pub(crate) fn validate(&self) -> Result<(), AccessError> {
        validate_name(&self.service_id)?;
        self.limits.validate(self.kind)?;
        self.path.validate()?;
        if !is_call(&self.call) || !is_digest(&self.caller) || !is_digest(&self.host) {
            return Err(malformed());
        }
        Ok(())
    }
}

pub(crate) fn is_call(text: &str) -> bool {
    text.len() == 32
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// A call waiting for its host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct IncomingCall {
    /// Identifier to accept or decline.
    pub call: String,
    /// Caller key identifier claimed by the nodes.
    pub caller: String,
    /// Mesh node the call came through.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
}

/// First frame of a stream crossing a mesh link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct LinkCall {
    /// Endpoint on the receiving node.
    pub service_id: String,
    /// Caller key identifier.
    pub caller: String,
    /// Leg between the caller and the sending node.
    pub leg: path::PathLeg,
}

/// One relay frame: a `u32` length, a tag byte, and a body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelayFrame {
    /// Opaque payload for the other end.
    Data(Vec<u8>),
    /// Returns credit for consumed payload.
    Credit(u32),
    /// Last frame.
    End(EndReason),
    /// The stream is established.
    Ready(Box<Established>),
    /// The path changed.
    Path(Box<PathReport>),
    /// The host's listener is active.
    Listening(Box<ApplicationEndpoint>),
    /// A call arrived for the host.
    Incoming(IncomingCall),
    /// Signed revocation notice, encoded as JSON.
    Notice(Vec<u8>),
    /// Opens a stream on another node.
    Call(Box<LinkCall>),
}

fn json<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, AccessError> {
    serde_json::from_slice(bytes).map_err(|_| malformed())
}

impl RelayFrame {
    /// Encodes the frame including its length prefix.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        fn text(value: &impl Serialize) -> Vec<u8> {
            serde_json::to_vec(value).unwrap_or_default()
        }
        let (tag, body) = match self {
            Self::Data(bytes) => (1_u8, bytes.clone()),
            Self::Credit(credit) => (2, credit.to_be_bytes().to_vec()),
            Self::End(reason) => (3, vec![reason.code()]),
            Self::Ready(ready) => (4, text(ready)),
            Self::Path(path) => (5, text(path)),
            Self::Listening(endpoint) => (6, text(endpoint)),
            Self::Incoming(call) => (7, text(call)),
            Self::Notice(bytes) => (8, bytes.clone()),
            Self::Call(call) => (9, text(call)),
        };
        let mut out = Vec::with_capacity(body.len() + 5);
        out.extend_from_slice(&((body.len() + 1) as u32).to_be_bytes());
        out.push(tag);
        out.extend_from_slice(&body);
        out
    }

    fn limit(tag: u8, data: usize) -> Result<usize, AccessError> {
        match tag {
            1 => Ok(data),
            2 => Ok(4),
            3 => Ok(1),
            4..=7 | 9 => Ok(MAX_CONTROL),
            8 => Ok(MAX_NOTICE),
            _ => Err(malformed()),
        }
    }

    fn head(head: [u8; 5], data: usize) -> Result<(u8, usize), AccessError> {
        let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        if length < 2 || length - 1 > Self::limit(head[4], data)? {
            return Err(malformed());
        }
        Ok((head[4], length - 1))
    }

    fn body(tag: u8, body: Vec<u8>) -> Result<Self, AccessError> {
        Ok(match tag {
            1 => Self::Data(body),
            2 => {
                let credit = u32::from_be_bytes(body.try_into().map_err(|_| malformed())?);
                if credit == 0 || credit > WINDOW_RANGE.1 {
                    return Err(malformed());
                }
                Self::Credit(credit)
            }
            3 => match body[..] {
                [code] => Self::End(EndReason::from_code(code)?),
                _ => return Err(malformed()),
            },
            4 => {
                let ready: Box<Established> = json(&body)?;
                ready.validate().map_err(|_| malformed())?;
                Self::Ready(ready)
            }
            5 => {
                let path: Box<PathReport> = json(&body)?;
                path.validate().map_err(|_| malformed())?;
                Self::Path(path)
            }
            6 => {
                let endpoint: Box<ApplicationEndpoint> = json(&body)?;
                endpoint.validate().map_err(|_| malformed())?;
                Self::Listening(endpoint)
            }
            7 => {
                let call: IncomingCall = json(&body)?;
                if !is_call(&call.call)
                    || !is_digest(&call.caller)
                    || call
                        .via
                        .as_deref()
                        .is_some_and(|via| validate_node(via).is_err())
                {
                    return Err(malformed());
                }
                Self::Incoming(call)
            }
            8 => Self::Notice(body),
            9 => {
                let call: Box<LinkCall> = json(&body)?;
                if validate_name(&call.service_id).is_err()
                    || !is_digest(&call.caller)
                    || call.leg.validate().is_err()
                    || call.leg.kind == path::LegKind::Mesh
                {
                    return Err(malformed());
                }
                Self::Call(call)
            }
            _ => return Err(malformed()),
        })
    }

    /// Decodes one complete frame and returns it with its encoded length,
    /// or `None` while more bytes are needed. `data` bounds payloads.
    pub fn split(bytes: &[u8], data: usize) -> Result<Option<(Self, usize)>, AccessError> {
        let Some(head) = bytes.first_chunk::<5>() else {
            return Ok(None);
        };
        let (tag, length) = Self::head(*head, data)?;
        let Some(body) = bytes.get(5..5 + length) else {
            return Ok(None);
        };
        Ok(Some((Self::body(tag, body.to_vec())?, 5 + length)))
    }

    /// Decodes exactly one frame.
    pub fn decode(bytes: &[u8]) -> Result<Self, AccessError> {
        match Self::split(bytes, FRAME_RANGE.1 as usize)? {
            Some((frame, used)) if used == bytes.len() => Ok(frame),
            _ => Err(malformed()),
        }
    }

    /// Reads one frame from a carrier.
    pub fn read(reader: &mut impl Read, data: usize) -> Result<Self, AccessError> {
        let mut head = [0_u8; 5];
        reader.read_exact(&mut head)?;
        let (tag, length) = Self::head(head, data)?;
        let mut body = vec![0_u8; length];
        reader.read_exact(&mut body)?;
        Self::body(tag, body)
    }

    /// Writes one frame to a carrier.
    pub fn write(&self, writer: &mut impl Write) -> Result<(), AccessError> {
        writer.write_all(&self.encode())?;
        Ok(writer.flush()?)
    }
}

/// Credit accounting for one direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    size: u32,
    used: u32,
}

impl Window {
    /// An empty window.
    #[must_use]
    pub const fn new(size: u32) -> Self {
        Self { size, used: 0 }
    }

    /// Credit still available.
    #[must_use]
    pub const fn available(&self) -> u32 {
        self.size - self.used
    }

    /// Charges a frame, or returns false when it does not fit.
    pub fn take(&mut self, length: usize) -> bool {
        let cost = frame_cost(length);
        if cost > self.available() {
            return false;
        }
        self.used += cost;
        true
    }

    /// Returns credit, or false when more is returned than was used.
    pub fn give(&mut self, credit: u32) -> bool {
        if credit == 0 || credit > self.used {
            return false;
        }
        self.used -= credit;
        true
    }
}

/// Round-robin order over the lanes that have work waiting.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rotation {
    order: std::collections::VecDeque<u64>,
}

impl Rotation {
    /// Marks a lane as waiting. A lane holds one place at a time.
    pub fn want(&mut self, lane: u64) {
        if !self.order.contains(&lane) {
            self.order.push_back(lane);
        }
    }

    /// Serves the lane that waited longest and moves it to the back.
    pub fn next_lane(&mut self) -> Option<u64> {
        let lane = self.order.pop_front()?;
        self.order.push_back(lane);
        Some(lane)
    }

    /// Forgets a lane.
    pub fn remove(&mut self, lane: u64) {
        self.order.retain(|known| *known != lane);
    }

    /// Lanes in the rotation.
    #[must_use]
    pub fn len(&self) -> usize {
        self.order.len()
    }

    /// Whether no lane is waiting.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }
}

pub(crate) fn fuzz(data: &[u8]) {
    if let Ok(frame) = RelayFrame::decode(data) {
        drop(RelayFrame::decode(&frame.encode()));
    }
    if let Ok(policy) = serde_json::from_slice::<RelayPolicy>(data) {
        drop(policy.validate());
    }
    if let Ok((path, requires)) = serde_json::from_slice::<(PathReport, PathRequirements)>(data) {
        drop(path.validate());
        requires.check(&path).ok();
    }
    let mut window = Window::new(WINDOW_RANGE.0);
    for pair in data.as_chunks::<3>().0.iter().take(4096) {
        let value = u32::from(u16::from_be_bytes([pair[1], pair[2]]));
        if pair[0] & 1 == 0 {
            window.take(value as usize);
        } else {
            window.give(value);
        }
    }
    secure::fuzz(data);
    link::fuzz(data);
    hub::fuzz(data);
}
