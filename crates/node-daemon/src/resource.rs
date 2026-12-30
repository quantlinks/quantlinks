// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Daemon-side constrained resource transfer runtime with persisted resume.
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
const PERSIST_CHECKPOINT_CHUNKS: usize = 64;
const PERSIST_CHECKPOINT_BYTES: u64 = 1024 * 1024;
const DEFAULT_RESOURCE_CHUNK_SIZE: u16 = 128;

/// One resource transfer status row for diagnostics/API/UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceTransferStatus {
    /// Resource identifier in lowercase hex.
    pub resource_id: String,
    /// `incoming` or `outgoing`.
    pub direction: String,
    /// `receiving`, `sending`, `complete`, or `failed`.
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
    persisted_chunks: usize,
    persisted_bytes: u64,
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
    path: Option<PathBuf>,
    state_byte_limit: u64,
    incoming: BTreeMap<String, IncomingTransfer>,
    outgoing: BTreeMap<String, OutgoingTransfer>,
    completed: Vec<ResourceTransferStatus>,
    completed_payloads: BTreeMap<String, Vec<u8>>,
    completed_payload_order: VecDeque<String>,
    completed_payload_bytes: usize,
    outbound: VecDeque<ResourceOutbound>,
    managed: managed::Managed,
}

impl ResourceRuntime {
    /// Opens the runtime and restores partial incoming transfers from disk.
    pub fn open(state_dir: Option<&Path>) -> Result<Self, DaemonError> {
        let Some(dir) = state_dir else {
            return Ok(Self::empty(None));
        };
        fs::create_dir_all(dir).map_err(|error| {
            DaemonError::Journal(format!("cannot create resource state dir: {error}"))
        })?;
        let path = dir.join(RESOURCE_STATE_FILE_NAME);
        let mut runtime = Self::empty(Some(path.clone()));
        if !path.exists() {
            return Ok(runtime);
        }
        let metadata = fs::metadata(&path).map_err(|error| {
            DaemonError::Journal(format!("cannot inspect resource state: {error}"))
        })?;
        if metadata.len() > MAX_RESOURCE_STATE_BYTES {
            // Oversized legacy state must never brick daemon startup. Ignore it;
            // the next checkpoint overwrites it with bounded state.
            return Ok(runtime);
        }
        let bytes = fs::read(&path).map_err(|error| {
            DaemonError::Journal(format!("cannot read resource state: {error}"))
        })?;
        let stored: PersistedState = serde_json::from_slice(&bytes).map_err(|error| {
            DaemonError::Journal(format!("resource state file is malformed: {error}"))
        })?;
        if stored.version != RESOURCE_STATE_VERSION {
            return Err(DaemonError::Journal(format!(
                "unsupported resource state version {}",
                stored.version
            )));
        }
        for persisted in stored.incoming.into_iter().take(MAX_RESOURCE_TRANSFERS) {
            let Some(transfer) = restore_incoming(&persisted) else {
                // Drop malformed or oversized individual transfers rather than
                // failing bootstrap for the whole runtime.
                continue;
            };
            runtime
                .incoming
                .insert(transfer.receiver.offer().id.to_string(), transfer);
        }
        for persisted in stored.outgoing.into_iter().take(MAX_RESOURCE_TRANSFERS) {
            let Some((id, transfer)) = restore_outgoing(&persisted) else {
                continue;
            };
            if let Ok(frame) = transfer.sender.offer_frame() {
                runtime.outbound.push_back(ResourceOutbound {
                    destination: transfer.remote,
                    frame,
                });
            }
            runtime.outgoing.insert(id, transfer);
        }
        for persisted in stored.completed.into_iter().take(MAX_COMPLETED_PAYLOADS) {
            let Ok(content) = decode_hex(&persisted.content_hex) else {
                continue;
            };
            runtime.store_completed_payload(persisted.id, content);
        }
        Ok(runtime)
    }

    fn empty(path: Option<PathBuf>) -> Self {
        Self {
            path,
            state_byte_limit: MAX_RESOURCE_STATE_BYTES,
            incoming: BTreeMap::new(),
            outgoing: BTreeMap::new(),
            completed: Vec::new(),
            completed_payloads: BTreeMap::new(),
            completed_payload_order: VecDeque::new(),
            completed_payload_bytes: 0,
            outbound: VecDeque::new(),
            managed: managed::Managed::default(),
        }
    }

    /// Starts an outbound resource by queueing its offer.
    pub fn start_outgoing(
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
        self.persist()?;
        Ok(id)
    }

