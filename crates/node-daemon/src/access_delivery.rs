// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Drives cross-node object delivery for the daemon: UDP through the
//! [`DeliveryEngine`] and radio through the resource runtime.

#![allow(
    clippy::similar_names,
    clippy::redundant_pub_crate,
    clippy::doc_markdown,
    clippy::needless_pass_by_value,
    clippy::single_match_else,
    clippy::shadow_reuse,
    clippy::let_underscore_must_use,
    clippy::too_long_first_doc_paragraph,
    reason = "internal delivery plumbing shares crate-visible helpers"
)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use net_access::delivery::{
    DeliveryEngine, DeliveryEvent, DeliveryHost, MAX_RADIO_OBJECT_BYTES, OfferDecision,
    TransferClass, backoff_ms,
};
use net_access::exchange::{CatalogHost, DirectoryExchange, MAX_EXCHANGE_BYTES};
use net_access::identity::DirectoryMark;
use net_access::relay::RelayHub;
use net_access::relay::path::{FastPath, ObservedRoute, RouteObservation};
use net_access::{AccessError, AccessService, ObjectDocument, ObjectHeader, ObjectId};
use net_mesh::EndpointId;

use crate::mesh_link::AccessPort;
use crate::resource::{ManagedState, ResourceRuntime};

const SYNC_EVERY_MS: u64 = 200;
const RADIO_PATIENCE_MS: u64 = 120_000;

pub(crate) fn parse_endpoint(text: &str) -> Option<EndpointId> {
    if text.len() != 32 || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    u128::from_str_radix(text, 16)
        .ok()
        .map(|value| EndpointId::from_bytes(value.to_be_bytes()))
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn now_secs() -> u64 {
    net_access::channel::unix_now()
}

fn verify(bytes: &[u8]) -> Result<(ObjectDocument, ObjectHeader), AccessError> {
    let object = ObjectDocument::decode(bytes)?;
    let header = object.verified_header()?;
    Ok((object, header))
}

fn store(service: &Mutex<AccessService>, peer: &str, bytes: &[u8]) -> Result<(), AccessError> {
    let (object, header) = verify(bytes)?;
    locked(service)
        .admit_ingress(peer, &object, header, now_secs())
        .map(drop)
}

fn load(service: &Mutex<AccessService>, id: &ObjectId) -> Option<Vec<u8>> {
    let source = locked(service).objects().source(id);
    source?.bytes().ok()
}

struct Host<'a>(&'a Mutex<AccessService>);

impl DeliveryHost for Host<'_> {
    fn offer(&mut self, peer: &str, object: &ObjectId, total: u64) -> OfferDecision {
        locked(self.0).offer_ingress(peer, object, total)
    }

    fn commit(&mut self, peer: &str, object: &ObjectId, bytes: &[u8]) -> Result<(), AccessError> {
        let (document, header) = verify(bytes)?;
        if header.id() != object {
            return Err(AccessError::Authentication);
        }
        locked(self.0)
            .admit_ingress(peer, &document, header, now_secs())
            .map(drop)
    }

    fn load(&mut self, object: &ObjectId) -> Option<Vec<u8>> {
        load(self.0, object)
    }

    fn length(&mut self, object: &ObjectId) -> Option<u64> {
        locked(self.0)
            .objects()
            .header(object)
            .map(|header| header.layout().total_len())
    }

    fn delivered(&mut self, peer: &str, object: &ObjectId) -> Result<(), AccessError> {
        locked(self.0).complete_delivery(peer, object)
    }

    fn accept_other(&mut self, _peer: &str, class: TransferClass, total: u64) -> bool {
        class == TransferClass::Directory && total <= MAX_EXCHANGE_BYTES
    }
}

/// Handles to the node's service catalog and signing identity.
pub(crate) type CatalogParts = (
    Arc<Mutex<crate::service_directory::ServiceDirectory>>,
    Arc<Mutex<Option<Arc<net_crypto::SignatureKeyPair>>>>,
);

/// Carries directory pointers in the node's signed service catalog.
struct Catalogs(CatalogParts);

impl CatalogHost for Catalogs {
    fn publish(&mut self, marks: &[DirectoryMark]) -> Option<Vec<u8>> {
        let identity = locked(&self.0.1).clone()?;
        let mut catalogs = locked(&self.0.0);
        catalogs.set_directory_pointers(marks).ok()?;
        let services = catalogs
            .local_catalog()
            .map_or_else(Vec::new, |catalog| catalog.descriptors().to_vec());
        let catalog = catalogs.ensure_local_catalog(&identity, services).ok()?;
        crate::service_directory::ServiceDirectory::encode_catalog(&catalog).ok()
    }

    fn accept(&mut self, peer: &str, catalog: &[u8]) -> Result<Vec<DirectoryMark>, AccessError> {
        locked(&self.0.0)
            .ingest_from_peer(peer, catalog)
            .map_err(|error| AccessError::Invalid(error.to_string()))
    }
}

