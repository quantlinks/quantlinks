// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Durable local contacts and saved connection-profile stores for the control
//! plane. These records are user preferences only: they grant no capabilities
//! and are never key material.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::assigning_clones,
    clippy::missing_errors_doc,
    clippy::redundant_clone,
    clippy::shadow_reuse,
    clippy::struct_excessive_bools,
    reason = "workspace records mirror user-facing JSON fields and bounded local persistence"
)]

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use net_crypto::hash::sha512;
use serde::{Deserialize, Serialize};

use crate::error::DaemonError;

/// File name for durable local contacts under the daemon state directory.
pub const CONTACTS_FILE_NAME: &str = "contacts.json";
/// File name for saved connection profiles under the daemon state directory.
pub const PROFILES_FILE_NAME: &str = "connection-profiles.json";
/// Maximum stored contacts.
pub const MAX_WORKSPACE_CONTACTS: usize = 4096;
/// Maximum stored connection profiles.
pub const MAX_WORKSPACE_PROFILES: usize = 32;
/// Maximum profile TOML bytes.
pub const MAX_PROFILE_TOML_BYTES: usize = 16_384;
const WORKSPACE_VERSION: u32 = 1;

/// One locally stored contact preference record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactRecord {
    /// Peer identifier (destination DID or local endpoint identifier).
    pub peer: String,
    /// User-assigned friendly name.
    pub petname: String,
    /// Unverified name claimed by a pasted contact link.
    pub claimed_name: String,
    /// Optional local note.
    pub note: String,
    /// Local verification reminder state (no cryptographic effect).
    pub verified: bool,
    /// Local send/hide block state (no network-level effect).
    pub blocked: bool,
    /// Creation timestamp in milliseconds.
    pub created_at_ms: u64,
    /// Saved mesh endpoint identifier from a pairing link, when known.
    #[serde(default)]
    pub endpoint: String,
}

/// Persisted contacts document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ContactsDocument {
    version: u32,
    contacts: Vec<ContactRecord>,
}

/// One saved named TOML patch for the Network draft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileRecord {
    /// Profile name.
    pub name: String,
    /// Optional description.
    pub description: String,
    /// Validated TOML patch fragment.
    pub toml: String,
    /// Last update timestamp in milliseconds.
    pub updated_at_ms: u64,
}

/// Persisted profiles document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ProfilesDocument {
    version: u32,
    profiles: Vec<ProfileRecord>,
}

fn has_control(value: &str) -> bool {
    value.chars().any(|ch| ch < ' ' || ch == '\u{7f}')
}

/// Validates a peer identifier.
pub fn validate_peer(peer: &str) -> Result<String, DaemonError> {
    let trimmed = peer.trim();
    if trimmed.is_empty() || trimmed.len() > 4096 {
        return Err(DaemonError::Operation(String::from(
            "contact peer identifier length is invalid",
        )));
    }
    if has_control(trimmed) || trimmed.chars().any(char::is_whitespace) {
        return Err(DaemonError::Operation(String::from(
            "contact peer identifier contains whitespace or control characters",
        )));
    }
    Ok(trimmed.to_string())
}

/// Validates an optional 32-hex mesh endpoint identifier.
pub fn validate_contact_endpoint(endpoint: &str) -> Result<String, DaemonError> {
    let trimmed = endpoint.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed.len() != 32 || !trimmed.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(DaemonError::Operation(String::from(
            "contact mesh endpoint must be 32 hex characters",
        )));
    }
    Ok(trimmed)
}

/// Validates a local contact/profile display name.
pub fn validate_display_name(name: &str, required: bool) -> Result<String, DaemonError> {
    let collapsed = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if required && collapsed.is_empty() {
        return Err(DaemonError::Operation(String::from(
            "contact display name is required",
        )));
    }
    if collapsed.len() > 64 || has_control(&collapsed) {
        return Err(DaemonError::Operation(String::from(
            "contact display name is invalid",
        )));
    }
    Ok(collapsed)
}

/// Validates a profile name.
pub fn validate_profile_name(name: &str) -> Result<String, DaemonError> {
    let collapsed = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() || collapsed.len() > 48 || has_control(&collapsed) {
        return Err(DaemonError::Operation(String::from(
            "profile name is invalid",
        )));
    }
    Ok(collapsed)
}

/// Decodes one TOML basic-string escape sequence.
fn decode_toml_escape(chars: &mut core::str::Chars<'_>) -> Option<char> {
    let decoded = match chars.next()? {
        'b' => '\u{0008}',
        't' => '\t',
        'n' => '\n',
        'f' => '\u{000c}',
        'r' => '\r',
        '"' => '"',
        '\\' => '\\',
        'u' => read_toml_unicode_escape(chars, 4)?,
        'U' => read_toml_unicode_escape(chars, 8)?,
        _ => return None,
    };
    Some(decoded)
}

/// Reads a fixed-width TOML unicode escape hex scalar value.
fn read_toml_unicode_escape(chars: &mut core::str::Chars<'_>, digits: usize) -> Option<char> {
    let mut value = 0_u32;
    for _ in 0..digits {
        let digit = chars.next()?.to_digit(16)?;
        value = value.checked_mul(16)?.checked_add(digit)?;
    }
    if (0xd800..=0xdfff).contains(&value) {
        return None;
    }
    char::from_u32(value)
}

/// Normalizes a TOML dotted key/table segment list, decoding quoted key
/// escapes so normalized checks match what a TOML parser sees.
fn normalize_toml_key(raw: &str) -> Option<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if let Some(active) = quote {
            if ch == active {
                quote = None;
            } else if ch == '\\' && active == '"' {
                let decoded = decode_toml_escape(&mut chars)?;
                if decoded.is_control() {
                    return None;
                }
                current.push(decoded);
            } else {
                if ch.is_control() {
                    return None;
                }
                current.push(ch);
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '.' => {
                if current.is_empty() {
                    return None;
                }
                parts.push(core::mem::take(&mut current));
            }
            other if other.is_whitespace() => {}
            other if other.is_control() => return None,
            other => current.push(other),
        }
    }
    if quote.is_some() || current.is_empty() {
        return None;
    }
    parts.push(current);
    Some(parts.join(".").to_ascii_lowercase())
}

