// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Daemon-side constrained resource transfer runtime with persisted resume.
//!
//! User transfers wait for the receiver's consent (see `consent`). The maps
//! in this file carry only access objects admitted by their own path.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    clippy::redundant_clone,
    clippy::too_many_lines,
    clippy::too_many_arguments,
    clippy::ignored_unit_patterns,
    clippy::missing_const_for_fn,
    clippy::needless_pass_by_value,
    clippy::collapsible_if,
    clippy::unnecessary_wraps,
    clippy::cast_lossless,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::chunks_exact_to_as_chunks,
    clippy::let_underscore_must_use,
    reason = "resource runtime coordinates bounded chunk maps, persistence, and deterministic status rows"
)]

use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Write as _;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use net_mesh::EndpointId;
use net_resource::{
    ResourceError, ResourceFrame, ResourceId, ResourceOffer, ResourceReceiver, ResourceSender,
};
use serde::{Deserialize, Serialize};

use crate::error::DaemonError;

/// Persisted resource resume file name.
pub const RESOURCE_STATE_FILE_NAME: &str = "resource-transfers.json";
const RESOURCE_STATE_VERSION: u32 = 1;
const MAX_RESOURCE_TRANSFERS: usize = 16;
const MAX_INCOMING_PER_PEER: usize = 4;
const MAX_RESOURCE_STATE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_COMPLETED_HISTORY: usize = 32;
const MAX_COMPLETED_PAYLOADS: usize = 4;
const MAX_COMPLETED_PAYLOAD_BYTES: usize = 8 * 1024 * 1024;
const PERSIST_EARLY_CHUNKS: usize = 4;
const DEFAULT_RESOURCE_CHUNK_SIZE: u16 = 128;

/// One resource transfer status row for diagnostics/API/UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceTransferStatus {
    /// Resource identifier in lowercase hex.
    pub resource_id: String,
    /// `incoming` or `outgoing`.
    pub direction: String,
    /// `pending`, `receiving`, `sending`, `complete`, `declined`, `cancelled`,
    /// `expired`, or `failed`.
    pub state: String,
    /// Chunks currently received or acknowledged.
    pub chunks_received: u32,
    /// Total chunks in the resource.
    pub chunks_total: u32,
    /// Bytes received or acknowledged.
    pub bytes_received: u64,
    /// Total resource bytes.
    pub total_bytes: u64,
}

/// One outbound resource frame addressed to a remote endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceOutbound {
    /// Destination endpoint.
    pub destination: EndpointId,
    /// Resource frame to encode in a mesh Link packet.
    pub frame: ResourceFrame,
}

#[derive(Debug, Clone)]
struct IncomingTransfer {
    remote: EndpointId,
    receiver: ResourceReceiver,
    requested: BTreeSet<u32>,
}

#[derive(Debug, Clone)]
struct OutgoingTransfer {
    remote: EndpointId,
    sender: ResourceSender,
}

/// Resource transfer runtime shared by the daemon and frame-transport worker.
#[derive(Debug, Clone)]
pub struct ResourceRuntime {
    incoming: BTreeMap<String, IncomingTransfer>,
    outgoing: BTreeMap<String, OutgoingTransfer>,
    completed: Vec<ResourceTransferStatus>,
    completed_payloads: BTreeMap<String, Vec<u8>>,
    completed_payload_order: VecDeque<String>,
    completed_payload_bytes: usize,
    outbound: VecDeque<ResourceOutbound>,
    managed: managed::Managed,
    consent: consent::Consent,
}

