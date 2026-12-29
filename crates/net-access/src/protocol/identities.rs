// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Registry of directories learned from linked nodes. They are kept apart
//! from directories this node hosts, so learning one never opens a mailbox.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{AccessService, Connection, Response};
use crate::capability::{IntegrationCapability, ResourceId, ResourceKind};
use crate::error::AccessError;
use crate::identity::{DeviceDirectory, DirectoryMark, MAX_ADVERTISED, is_digest};

const PREFIX: &str = "remote-directory.";
const MAX_REMOTE: usize = 96;

#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
struct Stored {
    peer: String,
    mark: DirectoryMark,
    directory: DeviceDirectory,
}

#[derive(Clone)]
struct Known {
    peer: String,
    mark: DirectoryMark,
    expires_at: u64,
}

#[derive(Default)]
pub(super) struct Remote {
    index: Option<BTreeMap<String, Known>>,
    advertised: BTreeMap<String, Vec<DirectoryMark>>,
    local: BTreeMap<String, (u64, DirectoryMark)>,
}

/// What a node knows about one identity.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct IdentityRecord {
    /// Newest verified directory.
    pub directory: Option<DeviceDirectory>,
    /// Newest pointer advertised by a linked node. A pointer ahead of
    /// `directory` means the held copy is stale.
    pub advertised: Option<DirectoryMark>,
    /// Whether this node hosts the returned directory.
    pub local: bool,
}

impl IdentityRecord {
    /// Extracts the directory a sender may encrypt to. Fails with
    /// [`AccessError::Expired`] while a newer version is advertised. The
    /// caller still verifies the signature, expiry, and its own history.
    pub fn usable(self, identity: &str) -> Result<DeviceDirectory, AccessError> {
        let record = self;
        if let Some(advertised) = &record.advertised {
            advertised.validate()?;
            if advertised.identity != identity {
                return Err(AccessError::Authentication);
            }
        }
        let Some(directory) = record.directory else {
            return Err(if record.advertised.is_some() {
                // Known but not fetched yet.
                AccessError::Expired
            } else {
                AccessError::Invalid("identity has no known directory".into())
            });
        };
        if directory.body.identity.identifier() != identity {
            return Err(AccessError::Authentication);
        }
        if !record.local && directory.body.host.is_none() {
            return Err(AccessError::Invalid(
                "remote directory names no host".into(),
            ));
        }
        if let Some(advertised) = &record.advertised
            && advertised.version >= directory.body.version
        {
            // A newer advertised version means this copy is stale.
            advertised
                .succeeds(&directory.mark()?)
                .map_err(|error| match error {
                    AccessError::Rollback => AccessError::Expired,
                    other => other,
                })?;
        }
        Ok(directory)
    }
}

/// Owner summary of one known directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DirectoryEntry {
    /// Identifier of the identity.
    pub identity: String,
    /// Version.
    pub version: u64,
    /// Mailbox on the hosting node.
    pub mailbox: String,
    /// Hosting node, when remote or declared.
    pub host: Option<String>,
    /// Whether this node hosts it.
    pub local: bool,
    /// Number of enrolled devices.
    pub devices: usize,
    /// Expiry in Unix seconds.
    pub expires_at: u64,
}

fn known(stored: Stored) -> Known {
    Known {
        peer: stored.peer,
        mark: stored.mark,
        expires_at: stored.directory.body.expires_at,
    }
}

impl AccessService {
    pub(super) fn check_host(
        &self,
        mailbox: &str,
        directory: &DeviceDirectory,
    ) -> Result<(), AccessError> {
        if let Some(host) = &directory.body.host
            && (host.mailbox != mailbox
                || self
                    .routes
                    .endpoint
                    .as_ref()
                    .is_some_and(|endpoint| *endpoint != host.endpoint))
        {
            return Err(AccessError::BindingMismatch);
        }
        Ok(())
    }

    fn stored(&self, identity: &str) -> Option<Stored> {
        self.setting(&format!("{PREFIX}{identity}"))
    }

    fn remote(&mut self) -> &mut BTreeMap<String, Known> {
        let settings = &self.extra.settings;
        self.remote_directories.index.get_or_insert_with(|| {
            settings
                .iter()
                .filter_map(|(name, value)| {
                    let identity = name.strip_prefix(PREFIX)?;
                    Some((identity.to_owned(), known(Stored::deserialize(value).ok()?)))
                })
                .collect()
        })
    }

