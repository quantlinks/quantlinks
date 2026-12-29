// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! The relay core every carrier shares. Nothing here performs I/O or takes
//! the service lock.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::link::{DEAD_MS, LinkId, LinkStream, Packet};
use super::path::{FastPath, LegKind, PathLeg, PathReport, PathRequirements, RouteObservation};
use super::{
    ApplicationEndpoint, EndReason, Established, IncomingCall, LinkCall, RelayFrame, RelayPolicy,
    Rotation, Window,
};
use crate::channel::{ChannelCloser, monotonic_now};
use crate::delivery::PeerLink;
use crate::error::AccessError;
use crate::grant::GrantId;

pub(crate) const MAX_CALLS: usize = 64;
pub(crate) const MAX_CALLS_PER_GRANT: usize = 16;
const MAX_CALLS_PER_PEER: usize = 16;
const MAX_OPENING: usize = 8;
const SETUP_MS: u64 = 15_000;
const BUDGET: usize = 256;
const MAX_TOMBSTONES: usize = 512;
const MAX_WIRE: usize = 2048;
pub(crate) const CALLER: usize = 0;
pub(crate) const HOST: usize = 1;

/// Observes what the daemon knows about the route to one node.
pub type RouteProbe = Arc<dyn Fn(&str) -> RouteObservation + Send + Sync>;

/// One application's attachment to this node.
#[derive(Clone)]
pub(crate) struct Attach {
    pub(crate) grant: GrantId,
    /// Leg from the application to this node.
    pub(crate) leg: PathLeg,
    pub(crate) probe: Option<ChannelCloser>,
}

struct LinkEnd {
    peer: String,
    id: LinkId,
    stream: LinkStream,
    buffer: Vec<u8>,
    closing: Option<(u64, EndReason)>,
    reset: bool,
    silent: bool,
}

impl LinkEnd {
    fn new(peer: &str, id: LinkId, stream: LinkStream) -> End {
        End::Remote(Box::new(Self {
            peer: peer.to_owned(),
            id,
            stream,
            buffer: Vec::new(),
            closing: None,
            reset: false,
            silent: false,
        }))
    }
}

enum End {
    Waiting,
    Local(Box<Attach>),
    Remote(Box<LinkEnd>),
}

struct Side {
    end: End,
    out: VecDeque<RelayFrame>,
    /// Data travelling away from this side.
    flow: Window,
    last: Option<EndReason>,
    attached: bool,
}

impl Side {
    fn new(end: End) -> Self {
        Self {
            attached: !matches!(end, End::Waiting),
            end,
            out: VecDeque::new(),
            flow: Window::new(0),
            last: None,
        }
    }

    fn push(&mut self, frame: RelayFrame) {
        match &frame {
            RelayFrame::Credit(credit) => {
                for queued in &mut self.out {
                    if let RelayFrame::Credit(sum) = queued {
                        *sum += credit;
                        return;
                    }
                }
            }
            RelayFrame::Path(_) => self
                .out
                .retain(|queued| !matches!(queued, RelayFrame::Path(_))),
            _ => {}
        }
        self.out.push_back(frame);
    }

    fn take(&mut self) -> Option<RelayFrame> {
        self.out
            .pop_front()
            .or_else(|| self.last.take().map(RelayFrame::End))
    }

    fn remote(&self) -> Option<&str> {
        match &self.end {
            End::Remote(link) => Some(&link.peer),
            _ => None,
        }
    }

    fn local(&self) -> Option<&Attach> {
        match &self.end {
            End::Local(attach) => Some(attach),
            _ => None,
        }
    }

    fn current_leg(&mut self) -> Option<PathLeg> {
        let End::Local(attach) = &mut self.end else {
            return None;
        };
        if attach.leg.kind == LegKind::HeadlessRelay
            && let Some(probe) = &attach.probe
        {
            attach.leg.rtt_ms = probe.rtt_ms();
        }
        Some(attach.leg.clone())
    }

    fn abort(&mut self, reason: EndReason, now: u64) {
        self.out.clear();
        if let End::Remote(link) = &mut self.end {
            link.stream.discard();
            link.reset = true;
            link.closing = Some((now, reason));
            self.last = None;
        } else if self.attached {
            self.last = Some(reason);
        }
    }
}

struct Call {
    id: String,
    service_id: String,
    caller: String,
    /// Configuration when the endpoint is hosted on this node.
    endpoint: Option<ApplicationEndpoint>,
    /// The other node's leg toward its application.
    far: Option<PathLeg>,
    ready: Option<Established>,
    reported: Option<PathReport>,
    requires: PathRequirements,
    sides: [Side; 2],
    started: u64,
    active: u64,
    ended: bool,
}

impl Call {
    fn open(&mut self, ready: Established, now: u64) {
        for side in &mut self.sides {
            side.flow = Window::new(ready.limits.window_bytes);
            side.push(RelayFrame::Ready(Box::new(ready.clone())));
        }
        self.active = now;
        self.started = now;
        self.reported = Some(ready.path.clone());
        self.ready = Some(ready);
    }