impl ResourceRuntime {
    /// Opens the runtime, restores transfers, and re-verifies stored bytes.
    pub fn open(state_dir: Option<&Path>) -> Result<Self, DaemonError> {
        let mut runtime = Self::empty();
        let Some(dir) = state_dir else {
            return Ok(runtime);
        };
        fs::create_dir_all(dir).map_err(|error| {
            DaemonError::Journal(format!("cannot create resource state dir: {error}"))
        })?;
        let path = dir.join(RESOURCE_STATE_FILE_NAME);
        let usable = path.exists()
            && fs::metadata(&path)
                .map_err(|error| {
                    DaemonError::Journal(format!("cannot inspect resource state: {error}"))
                })?
                .len()
                <= MAX_RESOURCE_STATE_BYTES;
        if !usable {
            // Oversized legacy state must never brick daemon startup.
            runtime.consent_open(dir, consent::Document::default());
            return Ok(runtime);
        }
        let bytes = fs::read(&path).map_err(|error| {
            DaemonError::Journal(format!("cannot read resource state: {error}"))
        })?;
        let malformed = |error: serde_json::Error| {
            DaemonError::Journal(format!("resource state file is malformed: {error}"))
        };
        let stored: PersistedState = serde_json::from_slice(&bytes).map_err(malformed)?;
        if stored.version != RESOURCE_STATE_VERSION {
            return Err(DaemonError::Journal(format!(
                "unsupported resource state version {}",
                stored.version
            )));
        }
        runtime.consent_open(dir, serde_json::from_slice(&bytes).map_err(malformed)?);
        let legacy = !stored.outgoing.is_empty() || !stored.completed.is_empty();
        // Legacy incoming transfers never had consent, so they are dropped.
        // Access delivery restarts its own objects.
        for persisted in stored.outgoing.into_iter().take(MAX_RESOURCE_TRANSFERS) {
            if let Some((remote, content)) = restore_outgoing(&persisted)
                && !content.starts_with(&net_access::content::OBJECT_MAGIC)
            {
                let _ignored = runtime.consent_start_plain(remote, content);
            }
        }
        for persisted in stored.completed.into_iter().take(MAX_COMPLETED_PAYLOADS) {
            let Ok(content) = decode_hex(&persisted.content_hex) else {
                continue;
            };
            if !content.starts_with(&net_access::content::OBJECT_MAGIC)
                && ResourceId::from_content(&content).is_ok_and(|id| id.to_string() == persisted.id)
            {
                runtime.store_completed_payload(persisted.id, content);
            }
        }
        if legacy {
            runtime.consent_save();
        }
        Ok(runtime)
    }

    fn empty() -> Self {
        Self {
            incoming: BTreeMap::new(),
            outgoing: BTreeMap::new(),
            completed: Vec::new(),
            completed_payloads: BTreeMap::new(),
            completed_payload_order: VecDeque::new(),
            completed_payload_bytes: 0,
            outbound: VecDeque::new(),
            managed: managed::Managed::default(),
            consent: consent::Consent::default(),
        }
    }

    /// Starts an outbound resource by queueing an offer the receiver must
    /// accept. Returns the content-derived resource id.
    pub fn start_outgoing(
        &mut self,
        destination: EndpointId,
        content: Vec<u8>,
    ) -> Result<String, ResourceError> {
        self.consent_start_plain(destination, content)
    }

    /// Starts an outbound access object with a bare offer.
    fn start_bare(
        &mut self,
        destination: EndpointId,
        content: Vec<u8>,
    ) -> Result<String, ResourceError> {
        if self.outgoing.len() >= MAX_RESOURCE_TRANSFERS {
            return Err(ResourceError::LimitExceeded("active outgoing transfers"));
        }
        let sender = ResourceSender::new(content, DEFAULT_RESOURCE_CHUNK_SIZE)?;
        let id = sender.offer().id.to_string();
        if self.outgoing.contains_key(&id) {
            return Err(ResourceError::InvalidEncoding("duplicate resource id"));
        }
        let frame = sender.offer_frame()?;
        self.outgoing.insert(
            id.clone(),
            OutgoingTransfer {
                remote: destination,
                sender,
            },
        );
        self.outbound
            .push_back(ResourceOutbound { destination, frame });
        Ok(id)
    }

    /// Handles one resource frame received from `from`.
    pub fn handle_frame(
        &mut self,
        from: EndpointId,
        frame: ResourceFrame,
    ) -> Result<(), ResourceError> {
        if self.consent_blocked(from) {
            return Ok(());
        }
        match frame {
            ResourceFrame::Offer(offer) => self.handle_offer(from, offer),
            ResourceFrame::Chunk(chunk) => {
                if let Some(result) = self.consent_chunk(from, &chunk) {
                    return result;
                }
                match self.probe_chunk(from, chunk)? {
                    Some(chunk) => self.handle_chunk(from, chunk),
                    None => Ok(()),
                }
            }
            ResourceFrame::Ack { id, index } => {
                if let Some(result) = self.consent_ack(from, id, index) {
                    return result;
                }
                self.handle_ack(from, id, index)
            }
            ResourceFrame::RequestMissing { id, indices } => {
                if let Some(result) = self.consent_request(from, id, &indices) {
                    return result;
                }
                self.handle_request_missing(from, id, indices)
            }
            ResourceFrame::Complete { id } => {
                if self.consent_complete(from, id) {
                    return Ok(());
                }
                self.handle_complete(from, id)
            }
            other => self.consent_frame(from, other),
        }
    }

    fn handle_offer(
        &mut self,
        from: EndpointId,
        offer: ResourceOffer,
    ) -> Result<(), ResourceError> {
        if self.repeated_offer(from, offer.id) || self.consent_repeated_bare(from, offer.id) {
            return Ok(());
        }
        if self.may_probe(&offer) {
            return self.start_probe(from, offer);
        }
        self.consent_bare_offer(from, offer)
    }

