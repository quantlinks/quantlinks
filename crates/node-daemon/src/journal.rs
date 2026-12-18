//! Crash-only network-state journal, boot reconciliation, single-instance lock,
//! and doctor repair.

use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use net_config::ConfigDocument;
use serde::{Deserialize, Serialize};

use crate::error::DaemonError;
use crate::host::{HostNetwork, HostNetworkSnapshot, NetworkIntent};

/// Intended network state persisted before host programming is applied.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JournaledNetworkState {
    /// Configuration generation associated with the journaled intent.
    pub generation: u64,
    /// Intended host network state.
    pub intent: NetworkIntent,
    /// Active validated configuration persisted with the journal so config and
    /// host intent recover atomically across crash/restart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<ConfigDocument>,
}

/// Durable storage for the network-state journal.
pub trait JournalStore: Send {
    /// Reads the current journal entry, if any.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::Journal`] for read/parse failures.
    fn read(&self) -> Result<Option<JournaledNetworkState>, DaemonError>;
    /// Atomically writes/replaces the journal entry.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::Journal`] for write/sync/rename failures.
    fn write(&self, state: &JournaledNetworkState) -> Result<(), DaemonError>;
    /// Clears the journal entry when no network state is intended.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::Journal`] for removal failures.
    fn clear(&self) -> Result<(), DaemonError>;
}

/// In-memory journal shared by tests.
#[derive(Debug, Clone, Default)]
pub struct MemoryJournal {
    /// Shared entry.
    state: Arc<Mutex<Option<JournaledNetworkState>>>,
}

impl MemoryJournal {
    /// Creates an empty in-memory journal.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the journaled entry directly.
    #[must_use]
    pub fn current(&self) -> Option<JournaledNetworkState> {
        self.state
            .lock()
            .map_or_else(|_| None, |guard| guard.clone())
    }
}

impl JournalStore for MemoryJournal {
    fn read(&self) -> Result<Option<JournaledNetworkState>, DaemonError> {
        self.state
            .lock()
            .map(|guard| guard.clone())
            .map_err(|_| DaemonError::Journal(String::from("memory journal lock poisoned")))
    }

    fn write(&self, state: &JournaledNetworkState) -> Result<(), DaemonError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| DaemonError::Journal(String::from("memory journal lock poisoned")))?;
        *guard = Some(state.clone());
        Ok(())
    }

    fn clear(&self) -> Result<(), DaemonError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| DaemonError::Journal(String::from("memory journal lock poisoned")))?;
        *guard = None;
        Ok(())
    }
}

/// JSON file journal with fsync + rename replacement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileJournal {
    /// Journal file path.
    path: PathBuf,
}

impl FileJournal {
    /// Creates a file journal at the provided path.
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Returns the journal path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl JournalStore for FileJournal {
    fn read(&self) -> Result<Option<JournaledNetworkState>, DaemonError> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(DaemonError::Journal(error.to_string())),
        };
        let state = serde_json::from_slice(&bytes)
            .map_err(|error| DaemonError::Journal(error.to_string()))?;
        Ok(Some(state))
    }

    fn write(&self, state: &JournaledNetworkState) -> Result<(), DaemonError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|error| DaemonError::Journal(error.to_string()))?;
        }
        let encoded = serde_json::to_vec_pretty(state)
            .map_err(|error| DaemonError::Journal(error.to_string()))?;
        let temp = self.path.with_extension("json.tmp");
        let mut file =
            File::create(&temp).map_err(|error| DaemonError::Journal(error.to_string()))?;
        file.write_all(&encoded)
            .map_err(|error| DaemonError::Journal(error.to_string()))?;
        file.sync_all()
            .map_err(|error| DaemonError::Journal(error.to_string()))?;
        if let Err(first) = fs::rename(&temp, &self.path) {
            if fs::remove_file(&self.path).is_err() {
                return Err(DaemonError::Journal(format!(
                    "journal rename failed: {first}"
                )));
            }
            fs::rename(&temp, &self.path)
                .map_err(|error| DaemonError::Journal(format!("journal rename failed: {error}")))?;
        }
        Ok(())
    }

    fn clear(&self) -> Result<(), DaemonError> {
        match fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(DaemonError::Journal(error.to_string())),
        }
    }
}

/// Report from boot reconciliation or `doctor --repair`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconcileReport {
    /// Whether a journaled intent was restored.
    pub restored_from_journal: bool,
    /// Generation restored from the journal (0 when no journal existed).
    pub restored_generation: u64,
    /// Orphan routes removed from the host.
    pub orphan_routes_removed: Vec<String>,
    /// Whether resolver state was repaired.
    pub resolver_repaired: bool,
    /// Whether firewall state was repaired.
    pub firewall_repaired: bool,
    /// Whether any host change was required.
    pub changed_host_state: bool,
}

impl ReconcileReport {
    /// Returns a clean report requiring no repairs.
    #[must_use]
    pub const fn clean() -> Self {
        Self {
            restored_from_journal: false,
            restored_generation: 0,
            orphan_routes_removed: Vec::new(),
            resolver_repaired: false,
            firewall_repaired: false,
            changed_host_state: false,
        }
    }
}

