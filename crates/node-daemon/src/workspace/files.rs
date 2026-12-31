// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! File lifecycle over saved attachments: shared content-addressed bytes,
//! per-user file records, and message references.

#![allow(
    clippy::pedantic,
    clippy::nursery,
    clippy::redundant_pub_crate,
    clippy::as_conversions,
    clippy::let_underscore_must_use,
    unused_qualifications,
    reason = "internal file lifecycle plumbing"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{
    AttachmentRecord, DaemonError, MAX_ATTACHMENT_BYTES, MAX_ATTACHMENTS, WorkspaceExtrasStore,
    hex_bytes, read_attachment_blob, remove_attachment_blob, validate_optional_id, validate_target,
};

/// Total distinct bytes held for saved files.
pub(crate) const MAX_FILE_STORE_BYTES: u64 = 1024 * 1024 * 1024;
/// Message references to one file.
pub(crate) const MAX_FILE_REFS: usize = 64;
const BLOB_DIR: &str = "attachment-blobs";

/// Lifecycle data kept beside one attachment record.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct FileMeta {
    /// Content address of the shared bytes.
    #[serde(default)]
    pub(crate) blob: String,
    /// References beyond `AttachmentRecord::message_id`.
    #[serde(default)]
    pub(crate) refs: Vec<String>,
    #[serde(default)]
    pub(crate) purpose: String,
    /// Authenticated peer endpoint.
    #[serde(default)]
    pub(crate) peer: String,
    /// Transfer that created this record.
    #[serde(default)]
    pub(crate) transfer: String,
}

pub(crate) type FileTable = BTreeMap<String, FileMeta>;

/// Description of a new file record.
pub(crate) struct NewFile<'a> {
    pub(crate) conversation: &'a str,
    pub(crate) received: bool,
    pub(crate) name: &'a str,
    pub(crate) mime: &'a str,
    pub(crate) purpose: &'a str,
    pub(crate) peer: &'a str,
    pub(crate) transfer: &'a str,
    pub(crate) share_link: &'a str,
    pub(crate) message_id: &'a str,
    pub(crate) now: u64,
}

fn refuse(message: &str) -> DaemonError {
    DaemonError::Operation(message.to_owned())
}

fn io(error: std::io::Error) -> DaemonError {
    DaemonError::Io(format!("file storage failed: {error}"))
}

fn valid_blob(blob: &str) -> bool {
    blob.len() == 96 && blob.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn address(bytes: &[u8]) -> Result<String, DaemonError> {
    net_crypto::hash::sha384(bytes)
        .map(|digest| hex_bytes(&digest))
        .map_err(|_| refuse("file digest failed"))
}

fn write_synced(path: &Path, bytes: &[u8]) -> Result<(), DaemonError> {
    let parent = path.parent().ok_or_else(|| refuse("invalid file path"))?;
    fs::create_dir_all(parent).map_err(io)?;
    let temp = path.with_extension("tmp");
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let written = options.open(&temp).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()
    });
    if let Err(error) = written.and_then(|()| fs::rename(&temp, path)) {
        drop(fs::remove_file(&temp));
        return Err(io(error));
    }
    #[cfg(unix)]
    if let Ok(dir) = fs::File::open(parent) {
        drop(dir.sync_all());
    }
    Ok(())
}

/// Durable write for the per-record legacy layout.
pub(super) fn write_legacy(path: &Path, bytes: &[u8]) -> Result<(), DaemonError> {
    if bytes.len() > MAX_ATTACHMENT_BYTES {
        return Err(refuse("attachment exceeds size limit"));
    }
    write_synced(path, bytes)
}

/// Validates a file name for storage.
pub(super) fn file_name(name: &str) -> Result<String, DaemonError> {
    let collapsed = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if !net_resource::valid_file_name(&collapsed) {
        return Err(refuse("attachment name is invalid"));
    }
    Ok(collapsed)
}

