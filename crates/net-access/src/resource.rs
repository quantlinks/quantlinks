// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Stable resources with per-resource revisions and projected observations.

use alloc::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::capability::{ResourceId, ResourceKind};
use crate::error::AccessError;

/// Monotonic revision of one resource's desired state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ResourceRevision(u64);

impl ResourceRevision {
    /// Returns the numeric revision.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Public desired and observed state of a resource.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ResourceSnapshot {
    /// Opaque resource identifier.
    pub id: ResourceId,
    /// Resource kind.
    pub kind: ResourceKind,
    /// Committed desired revision.
    pub revision: ResourceRevision,
    /// Desired settings visible to this client.
    pub desired: BTreeMap<String, Value>,
    /// Last observed state. Observation never advances the desired revision.
    pub observed: BTreeMap<String, Value>,
}

/// A service-defined set of fields that an integration client may change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ResourceSchema {
    /// Fields managed through typed public operations.
    pub managed_fields: BTreeSet<String>,
    /// Fields that are write-only and never included in a snapshot.
    pub secret_fields: BTreeSet<String>,
    /// Sensitivity of each managed field. A managed field without a
    /// declaration counts as sensitive.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sensitivity: BTreeMap<String, Sensitivity>,
}

/// Who may change a managed field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum Sensitivity {
    /// Any client holding the write capability.
    Routine,
    /// The owner must approve each change.
    OwnerApproval,
}

/// Fields that always need owner approval, whatever a schema declares.
#[must_use]
pub fn always_sensitive(kind: ResourceKind, field: &str) -> bool {
    match kind {
        ResourceKind::Peer => matches!(field, "verified" | "blocked"),
        ResourceKind::Radio => matches!(
            field,
            "region_preset"
                | "frequency_hz"
                | "bandwidth_khz"
                | "tx_power_dbm"
                | "spreading_factor"
                | "coding_rate"
                | "device"
                | "kind"
        ),
        _ => false,
    }
}

impl ResourceSchema {
    /// Declares each managed field with its sensitivity.
    #[must_use]
    pub fn declare(routine: &[&str], sensitive: &[&str]) -> Self {
        let sensitivity: BTreeMap<String, Sensitivity> = routine
            .iter()
            .map(|field| ((*field).to_owned(), Sensitivity::Routine))
            .chain(
                sensitive
                    .iter()
                    .map(|field| ((*field).to_owned(), Sensitivity::OwnerApproval)),
            )
            .collect();
        Self {
            managed_fields: sensitivity.keys().cloned().collect(),
            secret_fields: BTreeSet::new(),
            sensitivity,
        }
    }

    /// Adds write-only fields.
    #[must_use]
    pub fn with_secrets(mut self, secrets: &[&str]) -> Self {
        self.secret_fields
            .extend(secrets.iter().map(|field| (*field).to_owned()));
        self
    }

    /// Rejects empty changes, undeclared or secret fields, and oversized
    /// values.
    pub fn check(&self, change: &ChangeRequest) -> Result<(), AccessError> {
        if change.set.is_empty() || change.set.len() > ResourceStore::MAX_FIELDS {
            return Err(AccessError::Invalid(
                "a change must set between 1 and 64 fields".into(),
            ));
        }
        for (field, value) in &change.set {
            if self.secret_fields.contains(field) {
                return Err(AccessError::Invalid(
                    "secrets require the write-only secret operation".into(),
                ));
            }
            if !self.managed_fields.contains(field) {
                return Err(AccessError::Invalid(format!(
                    "field {field} is not managed through integration access"
                )));
            }
            validate_value(value)?;
        }
        Ok(())
    }

    /// Checks `change` and reports whether it needs owner approval.
    pub fn needs_approval(
        &self,
        kind: ResourceKind,
        change: &ChangeRequest,
    ) -> Result<bool, AccessError> {
        self.check(change)?;
        Ok(change.set.keys().any(|field| {
            always_sensitive(kind, field)
                || self.sensitivity.get(field) != Some(&Sensitivity::Routine)
        }))
    }
}

/// Request to change fields on exactly one resource.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ChangeRequest {
    /// Resource being changed.
    pub resource: ResourceId,
    /// Caller's last observed revision.
    pub expected_revision: ResourceRevision,
    /// Managed fields to replace.
    pub set: BTreeMap<String, Value>,
}

/// Committed result of a change request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ChangeOutcome {
    /// New committed revision.
    pub revision: ResourceRevision,
    /// Resulting public snapshot.
    pub snapshot: ResourceSnapshot,
    /// Whether the request matched an already-committed idempotency key.
    pub replayed: bool,
}

