// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Continuation, duplicate handling, and delivery receipts for access
//! objects carried by the resource runtime.

#![allow(
    clippy::redundant_pub_crate,
    clippy::doc_markdown,
    clippy::single_match_else,
    clippy::shadow_reuse,
    clippy::let_underscore_must_use,
    clippy::too_long_first_doc_paragraph,
    reason = "internal delivery plumbing shares crate-visible helpers"
)]

use super::{
    BTreeMap, BTreeSet, EndpointId, IncomingTransfer, ResourceError, ResourceFrame, ResourceId,
    ResourceOffer, ResourceOutbound, ResourceReceiver, ResourceRuntime, String, ToString, Vec,
    VecDeque,
};

const MAX_HELD: usize = 8;
const MAX_SETTLED: usize = 64;
const MAX_PROBES: usize = 16;
const MAX_PROBES_PER_PEER: usize = 4;
const PROBE_RETRY_MS: u64 = 5_000;
const PROBE_LIFETIME_MS: u64 = 120_000;

/// A bare offer whose first chunk alone decides its admission path.
#[derive(Debug, Clone)]
struct Probe {
    from: EndpointId,
    offer: ResourceOffer,
    started: Option<u64>,
    due: u64,
}

#[derive(Debug, Default, Clone)]
pub(super) struct Managed {
    enabled: bool,
    outgoing: BTreeMap<String, bool>,
    held: BTreeMap<String, (ResourceId, EndpointId, Vec<u8>, bool)>,
    settled: VecDeque<(ResourceId, EndpointId)>,
    probes: BTreeMap<String, Probe>,
}

pub(crate) enum ManagedState {
    Sending(u64),
    Complete,
    Gone,
}

/// Asks for the next batch once the outstanding batch has all arrived.
pub(super) fn continue_transfer(
    transfer: &mut IncomingTransfer,
    index: u32,
) -> Option<ResourceFrame> {
    transfer.requested.remove(&index);
    if transfer.requested.is_empty() && !transfer.receiver.is_complete() {
        next_request(&transfer.receiver, &mut transfer.requested)
    } else {
        None
    }
}

pub(super) fn next_request(
    receiver: &ResourceReceiver,
    requested: &mut BTreeSet<u32>,
) -> Option<ResourceFrame> {
    let frame = receiver.missing_request().ok()?;
    if let ResourceFrame::RequestMissing { indices, .. } = &frame {
        *requested = indices.iter().copied().collect();
    }
    Some(frame)
}

fn probe_request(id: ResourceId) -> ResourceFrame {
    ResourceFrame::RequestMissing {
        id,
        indices: alloc::vec![0],
    }
}

impl ResourceRuntime {
    pub(crate) fn managed_by_access(&mut self, enabled: bool) {
        self.managed = Managed {
            enabled,
            ..Managed::default()
        };
        if !enabled {
            self.incoming.clear();
        }
    }

    pub(crate) fn start_managed(
        &mut self,
        destination: EndpointId,
        content: Vec<u8>,
    ) -> Result<String, ResourceError> {
        let id = self.start_bare(destination, content)?;
        self.managed.outgoing.insert(id.clone(), false);
        Ok(id)
    }

    pub(crate) fn outgoing_state(&self, id: &str) -> ManagedState {
        match self.managed.outgoing.get(id) {
            Some(true) => ManagedState::Complete,
            Some(false) => match self.outgoing.get(id) {
                Some(transfer) => {
                    ManagedState::Sending(transfer.sender.acknowledged_count() as u64)
                }
                None => ManagedState::Gone,
            },
            None => ManagedState::Gone,
        }
    }

    pub(crate) fn cancel_outgoing(&mut self, id: &str) {
        self.managed.outgoing.remove(id);
        self.outgoing.remove(id);
    }

    pub(crate) fn take_managed(&mut self) -> Vec<(String, EndpointId, Vec<u8>)> {
        self.managed
            .held
            .iter_mut()
            .filter(|(_, (_, _, _, taken))| !*taken)
            .map(|(key, (_, from, bytes, taken))| {
                *taken = true;
                (key.clone(), *from, core::mem::take(bytes))
            })
            .collect()
    }