    fn end(&mut self, from: Option<usize>, reason: EndReason, now: u64) {
        if self.ended {
            if matches!(reason, EndReason::Revoked | EndReason::Withdrawn) {
                for side in &mut self.sides {
                    if side.attached && (!side.out.is_empty() || side.remote().is_some()) {
                        side.abort(reason, now);
                    }
                }
            }
            return;
        }
        self.ended = true;
        let drain = reason == EndReason::Closed && self.ready.is_some();
        for (index, side) in self.sides.iter_mut().enumerate() {
            if drain && from != Some(index) {
                if let End::Remote(link) = &mut side.end {
                    link.closing = Some((now, reason));
                }
                side.last = Some(reason);
            } else {
                side.abort(reason, now);
                if from == Some(index)
                    && let End::Remote(link) = &mut side.end
                {
                    link.silent = true;
                }
            }
        }
    }

    fn forward(&mut self, from: usize, frame: RelayFrame, now: u64) {
        if self.ended {
            return;
        }
        let to = 1 - from;
        let Some(limit) = self
            .ready
            .as_ref()
            .map(|ready| ready.limits.max_frame_bytes)
        else {
            match frame {
                RelayFrame::End(reason) => self.end(Some(from), reason, now),
                _ => self.end(None, EndReason::Violation, now),
            }
            return;
        };
        match frame {
            RelayFrame::Data(bytes) => {
                if bytes.len() > limit as usize || !self.sides[from].flow.take(bytes.len()) {
                    self.end(Some(from), EndReason::Violation, now);
                    return;
                }
                self.active = now;
                self.sides[to].push(RelayFrame::Data(bytes));
            }
            RelayFrame::Credit(credit) => {
                if !self.sides[to].flow.give(credit) {
                    self.end(Some(from), EndReason::Violation, now);
                    return;
                }
                self.sides[to].push(RelayFrame::Credit(credit));
            }
            RelayFrame::End(reason) => self.end(Some(from), reason, now),
            _ => self.end(Some(from), EndReason::Violation, now),
        }
    }

    fn expire(&mut self, now: u64) {
        let age = now.saturating_sub(self.started);
        let reason = match &self.ready {
            None if age > SETUP_MS => EndReason::TimedOut,
            Some(ready)
                if now.saturating_sub(self.active) > u64::from(ready.limits.idle_secs) * 1000 =>
            {
                EndReason::Idle
            }
            Some(ready) if age > u64::from(ready.limits.lifetime_secs) * 1000 => EndReason::Expired,
            _ => return,
        };
        self.end(None, reason, now);
    }

    fn report(&mut self, path: PathReport, now: u64) {
        let (Some(before), false) = (&self.reported, self.ended) else {
            return;
        };
        if !before.changed(&path, &self.requires) {
            return;
        }
        if self.requires.end_on_degrade
            && let Err(reason) = self.requires.check(&path)
        {
            self.end(None, reason, now);
            return;
        }
        for side in &mut self.sides {
            // The node that admitted the caller keeps its own view.
            if side.remote().is_none() || self.endpoint.is_some() {
                side.push(RelayFrame::Path(Box::new(path.clone())));
            }
        }
        self.reported = Some(path);
    }
}

struct Listener {
    owner: u64,
    grant: GrantId,
    leg: PathLeg,
    out: VecDeque<RelayFrame>,
    ended: bool,
    last: Option<EndReason>,
}

impl Listener {
    fn end(&mut self, reason: EndReason) {
        if !self.ended {
            self.ended = true;
            self.out.clear();
            self.last = Some(reason);
        }
    }
}

type LinkKey = (String, LinkId);

#[derive(Default)]
pub(crate) struct State {
    policy: RelayPolicy,
    node: String,
    links: Vec<PeerLink>,
    routes: BTreeMap<String, RouteObservation>,
    route_probe: Option<RouteProbe>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
    refreshed: u64,
    listeners: BTreeMap<String, Listener>,
    calls: BTreeMap<u64, Call>,
    opening: BTreeMap<LinkKey, (LinkStream, Vec<u8>, u64)>,
    by_link: BTreeMap<LinkKey, (u64, usize)>,
    tombs: VecDeque<(LinkKey, EndReason)>,
    wire: Vec<(String, Packet)>,
    rotation: Rotation,
    next: u64,
}