/// A projected change. Only resources visible to the receiving grant are
/// returned by [`ResourceStore::changes_since`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ResourceEvent {
    /// Monotonic event sequence.
    pub sequence: u64,
    /// Resource after the change.
    pub snapshot: ResourceSnapshot,
    /// Names of fields that changed. Secret field names are omitted.
    pub changed_fields: Vec<String>,
}

/// Result of resuming a watch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum WatchResult {
    /// Retained events after the supplied sequence.
    Events(Vec<ResourceEvent>),
    /// The requested history is no longer retained; start from this snapshot.
    Reset(Vec<ResourceSnapshot>),
}

#[derive(Debug, Clone)]
struct ResourceRecord {
    kind: ResourceKind,
    schema: ResourceSchema,
    snapshot: ResourceSnapshot,
}

/// Durable form of one resource. Secrets are intentionally absent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ResourceRecordState {
    /// Resource kind.
    pub kind: ResourceKind,
    /// Typed field policy.
    pub schema: ResourceSchema,
    /// Desired revision, desired fields, and last observation.
    pub snapshot: ResourceSnapshot,
}

/// Backend that owns resource snapshots, revisions, projection, and
/// mutations.
///
/// The daemon implements this boundary so authorization stays in the access
/// protocol while real resources remain owned by the daemon.
pub trait ResourceProvider: Send {
    /// Returns one resource snapshot.
    fn snapshot(&self, id: &ResourceId) -> Option<ResourceSnapshot>;

    /// Lists snapshots of one kind.
    fn list(&self, kind: ResourceKind) -> Vec<ResourceSnapshot>;

    /// Applies one authorized change atomically.
    ///
    /// # Errors
    ///
    /// Returns the backend's validation, conflict, or storage failure.
    fn apply(
        &mut self,
        request: &ChangeRequest,
        idempotency_key: Option<&str>,
    ) -> Result<ChangeOutcome, AccessError>;

    /// Stores one authorized write-only secret.
    ///
    /// # Errors
    ///
    /// Returns the backend's validation or storage failure.
    fn store_write_only(
        &mut self,
        id: &ResourceId,
        field: &str,
        value: Vec<u8>,
    ) -> Result<usize, AccessError>;

    /// Returns events after a sequence filtered by a caller-supplied predicate.
    fn filtered_changes(
        &self,
        after_sequence: u64,
        visible: &dyn Fn(ResourceKind, &ResourceId) -> bool,
    ) -> WatchResult;

    /// Returns the current event sequence.
    fn sequence(&self) -> u64;

    /// Exports durable public state when this backend supports snapshotting.
    fn export_state(&self) -> Option<Vec<ResourceRecordState>>;

    /// Schema of one resource. Changes are refused without one.
    fn schema(&self, id: &ResourceId) -> Option<ResourceSchema> {
        self.export_state()?
            .into_iter()
            .find(|record| record.snapshot.id == *id)
            .map(|record| record.schema)
    }

    /// Durable generation of external configuration. Providers that return
    /// one get a write-ahead intent record around every applied change.
    fn config_generation(&self) -> Option<u64> {
        None
    }
}

/// In-memory resource model used by a daemon adapter. The adapter supplies
/// validated public fields; this type owns optimistic concurrency, write-only
/// secret handling, and bounded change projection.
#[derive(Debug, Default, Clone)]
pub struct ResourceStore {
    resources: BTreeMap<String, ResourceRecord>,
    secrets: BTreeMap<(String, String), Vec<u8>>,
    events: VecDeque<ResourceEvent>,
    next_sequence: u64,
    idempotency: BTreeMap<String, (String, ChangeOutcome)>,
}

impl ResourceStore {
    /// Maximum retained change events. Older events cause a watch reset.
    pub const RETAINED_EVENTS: usize = 256;
    /// Maximum fields in a request.
    pub const MAX_FIELDS: usize = 64;

