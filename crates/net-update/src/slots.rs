//! A/B update slots and post-update health probes with mock implementations.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use crate::error::UpdateError;
use crate::manifest::ReleaseManifest;

/// Inactive/active installation slot identifier.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotId {
    /// Slot A.
    A,
    /// Slot B.
    B,
}

impl SlotId {
    /// Returns the other slot.
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::A => Self::B,
            Self::B => Self::A,
        }
    }

    /// Returns the stable slot name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::A => "a",
            Self::B => "b",
        }
    }
}

/// Metadata describing one installed release in a slot.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstalledRelease {
    /// Slot holding this release.
    pub slot: SlotId,
    /// Release identifier.
    pub release_id: String,
    /// Manifest counter.
    pub counter: u64,
    /// Full-release SHA-384 hash.
    pub full_release_hash: Vec<u8>,
    /// Downloadable artifact SHA-384 hash.
    pub artifact_sha384: Vec<u8>,
}

impl InstalledRelease {
    /// Creates installed-release metadata.
    #[must_use]
    pub fn new(
        slot: SlotId,
        release_id: &str,
        counter: u64,
        full_release_hash: Vec<u8>,
        artifact_sha384: Vec<u8>,
    ) -> Self {
        Self {
            slot,
            release_id: String::from(release_id),
            counter,
            full_release_hash,
            artifact_sha384,
        }
    }
}

/// A/B slot manager abstraction.
pub trait SlotManager: Send {
    /// Returns the currently active release, if any.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError::Slot`] on failure.
    fn active_release(&self) -> Result<Option<InstalledRelease>, UpdateError>;
    /// Writes and verifies an update into the inactive slot, returning its id.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError::Slot`] on failure.
    fn write_inactive(
        &mut self,
        manifest: &ReleaseManifest,
        artifact: &[u8],
    ) -> Result<SlotId, UpdateError>;
    /// Activates a slot after it was written.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError::Slot`] on failure.
    fn activate(&mut self, slot: SlotId, manifest: &ReleaseManifest) -> Result<(), UpdateError>;
    /// Reverts to the previously active slot without operator involvement.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError::Slot`] on failure.
    fn rollback(&mut self) -> Result<(), UpdateError>;
}

/// Post-update health probe.
pub trait HealthProbe: Send {
    /// Returns whether the newly activated slot passed the health check.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError::HealthCheckFailed`] on probe error.
    fn check(&mut self, slot: SlotId, manifest: &ReleaseManifest) -> Result<bool, UpdateError>;
}

/// Mock A/B slot manager used by tests and deterministic control-plane checks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MockSlotManager {
    /// Slot contents.
    slots: BTreeMap<SlotId, InstalledRelease>,
    /// Current active slot.
    active: Option<SlotId>,
    /// Previous active slot for rollback.
    previous: Option<SlotId>,
    /// Written slots in order.
    writes: Vec<InstalledRelease>,
    /// Number of rollbacks.
    rollbacks: u32,
}

impl MockSlotManager {
    /// Creates an empty two-slot manager.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a manager with one pre-populated active slot.
    #[must_use]
    pub fn with_active(mut self, release: InstalledRelease) -> Self {
        let slot = release.slot;
        let _previous = self.slots.insert(slot, release);
        self.active = Some(slot);
        self
    }

    /// Returns all written releases.
    #[must_use]
    pub fn writes(&self) -> &[InstalledRelease] {
        &self.writes
    }

    /// Returns the number of rollbacks performed.
    #[must_use]
    pub const fn rollbacks(&self) -> u32 {
        self.rollbacks
    }

    /// Returns current active slot.
    #[must_use]
    pub const fn active_slot(&self) -> Option<SlotId> {
        self.active
    }
}

impl SlotManager for MockSlotManager {
    fn active_release(&self) -> Result<Option<InstalledRelease>, UpdateError> {
        Ok(self.active.and_then(|slot| self.slots.get(&slot).cloned()))
    }

    fn write_inactive(
        &mut self,
        manifest: &ReleaseManifest,
        artifact: &[u8],
    ) -> Result<SlotId, UpdateError> {
        if artifact.is_empty() {
            return Err(UpdateError::Slot(String::from("artifact payload is empty")));
        }
        let slot = self.active.map_or(SlotId::B, SlotId::other);
        let release = InstalledRelease {
            slot,
            release_id: manifest.release_id.clone(),
            counter: manifest.counter,
            full_release_hash: manifest.full_release_hash.clone(),
            artifact_sha384: manifest.artifact_sha384.clone(),
        };
        let _previous = self.slots.insert(slot, release.clone());
        self.writes.push(release);
        Ok(slot)
    }

    fn activate(&mut self, slot: SlotId, _manifest: &ReleaseManifest) -> Result<(), UpdateError> {
        if !self.slots.contains_key(&slot) {
            return Err(UpdateError::Slot(alloc::format!(
                "cannot activate unwritten slot {}",
                slot.as_str()
            )));
        }
        if self.active != Some(slot) {
            self.previous = self.active;
            self.active = Some(slot);
        }
        Ok(())
    }

    fn rollback(&mut self) -> Result<(), UpdateError> {
        self.active = self.previous.take();
        self.rollbacks = self.rollbacks.saturating_add(1);
        Ok(())
    }
}

/// Mock health probe with a controllable result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MockHealthProbe {
    /// Whether probes report healthy.
    pub healthy: bool,
    /// Number of probe invocations.
    pub calls: u32,
}

impl MockHealthProbe {
    /// Creates a mock probe.
    #[must_use]
    pub const fn new(healthy: bool) -> Self {
        Self { healthy, calls: 0 }
    }
}

impl HealthProbe for MockHealthProbe {
    fn check(&mut self, _slot: SlotId, _manifest: &ReleaseManifest) -> Result<bool, UpdateError> {
        self.calls = self.calls.saturating_add(1);
        Ok(self.healthy)
    }
}