pub(crate) type RouteParts = (
    Arc<Mutex<crate::mesh::MeshRuntime>>,
    Arc<Mutex<crate::fastpath::FastPathRuntime>>,
);

/// Snapshot of routes, so the relay core never waits on daemon locks.
struct Routes {
    parts: RouteParts,
    seen: Arc<Mutex<BTreeMap<String, RouteObservation>>>,
}

impl Routes {
    fn sample(&self, links: &BTreeMap<EndpointId, (u64, Option<std::net::SocketAddr>)>) {
        let mut seen: BTreeMap<String, RouteObservation> = locked(&self.parts.0)
            .paths_at(now_secs().saturating_mul(1_000))
            .into_iter()
            .map(|path| {
                let route = ObservedRoute {
                    next_hop: path.next_hop,
                    interface: path.interface,
                    hops: path.hops,
                };
                let observation = RouteObservation {
                    route: Some(route),
                    fast_path: FastPath::Absent,
                };
                (path.destination, observation)
            })
            .collect();
        let sessions = locked(&self.parts.1).statuses();
        // Fast-path sessions name only an address, so match on the host.
        for (peer, (_, address)) in links {
            let Some(address) = address else { continue };
            for session in &sessions {
                let same = session
                    .remote
                    .parse::<std::net::SocketAddr>()
                    .is_ok_and(|remote| remote.ip() == address.ip());
                let found = match session.path.as_str() {
                    "direct" if same => FastPath::Direct,
                    "relay" if same => FastPath::Relayed,
                    _ => continue,
                };
                let entry = seen.entry(peer.to_string()).or_default();
                if entry.fast_path != FastPath::Direct {
                    entry.fast_path = found;
                }
            }
        }
        *locked(&self.seen) = seen;
    }
}

#[derive(Default)]
struct RadioAttempt {
    transfer: Option<(String, u64, u64)>,
    attempts: u32,
    due: u64,
}

/// Returns the size limit of the path toward a destination.
pub(crate) fn route_limit(port: Arc<AccessPort>, radio: bool) -> net_access::protocol::RouteLimit {
    Arc::new(move |destination| {
        let endpoint = parse_endpoint(destination)?;
        (radio && !port.knows(endpoint)).then_some(MAX_RADIO_OBJECT_BYTES)
    })
}

pub(crate) struct Delivery {
    port: Arc<AccessPort>,
    resources: Arc<Mutex<ResourceRuntime>>,
    // Weak, so a stopping worker cannot keep daemon state open.
    service: std::sync::Weak<Mutex<AccessService>>,
    engine: DeliveryEngine,
    radio: BTreeMap<(String, Vec<u8>), RadioAttempt>,
    started: Instant,
    synced: Option<u64>,
    owner: u64,
    exchange: DirectoryExchange,
    catalogs: Catalogs,
    relay: RelayHub,
    routes: Routes,
}

impl Drop for Delivery {
    fn drop(&mut self) {
        if self.port.owner() == self.owner {
            self.port.detach(self.owner);
            locked(&self.resources).managed_by_access(false);
        }
    }
}

impl Delivery {
    pub(crate) fn new(
        port: Arc<AccessPort>,
        resources: Arc<Mutex<ResourceRuntime>>,
        service: &Arc<Mutex<AccessService>>,
        catalogs: CatalogParts,
        parts: RouteParts,
    ) -> Self {
        let routes = Routes {
            parts,
            seen: Arc::default(),
        };
        let relay = locked(service).relay_links();
        let woken = Arc::clone(&port);
        relay.on_wake(move || woken.wake());
        let seen = Arc::clone(&routes.seen);
        locked(service).set_route_probe(Arc::new(move |peer| {
            locked(&seen).get(peer).cloned().unwrap_or_default()
        }));
        let owner = port.attach();
        locked(&resources).managed_by_access(true);
        let seed = net_crypto::random_array::<8>().map_or(0, u64::from_be_bytes);
        Self {
            port,
            resources,
            service: Arc::downgrade(service),
            engine: DeliveryEngine::new(seed),
            radio: BTreeMap::new(),
            started: net_access::channel::monotonic_now(),
            synced: None,
            owner,
            exchange: DirectoryExchange::default(),
            catalogs: Catalogs(catalogs),
            relay,
            routes,
        }
    }

    fn now(&self) -> u64 {
        u64::try_from(
            net_access::channel::monotonic_now()
                .saturating_duration_since(self.started)
                .as_millis(),
        )
        .unwrap_or(u64::MAX)
    }