    fn admit_managed(
        &mut self,
        from: EndpointId,
        offer: ResourceOffer,
    ) -> Result<(), ResourceError> {
        let key = offer.id.to_string();
        if self.incoming.len() >= MAX_RESOURCE_TRANSFERS {
            return Err(ResourceError::LimitExceeded("active incoming transfers"));
        }
        let peer_incoming = self
            .incoming
            .values()
            .filter(|transfer| transfer.remote == from)
            .count();
        if peer_incoming >= MAX_INCOMING_PER_PEER {
            return Err(ResourceError::LimitExceeded(
                "active incoming transfers per peer",
            ));
        }
        self.incoming.insert(
            key,
            IncomingTransfer {
                remote: from,
                receiver: ResourceReceiver::new(offer)?,
                requested: BTreeSet::new(),
            },
        );
        Ok(())
    }

    fn handle_chunk(
        &mut self,
        from: EndpointId,
        chunk: net_resource::ResourceChunk,
    ) -> Result<(), ResourceError> {
        let key = chunk.id.to_string();
        let Some(transfer) = self.incoming.get_mut(&key) else {
            return Ok(());
        };
        if transfer.remote != from {
            return Ok(());
        }
        let added = transfer.receiver.accept_chunk(&chunk)?;
        let complete = transfer.receiver.is_complete();
        let next = if added {
            managed::continue_transfer(transfer, chunk.index)
        } else {
            None
        };
        if !complete {
            self.outbound.push_back(ResourceOutbound {
                destination: from,
                frame: ResourceFrame::Ack {
                    id: chunk.id,
                    index: chunk.index,
                },
            });
        }
        if let Some(frame) = next {
            self.outbound.push_back(ResourceOutbound {
                destination: from,
                frame,
            });
        }
        if complete {
            let transfer = self
                .incoming
                .remove(&key)
                .ok_or(ResourceError::UnknownChunk)?;
            let offer = transfer.receiver.offer().clone();
            let assembled = transfer
                .receiver
                .assemble()
                .and_then(|content| offer.verify(&content).map(|()| content));
            match assembled {
                Ok(content) => {
                    self.hold(offer.id, from, content);
                    self.push_completed(
                        &key,
                        "incoming",
                        "complete",
                        offer.chunk_count,
                        offer.chunk_count,
                        offer.total_size,
                        offer.total_size,
                    );
                }
                Err(_) => {
                    self.push_completed(
                        &key,
                        "incoming",
                        "failed",
                        0,
                        offer.chunk_count,
                        0,
                        offer.total_size,
                    );
                }
            }
        }
        Ok(())
    }

    fn handle_ack(
        &mut self,
        from: EndpointId,
        id: ResourceId,
        index: u32,
    ) -> Result<(), ResourceError> {
        if let Some(transfer) = self.outgoing.get_mut(&id.to_string())
            && transfer.remote == from
        {
            let _new = transfer.sender.acknowledge(index)?;
        }
        Ok(())
    }

    fn handle_request_missing(
        &mut self,
        from: EndpointId,
        id: ResourceId,
        indices: Vec<u32>,
    ) -> Result<(), ResourceError> {
        let key = id.to_string();
        let Some(transfer) = self.outgoing.get_mut(&key) else {
            return Ok(());
        };
        if transfer.remote != from {
            return Ok(());
        }
        for index in indices {
            let frame = transfer.sender.chunk_frame(index)?;
            self.outbound.push_back(ResourceOutbound {
                destination: from,
                frame,
            });
        }
        Ok(())
    }

    fn handle_complete(&mut self, from: EndpointId, id: ResourceId) -> Result<(), ResourceError> {
        let key = id.to_string();
        if self
            .outgoing
            .get(&key)
            .is_some_and(|transfer| transfer.remote != from)
        {
            return Ok(());
        }
        if let Some(transfer) = self.outgoing.remove(&key) {
            self.receipt(&key);
            let offer = transfer.sender.offer().clone();
            self.push_completed(
                &key,
                "outgoing",
                "complete",
                offer.chunk_count,
                offer.chunk_count,
                offer.total_size,
                offer.total_size,
            );
        }
        Ok(())
    }

    fn push_completed(
        &mut self,
        id: &str,
        direction: &str,
        state: &str,
        received: u32,
        total: u32,
        bytes: u64,
        total_bytes: u64,
    ) {
        self.completed.push(ResourceTransferStatus {
            resource_id: id.to_string(),
            direction: direction.to_string(),
            state: state.to_string(),
            chunks_received: received,
            chunks_total: total,
            bytes_received: bytes,
            total_bytes,
        });
        if self.completed.len() > MAX_COMPLETED_HISTORY {
            let excess = self.completed.len() - MAX_COMPLETED_HISTORY;
            self.completed.drain(..excess);
        }
    }

