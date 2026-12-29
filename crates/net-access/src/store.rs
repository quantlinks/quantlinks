// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Transactional access storage: one atomic record set plus content-addressed
//! blobs that are durable before any record refers to them.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use redb::{Database, ReadableDatabase as _, ReadableTable as _, TableDefinition};

use crate::content::{ObjectDocument, ObjectHeader, ObjectId};
use crate::error::AccessError;

const RECORDS: TableDefinition<'static, &str, &[u8]> = TableDefinition::new("access_records");

/// Failpoints used by the crash-injection harness. They compile to nothing
/// unless the `crash-test` feature is enabled.
pub mod crash {
    /// Process exit status at an armed failpoint.
    pub const EXIT_CODE: i32 = 86;

    #[cfg(feature = "crash-test")]
    static ARMED: std::sync::Mutex<Option<(u64, u64)>> = std::sync::Mutex::new(None);

    /// Stops the process when it reaches the failpoint numbered `nth`.
    #[cfg(feature = "crash-test")]
    pub fn arm(nth: u64) {
        if let Ok(mut armed) = ARMED.lock() {
            *armed = Some((nth, 0));
        }
    }

    /// Failpoints passed since [`arm`].
    #[cfg(feature = "crash-test")]
    pub fn passed() -> u64 {
        ARMED
            .lock()
            .ok()
            .and_then(|armed| armed.map(|(_, count)| count))
            .unwrap_or(0)
    }

    /// Marks a boundary at which the harness may stop the process.
    #[cfg(not(feature = "crash-test"))]
    pub const fn point(_name: &str) {}

    /// Marks a boundary at which the harness may stop the process.
    #[cfg(feature = "crash-test")]
    pub fn point(_name: &str) {
        let Ok(mut armed) = ARMED.lock() else {
            return;
        };
        if let Some((target, count)) = armed.as_mut() {
            if count == target {
                // Exiting skips destructors in the same way a kill does.
                #[allow(
                    clippy::exit,
                    reason = "the crash harness must stop the child without unwinding"
                )]
                std::process::exit(EXIT_CODE);
            }
            *count = count.saturating_add(1);
        }
    }
}

/// Logical table of the access record set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Table {
    /// Format, owner, and integrity seal.
    Meta,
    /// Owner-signed grants.
    Grants,
    /// Revocation epoch and revoked grants.
    Revocations,
    /// Personal device directories.
    Directories,
    /// Registered interactive services.
    Services,
    /// Node-held service mailbox keys.
    ServiceKeys,
    /// Index of stored object blobs.
    Objects,
    /// Deliveries awaiting completion.
    Outbox,
    /// Storage accounting.
    Quota,
    /// Idempotent operation results.
    Operations,
    /// Resource revisions.
    Resources,
    /// Write-ahead intent for external configuration.
    Intents,
    /// Owner policy and node settings.
    Settings,
}

impl Table {
    const ALL: [Self; 13] = [
        Self::Meta,
        Self::Grants,
        Self::Revocations,
        Self::Directories,
        Self::Services,
        Self::ServiceKeys,
        Self::Objects,
        Self::Outbox,
        Self::Quota,
        Self::Operations,
        Self::Resources,
        Self::Intents,
        Self::Settings,
    ];

    /// Stable on-disk name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Meta => "meta",
            Self::Grants => "grants",
            Self::Revocations => "revocations",
            Self::Directories => "directories",
            Self::Services => "services",
            Self::ServiceKeys => "service-keys",
            Self::Objects => "objects",
            Self::Outbox => "outbox",
            Self::Quota => "quota",
            Self::Operations => "operations",
            Self::Resources => "resources",
            Self::Intents => "intents",
            Self::Settings => "settings",
        }
    }
}

/// Address of one record.
pub type RecordKey = (Table, String);
/// Complete record set.
pub type Records = BTreeMap<RecordKey, Vec<u8>>;
/// Changes applied atomically. `None` deletes.
pub type Batch = Vec<(RecordKey, Option<Vec<u8>>)>;

