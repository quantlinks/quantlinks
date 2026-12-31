// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Verified event tree with deterministic branch selection.

use alloc::collections::BTreeMap;

use net_crypto::{SignatureKeyPair, VerifyingKey};

use super::GroupError;
use super::codec::{EventId, Id};
use super::event::{
    BATCH_BYTES, Event, EventBody, MAX_BATCH_EVENTS, SignedConsent, decode_batch, encode_batch,
};
use super::state::{Action, Consent, GroupState, Role};

/// Most events kept for one group, across all branches.
pub const MAX_EVENTS: usize = 2048;
/// Events reserved so revocations still fit in a nearly full log.
const RESERVED: usize = 128;
/// Most anchors sent in one head announcement.
pub const MAX_ANCHORS: usize = 24;

/// Lower ranks win a fork: owner events, then revocations, then digest.
type Rank = (bool, bool, EventId);

#[derive(Debug, Clone)]
struct Node {
    event: Event,
    /// Children ordered best first.
    children: Vec<Rank>,
}

/// Result of inserting an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inserted {
    /// Already known.
    Known,
    /// Stored on a losing branch.
    Side,
    /// Extended the current chain.
    Extended,
    /// Replaced part of the chain. Holds the events that left it, oldest first.
    Replaced(Vec<Event>),
}

/// Head announcement used to find missing events.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Head {
    /// Current head.
    pub head: EventId,
    /// Ancestors of the head, newest first and increasingly sparse.
    pub anchors: Vec<EventId>,
}

/// Events a peer is missing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Batch {
    /// Encoded events, oldest first.
    pub bytes: Vec<u8>,
    /// Number of events.
    pub count: usize,
    /// Whether more events follow this batch.
    pub more: bool,
}

/// Every verified event of one group and the state they select.
#[derive(Debug, Clone)]
pub struct GroupLog {
    nodes: BTreeMap<EventId, Node>,
    order: Vec<EventId>,
    keys: BTreeMap<Id, VerifyingKey>,
    chain: Vec<EventId>,
    state: GroupState,
    root: GroupState,
}

impl GroupLog {
    /// Creates a new group owned by `key`.
    pub fn create(
        key: &SignatureKeyPair,
        name: &str,
        entropy: Id,
        service_running: bool,
        time_ms: u64,
    ) -> Result<Self, GroupError> {
        super::state::check_name(name)?;
        let event = Event::genesis(
            key,
            time_ms,
            Action::Genesis {
                name: name.to_owned(),
                entropy,
                service_running,
            },
        )?;
        Self::from_genesis(event)
    }

    /// Starts a log from a genesis event after verifying it.
    pub fn from_genesis(event: Event) -> Result<Self, GroupError> {
        let key = event.genesis_key()?;
        let id = event.id();
        let body = event.body();
        let state = GroupState::genesis(
            event.network_id()?,
            id,
            body.author,
            body.time_ms,
            &body.action,
        )?;
        let mut keys = BTreeMap::new();
        keys.insert(body.author, key);
        let mut nodes = BTreeMap::new();
        nodes.insert(
            id,
            Node {
                event,
                children: Vec::new(),
            },
        );
        Ok(Self {
            nodes,
            order: vec![id],
            keys,
            chain: vec![id],
            root: state.clone(),
            state,
        })
    }