    /// Inserts or replaces a resource definition with its validated schema.
    ///
    /// # Errors
    ///
    /// Returns [`AccessError::Invalid`] for duplicate identifiers or secrets
    /// named as ordinary fields.
    pub fn register(
        &mut self,
        kind: ResourceKind,
        id: ResourceId,
        schema: ResourceSchema,
        desired: BTreeMap<String, Value>,
        observed: BTreeMap<String, Value>,
    ) -> Result<(), AccessError> {
        if self.resources.contains_key(id.as_str()) {
            return Err(AccessError::Invalid("resource already registered".into()));
        }
        if let Some(field) = schema
            .managed_fields
            .intersection(&schema.secret_fields)
            .next()
        {
            return Err(AccessError::Invalid(format!(
                "field {field} cannot be both managed and secret"
            )));
        }
        for field in desired.keys() {
            if schema.secret_fields.contains(field) {
                return Err(AccessError::Invalid(
                    "secret fields cannot be seeded through desired state".into(),
                ));
            }
        }
        let snapshot = ResourceSnapshot {
            id: id.clone(),
            kind,
            revision: ResourceRevision(0),
            desired,
            observed,
        };
        self.resources.insert(
            id.as_str().to_owned(),
            ResourceRecord {
                kind,
                schema,
                snapshot,
            },
        );
        Ok(())
    }

    /// Returns a resource snapshot.
    #[must_use]
    pub fn snapshot(&self, id: &ResourceId) -> Option<&ResourceSnapshot> {
        self.resources
            .get(id.as_str())
            .map(|record| &record.snapshot)
    }

    /// Returns the schema of one resource.
    #[must_use]
    pub fn schema(&self, id: &ResourceId) -> Option<&ResourceSchema> {
        self.resources.get(id.as_str()).map(|record| &record.schema)
    }

    /// Lists complete snapshots of one kind, ordered by identifier.
    #[must_use]
    pub fn list(&self, kind: ResourceKind) -> Vec<ResourceSnapshot> {
        self.resources
            .values()
            .filter(|record| record.kind == kind)
            .map(|record| record.snapshot.clone())
            .collect()
    }

    /// Applies a change atomically. The idempotency key is optional; when
    /// present, a replay returns the first outcome without applying again.
    ///
    /// # Errors
    ///
    /// Returns [`AccessError::Conflict`] for a stale revision and
    /// [`AccessError::Invalid`] for unknown, unmanaged, or secret fields.
    pub fn apply(
        &mut self,
        request: &ChangeRequest,
        idempotency_key: Option<&str>,
    ) -> Result<ChangeOutcome, AccessError> {
        if request.set.is_empty() || request.set.len() > Self::MAX_FIELDS {
            return Err(AccessError::Invalid(
                "a change must set between 1 and 64 fields".into(),
            ));
        }
        if let Some(key) = idempotency_key {
            if key.is_empty() || key.len() > 128 {
                return Err(AccessError::Invalid(
                    "idempotency key must be 1..=128 characters".into(),
                ));
            }
            if let Some((original_resource, outcome)) = self.idempotency.get(key) {
                if original_resource != request.resource.as_str() {
                    return Err(AccessError::Invalid(
                        "idempotency key was used for another resource".into(),
                    ));
                }
                return Ok(ChangeOutcome {
                    replayed: true,
                    ..outcome.clone()
                });
            }
        }
        let record = self
            .resources
            .get_mut(request.resource.as_str())
            .ok_or_else(|| AccessError::Invalid("unknown resource".into()))?;
        if record.snapshot.revision != request.expected_revision {
            return Err(AccessError::Conflict);
        }
        record.schema.check(request)?;
        let next = ResourceRevision(
            record
                .snapshot
                .revision
                .0
                .checked_add(1)
                .ok_or_else(|| AccessError::Invalid("revision overflow".into()))?,
        );
        record.snapshot.revision = next;
        record
            .snapshot
            .desired
            .extend(request.set.iter().map(|(k, v)| (k.clone(), v.clone())));
        let snapshot = record.snapshot.clone();
        let outcome = ChangeOutcome {
            revision: next,
            snapshot,
            replayed: false,
        };
        if let Some(key) = idempotency_key {
            self.idempotency.insert(
                key.to_owned(),
                (request.resource.as_str().to_owned(), outcome.clone()),
            );
        }
        self.next_sequence = self.next_sequence.saturating_add(1);
        let event = ResourceEvent {
            sequence: self.next_sequence,
            snapshot: outcome.snapshot.clone(),
            changed_fields: request.set.keys().cloned().collect(),
        };
        self.events.push_back(event);
        while self.events.len() > Self::RETAINED_EVENTS {
            let removed = self.events.pop_front();
            drop(removed);
        }
        Ok(outcome)
    }