    /// Handles one resource frame received from `from`.
    pub fn handle_frame(
        &mut self,
        from: EndpointId,
        frame: ResourceFrame,
    ) -> Result<(), ResourceError> {
        match frame {
            ResourceFrame::Offer(offer) => self.handle_offer(from, offer),
            ResourceFrame::Chunk(chunk) => self.handle_chunk(from, chunk),
            ResourceFrame::Ack { id, index } => self.handle_ack(from, id, index),
            ResourceFrame::RequestMissing { id, indices } => {
                self.handle_request_missing(from, id, indices)
            }
            ResourceFrame::Complete { id } => self.handle_complete(from, id),
        }
    }

    fn handle_offer(
        &mut self,
        from: EndpointId,
        offer: ResourceOffer,
    ) -> Result<(), ResourceError> {
        let key = offer.id.to_string();
        if self.repeated_offer(from, offer.id) {
            return Ok(());
        }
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
        let receiver = ResourceReceiver::new(offer)?;
        let mut requested = BTreeSet::new();
        if let Some(request) = managed::next_request(&receiver, &mut requested) {
            self.outbound.push_back(ResourceOutbound {
                destination: from,
                frame: request,
            });
        }
        self.incoming.insert(
            key.clone(),
            IncomingTransfer {
                remote: from,
                receiver,
                persisted_chunks: 0,
                persisted_bytes: 0,
                requested,
            },
        );
        match self.persist() {
            Ok(()) => Ok(()),
            Err(error) => Err(self.handle_persist_failure(&key, error)),
        }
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
        let held = complete
            && self.holds()
            && self.incoming.get(&key).is_some_and(|entry| {
                entry
                    .receiver
                    .chunks()
                    .get(&0)
                    .is_some_and(|head| head.starts_with(&net_access::content::OBJECT_MAGIC))
            });
        if !held {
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
        let should_persist = if complete {
            let assembled = self
                .incoming
                .get_mut(&key)
                .map(|entry| {
                    let offer = entry.receiver.offer().clone();
                    (entry.receiver.assemble(), offer)
                })
                .ok_or(ResourceError::UnknownChunk)?;
            let _removed = self.incoming.remove(&key);
            match assembled {
                (Ok(content), offer) => {
                    if held {
                        self.hold(offer.id, from, content);
                    } else {
                        self.store_completed_payload(key.clone(), content);
                    }
                    self.push_completed(
                        &key,
                        "incoming",
                        "complete",
                        offer.chunk_count,
                        offer.chunk_count,
                        offer.total_size,
                        offer.total_size,
                    );
                    if !held {
                        self.outbound.push_back(ResourceOutbound {
                            destination: from,
                            frame: ResourceFrame::Complete { id: offer.id },
                        });
                    }
                }
                (Err(_), offer) => {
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
            true
        } else if added {
            let persisted = self.incoming.get(&key).ok_or(ResourceError::UnknownChunk)?;
            let received = persisted.receiver.received_count();
            let bytes = persisted.receiver.bytes_received();
            let delta_chunks = received.saturating_sub(persisted.persisted_chunks);
            let delta_bytes = bytes.saturating_sub(persisted.persisted_bytes);
            received <= PERSIST_EARLY_CHUNKS
                || delta_chunks >= PERSIST_CHECKPOINT_CHUNKS
                || delta_bytes >= PERSIST_CHECKPOINT_BYTES
        } else {
            false
        };
        if should_persist {
            match self.persist() {
                Ok(()) => Ok(()),
                Err(error) => Err(self.handle_persist_failure(&key, error)),
            }
        } else {
            Ok(())
        }
    }

    fn handle_ack(
        &mut self,
        from: EndpointId,
        id: ResourceId,
        index: u32,
    ) -> Result<(), ResourceError> {
        let key = id.to_string();
        let awaits = self.awaits_receipt(&key);
        if let Some(transfer) = self.outgoing.get_mut(&key) {
            if transfer.remote != from {
                return Ok(());
            }
            let _new = transfer.sender.acknowledge(index)?;
            if transfer.sender.is_complete() && !awaits {
                let offer = transfer.sender.offer().clone();
                let content = transfer.sender.content().to_vec();
                let _removed = self.outgoing.remove(&key);
                self.store_completed_payload(key.clone(), content);
                self.push_completed(
                    &key,
                    "outgoing",
                    "complete",
                    offer.chunk_count,
                    offer.chunk_count,
                    offer.total_size,
                    offer.total_size,
                );
                let _ignored = self.persist();
            }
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
            self.store_completed_payload(key.clone(), transfer.sender.content().to_vec());
            self.push_completed(
                &key,
                "outgoing",
                "complete",
                offer.chunk_count,
                offer.chunk_count,
                offer.total_size,
                offer.total_size,
            );
            let _ignored = self.persist();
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
        self.outgoing
            .get(id)
            .map(|transfer| transfer.sender.content())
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
            let missing: BTreeSet<u32> = transfer.sender.missing_indices().into_iter().collect();
            let acked = offer
                .chunk_count
                .saturating_sub(u32::try_from(missing.len()).unwrap_or(u32::MAX));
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
        rows
    }

    fn handle_persist_failure(&mut self, key: &str, error: ResourceError) -> ResourceError {
        if matches!(error, ResourceError::LimitExceeded(_)) {
            if let Some(transfer) = self.incoming.remove(key) {
                let offer = transfer.receiver.offer().clone();
                let received =
                    u32::try_from(transfer.receiver.received_count()).unwrap_or(u32::MAX);
                let bytes = transfer.receiver.bytes_received();
                self.push_completed(
                    key,
                    "incoming",
                    "failed",
                    received,
                    offer.chunk_count,
                    bytes,
                    offer.total_size,
                );
            }
            let _ignored = self.persist();
        }
        error
    }

    fn persist(&mut self) -> Result<(), ResourceError> {
        let Some(path) = self.path.clone() else {
            return Ok(());
        };
        let outgoing = self
            .outgoing
            .values()
            .map(|transfer| PersistedOutgoing {
                remote_hex: encode_hex(transfer.remote.as_bytes()),
                content_hex: encode_hex(transfer.sender.content()),
            })
            .collect();
        let incoming = self
            .incoming
            .values()
            .map(|transfer| {
                let offer = transfer.receiver.offer();
                let chunks = transfer
                    .receiver
                    .chunks()
                    .iter()
                    .map(|(index, data)| PersistedChunk {
                        index: *index,
                        data_hex: encode_hex(data),
                    })
                    .collect();
                PersistedIncoming {
                    offer_hex: encode_hex(&offer.encode().unwrap_or_default()),
                    remote_hex: encode_hex(transfer.remote.as_bytes()),
                    chunks: Some(chunks),
                }
            })
            .collect();
        let completed = self
            .completed_payload_order
            .iter()
            .filter_map(|id| {
                self.completed_payloads
                    .get(id)
                    .map(|content| PersistedCompleted {
                        id: id.clone(),
                        content_hex: encode_hex(content),
                    })
            })
            .collect();
        let stored = PersistedState {
            version: RESOURCE_STATE_VERSION,
            incoming,
            outgoing,
            completed,
        };
        let bytes = serde_json::to_vec_pretty(&stored)
            .map_err(|_| ResourceError::InvalidEncoding("resource persistence failed"))?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > self.state_byte_limit {
            return Err(ResourceError::LimitExceeded("resource persistence state"));
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|_| ResourceError::InvalidEncoding("resource persistence failed"))?;
        }
        let temp = path.with_extension("tmp");
        {
            let mut file = File::create(&temp)
                .map_err(|_| ResourceError::InvalidEncoding("resource persistence failed"))?;
            file.write_all(&bytes)
                .map_err(|_| ResourceError::InvalidEncoding("resource persistence failed"))?;
            file.sync_all()
                .map_err(|_| ResourceError::InvalidEncoding("resource persistence failed"))?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _permissions = fs::set_permissions(&temp, fs::Permissions::from_mode(0o600));
        }
        replace_state_file(&temp, &path)
            .map_err(|_| ResourceError::InvalidEncoding("resource persistence failed"))?;
        for transfer in self.incoming.values_mut() {
            transfer.persisted_chunks = transfer.receiver.received_count();
            transfer.persisted_bytes = transfer.receiver.bytes_received();
        }
        Ok(())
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
fn restore_outgoing(persisted: &PersistedOutgoing) -> Option<(String, OutgoingTransfer)> {
    let content = decode_hex(&persisted.content_hex).ok()?;
    let remote_bytes = decode_hex(&persisted.remote_hex).ok()?;
    let remote_array: [u8; 16] = remote_bytes.try_into().ok()?;
    let sender = ResourceSender::new(content, DEFAULT_RESOURCE_CHUNK_SIZE).ok()?;
    let id = sender.offer().id.to_string();
    Some((
        id,
        OutgoingTransfer {
            remote: EndpointId::from_bytes(remote_array),
            sender,
        },
    ))
}

/// Restores one persisted incoming transfer, dropping invalid entries.
fn restore_incoming(persisted: &PersistedIncoming) -> Option<IncomingTransfer> {
    let offer_bytes = decode_hex(&persisted.offer_hex).ok()?;
    let offer = ResourceOffer::decode(&offer_bytes).ok()?;
    let remote_bytes = decode_hex(&persisted.remote_hex).ok()?;
    let remote_array: [u8; 16] = remote_bytes.try_into().ok()?;
    let mut receiver = ResourceReceiver::new(offer).ok()?;
    if let Some(chunks) = &persisted.chunks {
        if chunks.len() > usize::try_from(receiver.offer().chunk_count).ok()? {
            return None;
        }
        for chunk in chunks {
            let data = decode_hex(&chunk.data_hex).ok()?;
            let _added = receiver
                .accept_chunk(&net_resource::ResourceChunk {
                    id: receiver.offer().id,
                    index: chunk.index,
                    data,
                })
                .ok()?;
        }
    }
    let persisted_chunks = receiver.received_count();
    let persisted_bytes = receiver.bytes_received();
    Some(IncomingTransfer {
        remote: EndpointId::from_bytes(remote_array),
        receiver,
        persisted_chunks,
        persisted_bytes,
        requested: BTreeSet::new(),
    })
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

#[derive(Debug, Serialize, Deserialize)]
struct PersistedState {
    version: u32,
    incoming: Vec<PersistedIncoming>,
    #[serde(default)]
    outgoing: Vec<PersistedOutgoing>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    completed: Vec<PersistedCompleted>,
}

#[derive(Debug, Serialize, Deserialize)]
struct PersistedCompleted {
    id: String,
    content_hex: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct PersistedOutgoing {
    remote_hex: String,
    content_hex: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct PersistedIncoming {
    offer_hex: String,
    remote_hex: String,
    chunks: Option<Vec<PersistedChunk>>,
}

#[derive(Debug, Serialize, Deserialize)]
struct PersistedChunk {
    index: u32,
    data_hex: String,
}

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
    use net_resource::ResourceFrame;

    #[test]
    fn transfer_persists_partial_chunks_and_resumes_after_reopen() {
        static NEXT_DIR: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
        let sequence = NEXT_DIR.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "quantlinks-resource-{}-{sequence}",
            std::process::id()
        ));
        let a = EndpointId::from_bytes([1; 16]);
        let b = EndpointId::from_bytes([2; 16]);
        let content: Vec<u8> = (0..600_u32)
            .map(|value| u8::try_from(value % 251).unwrap())
            .collect();
        let mut sender = ResourceRuntime::open(None).unwrap();
        let id = sender.start_outgoing(b, content.clone()).unwrap();
        let mut receiver = ResourceRuntime::open(Some(&dir)).unwrap();

        let offer = sender.drain_outbound().remove(0);
        receiver.handle_frame(a, offer.frame).unwrap();
        let request = receiver.drain_outbound().remove(0);
        sender.handle_frame(b, request.frame).unwrap();

        let chunks = sender.drain_outbound();
        assert!(chunks.len() > 2);
        for chunk in chunks.iter().take(2) {
            receiver.handle_frame(a, chunk.frame.clone()).unwrap();
        }
        let acks = receiver.drain_outbound();
        for ack in acks {
            sender.handle_frame(b, ack.frame).unwrap();
        }
        let partial = receiver.statuses();
        assert_eq!(partial.len(), 1);
        assert_eq!(partial[0].state, "receiving");
        assert!(partial[0].chunks_received >= 2);
        drop(receiver);

        let mut reopened = ResourceRuntime::open(Some(&dir)).unwrap();
        let resumed = reopened.statuses();
        assert_eq!(resumed.len(), 1);
        assert_eq!(resumed[0].resource_id, id);
        let remaining: Vec<ResourceOutbound> = chunks.into_iter().skip(2).collect();
        for chunk in remaining {
            reopened.handle_frame(a, chunk.frame).unwrap();
        }
        assert_eq!(reopened.completed_payload(&id).unwrap(), content.as_slice());
        let finished = reopened.statuses();
        assert!(finished.iter().any(|row| row.state == "complete"));
        let outbound = reopened.drain_outbound();
        assert!(
            outbound
                .iter()
                .any(|item| matches!(item.frame, ResourceFrame::Complete { .. }))
        );
        let _removed = fs::remove_dir_all(&dir);
    }

    #[test]
    fn completed_payloads_are_bounded_and_consumable() {
        let mut runtime = ResourceRuntime::open(None).unwrap();
        let ids: Vec<String> = (0..MAX_COMPLETED_PAYLOADS + 2)
            .map(|index| format!("id-{index}"))
            .collect();
        for (index, id) in ids.iter().enumerate() {
            runtime
                .store_completed_payload(id.clone(), vec![u8::try_from(index).unwrap_or(0); 256]);
        }
        assert_eq!(runtime.completed_payloads.len(), MAX_COMPLETED_PAYLOADS);
        assert!(runtime.completed_payload(&ids[0]).is_none());
        assert!(runtime.completed_payload(ids.last().unwrap()).is_some());
        assert_eq!(
            runtime.completed_payload_bytes,
            MAX_COMPLETED_PAYLOADS.saturating_mul(256)
        );

        let taken = runtime.take_completed_payload(ids.last().unwrap()).unwrap();
        assert_eq!(taken.len(), 256);
        assert!(runtime.completed_payload(ids.last().unwrap()).is_none());
        assert!(runtime.completed_payload_order.len() < MAX_COMPLETED_PAYLOADS);

        runtime.store_completed_payload(
            String::from("huge"),
            vec![0_u8; MAX_COMPLETED_PAYLOAD_BYTES.saturating_add(1)],
        );
        assert!(runtime.completed_payload("huge").is_none());
        assert!(runtime.completed_payload_bytes <= MAX_COMPLETED_PAYLOAD_BYTES);
    }

    #[test]
    fn state_byte_limit_fails_transfer_without_writing_oversized_state() {
        static NEXT_DIR: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
        let sequence = NEXT_DIR.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "quantlinks-resource-limit-{}-{sequence}",
            std::process::id()
        ));
        let _removed = fs::remove_dir_all(&dir);
        let a = EndpointId::from_bytes([1; 16]);
        let b = EndpointId::from_bytes([2; 16]);
        let content: Vec<u8> = (0..600_u32)
            .map(|value| u8::try_from(value % 251).unwrap_or(0))
            .collect();
        let mut sender = ResourceRuntime::open(None).unwrap();
        let _id = sender.start_outgoing(b, content).unwrap();
        let offer = sender.drain_outbound().remove(0);

        let mut receiver = ResourceRuntime::open(Some(&dir)).unwrap();
        receiver.handle_frame(a, offer.frame.clone()).unwrap();
        receiver.state_byte_limit = 64;
        let request = receiver.drain_outbound().remove(0);
        sender.handle_frame(b, request.frame).unwrap();
        let chunks = sender.drain_outbound();
        let error = receiver
            .handle_frame(a, chunks[0].frame.clone())
            .expect_err("state limit must fail the transfer");
        assert!(matches!(error, ResourceError::LimitExceeded(_)));
        assert!(receiver.incoming.is_empty());
        assert!(receiver.statuses().iter().any(|row| row.state == "failed"));
        let persisted = fs::read_to_string(dir.join(RESOURCE_STATE_FILE_NAME)).unwrap();
        assert!(persisted.len() <= 64);
        let _cleanup = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ignores_resource_frames_from_unbound_peers() {
        let a = EndpointId::from_bytes([1; 16]);
        let b = EndpointId::from_bytes([2; 16]);
        let eve = EndpointId::from_bytes([9; 16]);
        let content: Vec<u8> = (0..300_u32)
            .map(|value| u8::try_from(value % 251).unwrap())
            .collect();
        let mut sender = ResourceRuntime::open(None).unwrap();
        let id = sender.start_outgoing(b, content.clone()).unwrap();
        let mut receiver = ResourceRuntime::open(None).unwrap();

        let offer = sender.drain_outbound().remove(0);
        let ResourceFrame::Offer(resource_offer) = offer.frame.clone() else {
            panic!("expected offer");
        };
        receiver.handle_frame(a, offer.frame).unwrap();
        let request = receiver.drain_outbound().remove(0);
        sender.handle_frame(eve, request.frame.clone()).unwrap();
        assert_eq!(sender.drain_outbound(), Vec::new());
        sender.handle_frame(b, request.frame).unwrap();
        let chunks = sender.drain_outbound();
        assert_ne!(chunks, Vec::new());

        receiver.handle_frame(eve, chunks[0].frame.clone()).unwrap();
        assert_eq!(receiver.drain_outbound(), Vec::new());
        receiver.handle_frame(a, chunks[0].frame.clone()).unwrap();
        let ack = receiver.drain_outbound().remove(0);
        sender.handle_frame(eve, ack.frame.clone()).unwrap();
        assert_eq!(sender.statuses()[0].chunks_received, 0);
        sender.handle_frame(b, ack.frame).unwrap();
        assert!(sender.statuses()[0].chunks_received >= 1);

        let complete = ResourceFrame::Complete {
            id: resource_offer.id,
        };
        sender.handle_frame(eve, complete.clone()).unwrap();
        assert!(sender.outgoing.contains_key(&id));
        for chunk in chunks.into_iter().skip(1) {
            receiver.handle_frame(a, chunk.frame).unwrap();
        }
        for outbound_ack in receiver.drain_outbound() {
            if matches!(outbound_ack.frame, ResourceFrame::Ack { .. }) {
                sender.handle_frame(b, outbound_ack.frame).unwrap();
            }
        }
        assert_eq!(receiver.completed_payload(&id).unwrap(), content.as_slice());
        sender.handle_frame(eve, complete.clone()).unwrap();
        sender.handle_frame(b, complete).unwrap();
        assert!(
            sender
                .statuses()
                .iter()
                .any(|row| row.resource_id == id && row.state == "complete")
        );
    }

    #[test]
    fn caps_incoming_transfers_per_peer() {
        let a = EndpointId::from_bytes([1; 16]);
        let mut receiver = ResourceRuntime::open(None).unwrap();
        for index in 0..MAX_INCOMING_PER_PEER {
            let mut sender = ResourceRuntime::open(None).unwrap();
            let content = vec![u8::try_from(index).unwrap(); 32];
            let _id = sender
                .start_outgoing(EndpointId::from_bytes([2; 16]), content)
                .unwrap();
            let offer = sender.drain_outbound().remove(0);
            receiver.handle_frame(a, offer.frame).unwrap();
        }
        let mut extra = ResourceRuntime::open(None).unwrap();
        let _id = extra
            .start_outgoing(EndpointId::from_bytes([2; 16]), vec![7; 32])
            .unwrap();
        let offer = extra.drain_outbound().remove(0);
        let error = receiver
            .handle_frame(a, offer.frame)
            .expect_err("per-peer incoming cap");
        assert!(matches!(error, ResourceError::LimitExceeded(_)));
        assert_eq!(receiver.incoming.len(), MAX_INCOMING_PER_PEER);
    }

    #[test]
    fn outgoing_payload_survives_reopen_and_is_readable() {
        static NEXT_DIR: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
        let sequence = NEXT_DIR.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "quantlinks-resource-out-{}-{sequence}",
            std::process::id()
        ));
        let remote = EndpointId::from_bytes([2; 16]);
        let content = vec![9_u8; 300];
        let mut sender = ResourceRuntime::open(Some(&dir)).unwrap();
        let id = sender.start_outgoing(remote, content.clone()).unwrap();
        assert_eq!(sender.local_payload(&id).unwrap(), content.as_slice());
        drop(sender);

        let mut reopened = ResourceRuntime::open(Some(&dir)).unwrap();
        assert_eq!(reopened.local_payload(&id).unwrap(), content.as_slice());
        let offer = reopened.drain_outbound();
        assert_eq!(offer.len(), 1);
        assert_eq!(offer[0].destination, remote);
        let _removed = fs::remove_dir_all(&dir);
    }

    #[test]
    fn completed_payload_survives_reopen_for_preview() {
        static NEXT_DIR: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
        let sequence = NEXT_DIR.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "quantlinks-resource-complete-{}-{sequence}",
            std::process::id()
        ));
        let remote = EndpointId::from_bytes([2; 16]);
        let content = vec![7_u8; 300];
        let mut sender = ResourceRuntime::open(Some(&dir)).unwrap();
        let id = sender.start_outgoing(remote, content.clone()).unwrap();
        sender.store_completed_payload(id.clone(), content.clone());
        sender.outgoing.remove(&id);
        sender.persist().unwrap();
        drop(sender);

        let reopened = ResourceRuntime::open(Some(&dir)).unwrap();
        assert_eq!(reopened.local_payload(&id).unwrap(), content.as_slice());
        let _removed = fs::remove_dir_all(&dir);
    }
}