    /// Rebuilds a log from [`Self::to_bytes`], verifying every event.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, GroupError> {
        let mut events = decode_batch(bytes, MAX_EVENTS)?.into_iter();
        let mut log = Self::from_genesis(events.next().ok_or(GroupError::Malformed("empty log"))?)?;
        for event in events {
            log.insert(event)?;
        }
        Ok(log)
    }

    /// Serializes every stored event, parents first.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        encode_batch(self.order.iter().filter_map(|id| self.event(*id)))
    }

    /// Current state.
    #[must_use]
    pub const fn state(&self) -> &GroupState {
        &self.state
    }

    /// Network identifier.
    #[must_use]
    pub const fn network(&self) -> Id {
        self.state.network
    }

    /// The genesis event.
    #[must_use]
    pub fn genesis(&self) -> &Event {
        &self.nodes[&self.chain[0]].event
    }

    /// Current head.
    #[must_use]
    pub fn head(&self) -> EventId {
        self.chain[self.chain.len() - 1]
    }

    /// Length of the selected chain.
    #[must_use]
    pub fn len(&self) -> usize {
        self.chain.len()
    }

    /// Always false; a log holds at least its genesis.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.chain.is_empty()
    }

    /// Looks up a stored event on any branch.
    #[must_use]
    pub fn event(&self, id: EventId) -> Option<&Event> {
        self.nodes.get(&id).map(|node| &node.event)
    }

    /// Whether `id` lies on the selected chain.
    #[must_use]
    pub fn on_chain(&self, id: EventId) -> bool {
        self.event(id)
            .is_some_and(|event| self.chain.get(event.body().seq as usize) == Some(&id))
    }

    /// The selected chain, oldest first.
    pub fn chain(&self) -> impl DoubleEndedIterator<Item = &Event> + ExactSizeIterator {
        self.chain.iter().map(|id| &self.nodes[id].event)
    }

    /// Whether `member` ever belonged to the group on any branch.
    #[must_use]
    pub fn ever_member(&self, member: Id) -> bool {
        self.keys.contains_key(&member)
    }

    fn state_at(&self, id: EventId) -> Result<GroupState, GroupError> {
        if id == self.head() {
            return Ok(self.state.clone());
        }
        let mut path = Vec::new();
        let mut cursor = id;
        while cursor != self.chain[0] {
            let event = self.event(cursor).ok_or(GroupError::UnknownParent)?;
            path.push(event);
            cursor = event.body().parent;
        }
        let mut state = self.root.clone();
        for event in path.into_iter().rev() {
            let body = event.body();
            state.apply(event.id(), body.author, body.time_ms, &body.action)?;
        }
        Ok(state)
    }

    /// Verifies and stores one event.
    pub fn insert(&mut self, event: Event) -> Result<Inserted, GroupError> {
        let id = event.id();
        if self.nodes.contains_key(&id) {
            return Ok(Inserted::Known);
        }
        let body = event.body().clone();
        if body.network != self.state.network {
            return Err(GroupError::Invalid("event belongs to another group"));
        }
        let parent = self
            .event(body.parent)
            .ok_or(GroupError::UnknownParent)?
            .body()
            .seq;
        if parent.checked_add(1) != Some(body.seq) {
            return Err(GroupError::Invalid("event sequence is wrong"));
        }
        let limit = if body.action.is_revocation() {
            MAX_EVENTS
        } else {
            MAX_EVENTS - RESERVED
        };
        if self.nodes.len() >= limit {
            return Err(GroupError::Limit("group history is full"));
        }
        let key = self
            .keys
            .get(&body.author)
            .ok_or(GroupError::Denied("author is not a member of this group"))?;
        let mut next = self.state_at(body.parent)?;
        let by_owner = next.role(body.author) == Some(Role::Owner);
        // Cheap authority checks run before signature verification.
        next.apply(id, body.author, body.time_ms, &body.action)?;
        event.verify(key)?;
        if let Some((member, member_key)) = event.consent_key()? {
            self.keys.insert(member, member_key);
        }

        let rank = (!by_owner, !body.action.is_revocation(), id);
        self.nodes.insert(
            id,
            Node {
                event,
                children: Vec::new(),
            },
        );
        self.order.push(id);
        let Some(parent_node) = self.nodes.get_mut(&body.parent) else {
            return Err(GroupError::UnknownParent);
        };
        let at = parent_node.children.partition_point(|other| *other < rank);
        parent_node.children.insert(at, rank);

        if body.parent == self.head() {
            self.chain.push(id);
            self.state = next;
            return Ok(Inserted::Extended);
        }
        if at == 0 && self.on_chain(body.parent) {
            let displaced = self
                .chain
                .split_off(body.seq as usize)
                .into_iter()
                .filter_map(|old| self.event(old).cloned())
                .collect();
            self.chain.push(id);
            self.state = next;
            return Ok(Inserted::Replaced(displaced));
        }
        Ok(Inserted::Side)
    }

    /// Signs and appends an action by `key`.
    pub fn author(
        &mut self,
        key: &SignatureKeyPair,
        time_ms: u64,
        action: Action,
    ) -> Result<Event, GroupError> {
        if matches!(action, Action::Join { .. }) {
            return Err(GroupError::Invalid("joining needs signed consent"));
        }
        self.append(key, time_ms, action, None)
    }

    /// Admits an invitee using their signed consent.
    pub fn admit(
        &mut self,
        key: &SignatureKeyPair,
        time_ms: u64,
        consent: &SignedConsent,
    ) -> Result<Event, GroupError> {
        let action = Action::Join {
            consent: consent.consent.clone(),
        };
        self.append(key, time_ms, action, Some(consent))
    }

    fn append(
        &mut self,
        key: &SignatureKeyPair,
        time_ms: u64,
        action: Action,
        consent: Option<&SignedConsent>,
    ) -> Result<Event, GroupError> {
        let author = Id::of_key(key.public_key().as_bytes())?;
        let time_ms = time_ms.max(self.state.updated_ms);
        self.state.check(author, time_ms, &action)?;
        let body = EventBody {
            network: self.state.network,
            parent: self.head(),
            seq: u32::try_from(self.chain.len()).map_err(|_| GroupError::Limit("too long"))?,
            author,
            time_ms,
            action,
        };
        let event = Event::child(key, body, consent)?;
        self.insert(event.clone())?;
        Ok(event)
    }

    /// Re-applies `key`'s own events from a losing branch on the current
    /// head, skipping those no longer valid. Replacing a whole policy is
    /// skipped because it would silently undo the winning change.
    pub fn repropose(
        &mut self,
        key: &SignatureKeyPair,
        time_ms: u64,
        displaced: &[Event],
    ) -> Result<Vec<Event>, GroupError> {
        let me = Id::of_key(key.public_key().as_bytes())?;
        let mut out = Vec::new();
        for event in displaced {
            let body = event.body();
            if body.author != me || matches!(body.action, Action::SetPolicy { .. }) {
                continue;
            }
            let consent = event.consent();
            match self.append(key, time_ms, body.action.clone(), consent.as_ref()) {
                Ok(fresh) => out.push(fresh),
                Err(GroupError::Crypto) => return Err(GroupError::Crypto),
                Err(_) => {}
            }
        }
        Ok(out)
    }

    /// Prepares consent terms for an invitation.
    pub fn offer(
        &self,
        inviter: Id,
        invitee: Id,
        invite: Id,
        grant: bool,
        now_ms: u64,
        expires_ms: u64,
    ) -> Result<Consent, GroupError> {
        let consent = Consent {
            network: self.state.network,
            invite,
            inviter,
            invitee,
            grant,
            policy: self.state.policy_revision,
            expires_ms,
        };
        self.state.check(
            inviter,
            now_ms,
            &Action::Join {
                consent: consent.clone(),
            },
        )?;
        Ok(consent)
    }

    /// Announcement of the current head.
    #[must_use]
    pub fn announce(&self) -> Head {
        let mut anchors = Vec::new();
        let mut index = self.chain.len() - 1;
        let mut step = 1;
        while index > 0 && anchors.len() < MAX_ANCHORS {
            index = index.saturating_sub(step);
            anchors.push(self.chain[index]);
            if anchors.len() >= 8 {
                step *= 2;
            }
        }
        Head {
            head: self.head(),
            anchors,
        }
    }

    /// Index on the chain up to which `peer` may read: the whole chain for
    /// members, and through their removal for former members.
    fn readable(&self, peer: Id) -> Option<usize> {
        if self.state.members.contains_key(&peer) {
            return Some(self.chain.len());
        }
        if !self.ever_member(peer) {
            return None;
        }
        self.chain().enumerate().rev().find_map(|(index, event)| {
            let body = event.body();
            let left = match &body.action {
                Action::Remove { member } => *member == peer,
                Action::Leave => body.author == peer,
                _ => false,
            };
            left.then_some(index + 1)
        })
    }

    /// Events `peer` lacks given its announcement, bounded to one batch.
    #[must_use]
    pub fn missing_for(&self, peer: Id, theirs: &Head) -> Batch {
        let Some(end) = self.readable(peer) else {
            return Batch::default();
        };
        let shared = core::iter::once(&theirs.head)
            .chain(theirs.anchors.iter().take(MAX_ANCHORS))
            .find(|id| self.on_chain(**id))
            .and_then(|id| self.event(*id))
            .map_or(0, |event| event.body().seq as usize + 1);
        let mut batch = Batch::default();
        for event in self.chain().take(end).skip(shared) {
            let size = event.as_bytes().len() + 4;
            if batch.count > 0
                && (batch.bytes.len() + size > BATCH_BYTES || batch.count >= MAX_BATCH_EVENTS)
            {
                batch.more = true;
                break;
            }
            batch.bytes.extend_from_slice(&encode_batch([event]));
            batch.count += 1;
        }
        batch
    }
}
