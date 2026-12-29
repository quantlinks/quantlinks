// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Durable client security state shared by every session of an application.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use net_access::channel::ChannelWatch;
use net_access::epoch::{EpochGuard, EpochMark, EpochNotice};
use net_access::wire::encode_base64;
use net_access::{AccessError, Grant, GrantId, PublicKey};
use serde::{Deserialize, Serialize};

const STATE_FILE: &str = "revocation.json";
const LOCK_FILE: &str = "revocation.lock";
const MAX_STATE_BYTES: u64 = 16 * 1024 * 1024;

fn storage(error: impl core::fmt::Display) -> AccessError {
    AccessError::Storage(format!("client state: {error}"))
}

fn hold<T>(mutex: &Mutex<T>) -> Result<MutexGuard<'_, T>, AccessError> {
    mutex.lock().map_err(|_| storage("lock poisoned"))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    owner: String,
    service: String,
    mark: EpochMark,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Contents {
    version: u16,
    entries: BTreeMap<String, Entry>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    directories: bool,
}

impl Contents {
    fn empty() -> Self {
        Self {
            version: 1,
            ..Self::default()
        }
    }
}

const DIRECTORY_FILE: &str = "directories.json";

fn read_sealed<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>, AccessError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(storage(error)),
    };
    if !metadata.is_file() || metadata.len() > MAX_STATE_BYTES {
        return Err(storage("unexpected state file"));
    }
    let sealed: Sealed =
        serde_json::from_slice(&fs::read(path).map_err(storage)?).map_err(storage)?;
    if checksum(sealed.body.as_bytes())? != sealed.checksum {
        return Err(storage("checksum mismatch"));
    }
    serde_json::from_str(&sealed.body)
        .map(Some)
        .map_err(storage)
}

fn write_sealed<T: Serialize>(path: &Path, value: &T) -> Result<(), AccessError> {
    let body = serde_json::to_string(value).map_err(storage)?;
    let sealed = Sealed {
        checksum: checksum(body.as_bytes())?,
        body,
    };
    replace_file(path, &serde_json::to_vec(&sealed).map_err(storage)?)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sealed {
    body: String,
    checksum: String,
}

fn checksum(body: &[u8]) -> Result<String, AccessError> {
    Ok(encode_base64(&net_crypto::hash::sha384(body)?))
}

fn private_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options
}

/// Atomically replaces `path` with user-only contents.
pub(crate) fn replace_file(path: &Path, bytes: &[u8]) -> Result<(), AccessError> {
    let parent = path.parent().ok_or_else(|| storage("path has no parent"))?;
    let suffix = encode_base64(&net_crypto::random_array::<8>()?);
    let temporary = parent.join(format!(".state-{suffix}.tmp"));
    let mut file = private_options()
        .create_new(true)
        .open(&temporary)
        .map_err(storage)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(error) = written.and_then(|()| fs::rename(&temporary, path)) {
        drop(fs::remove_file(&temporary));
        return Err(storage(error));
    }
    net_access::state::sync_directory(parent).map_err(storage)
}

struct Hub {
    directory: PathBuf,
    guards: Mutex<Vec<Weak<GrantGuard>>>,
}

static HUBS: Mutex<Vec<Weak<Hub>>> = Mutex::new(Vec::new());

fn server_of(grant: &Grant) -> &PublicKey {
    grant.body.server.as_ref().unwrap_or(&grant.body.issuer)
}

fn entry_key(owner: &str, service: &str) -> String {
    format!("{owner}.{service}")
}

/// Held exclusive lock over one state directory.
struct Locked<'a> {
    hub: &'a Hub,
    _file: File,
}