    fn local_for(&self, identity: &str) -> Option<(&String, &DeviceDirectory)> {
        self.directories
            .iter()
            .filter(|(_, directory)| directory.body.identity.identifier() == identity)
            .max_by_key(|(_, directory)| directory.body.version)
    }

    /// Pointers to live directories this node offers to linked peers.
    pub fn advertised_directories(&mut self, now: u64) -> Vec<DirectoryMark> {
        let Some(endpoint) = self.routes.endpoint.clone() else {
            return Vec::new();
        };
        let mut marks: BTreeMap<String, DirectoryMark> = BTreeMap::new();
        self.remote_directories
            .local
            .retain(|mailbox, _| self.directories.contains_key(mailbox));
        for (mailbox, directory) in &self.directories {
            if now >= directory.body.expires_at
                || directory
                    .body
                    .host
                    .as_ref()
                    .is_none_or(|host| host.endpoint != endpoint)
            {
                continue;
            }
            let cached = self
                .remote_directories
                .local
                .get(mailbox)
                .filter(|(version, _)| *version == directory.body.version)
                .map(|(_, mark)| mark.clone());
            let Some(mark) = cached.or_else(|| directory.mark().ok()) else {
                continue;
            };
            self.remote_directories
                .local
                .insert(mailbox.clone(), (mark.version, mark.clone()));
            if marks
                .get(&mark.identity)
                .is_none_or(|other| other.version < mark.version)
            {
                marks.insert(mark.identity.clone(), mark);
            }
        }
        marks.into_values().take(MAX_ADVERTISED).collect()
    }

    /// The advertised directory for `identity`.
    pub fn hosted_directory(&mut self, identity: &str, now: u64) -> Option<DeviceDirectory> {
        let mark = self
            .advertised_directories(now)
            .into_iter()
            .find(|mark| mark.identity == identity)?;
        let endpoint = self.routes.endpoint.as_deref()?;
        self.directories
            .values()
            .find(|directory| {
                directory.body.version == mark.version
                    && directory
                        .body
                        .host
                        .as_ref()
                        .is_some_and(|host| host.endpoint == endpoint)
                    && directory.body.identity.identifier() == identity
            })
            .cloned()
    }

