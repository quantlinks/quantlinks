// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Versioned whole-document replication for shared folders.
//!
//! Each document revision carries a version vector and an
//! [`AttachmentHandle`] for its content. Concurrent revisions are detected
//! here and settled by one arbiter according to a [`ConflictPolicy`].

#![allow(
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    clippy::must_use_candidate,
    clippy::arithmetic_side_effects,
    clippy::shadow_unrelated,
    clippy::shadow_reuse,
    clippy::shadow_same,
    clippy::missing_const_for_fn,
    clippy::too_long_first_doc_paragraph,
    reason = "folder replication helpers document their public contract on the enclosing items"
)]

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use net_crypto::hash::sha384;
use serde::{Deserialize, Serialize};

use crate::error::SyncError;
use crate::projection::AttachmentHandle;
use crate::wire::{put_str, put_u8, put_u64};

/// Largest accepted document.
pub const MAX_DOCUMENT_BYTES: u64 = 1024 * 1024;
/// Most live documents in one folder.
pub const MAX_DOCUMENTS: usize = 512;
/// Most tracked paths in one folder, including deletion markers.
pub const MAX_ENTRIES: usize = 1024;
/// Most content bytes held by one folder.
pub const MAX_FOLDER_BYTES: u64 = 64 * 1024 * 1024;
/// Longest document path in bytes.
pub const MAX_PATH_BYTES: usize = 240;
/// Most components in a document path.
pub const MAX_PATH_DEPTH: usize = 8;
/// Most authors tracked in one version vector.
pub const MAX_CLOCK_ENTRIES: usize = 32;
/// Highest accepted version counter.
pub const MAX_COUNTER: u64 = 1 << 48;

const MAX_COMPONENT_BYTES: usize = 100;

/// How concurrent edits of one document are settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ConflictPolicy {
    /// Hold both versions until a person chooses.
    #[default]
    #[serde(rename = "prompt")]
    Prompt,
    /// Keep the version the arbiter already holds.
    #[serde(rename = "prefer-local")]
    PreferLocal,
    /// Take the concurrent version that arrived.
    #[serde(rename = "prefer-remote")]
    PreferRemote,
}

impl ConflictPolicy {
    /// Parses a stored policy name.
    pub fn parse(name: &str) -> Result<Self, SyncError> {
        match name.trim() {
            "" | "prompt" => Ok(Self::Prompt),
            "prefer-local" => Ok(Self::PreferLocal),
            "prefer-remote" => Ok(Self::PreferRemote),
            _ => Err(SyncError::InvalidConfig(
                "conflict policy must be prompt, prefer-local, or prefer-remote",
            )),
        }
    }

    /// Stored policy name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Prompt => "prompt",
            Self::PreferLocal => "prefer-local",
            Self::PreferRemote => "prefer-remote",
        }
    }
}

/// Causal order between two version vectors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// Identical vectors.
    Equal,
    /// The first vector includes everything in the second.
    Newer,
    /// The second vector includes everything in the first.
    Older,
    /// Each vector has changes the other lacks.
    Concurrent,
}

/// Version vector keyed by author identifier.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Clock(pub BTreeMap<String, u64>);

impl Clock {
    /// Counter recorded for `author`.
    pub fn get(&self, author: &str) -> u64 {
        self.0.get(author).copied().unwrap_or(0)
    }

    /// Compares this vector with `other`.
    pub fn compare(&self, other: &Self) -> Order {
        let ahead = self.0.iter().any(|(k, v)| *v > other.get(k));
        let behind = other.0.iter().any(|(k, v)| *v > self.get(k));
        match (ahead, behind) {
            (false, false) => Order::Equal,
            (true, false) => Order::Newer,
            (false, true) => Order::Older,
            (true, true) => Order::Concurrent,
        }
    }

    /// Pointwise maximum of both vectors.
    #[must_use]
    pub fn merged(&self, other: &Self) -> Self {
        let mut out = self.clone();
        for (author, count) in &other.0 {
            let slot = out.0.entry(author.clone()).or_insert(0);
            *slot = (*slot).max(*count);
        }
        out
    }

    /// Returns a successor of this vector written by `author`.
    pub fn next(&self, author: &str) -> Result<Self, SyncError> {
        let mut out = self.clone();
        let count = self.get(author).saturating_add(1);
        if count > MAX_COUNTER {
            return Err(SyncError::InvalidConfig("document version limit reached"));
        }
        out.0.insert(String::from(author), count);
        if out.0.len() > MAX_CLOCK_ENTRIES {
            return Err(SyncError::InvalidConfig(
                "too many authors for one document",
            ));
        }
        Ok(out)
    }
}

/// One version of a document. Content travels separately.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Revision {
    /// Relative, `/`-separated path inside the folder.
    pub path: String,
    /// Causal history.
    pub clock: Clock,
    /// Author of this revision.
    pub author: String,
    /// Hex Merkle root of the content, empty for a deletion.
    pub digest: String,
    /// Content length in bytes.
    pub size: u64,
    /// Whether this revision deletes the document.
    pub deleted: bool,
    /// Author's wall clock, informational only.
    pub modified_ms: u64,
}