/// Validates a profile TOML patch: bounded, non-empty, no secrets or role changes.
pub fn validate_profile_toml(raw: &str) -> Result<String, DaemonError> {
    let toml = raw.trim();
    if toml.is_empty() || toml.len() > MAX_PROFILE_TOML_BYTES {
        return Err(DaemonError::Operation(String::from(
            "profile TOML is empty or exceeds the byte limit",
        )));
    }
    if has_control(&toml.replace(['\n', '\r', '\t'], "")) {
        return Err(DaemonError::Operation(String::from(
            "profile TOML contains control characters",
        )));
    }
    let mut section = String::new();
    for line in toml.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
            let inner = rest
                .strip_prefix('[')
                .and_then(|value| value.strip_suffix(']'))
                .unwrap_or(rest);
            section = normalize_toml_key(inner).ok_or_else(|| {
                DaemonError::Operation(String::from("profile TOML section header is invalid"))
            })?;
            if section == "secrets" || section.starts_with("secrets.") {
                return Err(DaemonError::Operation(String::from(
                    "profiles cannot contain secrets",
                )));
            }
            continue;
        }
        let Some((raw_key, _value)) = trimmed.split_once('=') else {
            return Err(DaemonError::Operation(String::from(
                "profile TOML contains an unsupported line",
            )));
        };
        let key = normalize_toml_key(raw_key.trim())
            .ok_or_else(|| DaemonError::Operation(String::from("profile TOML key is invalid")))?;
        let full = if section.is_empty() {
            key
        } else {
            format!("{section}.{key}")
        };
        if full == "secrets"
            || full.starts_with("secrets.")
            || full == "node.role"
            || full == "role"
        {
            return Err(DaemonError::Operation(String::from(
                "profiles cannot change node role or contain secrets",
            )));
        }
        if line.len() > 1024 {
            return Err(DaemonError::Operation(String::from(
                "profile TOML line is too long",
            )));
        }
    }
    Ok(toml.to_string())
}

/// Derives the local human-comparison safety number for two peer identifiers.
///
/// This is a local comparison aid only; it does not alter cryptographic trust.
pub fn safety_number(peer_a: &str, peer_b: &str) -> Result<String, DaemonError> {
    let mut peers = [validate_peer(peer_a)?, validate_peer(peer_b)?];
    peers.sort();
    let material = format!(
        "quantlinks.contact.safety-number.v1\n{}:{}\n{}:{}\n",
        peers[0].len(),
        peers[0],
        peers[1].len(),
        peers[1]
    );
    let digest = sha512(material.as_bytes())
        .map_err(|_| DaemonError::Operation(String::from("safety number hash failed")))?;
    let mut out = String::new();
    for index in 0..12_usize {
        let offset = index * 4;
        let value = (u32::from(digest[offset]) << 24)
            | (u32::from(digest[offset + 1]) << 16)
            | (u32::from(digest[offset + 2]) << 8)
            | u32::from(digest[offset + 3]);
        if index > 0 {
            out.push(' ');
        }
        let _written = write!(out, "{:05}", value % 100_000);
    }
    Ok(out)
}

const MAX_WORKSPACE_STATE_BYTES: usize = 2 * 1024 * 1024;

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), DaemonError> {
    if bytes.len() > MAX_WORKSPACE_STATE_BYTES {
        return Err(DaemonError::Operation(String::from(
            "workspace state exceeds size limit",
        )));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|_| DaemonError::Io(String::from("cannot create workspace directory")))?;
    }
    let temp = path.with_extension("tmp");
    fs::write(&temp, bytes)
        .map_err(|_| DaemonError::Io(String::from("cannot write workspace state")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        drop(fs::set_permissions(
            &temp,
            fs::Permissions::from_mode(0o600),
        ));
    }
    fs::rename(&temp, path)
        .map_err(|_| DaemonError::Io(String::from("cannot persist workspace state")))?;
    Ok(())
}

fn read_document<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>, DaemonError> {
    match fs::read(path) {
        Ok(bytes) => {
            if bytes.len() > MAX_WORKSPACE_STATE_BYTES {
                return Err(DaemonError::Operation(String::from(
                    "workspace state file exceeds limit",
                )));
            }
            serde_json::from_slice(&bytes).map(Some).map_err(|_| {
                DaemonError::Operation(String::from("workspace state file is corrupt"))
            })
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(DaemonError::Io(String::from(
            "cannot read workspace state file",
        ))),
    }
}

/// Durable local contacts store.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ContactStore {
    contacts: Vec<ContactRecord>,
    persist_dir: Option<PathBuf>,
}

impl ContactStore {
    /// Opens/loads contacts from a state directory; missing files start empty.
    ///
    /// # Errors
    ///
    /// Returns corrupt-state or I/O errors.
    pub fn open(state_dir: &Path) -> Result<Self, DaemonError> {
        let path = state_dir.join(CONTACTS_FILE_NAME);
        let Some(document): Option<ContactsDocument> = read_document(&path)? else {
            return Ok(Self {
                contacts: Vec::new(),
                persist_dir: Some(state_dir.to_path_buf()),
            });
        };
        if document.version != WORKSPACE_VERSION {
            return Err(DaemonError::Operation(String::from(
                "unsupported contacts state version",
            )));
        }
        if document.contacts.len() > MAX_WORKSPACE_CONTACTS {
            return Err(DaemonError::Operation(String::from(
                "contacts state exceeds limit",
            )));
        }
        let mut store = Self {
            contacts: Vec::new(),
            persist_dir: Some(state_dir.to_path_buf()),
        };
        for record in document.contacts {
            let peer = validate_peer(&record.peer)?;
            if store.contacts.iter().any(|entry| entry.peer == peer) {
                continue;
            }
            let petname = validate_display_name(&record.petname, false)?;
            let claimed_name = validate_display_name(&record.claimed_name, false)?;
            if record.note.len() > 256 || has_control(&record.note) {
                return Err(DaemonError::Operation(String::from(
                    "contact note is invalid",
                )));
            }
            let endpoint = validate_contact_endpoint(&record.endpoint)?;
            store.contacts.push(ContactRecord {
                peer,
                petname,
                claimed_name,
                note: record.note,
                verified: record.verified,
                blocked: record.blocked,
                created_at_ms: record.created_at_ms,
                endpoint,
            });
        }
        Ok(store)
    }