    /// Stores a write-only secret without putting it in desired state or an
    /// event. The returned byte count is non-secret metadata.
    ///
    /// # Errors
    ///
    /// Returns [`AccessError::Invalid`] for an undeclared secret field or an
    /// oversized value.
    pub fn store_write_only(
        &mut self,
        id: &ResourceId,
        field: &str,
        value: Vec<u8>,
    ) -> Result<usize, AccessError> {
        if value.is_empty() || value.len() > 4096 {
            return Err(AccessError::Invalid(
                "secret value must be 1..=4096 bytes".into(),
            ));
        }
        let record = self
            .resources
            .get(id.as_str())
            .ok_or_else(|| AccessError::Invalid("unknown resource".into()))?;
        if !record.schema.secret_fields.contains(field) {
            return Err(AccessError::Invalid("field is not write-only".into()));
        }
        let length = value.len();
        self.secrets
            .insert((id.as_str().to_owned(), field.to_owned()), value);
        Ok(length)
    }

    /// Reports whether a secret is set without revealing its value.
    #[must_use]
    pub fn secret_is_set(&self, id: &ResourceId, field: &str) -> bool {
        self.secrets
            .contains_key(&(id.as_str().to_owned(), field.to_owned()))
    }

    /// Synchronizes a daemon-owned resource projection. Desired changes bump
    /// the committed revision and emit a normal change event; observation-only
    /// changes do not. Returns the current snapshot.
    ///
    /// # Errors
    ///
    /// Returns schema validation failure for a new resource.
    pub fn synchronize(
        &mut self,
        kind: ResourceKind,
        id: ResourceId,
        schema: ResourceSchema,
        mut desired: BTreeMap<String, Value>,
        observed: BTreeMap<String, Value>,
    ) -> Result<ResourceSnapshot, AccessError> {
        if !self.resources.contains_key(id.as_str()) {
            self.register(kind, id.clone(), schema, desired, observed)?;
            return self
                .snapshot(&id)
                .cloned()
                .ok_or_else(|| AccessError::Invalid("resource disappeared".into()));
        }
        let record = self
            .resources
            .get_mut(id.as_str())
            .ok_or_else(|| AccessError::Invalid("resource disappeared".into()))?;
        if record.kind != kind {
            return Err(AccessError::Invalid("resource kind changed".into()));
        }
        record.schema = schema;
        record.snapshot.observed = observed;
        if record.snapshot.desired == desired {
            return Ok(record.snapshot.clone());
        }
        let changed: Vec<String> = desired
            .keys()
            .chain(record.snapshot.desired.keys())
            .filter(|field| desired.get(*field) != record.snapshot.desired.get(*field))
            .cloned()
            .collect();
        let next = ResourceRevision(
            record
                .snapshot
                .revision
                .0
                .checked_add(1)
                .ok_or_else(|| AccessError::Invalid("revision overflow".into()))?,
        );
        record.snapshot.revision = next;
        core::mem::swap(&mut record.snapshot.desired, &mut desired);
        let snapshot = record.snapshot.clone();
        self.next_sequence = self.next_sequence.saturating_add(1);
        self.events.push_back(ResourceEvent {
            sequence: self.next_sequence,
            snapshot: snapshot.clone(),
            changed_fields: changed,
        });
        while self.events.len() > Self::RETAINED_EVENTS {
            let removed = self.events.pop_front();
            drop(removed);
        }
        Ok(snapshot)
    }

    /// Forgets an observation-only resource, such as a route that went away.
    /// Resources with managed or secret fields carry revisions and are kept.
    pub fn retire(&mut self, id: &ResourceId) {
        self.resources.retain(|held, record| {
            held != id.as_str()
                || !record.schema.managed_fields.is_empty()
                || !record.schema.secret_fields.is_empty()
        });
    }

    /// Updates observed state without advancing desired revision or producing
    /// a user-visible change event. Observation is a coalesced projection.
    pub fn observe(&mut self, id: &ResourceId, observed: BTreeMap<String, Value>) {
        if let Some(record) = self.resources.get_mut(id.as_str()) {
            record.snapshot.observed = observed;
        }
    }

    /// Returns events after `after_sequence` for resources selected by a
    /// caller-supplied visibility predicate. A reset snapshot is returned when
    /// the sequence is outside retained history.
    #[must_use]
    pub fn changes_since(
        &self,
        after_sequence: u64,
        visible: impl Fn(ResourceKind, &ResourceId) -> bool,
    ) -> WatchResult {
        let oldest = self.events.front().map_or_else(
            || self.next_sequence.saturating_add(1),
            |event| event.sequence,
        );
        if after_sequence.saturating_add(1) < oldest {
            return WatchResult::Reset(
                self.resources
                    .values()
                    .filter(|record| visible(record.kind, &record.snapshot.id))
                    .map(|record| record.snapshot.clone())
                    .collect(),
            );
        }
        WatchResult::Events(
            self.events
                .iter()
                .filter(|event| event.sequence > after_sequence)
                .filter(|event| visible(event.snapshot.kind, &event.snapshot.id))
                .cloned()
                .collect(),
        )
    }