/// What a receiver should do with an incoming revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Nothing new.
    Ignore,
    /// The incoming revision supersedes the held one.
    Adopt,
    /// Concurrent but identical content; merge histories.
    Merge,
    /// Settle automatically in favor of the held revision.
    KeepHeld,
    /// Settle automatically in favor of the incoming revision.
    TakeIncoming,
    /// Hold both until settled.
    Hold,
}

impl Revision {
    /// Builds a revision for `content`, or a deletion when `None`.
    pub fn new(
        path: &str,
        clock: Clock,
        author: &str,
        content: Option<&[u8]>,
        modified_ms: u64,
    ) -> Result<Self, SyncError> {
        let (digest, size) = match content {
            Some(bytes) => content_digest(bytes)?,
            None => (String::new(), 0),
        };
        let revision = Self {
            path: String::from(path),
            clock,
            author: String::from(author),
            digest,
            size,
            deleted: content.is_none(),
            modified_ms,
        };
        revision.validate()?;
        Ok(revision)
    }

    /// Checks every field against the folder limits.
    pub fn validate(&self) -> Result<(), SyncError> {
        validate_path(&self.path)?;
        if !is_author(&self.author) {
            return Err(SyncError::InvalidEncoding("invalid revision author"));
        }
        if self.clock.0.is_empty()
            || self.clock.0.len() > MAX_CLOCK_ENTRIES
            || self.clock.get(&self.author) == 0
            || self
                .clock
                .0
                .iter()
                .any(|(k, v)| !is_author(k) || *v == 0 || *v > MAX_COUNTER)
        {
            return Err(SyncError::InvalidEncoding("invalid version vector"));
        }
        if self.deleted {
            if !self.digest.is_empty() || self.size != 0 {
                return Err(SyncError::InvalidEncoding("deletion carries content"));
            }
        } else if self.size > MAX_DOCUMENT_BYTES || !is_hex(&self.digest, 96) {
            return Err(SyncError::InvalidEncoding(
                "invalid document digest or size",
            ));
        }
        Ok(())
    }

    /// Verifies content bytes against this revision.
    pub fn verify(&self, content: &[u8]) -> Result<(), SyncError> {
        if self.deleted {
            return if content.is_empty() {
                Ok(())
            } else {
                Err(SyncError::AttachmentMismatch)
            };
        }
        AttachmentHandle {
            root_hash: decode_hash(&self.digest)?,
            size: self.size,
        }
        .verify_plaintext(content)
    }

    /// Whether both revisions hold the same content.
    pub fn same_content(&self, other: &Self) -> bool {
        self.deleted == other.deleted && self.digest == other.digest && self.size == other.size
    }

    /// Short stable identifier of this exact revision.
    pub fn id(&self) -> Result<String, SyncError> {
        let mut bytes = Vec::from(b"quantlinks.sync.revision.v1".as_slice());
        put_str(&mut bytes, &self.path)?;
        put_u64(&mut bytes, u64::try_from(self.clock.0.len()).unwrap_or(0));
        for (author, count) in &self.clock.0 {
            put_str(&mut bytes, author)?;
            put_u64(&mut bytes, *count);
        }
        put_str(&mut bytes, &self.author)?;
        put_str(&mut bytes, &self.digest)?;
        put_u64(&mut bytes, self.size);
        put_u8(&mut bytes, u8::from(self.deleted));
        put_u64(&mut bytes, self.modified_ms);
        let hash = sha384(&bytes).map_err(|_| SyncError::CrdtBackend("revision hash failed"))?;
        Ok(encode_hex(hash.get(..16).unwrap_or(&[])))
    }

    /// Successor written by `arbiter` that supersedes both revisions and
    /// keeps the content of `self`.
    pub fn settle(&self, other: &Self, arbiter: &str, now_ms: u64) -> Result<Self, SyncError> {
        Ok(Self {
            clock: self.clock.merged(&other.clock).next(arbiter)?,
            author: String::from(arbiter),
            modified_ms: now_ms,
            ..self.clone()
        })
    }
}

/// Decides how to apply `incoming` over `held`. Only the arbiter settles
/// conflicts; every other replica holds them.
pub fn decide(
    held: Option<&Revision>,
    incoming: &Revision,
    policy: ConflictPolicy,
    arbiter: bool,
) -> Decision {
    let Some(held) = held else {
        return Decision::Adopt;
    };
    match incoming.clock.compare(&held.clock) {
        Order::Newer => Decision::Adopt,
        Order::Older => Decision::Ignore,
        Order::Equal if held.same_content(incoming) => Decision::Ignore,
        Order::Equal | Order::Concurrent => {
            if !arbiter {
                Decision::Hold
            } else if held.same_content(incoming) {
                Decision::Merge
            } else {
                match policy {
                    ConflictPolicy::Prompt => Decision::Hold,
                    ConflictPolicy::PreferLocal => Decision::KeepHeld,
                    ConflictPolicy::PreferRemote => Decision::TakeIncoming,
                }
            }
        }
    }
}