    /// Returns contacts.
    #[must_use]
    pub fn contacts(&self) -> &[ContactRecord] {
        &self.contacts
    }

    /// Finds one contact by peer identifier.
    #[must_use]
    pub fn find(&self, peer: &str) -> Option<&ContactRecord> {
        self.contacts.iter().find(|entry| entry.peer == peer)
    }

    /// Finds one contact by stored mesh endpoint identifier.
    #[must_use]
    pub fn find_by_endpoint(&self, endpoint: &str) -> Option<&ContactRecord> {
        let endpoint = endpoint.trim().to_ascii_lowercase();
        if endpoint.is_empty() {
            return None;
        }
        self.contacts
            .iter()
            .find(|entry| !entry.endpoint.is_empty() && entry.endpoint == endpoint)
    }

    /// Records a peer's current claimed display name for the contact with this
    /// mesh endpoint. The local petname and peer identifier stay unchanged.
    ///
    /// # Errors
    ///
    /// Returns validation or persistence errors.
    pub fn observe_claimed_name(
        &mut self,
        endpoint: &str,
        claimed_name: &str,
    ) -> Result<bool, DaemonError> {
        let endpoint = validate_contact_endpoint(endpoint)?;
        let claimed = validate_display_name(claimed_name, false)?;
        if endpoint.is_empty() || claimed.is_empty() {
            return Ok(false);
        }
        let Some(entry) = self
            .contacts
            .iter_mut()
            .find(|entry| !entry.endpoint.is_empty() && entry.endpoint == endpoint)
        else {
            return Ok(false);
        };
        if entry.claimed_name == claimed {
            return Ok(false);
        }
        entry.claimed_name = claimed;
        if let Some(dir) = self.persist_dir.clone() {
            self.save(&dir)?;
        }
        Ok(true)
    }

    /// Adds a contact or updates an existing entry with the same peer.
    ///
    /// # Errors
    ///
    /// Returns validation or count-limit errors.
    pub fn upsert(
        &mut self,
        peer: &str,
        petname: &str,
        claimed_name: &str,
        now_ms: u64,
    ) -> Result<bool, DaemonError> {
        let validated_peer = validate_peer(peer)?;
        let mut name = validate_display_name(petname, false)?;
        let claimed = validate_display_name(claimed_name, false)?;
        if name.is_empty() {
            name = if claimed.is_empty() {
                validated_peer.chars().take(16).collect()
            } else {
                claimed.clone()
            };
        }
        if let Some(entry) = self
            .contacts
            .iter_mut()
            .find(|entry| entry.peer == validated_peer)
        {
            if !name.is_empty() {
                entry.petname = name;
            }
            if !claimed.is_empty() {
                entry.claimed_name = claimed;
            }
            return Ok(false);
        }
        if self.contacts.len() >= MAX_WORKSPACE_CONTACTS {
            return Err(DaemonError::Operation(String::from(
                "contact limit reached",
            )));
        }
        let endpoint = validate_contact_endpoint(&validated_peer).unwrap_or_default();
        self.contacts.push(ContactRecord {
            peer: validated_peer,
            petname: name,
            claimed_name: claimed,
            note: String::new(),
            verified: false,
            blocked: false,
            created_at_ms: now_ms,
            endpoint,
        });
        Ok(true)
    }

    /// Stores a mesh endpoint identifier for an existing contact.
    ///
    /// # Errors
    ///
    /// Returns validation errors or an error when the peer is unknown.
    pub fn set_endpoint(&mut self, peer: &str, endpoint: &str) -> Result<(), DaemonError> {
        let validated_peer = validate_peer(peer)?;
        let validated_endpoint = validate_contact_endpoint(endpoint)?;
        if validated_endpoint.is_empty() {
            return Ok(());
        }
        let entry = self
            .contacts
            .iter_mut()
            .find(|entry| entry.peer == validated_peer)
            .ok_or_else(|| DaemonError::Operation(String::from("contact not found")))?;
        entry.endpoint = validated_endpoint;
        Ok(())
    }

    /// Marks a contact verified/unverified.
    ///
    /// # Errors
    ///
    /// Returns an error when the peer is unknown.
    pub fn set_verified(&mut self, peer: &str, verified: bool) -> Result<(), DaemonError> {
        let validated_peer = validate_peer(peer)?;
        let entry = self
            .contacts
            .iter_mut()
            .find(|entry| entry.peer == validated_peer)
            .ok_or_else(|| DaemonError::Operation(String::from("contact not found")))?;
        entry.verified = verified;
        Ok(())
    }

    /// Blocks/unblocks a contact locally.
    ///
    /// # Errors
    ///
    /// Returns an error when the peer is unknown.
    pub fn set_blocked(&mut self, peer: &str, blocked: bool) -> Result<(), DaemonError> {
        let validated_peer = validate_peer(peer)?;
        let entry = self
            .contacts
            .iter_mut()
            .find(|entry| entry.peer == validated_peer)
            .ok_or_else(|| DaemonError::Operation(String::from("contact not found")))?;
        entry.blocked = blocked;
        if blocked {
            entry.verified = false;
        }
        Ok(())
    }

    /// Removes a contact by peer identifier.
    pub fn remove(&mut self, peer: &str) -> bool {
        let before = self.contacts.len();
        self.contacts.retain(|entry| entry.peer != peer);
        self.contacts.len() != before
    }

    /// Persists contacts atomically to the state directory.
    ///
    /// # Errors
    ///
    /// Returns I/O or serialization errors.
    pub fn save(&self, state_dir: &Path) -> Result<(), DaemonError> {
        let document = ContactsDocument {
            version: WORKSPACE_VERSION,
            contacts: self.contacts.clone(),
        };
        let bytes = serde_json::to_vec(&document)
            .map_err(|_| DaemonError::Operation(String::from("cannot encode contacts")))?;
        write_atomic(&state_dir.join(CONTACTS_FILE_NAME), &bytes)
    }
}

/// Durable saved connection-profile store.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProfileStore {
    profiles: Vec<ProfileRecord>,
}

