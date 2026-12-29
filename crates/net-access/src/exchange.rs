// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Sans-io exchange of directory catalogs and bodies between linked nodes.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::delivery::{DeliveryEvent, TransferClass, TransferId, backoff_ms};
use crate::error::AccessError;
use crate::identity::{DeviceDirectory, DirectoryMark, MAX_ADVERTISED};
use crate::protocol::AccessService;

/// Largest encoded exchange message.
pub const MAX_EXCHANGE_BYTES: u64 = 256 * 1024;
const MAX_QUEUED: usize = MAX_ADVERTISED + 4;
const FETCH_PATIENCE_MS: u64 = 10_000;
const SERVE_WINDOW_MS: u64 = 10_000;
const SERVE_BUDGET: u32 = 48;

/// One message carried by [`TransferClass::Directory`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ExchangeMessage {
    /// The sender's signed catalog of the directories it hosts.
    Catalog {
        /// Opaque signed catalog.
        #[serde(with = "crate::wire::bytes")]
        #[cfg_attr(feature = "schema", schemars(schema_with = "crate::schema::bytes"))]
        catalog: Vec<u8>,
    },
    /// Asks for one advertised directory.
    Fetch {
        /// Identity identifier.
        identity: String,
    },
    /// Answers a fetch.
    Body {
        /// Signed directory.
        directory: Box<DeviceDirectory>,
    },
}

impl ExchangeMessage {
    /// Encodes for transfer.
    pub fn encode(&self) -> Result<Vec<u8>, AccessError> {
        let bytes = serde_json::to_vec(self)?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_EXCHANGE_BYTES {
            return Err(AccessError::Invalid("exchange message is too large".into()));
        }
        Ok(bytes)
    }

    /// Decodes a received transfer.
    pub fn decode(bytes: &[u8]) -> Result<Self, AccessError> {
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_EXCHANGE_BYTES {
            return Err(AccessError::Invalid("exchange message is too large".into()));
        }
        Ok(serde_json::from_slice(bytes)?)
    }
}

/// Signs and authenticates catalogs of directory pointers.
pub trait CatalogHost {
    /// Signed catalog advertising `marks`, or `None` while unavailable.
    fn publish(&mut self, marks: &[DirectoryMark]) -> Option<Vec<u8>>;
    /// Authenticates a catalog sent by `peer`, rejects rollback, stores it,
    /// and returns the pointers inside.
    fn accept(&mut self, peer: &str, catalog: &[u8]) -> Result<Vec<DirectoryMark>, AccessError>;
}

#[derive(Debug, Default)]
struct Peer {
    announced: Option<Vec<DirectoryMark>>,
    replies: VecDeque<Vec<u8>>,
    wanted: Vec<DirectoryMark>,
    fetching: Option<(DirectoryMark, u64)>,
    flight: Option<(TransferId, bool)>,
    failures: u32,
    due: u64,
    served: (u64, u32),
}

impl Peer {
    fn fail(&mut self, now: u64) {
        self.failures = self.failures.saturating_add(1);
        self.due = now.saturating_add(backoff_ms(self.failures, None));
    }
}

/// Keeps each linked peer's view of hosted directories current. Callers pass
/// delivery events in and start the transfers [`DirectoryExchange::poll`]
/// hands to them.
#[derive(Default, Debug)]
pub struct DirectoryExchange {
    peers: BTreeMap<String, Peer>,
    catalog: Option<(Vec<DirectoryMark>, Vec<u8>)>,
}