/// Hex Merkle root and length of document content.
pub fn content_digest(content: &[u8]) -> Result<(String, u64), SyncError> {
    if u64::try_from(content.len()).unwrap_or(u64::MAX) > MAX_DOCUMENT_BYTES {
        return Err(SyncError::InvalidConfig("document exceeds 1 MiB"));
    }
    let handle = AttachmentHandle::from_plaintext(content)?;
    Ok((encode_hex(&handle.root_hash), handle.size))
}

/// Validates a portable relative document path.
pub fn validate_path(path: &str) -> Result<(), SyncError> {
    let bad = Err(SyncError::InvalidConfig("invalid document path"));
    if path.is_empty() || path.len() > MAX_PATH_BYTES {
        return bad;
    }
    if path.split('/').count() > MAX_PATH_DEPTH {
        return Err(SyncError::InvalidConfig("document path is too deep"));
    }
    for part in path.split('/') {
        if !valid_component(part) {
            return bad;
        }
    }
    let lower = path.to_lowercase();
    let name = lower.rsplit('/').next().unwrap_or("");
    let extension = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    if matches!(name, "desktop.ini" | "autorun.inf")
        || matches!(
            extension,
            "lnk" | "url" | "scf" | "desktop" | "webloc" | "inetloc" | "fileloc" | "library-ms"
        )
    {
        return Err(SyncError::InvalidConfig(
            "this file type cannot be synchronized",
        ));
    }
    Ok(())
}

fn valid_component(part: &str) -> bool {
    if part.is_empty()
        || part.len() > MAX_COMPONENT_BYTES
        || part.starts_with(['.', ' '])
        || part.ends_with(['.', ' '])
        || part.chars().any(forbidden_char)
    {
        return false;
    }
    let stem = part
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_lowercase();
    if matches!(
        stem.as_str(),
        "con" | "prn" | "aux" | "nul" | "conin$" | "conout$"
    ) {
        return false;
    }
    let numbered = stem
        .strip_prefix("com")
        .or_else(|| stem.strip_prefix("lpt"))
        .is_some_and(|rest| {
            let mut chars = rest.chars();
            matches!(
                (chars.next(), chars.next()),
                (Some('0'..='9' | '¹' | '²' | '³'), None)
            )
        });
    !numbered
}

fn forbidden_char(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
                | '\u{200b}'..='\u{200f}'
                | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}'
                | '\u{feff}'
                | '\u{061c}'
        )
}

/// Whether two distinct paths cannot coexist in one folder: they differ only
/// by case, or one would be both a file and a directory.
pub fn paths_collide(a: &str, b: &str) -> bool {
    if a == b {
        return false;
    }
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let inside = |outer: &str, inner: &str| {
        inner
            .strip_prefix(outer)
            .is_some_and(|rest| rest.starts_with('/'))
    };
    a == b || inside(&a, &b) || inside(&b, &a)
}

/// Path for the copy kept when both sides of a conflict are retained.
pub fn conflict_copy_path(path: &str, tag: &str) -> Result<String, SyncError> {
    let (dir, name) = path.rsplit_once('/').map_or(("", path), |(d, n)| (d, n));
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && ext.len() <= 16 => (stem, format!(".{ext}")),
        _ => (name, String::new()),
    };
    let tag: String = tag.chars().take(8).collect();
    let mut short = String::new();
    for c in stem.chars() {
        if short.len() + c.len_utf8() > 60 {
            break;
        }
        short.push(c);
    }
    let file = format!("{} (conflict {tag}){ext}", short.trim_end());
    let out = if dir.is_empty() {
        file
    } else {
        format!("{dir}/{file}")
    };
    validate_path(&out)?;
    Ok(out)
}

fn is_author(text: &str) -> bool {
    is_hex(text, 32)
}

fn is_hex(text: &str, len: usize) -> bool {
    text.len() == len && text.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

fn encode_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        for nibble in [byte >> 4, byte & 15] {
            if let Some(digit) = DIGITS.get(usize::from(nibble)) {
                out.push(char::from(*digit));
            }
        }
    }
    out
}

fn decode_hash(text: &str) -> Result<[u8; 48], SyncError> {
    let bad = SyncError::InvalidEncoding("invalid document digest");
    if !is_hex(text, 96) {
        return Err(bad);
    }
    let mut out = [0_u8; 48];
    for (index, slot) in out.iter_mut().enumerate() {
        let pair = text
            .get(index * 2..index * 2 + 2)
            .ok_or_else(|| bad.clone())?;
        *slot = u8::from_str_radix(pair, 16).map_err(|_| bad.clone())?;
    }
    Ok(out)
}
