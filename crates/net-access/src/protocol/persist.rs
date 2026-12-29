// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Mapping between live service state and a transactional [`AccessStore`].

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::{
    AccessService, AccessSnapshot, Connection, MAX_OPERATION_RECORDS, OperationRecord,
    PublishedDirectory,
};
use crate::content::{EncryptionKeyPair, ObjectId};
use crate::error::AccessError;
use crate::grant::GrantId;
use crate::key::{KeyPair, PublicKey, SignatureBytes, verify_signature};
use crate::resource::{ChangeOutcome, ChangeRequest, ResourceRecordState, ResourceStore};
use crate::session::SessionAuthority;
use crate::store::{AccessStore, Batch, Records, Table, crash, encode_key, storage};
use crate::transfer::{ObjectIndexEntry, ObjectStore, OutboundObject};

const STORE_VERSION: u16 = 2;
const SEAL_DOMAIN: &[u8] = b"quantlinks.integration.store.v2\0";

/// Queued delivery that refers to an indexed object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutboxEntry {
    /// Mesh destination.
    pub destination: String,
    /// Stored object.
    pub object_id: ObjectId,
    /// Expiry copied from the object.
    pub expires_at: u64,
}

/// Storage accounting committed with the object index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuotaRecord {
    /// Limit in bytes.
    pub limit: u64,
    /// Bytes charged.
    pub used: u64,
    /// Objects retained.
    pub objects: u64,
}

/// Write-ahead record of a change to external configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeIntent {
    /// External configuration generation before the change.
    pub generation: u64,
    /// Configuration fields before the change.
    pub before: BTreeMap<String, serde_json::Value>,
    /// Requested change.
    pub change: ChangeRequest,
    /// Idempotency scope to record when the change took effect.
    pub scope: Option<(GrantId, String, Vec<u8>)>,
}

impl ChangeIntent {
    /// Decides after a restart whether the interrupted change took effect.
    /// Configuration generations that went backwards or stayed put mean it
    /// did not. Changes outside configuration are judged by their fields.
    #[must_use]
    pub fn applied(&self, generation: u64, current: &BTreeMap<String, serde_json::Value>) -> bool {
        let matching = self
            .change
            .set
            .iter()
            .all(|(field, value)| current.get(field) == Some(value));
        let moved = self
            .change
            .set
            .keys()
            .any(|field| current.get(field) != self.before.get(field));
        matching && (generation > self.generation || (generation == self.generation && moved))
    }
}

/// State imported once when an empty store is opened.
#[derive(Default)]
pub struct LegacyState {
    /// Verified version 1 snapshot.
    pub snapshot: Option<AccessSnapshot>,
    /// Service mailbox keys.
    pub service_keys: Vec<(String, EncryptionKeyPair)>,
}

impl core::fmt::Debug for LegacyState {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("LegacyState")
    }
}

#[derive(Serialize, Deserialize)]
struct Revocations {
    epoch: u64,
    revoked: Vec<GrantId>,
    record: Option<crate::RevocationEpoch>,
}

pub(super) struct Persist {
    store: Box<dyn AccessStore>,
    committed: Records,
    sealed_keys: BTreeMap<String, (String, Vec<u8>)>,
}

pub(super) struct Checkpoint {
    authority: SessionAuthority,
    resources: ResourceStore,
    objects: ObjectStore,
    service_keys: Vec<(String, EncryptionKeyPair)>,
    services: BTreeMap<String, crate::RegisteredService>,
    directories: BTreeMap<String, crate::DeviceDirectory>,
    outbox: Vec<OutboxEntry>,
    operations: Vec<OperationRecord>,
    extra: Extra,
}

/// Durable service state beyond the original public snapshot.
#[derive(Debug, Clone, Default)]
pub(super) struct Extra {
    pub(super) intent: Option<ChangeIntent>,
    pub(super) settings: BTreeMap<String, serde_json::Value>,
}

fn key(table: Table, name: &str) -> (Table, String) {
    (table, name.to_owned())
}

struct Writer(Records);

impl Writer {
    fn put<T: Serialize>(
        &mut self,
        table: Table,
        name: &str,
        value: &T,
    ) -> Result<(), AccessError> {
        self.0.insert(key(table, name), serde_json::to_vec(value)?);
        Ok(())
    }
}