impl State {
    fn fresh(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    fn live(&self) -> impl Iterator<Item = &Call> {
        self.calls.values().filter(|call| !call.ended)
    }

    pub(crate) fn hosted(&self, service_id: &str) -> bool {
        self.listeners
            .get(service_id)
            .is_some_and(|listener| !listener.ended)
    }

    pub(crate) fn active(&self, service_id: &str) -> u16 {
        self.live()
            .filter(|call| call.endpoint.is_some() && call.service_id == service_id)
            .count() as u16
    }

    fn link(&self, peer: &str) -> Option<&PeerLink> {
        self.links.iter().find(|link| link.peer == peer)
    }

    fn peer_room(&self, peer: &str) -> bool {
        self.live()
            .filter(|call| call.sides.iter().any(|side| side.remote() == Some(peer)))
            .count()
            < MAX_CALLS_PER_PEER
    }

    fn endpoint_room(&self, service_id: &str) -> Result<ApplicationEndpoint, EndReason> {
        if self.live().count() >= MAX_CALLS || self.calls.len() >= MAX_CALLS * 2 {
            return Err(EndReason::Busy);
        }
        let endpoint = self
            .policy
            .endpoint(service_id)
            .ok_or(EndReason::Withdrawn)?;
        if !self.hosted(service_id) {
            return Err(EndReason::Unavailable);
        }
        if self.active(service_id) >= endpoint.bounds().max_clients {
            return Err(EndReason::Busy);
        }
        Ok(endpoint.clone())
    }

    fn observe(&mut self, peer: &str) {
        if let Some(probe) = &self.route_probe {
            if self.routes.len() > super::MAX_PEERS * 2 {
                self.routes.clear();
            }
            let seen = probe(peer);
            self.routes.insert(peer.to_owned(), seen);
        }
    }

    fn mesh(&self, peer: &str) -> (PathLeg, FastPath) {
        let seen = self.routes.get(peer).cloned().unwrap_or_default();
        let fast = match seen.fast_path {
            FastPath::NotApplicable => FastPath::Absent,
            other => other,
        };
        let leg = PathLeg::mesh(&self.node, peer, self.link(peer), seen.route);
        (leg, fast)
    }

    /// Path an open would take now.
    pub(crate) fn preview(
        &mut self,
        service_id: &str,
        node: Option<&str>,
        leg: PathLeg,
    ) -> PathReport {
        if let Some(node) = node {
            self.observe(node);
            let (mesh, fast) = self.mesh(node);
            return PathReport::build(vec![leg, mesh], fast, false);
        }
        match self.listeners.get(service_id).filter(|known| !known.ended) {
            Some(listener) => PathReport::build(
                vec![leg, listener.leg.clone().reversed()],
                FastPath::NotApplicable,
                true,
            ),
            None => PathReport::build(vec![leg], FastPath::NotApplicable, false),
        }
    }

    pub(crate) fn admit(
        &mut self,
        service_id: &str,
        node: Option<&str>,
        caller: &Attach,
        requires: &PathRequirements,
    ) -> Result<(), EndReason> {
        if let Some(node) = node
            && !self.policy.peers.contains(node)
        {
            return Err(EndReason::Withdrawn);
        }
        let endpoint = match node {
            Some(_) => None,
            None => Some(self.endpoint_room(service_id)?),
        };
        let mine = self
            .live()
            .filter(|call| {
                call.sides[CALLER]
                    .local()
                    .is_some_and(|attach| attach.grant == caller.grant)
            })
            .count();
        if mine >= MAX_CALLS_PER_GRANT || self.live().count() >= MAX_CALLS {
            return Err(EndReason::Busy);
        }
        let path = self.preview(service_id, node, caller.leg.clone());
        requires.check(&path)?;
        if endpoint.is_none() && node.is_some_and(|node| !self.peer_room(node)) {
            return Err(EndReason::Busy);
        }
        Ok(())
    }

    fn view(&mut self, key: u64) -> Option<PathReport> {
        let peer = self.calls.get(&key)?.sides.iter().find_map(Side::remote);
        let mesh = peer.map(|peer| self.mesh(peer));
        let call = self.calls.get_mut(&key)?;
        let near = |index: usize, call: &mut Call| call.sides[index].current_leg();
        match mesh {
            None => Some(PathReport::build(
                vec![near(CALLER, call)?, near(HOST, call)?.reversed()],
                FastPath::NotApplicable,
                true,
            )),
            Some((mesh, fast)) => {
                let far = call.far.clone()?;
                let legs = if call.endpoint.is_some() {
                    vec![far, mesh.reversed(), near(HOST, call)?.reversed()]
                } else {
                    vec![near(CALLER, call)?, mesh, far]
                };
                Some(PathReport::build(legs, fast, true))
            }
        }
    }

    fn refresh(&mut self, key: u64, now: u64) {
        if self
            .calls
            .get(&key)
            .is_none_or(|call| call.ended || call.ready.is_none())
        {
            return;
        }
        if let Some(path) = self.view(key)
            && let Some(call) = self.calls.get_mut(&key)
        {
            let reason = if path.usable {
                None
            } else {
                Some(EndReason::PathLost)
            };
            match reason {
                Some(reason) => call.end(None, reason, now),
                None => call.report(path, now),
            }
        }
    }

    fn sweep(&mut self, now: u64) {
        for call in self.calls.values_mut() {
            if !call.ended {
                call.expire(now);
            }
        }
        self.calls
            .retain(|_, call| !(call.ended && call.sides.iter().all(|side| !side.attached)));
    }

    pub(crate) fn node(&self) -> &str {
        &self.node
    }

    pub(crate) const fn policy(&self) -> &RelayPolicy {
        &self.policy
    }

    pub(crate) fn set_node(&mut self, node: String) {
        self.node = node;
    }

    pub(crate) fn set_probe(&mut self, probe: RouteProbe) {
        self.route_probe = Some(probe);
    }

    pub(crate) fn set_links(&mut self, links: Vec<PeerLink>, now: u64) {
        self.links = links;
        let due = now.saturating_sub(self.refreshed) >= 1000;
        if due {
            self.refreshed = now;
            let mut peers: Vec<String> = self
                .live()
                .filter_map(|call| call.sides.iter().find_map(Side::remote))
                .map(str::to_owned)
                .collect();
            peers.sort();
            peers.dedup();
            for peer in peers {
                self.observe(&peer);
            }
        }
        let lost: Vec<u64> = self
            .calls
            .iter()
            .filter(|(_, call)| {
                call.sides
                    .iter()
                    .find_map(Side::remote)
                    .is_some_and(|peer| !self.link(peer).is_some_and(|link| link.reachable))
            })
            .map(|(key, _)| *key)
            .collect();
        for key in lost {
            if let Some(call) = self.calls.get_mut(&key) {
                call.end(None, EndReason::PathLost, now);
            }
        }
        if due {
            let keys: Vec<u64> = self.calls.keys().copied().collect();
            for key in keys {
                self.refresh(key, now);
            }
        }
        self.sweep(now);
    }

    pub(crate) fn set_policy(&mut self, policy: RelayPolicy, now: u64) {
        if self.policy == policy {
            return;
        }
        for (name, listener) in &mut self.listeners {
            if policy.endpoint(name) != self.policy.endpoint(name) {
                listener.end(EndReason::Withdrawn);
            }
        }
        for call in self.calls.values_mut() {
            let kept = call
                .endpoint
                .as_ref()
                .is_none_or(|endpoint| policy.endpoint(&call.service_id) == Some(endpoint))
                && call
                    .sides
                    .iter()
                    .filter_map(Side::remote)
                    .all(|peer| policy.peers.contains(peer));
            if !kept {
                call.end(None, EndReason::Withdrawn, now);
            }
        }
        self.policy = policy;
    }

    pub(crate) fn revoke(&mut self, revoked: impl Fn(&GrantId) -> bool, now: u64) {
        for listener in self.listeners.values_mut() {
            if revoked(&listener.grant) {
                listener.end(EndReason::Revoked);
            }
        }
        for call in self.calls.values_mut() {
            if let Some(index) = (0..2).find(|index| {
                call.sides[*index]
                    .local()
                    .is_some_and(|attach| revoked(&attach.grant))
            }) {
                call.end(Some(index), EndReason::Revoked, now);
            }
        }
    }

    // Listeners.

    pub(crate) fn listen(
        &mut self,
        service_id: &str,
        host: &str,
        attach: Attach,
    ) -> Result<u64, EndReason> {
        let endpoint = self
            .policy
            .endpoint(service_id)
            .filter(|endpoint| endpoint.host == host)
            .ok_or(EndReason::Withdrawn)?
            .clone();
        if self.hosted(service_id) {
            return Err(EndReason::Busy);
        }
        let owner = self.fresh();
        self.listeners.insert(
            service_id.to_owned(),
            Listener {
                owner,
                grant: attach.grant,
                leg: attach.leg,
                out: VecDeque::from([RelayFrame::Listening(Box::new(endpoint))]),
                ended: false,
                last: None,
            },
        );
        Ok(owner)
    }

    fn listener(&mut self, service_id: &str, owner: u64) -> Option<&mut Listener> {
        self.listeners
            .get_mut(service_id)
            .filter(|listener| listener.owner == owner)
    }

    pub(crate) fn stop_listening(
        &mut self,
        service_id: &str,
        owner: u64,
        reason: EndReason,
        now: u64,
    ) {
        let Some(listener) = self.listener(service_id, owner) else {
            return;
        };
        listener.end(reason);
        self.drop_waiting(service_id, now);
    }

    fn drop_waiting(&mut self, service_id: &str, now: u64) {
        for call in self.calls.values_mut() {
            if call.endpoint.is_some()
                && call.service_id == service_id
                && matches!(call.sides[HOST].end, End::Waiting)
            {
                call.end(Some(HOST), EndReason::Unavailable, now);
            }
        }
    }

    // Calls.

    fn announce(&mut self, mut call: Call, via: Option<String>) -> u64 {
        if let Some(listener) = self.listeners.get_mut(&call.service_id) {
            if listener.out.len() > 64 {
                listener.out.clear();
                listener.end(EndReason::Violation);
                call.end(Some(HOST), EndReason::Unavailable, call.started);
            } else {
                listener.out.push_back(RelayFrame::Incoming(IncomingCall {
                    call: call.id.clone(),
                    caller: call.caller.clone(),
                    via,
                }));
            }
        }
        let key = self.fresh();
        self.calls.insert(key, call);
        key
    }

    fn pending(id: String, service_id: &str, caller: &str, ends: [End; 2], now: u64) -> Call {
        let [left, right] = ends;
        Call {
            id,
            service_id: service_id.to_owned(),
            caller: caller.to_owned(),
            endpoint: None,
            far: None,
            ready: None,
            reported: None,
            requires: PathRequirements::default(),
            sides: [Side::new(left), Side::new(right)],
            started: now,
            active: now,
            ended: false,
        }
    }

    pub(crate) fn call(
        &mut self,
        (service_id, node): (&str, Option<&str>),
        caller: &str,
        attach: Attach,
        requires: PathRequirements,
        now: u64,
    ) -> Result<u64, AccessError> {
        self.sweep(now);
        self.admit(service_id, node, &attach, &requires)?;
        let id: LinkId = net_crypto::random_array()?;
        let text = crate::key::hex(&id);
        let local = End::Local(Box::new(attach.clone()));
        let Some(node) = node else {
            let mut call = Self::pending(text, service_id, caller, [local, End::Waiting], now);
            call.endpoint = Some(self.endpoint_room(service_id)?);
            call.requires = requires;
            return Ok(self.announce(call, None));
        };
        let rtt = self.link(node).and_then(|link| link.rtt_ms);
        let remote = LinkEnd::new(node, id, LinkStream::new(id, rtt, now));
        let mut call = Self::pending(text, service_id, caller, [local, remote], now);
        call.requires = requires;
        call.sides[HOST].push(RelayFrame::Call(Box::new(LinkCall {
            service_id: service_id.to_owned(),
            caller: caller.to_owned(),
            leg: attach.leg,
        })));
        let key = self.fresh();
        self.calls.insert(key, call);
        self.by_link.insert((node.to_owned(), id), (key, HOST));
        if let Some(wake) = &self.wake {
            wake();
        }
        Ok(key)
    }

    pub(crate) fn waiting(&self, service_id: &str, id: &str) -> Option<u64> {
        self.calls
            .iter()
            .find(|(_, call)| {
                !call.ended
                    && call.id == id
                    && call.service_id == service_id
                    && matches!(call.sides[HOST].end, End::Waiting)
            })
            .map(|(key, _)| *key)
    }

    pub(crate) fn decline(
        &mut self,
        service_id: &str,
        id: &str,
        now: u64,
    ) -> Result<(), EndReason> {
        let key = self.waiting(service_id, id).ok_or(EndReason::Unavailable)?;
        self.end(key, HOST, EndReason::Declined, now);
        Ok(())
    }

    pub(crate) fn accept(
        &mut self,
        service_id: &str,
        id: &str,
        host: &str,
        attach: Attach,
        now: u64,
    ) -> Result<u64, EndReason> {
        self.sweep(now);
        let key = self.waiting(service_id, id).ok_or(EndReason::Unavailable)?;
        let call = self.calls.get_mut(&key).ok_or(EndReason::Unavailable)?;
        let endpoint = call
            .endpoint
            .clone()
            .filter(|endpoint| endpoint.host == host)
            .ok_or(EndReason::Withdrawn)?;
        call.sides[HOST] = Side::new(End::Local(Box::new(attach)));
        let path = self.view(key).ok_or(EndReason::Unavailable)?;
        let call = self.calls.get_mut(&key).ok_or(EndReason::Unavailable)?;
        if let Err(reason) = call.requires.check(&path) {
            call.sides[HOST] = Side::new(End::Waiting);
            call.end(None, reason, now);
            return Err(reason);
        }
        let ready = Established {
            call: call.id.clone(),
            service_id: call.service_id.clone(),
            kind: endpoint.kind,
            limits: endpoint.bounds(),
            caller: call.caller.clone(),
            host: endpoint.host,
            path,
        };
        call.open(ready, now);
        Ok(key)
    }

    pub(crate) fn end(&mut self, key: u64, from: usize, reason: EndReason, now: u64) {
        if let Some(call) = self.calls.get_mut(&key) {
            call.end(Some(from), reason, now);
        }
    }

    pub(crate) fn send(&mut self, key: u64, from: usize, frame: RelayFrame, now: u64) -> bool {
        let Some(call) = self.calls.get_mut(&key) else {
            return false;
        };
        let frame = match frame {
            // Applications cannot speak for the node.
            RelayFrame::End(EndReason::Closed) => frame,
            RelayFrame::End(EndReason::Declined) if from == HOST => frame,
            RelayFrame::End(_) => RelayFrame::End(EndReason::Disconnected),
            other => other,
        };
        call.forward(from, frame, now);
        !call.ended
    }

    fn take(&mut self, lane: &Lane, now: u64) -> Next {
        match lane {
            Lane::Listener(name, owner) => {
                let Some(listener) = self.listener(name, *owner) else {
                    return Next::Frame(RelayFrame::End(EndReason::Withdrawn));
                };
                match listener.out.pop_front() {
                    Some(frame) => Next::Frame(frame),
                    None => match listener.last.take() {
                        Some(reason) => Next::Frame(RelayFrame::End(reason)),
                        None if listener.ended => Next::Gone,
                        None => Next::Idle,
                    },
                }
            }
            Lane::Call(key, index) => {
                let refresh = self.calls.get(key).is_some_and(|call| !call.ended)
                    && now.saturating_sub(self.refreshed) >= 1000;
                if refresh {
                    self.refreshed = now;
                    let keys: Vec<u64> = self.calls.keys().copied().collect();
                    for other in keys {
                        self.refresh(other, now);
                    }
                }
                let Some(call) = self.calls.get_mut(key) else {
                    return Next::Gone;
                };
                if !call.ended {
                    call.expire(now);
                }
                match call.sides[*index].take() {
                    Some(frame) => Next::Frame(frame),
                    None if call.ended => Next::Gone,
                    None => Next::Idle,
                }
            }
        }
    }

    fn detach(&mut self, lane: &Lane, reason: EndReason, now: u64) {
        match lane {
            Lane::Listener(name, owner) => {
                if self.listener(name, *owner).is_some() {
                    self.listeners.remove(name);
                    self.drop_waiting(name, now);
                }
            }
            Lane::Call(key, index) => {
                if let Some(call) = self.calls.get_mut(key) {
                    call.end(Some(*index), reason, now);
                    call.sides[*index].attached = false;
                    call.sides[*index].out.clear();
                }
            }
        }
        self.sweep(now);
    }

    // Mesh links.

    fn bury(&mut self, key: LinkKey, reason: EndReason) {
        if self.tombs.len() >= MAX_TOMBSTONES {
            self.tombs.pop_front();
        }
        self.tombs.push_back((key, reason));
    }

    fn reset(&mut self, key: &LinkKey, reason: EndReason) {
        if self.wire.len() < MAX_WIRE {
            self.wire
                .push((key.0.clone(), Packet::Reset(key.1, reason)));
        }
    }

    fn arrives(&mut self, key: &LinkKey, stream: LinkStream, call: &LinkCall, now: u64) {
        let (peer, id) = (&key.0, key.1);
        let admitted = self.endpoint_room(&call.service_id).and_then(|endpoint| {
            if !self.policy.peers.contains(peer) || !endpoint.shared {
                Err(EndReason::Unavailable)
            } else if call.leg.to != *peer || call.leg.from != call.caller {
                Err(EndReason::Violation)
            } else if !self.peer_room(peer) {
                Err(EndReason::Busy)
            } else {
                Ok(endpoint)
            }
        });
        let endpoint = match admitted {
            Ok(endpoint) => endpoint,
            Err(reason) => {
                // Unknown and unshared endpoints look the same from outside.
                let reason = if reason == EndReason::Withdrawn {
                    EndReason::Unavailable
                } else {
                    reason
                };
                self.bury(key.clone(), reason);
                self.reset(key, reason);
                return;
            }
        };
        self.observe(peer);
        let ends = [LinkEnd::new(peer, id, stream), End::Waiting];
        let mut fresh = Self::pending(
            crate::key::hex(&id),
            &call.service_id,
            &call.caller,
            ends,
            now,
        );
        fresh.endpoint = Some(endpoint);
        fresh.far = Some(call.leg.clone());
        let index = self.announce(fresh, Some(peer.clone()));
        self.by_link.insert(key.clone(), (index, CALLER));
    }

    fn established(&mut self, key: u64, mut ready: Established, now: u64) {
        let Some(call) = self.calls.get_mut(&key) else {
            return;
        };
        let far = ready.path.legs.get(2).cloned().filter(|leg| {
            call.ready.is_none()
                && call.endpoint.is_none()
                && ready.call == call.id
                && ready.service_id == call.service_id
                && ready.caller == call.caller
                && ready.path.legs.len() == 3
                && leg.kind != LegKind::Mesh
                && leg.to == ready.host
                && Some(leg.from.as_str()) == call.sides[HOST].remote()
        });
        if far.is_none() {
            call.end(Some(HOST), EndReason::Violation, now);
            return;
        }
        call.far = far;
        let path = self.view(key);
        let Some(call) = self.calls.get_mut(&key) else {
            return;
        };
        let Some(path) = path else { return };
        match call.requires.check(&path) {
            Ok(()) => {
                ready.path = path;
                call.open(ready, now);
                call.sides[HOST].out.clear();
            }
            Err(reason) => call.end(None, reason, now),
        }
    }

    fn receive(&mut self, peer: &str, packet: Packet, now: u64) {
        let key: LinkKey = (peer.to_owned(), packet.id());
        if let Some((_, reason)) = self.tombs.iter().find(|(known, _)| *known == key) {
            let reason = *reason;
            if matches!(packet, Packet::Segment(..) | Packet::Keep(_)) {
                self.reset(&key, reason);
            }
            return;
        }
        let Some(&(index, side)) = self.by_link.get(&key) else {
            self.first_contact(key, packet, now);
            return;
        };
        let Some(call) = self.calls.get_mut(&index) else {
            return;
        };
        if let Packet::Reset(_, reason) = packet {
            // An abrupt end never claims an orderly close.
            let reason = if reason == EndReason::Closed {
                EndReason::Disconnected
            } else {
                reason
            };
            // Data already handed over in an orderly close still drains.
            if call.ended && !matches!(reason, EndReason::Revoked | EndReason::Withdrawn) {
                return;
            }
            call.end(Some(side), reason, now);
            if let End::Remote(link) = &mut call.sides[side].end {
                link.silent = true;
                link.reset = true;
            }
            return;
        }
        let End::Remote(link) = &mut call.sides[side].end else {
            return;
        };
        let bytes = link.stream.receive(packet, now);
        if call.ended {
            return;
        }
        link.buffer.extend_from_slice(&bytes);
        loop {
            let Some(call) = self.calls.get_mut(&index) else {
                return;
            };
            if call.ended {
                return;
            }
            let limit = call
                .ready
                .as_ref()
                .map_or(0, |ready| ready.limits.max_frame_bytes as usize);
            let End::Remote(link) = &mut call.sides[side].end else {
                return;
            };
            let frame = match RelayFrame::split(&link.buffer, limit.max(1)) {
                Ok(Some((frame, used))) => {
                    link.buffer.drain(..used);
                    frame
                }
                Ok(None) => return,
                Err(_) => {
                    call.end(None, EndReason::Violation, now);
                    return;
                }
            };
            match frame {
                RelayFrame::Ready(ready) => self.established(index, *ready, now),
                RelayFrame::Path(path) if side == HOST && call.ready.is_some() => {
                    let far = path.legs.get(2).cloned().filter(|leg| {
                        call.far
                            .as_ref()
                            .is_some_and(|known| known.from == leg.from && known.to == leg.to)
                            && leg.kind != LegKind::Mesh
                    });
                    if far.is_some() {
                        call.far = far;
                        self.refresh(index, now);
                    }
                }
                RelayFrame::End(EndReason::Violation) => call.end(None, EndReason::Violation, now),
                RelayFrame::Data(_) | RelayFrame::Credit(_) | RelayFrame::End(_) => {
                    call.forward(side, frame, now);
                }
                _ => call.end(None, EndReason::Violation, now),
            }
        }
    }

    fn first_contact(&mut self, key: LinkKey, packet: Packet, now: u64) {
        if !self.opening.contains_key(&key) {
            match &packet {
                Packet::Segment(_, 0, _) => {}
                // Later segments that overtook the first are resent.
                Packet::Keep(_) => return self.reset(&key, EndReason::PathLost),
                _ => return,
            }
            if !self.policy.peers.contains(&key.0) {
                return self.reset(&key, EndReason::Unavailable);
            }
            if self
                .opening
                .keys()
                .filter(|(peer, _)| *peer == key.0)
                .count()
                >= MAX_OPENING
            {
                return self.reset(&key, EndReason::Busy);
            }
            let rtt = self.link(&key.0).and_then(|link| link.rtt_ms);
            let stream = LinkStream::new(key.1, rtt, now);
            self.opening.insert(key.clone(), (stream, Vec::new(), now));
        }
        let Some((mut stream, mut buffer, since)) = self.opening.remove(&key) else {
            return;
        };
        if matches!(packet, Packet::Reset(..)) {
            return self.bury(key, EndReason::Disconnected);
        }
        buffer.extend(stream.receive(packet, now));
        match RelayFrame::split(&buffer, 0) {
            Ok(None) if buffer.len() <= 4096 => {
                self.opening.insert(key, (stream, buffer, since));
            }
            Ok(Some((RelayFrame::Call(call), used))) if used == buffer.len() => {
                self.arrives(&key, stream, &call, now);
            }
            _ => {
                self.reset(&key, EndReason::Violation);
                self.bury(key, EndReason::Violation);
            }
        }
    }

    fn poll(&mut self, now: u64) -> Vec<(String, Vec<u8>)> {
        self.sweep(now);
        let mut out = core::mem::take(&mut self.wire);
        self.opening
            .retain(|_, (_, _, since)| now.saturating_sub(*since) < SETUP_MS);
        for ((peer, _), (stream, ..)) in &mut self.opening {
            if let Some(packet) = stream.control(now) {
                out.push((peer.clone(), packet));
            }
        }
        let mut finished = Vec::new();
        let mut lanes = BTreeMap::new();
        for ((peer, id), &(index, side)) in &self.by_link {
            let Some(call) = self.calls.get_mut(&index) else {
                finished.push(((peer.clone(), *id), index, side, EndReason::Disconnected));
                continue;
            };
            let lane = &mut call.sides[side];
            let mut moved = Vec::new();
            while let Some(frame) = lane.take() {
                moved.push(frame.encode());
            }
            let End::Remote(link) = &mut lane.end else {
                continue;
            };
            for bytes in moved {
                link.stream.push(&bytes);
            }
            let dead = link.stream.dead(now);
            if let Some((since, reason)) = link.closing {
                let over = link.reset
                    || link.silent
                    || dead
                    || link.stream.flushed()
                    || now.saturating_sub(since) > DEAD_MS;
                if over {
                    if !link.silent && (link.reset || !link.stream.flushed()) {
                        out.push((peer.clone(), Packet::Reset(*id, reason)));
                    }
                    finished.push(((peer.clone(), link.id), index, side, reason));
                } else {
                    if let Some(packet) = link.stream.control(now) {
                        out.push((peer.clone(), packet));
                    }
                    lanes.insert(index, side);
                }
                continue;
            }
            if dead {
                call.end(Some(side), EndReason::PathLost, now);
                continue;
            }
            if let Some(packet) = link.stream.control(now) {
                out.push((peer.clone(), packet));
            }
            lanes.insert(index, side);
        }
        for (key, index, side, reason) in finished {
            self.by_link.remove(&key);
            self.bury(key, reason);
            self.rotation.remove(index);
            if let Some(call) = self.calls.get_mut(&index) {
                call.sides[side].attached = false;
            }
        }
        for index in lanes.keys() {
            self.rotation.want(*index);
        }
        // One segment per stream in turn, so no stream holds up the rest.
        let (mut idle, mut budget) = (0, BUDGET);
        while budget > 0 && idle < self.rotation.len() {
            let Some(index) = self.rotation.next_lane() else {
                break;
            };
            let sent = lanes.get(&index).and_then(|side| {
                match &mut self.calls.get_mut(&index)?.sides[*side].end {
                    End::Remote(link) => Some((link.peer.clone(), link.stream.segment(now)?)),
                    _ => None,
                }
            });
            if let Some(item) = sent {
                out.push(item);
                budget -= 1;
                idle = 0;
            } else {
                idle += 1;
            }
        }
        self.sweep(now);
        out.into_iter()
            .map(|(peer, packet)| (peer, packet.encode()))
            .collect()
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Lane {
    Listener(String, u64),
    Call(u64, usize),
}

/// Next step for the writer of a lane.
pub(crate) enum Next {
    Frame(RelayFrame),
    Idle,
    Gone,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    epoch: Instant,
}

/// Handle to the relay state of one node.
#[derive(Clone)]
pub struct RelayHub(Arc<Shared>);

impl core::fmt::Debug for RelayHub {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("RelayHub")
    }
}

impl RelayHub {
    pub(crate) fn new(node: String) -> Self {
        Self(Arc::new(Shared {
            state: Mutex::new(State {
                node,
                ..State::default()
            }),
            changed: Condvar::new(),
            epoch: monotonic_now(),
        }))
    }

    fn millis(&self) -> u64 {
        monotonic_now()
            .saturating_duration_since(self.0.epoch)
            .as_millis() as u64
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.0
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn with<T>(&self, work: impl FnOnce(&mut State, u64) -> T) -> T {
        let now = self.millis();
        let value = work(&mut self.lock(), now);
        self.0.changed.notify_all();
        value
    }

    pub(crate) fn look<T>(&self, work: impl FnOnce(&mut State) -> T) -> T {
        work(&mut self.lock())
    }

    pub(crate) fn next(&self, lane: &Lane, wait: Duration) -> Next {
        let mut state = self.lock();
        match state.take(lane, self.millis()) {
            Next::Idle => {}
            other => return other,
        }
        state = self
            .0
            .changed
            .wait_timeout(state, wait)
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .0;
        match state.take(lane, self.millis()) {
            Next::Frame(frame) => Next::Frame(frame),
            Next::Gone => Next::Gone,
            Next::Idle => Next::Idle,
        }
    }

    pub(crate) fn detach(&self, lane: &Lane, reason: EndReason) {
        self.with(|state, now| state.detach(lane, reason, now));
    }

    /// Accepts one datagram payload from an authenticated mesh peer.
    pub fn receive(&self, peer: &str, bytes: &[u8]) {
        if let Ok(packet) = Packet::decode(bytes) {
            self.with(|state, now| state.receive(peer, packet, now));
        }
    }

    /// Collects datagram payloads due now.
    pub fn poll(&self) -> Vec<(String, Vec<u8>)> {
        let now = self.millis();
        let (out, changed) = {
            let mut state = self.lock();
            let before = state.live().count();
            let out = state.poll(now);
            (out, state.live().count() != before)
        };
        if changed {
            self.0.changed.notify_all();
        }
        out
    }

    /// Installs a callback run when a new cross-node stream has data. It
    /// must not call back into the hub.
    pub fn on_wake(&self, wake: impl Fn() + Send + Sync + 'static) {
        self.lock().wake = Some(Arc::new(wake));
    }

    /// Whether any stream crosses a mesh link.
    #[must_use]
    pub fn crossing(&self) -> bool {
        let state = self.lock();
        !state.by_link.is_empty() || !state.opening.is_empty() || !state.wire.is_empty()
    }
}

pub(crate) fn fuzz(data: &[u8]) {
    let Ok(grant) = GrantId::from_stored("ab") else {
        return;
    };
    let (host, caller) = ("a".repeat(96), "b".repeat(96));
    let attach = || Attach {
        grant: grant.clone(),
        leg: PathLeg::application(None, None, &host, "here"),
        probe: None,
    };
    let mut state = State::default();
    state.set_node("here".into());
    state.set_policy(
        RelayPolicy {
            endpoints: vec![ApplicationEndpoint {
                service_id: "s".into(),
                host: host.clone(),
                kind: super::ServiceType::Control,
                limits: None,
                shared: true,
            }],
            peers: ["there".to_owned()].into(),
        },
        0,
    );
    state.set_links(
        vec![PeerLink {
            peer: "there".into(),
            rtt_ms: Some(5),
            reachable: true,
        }],
        0,
    );
    (state.listen("s", &host, attach())).ok();
    let id = [1; 16];
    let call = RelayFrame::Call(Box::new(LinkCall {
        service_id: "s".into(),
        caller: caller.clone(),
        leg: PathLeg::application(None, None, &caller, "there"),
    }));
    state.receive("there", Packet::Segment(id, 0, call.encode()), 0);
    (state.accept("s", &crate::key::hex(&id), &host, attach(), 0)).ok();
    let mut sequence = 1;
    for (step, pair) in data.as_chunks::<4>().0.iter().take(512).enumerate() {
        let now = step as u64 * 200;
        let size = usize::from(u16::from_be_bytes([pair[2], pair[3]]));
        let frame = match pair[0] % 6 {
            0 | 1 => RelayFrame::Data(vec![0; size.clamp(1, 5000)]),
            2 => RelayFrame::Credit(u32::from(pair[3]) * 512 + 1),
            3 => {
                let bytes = vec![pair[1], pair[2], pair[3]];
                state.receive("there", Packet::Segment([pair[1] % 4; 16], 0, bytes), now);
                continue;
            }
            4 => RelayFrame::End(EndReason::from_code(pair[1] % 14).unwrap_or(EndReason::Closed)),
            _ => call.clone(),
        };
        if pair[1] & 1 == 0 {
            state.receive("there", Packet::Segment(id, sequence, frame.encode()), now);
            sequence += 1;
        } else {
            state.send(2, HOST, frame, now);
        }
        drop(state.poll(now));
        drop(state.take(&Lane::Call(2, HOST), now));
    }
    drop(Packet::decode(data).map(|packet| state.receive("there", packet, 0)));
    drop(state.poll(u64::from(u32::MAX)));
}