/// Backend for access state.
pub trait AccessStore: Send {
    /// Reads every record.
    fn load(&self) -> Result<Records, AccessError>;
    /// Applies every change durably, or none.
    fn commit(&mut self, batch: &Batch) -> Result<(), AccessError>;
    /// Releases the backend so another owner can open it. Later calls fail.
    fn close(&mut self);
    /// Area that holds object containers.
    fn blobs(&self) -> BlobStore;
}

pub(crate) fn storage(error: impl core::fmt::Display) -> AccessError {
    AccessError::Storage(error.to_string())
}

fn private_dir(path: &Path) -> Result<(), AccessError> {
    fs::create_dir_all(path).map_err(storage)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(storage)?;
    }
    Ok(())
}

fn create_private(path: &Path) -> Result<File, AccessError> {
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(path).map_err(storage)
}

/// Atomically and durably replaces an owner-only file.
pub fn write_durable(path: &Path, bytes: &[u8]) -> Result<(), AccessError> {
    replace_file(path, bytes, |_| Ok(()))
}

fn replace_file(
    path: &Path,
    bytes: &[u8],
    check: impl FnOnce(&Path) -> Result<(), AccessError>,
) -> Result<(), AccessError> {
    let parent = path
        .parent()
        .ok_or_else(|| storage("file path has no parent"))?;
    let temporary = parent.join(format!(
        ".{}.tmp",
        crate::key::hex(&net_crypto::random_array::<12>()?)
    ));
    crash::point("before-write");
    let mut file = create_private(&temporary)?;
    let written = (|| {
        file.write_all(bytes).map_err(storage)?;
        crash::point("after-write");
        check(&temporary)?;
        crash::point("before-fsync");
        file.sync_all().map_err(storage)?;
        crash::point("after-fsync");
        drop(file);
        crash::point("before-rename");
        fs::rename(&temporary, path).map_err(storage)
    })();
    if let Err(error) = written {
        drop(fs::remove_file(&temporary));
        return Err(error);
    }
    crash::point("after-rename");
    crate::state::sync_directory(parent).map_err(storage)?;
    crash::point("after-dir-fsync");
    Ok(())
}

/// Directory of verified object containers named by object identifier.
#[derive(Debug, Clone)]
pub struct BlobStore {
    directory: PathBuf,
}

impl BlobStore {
    /// Opens or creates a blob directory.
    pub fn open(directory: impl Into<PathBuf>) -> Result<Self, AccessError> {
        let directory = directory.into();
        private_dir(&directory)?;
        Ok(Self { directory })
    }

    /// Location of one blob.
    #[must_use]
    pub fn path(&self, id: &[u8]) -> PathBuf {
        self.directory.join(format!("{}.qlo", crate::key::hex(id)))
    }

    /// Stages, re-reads, verifies, and durably installs a blob.
    pub fn install(&self, id: &ObjectId, bytes: &[u8]) -> Result<PathBuf, AccessError> {
        let path = self.path(id.as_bytes());
        replace_file(&path, bytes, |staged| {
            let object = ObjectDocument::decode(&fs::read(staged).map_err(storage)?)?;
            if object.id == *id {
                Ok(())
            } else {
                Err(AccessError::Authentication)
            }
        })?;
        Ok(path)
    }

    /// Reads and verifies the header of an indexed blob.
    pub fn header(&self, id: &[u8]) -> Result<(ObjectHeader, PathBuf), AccessError> {
        use crate::content::{CONTAINER_PREAMBLE, header_length};
        use std::io::Read as _;
        let path = self.path(id);
        let mut file = File::open(&path).map_err(storage)?;
        let mut bytes = vec![0_u8; CONTAINER_PREAMBLE];
        file.read_exact(&mut bytes).map_err(storage)?;
        let length = header_length(&bytes)?;
        bytes.resize(length, 0);
        file.read_exact(bytes.get_mut(CONTAINER_PREAMBLE..).unwrap_or_default())
            .map_err(storage)?;
        let header = ObjectHeader::parse(&bytes)?;
        if header.id().as_bytes() != id
            || file.metadata().map_err(storage)?.len() != header.layout().total_len()
        {
            return Err(storage("stored blob does not match its index"));
        }
        Ok((header, path))
    }

