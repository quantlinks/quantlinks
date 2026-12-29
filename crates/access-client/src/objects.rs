// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Verified streaming upload, ranged reads, and resumable downloads.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::Path;
use std::time::Duration;

use net_access::channel::unix_now;
use net_access::content::{CONTAINER_PREAMBLE, DELIVERY_MAGIC, OBJECT_CHUNK_BYTES, header_length};
use net_access::protocol::CAP_STREAMING_UPLOAD;
use net_access::{
    AccessError, ChunkLayout, DeliveryHeader, EncryptionKeyPair, ObjectDocument, ObjectHeader,
    ObjectId, ObjectMetadata, ObjectOpener, ObjectSummary, OpenedObject, PublicKey, Recipient,
    Request, Response,
};

use crate::{AccessClient, unexpected};

/// Bytes fetched per ranged read when the caller wants the whole object.
const READ_AHEAD_CHUNKS: u64 = 16;
const RESUME_ATTEMPTS: u32 = 4;
const CACHED_CHUNKS: usize = 32;

/// Progress of an upload or download in encoded bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DownloadProgress {
    /// Bytes transferred so far.
    pub done: u64,
    /// Total bytes.
    pub total: u64,
}

type Progress<'a> = &'a mut dyn FnMut(DownloadProgress) -> bool;

fn report(progress: Progress<'_>, done: u64, total: u64) -> Result<(), AccessError> {
    if progress(DownloadProgress { done, total }) {
        Ok(())
    } else {
        Err(AccessError::Invalid(CANCELLED.into()))
    }
}

/// Message inside the [`AccessError::Invalid`] returned when a progress
/// callback cancels a transfer.
pub const CANCELLED: &str = "transfer cancelled";

#[derive(Debug)]
enum Header {
    Sealed(Box<ObjectHeader>),
    Delivered(Box<DeliveryHeader>),
}

impl Header {
    fn layout(&self) -> &ChunkLayout {
        match self {
            Self::Sealed(header) => header.layout(),
            Self::Delivered(header) => header.layout(),
        }
    }

    /// Returns a verified plaintext chunk.
    fn open(
        &self,
        opener: Option<&ObjectOpener>,
        index: u64,
        chunk: &[u8],
    ) -> Result<Vec<u8>, AccessError> {
        if let Some(opener) = opener {
            return opener.open_chunk(index, chunk);
        }
        self.layout().verify(index, chunk)?;
        Ok(chunk.to_vec())
    }
}

/// Verified random access to one object's plaintext. Each chunk is checked
/// against the signed header before any of its bytes are returned.
#[derive(Debug)]
pub struct ObjectReader {
    id: ObjectId,
    mailbox: String,
    header: Header,
    opener: Option<ObjectOpener>,
    metadata: ObjectMetadata,
    cache: BTreeMap<u64, Vec<u8>>,
}

fn boundary(layout: &ChunkLayout, index: u64) -> u64 {
    layout
        .span(index)
        .map_or_else(|_| layout.total_len(), |(offset, _)| offset)
}

fn chunk_at<'a>(layout: &ChunkLayout, bytes: &'a [u8], index: u64, base: u64) -> Option<&'a [u8]> {
    let (offset, length) = layout.span(index).ok()?;
    let from = usize::try_from(offset.checked_sub(base)?).ok()?;
    bytes.get(from..from + usize::try_from(length).ok()?)
}

fn client_check(client: &mut AccessClient) -> Result<(), AccessError> {
    // A fully downloaded partial file fetches nothing, so ask the service.
    client.revocation_epoch().map(drop)
}

fn too_large() -> AccessError {
    AccessError::Invalid("object range is outside the content".into())
}

impl AccessClient {
    /// Reports progress of an object this client queued for another node.
    pub fn delivery_status(
        &mut self,
        destination: &str,
        object_id: &ObjectId,
    ) -> Result<net_access::delivery::DeliveryStatus, AccessError> {
        match self.call(Request::DeliveryStatus {
            destination: destination.to_owned(),
            object_id: object_id.clone(),
        })? {
            Response::DeliveryStatus { status } => Ok(status),
            _ => Err(unexpected()),
        }
    }

    /// Lists unexpired objects in a mailbox.
    pub fn list_objects(&mut self, mailbox: &str) -> Result<Vec<ObjectSummary>, AccessError> {
        match self.call(Request::ListObjects {
            mailbox: mailbox.to_owned(),
        })? {
            Response::Objects { objects } => Ok(objects),
            _ => Err(unexpected()),
        }
    }

