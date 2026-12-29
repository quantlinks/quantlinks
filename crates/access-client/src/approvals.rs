// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Submitting sensitive operations and following the owner's decision.

use net_access::presence::{OperationStatus, OperationSummary, Proposal};
use net_access::{AccessError, ChangeOutcome, ChangeRequest, DeviceDirectory, Request, Response};

use crate::{AccessClient, unexpected};

/// What became of a submitted operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Submission<T> {
    /// It took effect at once.
    Done(T),
    /// It waits for the owner.
    Pending(Box<OperationStatus>),
}

fn status(response: Response) -> Result<OperationStatus, AccessError> {
    match response {
        Response::Operation { operation } => {
            operation.pending.check()?;
            Ok(*operation)
        }
        _ => Err(unexpected()),
    }
}

impl AccessClient {
    /// Applies a change or returns the operation awaiting owner approval.
    pub fn submit_change(
        &mut self,
        change: ChangeRequest,
        idempotency_key: Option<String>,
    ) -> Result<Submission<ChangeOutcome>, AccessError> {
        match self.call(Request::ApplyChange {
            change,
            idempotency_key,
        })? {
            Response::Change { outcome } => Ok(Submission::Done(outcome)),
            other => status(other).map(|pending| Submission::Pending(Box::new(pending))),
        }
    }

    /// Publishes a directory or returns the enrollment awaiting approval.
    pub fn submit_directory(
        &mut self,
        mailbox: &str,
        directory: &DeviceDirectory,
    ) -> Result<Submission<u64>, AccessError> {
        match self.call(Request::PublishDirectory {
            mailbox: mailbox.to_owned(),
            directory: directory.clone(),
        })? {
            Response::DirectoryPublished { version } => Ok(Submission::Done(version)),
            other => status(other).map(|pending| Submission::Pending(Box::new(pending))),
        }
    }

    /// Asks the owner to approve an operation.
    pub fn propose(&mut self, proposal: Proposal) -> Result<OperationStatus, AccessError> {
        status(self.call(Request::ProposeOperation {
            proposal: Box::new(proposal),
        })?)
    }

    fn own_operation(
        &mut self,
        request: Request,
        id: &str,
    ) -> Result<OperationStatus, AccessError> {
        let found = status(self.call(request)?)?;
        if found.pending.body.id == id {
            Ok(found)
        } else {
            Err(unexpected())
        }
    }

    /// Reads the state of an operation this grant requested.
    pub fn operation(&mut self, id: &str) -> Result<OperationStatus, AccessError> {
        self.own_operation(Request::GetOperation { id: id.to_owned() }, id)
    }

    /// Withdraws an operation that is still pending.
    pub fn cancel_operation(&mut self, id: &str) -> Result<OperationStatus, AccessError> {
        self.own_operation(Request::CancelOperation { id: id.to_owned() }, id)
    }

    /// Lists recent operations of this grant.
    pub fn operations(&mut self) -> Result<Vec<OperationSummary>, AccessError> {
        match self.call(Request::ListOperations)? {
            Response::Operations { operations } => Ok(operations),
            _ => Err(unexpected()),
        }
    }
}