impl ProfileStore {
    /// Opens/loads saved profiles from a state directory.
    ///
    /// # Errors
    ///
    /// Returns corrupt-state or I/O errors.
    pub fn open(state_dir: &Path) -> Result<Self, DaemonError> {
        let path = state_dir.join(PROFILES_FILE_NAME);
        let Some(document): Option<ProfilesDocument> = read_document(&path)? else {
            return Ok(Self::default());
        };
        if document.version != WORKSPACE_VERSION {
            return Err(DaemonError::Operation(String::from(
                "unsupported profiles state version",
            )));
        }
        if document.profiles.len() > MAX_WORKSPACE_PROFILES {
            return Err(DaemonError::Operation(String::from(
                "profiles state exceeds limit",
            )));
        }
        let mut store = Self::default();
        for record in document.profiles {
            let name = validate_profile_name(&record.name)?;
            if store.profiles.iter().any(|entry| entry.name == name) {
                continue;
            }
            let description = validate_display_name(&record.description, false)?;
            let toml = validate_profile_toml(&record.toml)?;
            store.profiles.push(ProfileRecord {
                name,
                description,
                toml,
                updated_at_ms: record.updated_at_ms,
            });
        }
        Ok(store)
    }

    /// Returns profiles.
    #[must_use]
    pub fn profiles(&self) -> &[ProfileRecord] {
        &self.profiles
    }

    /// Saves or replaces a profile.
    ///
    /// # Errors
    ///
    /// Returns validation or count-limit errors.
    pub fn save_profile(
        &mut self,
        name: &str,
        description: &str,
        toml: &str,
        now_ms: u64,
    ) -> Result<bool, DaemonError> {
        let validated_name = validate_profile_name(name)?;
        let validated_description = validate_display_name(description, false)?;
        let validated_toml = validate_profile_toml(toml)?;
        if let Some(entry) = self
            .profiles
            .iter_mut()
            .find(|entry| entry.name == validated_name)
        {
            entry.description = validated_description;
            entry.toml = validated_toml;
            entry.updated_at_ms = now_ms;
            return Ok(true);
        }
        if self.profiles.len() >= MAX_WORKSPACE_PROFILES {
            return Err(DaemonError::Operation(String::from(
                "profile limit reached",
            )));
        }
        self.profiles.push(ProfileRecord {
            name: validated_name,
            description: validated_description,
            toml: validated_toml,
            updated_at_ms: now_ms,
        });
        Ok(false)
    }

    /// Deletes a profile by name.
    pub fn delete(&mut self, name: &str) -> bool {
        let before = self.profiles.len();
        self.profiles.retain(|entry| entry.name != name);
        self.profiles.len() != before
    }