    /// Streams an encoded object to the node. `destination` queues mesh
    /// delivery; `None` stores the object on this node. Interrupted uploads
    /// resume automatically. Returning `false` from `progress` cancels and
    /// keeps the partial upload on the node for a later call.
    pub fn upload(
        &mut self,
        object: &ObjectDocument,
        destination: Option<&str>,
        mut progress: impl FnMut(DownloadProgress) -> bool,
    ) -> Result<ObjectSummary, AccessError> {
        if !self
            .capabilities()
            .iter()
            .any(|name| name == CAP_STREAMING_UPLOAD)
        {
            let destination =
                destination.ok_or_else(|| AccessError::from(net_access::ErrorCode::Unsupported))?;
            return match self.call(Request::SendObject {
                destination: destination.to_owned(),
                object: Box::new(object.clone()),
            })? {
                Response::ObjectStored { summary } => Ok(summary),
                _ => Err(unexpected()),
            };
        }
        let bytes = object.encode()?;
        let total = u64::try_from(bytes.len()).map_err(|_| too_large())?;
        let mut attempt = 0;
        loop {
            let outcome = self
                .ticket(Request::RequestWrite {
                    object_id: object.id.clone(),
                    mailbox: object.body.recipient.mailbox.clone(),
                    length: total,
                    destination: destination.map(str::to_owned),
                })
                .and_then(|(ticket, channel)| {
                    if ticket.object_id != object.id {
                        return Err(AccessError::Authentication);
                    }
                    net_access::channel::write_transfer(
                        channel,
                        &ticket,
                        &self.link().application,
                        &bytes,
                        |done| report(&mut progress, done, total),
                    )
                });
            let outcome = outcome.map_err(|error| self.explain(error));
            match outcome {
                // A conflict means the node is still releasing an interrupted
                // earlier attempt at this same upload.
                Err(AccessError::Transport(_) | AccessError::Conflict)
                    if attempt < RESUME_ATTEMPTS =>
                {
                    attempt += 1;
                    std::thread::sleep(Duration::from_millis(100 * u64::from(attempt)));
                }
                other => return other,
            }
        }
    }

    fn fetch_header(
        &mut self,
        id: &ObjectId,
        mailbox: &str,
    ) -> Result<(Header, Vec<u8>), AccessError> {
        let mut bytes = self.fetch(id, mailbox, 0, CONTAINER_PREAMBLE as u64, |_| Ok(()))?;
        let length = header_length(&bytes)? as u64;
        let rest = self.fetch(
            id,
            mailbox,
            CONTAINER_PREAMBLE as u64,
            length - CONTAINER_PREAMBLE as u64,
            |_| Ok(()),
        )?;
        bytes.extend_from_slice(&rest);
        let header = self.check_header(id, mailbox, &bytes)?;
        Ok((header, bytes))
    }

    fn check_header(
        &self,
        id: &ObjectId,
        mailbox: &str,
        bytes: &[u8],
    ) -> Result<Header, AccessError> {
        let header = if bytes.starts_with(&DELIVERY_MAGIC) {
            Header::Delivered(Box::new(DeliveryHeader::verify(bytes, self.server_key())?))
        } else {
            Header::Sealed(Box::new(ObjectHeader::verify(bytes, unix_now())?))
        };
        let matches = match &header {
            Header::Sealed(header) => {
                header.id() == id && header.body().recipient.mailbox == mailbox
            }
            Header::Delivered(header) => {
                header.object_id() == id && header.recipient().mailbox == mailbox
            }
        };
        if matches {
            Ok(header)
        } else {
            Err(AccessError::Authentication)
        }
    }

    /// Opens an object for verified ranged reads. Personal objects need an
    /// enrolled `device`; service deliveries are checked against the pinned
    /// service key.
    pub fn open_object(
        &mut self,
        id: &ObjectId,
        mailbox: &str,
        device: Option<&EncryptionKeyPair>,
    ) -> Result<ObjectReader, AccessError> {
        let (header, _) = self.fetch_header(id, mailbox)?;
        let (opener, metadata) = match &header {
            Header::Sealed(header) => {
                let opener = header.opener(device.ok_or(AccessError::Authentication)?)?;
                let metadata = opener.metadata().clone();
                (Some(opener), metadata)
            }
            Header::Delivered(header) => (None, header.metadata().clone()),
        };
        Ok(ObjectReader {
            id: id.clone(),
            mailbox: mailbox.to_owned(),
            header,
            opener,
            metadata,
            cache: BTreeMap::new(),
        })
    }

    /// Downloads and opens a whole object.
    pub fn download(
        &mut self,
        id: &ObjectId,
        mailbox: &str,
        device: Option<&EncryptionKeyPair>,
    ) -> Result<OpenedObject, AccessError> {
        let mut reader = self.open_object(id, mailbox, device)?;
        let length = reader.metadata().length;
        let plaintext = reader.read(self, 0, length)?;
        Ok(OpenedObject {
            sender: reader.sender().clone(),
            metadata: reader.metadata().clone(),
            plaintext,
        })
    }