fn take<T: DeserializeOwned>(
    records: &Records,
    table: Table,
    name: &str,
) -> Option<Result<T, AccessError>> {
    records
        .get(&key(table, name))
        .map(|bytes| serde_json::from_slice(bytes).map_err(AccessError::from))
}

fn all<T: DeserializeOwned>(
    records: &Records,
    table: Table,
) -> Result<Vec<(String, T)>, AccessError> {
    records
        .iter()
        .filter(|((owner, _), _)| *owner == table)
        .map(|((_, name), bytes)| Ok((name.clone(), serde_json::from_slice(bytes)?)))
        .collect()
}

fn values<T: DeserializeOwned>(records: &Records, table: Table) -> Result<Vec<T>, AccessError> {
    Ok(all(records, table)?
        .into_iter()
        .map(|(_, value)| value)
        .collect())
}

fn seal_message(records: &Records) -> Result<Vec<u8>, AccessError> {
    let mut bytes = Vec::new();
    for (address, value) in records {
        let address = encode_key(address);
        for part in [address.as_bytes(), value.as_slice()] {
            bytes.extend_from_slice(&u64::try_from(part.len()).unwrap_or(u64::MAX).to_be_bytes());
            bytes.extend_from_slice(part);
        }
    }
    let mut message = SEAL_DOMAIN.to_vec();
    message.extend_from_slice(&net_crypto::hash::sha384(&bytes)?);
    Ok(message)
}

/// Added to the operations table; the index keeps eviction order.
fn operation_key(index: usize) -> String {
    format!("{index:06}")
}

impl AccessService {
    /// Opens a service backed by `store`. `legacy` runs only while the store
    /// is empty, and its contents move over in the first commit.
    pub fn open_store(
        owner: PublicKey,
        server: KeyPair,
        store: Box<dyn AccessStore>,
        now: u64,
        legacy: impl FnOnce() -> Result<LegacyState, AccessError>,
    ) -> Result<Self, AccessError> {
        let mut records = store.load()?;
        let blobs = store.blobs();
        let (mut service, committed) = if records.is_empty() {
            let legacy = legacy()?;
            blobs.sweep(&std::collections::BTreeSet::new())?;
            let resources: Vec<ResourceRecordState>;
            let mut service = match legacy.snapshot {
                Some(mut snapshot) => {
                    resources = core::mem::take(&mut snapshot.resources);
                    Self::restore_with_authority(owner, server, snapshot, now)?
                }
                None => {
                    resources = Vec::new();
                    Self::with_authority(
                        owner,
                        server,
                        ResourceStore::default(),
                        ObjectStore::default(),
                    )?
                }
            };
            service.resources.import_state(resources)?;
            service.outbox.clear();
            service.objects =
                ObjectStore::attach(blobs, Vec::new(), ObjectStore::DEFAULT_QUOTA_BYTES)?;
            for (mailbox, pair) in legacy.service_keys {
                service.install_service_key(mailbox, pair)?;
            }
            (service, Records::new())
        } else {
            let seal = SignatureBytes::from_bytes(
                records
                    .remove(&key(Table::Meta, "seal"))
                    .ok_or(AccessError::Authentication)?,
            );
            verify_signature(&server.public_key(), &seal_message(&records)?, &seal)?;
            let missing = || storage("access store record is missing");
            let (version, stored_owner): (u16, PublicKey) =
                take(&records, Table::Meta, "info").ok_or_else(missing)??;
            if version != STORE_VERSION {
                return Err(storage("unsupported access store version"));
            }
            let revocations: Revocations =
                take(&records, Table::Revocations, "state").ok_or_else(missing)??;
            let quota: QuotaRecord =
                take(&records, Table::Quota, "objects").ok_or_else(missing)??;
            let snapshot = AccessSnapshot {
                version: 1,
                owner: stored_owner,
                grants: values(&records, Table::Grants)?,
                revoked: revocations.revoked,
                revocation_epoch: revocations.epoch,
                resources: take(&records, Table::Resources, "all").ok_or_else(missing)??,
                objects: Vec::new(),
                outbox: Vec::new(),
                services: values(&records, Table::Services)?,
                device_directories: all(&records, Table::Directories)?
                    .into_iter()
                    .map(|(mailbox, directory)| PublishedDirectory { mailbox, directory })
                    .collect(),
                revocation_record: revocations.record,
                operations: values(&records, Table::Operations)?,
            };
            let mut service = Self::restore_with_authority(owner, server, snapshot, now)?;
            let entries: Vec<ObjectIndexEntry> = values(&records, Table::Objects)?;
            service.objects = ObjectStore::attach(blobs, entries, quota.limit)?;
            if service.objects.used_bytes() != quota.used {
                return Err(storage("quota accounting does not match the object index"));
            }
            service.outbox = all::<OutboxEntry>(&records, Table::Outbox)?
                .into_iter()
                .map(|(_, entry)| entry)
                .filter(|entry| service.objects.header(&entry.object_id).is_some())
                .collect();
            for ((table, mailbox), bytes) in &records {
                if *table == Table::ServiceKeys {
                    let pair = EncryptionKeyPair::decode_secret(bytes)?;
                    service.service_keys.insert(mailbox.clone(), pair);
                }
            }
            service.extra.intent = take(&records, Table::Intents, "config").transpose()?;
            service.extra.settings = all(&records, Table::Settings)?.into_iter().collect();
            (service, records)
        };
        service.persist = Some(Persist {
            store,
            committed,
            sealed_keys: BTreeMap::new(),
        });
        service.persist_state()?;
        service.collect_garbage(now)?;
        Ok(service)
    }

