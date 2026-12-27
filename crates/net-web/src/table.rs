// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! UCAN-gated, CRDT-backed dynamic tables.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use net_auth::{Capability, Delegation, Lease, RevocationState, TimeConfidence, verify_chain};
use net_sync::{DocumentType, SyncDocument, SyncDocumentOp};

use crate::error::WebError;
use crate::hex;
use crate::manifest::{SignedSiteManifest, TableSpec};
use crate::url::validate_site_path;

/// UCAN write-policy verification for a site path.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WritePolicy;

impl WritePolicy {
    /// Authorizes a write path using a verified pq-UCAN chain rooted at the
    /// manifest owner (`sub = owner`) and a leaf `site/write` capability.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::Auth`] for chain/signature/lease/revocation errors or
    /// [`WebError::WriteUnauthorized`] when the path is not covered.
    pub fn authorize_write(
        manifest: &SignedSiteManifest,
        chain: &[Delegation],
        time: &TimeConfidence,
        revocations: &RevocationState,
        path: &str,
    ) -> Result<(), WebError> {
        manifest.verify()?;
        validate_site_path(path)
            .map_err(|_| WebError::WriteUnauthorized("write path is invalid"))?;
        let verified = verify_chain(chain, time, revocations)?;
        if verified.subject() != &manifest.manifest.owner {
            return Err(WebError::WriteUnauthorized(
                "delegation root subject does not match manifest owner",
            ));
        }
        let covered = verified
            .capabilities()
            .iter()
            .any(|capability| match capability {
                Capability::SiteWrite { site, path_prefix } => {
                    *site == manifest.manifest.site && path_prefix_covers(path_prefix, path)
                }
                _ => false,
            });
        if covered {
            Ok(())
        } else {
            Err(WebError::WriteUnauthorized(
                "no site/write capability covers path",
            ))
        }
    }
}

/// Issues an owner-rooted write delegation (`sub = owner`).
///
/// # Errors
///
/// Returns manifest verification, key mismatch, or token issuance errors.
pub fn issue_owner_write_delegation(
    owner_key: &net_crypto::SignatureKeyPair,
    manifest: &SignedSiteManifest,
    audience: net_auth::DidKey,
    path_prefix: &str,
    lease: Lease,
) -> Result<Delegation, WebError> {
    manifest.verify()?;
    let owner = net_auth::DidKey::from_verifying_key(owner_key.public_key().clone());
    if owner != manifest.manifest.owner {
        return Err(WebError::WriteUnauthorized(
            "delegation issuer is not the manifest owner",
        ));
    }
    let token = Delegation::issue(
        owner_key,
        audience,
        manifest.manifest.owner.clone(),
        vec![Capability::SiteWrite {
            site: manifest.manifest.site.clone(),
            path_prefix: String::from(path_prefix),
        }],
        lease,
        None,
    )?;
    Ok(token)
}

/// Checks whether a site path prefix covers a target path.
fn path_prefix_covers(parent: &str, child: &str) -> bool {
    if parent == "/" || parent == child {
        return true;
    }
    if let Some(rest) = child.strip_prefix(parent) {
        if parent.ends_with('/') {
            return true;
        }
        return rest.starts_with('/');
    }
    false
}

/// One cell assignment in the CRDT table operation log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableOp {
    /// Monotonic logical counter.
    pub counter: u64,
    /// Actor identifier used as deterministic tie-break.
    pub actor: String,
    /// Row key.
    pub row: String,
    /// Column key.
    pub column: String,
    /// Cell value.
    pub value: String,
}

impl TableOp {
    /// Creates a table operation.
    #[must_use]
    pub fn new(counter: u64, actor: &str, row: &str, column: &str, value: &str) -> Self {
        Self {
            counter,
            actor: String::from(actor),
            row: String::from(row),
            column: String::from(column),
            value: String::from(value),
        }
    }

    /// Validates operation fields against a table spec.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::InvalidEncoding`] for invalid fields or unknown columns.
    pub fn validate(&self, spec: &TableSpec) -> Result<(), WebError> {
        if self.actor.is_empty() || self.actor.len() > 128 {
            return Err(WebError::InvalidEncoding("table actor length invalid"));
        }
        if self.row.is_empty() || self.row.len() > 128 {
            return Err(WebError::InvalidEncoding("table row length invalid"));
        }
        if self.column.is_empty() || self.column.len() > 64 {
            return Err(WebError::InvalidEncoding("table column length invalid"));
        }
        if self.value.len() > 4_096 {
            return Err(WebError::InvalidEncoding("table value too large"));
        }
        if !spec.columns.iter().any(|column| column == &self.column) {
            return Err(WebError::InvalidEncoding(
                "table operation column is not declared in manifest",
            ));
        }
        Ok(())
    }