    pub(crate) fn step(&mut self) {
        let wait = if self.relay.crossing() {
            2
        } else if self.engine.active() > 0 {
            5
        } else {
            100
        };
        let inbound = self.port.take_inbound(Duration::from_millis(wait));
        let now = self.now();
        let sessions = self.port.links();
        let links: BTreeMap<String, u64> = sessions
            .iter()
            .map(|(peer, (generation, _))| (peer.to_string(), *generation))
            .collect();
        self.engine.set_links(&links, now);
        let Some(service) = self.service.upgrade() else {
            return;
        };
        let mut host = Host(&service);
        for (peer, frame) in inbound {
            let peer = peer.to_string();
            self.engine.receive(&peer, &frame, &mut host, now);
        }
        let due = self
            .synced
            .is_none_or(|last| now.saturating_sub(last) >= SYNC_EVERY_MS);
        for event in self.engine.take_events() {
            if let DeliveryEvent::Stream { peer, bytes } = &event {
                self.relay.receive(peer, bytes);
                continue;
            }
            if matches!(event, DeliveryEvent::Linked(_)) {
                self.synced = None;
            }
            drop(
                self.exchange
                    .handle(event, &service, &mut self.catalogs, now, now_secs()),
            );
        }
        if due || self.synced.is_none() {
            self.synced = Some(now);
            let wall = now_secs();
            let entries: Vec<(String, ObjectId)> = locked(&service)
                .outbox()
                .iter()
                .filter(|entry| wall < entry.expires_at)
                .map(|entry| (entry.destination.clone(), entry.object_id.clone()))
                .collect();
            self.engine.sync_outbox(&entries, &mut host, now);
            let progress = entries
                .iter()
                .map(|(peer, id)| (peer.clone(), id.clone(), self.engine.status(peer, id)))
                .collect();
            self.routes.sample(&sessions);
            locked(&service).publish_delivery(self.engine.links(), progress);
            self.step_radio(&service, &entries, now);
            let engine = &mut self.engine;
            self.exchange
                .poll(&service, &mut self.catalogs, now, wall, |peer, bytes| {
                    engine
                        .start(peer, TransferClass::Directory, bytes, now)
                        .ok()
                });
        }
        if self.relay.crossing() {
            self.engine.watch_paths(now);
        }
        for (peer, bytes) in self.relay.poll() {
            self.engine.send_stream(&peer, bytes);
        }
        self.engine.poll(now);
        let frames = self
            .engine
            .take_wire()
            .into_iter()
            .filter_map(|(peer, frame)| Some((parse_endpoint(&peer)?, frame)))
            .collect();
        self.port.send(frames);
    }

    fn step_radio(
        &mut self,
        service: &Mutex<AccessService>,
        entries: &[(String, ObjectId)],
        now: u64,
    ) {
        let arrived = locked(&self.resources).take_managed();
        for (transfer, from, bytes) in arrived {
            let stored = store(service, &from.to_string(), &bytes).is_ok();
            locked(&self.resources).settle_managed(&transfer, stored);
        }
        self.radio.retain(|(peer, id), attempt| {
            let keep = entries
                .iter()
                .any(|(other, object)| other == peer && object.as_bytes() == id);
            if !keep && let Some((transfer, _, _)) = &attempt.transfer {
                locked(&self.resources).cancel_outgoing(transfer);
            }
            keep
        });
        for (peer, id) in entries {
            let Some(endpoint) = parse_endpoint(peer) else {
                continue;
            };
            let key = (peer.clone(), id.as_bytes().to_vec());
            let attempt = self.radio.entry(key).or_default();
            if let Some((transfer, acked, since)) = attempt.transfer.clone() {
                let status = locked(&self.resources).outgoing_state(&transfer);
                match status {
                    ManagedState::Complete => {
                        if locked(service).complete_delivery(peer, id).is_ok() {
                            locked(&self.resources).cancel_outgoing(&transfer);
                            attempt.transfer = None;
                        }
                        continue;
                    }
                    ManagedState::Sending(sent) => {
                        if sent > acked {
                            attempt.transfer = Some((transfer, sent, now));
                        } else if now.saturating_sub(since) >= RADIO_PATIENCE_MS
                            || self.engine.is_linked(peer)
                        {
                            locked(&self.resources).cancel_outgoing(&transfer);
                            attempt.transfer = None;
                            attempt.attempts += 1;
                            attempt.due = now + backoff_ms(attempt.attempts + 3, None);
                        }
                        continue;
                    }
                    ManagedState::Gone => {
                        attempt.transfer = None;
                        attempt.attempts += 1;
                        attempt.due = now + backoff_ms(attempt.attempts + 3, None);
                    }
                }
            }
            if self.port.knows(endpoint) || self.engine.is_linked(peer) || now < attempt.due {
                continue;
            }
            let size = Host(service).length(id).unwrap_or(u64::MAX);
            if size > MAX_RADIO_OBJECT_BYTES {
                continue;
            }
            let Some(bytes) = load(service, id) else {
                continue;
            };
            let started = locked(&self.resources).start_managed(endpoint, bytes);
            if let Ok(transfer) = started {
                attempt.transfer = Some((transfer, 0, now));
            } else {
                {
                    attempt.attempts += 1;
                    attempt.due = now + backoff_ms(attempt.attempts + 3, None);
                }
            }
        }
    }
}
