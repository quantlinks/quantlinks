// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Offline owner administration. A headless node exports public state, the
//! owner's device signs against that export, and an operator carries the
//! resulting bundle back. The daemon verifies every request inside.

use serde::{Deserialize, Serialize};

use crate::error::AccessError;
use crate::key::PublicKey;
use crate::owner::{AdminRequest, AdminResponse};

/// Most requests in one bundle.
pub const MAX_BUNDLE_REQUESTS: usize = 16;
const VERSION: u16 = 1;

/// Whether a request changes state and carries authority of its own, so it
/// may travel in a bundle. Requests holding secrets or lacking a signature
/// are excluded.
#[must_use]
pub const fn portable(request: &AdminRequest) -> bool {
    matches!(
        request,
        AdminRequest::SubmitApproval { .. }
            | AdminRequest::SubmitRevocation { .. }
            | AdminRequest::RegisterGrant { .. }
            | AdminRequest::RegisterInvitation { .. }
            | AdminRequest::SubmitDecision { .. }
            | AdminRequest::PublishDeviceDirectory { .. }
            | AdminRequest::SubmitCommand { .. }
    )
}

/// Read-only requests captured for offline signing.
#[must_use]
pub fn exported() -> Vec<AdminRequest> {
    vec![
        AdminRequest::Info,
        AdminRequest::ListPending,
        AdminRequest::Snapshot,
        AdminRequest::ListInvitations,
        AdminRequest::RemoteStatus,
        AdminRequest::ListServices,
        AdminRequest::ListPendingOperations,
        AdminRequest::Settings,
        AdminRequest::DeliveryReport,
        AdminRequest::ListDirectories,
    ]
}

fn node_of(
    answers: &[(AdminRequest, AdminResponse)],
) -> Result<(&PublicKey, &PublicKey), AccessError> {
    match answers.first() {
        Some((AdminRequest::Info, AdminResponse::Info { owner, service, .. })) => {
            Ok((owner, service))
        }
        _ => Err(AccessError::Invalid("export lacks node information".into())),
    }
}

/// Public node state for signing on another device. It is not trusted: the
/// signer's commands are bound to fixed rules and checked by the node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AdminExport {
    version: u16,
    answers: Vec<(AdminRequest, AdminResponse)>,
}

impl AdminExport {
    /// Captures node state through `read`.
    pub fn capture<E: From<AccessError>>(
        mut read: impl FnMut(&AdminRequest) -> Result<AdminResponse, E>,
    ) -> Result<Self, E> {
        let mut answers = Vec::new();
        for request in exported() {
            let response = read(&request)?;
            answers.push((request, response));
        }
        node_of(&answers)?;
        Ok(Self {
            version: VERSION,
            answers,
        })
    }

    /// Checks the layout and that the export names the expected owner.
    pub fn check(&self, owner: &PublicKey) -> Result<(), AccessError> {
        if self.version != VERSION || self.answers.len() > 64 {
            return Err(AccessError::Invalid("unsupported admin export".into()));
        }
        let allowed = exported();
        if self
            .answers
            .iter()
            .any(|(request, _)| !allowed.contains(request))
        {
            return Err(AccessError::Invalid("unexpected export entry".into()));
        }
        if node_of(&self.answers)?.0 != owner {
            return Err(AccessError::Authentication);
        }
        Ok(())
    }

    /// The captured answer to a read request.
    #[must_use]
    pub fn answer(&self, request: &AdminRequest) -> Option<&AdminResponse> {
        self.answers
            .iter()
            .find(|(known, _)| known == request)
            .map(|(_, response)| response)
    }

    /// An empty bundle addressed to the exporting node.
    pub fn bundle(&self) -> Result<AdminBundle, AccessError> {
        Ok(AdminBundle {
            version: VERSION,
            service: node_of(&self.answers)?.1.identifier(),
            requests: Vec::new(),
        })
    }
}

/// Signed administration requests for one node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AdminBundle {
    version: u16,
    service: String,
    requests: Vec<AdminRequest>,
}

impl AdminBundle {
    /// Appends one request.
    pub fn push(&mut self, request: AdminRequest) -> Result<(), AccessError> {
        if !portable(&request) {
            return Err(AccessError::Invalid(
                "this command cannot be prepared offline".into(),
            ));
        }
        if self.requests.len() >= MAX_BUNDLE_REQUESTS {
            return Err(AccessError::Invalid("admin bundle is full".into()));
        }
        self.requests.push(request);
        Ok(())
    }

    /// Number of queued requests.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.requests.len()
    }

    /// Whether nothing is queued.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.requests.is_empty()
    }

    /// Releases the requests after checking every envelope condition.
    pub fn open(self, service: &PublicKey) -> Result<Vec<AdminRequest>, AccessError> {
        if self.version != VERSION
            || self.requests.is_empty()
            || self.requests.len() > MAX_BUNDLE_REQUESTS
            || !self.requests.iter().all(portable)
        {
            return Err(AccessError::Invalid("invalid admin bundle".into()));
        }
        if self.service != service.identifier() {
            return Err(AccessError::BindingMismatch);
        }
        Ok(self.requests)
    }
}