    /// Persists profiles atomically to the state directory.
    ///
    /// # Errors
    ///
    /// Returns I/O or serialization errors.
    pub fn save(&self, state_dir: &Path) -> Result<(), DaemonError> {
        let document = ProfilesDocument {
            version: WORKSPACE_VERSION,
            profiles: self.profiles.clone(),
        };
        let bytes = serde_json::to_vec(&document)
            .map_err(|_| DaemonError::Operation(String::from("cannot encode profiles")))?;
        write_atomic(&state_dir.join(PROFILES_FILE_NAME), &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ContactStore, MAX_WORKSPACE_CONTACTS, MAX_WORKSPACE_PROFILES, ProfileStore, safety_number,
        validate_profile_toml,
    };
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "quantlinks-workspace-{name}-{}",
            std::process::id()
        ));
        drop(std::fs::remove_dir_all(&dir));
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn safety_number_is_order_independent_and_deterministic() {
        let a = safety_number("peer-a", "peer-b").expect("number");
        let b = safety_number("peer-b", "peer-a").expect("number");
        assert_eq!(a, b);
        assert_eq!(a.len(), 71);
        assert_eq!(a.split(' ').count(), 12);
        assert_ne!(a, safety_number("peer-a", "peer-c").expect("number"));
        assert!(safety_number("bad peer", "peer-b").is_err());
    }

    #[test]
    fn contacts_persist_validate_and_moderate() {
        let dir = temp_dir("contacts");
        let mut store = ContactStore::open(&dir).expect("open");
        assert!(
            store
                .upsert("peer-mira", "Mira", "Mira Chen", 10)
                .expect("add")
        );
        assert!(
            !store
                .upsert("peer-mira", "Mira Laptop", "", 11)
                .expect("update")
        );
        assert_eq!(store.contacts().len(), 1);
        store.set_verified("peer-mira", true).expect("verify");
        store.save(&dir).expect("save");
        let mut reopened = ContactStore::open(&dir).expect("reopen");
        let contact = reopened.find("peer-mira").expect("contact");
        assert_eq!(contact.petname, "Mira Laptop");
        assert!(contact.verified);
        reopened.set_blocked("peer-mira", true).expect("block");
        assert!(!reopened.find("peer-mira").expect("contact").verified);
        assert!(reopened.find("peer-mira").expect("contact").blocked);
        assert!(reopened.remove("peer-mira"));
        assert!(!reopened.remove("peer-mira"));
        assert!(reopened.upsert("bad peer", "x", "", 0).is_err());
        drop(std::fs::remove_dir_all(dir));
    }

    #[test]
    fn contacts_enforce_limit_and_corruption() {
        let dir = temp_dir("contact-limit");
        let mut store = ContactStore::default();
        for index in 0..MAX_WORKSPACE_CONTACTS {
            store
                .upsert(&format!("peer-{index}"), "p", "", 0)
                .expect("add");
        }
        assert!(store.upsert("peer-extra", "p", "", 0).is_err());
        std::fs::write(dir.join(super::CONTACTS_FILE_NAME), b"{bad").expect("write");
        assert!(ContactStore::open(&dir).is_err());
        drop(std::fs::remove_dir_all(dir));
    }

    #[test]
    fn attachments_persist_blobs_and_keep_tombstones() {
        let dir = temp_dir("attachments");
        let mut store = super::WorkspaceExtrasStore::default();
        let id = store
            .create_attachment(
                "peer-key",
                "outbound",
                "photo.png",
                "image/png",
                4,
                "",
                "",
                1,
            )
            .expect("create");
        super::write_attachment_blob(&dir, &id, b"data").expect("write blob");
        store.save(&dir).expect("save");
        let mut reopened = super::WorkspaceExtrasStore::open(&dir).expect("reopen");
        assert_eq!(reopened.attachments().len(), 1);
        assert_eq!(
            super::read_attachment_blob(&dir, &id).expect("read"),
            b"data"
        );
        reopened
            .mark_attachment_sent(&id, "message-1", "p2p://file/demo")
            .expect("sent");
        reopened.delete_attachment(&id);
        super::remove_attachment_blob(&dir, &id).expect("remove");
        assert_eq!(reopened.attachments()[0].state, "deleted");
        assert!(super::read_attachment_blob(&dir, &id).is_err());
        let received = reopened
            .create_attachment(
                "peer-key",
                "received",
                "doc.txt",
                "text/plain",
                4,
                "m",
                "p2p://file/x",
                2,
            )
            .expect("received");
        assert_eq!(
            reopened.attachments().last().expect("record").state,
            "received"
        );
        let removed = reopened.delete_conversation_attachments("peer-key");
        assert_eq!(removed.len(), 2);
        assert!(!reopened.has_attachment(&received));
        drop(std::fs::remove_dir_all(dir));
    }

    #[test]
    fn message_deletion_keeps_or_tombstones_attachments() {
        let mut store = super::WorkspaceExtrasStore::default();
        let kept = store
            .create_attachment(
                "peer-key",
                "received",
                "kept.txt",
                "text/plain",
                4,
                "message-1",
                "p2p://file/kept",
                1,
            )
            .expect("create kept");
        let removed = store
            .create_attachment(
                "peer-key",
                "outbound",
                "removed.txt",
                "text/plain",
                4,
                "message-2",
                "p2p://file/removed",
                2,
            )
            .expect("create removed");
        let ids = vec!["message-1".to_string()];
        assert_eq!(
            store.delete_message_attachments(&ids, false),
            Vec::<String>::new()
        );
        let kept_record = store
            .attachments()
            .iter()
            .find(|entry| entry.id == kept)
            .expect("kept record");
        assert_eq!(kept_record.message_id, "");
        assert_eq!(kept_record.state, "received");

        let ids = vec!["message-2".to_string()];
        assert_eq!(
            store.delete_message_attachments(&ids, true),
            vec![removed.clone()]
        );
        let removed_record = store
            .attachments()
            .iter()
            .find(|entry| entry.id == removed)
            .expect("removed tombstone");
        assert_eq!(removed_record.state, "deleted");
        assert!(store.has_attachment(&kept));
    }

    #[test]
    fn workflow_state_validates_and_persists() {
        let dir = temp_dir("workflows");
        let mut store = super::WorkspaceExtrasStore::default();
        assert!(store.set_workflows_json("[]").is_err());
        assert!(store.set_workflows_json("{bad").is_err());
        store
            .set_workflows_json(r#"{"version":1,"vpnNetworks":[]}"#)
            .expect("valid workflow state");
        store.save(&dir).expect("save");
        let reopened = super::WorkspaceExtrasStore::open(&dir).expect("reopen");
        assert_eq!(
            reopened.workflows_json(),
            r#"{"version":1,"vpnNetworks":[]}"#
        );
        drop(std::fs::remove_dir_all(dir));
    }

    #[test]
    fn profiles_validate_and_persist() {
        let dir = temp_dir("profiles");
        let mut store = ProfileStore::open(&dir).expect("open");
        assert!(
            !store
                .save_profile("Travel", "VPN", "[vpn]\nenabled = true\n", 1)
                .expect("save")
        );
        assert!(
            store
                .save_profile("Travel", "updated", "[vpn]\nenabled = false\n", 2)
                .expect("replace")
        );
        assert_eq!(store.profiles().len(), 1);
        assert!(validate_profile_toml("[secrets]\nkey = \"x\"\n").is_err());
        assert!(validate_profile_toml("[node]\nrole = \"ci\"\n").is_err());
        assert!(validate_profile_toml("[\"secrets\"]\nkey = \"x\"\n").is_err());
        assert!(validate_profile_toml("[node]\n\"role\" = \"ci\"\n").is_err());
        assert!(validate_profile_toml("node.\"role\" = \"ci\"\n").is_err());
        assert!(validate_profile_toml("[\"\\u0073ecrets\"]\nkey = \"x\"\n").is_err());
        assert!(validate_profile_toml("[node]\n\"\\u0072\\u006fle\" = \"ci\"\n").is_err());
        assert!(validate_profile_toml("[node]\n\"\\U00000072ole\" = \"ci\"\n").is_err());
        assert!(validate_profile_toml("[vpn]\n\"\\u0065nabled\" = true\n").is_ok());
        assert!(validate_profile_toml("[vpn]\n\"\\q\" = true\n").is_err());
        assert!(validate_profile_toml("[vpn]\n\"enabled\" = true\n").is_ok());
        assert!(validate_profile_toml("not toml").is_err());
        store.save(&dir).expect("persist");
        let reopened = ProfileStore::open(&dir).expect("reopen");
        assert_eq!(reopened.profiles()[0].description, "updated");
        _ = MAX_WORKSPACE_PROFILES;
        drop(std::fs::remove_dir_all(dir));
    }
}

/// File name for durable workspace sharing and sync metadata.
pub const EXTRAS_FILE_NAME: &str = "workspace-extras.json";
/// Maximum stored share-link descriptors.
pub const MAX_SHARE_LINKS: usize = 256;
/// Maximum retained attachment records, including deletion tombstones.
pub const MAX_ATTACHMENTS: usize = 512;
/// Maximum stored attachment byte size.
pub const MAX_ATTACHMENT_BYTES: usize = 8 * 1024 * 1024;
/// Maximum stored sync-folder records.
pub const MAX_SYNC_FOLDERS: usize = 64;
/// Maximum recorded sync conflicts.
pub const MAX_SYNC_CONFLICTS: usize = 256;

/// One locally stored share-link descriptor for a file or site target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareLinkRecord {
    /// Stable link identifier.
    pub id: String,
    /// Target kind (`file` or `site`).
    pub kind: String,
    /// Local file path or site alias.
    pub target: String,
    /// Human-readable label.
    pub label: String,
    /// Creation timestamp in milliseconds.
    pub created_at_ms: u64,
    /// Expiry timestamp in milliseconds (`0` means no expiry).
    pub expires_at_ms: u64,
}