    /// Encodes this operation as one line of the CRDT text log.
    #[must_use]
    pub fn encode_line(&self) -> String {
        alloc::format!(
            "{}|{}|{}|{}|{}",
            self.counter,
            hex::encode(self.actor.as_bytes()),
            hex::encode(self.row.as_bytes()),
            hex::encode(self.column.as_bytes()),
            hex::encode(self.value.as_bytes())
        )
    }

    /// Decodes one line of the CRDT text log.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::InvalidEncoding`] for malformed lines.
    pub fn decode_line(line: &str) -> Result<Self, WebError> {
        let mut parts = line.split('|');
        let counter_text = parts
            .next()
            .ok_or(WebError::InvalidEncoding("missing table op counter"))?;
        let counter = counter_text
            .parse::<u64>()
            .map_err(|_| WebError::InvalidEncoding("invalid table op counter"))?;
        let actor = decode_text(parts.next())?;
        let row = decode_text(parts.next())?;
        let column = decode_text(parts.next())?;
        let value = decode_text(parts.next())?;
        if parts.next().is_some() {
            return Err(WebError::InvalidEncoding("extra table op fields"));
        }
        Ok(Self {
            counter,
            actor,
            row,
            column,
            value,
        })
    }
}

/// Decodes one hex-encoded UTF-8 field.
fn decode_text(field: Option<&str>) -> Result<String, WebError> {
    let field_text = field.ok_or(WebError::InvalidEncoding("missing table op field"))?;
    let bytes = hex::decode(field_text)?;
    String::from_utf8(bytes).map_err(|_| WebError::InvalidEncoding("invalid UTF-8 in table op"))
}

/// Winning cell value after LWW merge of the operation log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableCell {
    /// Winning value.
    pub value: String,
    /// Winning counter.
    pub counter: u64,
    /// Winning actor tie-break.
    pub actor: String,
}

/// CRDT-backed dynamic table persisted as an append-only log in `net-sync`.
#[derive(Debug)]
pub struct DynamicTable {
    /// Verified site manifest defining owner, site, and table schema.
    manifest: SignedSiteManifest,
    /// Table declaration from the manifest.
    spec: TableSpec,
    /// Loro-backed CRDT text document storing operation lines.
    document: SyncDocument,
}

impl DynamicTable {
    /// Opens a dynamic table declared in a signed site manifest.
    ///
    /// # Errors
    ///
    /// Returns manifest, missing table, or CRDT initialization errors.
    pub fn open(
        manifest: SignedSiteManifest,
        table_name: &str,
        peer_id: u64,
    ) -> Result<Self, WebError> {
        manifest.verify()?;
        let spec = manifest
            .manifest
            .table(table_name)
            .cloned()
            .ok_or(WebError::ManifestInvalid("dynamic table not declared"))?;
        let document_id = alloc::format!("table:{}", spec.path);
        let document = SyncDocument::new(&document_id, DocumentType::Structured, peer_id)?;
        Ok(Self {
            manifest,
            spec,
            document,
        })
    }

    /// Restores a dynamic table from a persisted CRDT snapshot and signed manifest.
    ///
    /// # Errors
    ///
    /// Returns manifest, table declaration, or CRDT snapshot errors.
    pub fn from_snapshot(
        manifest: SignedSiteManifest,
        table_name: &str,
        chain: &[Delegation],
        time: &TimeConfidence,
        revocations: &RevocationState,
        snapshot: &[u8],
    ) -> Result<Self, WebError> {
        manifest.verify()?;
        let spec = manifest
            .manifest
            .table(table_name)
            .cloned()
            .ok_or(WebError::ManifestInvalid("dynamic table not declared"))?;
        WritePolicy::authorize_write(&manifest, chain, time, revocations, &spec.path)?;
        let document_id = alloc::format!("table:{}", spec.path);
        let backend_kind = DocumentType::Structured.default_backend();
        let document = SyncDocument::from_snapshot(
            &document_id,
            DocumentType::Structured,
            backend_kind,
            snapshot,
        )?;
        let table = Self {
            manifest,
            spec,
            document,
        };
        let _validated = table.ops()?;
        Ok(table)
    }