    fn records(&mut self) -> Result<Records, AccessError> {
        let mut out = Writer(Records::new());
        out.put(Table::Meta, "info", &(STORE_VERSION, &self.owner))?;
        let (grants, revoked) = self.authority.export_grants();
        for grant in &grants {
            out.put(Table::Grants, grant.id()?.as_str(), grant)?;
        }
        out.put(
            Table::Revocations,
            "state",
            &Revocations {
                epoch: self.authority.revocation_epoch(),
                revoked,
                record: self.authority.revocation_record().cloned(),
            },
        )?;
        let resources = self.exported_resources();
        out.put(Table::Resources, "all", &resources)?;
        for (mailbox, directory) in &self.directories {
            out.put(Table::Directories, mailbox, directory)?;
        }
        for (id, service) in &self.services {
            out.put(Table::Services, id, service)?;
        }
        let index = self.objects.index();
        for entry in &index {
            out.put(Table::Objects, &crate::key::hex(entry.id.as_bytes()), entry)?;
        }
        out.put(
            Table::Quota,
            "objects",
            &QuotaRecord {
                limit: self.objects.quota_bytes(),
                used: self.objects.used_bytes(),
                objects: u64::try_from(index.len()).unwrap_or(u64::MAX),
            },
        )?;
        for entry in &self.outbox {
            let name = format!(
                "{}/{}",
                crate::key::hex(entry.object_id.as_bytes()),
                entry.destination
            );
            out.put(Table::Outbox, &name, entry)?;
        }
        for (position, record) in self.operations.iter().enumerate() {
            out.put(Table::Operations, &operation_key(position), record)?;
        }
        if let Some(intent) = &self.extra.intent {
            out.put(Table::Intents, "config", intent)?;
        }
        for (name, value) in &self.extra.settings {
            out.put(Table::Settings, name, value)?;
        }
        if let Some(persist) = self.persist.as_mut() {
            persist
                .sealed_keys
                .retain(|mailbox, _| self.service_keys.contains_key(mailbox));
            for (mailbox, pair) in &self.service_keys {
                let cached = persist
                    .sealed_keys
                    .get(mailbox)
                    .filter(|(id, _)| id == pair.key_id())
                    .map(|(_, bytes)| bytes.clone());
                let bytes = match cached {
                    Some(bytes) => bytes,
                    None => {
                        let bytes = pair.encode_secret()?;
                        persist
                            .sealed_keys
                            .insert(mailbox.clone(), (pair.key_id().to_owned(), bytes.clone()));
                        bytes
                    }
                };
                out.0.insert(key(Table::ServiceKeys, mailbox), bytes);
            }
        }
        Ok(out.0)
    }