impl Hub {
    fn lock(&self) -> Result<Locked<'_>, AccessError> {
        let file = private_options()
            .read(true)
            .create(true)
            .truncate(false)
            .open(self.directory.join(LOCK_FILE))
            .map_err(storage)?;
        file.lock().map_err(storage)?;
        Ok(Locked {
            hub: self,
            _file: file,
        })
    }

    fn read(&self) -> Result<Option<Contents>, AccessError> {
        let Some(contents) = read_sealed::<Contents>(&self.directory.join(STATE_FILE))? else {
            return Ok(None);
        };
        if contents.version != 1 {
            return Err(storage("unsupported version"));
        }
        Ok(Some(contents))
    }

    /// Tells every live session in this process about a newer mark.
    fn publish(&self, key: &str, mark: &EpochMark) {
        let Ok(guards) = self.guards.lock() else {
            return;
        };
        let guards: Vec<_> = guards.iter().filter_map(Weak::upgrade).collect();
        for guard in guards.iter().filter(|guard| guard.key == key) {
            guard.adopt(mark);
        }
    }
}

impl Locked<'_> {
    fn write(&self, contents: &Contents) -> Result<(), AccessError> {
        write_sealed(&self.hub.directory.join(STATE_FILE), contents)
    }
}

/// Directory holding an application's durable revocation state.
///
/// Pairing creates the tracker. Every later connection requires it and fails
/// closed when it is missing, truncated, or corrupt. Keep this directory for
/// as long as grants issued under it are used.
#[derive(Clone)]
pub struct AccessClientState {
    hub: Arc<Hub>,
}

impl core::fmt::Debug for AccessClientState {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_tuple("AccessClientState")
            .field(&self.hub.directory)
            .finish()
    }
}

impl AccessClientState {
    /// Opens a state directory, creating an empty one if needed. Opening
    /// never resets existing state and rejects a corrupt tracker.
    pub fn open(directory: impl AsRef<Path>) -> Result<Self, AccessError> {
        let directory = directory.as_ref();
        if !directory.exists() {
            let mut builder = fs::DirBuilder::new();
            builder.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt as _;
                builder.mode(0o700);
            }
            builder.create(directory).map_err(storage)?;
        }
        let directory = fs::canonicalize(directory).map_err(storage)?;
        let mut hubs = hold(&HUBS)?;
        hubs.retain(|hub| hub.strong_count() > 0);
        let known = hubs
            .iter()
            .filter_map(Weak::upgrade)
            .find(|hub| hub.directory == directory);
        let hub = known.unwrap_or_else(|| {
            let hub = Arc::new(Hub {
                directory,
                guards: Mutex::default(),
            });
            hubs.push(Arc::downgrade(&hub));
            hub
        });
        drop(hubs);
        hub.read()?;
        Ok(Self { hub })
    }

    /// The directory backing this state.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.hub.directory
    }

    /// Starts tracking the service named by a grant obtained outside the
    /// pairing sessions. Existing history for that service is kept.
    pub fn enroll(&self, grant: &Grant) -> Result<(), AccessError> {
        grant.verify(&grant.body.issuer, grant.body.issued_at)?;
        let owner = grant.body.issuer.identifier();
        let service = server_of(grant).identifier();
        let locked = self.hub.lock()?;
        let mut contents = self.hub.read()?.unwrap_or_else(Contents::empty);
        let key = entry_key(&owner, &service);
        if contents.entries.contains_key(&key) {
            return Ok(());
        }
        contents.entries.insert(
            key,
            Entry {
                owner,
                service,
                mark: EpochMark::default(),
            },
        );
        locked.write(&contents)
    }

    /// Greatest revocation epoch accepted for the service of `grant`.
    pub fn epoch(&self, grant: &Grant) -> Result<u64, AccessError> {
        Ok(self.tracker(grant).load()?.epoch)
    }

    /// Whether this state records `grant` as revoked.
    pub fn is_revoked(&self, grant: &Grant) -> Result<bool, AccessError> {
        Ok(self.tracker(grant).load()?.revokes(&grant.id()?))
    }

    fn tracker(&self, grant: &Grant) -> Tracker {
        Tracker::new(Arc::clone(&self.hub), grant)
    }

    /// Opens the enforcement handle for connections made with `grant`.
    pub fn tracker_for(&self, grant: &Grant) -> Result<RevocationTracker, AccessError> {
        let tracker = self.tracker(grant);
        let mark = tracker.load()?;
        if let Some(record) = &mark.record {
            record.verify(&tracker.owner, 0).map_err(storage)?;
        }
        let grant_id = grant.id()?;
        if mark.revokes(&grant_id) {
            return Err(AccessError::Revoked);
        }
        let guard = Arc::new(GrantGuard {
            key: tracker.key.clone(),
            grant_id,
            tracker,
            live: Mutex::new(Live {
                mark,
                failure: None,
                channels: Vec::new(),
            }),
        });
        let mut guards = hold(&self.hub.guards)?;
        guards.retain(|guard| guard.strong_count() > 0);
        guards.push(Arc::downgrade(&guard));
        drop(guards);
        // Catch an update published between loading and registering.
        guard.refresh()?;
        Ok(RevocationTracker(guard))
    }
}