    /// Deletes staging files and every blob that is not retained.
    pub fn sweep(&self, retained: &BTreeSet<Vec<u8>>) -> Result<usize, AccessError> {
        let keep: BTreeSet<PathBuf> = retained.iter().map(|id| self.path(id)).collect();
        let mut removed = 0_usize;
        for entry in fs::read_dir(&self.directory).map_err(storage)? {
            let path = entry.map_err(storage)?.path();
            let managed = path
                .extension()
                .is_some_and(|extension| extension == "qlo" || extension == "tmp");
            if managed && !keep.contains(&path) {
                crash::point("before-unlink");
                fs::remove_file(&path).map_err(storage)?;
                crash::point("after-unlink");
                removed = removed.saturating_add(1);
            }
        }
        if removed > 0 {
            crate::state::sync_directory(&self.directory).map_err(storage)?;
        }
        Ok(removed)
    }
}

/// redb-backed [`AccessStore`].
pub struct RedbStore {
    database: Option<Database>,
    blobs: BlobStore,
}

impl core::fmt::Debug for RedbStore {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("RedbStore")
            .field("blobs", &self.blobs)
            .finish_non_exhaustive()
    }
}

impl RedbStore {
    /// Opens or creates the store under `directory`.
    pub fn open(directory: &Path) -> Result<Self, AccessError> {
        private_dir(directory)?;
        let path = directory.join("access.redb");
        if !path.exists() {
            drop(create_private(&path)?);
        }
        let database = Database::create(&path).map_err(storage)?;
        let transaction = database.begin_write().map_err(storage)?;
        drop(transaction.open_table(RECORDS).map_err(storage)?);
        transaction.commit().map_err(storage)?;
        crate::state::sync_directory(directory).map_err(storage)?;
        Ok(Self {
            database: Some(database),
            blobs: BlobStore::open(directory.join("blobs"))?,
        })
    }

    fn database(&self) -> Result<&Database, AccessError> {
        self.database
            .as_ref()
            .ok_or_else(|| storage("access store is closed"))
    }
}

pub(crate) fn encode_key(key: &RecordKey) -> String {
    format!("{}/{}", key.0.name(), key.1)
}

/// Parses an encoded record address.
pub fn decode_key(encoded: &str) -> Result<RecordKey, AccessError> {
    let (name, key) = encoded
        .split_once('/')
        .ok_or_else(|| storage("malformed record key"))?;
    let table = Table::ALL
        .into_iter()
        .find(|table| table.name() == name)
        .ok_or_else(|| storage("unknown record table"))?;
    Ok((table, key.to_owned()))
}

impl AccessStore for RedbStore {
    fn load(&self) -> Result<Records, AccessError> {
        let transaction = self.database()?.begin_read().map_err(storage)?;
        let table = transaction.open_table(RECORDS).map_err(storage)?;
        let mut records = Records::new();
        for entry in table.iter().map_err(storage)? {
            let (key, value) = entry.map_err(storage)?;
            records.insert(decode_key(key.value())?, value.value().to_vec());
        }
        Ok(records)
    }

    fn commit(&mut self, batch: &Batch) -> Result<(), AccessError> {
        crash::point("before-transaction");
        let transaction = self.database()?.begin_write().map_err(storage)?;
        let mut table = transaction.open_table(RECORDS).map_err(storage)?;
        for (key, value) in batch {
            let key = encode_key(key);
            match value {
                Some(value) => drop(
                    table
                        .insert(key.as_str(), value.as_slice())
                        .map_err(storage)?,
                ),
                None => drop(table.remove(key.as_str()).map_err(storage)?),
            }
        }
        drop(table);
        crash::point("before-commit");
        transaction.commit().map_err(storage)?;
        crash::point("after-commit");
        Ok(())
    }

    fn close(&mut self) {
        self.database = None;
    }

    fn blobs(&self) -> BlobStore {
        self.blobs.clone()
    }
}