/// Reconciles host network state with the journal, repairing orphan routes,
/// resolver settings, and firewall state. With no journal, host state is
/// cleaned to the empty intent.
///
/// # Errors
///
/// Returns journal read, host snapshot, or host programming errors.
pub fn reconcile_network_state(
    host: &mut dyn HostNetwork,
    journal: &dyn JournalStore,
) -> Result<ReconcileReport, DaemonError> {
    let journaled = journal.read()?;
    let desired = journaled
        .as_ref()
        .map_or_else(NetworkIntent::empty, |entry| entry.intent.clone());
    let before = host.snapshot()?;
    let orphan_routes_removed = detect_orphans(&before, &desired);
    let resolver_repaired = before.resolver != desired.resolver;
    let firewall_repaired = before.firewall_enabled != desired.firewall_enabled;
    let changed_host_state = !before.network_matches(&desired) || !orphan_routes_removed.is_empty();
    if changed_host_state {
        host.apply_network_state(&desired)?;
    }
    let after = host.snapshot()?;
    if !after.network_matches(&desired) {
        return Err(DaemonError::Journal(String::from(
            "host network state does not match reconciled intent",
        )));
    }
    Ok(ReconcileReport {
        restored_from_journal: journaled.is_some(),
        restored_generation: journaled.map_or(0, |entry| entry.generation),
        orphan_routes_removed,
        resolver_repaired,
        firewall_repaired,
        changed_host_state,
    })
}

/// Returns routes present on the host but absent from the desired intent.
fn detect_orphans(before: &HostNetworkSnapshot, desired: &NetworkIntent) -> Vec<String> {
    let mut orphans = Vec::new();
    for route in &before.routes {
        if !desired.routes.contains(route) {
            orphans.push(route.clone());
        }
    }
    orphans
}

/// Single-instance lock guarding one `netd` per state directory.
#[derive(Debug)]
pub struct InstanceLock {
    /// Lock file path.
    path: PathBuf,
    /// Held lock file handle.
    _file: File,
}

impl InstanceLock {
    /// Acquires an exclusive single-instance lock.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::AlreadyRunning`] when the lock exists, or
    /// [`DaemonError::Io`] for filesystem failures.
    pub fn acquire(path: impl Into<PathBuf>) -> Result<Self, DaemonError> {
        let lock_path = path.into();
        if let Some(parent) = lock_path.parent() {
            fs::create_dir_all(parent).map_err(|error| DaemonError::Io(error.to_string()))?;
        }
        let mut file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock_path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                return Err(DaemonError::AlreadyRunning(lock_path.display().to_string()));
            }
            Err(error) => return Err(DaemonError::Io(error.to_string())),
        };
        let pid = alloc::format!("{}\n", std::process::id());
        file.write_all(pid.as_bytes())
            .map_err(|error| DaemonError::Io(error.to_string()))?;
        file.sync_all()
            .map_err(|error| DaemonError::Io(error.to_string()))?;
        Ok(Self {
            path: lock_path,
            _file: file,
        })
    }

    /// Returns the lock path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        match fs::remove_file(&self.path) {
            Ok(()) => {}
            Err(_error) => {}
        }
    }
}

/// Doctor report for diagnostics and `--repair`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorReport {
    /// Whether host network state is already consistent with the journal.
    pub healthy: bool,
    /// Reconciliation/repair actions performed (or that would be performed).
    pub reconcile: ReconcileReport,
}

/// `doctor --repair` implementation over injected host/journal interfaces.
#[non_exhaustive]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Doctor;

impl Doctor {
    /// Inspects host state without applying changes.
    ///
    /// # Errors
    ///
    /// Returns journal read or host snapshot errors.
    pub fn inspect(
        host: &dyn HostNetwork,
        journal: &dyn JournalStore,
    ) -> Result<DoctorReport, DaemonError> {
        let journaled = journal.read()?;
        let desired = journaled
            .as_ref()
            .map_or_else(NetworkIntent::empty, |entry| entry.intent.clone());
        let snapshot = host.snapshot()?;
        let orphans = detect_orphans(&snapshot, &desired);
        let healthy = snapshot.network_matches(&desired) && orphans.is_empty();
        let reconcile = ReconcileReport {
            restored_from_journal: journaled.is_some(),
            restored_generation: journaled.map_or(0, |entry| entry.generation),
            orphan_routes_removed: orphans,
            resolver_repaired: snapshot.resolver != desired.resolver,
            firewall_repaired: snapshot.firewall_enabled != desired.firewall_enabled,
            changed_host_state: !healthy,
        };
        Ok(DoctorReport { healthy, reconcile })
    }

    /// Repairs host routes/resolver/firewall to match the journal.
    ///
    /// # Errors
    ///
    /// Returns journal read, host snapshot, or host programming errors.
    pub fn repair(
        host: &mut dyn HostNetwork,
        journal: &dyn JournalStore,
    ) -> Result<DoctorReport, DaemonError> {
        let reconcile = reconcile_network_state(host, journal)?;
        Ok(DoctorReport {
            healthy: true,
            reconcile,
        })
    }
}