struct Tracker {
    hub: Arc<Hub>,
    owner: PublicKey,
    service: PublicKey,
    owner_id: String,
    service_id: String,
    key: String,
}

impl Tracker {
    fn new(hub: Arc<Hub>, grant: &Grant) -> Self {
        let owner = grant.body.issuer.clone();
        let service = server_of(grant).clone();
        let (owner_id, service_id) = (owner.identifier(), service.identifier());
        Self {
            hub,
            owner,
            service,
            key: entry_key(&owner_id, &service_id),
            owner_id,
            service_id,
        }
    }

    fn contents(&self) -> Result<Contents, AccessError> {
        self.hub
            .read()?
            .ok_or_else(|| storage("revocation tracker is missing"))
    }

    fn entry<'a>(&self, contents: &'a mut Contents) -> Result<&'a mut Entry, AccessError> {
        let entry = contents
            .entries
            .get_mut(&self.key)
            .ok_or_else(|| storage("revocation tracker is missing"))?;
        if entry.owner != self.owner_id || entry.service != self.service_id {
            return Err(AccessError::Authentication);
        }
        Ok(entry)
    }

    fn load(&self) -> Result<EpochMark, AccessError> {
        // Files are replaced atomically, so a read needs no lock.
        let mut contents = self.contents()?;
        Ok(self.entry(&mut contents)?.mark.clone())
    }

    /// Locks, re-reads, and durably applies one change.
    fn update(
        &self,
        seen: u64,
        change: impl FnOnce(&mut EpochMark) -> Result<bool, AccessError>,
    ) -> Result<EpochMark, AccessError> {
        let locked = self.hub.lock()?;
        let mut contents = self.contents()?;
        let entry = self.entry(&mut contents)?;
        if entry.mark.epoch < seen {
            return Err(AccessError::Rollback);
        }
        if change(&mut entry.mark)? {
            locked.write(&contents)?;
        }
        Ok(self.entry(&mut contents)?.mark.clone())
    }
}

struct Live {
    mark: EpochMark,
    failure: Option<AccessError>,
    channels: Vec<ChannelWatch>,
}

impl Live {
    fn fail(&mut self, error: AccessError) {
        if self.failure.is_none() {
            self.failure = Some(error);
        }
        for channel in self.channels.drain(..) {
            channel.close();
        }
    }
}

struct GrantGuard {
    key: String,
    grant_id: GrantId,
    tracker: Tracker,
    live: Mutex<Live>,
}

/// Enforces durable revocation state for one grant across live channels.
#[derive(Clone)]
pub struct RevocationTracker(Arc<GrantGuard>);

impl core::fmt::Debug for RevocationTracker {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_tuple("RevocationTracker")
            .field(&self.0.grant_id)
            .finish()
    }
}

impl RevocationTracker {
    /// Greatest accepted epoch.
    #[must_use]
    pub fn greatest_epoch(&self) -> u64 {
        self.0.live.lock().map_or(0, |live| live.mark.epoch)
    }

    /// Re-reads durable state, cancelling live channels if it revokes this
    /// grant or can no longer be trusted.
    pub fn refresh(&self) -> Result<(), AccessError> {
        self.0.refresh()
    }

    /// Hook for low-level [`net_access::ControlSession`] and channel users.
    #[must_use]
    pub fn guard(&self) -> net_access::epoch::Guard {
        let guard: Arc<dyn EpochGuard> = Arc::<GrantGuard>::clone(&self.0);
        net_access::epoch::Guard(guard)
    }
}