    /// Returns the table declaration.
    #[must_use]
    pub const fn spec(&self) -> &TableSpec {
        &self.spec
    }

    /// Authorizes and appends a table operation to the CRDT log.
    ///
    /// # Errors
    ///
    /// Returns authorization, schema, encoding, or CRDT errors.
    pub fn apply_write(
        &mut self,
        chain: &[Delegation],
        time: &TimeConfidence,
        revocations: &RevocationState,
        op: &TableOp,
    ) -> Result<(), WebError> {
        WritePolicy::authorize_write(&self.manifest, chain, time, revocations, &self.spec.path)?;
        op.validate(&self.spec)?;
        let mut line = op.encode_line();
        line.push('\n');
        let current = self.document.text()?;
        let index = u32::try_from(current.chars().count())
            .map_err(|_| WebError::InvalidEncoding("table log too long"))?;
        self.document
            .apply(&SyncDocumentOp::InsertText { index, text: line })?;
        Ok(())
    }

    /// Returns all operation log entries.
    ///
    /// # Errors
    ///
    /// Returns CRDT or line-decoding errors.
    pub fn ops(&self) -> Result<Vec<TableOp>, WebError> {
        let text = self.document.text()?;
        let mut ops = Vec::new();
        for line in text.lines() {
            if line.is_empty() {
                continue;
            }
            let op = TableOp::decode_line(line)?;
            op.validate(&self.spec)?;
            ops.push(op);
        }
        Ok(ops)
    }

    /// Computes the converged table rows using deterministic LWW merge.
    ///
    /// # Errors
    ///
    /// Returns CRDT or line-decoding errors.
    pub fn rows(&self) -> Result<BTreeMap<String, BTreeMap<String, TableCell>>, WebError> {
        let mut rows: BTreeMap<String, BTreeMap<String, TableCell>> = BTreeMap::new();
        for op in self.ops()? {
            let row = rows.entry(op.row).or_default();
            let replace = match row.get(&op.column) {
                Some(existing) => {
                    (op.counter, op.actor.as_str()) > (existing.counter, existing.actor.as_str())
                }
                None => true,
            };
            if replace {
                let _previous = row.insert(
                    op.column,
                    TableCell {
                        value: op.value,
                        counter: op.counter,
                        actor: op.actor,
                    },
                );
            }
        }
        Ok(rows)
    }

    /// Returns a converged cell value if present.
    ///
    /// # Errors
    ///
    /// Returns CRDT or line-decoding errors.
    pub fn cell(&self, row: &str, column: &str) -> Result<Option<TableCell>, WebError> {
        Ok(self
            .rows()?
            .get(row)
            .and_then(|columns| columns.get(column))
            .cloned())
    }

    /// Exports a full CRDT snapshot.
    ///
    /// # Errors
    ///
    /// Returns CRDT backend errors.
    pub fn snapshot(&mut self) -> Result<Vec<u8>, WebError> {
        Ok(self.document.snapshot()?)
    }

    /// Exports the CRDT state vector.
    ///
    /// # Errors
    ///
    /// Returns CRDT backend errors.
    pub fn state_vector(&mut self) -> Result<Vec<u8>, WebError> {
        Ok(self.document.state_vector()?)
    }

    /// Exports a binary delta since a peer state vector.
    ///
    /// # Errors
    ///
    /// Returns CRDT backend errors.
    pub fn delta_since(&mut self, state_vector: &[u8]) -> Result<Vec<u8>, WebError> {
        Ok(self.document.delta_since(state_vector)?)
    }

    /// Applies an authorized binary delta from a peer.
    ///
    /// # Errors
    ///
    /// Returns authorization, schema, or CRDT backend errors. A delta that
    /// introduces an invalid or unauthorized operation is rolled back.
    pub fn apply_delta(
        &mut self,
        chain: &[Delegation],
        time: &TimeConfidence,
        revocations: &RevocationState,
        delta: &[u8],
    ) -> Result<(), WebError> {
        WritePolicy::authorize_write(&self.manifest, chain, time, revocations, &self.spec.path)?;
        let document_id = alloc::format!("table:{}", self.spec.path);
        let backend_kind = DocumentType::Structured.default_backend();
        let before = self.document.snapshot()?;
        self.document.apply_delta(delta)?;
        if let Err(error) = self.ops() {
            self.document = SyncDocument::from_snapshot(
                &document_id,
                DocumentType::Structured,
                backend_kind,
                &before,
            )?;
            return Err(error);
        }
        Ok(())
    }
}