fn with<T>(service: &Mutex<AccessService>, action: impl FnOnce(&mut AccessService) -> T) -> T {
    action(
        &mut service
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}

impl DirectoryExchange {
    /// Handles one delivery event. Returns the events it does not consume.
    pub fn handle(
        &mut self,
        event: DeliveryEvent,
        service: &Mutex<AccessService>,
        host: &mut dyn CatalogHost,
        now: u64,
        wall: u64,
    ) -> Option<DeliveryEvent> {
        match event {
            DeliveryEvent::Linked(peer) => {
                with(service, |service| service.forget_advertised(&peer));
                self.peers.insert(peer.clone(), Peer::default());
                return Some(DeliveryEvent::Linked(peer));
            }
            DeliveryEvent::Unlinked(peer) => {
                with(service, |service| service.forget_advertised(&peer));
                self.peers.remove(&peer);
                return Some(DeliveryEvent::Unlinked(peer));
            }
            DeliveryEvent::Finished { peer, id, failure } => {
                let ours = self
                    .peers
                    .get_mut(&peer)
                    .filter(|state| state.flight.is_some_and(|(flight, _)| flight == id));
                let Some(state) = ours else {
                    return Some(DeliveryEvent::Finished { peer, id, failure });
                };
                let catalog = state.flight.take().is_some_and(|(_, catalog)| catalog);
                match failure {
                    Some(_) => {
                        if catalog {
                            state.announced = None;
                        } else {
                            state.fetching = None;
                        }
                        state.fail(now);
                    }
                    None if catalog => state.failures = 0,
                    None => {}
                }
            }
            DeliveryEvent::Received {
                peer,
                class: TransferClass::Directory,
                bytes,
            } => {
                if let (Some(state), Ok(message)) =
                    (self.peers.get_mut(&peer), ExchangeMessage::decode(&bytes))
                {
                    drop(receive(state, &peer, message, service, host, now, wall));
                }
            }
            other => return Some(other),
        }
        None
    }

    /// Starts at most one outstanding transfer per peer. `start` begins a
    /// transfer and returns its identifier when accepted.
    pub fn poll(
        &mut self,
        service: &Mutex<AccessService>,
        host: &mut dyn CatalogHost,
        now: u64,
        wall: u64,
        mut start: impl FnMut(&str, Vec<u8>) -> Option<TransferId>,
    ) {
        if self.peers.is_empty() {
            return;
        }
        let marks = with(service, |service| service.advertised_directories(wall));
        for (peer, state) in &mut self.peers {
            if state
                .fetching
                .as_ref()
                .is_some_and(|(_, at)| now.saturating_sub(*at) >= FETCH_PATIENCE_MS)
            {
                state.fetching = None;
                state.fail(now);
            }
            if state.flight.is_some() || now < state.due {
                continue;
            }
            let next = if state.announced.as_ref() != Some(&marks) {
                if self.catalog.as_ref().is_none_or(|(old, _)| *old != marks) {
                    self.catalog = host.publish(&marks).map(|bytes| (marks.clone(), bytes));
                }
                let Some((_, catalog)) = &self.catalog else {
                    continue;
                };
                state.announced = Some(marks.clone());
                Some((
                    ExchangeMessage::Catalog {
                        catalog: catalog.clone(),
                    }
                    .encode(),
                    true,
                ))
            } else if let Some(reply) = state.replies.pop_front() {
                Some((Ok(reply), false))
            } else if state.fetching.is_none()
                && let Some(mark) = state.wanted.first().cloned()
            {
                state.fetching = Some((mark.clone(), now));
                Some((
                    ExchangeMessage::Fetch {
                        identity: mark.identity,
                    }
                    .encode(),
                    false,
                ))
            } else {
                None
            };
            let Some((Ok(bytes), catalog)) = next else {
                continue;
            };
            match start(peer, bytes) {
                Some(id) => state.flight = Some((id, catalog)),
                None => {
                    if catalog {
                        state.announced = None;
                    } else {
                        state.fetching = None;
                    }
                    state.fail(now);
                }
            }
        }
    }
}

fn receive(
    state: &mut Peer,
    peer: &str,
    message: ExchangeMessage,
    service: &Mutex<AccessService>,
    host: &mut dyn CatalogHost,
    now: u64,
    wall: u64,
) -> Result<(), AccessError> {
    match message {
        ExchangeMessage::Catalog { catalog } => {
            let marks = host.accept(peer, &catalog)?;
            state.wanted = with(service, |service| service.learn_advertised(peer, marks))?;
            state.fetching = None;
            Ok(())
        }
        ExchangeMessage::Fetch { identity } => {
            if now.saturating_sub(state.served.0) >= SERVE_WINDOW_MS {
                state.served = (now, 0);
            }
            if state.served.1 >= SERVE_BUDGET || state.replies.len() >= MAX_QUEUED {
                return Err(AccessError::Denied);
            }
            state.served.1 = state.served.1.saturating_add(1);
            let directory = with(service, |service| service.hosted_directory(&identity, wall))
                .ok_or(AccessError::Denied)?;
            state.replies.push_back(
                ExchangeMessage::Body {
                    directory: Box::new(directory),
                }
                .encode()?,
            );
            Ok(())
        }
        ExchangeMessage::Body { directory } => {
            let mark = directory.mark()?;
            // Only requested bodies earn a signature check.
            let expected = state
                .wanted
                .iter()
                .find(|wanted| wanted.identity == mark.identity)
                .cloned()
                .ok_or(AccessError::Denied)?;
            expected.succeeds(&mark)?;
            directory.verify()?;
            let learned = with(service, |service| {
                service.learn_directory(peer, &expected, mark, *directory, wall)
            });
            if !matches!(learned, Err(AccessError::Storage(_))) {
                state
                    .wanted
                    .retain(|wanted| wanted.identity != expected.identity);
                state.failures = 0;
            }
            if state
                .fetching
                .as_ref()
                .is_some_and(|(fetch, _)| fetch.identity == expected.identity)
            {
                state.fetching = None;
            }
            learned
        }
    }
}