    /// Drains outbound resource frames for the frame-transport worker.
    pub fn drain_outbound(&mut self) -> Vec<ResourceOutbound> {
        self.outbound.drain(..).collect()
    }

    /// Returns one undelivered resource frame to the front of the outbound queue.
    pub fn requeue_outbound(&mut self, frame: ResourceOutbound) {
        self.outbound.push_front(frame);
    }

    /// Returns a completed incoming payload by resource id.
    #[must_use]
    pub fn completed_payload(&self, id: &str) -> Option<&[u8]> {
        self.completed_payloads.get(id).map(Vec::as_slice)
    }

    /// Returns a local payload for preview: completed bytes, or an in-flight send.
    #[must_use]
    pub fn local_payload(&self, id: &str) -> Option<&[u8]> {
        if let Some(content) = self.completed_payload(id) {
            return Some(content);
        }
        self.consent_outgoing_bytes(id)
    }

    /// Consumes a completed incoming payload by resource id.
    pub fn take_completed_payload(&mut self, id: &str) -> Option<Vec<u8>> {
        let payload = self.completed_payloads.remove(id)?;
        self.completed_payload_bytes = self.completed_payload_bytes.saturating_sub(payload.len());
        self.completed_payload_order.retain(|entry| entry != id);
        Some(payload)
    }

    /// Drains all completed incoming payloads in completion order.
    pub fn take_completed_payloads(&mut self) -> Vec<Vec<u8>> {
        let mut output = Vec::new();
        while let Some(id) = self.completed_payload_order.pop_front() {
            if let Some(payload) = self.completed_payloads.remove(&id) {
                self.completed_payload_bytes =
                    self.completed_payload_bytes.saturating_sub(payload.len());
                output.push(payload);
            }
        }
        output
    }

    /// Stores a bounded recent completed payload for local consumption.
    fn store_completed_payload(&mut self, id: String, content: Vec<u8>) {
        if content.len() > MAX_COMPLETED_PAYLOAD_BYTES {
            return;
        }
        if let Some(previous) = self.completed_payloads.remove(&id) {
            self.completed_payload_bytes =
                self.completed_payload_bytes.saturating_sub(previous.len());
            self.completed_payload_order.retain(|entry| entry != &id);
        }
        while self.completed_payload_order.len() >= MAX_COMPLETED_PAYLOADS
            || self.completed_payload_bytes.saturating_add(content.len())
                > MAX_COMPLETED_PAYLOAD_BYTES
        {
            let Some(oldest) = self.completed_payload_order.pop_front() else {
                break;
            };
            if let Some(removed) = self.completed_payloads.remove(&oldest) {
                self.completed_payload_bytes =
                    self.completed_payload_bytes.saturating_sub(removed.len());
            }
        }
        if self.completed_payload_order.len() < MAX_COMPLETED_PAYLOADS
            && self.completed_payload_bytes.saturating_add(content.len())
                <= MAX_COMPLETED_PAYLOAD_BYTES
        {
            self.completed_payload_bytes =
                self.completed_payload_bytes.saturating_add(content.len());
            self.completed_payload_order.push_back(id.clone());
            let _previous = self.completed_payloads.insert(id, content);
        }
    }

    /// Returns current and recent transfer status rows.
    #[must_use]
    pub fn statuses(&self) -> Vec<ResourceTransferStatus> {
        let mut rows = Vec::new();
        for (id, transfer) in &self.incoming {
            let offer = transfer.receiver.offer();
            rows.push(ResourceTransferStatus {
                resource_id: id.clone(),
                direction: String::from("incoming"),
                state: String::from("receiving"),
                chunks_received: u32::try_from(transfer.receiver.received_count())
                    .unwrap_or(u32::MAX),
                chunks_total: offer.chunk_count,
                bytes_received: transfer.receiver.bytes_received(),
                total_bytes: offer.total_size,
            });
        }
        for (id, transfer) in &self.outgoing {
            let offer = transfer.sender.offer();
            let acked = u32::try_from(transfer.sender.acknowledged_count()).unwrap_or(u32::MAX);
            rows.push(ResourceTransferStatus {
                resource_id: id.clone(),
                direction: String::from("outgoing"),
                state: String::from("sending"),
                chunks_received: acked,
                chunks_total: offer.chunk_count,
                bytes_received: u64::from(offer.chunk_size) * u64::from(acked),
                total_bytes: offer.total_size,
            });
        }
        rows.extend(self.completed.iter().cloned());
        rows.extend(self.consent_statuses());
        rows
    }
}

