//! A/B update slots and post-update health probes with mock implementations.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use std::fs;
use std::path::{Path, PathBuf};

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

/// Serializable on-disk slot-manager state.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FileSlotState {
    /// Currently active slot.
    active: Option<SlotId>,
    /// Previously active slot used for rollback.
    previous: Option<SlotId>,
    /// Installed releases keyed by slot.
    slots: BTreeMap<SlotId, InstalledRelease>,
}

/// Real filesystem A/B slot manager for update staging.
///
/// Each slot is a directory under `root` containing `artifact.bin` and
/// `manifest.json`; `state.json` records active/previous release metadata and
/// is replaced atomically. Writes stage into a temporary directory before
/// rename so an interrupted write cannot corrupt an active slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSlotManager {
    /// Root update slot directory.
    root: PathBuf,
    /// Current slot state.
    state: FileSlotState,
}

impl FileSlotManager {
    /// Opens or initializes a file slot manager at `root`.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError::Slot`] for invalid paths or malformed state.
    pub fn new(root_path: impl Into<PathBuf>) -> Result<Self, UpdateError> {
        let root = root_path.into();
        if root.as_os_str().is_empty() {
            return Err(UpdateError::Slot(String::from(
                "slot root must be non-empty",
            )));
        }
        fs::create_dir_all(&root).map_err(|error| {
            UpdateError::Slot(format!(
                "cannot create slot root {}: {error}",
                root.display()
            ))
        })?;
        let state_path = root.join("state.json");
        let state = match fs::read(&state_path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|error| UpdateError::Slot(format!("malformed slot state: {error}")))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => FileSlotState::default(),
            Err(error) => {
                return Err(UpdateError::Slot(format!(
                    "cannot read slot state: {error}"
                )));
            }
        };
        Ok(Self { root, state })
    }

    /// Returns the root directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Returns the directory for a slot.
    #[must_use]
    pub fn slot_dir(&self, slot: SlotId) -> PathBuf {
        self.root.join(format!("slot-{}", slot.as_str()))
    }

    /// Returns the artifact path for a slot.
    #[must_use]
    pub fn artifact_path(&self, slot: SlotId) -> PathBuf {
        self.slot_dir(slot).join("artifact.bin")
    }

    /// Persists state atomically.
    fn persist_state(&self) -> Result<(), UpdateError> {
        let encoded = serde_json::to_vec_pretty(&self.state)
            .map_err(|error| UpdateError::Slot(error.to_string()))?;
        let state_path = self.root.join("state.json");
        let temp = self.root.join("state.json.tmp");
        fs::write(&temp, &encoded)
            .map_err(|error| UpdateError::Slot(format!("cannot write slot state temp: {error}")))?;
        if let Err(first) = fs::rename(&temp, &state_path) {
            if fs::remove_file(&state_path).is_err() {
                return Err(UpdateError::Slot(format!(
                    "cannot replace slot state: {first}"
                )));
            }
            fs::rename(&temp, &state_path).map_err(|error| {
                UpdateError::Slot(format!("cannot replace slot state: {error}"))
            })?;
        }
        Ok(())
    }
}

impl SlotManager for FileSlotManager {
    fn active_release(&self) -> Result<Option<InstalledRelease>, UpdateError> {
        Ok(self
            .state
            .active
            .and_then(|slot| self.state.slots.get(&slot).cloned()))
    }

    fn write_inactive(
        &mut self,
        manifest: &ReleaseManifest,
        artifact: &[u8],
    ) -> Result<SlotId, UpdateError> {
        if artifact.is_empty() {
            return Err(UpdateError::Slot(String::from("artifact payload is empty")));
        }
        let slot = self.state.active.map_or(SlotId::B, SlotId::other);
        let final_dir = self.slot_dir(slot);
        let temp_dir = self.root.join(format!("slot-{}.tmp", slot.as_str()));
        if temp_dir.exists() {
            fs::remove_dir_all(&temp_dir)
                .map_err(|error| UpdateError::Slot(format!("cannot clear slot temp: {error}")))?;
        }
        fs::create_dir_all(&temp_dir)
            .map_err(|error| UpdateError::Slot(format!("cannot create slot temp: {error}")))?;
        fs::write(temp_dir.join("artifact.bin"), artifact)
            .map_err(|error| UpdateError::Slot(format!("cannot write slot artifact: {error}")))?;
        let manifest_bytes = serde_json::to_vec_pretty(manifest)
            .map_err(|error| UpdateError::Slot(error.to_string()))?;
        fs::write(temp_dir.join("manifest.json"), manifest_bytes)
            .map_err(|error| UpdateError::Slot(format!("cannot write slot manifest: {error}")))?;
        if final_dir.exists() {
            fs::remove_dir_all(&final_dir).map_err(|error| {
                UpdateError::Slot(format!("cannot clear inactive slot: {error}"))
            })?;
        }
        fs::rename(&temp_dir, &final_dir).map_err(|error| {
            UpdateError::Slot(format!("cannot publish slot directory: {error}"))
        })?;
        let release = InstalledRelease {
            slot,
            release_id: manifest.release_id.clone(),
            counter: manifest.counter,
            full_release_hash: manifest.full_release_hash.clone(),
            artifact_sha384: manifest.artifact_sha384.clone(),
        };
        let _previous = self.state.slots.insert(slot, release);
        self.persist_state()?;
        Ok(slot)
    }

    fn activate(&mut self, slot: SlotId, manifest: &ReleaseManifest) -> Result<(), UpdateError> {
        if !self.state.slots.contains_key(&slot) || !self.artifact_path(slot).is_file() {
            return Err(UpdateError::Slot(format!(
                "cannot activate unwritten slot {}",
                slot.as_str()
            )));
        }
        if manifest.release_id.is_empty() {
            return Err(UpdateError::InvalidManifest(String::from(
                "missing release id during activation",
            )));
        }
        if self.state.active != Some(slot) {
            self.state.previous = self.state.active;
            self.state.active = Some(slot);
        }
        self.persist_state()
    }

    fn rollback(&mut self) -> Result<(), UpdateError> {
        self.state.active = self.state.previous.take();
        self.persist_state()
    }
}

/// Health probe verifying that the activated slot artifact and manifest exist
/// and are non-empty on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileArtifactHealthProbe {
    /// Slot root directory.
    root: PathBuf,
}

impl FileArtifactHealthProbe {
    /// Creates a file artifact probe for a slot root.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
}

impl HealthProbe for FileArtifactHealthProbe {
    fn check(&mut self, slot: SlotId, _manifest: &ReleaseManifest) -> Result<bool, UpdateError> {
        let dir = self.root.join(format!("slot-{}", slot.as_str()));
        let artifact = dir.join("artifact.bin");
        let manifest = dir.join("manifest.json");
        let artifact_ok =
            fs::metadata(&artifact).is_ok_and(|metadata| metadata.is_file() && metadata.len() > 0);
        let manifest_ok =
            fs::metadata(&manifest).is_ok_and(|metadata| metadata.is_file() && metadata.len() > 0);
        Ok(artifact_ok && manifest_ok)
    }
}