impl WorkspaceExtrasStore {
    pub(crate) fn file(&self, id: &str) -> Option<&AttachmentRecord> {
        self.attachments.iter().find(|entry| entry.id == id)
    }

    fn file_mut(&mut self, id: &str) -> Option<&mut AttachmentRecord> {
        self.attachments.iter_mut().find(|entry| entry.id == id)
    }

    pub(crate) fn file_meta(&self, id: &str) -> FileMeta {
        self.files.get(id).cloned().unwrap_or_default()
    }

    /// Every message that references a file.
    pub(crate) fn file_refs(&self, id: &str) -> Vec<String> {
        let Some(entry) = self.file(id) else {
            return Vec::new();
        };
        let mut refs = Vec::new();
        if !entry.message_id.is_empty() {
            refs.push(entry.message_id.clone());
        }
        if let Some(meta) = self.files.get(id) {
            for extra in &meta.refs {
                if !refs.contains(extra) {
                    refs.push(extra.clone());
                }
            }
        }
        refs
    }

    fn set_refs(&mut self, id: &str, mut refs: Vec<String>) {
        let first = if refs.is_empty() {
            String::new()
        } else {
            refs.remove(0)
        };
        if let Some(entry) = self.file_mut(id) {
            entry.message_id = first;
        }
        if refs.is_empty() {
            if let Some(meta) = self.files.get_mut(id) {
                meta.refs.clear();
            }
        } else {
            self.files.entry(id.to_owned()).or_default().refs = refs;
        }
    }

    /// Adds a message reference to a file.
    pub(crate) fn link_file(&mut self, id: &str, message_id: &str) -> Result<(), DaemonError> {
        let message_id = validate_optional_id(message_id, 256)?;
        if self.file(id).is_none() {
            return Err(refuse("attachment not found"));
        }
        let mut refs = self.file_refs(id);
        if message_id.is_empty() || refs.contains(&message_id) {
            return Ok(());
        }
        if refs.len() >= MAX_FILE_REFS {
            return Err(refuse("this file is attached to too many messages"));
        }
        refs.push(message_id);
        self.set_refs(id, refs);
        Ok(())
    }

    /// Records that a file was sent.
    pub(crate) fn file_sent(
        &mut self,
        id: &str,
        peer: &str,
        message_id: &str,
        share_link: &str,
    ) -> Result<(), DaemonError> {
        self.link_file(id, message_id)?;
        if let Some(entry) = self.file_mut(id) {
            if entry.state == "queued" {
                entry.state = "sent".to_owned();
                entry.conversation = peer.to_owned();
            }
            if entry.share_link.is_empty() {
                entry.share_link = share_link.to_owned();
            }
        }
        let meta = self.files.entry(id.to_owned()).or_default();
        if meta.peer.is_empty() {
            meta.peer = peer.to_owned();
        }
        Ok(())
    }

    pub(crate) fn file_for_transfer(&self, transfer: &str) -> Option<String> {
        self.files
            .iter()
            .find(|(id, meta)| meta.transfer == transfer && self.has_attachment(id))
            .map(|(id, _)| id.clone())
    }

    fn stored_bytes(&self) -> u64 {
        let mut seen = BTreeSet::new();
        self.attachments
            .iter()
            .filter(|entry| entry.state != "deleted")
            .filter(|entry| match self.files.get(&entry.id) {
                Some(meta) if !meta.blob.is_empty() => seen.insert(meta.blob.as_str()),
                _ => true,
            })
            .map(|entry| entry.size)
            .sum()
    }

    /// Whether another file of `size` bytes fits.
    pub(crate) fn has_room(&self, size: u64) -> bool {
        let live = self
            .attachments
            .iter()
            .filter(|entry| entry.state != "deleted")
            .count();
        live < MAX_ATTACHMENTS && self.stored_bytes() + size <= MAX_FILE_STORE_BYTES
    }