/// One durable saved attachment record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentRecord {
    /// Stable attachment identifier.
    pub id: String,
    /// Stable conversation peer key.
    pub conversation: String,
    /// `outbound` or `received`.
    pub direction: String,
    /// Original file name.
    pub name: String,
    /// MIME type.
    pub mime: String,
    /// Content length in bytes.
    pub size: u64,
    /// Associated message identifier, when known.
    pub message_id: String,
    /// Share link carried in the message.
    pub share_link: String,
    /// `queued`, `sent`, `received`, or `deleted`.
    pub state: String,
    /// Creation timestamp in milliseconds.
    pub created_at_ms: u64,
}

/// One locally stored sync-folder record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncFolderRecord {
    /// Stable folder identifier.
    pub id: String,
    /// Friendly folder name.
    pub name: String,
    /// Local folder path.
    pub local_path: String,
    /// Portable invite code shown in invite links.
    pub invite_code: String,
    /// Conflict policy (`prompt`, `prefer-local`, or `prefer-remote`).
    pub conflict_policy: String,
    /// Creation timestamp in milliseconds.
    pub created_at_ms: u64,
    /// Last successful sync timestamp in milliseconds (`0` means never).
    pub last_synced_ms: u64,
}

/// One recorded sync-folder conflict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncConflictRecord {
    /// Stable conflict identifier.
    pub id: String,
    /// Folder this conflict belongs to.
    pub folder_id: String,
    /// Relative path or document key in conflict.
    pub path: String,
    /// Human-readable conflict detail.
    pub detail: String,
    /// Resolution choice, empty while unresolved.
    pub resolution: String,
    /// Whether the conflict was resolved locally.
    pub resolved: bool,
    /// Creation timestamp in milliseconds.
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ExtrasDocument {
    version: u32,
    next_id: u64,
    share_links: Vec<ShareLinkRecord>,
    sync_folders: Vec<SyncFolderRecord>,
    sync_conflicts: Vec<SyncConflictRecord>,
    #[serde(default)]
    attachments: Vec<AttachmentRecord>,
    #[serde(default)]
    workflows_json: String,
}

/// Durable share-link, attachment, and sync-folder metadata store.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorkspaceExtrasStore {
    next_id: u64,
    share_links: Vec<ShareLinkRecord>,
    sync_folders: Vec<SyncFolderRecord>,
    sync_conflicts: Vec<SyncConflictRecord>,
    attachments: Vec<AttachmentRecord>,
    workflows_json: String,
}

fn hex_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _written = write!(&mut out, "{byte:02x}");
    }
    out
}

fn validate_target(value: &str, field: &str, max_len: usize) -> Result<String, DaemonError> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > max_len || has_control(trimmed) {
        return Err(DaemonError::Operation(format!("{field} is invalid")));
    }
    Ok(trimmed.to_string())
}

fn validate_optional_id(value: &str, max_len: usize) -> Result<String, DaemonError> {
    let trimmed = value.trim();
    if trimmed.len() > max_len || has_control(trimmed) {
        return Err(DaemonError::Operation(String::from(
            "attachment reference is invalid",
        )));
    }
    Ok(trimmed.to_string())
}

fn valid_conflict_policy(policy: &str) -> bool {
    matches!(policy, "prompt" | "prefer-local" | "prefer-remote")
}

fn invite_code(seed: &str, counter: u64) -> Result<String, DaemonError> {
    let material = format!("quantlinks.sync.invite.v1\n{seed}\n{counter}");
    let digest = sha512(material.as_bytes())
        .map_err(|_| DaemonError::Operation(String::from("sync invite hash failed")))?;
    Ok(hex_bytes(digest.get(..12).unwrap_or(&[])))
}

fn attachment_blob_path(state_dir: &Path, id: &str) -> PathBuf {
    state_dir.join("attachments").join(format!("{id}.bin"))
}

/// Writes bytes owned by a saved attachment into application storage.
///
/// # Errors
///
/// Returns I/O errors.
pub fn write_attachment_blob(state_dir: &Path, id: &str, bytes: &[u8]) -> Result<(), DaemonError> {
    let dir = state_dir.join("attachments");
    fs::create_dir_all(&dir)
        .map_err(|error| DaemonError::Io(format!("cannot create attachment directory: {error}")))?;
    write_atomic(&attachment_blob_path(state_dir, id), bytes)
}

/// Reads bytes owned by a saved attachment.
///
/// # Errors
///
/// Returns I/O errors.
pub fn read_attachment_blob(state_dir: &Path, id: &str) -> Result<Vec<u8>, DaemonError> {
    fs::read(attachment_blob_path(state_dir, id))
        .map_err(|error| DaemonError::Io(format!("cannot read attachment: {error}")))
}

/// Deletes bytes owned by a saved attachment, ignoring absence.
///
/// # Errors
///
/// Returns I/O errors.
pub fn remove_attachment_blob(state_dir: &Path, id: &str) -> Result<(), DaemonError> {
    let path = attachment_blob_path(state_dir, id);
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(DaemonError::Io(format!(
            "cannot remove attachment: {error}"
        ))),
    }
}

impl WorkspaceExtrasStore {
    /// Opens/loads workspace extras from a state directory.
    ///
    /// # Errors
    ///
    /// Returns corrupt-state or I/O errors.
    pub fn open(state_dir: &Path) -> Result<Self, DaemonError> {
        let path = state_dir.join(EXTRAS_FILE_NAME);
        let Some(document): Option<ExtrasDocument> = read_document(&path)? else {
            return Ok(Self::default());
        };
        if document.version != WORKSPACE_VERSION {
            return Err(DaemonError::Operation(String::from(
                "unsupported workspace extras state version",
            )));
        }
        if document.share_links.len() > MAX_SHARE_LINKS
            || document.sync_folders.len() > MAX_SYNC_FOLDERS
            || document.sync_conflicts.len() > MAX_SYNC_CONFLICTS
            || document.attachments.len() > MAX_ATTACHMENTS
        {
            return Err(DaemonError::Operation(String::from(
                "workspace extras state exceeds limits",
            )));
        }
        Ok(Self {
            next_id: document.next_id,
            share_links: document.share_links,
            sync_folders: document.sync_folders,
            sync_conflicts: document.sync_conflicts,
            attachments: document.attachments,
            workflows_json: document.workflows_json,
        })
    }

    /// Returns the durable workflow-state document.
    #[must_use]
    pub fn workflows_json(&self) -> &str {
        &self.workflows_json
    }