    /// Exports committed resource state without secrets or ephemeral events.
    #[must_use]
    pub fn export_state(&self) -> Vec<ResourceRecordState> {
        self.resources
            .values()
            .map(|record| ResourceRecordState {
                kind: record.kind,
                schema: record.schema.clone(),
                snapshot: record.snapshot.clone(),
            })
            .collect()
    }

    /// Restores durable resource state. Idempotency and watch history are
    /// process-local unless separately recorded by the operation service.
    ///
    /// # Errors
    ///
    /// Returns an error for duplicate identifiers or invalid field policy.
    pub fn import_state(&mut self, records: Vec<ResourceRecordState>) -> Result<(), AccessError> {
        self.resources.clear();
        for record in records {
            let id = record.snapshot.id.clone();
            if id.as_str() != record.snapshot.id.as_str()
                || self.resources.contains_key(id.as_str())
            {
                return Err(AccessError::Invalid("duplicate resource identifier".into()));
            }
            for field in &record.schema.secret_fields {
                if record.snapshot.desired.contains_key(field)
                    || record.snapshot.observed.contains_key(field)
                {
                    return Err(AccessError::Invalid(
                        "secret field present in durable public state".into(),
                    ));
                }
            }
            self.resources.insert(
                id.as_str().to_owned(),
                ResourceRecord {
                    kind: record.kind,
                    schema: record.schema,
                    snapshot: record.snapshot,
                },
            );
        }
        Ok(())
    }

    /// Returns the latest committed event sequence.
    #[must_use]
    pub const fn sequence(&self) -> u64 {
        self.next_sequence
    }
}

impl ResourceProvider for ResourceStore {
    fn schema(&self, id: &ResourceId) -> Option<ResourceSchema> {
        self.schema(id).cloned()
    }

    fn snapshot(&self, id: &ResourceId) -> Option<ResourceSnapshot> {
        self.snapshot(id).cloned()
    }

    fn list(&self, kind: ResourceKind) -> Vec<ResourceSnapshot> {
        self.list(kind)
    }

    fn apply(
        &mut self,
        request: &ChangeRequest,
        idempotency_key: Option<&str>,
    ) -> Result<ChangeOutcome, AccessError> {
        self.apply(request, idempotency_key)
    }

    fn store_write_only(
        &mut self,
        id: &ResourceId,
        field: &str,
        value: Vec<u8>,
    ) -> Result<usize, AccessError> {
        self.store_write_only(id, field, value)
    }

    fn filtered_changes(
        &self,
        after_sequence: u64,
        visible: &dyn Fn(ResourceKind, &ResourceId) -> bool,
    ) -> WatchResult {
        self.changes_since(after_sequence, |kind, id| visible(kind, id))
    }

    fn sequence(&self) -> u64 {
        self.sequence()
    }

    fn export_state(&self) -> Option<Vec<ResourceRecordState>> {
        Some(self.export_state())
    }
}

pub(crate) fn validate_value(value: &Value) -> Result<(), AccessError> {
    fn walk(value: &Value, depth: usize, budget: &mut usize) -> Result<(), AccessError> {
        if depth > 8 {
            return Err(AccessError::Invalid("value nesting is too deep".into()));
        }
        *budget = budget
            .checked_add(1)
            .ok_or_else(|| AccessError::Invalid("value is too large".into()))?;
        if *budget > 1024 {
            return Err(AccessError::Invalid("value is too large".into()));
        }
        match value {
            Value::Null | Value::Bool(_) | Value::Number(_) => Ok(()),
            Value::String(text) if text.len() <= 8192 => Ok(()),
            Value::String(_) => Err(AccessError::Invalid("string value is too large".into())),
            Value::Array(items) => {
                if items.len() > 256 {
                    return Err(AccessError::Invalid("array value is too large".into()));
                }
                for item in items {
                    walk(item, depth.saturating_add(1), budget)?;
                }
                Ok(())
            }
            Value::Object(fields) => {
                if fields.len() > 128 {
                    return Err(AccessError::Invalid("object value is too large".into()));
                }
                for item in fields.values() {
                    walk(item, depth.saturating_add(1), budget)?;
                }
                Ok(())
            }
        }
    }
    let mut budget = 0_usize;
    walk(value, 0, &mut budget)
}