    /// Frees a slot by dropping the oldest placeholder.
    pub(super) fn make_room(&mut self) {
        if self.attachments.len() >= MAX_ATTACHMENTS
            && let Some(index) = self.attachments.iter().position(|e| e.state == "deleted")
        {
            let gone = self.attachments.remove(index);
            self.files.remove(&gone.id);
        }
    }

    /// Stores bytes once and creates a record for them.
    pub(crate) fn store_file(
        &mut self,
        dir: &Path,
        new: &NewFile<'_>,
        bytes: &[u8],
    ) -> Result<String, DaemonError> {
        if bytes.is_empty() {
            return Err(refuse("empty files cannot be stored"));
        }
        if bytes.len() > MAX_ATTACHMENT_BYTES {
            return Err(refuse("attachment exceeds size limit"));
        }
        let conversation = validate_target(new.conversation, "attachment conversation", 256)?;
        let name = file_name(new.name)?;
        let mime = validate_target(new.mime, "attachment MIME type", 128)?;
        let message_id = validate_optional_id(new.message_id, 256)?;
        let share_link = validate_optional_id(new.share_link, 2048)?;
        let blob = address(bytes)?;
        let shared = self.blob_users(&blob) > 0;
        let size = bytes.len() as u64;
        if !self.has_room(if shared { 0 } else { size }) {
            return Err(refuse("file storage is full"));
        }
        let path = dir.join(BLOB_DIR).join(&blob);
        let present = shared
            && fs::read(&path)
                .ok()
                .is_some_and(|stored| stored.as_slice() == bytes);
        if !present {
            write_synced(&path, bytes)?;
        }
        self.make_room();
        let id = format!("attachment-{}", self.next_identifier());
        self.attachments.push(AttachmentRecord {
            id: id.clone(),
            conversation,
            direction: if new.received { "received" } else { "outbound" }.to_owned(),
            name,
            mime,
            size,
            message_id,
            share_link,
            state: if new.received { "received" } else { "queued" }.to_owned(),
            created_at_ms: new.now,
        });
        self.files.insert(
            id.clone(),
            FileMeta {
                blob,
                refs: Vec::new(),
                purpose: new.purpose.to_owned(),
                peer: new.peer.to_owned(),
                transfer: new.transfer.to_owned(),
            },
        );
        Ok(id)
    }

    /// Bytes of a saved file received or sent as `resource`.
    pub(crate) fn read_resource(&self, dir: &Path, resource: &str) -> Option<Vec<u8>> {
        let link = format!("p2p://file/{resource}");
        self.attachments
            .iter()
            .rev()
            .filter(|entry| entry.state != "deleted" && entry.share_link == link)
            .filter(|entry| {
                self.files
                    .get(&entry.id)
                    .is_some_and(|m| !m.peer.is_empty())
            })
            .find_map(|entry| {
                let bytes = self.read_file(dir, &entry.id).ok()?;
                let id = net_resource::ResourceId::from_content(&bytes).ok()?;
                (id.to_string() == resource).then_some(bytes)
            })
    }

    /// Number of live records using shared bytes.
    pub(crate) fn blob_users(&self, blob: &str) -> usize {
        self.attachments
            .iter()
            .filter(|entry| {
                entry.state != "deleted"
                    && self.files.get(&entry.id).is_some_and(|m| m.blob == blob)
            })
            .count()
    }

    /// Reads a file's bytes, verifying content-addressed ones.
    pub(crate) fn read_file(&self, dir: &Path, id: &str) -> Result<Vec<u8>, DaemonError> {
        let entry = self
            .file(id)
            .filter(|entry| entry.state != "deleted")
            .ok_or_else(|| refuse("attachment not found"))?;
        let blob = self.file_meta(id).blob;
        if blob.is_empty() {
            return read_attachment_blob(dir, id);
        }
        if !valid_blob(&blob) {
            return Err(refuse("stored file is corrupt"));
        }
        let path = dir.join(BLOB_DIR).join(&blob);
        if fs::metadata(&path).map_err(io)?.len() != entry.size {
            return Err(refuse("stored file is corrupt"));
        }
        let bytes = fs::read(path).map_err(io)?;
        if address(&bytes)? != blob {
            return Err(refuse("stored file is corrupt"));
        }
        Ok(bytes)
    }