    /// Replaces the durable workflow-state document.
    ///
    /// # Errors
    ///
    /// Returns validation errors for oversized or malformed state.
    pub fn set_workflows_json(&mut self, value: &str) -> Result<(), DaemonError> {
        if value.len() > 1_048_576 || has_control(value) {
            return Err(DaemonError::Operation(String::from(
                "workflow state is invalid or exceeds limits",
            )));
        }
        let parsed: serde_json::Value = serde_json::from_str(value).map_err(|_| {
            DaemonError::Operation(String::from("workflow state is not valid JSON"))
        })?;
        if !parsed.is_object() {
            return Err(DaemonError::Operation(String::from(
                "workflow state must be a JSON object",
            )));
        }
        self.workflows_json = value.to_string();
        Ok(())
    }

    /// Returns share-link descriptors.
    #[must_use]
    pub fn share_links(&self) -> &[ShareLinkRecord] {
        &self.share_links
    }

    /// Returns sync-folder records.
    #[must_use]
    pub fn sync_folders(&self) -> &[SyncFolderRecord] {
        &self.sync_folders
    }

    /// Returns sync-conflict records.
    #[must_use]
    pub fn sync_conflicts(&self) -> &[SyncConflictRecord] {
        &self.sync_conflicts
    }

    /// Returns saved attachment records, including deletion tombstones.
    #[must_use]
    pub fn attachments(&self) -> &[AttachmentRecord] {
        &self.attachments
    }