    /// Commits current state when a durable store is attached.
    pub fn persist_state(&mut self) -> Result<(), AccessError> {
        if let Some(state_file) = &self.state_file {
            return state_file.save_snapshot(&self.snapshot()?, &self.server);
        }
        if self.persist.is_none() {
            return Ok(());
        }
        let records = self.records()?;
        let Some(persist) = self.persist.as_mut() else {
            return Ok(());
        };
        let mut batch: Batch = records
            .iter()
            .filter(|(address, value)| persist.committed.get(*address) != Some(*value))
            .map(|(address, value)| (address.clone(), Some(value.clone())))
            .collect();
        batch.extend(
            persist
                .committed
                .keys()
                .filter(|address| !records.contains_key(*address))
                .map(|address| (address.clone(), None)),
        );
        if batch.is_empty() {
            return Ok(());
        }
        let seal = self.server.sign(&seal_message(&records)?)?;
        batch.push((key(Table::Meta, "seal"), Some(seal.as_bytes().to_vec())));
        persist.store.commit(&batch)?;
        persist.committed = records;
        Ok(())
    }

    /// Releases the durable store. Later mutations fail.
    pub fn close_store(&mut self) {
        if let Some(persist) = self.persist.as_mut() {
            persist.store.close();
        }
    }

    fn checkpoint(&self) -> Result<Checkpoint, AccessError> {
        let mut service_keys = Vec::new();
        for (mailbox, pair) in &self.service_keys {
            service_keys.push((mailbox.clone(), pair.duplicate()?));
        }
        Ok(Checkpoint {
            authority: self.authority.clone(),
            resources: self.resources.clone(),
            objects: self.objects.clone(),
            service_keys,
            services: self.services.clone(),
            directories: self.directories.clone(),
            outbox: self.outbox.clone(),
            operations: self.operations.clone(),
            extra: self.extra.clone(),
        })
    }

    fn rollback(&mut self, saved: Checkpoint) {
        self.authority = saved.authority;
        self.resources = saved.resources;
        self.objects = saved.objects;
        self.service_keys = saved.service_keys.into_iter().collect();
        self.services = saved.services;
        self.directories = saved.directories;
        self.outbox = saved.outbox;
        self.operations = saved.operations;
        self.extra = saved.extra;
        // Orphaned blobs are unreachable; the next collection retries.
        drop(self.objects.sweep());
    }

    /// Applies a mutation and commits it before returning. No caller can
    /// observe the mutation early because it holds `&mut self`; a failed
    /// mutation or commit restores the prior state.
    pub(super) fn transact<T>(
        &mut self,
        change: impl FnOnce(&mut Self) -> Result<T, AccessError>,
    ) -> Result<T, AccessError> {
        if self.persist.is_none() && self.state_file.is_none() {
            return change(self);
        }
        let saved = self.checkpoint()?;
        match change(self).and_then(|value| self.persist_state().map(|()| value)) {
            Ok(value) => Ok(value),
            Err(error) => {
                self.rollback(saved);
                Err(error)
            }
        }
    }

    /// Collects expired objects that no transfer pins and removes stray
    /// blobs. Returns the collected objects.
    pub fn collect_garbage(&mut self, now: u64) -> Result<Vec<ObjectId>, AccessError> {
        // Decided before the checkpoint, whose clone would look like a lease.
        let expired = self.objects.collectable(now);
        let removed = self.transact(|service| {
            service.outbox.retain(|entry| now < entry.expires_at);
            service.prune_delivered(now)?;
            service.prune_transfers(now);
            Ok(service.objects.remove(&expired))
        })?;
        self.objects.sweep()?;
        Ok(removed)
    }

    /// Read-only view of stored objects.
    #[must_use]
    pub const fn objects(&self) -> &ObjectStore {
        &self.objects
    }

    /// Pending deliveries.
    #[must_use]
    pub fn outbox(&self) -> &[OutboxEntry] {
        &self.outbox
    }

    pub(super) fn legacy_outbox(&self) -> Vec<OutboundObject> {
        self.outbox
            .iter()
            .filter_map(|entry| {
                Some(OutboundObject {
                    destination: entry.destination.clone(),
                    object: self.objects.get(&entry.object_id)?,
                })
            })
            .collect()
    }

