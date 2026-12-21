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
use std::fs;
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
const MAX_RESOURCE_STATE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_COMPLETED_HISTORY: usize = 32;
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
    incoming: BTreeMap<String, IncomingTransfer>,
    outgoing: BTreeMap<String, OutgoingTransfer>,
    completed: Vec<ResourceTransferStatus>,
    completed_payloads: BTreeMap<String, Vec<u8>>,
    outbound: VecDeque<ResourceOutbound>,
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
            return Err(DaemonError::Journal(String::from(
                "resource state file exceeds size limit",
            )));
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
            let offer_bytes = decode_hex(&persisted.offer_hex).map_err(|_| {
                DaemonError::Journal(String::from("invalid persisted resource offer"))
            })?;
            let offer = ResourceOffer::decode(&offer_bytes).map_err(|_| {
                DaemonError::Journal(String::from("invalid persisted resource offer"))
            })?;
            let remote_bytes = decode_hex(&persisted.remote_hex).map_err(|_| {
                DaemonError::Journal(String::from("invalid persisted resource peer"))
            })?;
            let remote_array: [u8; 16] = remote_bytes.try_into().map_err(|_| {
                DaemonError::Journal(String::from("invalid persisted resource peer"))
            })?;
            let mut receiver = ResourceReceiver::new(offer).map_err(|_| {
                DaemonError::Journal(String::from("invalid persisted resource receiver"))
            })?;
            if let Some(last) = persisted.chunks {
                for chunk in last {
                    let data = decode_hex(&chunk.data_hex).map_err(|_| {
                        DaemonError::Journal(String::from("invalid persisted resource chunk"))
                    })?;
                    receiver
                        .accept_chunk(&net_resource::ResourceChunk {
                            id: receiver.offer().id,
                            index: chunk.index,
                            data,
                        })
                        .map_err(|_| {
                            DaemonError::Journal(String::from("invalid persisted resource chunk"))
                        })?;
                }
            }
            runtime.incoming.insert(
                receiver.offer().id.to_string(),
                IncomingTransfer {
                    remote: EndpointId::from_bytes(remote_array),
                    receiver,
                },
            );
        }
        Ok(runtime)
    }

    fn empty(path: Option<PathBuf>) -> Self {
        Self {
            path,
            incoming: BTreeMap::new(),
            outgoing: BTreeMap::new(),
            completed: Vec::new(),
            completed_payloads: BTreeMap::new(),
            outbound: VecDeque::new(),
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
            ResourceFrame::Ack { id, index } => self.handle_ack(id, index),
            ResourceFrame::RequestMissing { id, indices } => {
                self.handle_request_missing(from, id, indices)
            }
            ResourceFrame::Complete { id } => self.handle_complete(id),
        }
    }

    fn handle_offer(
        &mut self,
        from: EndpointId,
        offer: ResourceOffer,
    ) -> Result<(), ResourceError> {
        let key = offer.id.to_string();
        if self.incoming.contains_key(&key) {
            return Ok(());
        }
        if self.incoming.len() >= MAX_RESOURCE_TRANSFERS {
            return Err(ResourceError::LimitExceeded("active incoming transfers"));
        }
        let receiver = ResourceReceiver::new(offer)?;
        if let Ok(request) = receiver.missing_request() {
            self.outbound.push_back(ResourceOutbound {
                destination: from,
                frame: request,
            });
        }
        self.incoming.insert(
            key,
            IncomingTransfer {
                remote: from,
                receiver,
            },
        );
        self.persist()
            .map_err(|_| ResourceError::InvalidEncoding("resource persistence failed"))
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
        transfer.remote = from;
        let added = transfer.receiver.accept_chunk(&chunk)?;
        if added {
            self.outbound.push_back(ResourceOutbound {
                destination: from,
                frame: ResourceFrame::Ack {
                    id: chunk.id,
                    index: chunk.index,
                },
            });
        }
        if transfer.receiver.is_complete() {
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
                    self.completed_payloads.insert(key.clone(), content);
                    if self.completed_payloads.len() > MAX_COMPLETED_HISTORY {
                        if let Some(first) = self.completed_payloads.keys().next().cloned() {
                            drop(self.completed_payloads.remove(&first));
                        }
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
                    self.outbound.push_back(ResourceOutbound {
                        destination: from,
                        frame: ResourceFrame::Complete { id: offer.id },
                    });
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
        }
        self.persist()
            .map_err(|_| ResourceError::InvalidEncoding("resource persistence failed"))
    }

    fn handle_ack(&mut self, id: ResourceId, index: u32) -> Result<(), ResourceError> {
        let key = id.to_string();
        if let Some(transfer) = self.outgoing.get_mut(&key) {
            let _new = transfer.sender.acknowledge(index)?;
            if transfer.sender.is_complete() {
                let offer = transfer.sender.offer().clone();
                let _removed = self.outgoing.remove(&key);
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
        transfer.remote = from;
        for index in indices {
            let frame = transfer.sender.chunk_frame(index)?;
            self.outbound.push_back(ResourceOutbound {
                destination: from,
                frame,
            });
        }
        Ok(())
    }

    fn handle_complete(&mut self, id: ResourceId) -> Result<(), ResourceError> {
        let key = id.to_string();
        if let Some(transfer) = self.outgoing.remove(&key) {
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

    /// Returns a completed incoming payload by resource id.
    #[must_use]
    pub fn completed_payload(&self, id: &str) -> Option<&[u8]> {
        self.completed_payloads.get(id).map(Vec::as_slice)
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

    fn persist(&self) -> Result<(), DaemonError> {
        let Some(path) = &self.path else {
            return Ok(());
        };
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
        let stored = PersistedState {
            version: RESOURCE_STATE_VERSION,
            incoming,
        };
        let bytes = serde_json::to_vec_pretty(&stored).map_err(|error| {
            DaemonError::Journal(format!("cannot encode resource state: {error}"))
        })?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                DaemonError::Journal(format!("cannot create resource state dir: {error}"))
            })?;
        }
        let temp = path.with_extension("tmp");
        fs::write(&temp, &bytes).map_err(|error| {
            DaemonError::Journal(format!("cannot write resource state: {error}"))
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _permissions = fs::set_permissions(&temp, fs::Permissions::from_mode(0o600));
        }
        if fs::rename(&temp, path).is_err() {
            let _removed = fs::remove_file(path);
            fs::rename(&temp, path).map_err(|error| {
                DaemonError::Journal(format!("cannot replace resource state: {error}"))
            })?;
        }
        Ok(())
    }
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

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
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
}