impl GrantGuard {
    fn adopt(&self, mark: &EpochMark) {
        let Ok(mut live) = self.live.lock() else {
            return;
        };
        if mark.epoch >= live.mark.epoch {
            live.mark = mark.clone();
        }
        if mark.revokes(&self.grant_id) {
            live.fail(AccessError::Revoked);
        }
    }

    fn seen(&self) -> u64 {
        self.live.lock().map_or(0, |live| live.mark.epoch)
    }

    fn settle(&self, result: Result<EpochMark, AccessError>) -> Result<(), AccessError> {
        match result {
            Ok(mark) => {
                self.adopt(&mark);
                self.tracker.hub.publish(&self.key, &mark);
                self.check()
            }
            Err(error) => Err(self.abort(error)),
        }
    }

    fn abort(&self, error: AccessError) -> AccessError {
        if let Ok(mut live) = self.live.lock() {
            live.fail(error.clone());
        }
        error
    }

    fn refresh(&self) -> Result<(), AccessError> {
        self.check()?;
        let seen = self.seen();
        let result = self.tracker.load().and_then(|mark| {
            if mark.epoch < seen {
                Err(AccessError::Rollback)
            } else {
                Ok(mark)
            }
        });
        match result {
            Ok(mark) => {
                self.adopt(&mark);
                self.check()
            }
            Err(error) => Err(self.abort(error)),
        }
    }
}

impl EpochGuard for GrantGuard {
    fn floor(&self) -> u64 {
        // Another process may have advanced the file since the last look.
        drop(self.refresh());
        self.seen()
    }

    fn observe(&self, notice: &EpochNotice, binding: &[u8], floor: u64) -> Result<(), AccessError> {
        let body = notice
            .verify(
                &self.tracker.owner,
                &self.tracker.service,
                &self.grant_id,
                binding,
            )
            .map_err(|error| self.abort(error))?;
        let revoked = body.revoked.then_some(&self.grant_id);
        let result = self.tracker.update(floor.max(self.seen()), |mark| {
            if mark.revokes(&self.grant_id) && !body.revoked && body.epoch >= mark.epoch {
                return Err(AccessError::Rollback);
            }
            mark.advance(body.epoch, notice.record().as_ref(), revoked, floor)
        });
        let settled = self.settle(result);
        if body.revoked {
            return Err(self.abort(AccessError::Revoked));
        }
        settled
    }

    fn attach(&self, channel: ChannelWatch) -> Result<(), AccessError> {
        let mut live = hold(&self.live)?;
        if let Some(error) = &live.failure {
            return Err(error.clone());
        }
        live.channels.retain(ChannelWatch::is_alive);
        live.channels.push(channel);
        Ok(())
    }

    fn check(&self) -> Result<(), AccessError> {
        hold(&self.live)?.failure.clone().map_or(Ok(()), Err)
    }
}

impl RevocationTracker {
    pub(crate) fn state(&self) -> AccessClientState {
        AccessClientState {
            hub: Arc::clone(&self.0.tracker.hub),
        }
    }

    pub(crate) fn scope(&self) -> &str {
        &self.0.key
    }
}

impl AccessClientState {
    /// Locks, re-reads, and durably updates remembered directories. Once
    /// written they cannot silently disappear.
    pub(crate) fn update_directories<T>(
        &self,
        change: impl FnOnce(&mut crate::DirectoryMemory) -> Result<(T, bool), AccessError>,
    ) -> Result<T, AccessError> {
        let locked = self.hub.lock()?;
        let mut contents = self.hub.read()?.unwrap_or_else(Contents::empty);
        let path = self.hub.directory.join(DIRECTORY_FILE);
        let mut memory = match read_sealed(&path)? {
            Some(memory) => memory,
            None if contents.directories => return Err(storage("directory memory is missing")),
            None => crate::DirectoryMemory::default(),
        };
        let (value, changed) = change(&mut memory)?;
        if changed {
            write_sealed(&path, &memory)?;
            if !contents.directories {
                contents.directories = true;
                locked.write(&contents)?;
            }
        }
        Ok(value)
    }
}