    /// Public state without object bodies, suitable for owner inspection.
    pub fn public_snapshot(&self) -> Result<AccessSnapshot, AccessError> {
        let (grants, revoked) = self.authority.export_grants();
        Ok(AccessSnapshot {
            version: 1,
            owner: self.owner_key(),
            grants,
            revoked,
            revocation_epoch: self.authority.revocation_epoch(),
            revocation_record: self.authority.revocation_record().cloned(),
            resources: self.exported_resources(),
            objects: Vec::new(),
            outbox: Vec::new(),
            operations: self.operations.clone(),
            services: self.services.values().cloned().collect(),
            device_directories: self
                .directories
                .iter()
                .map(|(mailbox, directory)| PublishedDirectory {
                    mailbox: mailbox.clone(),
                    directory: directory.clone(),
                })
                .collect(),
        })
    }

    fn exported_resources(&self) -> Vec<ResourceRecordState> {
        self.provider
            .as_ref()
            .and_then(|provider| provider.export_state())
            .unwrap_or_else(|| self.resources.export_state())
    }

    pub(super) fn apply_with_intent(
        &mut self,
        _connection: &Connection,
        change: &ChangeRequest,
        scope: Option<(GrantId, String, Vec<u8>)>,
    ) -> Result<ChangeOutcome, AccessError> {
        let generation = self
            .provider
            .as_ref()
            .and_then(|provider| provider.config_generation());
        let Some(generation) = generation.filter(|_| self.persist.is_some()) else {
            let outcome = match self.provider.as_mut() {
                Some(provider) => provider.apply(change, None)?,
                None => self.resources.apply(change, None)?,
            };
            self.record_operation(scope, &outcome);
            return Ok(outcome);
        };
        self.reconcile_intent()?;
        let before = self
            .resource_snapshot(&change.resource)
            .ok_or(AccessError::Denied)?;
        if before.revision != change.expected_revision {
            return Err(AccessError::Conflict);
        }
        self.extra.intent = Some(ChangeIntent {
            generation,
            before: before.desired,
            change: change.clone(),
            scope: scope.clone(),
        });
        if let Err(error) = self.persist_state() {
            self.extra.intent = None;
            return Err(error);
        }
        crash::point("after-intent");
        let provider = self.provider.as_mut().ok_or(AccessError::Denied)?;
        let applied = provider.apply(change, None);
        crash::point("after-external-apply");
        let outcome = match applied {
            Ok(outcome) => outcome,
            Err(error) => {
                // A partly applied change keeps its intent for reconciliation.
                self.reconcile_intent()?;
                return Err(error);
            }
        };
        self.extra.intent = None;
        self.record_operation(scope, &outcome);
        self.persist_state()?;
        Ok(outcome)
    }

    /// Resolves an interrupted external change against current
    /// configuration. Returns whether one was pending.
    pub fn reconcile_intent(&mut self) -> Result<bool, AccessError> {
        let Some(intent) = self.extra.intent.clone() else {
            return Ok(false);
        };
        let Some(generation) = self
            .provider
            .as_ref()
            .and_then(|provider| provider.config_generation())
        else {
            return Ok(false);
        };
        let current = self.resource_snapshot(&intent.change.resource);
        self.transact(|service| {
            if let Some(snapshot) = current
                && intent.applied(generation, &snapshot.desired)
            {
                let outcome = ChangeOutcome {
                    revision: snapshot.revision,
                    snapshot,
                    replayed: false,
                };
                service.record_operation(intent.scope, &outcome);
            }
            service.extra.intent = None;
            Ok(true)
        })
    }

    fn record_operation(
        &mut self,
        scope: Option<(GrantId, String, Vec<u8>)>,
        outcome: &ChangeOutcome,
    ) {
        if let Some((grant_id, key, digest)) = scope {
            if self.operations.len() >= MAX_OPERATION_RECORDS {
                self.operations.remove(0);
            }
            self.operations.push(OperationRecord {
                grant_id,
                key,
                digest,
                outcome: outcome.clone(),
            });
        }
    }
}