    /// Releases the receipt only after the consumer stored the object.
    pub(crate) fn settle_managed(&mut self, key: &str, stored: bool) {
        let Some((id, from, _, _)) = self.managed.held.remove(key) else {
            return;
        };
        if stored {
            self.reply(from, ResourceFrame::Complete { id });
        } else {
            // Let a later offer be considered again.
            return;
        }
        if self.managed.settled.len() >= MAX_SETTLED {
            self.managed.settled.pop_front();
        }
        self.managed.settled.push_back((id, from));
    }

    fn reply(&mut self, destination: EndpointId, frame: ResourceFrame) {
        self.outbound
            .push_back(ResourceOutbound { destination, frame });
    }

    /// Handles a repeated offer. Returns true when it was answered.
    pub(super) fn repeated_offer(&mut self, from: EndpointId, id: ResourceId) -> bool {
        let key = id.to_string();
        if let Some(transfer) = self.incoming.get_mut(&key) {
            if transfer.remote == from
                && let Some(frame) = next_request(&transfer.receiver, &mut transfer.requested)
            {
                self.reply(from, frame);
            }
            return true;
        }
        if let Some(probe) = self.managed.probes.get(&key) {
            if probe.from == from {
                self.reply(from, probe_request(id));
            }
            return true;
        }
        if self.managed.held.contains_key(&key) {
            return true;
        }
        if self.managed.settled.contains(&(id, from)) {
            self.reply(from, ResourceFrame::Complete { id });
            return true;
        }
        false
    }

    /// Whether a bare offer could be an access object.
    pub(super) fn may_probe(&self, offer: &ResourceOffer) -> bool {
        self.managed.enabled
            && offer.total_size >= 4
            && offer.total_size <= net_access::delivery::MAX_RADIO_OBJECT_BYTES
            && offer.chunk_size >= 4
    }

    /// Requests only the first chunk of a bare offer.
    pub(super) fn start_probe(
        &mut self,
        from: EndpointId,
        offer: ResourceOffer,
    ) -> Result<(), ResourceError> {
        offer.validate()?;
        if self.managed.probes.len() >= MAX_PROBES
            || self
                .managed
                .probes
                .values()
                .filter(|probe| probe.from == from)
                .count()
                >= MAX_PROBES_PER_PEER
        {
            return Err(ResourceError::LimitExceeded("active incoming transfers"));
        }
        let id = offer.id;
        self.managed.probes.insert(
            id.to_string(),
            Probe {
                from,
                offer,
                started: None,
                due: 0,
            },
        );
        self.reply(from, probe_request(id));
        Ok(())
    }

    /// Classifies a probed offer. Returns the chunk when it belongs on the
    /// access path; any other content waits for the user's consent.
    pub(super) fn probe_chunk(
        &mut self,
        from: EndpointId,
        chunk: net_resource::ResourceChunk,
    ) -> Result<Option<net_resource::ResourceChunk>, ResourceError> {
        let key = chunk.id.to_string();
        let Some(probe) = self.managed.probes.get(&key) else {
            return Ok(Some(chunk));
        };
        if probe.from != from || chunk.index != 0 {
            return Ok(None);
        }
        let mut receiver = ResourceReceiver::new(probe.offer.clone())?;
        receiver.accept_chunk(&chunk)?;
        let Some(probe) = self.managed.probes.remove(&key) else {
            return Ok(None);
        };
        if !chunk.data.starts_with(&net_access::content::OBJECT_MAGIC) {
            self.consent_bare_offer(from, probe.offer)?;
            return Ok(None);
        }
        self.admit_managed(from, probe.offer)?;
        Ok(Some(chunk))
    }

    pub(super) fn expire_probes(&mut self, now: u64) {
        let mut retries = Vec::new();
        self.managed.probes.retain(|_, probe| {
            let Some(started) = probe.started else {
                probe.started = Some(now);
                probe.due = now + PROBE_RETRY_MS;
                return true;
            };
            if now.saturating_sub(started) > PROBE_LIFETIME_MS {
                return false;
            }
            if now >= probe.due {
                probe.due = now + PROBE_RETRY_MS;
                retries.push((probe.from, probe.offer.id));
            }
            true
        });
        for (peer, id) in retries {
            let item = ResourceOutbound {
                destination: peer,
                frame: probe_request(id),
            };
            if !self.outbound.contains(&item) {
                self.outbound.push_back(item);
            }
        }
    }