/// Replaces `dest` with `temp` without deleting the live state file first.
fn replace_state_file(temp: &Path, dest: &Path) -> Result<(), std::io::Error> {
    match fs::rename(temp, dest) {
        Ok(()) => Ok(()),
        Err(_) if dest.exists() => {
            let backup = dest.with_extension("bak");
            fs::rename(dest, &backup)?;
            if fs::rename(temp, dest).is_ok() {
                let _ignored = fs::remove_file(&backup);
                Ok(())
            } else {
                let _ignored = fs::rename(&backup, dest);
                Err(std::io::Error::other("resource state replace failed"))
            }
        }
        Err(error) => Err(error),
    }
}

/// Restores one persisted outgoing transfer, dropping invalid entries.
fn restore_outgoing(persisted: &PersistedOutgoing) -> Option<(EndpointId, Vec<u8>)> {
    let content = decode_hex(&persisted.content_hex).ok()?;
    let remote_bytes = decode_hex(&persisted.remote_hex).ok()?;
    let remote_array: [u8; 16] = remote_bytes.try_into().ok()?;
    Some((EndpointId::from_bytes(remote_array), content))
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let _ignored = write!(&mut out, "{byte:02x}");
    }
    out
}

fn decode_hex(text: &str) -> Result<Vec<u8>, ()> {
    if !text.len().is_multiple_of(2) {
        return Err(());
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    let bytes = text.as_bytes();
    for pair in bytes.chunks_exact(2) {
        let high = (pair[0] as char).to_digit(16).ok_or(())?;
        let low = (pair[1] as char).to_digit(16).ok_or(())?;
        out.push(((high << 4) | low) as u8);
    }
    Ok(out)
}

#[derive(Debug, Deserialize)]
struct PersistedState {
    version: u32,
    #[serde(default)]
    outgoing: Vec<PersistedOutgoing>,
    #[serde(default)]
    completed: Vec<PersistedCompleted>,
}

#[derive(Debug, Deserialize)]
struct PersistedCompleted {
    id: String,
    content_hex: String,
}

#[derive(Debug, Deserialize)]
struct PersistedOutgoing {
    remote_hex: String,
    content_hex: String,
}

mod consent;
pub use consent::{
    MAX_OFFERS, MAX_OFFERS_PER_PEER, MAX_SENDS, MAX_TRANSFER_BYTES, RESOURCE_QUARANTINE_DIR,
    RESOURCE_STORE_DIR, TransferRecord, TransferState,
};

mod managed;
pub(crate) use managed::ManagedState;

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "resource runtime tests use fixed content and direct frame fixtures"
    )]

    use super::*;
    use net_resource::{OfferDescriptor, ResourceChunk, TransferPurpose, TransferRef};

    const A: EndpointId = EndpointId::from_bytes([1; 16]);
    const B: EndpointId = EndpointId::from_bytes([2; 16]);

    fn dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ql-resource-{tag}-{}", std::process::id()));
        let _removed = fs::remove_dir_all(&dir);
        dir
    }

    fn content(len: u32) -> Vec<u8> {
        (0..len)
            .map(|value| u8::try_from(value % 251).unwrap())
            .collect()
    }

    fn memory() -> ResourceRuntime {
        ResourceRuntime::open(None).unwrap()
    }

    fn shuttle(a: &mut ResourceRuntime, b: &mut ResourceRuntime) {
        loop {
            let (out, back) = (a.drain_outbound(), b.drain_outbound());
            if out.is_empty() && back.is_empty() {
                return;
            }
            for item in out {
                b.handle_frame(A, item.frame).unwrap();
            }
            for item in back {
                a.handle_frame(B, item.frame).unwrap();
            }
        }
    }

    fn target(frame: &ResourceFrame) -> TransferRef {
        let ResourceFrame::DescribedOffer { offer, descriptor } = frame else {
            panic!("expected offer");
        };
        TransferRef {
            id: offer.id,
            transfer: descriptor.transfer,
        }
    }

    fn state(runtime: &ResourceRuntime) -> TransferState {
        runtime.transfers().last().unwrap().state
    }

    #[test]
    fn nothing_moves_before_acceptance() {
        let (mut sender, mut receiver) = (memory(), memory());
        let id = sender.start_outgoing(B, content(600)).unwrap();
        let offer = sender.drain_outbound().remove(0).frame;
        let wire = target(&offer);
        for _ in 0..2 {
            receiver.handle_frame(A, offer.clone()).unwrap();
            let replies = receiver.drain_outbound();
            assert_eq!(replies.len(), 1);
            assert_eq!(replies[0].frame, ResourceFrame::OfferReceived(wire));
        }
        receiver
            .handle_frame(
                A,
                ResourceFrame::Chunk(ResourceChunk {
                    id: wire.id,
                    index: 0,
                    data: content(128),
                }),
            )
            .unwrap();
        receiver.poll(100_000);
        assert_eq!(receiver.drain_outbound(), Vec::new());
        assert_eq!(receiver.transfers()[0].progress, 0);
        assert!(receiver.local_payload(&id).is_none());

        receiver.decline_offer(&id).unwrap();
        receiver.drain_outbound();
        receiver.handle_frame(A, offer).unwrap();
        shuttle(&mut sender, &mut receiver);
        assert_eq!(state(&sender), TransferState::Declined);
    }

    #[test]
    fn lost_frames_are_retransmitted() {
        let (mut sender, mut receiver) = (memory(), memory());
        let data = content(40_000);
        let id = sender.start_outgoing(B, data.clone()).unwrap();
        sender.drain_outbound();
        sender.poll(2_000);
        shuttle(&mut sender, &mut receiver);
        receiver.accept_offer(&id).unwrap();
        receiver.drain_outbound();
        receiver.poll(4_000);
        // Only the request survives; it implies acceptance.
        for item in receiver.drain_outbound() {
            if matches!(item.frame, ResourceFrame::RequestMissing { .. }) {
                sender.handle_frame(B, item.frame).unwrap();
            }
        }
        assert_eq!(state(&sender), TransferState::Active);
        for item in sender.drain_outbound().into_iter().skip(3) {
            receiver.handle_frame(A, item.frame).unwrap();
        }
        receiver.poll(8_000);
        shuttle(&mut sender, &mut receiver);
        assert_eq!(receiver.completed_payload(&id).unwrap(), data.as_slice());
        assert_eq!(state(&sender), TransferState::Complete);
    }

    #[test]
    fn cancellation_is_retried_across_restart_until_acknowledged() {
        let root = dir("cancel");
        let mut sender = ResourceRuntime::open(Some(&root)).unwrap();
        let mut receiver = memory();
        let id = sender.start_outgoing(B, content(600)).unwrap();
        shuttle(&mut sender, &mut receiver);
        let key = sender.transfers()[0].id.clone();
        sender.cancel_transfer(&id).unwrap();
        sender.drain_outbound();
        drop(sender);

        let mut sender = ResourceRuntime::open(Some(&root)).unwrap();
        sender.poll(1_000);
        assert!(matches!(
            sender.drain_outbound()[0].frame,
            ResourceFrame::Cancel { .. }
        ));
        sender.poll(60_000);
        shuttle(&mut sender, &mut receiver);
        assert_eq!(state(&receiver), TransferState::Cancelled);
        assert!(receiver.transfers()[0].ended_by_peer);
        assert!(!sender.cancel_pending(&key));
        sender.poll(600_000);
        assert_eq!(sender.drain_outbound(), Vec::new());

        // The receiver can cancel an active transfer too.
        let id = sender.start_outgoing(B, content(600)).unwrap();
        shuttle(&mut sender, &mut receiver);
        receiver.accept_offer(&id).unwrap();
        receiver.cancel_transfer(&id).unwrap();
        shuttle(&mut sender, &mut receiver);
        assert_eq!(state(&sender), TransferState::Cancelled);
        let _removed = fs::remove_dir_all(&root);
    }

    #[test]
    fn transfer_persists_partial_chunks_and_resumes_after_reopen() {
        let root = dir("resume");
        let data = content(600);
        let mut sender = memory();
        let id = sender.start_outgoing(B, data.clone()).unwrap();
        let mut receiver = ResourceRuntime::open(Some(&root)).unwrap();
        shuttle(&mut sender, &mut receiver);
        drop(receiver);
        let mut receiver = ResourceRuntime::open(Some(&root)).unwrap();
        assert_eq!(state(&receiver), TransferState::Pending);
        receiver.accept_offer(&id).unwrap();
        for item in receiver.drain_outbound() {
            sender.handle_frame(B, item.frame).unwrap();
        }
        let chunks = sender.drain_outbound();
        for chunk in chunks.iter().take(2) {
            receiver.handle_frame(A, chunk.frame.clone()).unwrap();
        }
        assert_eq!(
            fs::read_dir(root.join(RESOURCE_QUARANTINE_DIR))
                .unwrap()
                .count(),
            1
        );
        drop(receiver);

        let mut reopened = ResourceRuntime::open(Some(&root)).unwrap();
        assert_eq!(reopened.statuses()[0].chunks_received, 2);
        for chunk in chunks.into_iter().skip(2) {
            reopened.handle_frame(A, chunk.frame).unwrap();
        }
        assert_eq!(reopened.completed_payload(&id).unwrap(), data.as_slice());
        assert_eq!(
            fs::read_dir(root.join(RESOURCE_QUARANTINE_DIR))
                .unwrap()
                .count(),
            0
        );
        shuttle(&mut sender, &mut reopened);
        assert_eq!(state(&sender), TransferState::Complete);
        let key = reopened.transfers()[0].id.clone();
        drop(reopened);

        let reopened = ResourceRuntime::open(Some(&root)).unwrap();
        assert_eq!(state(&reopened), TransferState::Complete);
        assert_eq!(reopened.completed_payload(&id).unwrap(), data.as_slice());
        drop(reopened);

        fs::write(root.join(RESOURCE_STORE_DIR).join(&key), content(599)).unwrap();
        let reopened = ResourceRuntime::open(Some(&root)).unwrap();
        assert_eq!(state(&reopened), TransferState::Failed);
        assert_eq!(reopened.transfers()[0].verification, "failed");
        assert!(reopened.completed_payload(&id).is_none());
        let _removed = fs::remove_dir_all(&root);
    }

    #[test]
    fn state_byte_limit_fails_transfer_without_writing_oversized_state() {
        let root = dir("state-limit");
        let mut sender = memory();
        let id = sender.start_outgoing(B, content(600)).unwrap();
        let offer = sender.drain_outbound().remove(0).frame;
        let mut receiver = ResourceRuntime::open(Some(&root)).unwrap();
        receiver.handle_frame(A, offer).unwrap();
        receiver.drain_outbound();
        let state_path = root.join(RESOURCE_STATE_FILE_NAME);
        let before = fs::read(&state_path).unwrap();
        receiver.consent.state_byte_limit = 1;
        let error = receiver
            .accept_offer(&id)
            .expect_err("state limit must fail persistence");
        assert!(matches!(error, ResourceError::LimitExceeded(_)));
        assert_eq!(receiver.transfers()[0].state, TransferState::Pending);
        assert_eq!(fs::read(&state_path).unwrap(), before);
        let _removed = fs::remove_dir_all(&root);
    }

    #[test]
    fn completion_waits_for_durable_storage() {
        let root = dir("durable");
        let (mut sender, mut receiver) = (memory(), ResourceRuntime::open(Some(&root)).unwrap());
        receiver.attach_consumer(std::sync::Arc::default());
        let id = sender.start_outgoing(B, content(300)).unwrap();
        shuttle(&mut sender, &mut receiver);
        receiver.accept_offer(&id).unwrap();
        shuttle(&mut sender, &mut receiver);
        assert_eq!(state(&sender), TransferState::Active);
        assert_eq!(state(&receiver), TransferState::Verifying);
        assert!(receiver.local_payload(&id).is_none());
        drop(receiver);

        let mut receiver = ResourceRuntime::open(Some(&root)).unwrap();
        receiver.attach_consumer(std::sync::Arc::default());
        let (record, bytes) = receiver.take_verified().remove(0);
        assert_eq!(bytes, content(300));
        assert!(receiver.transfer_bytes(&record.id).is_none());
        receiver.settle_transfer(&record.id, Ok(false)).unwrap();
        shuttle(&mut sender, &mut receiver);
        assert_eq!(state(&sender), TransferState::Complete);
        let _removed = fs::remove_dir_all(&root);
    }

    #[test]
    fn forged_content_id_fails_verification() {
        let mut receiver = memory();
        let data = content(100);
        let mut offer = ResourceOffer::new(&data, 128).unwrap();
        offer.id = ResourceId::from_content(b"something else").unwrap();
        receiver
            .handle_frame(
                A,
                ResourceFrame::DescribedOffer {
                    offer: offer.clone(),
                    descriptor: OfferDescriptor {
                        transfer: ResourceId::from_content(b"t").unwrap(),
                        purpose: TransferPurpose::File,
                        name: String::from("x"),
                        mime: String::from("text/plain"),
                        message_id: String::new(),
                    },
                },
            )
            .unwrap();
        receiver.accept_offer(&offer.id.to_string()).unwrap();
        receiver.drain_outbound();
        receiver
            .handle_frame(
                A,
                ResourceFrame::Chunk(ResourceChunk {
                    id: offer.id,
                    index: 0,
                    data,
                }),
            )
            .unwrap();
        assert_eq!(state(&receiver), TransferState::Failed);
        assert!(matches!(
            receiver.drain_outbound()[0].frame,
            ResourceFrame::Cancel { .. }
        ));
    }

    #[test]
    fn ignores_resource_frames_from_unbound_peers() {
        let eve = EndpointId::from_bytes([9; 16]);
        let (mut sender, mut receiver) = (memory(), memory());
        let id = sender.start_outgoing(B, content(300)).unwrap();
        let offer = sender.drain_outbound().remove(0).frame;
        let wire = target(&offer);
        receiver.handle_frame(A, offer).unwrap();
        receiver.drain_outbound();
        receiver.accept_offer(&id).unwrap();
        let frames = receiver.drain_outbound();
        for item in &frames {
            sender.handle_frame(eve, item.frame.clone()).unwrap();
        }
        sender
            .handle_frame(eve, ResourceFrame::Complete { id: wire.id })
            .unwrap();
        receiver
            .handle_frame(
                eve,
                ResourceFrame::Cancel {
                    target: wire,
                    reason: net_resource::EndReason::User,
                },
            )
            .unwrap();
        assert_eq!(state(&sender), TransferState::Pending);
        assert_eq!(state(&receiver), TransferState::Active);
        receiver.drain_outbound();
        for item in frames {
            sender.handle_frame(B, item.frame).unwrap();
        }
        shuttle(&mut sender, &mut receiver);
        assert_eq!(state(&sender), TransferState::Complete);
    }

    #[test]
    fn same_content_transfers_run_one_after_another() {
        let (mut sender, mut receiver) = (memory(), memory());
        for name in ["one", "two"] {
            let descriptor = OfferDescriptor {
                transfer: ResourceId::from_content(b"unused").unwrap(),
                purpose: TransferPurpose::Attachment,
                name: String::from(name),
                mime: String::from("text/plain"),
                message_id: String::new(),
            };
            sender
                .start_described(B, content(500), descriptor, serde_json::Value::Null)
                .unwrap();
        }
        shuttle(&mut sender, &mut receiver);
        assert_eq!(receiver.transfers().len(), 1);
        let first = receiver.transfers()[0].id.clone();
        receiver.accept_offer(&first).unwrap();
        shuttle(&mut sender, &mut receiver);
        sender.poll(10_000);
        shuttle(&mut sender, &mut receiver);
        let second = receiver.transfers()[1].id.clone();
        receiver.accept_offer(&second).unwrap();
        shuttle(&mut sender, &mut receiver);
        assert!(
            sender
                .transfers()
                .iter()
                .all(|t| t.state == TransferState::Complete)
        );
    }

    #[test]
    fn caps_incoming_transfers_per_peer() {
        let mut receiver = memory();
        let offer = |index: usize| {
            let mut sender = memory();
            let _id = sender
                .start_outgoing(B, vec![u8::try_from(index).unwrap(); 32])
                .unwrap();
            sender.drain_outbound().remove(0).frame
        };
        for index in 0..MAX_OFFERS_PER_PEER {
            receiver.handle_frame(A, offer(index)).unwrap();
        }
        let error = receiver
            .handle_frame(A, offer(99))
            .expect_err("per-peer incoming cap");
        assert!(matches!(error, ResourceError::LimitExceeded(_)));
        assert_eq!(receiver.transfers().len(), MAX_OFFERS_PER_PEER);
    }

    #[test]
    fn completed_payloads_are_bounded_and_consumable() {
        let mut runtime = memory();
        let ids: Vec<String> = (0..MAX_COMPLETED_PAYLOADS + 2)
            .map(|index| format!("id-{index}"))
            .collect();
        for id in &ids {
            runtime.store_completed_payload(id.clone(), vec![1; 256]);
        }
        assert_eq!(runtime.completed_payloads.len(), MAX_COMPLETED_PAYLOADS);
        assert!(runtime.completed_payload(&ids[0]).is_none());
        let taken = runtime.take_completed_payload(ids.last().unwrap()).unwrap();
        assert_eq!(taken.len(), 256);
    }

    #[test]
    fn outgoing_payload_survives_reopen_and_is_readable() {
        let root = dir("out");
        let mut sender = ResourceRuntime::open(Some(&root)).unwrap();
        let id = sender.start_outgoing(B, content(300)).unwrap();
        assert_eq!(sender.local_payload(&id).unwrap(), content(300).as_slice());
        drop(sender);

        let mut reopened = ResourceRuntime::open(Some(&root)).unwrap();
        assert_eq!(
            reopened.local_payload(&id).unwrap(),
            content(300).as_slice()
        );
        reopened.poll(0);
        let offer = reopened.drain_outbound();
        assert_eq!(offer.len(), 1);
        assert_eq!(offer[0].destination, B);
        let _removed = fs::remove_dir_all(&root);
    }
}