    /// Deletes bytes no live record uses. Call after the record is gone or
    /// marked deleted.
    pub(crate) fn collect_file(&mut self, dir: &Path, id: &str) -> Result<(), DaemonError> {
        let blob = self
            .files
            .get_mut(id)
            .map(|meta| core::mem::take(&mut meta.blob))
            .unwrap_or_default();
        if !self.has_attachment(id) {
            self.files.remove(id);
        }
        if blob.is_empty() {
            return remove_attachment_blob(dir, id);
        }
        if valid_blob(&blob) && self.blob_users(&blob) == 0 {
            match fs::remove_file(dir.join(BLOB_DIR).join(&blob)) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(io(error)),
            }
        }
        Ok(())
    }

    /// Removes a file. Referenced files stay as placeholders; returns the
    /// references that became placeholders.
    pub(crate) fn remove_file(&mut self, dir: &Path, id: &str) -> Result<Vec<String>, DaemonError> {
        let refs = self.file_refs(id);
        if refs.is_empty() {
            self.attachments.retain(|entry| entry.id != id);
        } else {
            self.delete_attachment(id);
        }
        self.collect_file(dir, id)?;
        Ok(refs)
    }

    /// Drops references from deleted messages. Returns removed and kept ids.
    pub(crate) fn release_files(
        &mut self,
        dir: &Path,
        messages: &[String],
        remove: bool,
    ) -> Result<(Vec<String>, Vec<String>), DaemonError> {
        let (mut removed, mut kept) = (Vec::new(), Vec::new());
        let ids: Vec<String> = self.attachments.iter().map(|e| e.id.clone()).collect();
        for id in ids {
            let refs = self.file_refs(&id);
            let left: Vec<String> = refs
                .iter()
                .filter(|r| !messages.contains(r))
                .cloned()
                .collect();
            if left.len() == refs.len() {
                continue;
            }
            let deleted = self.file(&id).is_some_and(|e| e.state == "deleted");
            self.set_refs(&id, left.clone());
            if left.is_empty() && (deleted || remove) {
                self.remove_file(dir, &id)?;
                if !deleted {
                    removed.push(id);
                }
            } else if !deleted {
                kept.push(id);
            }
        }
        Ok((removed, kept))
    }

    /// Legacy message deletion across every reference.
    pub(super) fn release_legacy(&mut self, messages: &[String], remove: bool) -> Vec<String> {
        let mut removed = Vec::new();
        let ids: Vec<String> = self.attachments.iter().map(|e| e.id.clone()).collect();
        for id in ids {
            let refs = self.file_refs(&id);
            let left: Vec<String> = refs
                .iter()
                .filter(|r| !messages.contains(r))
                .cloned()
                .collect();
            if left.len() == refs.len() {
                continue;
            }
            if remove && left.is_empty() {
                if self.delete_attachment(&id) {
                    removed.push(id);
                }
            } else {
                self.set_refs(&id, left);
            }
        }
        removed
    }

    /// Deletes shared bytes left behind by an interrupted write.
    pub(crate) fn sweep_files(&mut self, dir: &Path) {
        let known: BTreeSet<String> = self.attachments.iter().map(|e| e.id.clone()).collect();
        self.files.retain(|id, _| known.contains(id));
        let Ok(listing) = fs::read_dir(dir.join(BLOB_DIR)) else {
            return;
        };
        for item in listing.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            if self.blob_users(&name) == 0 {
                drop(fs::remove_file(item.path()));
            }
        }
    }
}