    /// Creates a saved attachment metadata record and returns its identifier.
    ///
    /// # Errors
    ///
    /// Returns validation or count-limit errors.
    #[allow(
        clippy::too_many_arguments,
        reason = "attachment metadata mirrors one upload record"
    )]
    pub fn create_attachment(
        &mut self,
        conversation: &str,
        direction: &str,
        name: &str,
        mime: &str,
        size: u64,
        message_id: &str,
        share_link: &str,
        now_ms: u64,
    ) -> Result<String, DaemonError> {
        let conversation = validate_target(conversation, "attachment conversation", 256)?;
        let direction = match direction.trim() {
            "outbound" => "outbound",
            "received" => "received",
            _ => {
                return Err(DaemonError::Operation(String::from(
                    "attachment direction must be outbound or received",
                )));
            }
        };
        let name = validate_display_name(name, true)?;
        let mime = validate_target(mime, "attachment MIME type", 128)?;
        if size > u64::try_from(MAX_ATTACHMENT_BYTES).unwrap_or(u64::MAX) {
            return Err(DaemonError::Operation(String::from(
                "attachment exceeds size limit",
            )));
        }
        if self.attachments.len() >= MAX_ATTACHMENTS {
            return Err(DaemonError::Operation(String::from(
                "attachment record limit reached",
            )));
        }
        let id = format!("attachment-{}", self.next_identifier());
        self.attachments.push(AttachmentRecord {
            id: id.clone(),
            conversation,
            direction: direction.to_string(),
            name,
            mime,
            size,
            message_id: validate_optional_id(message_id, 256)?,
            share_link: validate_optional_id(share_link, 2048)?,
            state: if direction == "received" {
                "received"
            } else {
                "queued"
            }
            .to_string(),
            created_at_ms: now_ms,
        });
        Ok(id)
    }

    /// Marks an outbound attachment sent and records its message/share link.
    ///
    /// # Errors
    ///
    /// Returns lookup or validation errors.
    pub fn mark_attachment_sent(
        &mut self,
        id: &str,
        message_id: &str,
        share_link: &str,
    ) -> Result<(), DaemonError> {
        let entry = self
            .attachments
            .iter_mut()
            .find(|entry| entry.id == id && entry.state != "deleted")
            .ok_or_else(|| DaemonError::Operation(String::from("attachment not found")))?;
        entry.message_id = validate_optional_id(message_id, 256)?;
        entry.share_link = validate_optional_id(share_link, 2048)?;
        entry.state = "sent".to_string();
        Ok(())
    }

    /// Marks one attachment deleted while retaining a message tombstone.
    pub fn delete_attachment(&mut self, id: &str) -> bool {
        let Some(entry) = self.attachments.iter_mut().find(|entry| entry.id == id) else {
            return false;
        };
        if entry.state == "deleted" {
            return false;
        }
        entry.state = "deleted".to_string();
        true
    }

    /// Marks all active attachments in a direction deleted.
    pub fn delete_attachments_in_scope(&mut self, direction: &str) -> Vec<String> {
        let mut removed = Vec::new();
        for entry in &mut self.attachments {
            if entry.direction == direction && entry.state != "deleted" {
                entry.state = "deleted".to_string();
                removed.push(entry.id.clone());
            }
        }
        removed
    }

    /// Applies the file-removal choice for deleted messages.
    ///
    /// Removing files deletes matching attachment records and returns the ids
    /// whose stored bytes can be released. Keeping files detaches those records
    /// from the deleted messages so they remain available in Shared Files.
    pub fn delete_message_attachments(
        &mut self,
        message_ids: &[String],
        remove: bool,
    ) -> Vec<String> {
        let matches = |entry: &AttachmentRecord| message_ids.contains(&entry.message_id);
        if !remove {
            for entry in &mut self.attachments {
                if matches(entry) {
                    entry.message_id.clear();
                }
            }
            return Vec::new();
        }
        let mut removed = Vec::new();
        for entry in &mut self.attachments {
            if entry.message_id.is_empty() || !matches(entry) || entry.state == "deleted" {
                continue;
            }
            entry.state = "deleted".to_string();
            removed.push(entry.id.clone());
        }
        removed
    }

    /// Removes all attachment records for a conversation and returns ids whose blobs may be deleted.
    pub fn delete_conversation_attachments(&mut self, conversation: &str) -> Vec<String> {
        let mut removed = Vec::new();
        self.attachments.retain(|entry| {
            if entry.conversation == conversation {
                removed.push(entry.id.clone());
                false
            } else {
                true
            }
        });
        removed
    }

    /// Returns whether an attachment record exists.
    #[must_use]
    pub fn has_attachment(&self, id: &str) -> bool {
        self.attachments.iter().any(|entry| entry.id == id)
    }

    const fn next_identifier(&mut self) -> u64 {
        self.next_id = self.next_id.saturating_add(1);
        self.next_id
    }

    /// Creates a share-link descriptor for a local file or site target.
    ///
    /// # Errors
    ///
    /// Returns validation or count-limit errors.
    pub fn create_share_link(
        &mut self,
        kind: &str,
        target: &str,
        label: &str,
        expires_at_ms: u64,
        now_ms: u64,
    ) -> Result<String, DaemonError> {
        let kind = kind.trim();
        if kind != "file" && kind != "site" {
            return Err(DaemonError::Operation(String::from(
                "share link kind must be file or site",
            )));
        }
        let target = validate_target(target, "share link target", 4096)?;
        let label = validate_display_name(label, false)?;
        if expires_at_ms != 0 && expires_at_ms <= now_ms {
            return Err(DaemonError::Operation(String::from(
                "share link expiry must be in the future",
            )));
        }
        if self.share_links.len() >= MAX_SHARE_LINKS {
            return Err(DaemonError::Operation(String::from(
                "share link limit reached",
            )));
        }
        let id = format!("share-{}", self.next_identifier());
        self.share_links.push(ShareLinkRecord {
            id: id.clone(),
            kind: kind.to_string(),
            target,
            label: label.clone(),
            created_at_ms: now_ms,
            expires_at_ms,
        });
        Ok(id)
    }

    /// Deletes a share-link descriptor by id.
    pub fn delete_share_link(&mut self, id: &str) -> bool {
        let before = self.share_links.len();
        self.share_links.retain(|entry| entry.id != id);
        self.share_links.len() != before
    }

    /// Adds a sync-folder record and returns `(folder_id, invite_code)`.
    ///
    /// # Errors
    ///
    /// Returns validation or count-limit errors.
    pub fn add_sync_folder(
        &mut self,
        name: &str,
        local_path: &str,
        conflict_policy: &str,
        now_ms: u64,
    ) -> Result<(String, String), DaemonError> {
        let name = validate_display_name(name, true)?;
        let local_path = validate_target(local_path, "sync folder path", 4096)?;
        let policy = if conflict_policy.trim().is_empty() {
            "prompt"
        } else {
            conflict_policy.trim()
        };
        if !valid_conflict_policy(policy) {
            return Err(DaemonError::Operation(String::from(
                "sync conflict policy must be prompt, prefer-local, or prefer-remote",
            )));
        }
        if self.sync_folders.len() >= MAX_SYNC_FOLDERS {
            return Err(DaemonError::Operation(String::from(
                "sync folder limit reached",
            )));
        }
        let counter = self.next_identifier();
        let id = format!("sync-{counter}");
        let code = invite_code(&format!("{id}:{name}:{local_path}"), counter)?;
        self.sync_folders.push(SyncFolderRecord {
            id: id.clone(),
            name,
            local_path,
            invite_code: code.clone(),
            conflict_policy: policy.to_string(),
            created_at_ms: now_ms,
            last_synced_ms: 0,
        });
        Ok((id, code))
    }

    /// Rotates a sync folder's invite code and returns the new code.
    ///
    /// # Errors
    ///
    /// Returns lookup errors.
    pub fn rotate_sync_invite(&mut self, id: &str) -> Result<String, DaemonError> {
        let counter = self.next_identifier();
        let folder = self
            .sync_folders
            .iter_mut()
            .find(|entry| entry.id == id)
            .ok_or_else(|| DaemonError::Operation(String::from("sync folder not found")))?;
        let code = invite_code(&format!("{}:{}", folder.id, folder.name), counter)?;
        folder.invite_code = code.clone();
        Ok(code)
    }

    /// Deletes a sync folder and its conflicts.
    pub fn delete_sync_folder(&mut self, id: &str) -> bool {
        let before = self.sync_folders.len();
        self.sync_folders.retain(|entry| entry.id != id);
        let removed = self.sync_folders.len() != before;
        if removed {
            self.sync_conflicts.retain(|entry| entry.folder_id != id);
        }
        removed
    }

    /// Records one sync conflict for a known folder.
    ///
    /// # Errors
    ///
    /// Returns validation, lookup, or count-limit errors.
    pub fn record_conflict(
        &mut self,
        folder_id: &str,
        path: &str,
        detail: &str,
        now_ms: u64,
    ) -> Result<String, DaemonError> {
        if !self.sync_folders.iter().any(|entry| entry.id == folder_id) {
            return Err(DaemonError::Operation(String::from(
                "sync folder not found",
            )));
        }
        let path = validate_target(path, "conflict path", 1024)?;
        let detail = validate_target(detail, "conflict detail", 1024)?;
        if self.sync_conflicts.len() >= MAX_SYNC_CONFLICTS {
            return Err(DaemonError::Operation(String::from(
                "sync conflict limit reached",
            )));
        }
        let id = format!("conflict-{}", self.next_identifier());
        self.sync_conflicts.push(SyncConflictRecord {
            id: id.clone(),
            folder_id: folder_id.to_string(),
            path,
            detail,
            resolution: String::new(),
            resolved: false,
            created_at_ms: now_ms,
        });
        Ok(id)
    }

    /// Marks a sync conflict resolved with a bounded resolution label.
    ///
    /// # Errors
    ///
    /// Returns validation or lookup errors.
    pub fn resolve_conflict(&mut self, id: &str, resolution: &str) -> Result<(), DaemonError> {
        let resolution = validate_target(resolution, "conflict resolution", 64)?;
        let conflict = self
            .sync_conflicts
            .iter_mut()
            .find(|entry| entry.id == id)
            .ok_or_else(|| DaemonError::Operation(String::from("sync conflict not found")))?;
        conflict.resolved = true;
        conflict.resolution = resolution;
        Ok(())
    }

    /// Persists workspace extras atomically to the state directory.
    ///
    /// # Errors
    ///
    /// Returns serialization or I/O errors.
    pub fn save(&self, state_dir: &Path) -> Result<(), DaemonError> {
        let document = ExtrasDocument {
            version: WORKSPACE_VERSION,
            next_id: self.next_id,
            share_links: self.share_links.clone(),
            sync_folders: self.sync_folders.clone(),
            sync_conflicts: self.sync_conflicts.clone(),
            attachments: self.attachments.clone(),
            workflows_json: self.workflows_json.clone(),
        };
        let bytes = serde_json::to_vec(&document)
            .map_err(|_| DaemonError::Operation(String::from("cannot encode workspace extras")))?;
        write_atomic(&state_dir.join(EXTRAS_FILE_NAME), &bytes)
    }
}