    /// Downloads the encoded container into `partial`, continuing from any
    /// verified chunks a previous call left there. Returns the complete
    /// verified container, ready for [`crate::verify_and_save_object_with_service`].
    pub fn download_resumable(
        &mut self,
        id: &ObjectId,
        mailbox: &str,
        partial: &Path,
        mut progress: impl FnMut(DownloadProgress) -> bool,
    ) -> Result<Vec<u8>, AccessError> {
        self.revocations().refresh()?;
        let mut stored = match fs::read(partial) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error.into()),
        };
        let resumed = header_length(&stored)
            .ok()
            .and_then(|length| stored.get(..length))
            .and_then(|bytes| self.check_header(id, mailbox, bytes).ok());
        let header = if let Some(header) = resumed {
            header
        } else {
            let (header, bytes) = self.fetch_header(id, mailbox)?;
            stored = bytes;
            header
        };
        self.continue_download(id, mailbox, partial, &header, &mut stored, &mut progress)?;
        Ok(stored)
    }

    fn continue_download(
        &mut self,
        id: &ObjectId,
        mailbox: &str,
        partial: &Path,
        header: &Header,
        stored: &mut Vec<u8>,
        progress: Progress<'_>,
    ) -> Result<(), AccessError> {
        let layout = header.layout();
        let total = layout.total_len();
        let mut next = 0;
        while chunk_at(layout, stored, next, 0)
            .is_some_and(|chunk| layout.verify(next, chunk).is_ok())
        {
            next += 1;
        }
        stored.truncate(boundary(layout, next) as usize);
        let mut options = OpenOptions::new();
        options.create(true).write(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let mut file = options.open(partial)?;
        file.write_all(stored)?;
        report(progress, boundary(layout, next), total)?;
        if next >= layout.count() {
            client_check(self)?;
        }
        let mut attempt = 0;
        while next < layout.count() {
            let start = boundary(layout, next);
            let outcome = self.fetch(id, mailbox, start, total - start, |segment| {
                stored.extend_from_slice(segment);
                while let Some(chunk) = chunk_at(layout, stored, next, 0) {
                    layout.verify(next, chunk)?;
                    file.write_all(chunk)?;
                    next += 1;
                    attempt = 0;
                }
                report(progress, stored.len() as u64, total)
            });
            match outcome {
                Ok(_) => {}
                Err(AccessError::Transport(_)) if attempt < RESUME_ATTEMPTS => {
                    attempt += 1;
                    stored.truncate(boundary(layout, next) as usize);
                }
                Err(error) => return Err(error),
            }
        }
        file.sync_all()?;
        Ok(())
    }
}

impl ObjectReader {
    /// Authenticated metadata.
    pub fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    /// Authenticated sender.
    pub fn sender(&self) -> &PublicKey {
        match &self.header {
            Header::Sealed(header) => &header.body().sender,
            Header::Delivered(header) => header.sender(),
        }
    }

    /// Protection boundary and mailbox.
    pub fn recipient(&self) -> &Recipient {
        match &self.header {
            Header::Sealed(header) => &header.body().recipient,
            Header::Delivered(header) => header.recipient(),
        }
    }

    /// Reads up to `length` verified plaintext bytes at `offset`, fetching
    /// only the chunks that cover them. Reads past the end are clipped.
    pub fn read(
        &mut self,
        client: &mut AccessClient,
        offset: u64,
        length: u64,
    ) -> Result<Vec<u8>, AccessError> {
        client.revocations().refresh()?;
        let layout = self.header.layout().clone();
        let end = offset.saturating_add(length).min(layout.length());
        if offset >= end {
            return Ok(Vec::new());
        }
        let chunk_bytes = OBJECT_CHUNK_BYTES as u64;
        let first = layout.index_of(offset);
        let last = layout.index_of(end - 1);
        let mut output = Vec::with_capacity((end - offset) as usize);
        let mut index = first;
        while index <= last {
            if !self.cache.contains_key(&index) {
                let mut stop = index;
                while stop < last
                    && stop - index + 1 < READ_AHEAD_CHUNKS
                    && !self.cache.contains_key(&(stop + 1))
                {
                    stop += 1;
                }
                let start = layout.span(index)?.0;
                let (tail, tail_len) = layout.span(stop)?;
                let bytes = client.fetch(
                    &self.id,
                    &self.mailbox,
                    start,
                    tail + tail_len - start,
                    |_| Ok(()),
                )?;
                let mut fetched = BTreeMap::new();
                for current in index..=stop {
                    let chunk = chunk_at(&layout, &bytes, current, start).ok_or_else(too_large)?;
                    fetched.insert(
                        current,
                        self.header.open(self.opener.as_ref(), current, chunk)?,
                    );
                }
                if self.cache.len() + fetched.len() > CACHED_CHUNKS {
                    self.cache.clear();
                }
                self.cache.append(&mut fetched);
            }
            let chunk = self.cache.get(&index).ok_or_else(too_large)?;
            let base = index * chunk_bytes;
            let from = offset.saturating_sub(base) as usize;
            let to = ((end - base) as usize).min(chunk.len());
            output.extend_from_slice(&chunk[from..to]);
            index += 1;
        }
        Ok(output)
    }
}