    pub(super) fn hold(&mut self, id: ResourceId, from: EndpointId, content: Vec<u8>) {
        if self.managed.held.len() < MAX_HELD {
            self.managed
                .held
                .insert(id.to_string(), (id, from, content, false));
        }
    }

    pub(super) fn receipt(&mut self, key: &str) {
        if let Some(done) = self.managed.outgoing.get_mut(key) {
            *done = true;
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "fixed test fixtures")]

    use super::*;

    fn shuttle(a: &mut ResourceRuntime, b: &mut ResourceRuntime) {
        let (left, right) = (
            EndpointId::from_bytes([1; 16]),
            EndpointId::from_bytes([2; 16]),
        );
        loop {
            let (out, back) = (a.drain_outbound(), b.drain_outbound());
            if out.is_empty() && back.is_empty() {
                return;
            }
            for item in out {
                b.handle_frame(left, item.frame).unwrap();
            }
            for item in back {
                a.handle_frame(right, item.frame).unwrap();
            }
        }
    }

    #[test]
    fn long_transfers_continue_and_wait_for_storage() {
        let left = EndpointId::from_bytes([1; 16]);
        let right = EndpointId::from_bytes([2; 16]);
        let mut sender = ResourceRuntime::open(None).unwrap();
        let mut receiver = ResourceRuntime::open(None).unwrap();
        sender.managed_by_access(true);
        receiver.managed_by_access(true);
        let mut content = alloc::vec![5_u8; 100_000];
        content[..4].copy_from_slice(&net_access::content::OBJECT_MAGIC);
        let id = sender.start_managed(right, content.clone()).unwrap();
        let offer = sender.drain_outbound().remove(0).frame;
        receiver.handle_frame(left, offer.clone()).unwrap();
        // The first request is lost; a repeated offer recovers it.
        receiver.drain_outbound();
        receiver.handle_frame(left, offer.clone()).unwrap();
        shuttle(&mut sender, &mut receiver);

        assert!(matches!(
            sender.outgoing_state(&id),
            ManagedState::Sending(_)
        ));
        assert!(receiver.completed_payload(&id).is_none());
        assert!(sender.local_payload(&id).is_none());
        let held = receiver.take_managed();
        assert_eq!(held, alloc::vec![(id.clone(), left, content)]);
        receiver.settle_managed(&id, true);
        shuttle(&mut sender, &mut receiver);
        assert!(matches!(sender.outgoing_state(&id), ManagedState::Complete));
        assert!(sender.local_payload(&id).is_none());
        assert_eq!(receiver.transfers().len(), 0);
        receiver.handle_frame(left, offer).unwrap();
        assert!(matches!(
            receiver.drain_outbound()[0].frame,
            ResourceFrame::Complete { .. }
        ));
    }

    #[test]
    fn probe_reads_only_the_first_chunk_and_gates_other_content() {
        let right = EndpointId::from_bytes([2; 16]);
        let mut sender = ResourceRuntime::open(None).unwrap();
        let mut receiver = ResourceRuntime::open(None).unwrap();
        receiver.managed_by_access(true);
        let id = sender.start_bare(right, alloc::vec![5_u8; 1_000]).unwrap();
        shuttle(&mut sender, &mut receiver);
        assert_eq!(sender.statuses()[0].chunks_received, 0);
        assert!(receiver.incoming.is_empty());
        assert_eq!(receiver.statuses()[0].state, "pending");
        assert!(receiver.local_payload(&id).is_none());

        receiver.accept_offer(&id).unwrap();
        shuttle(&mut sender, &mut receiver);
        assert_eq!(receiver.completed_payload(&id).unwrap().len(), 1_000);
        assert_eq!(sender.statuses()[0].state, "complete");
    }
}