    /// Records the pointers a peer currently advertises and returns those
    /// whose bodies should be fetched.
    pub fn learn_advertised(
        &mut self,
        peer: &str,
        marks: Vec<DirectoryMark>,
    ) -> Result<Vec<DirectoryMark>, AccessError> {
        if marks.len() > MAX_ADVERTISED {
            return Err(AccessError::Invalid(
                "too many advertised directories".into(),
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for mark in &marks {
            mark.validate()?;
            if !seen.insert(mark.identity.as_str()) {
                return Err(AccessError::Conflict);
            }
        }
        let held = self
            .remote()
            .values()
            .filter(|entry| entry.peer == peer)
            .count();
        let mut room = MAX_ADVERTISED.saturating_sub(held);
        let mut wanted = Vec::new();
        for mark in &marks {
            let local = self.local_for(&mark.identity).map(|(_, d)| d.body.version);
            if local.is_some_and(|version| version >= mark.version) {
                continue;
            }
            let held = self.remote().get(&mark.identity);
            if held.is_some_and(|entry| entry.mark.version >= mark.version) {
                continue;
            }
            if held.is_some_and(|entry| entry.peer == peer) {
                wanted.push(mark.clone());
            } else if room > 0 {
                room = room.saturating_sub(1);
                wanted.push(mark.clone());
            }
        }
        self.remote_directories
            .advertised
            .insert(peer.to_owned(), marks);
        Ok(wanted)
    }

    /// Forgets what a departed peer advertised. Learned bodies remain.
    pub fn forget_advertised(&mut self, peer: &str) {
        self.remote_directories.advertised.remove(peer);
    }

    /// Durably stores a directory fetched from `peer`. `mark` must come from
    /// a preceding [`DeviceDirectory::verify`] and [`DeviceDirectory::mark`].
    pub(crate) fn learn_directory(
        &mut self,
        peer: &str,
        expected: &DirectoryMark,
        mark: DirectoryMark,
        directory: DeviceDirectory,
        now: u64,
    ) -> Result<(), AccessError> {
        directory.check_fresh(now)?;
        if directory
            .body
            .host
            .as_ref()
            .is_none_or(|host| host.endpoint != peer)
        {
            return Err(AccessError::BindingMismatch);
        }
        expected.succeeds(&mark)?;
        if self
            .local_for(&mark.identity)
            .is_some_and(|(_, local)| local.body.version >= mark.version)
        {
            return Ok(());
        }
        let index = self.remote().clone();
        let previous = index.get(&mark.identity);
        if let Some(previous) = previous
            && !previous.mark.succeeds(&mark)?
        {
            return Ok(());
        }
        let stale: Vec<String> = index
            .iter()
            .filter(|(identity, entry)| now >= entry.expires_at && **identity != mark.identity)
            .map(|(identity, _)| identity.clone())
            .collect();
        let live = |filter: bool| {
            index
                .values()
                .filter(|entry| now < entry.expires_at && entry.mark.identity != mark.identity)
                .filter(|entry| !filter || entry.peer == peer)
                .count()
        };
        if live(false) >= MAX_REMOTE || live(true) >= MAX_ADVERTISED {
            return Err(AccessError::Denied);
        }
        let identity = mark.identity.clone();
        let stored = Stored {
            peer: peer.to_owned(),
            mark,
            directory,
        };
        self.transact(|service| {
            for old in &stale {
                service.extra.settings.remove(&format!("{PREFIX}{old}"));
            }
            service.put_setting(&format!("{PREFIX}{identity}"), &stored)
        })?;
        let index = self.remote();
        for old in &stale {
            index.remove(old);
        }
        index.insert(identity, known(stored));
        Ok(())
    }

    pub(super) fn resolve_identity(
        &self,
        connection: &Connection,
        identity: &str,
        now: u64,
    ) -> Result<Response, AccessError> {
        if !is_digest(identity) {
            return Err(AccessError::Invalid("malformed identity identifier".into()));
        }
        self.authority.authorize(
            &connection.session_id,
            &connection.binding,
            IntegrationCapability::DirectoryResolve,
            ResourceKind::Mailbox,
            &ResourceId::new(identity)?,
            now,
        )?;
        let local = self.local_for(identity).map(|(_, directory)| directory);
        let remote = self.stored(identity).map(|stored| stored.directory);
        let use_local = local.is_some_and(|local| {
            remote
                .as_ref()
                .is_none_or(|remote| remote.body.version <= local.body.version)
        });
        let advertised = self
            .remote_directories
            .advertised
            .values()
            .flatten()
            .filter(|mark| mark.identity == identity)
            .max_by_key(|mark| mark.version)
            .cloned();
        Ok(Response::Identity {
            record: Box::new(IdentityRecord {
                directory: if use_local { local.cloned() } else { remote },
                advertised,
                local: use_local,
            }),
        })
    }

    /// Every directory known to this node, for the owner.
    #[must_use]
    pub fn directory_report(&self) -> Vec<DirectoryEntry> {
        let entry = |mailbox: &str, host: Option<String>, local, directory: &DeviceDirectory| {
            DirectoryEntry {
                identity: directory.body.identity.identifier(),
                version: directory.body.version,
                mailbox: mailbox.to_owned(),
                host,
                local,
                devices: directory.body.devices.len(),
                expires_at: directory.body.expires_at,
            }
        };
        let endpoint = |directory: &DeviceDirectory| {
            directory
                .body
                .host
                .as_ref()
                .map(|host| host.endpoint.clone())
        };
        let mut report: Vec<DirectoryEntry> = self
            .directories
            .iter()
            .map(|(mailbox, directory)| entry(mailbox, endpoint(directory), true, directory))
            .collect();
        for (name, value) in &self.extra.settings {
            if name.starts_with(PREFIX)
                && let Ok(stored) = Stored::deserialize(value)
                && let Some(host) = &stored.directory.body.host
            {
                report.push(entry(
                    &host.mailbox,
                    Some(stored.peer),
                    false,
                    &stored.directory,
                ));
            }
        }
        report
    }
}
