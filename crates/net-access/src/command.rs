// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Owner-signed administrative commands. A command is bound to one node,
//! expires, and increases a per-node sequence so it applies at most once.
//! Anyone may carry it; only the owner can create it.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::content::validate_mailbox;
use crate::error::AccessError;
use crate::key::{KeyPair, PublicKey, SignatureBytes, verify_signature};

const COMMAND_DOMAIN: &[u8] = b"quantlinks.access.command.v1\0";
const MAX_COMMAND_BYTES: usize = 512 * 1024;
const MAX_LIST: usize = 256;
/// Longest validity a signed command may carry, in seconds.
pub const MAX_COMMAND_LIFETIME_SECS: u64 = 7 * 24 * 3600;

/// Which objects arriving from other nodes this node stores.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct IngressPolicy {
    /// Mailboxes hosted here besides enrolled services and bound directories.
    pub mailboxes: BTreeSet<String>,
    /// Mesh endpoints allowed to deliver. `None` allows any linked peer.
    pub peers: Option<BTreeSet<String>>,
    /// Object sender identifiers allowed to deliver. `None` allows any.
    pub senders: Option<BTreeSet<String>>,
    /// Bytes one peer may occupy in storage.
    pub peer_quota_bytes: u64,
    /// Largest accepted encoded object.
    pub max_object_bytes: u64,
}

impl Default for IngressPolicy {
    fn default() -> Self {
        Self {
            mailboxes: BTreeSet::new(),
            peers: None,
            senders: None,
            peer_quota_bytes: 128 * 1024 * 1024,
            max_object_bytes: 66 * 1024 * 1024,
        }
    }
}

impl IngressPolicy {
    /// Checks list sizes and mailbox names.
    pub fn validate(&self) -> Result<(), AccessError> {
        let lists = [
            self.mailboxes.len(),
            self.peers.as_ref().map_or(0, BTreeSet::len),
            self.senders.as_ref().map_or(0, BTreeSet::len),
        ];
        if lists.iter().any(|length| *length > MAX_LIST) {
            return Err(AccessError::Invalid("ingress list is too long".into()));
        }
        for entry in self
            .mailboxes
            .iter()
            .chain(self.peers.iter().flatten())
            .chain(self.senders.iter().flatten())
        {
            validate_mailbox(entry)?;
        }
        Ok(())
    }

    /// Checks the parts of the policy known before the header arrives.
    pub fn admit_peer(&self, peer: &str, size: u64) -> Result<(), AccessError> {
        if self
            .peers
            .as_ref()
            .is_some_and(|peers| !peers.contains(peer))
        {
            return Err(AccessError::Denied);
        }
        if size > self.max_object_bytes {
            return Err(AccessError::Invalid("ingress size quota exceeded".into()));
        }
        Ok(())
    }

    /// Decides on one object. `hosted` says whether the node hosts the
    /// mailbox independently of this policy; `used` is what `peer` occupies.
    pub fn admit(
        &self,
        peer: &str,
        mailbox: &str,
        sender: &str,
        size: u64,
        used: u64,
        hosted: bool,
    ) -> Result<(), AccessError> {
        self.admit_peer(peer, size)?;
        if !(hosted || self.mailboxes.contains(mailbox)) {
            return Err(AccessError::Denied);
        }
        if self
            .senders
            .as_ref()
            .is_some_and(|senders| !senders.contains(sender))
        {
            return Err(AccessError::Denied);
        }
        if used.saturating_add(size) > self.peer_quota_bytes {
            return Err(AccessError::Invalid("peer quota exceeded".into()));
        }
        Ok(())
    }
}

/// An administrative action only the owner may take.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "command", rename_all = "kebab-case", deny_unknown_fields)]
pub enum OwnerCommand {
    /// Replaces the ingress policy.
    SetIngress {
        /// New policy.
        policy: IngressPolicy,
    },
    /// Chooses which further operations go through owner review.
    SetPresence {
        /// New policy.
        policy: crate::presence::PresencePolicy,
    },
    /// Replaces the approved application endpoints and relay peers.
    SetRelay {
        /// New policy.
        policy: crate::relay::RelayPolicy,
    },
    /// Starts or stops the remote listener.
    SetRemote {
        /// Socket address to listen on, or `None` to stop.
        listen: Option<String>,
    },
}

/// Signed contents of an [`SignedCommand`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CommandBody {
    /// Identifier of the service key of the only node that may apply it.
    pub service: String,
    /// Must exceed the sequence of the last command the node applied.
    pub sequence: u64,
    /// Expiry in Unix seconds.
    pub expires_at: u64,
    /// Action.
    pub action: OwnerCommand,
}

/// An owner command with its signature over the exact encoded body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SignedCommand {
    /// Compact JSON [`CommandBody`].
    #[serde(with = "crate::wire::bytes")]
    #[cfg_attr(feature = "schema", schemars(schema_with = "crate::schema::bytes"))]
    pub body: Vec<u8>,
    /// Owner signature.
    #[serde(with = "crate::wire::bytes")]
    #[cfg_attr(feature = "schema", schemars(schema_with = "crate::schema::bytes"))]
    pub signature: Vec<u8>,
}

fn signed_bytes(body: &[u8]) -> Vec<u8> {
    [COMMAND_DOMAIN, body].concat()
}

impl SignedCommand {
    /// Signs a command for one node.
    pub fn create(
        owner: &KeyPair,
        service: &PublicKey,
        sequence: u64,
        expires_at: u64,
        action: OwnerCommand,
    ) -> Result<Self, AccessError> {
        let body = serde_json::to_vec(&CommandBody {
            service: service.identifier(),
            sequence,
            expires_at,
            action,
        })?;
        Ok(Self {
            signature: owner.sign(&signed_bytes(&body))?.as_bytes().to_vec(),
            body,
        })
    }

    /// Reads the body without verifying it. For display only.
    pub fn inspect(&self) -> Result<CommandBody, AccessError> {
        if self.body.len() > MAX_COMMAND_BYTES {
            return Err(AccessError::Invalid("command is too large".into()));
        }
        crate::wire::decode_canonical(&self.body)
    }

    /// Verifies the command for `service` and returns its body.
    pub fn verify(
        &self,
        owner: &PublicKey,
        service: &PublicKey,
        now: u64,
    ) -> Result<CommandBody, AccessError> {
        if self.body.len() > MAX_COMMAND_BYTES {
            return Err(AccessError::Invalid("command is too large".into()));
        }
        verify_signature(
            owner,
            &signed_bytes(&self.body),
            &SignatureBytes::from_bytes(self.signature.clone()),
        )?;
        let body = self.inspect()?;
        if body.service != service.identifier() {
            return Err(AccessError::Authentication);
        }
        if now >= body.expires_at {
            return Err(AccessError::Expired);
        }
        if body.expires_at.saturating_sub(now) > MAX_COMMAND_LIFETIME_SECS {
            return Err(AccessError::Invalid("command lifetime is too long".into()));
        }
        Ok(body)
    }
}

/// Owner-controlled node settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct NodeSettings {
    /// Sequence of the last applied command.
    pub sequence: u64,
    /// Ingress policy.
    pub ingress: IngressPolicy,
    /// Owner presence policy.
    #[serde(default)]
    pub presence: crate::presence::PresencePolicy,
    /// Approved application endpoints.
    #[serde(default)]
    pub relay: crate::relay::RelayPolicy,
}
