// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Epoch notices and active cancellation of live channels.

use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use super::{AccessService, Connection, Response, ServerConnection, Welcome, lock_service};
use crate::channel::Cancellation;
use crate::epoch::EpochNotice;
use crate::error::AccessError;
use crate::grant::GrantId;
use crate::protocol::CAP_EPOCH;
use crate::session::SessionId;

/// Wakes long-polling watchers whenever revocation state changes.
#[derive(Debug, Clone, Default)]
pub struct EpochSignal(Arc<(Mutex<u64>, Condvar)>);

impl EpochSignal {
    fn publish(&self, epoch: u64) {
        let (current, changed) = &*self.0;
        if let Ok(mut current) = current.lock() {
            *current = epoch;
        }
        changed.notify_all();
    }

    /// Waits until the epoch differs from `seen` or `limit` passes.
    pub fn wait(&self, seen: u64, limit: Duration) {
        let (current, changed) = &*self.0;
        if let Ok(current) = current.lock() {
            drop(changed.wait_timeout_while(current, limit, |epoch| *epoch == seen));
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Epochs {
    signal: EpochSignal,
    live: BTreeMap<u64, (GrantId, Cancellation)>,
    next: u64,
}

impl AccessService {
    fn epochs_changed(&mut self) {
        self.relay_revoked();
        let authority = &self.authority;
        let ended: Vec<u64> = self
            .epochs
            .live
            .iter()
            .filter(|(_, (grant, _))| authority.is_revoked(grant))
            .map(|(id, _)| *id)
            .collect();
        let mut cancelled = Vec::new();
        for id in ended {
            if let Some((grant, cancellation)) = self.epochs.live.remove(&id) {
                let notice = cancellation
                    .binding()
                    .and_then(|binding| self.epoch_notice(&grant, binding).ok());
                cancellation.arm(notice);
                cancelled.push(cancellation);
            }
        }
        Cancellation::run_all(cancelled);
        let (_, revoked) = self.authority.export_grants();
        self.forget_uploads(&revoked);
        self.epochs
            .signal
            .publish(self.authority.revocation_epoch());
    }

    /// Signal raised after each committed revocation change.
    #[must_use]
    pub fn epoch_signal(&self) -> EpochSignal {
        self.epochs
            .signal
            .publish(self.authority.revocation_epoch());
        self.epochs.signal.clone()
    }

    /// Signs the current state of `grant_id` for one channel.
    pub(crate) fn epoch_notice(
        &self,
        grant_id: &GrantId,
        binding: &[u8],
    ) -> Result<EpochNotice, AccessError> {
        EpochNotice::create(
            &self.server,
            &self.owner,
            grant_id,
            self.authority.revocation_epoch(),
            self.authority.revocation_record(),
            self.authority.is_revoked(grant_id),
            binding,
        )
    }

    /// Runs `change`, keeping channels and watchers in step after commit.
    pub(super) fn change_epochs<T>(
        &mut self,
        change: impl FnOnce(&mut Self) -> Result<T, AccessError>,
    ) -> Result<T, AccessError> {
        let before = self.authority.revocation_epoch();
        let value = self.transact(change)?;
        if self.authority.revocation_epoch() != before {
            self.epochs_changed();
        }
        Ok(value)
    }

    /// Registers a live channel. Fails when the grant is already revoked.
    pub(crate) fn watch_channel(
        &mut self,
        grant_id: &GrantId,
        cancellation: Cancellation,
    ) -> Result<u64, AccessError> {
        if self.authority.is_revoked(grant_id) {
            return Err(AccessError::Revoked);
        }
        self.epochs.next = self.epochs.next.saturating_add(1);
        self.epochs
            .live
            .insert(self.epochs.next, (grant_id.clone(), cancellation));
        Ok(self.epochs.next)
    }

    /// Removes a registration and returns whether revocation removed it.
    pub(crate) fn take_watch(&mut self, id: u64) -> bool {
        self.epochs.live.remove(&id).is_none()
    }

    pub(super) fn welcome_epoch(
        &self,
        capabilities: &[String],
        grant_id: &GrantId,
        binding: &[u8],
    ) -> Result<Option<Box<EpochNotice>>, AccessError> {
        if !capabilities.iter().any(|name| name == CAP_EPOCH) {
            return Ok(None);
        }
        self.epoch_notice(grant_id, binding)
            .map(|notice| Some(Box::new(notice)))
    }

    pub(super) fn connection_notice(
        &self,
        connection: &Connection,
    ) -> Result<Response, AccessError> {
        Ok(Response::EpochNotice {
            notice: Box::new(self.epoch_notice(&connection.grant_id, &connection.binding)?),
        })
    }
}

impl ServerConnection {
    pub(crate) fn is_closed(&self) -> bool {
        self.connection
            .as_ref()
            .is_none_or(|connection| connection.closed)
    }

    /// Explains a refused handshake to a client that proved ownership of a
    /// revoked grant. Call only after [`AccessError::Revoked`].
    pub(crate) fn refusal(
        &self,
        hello: &crate::ClientHello,
        challenge: &crate::ServerChallenge,
        exporter: Option<&[u8; 48]>,
    ) -> Result<Option<Welcome>, AccessError> {
        let binding = super::session_binding(
            super::proof_transcript(hello, challenge, exporter)?,
            exporter,
        )?;
        let epoch = lock_service(&self.service)?.welcome_epoch(
            &challenge.capabilities,
            &hello.grant_id,
            &binding,
        )?;
        Ok(epoch.map(|epoch| Welcome {
            session_id: SessionId::none(),
            epoch: Some(epoch),
        }))
    }

    /// Parks a watch request outside the service lock.
    pub(crate) fn await_epoch(
        &self,
        request: &crate::Request,
        abandoned: impl Fn() -> bool,
    ) -> Result<(), AccessError> {
        if let crate::Request::WatchEpoch { after, wait_millis } = request
            && self
                .connection
                .as_ref()
                .is_some_and(|connection| connection.supports(CAP_EPOCH))
        {
            let signal = lock_service(&self.service)?.epoch_signal();
            let limit = (*wait_millis).min(super::MAX_EPOCH_WAIT_MILLIS);
            let (current, changed) = &*signal.0;
            let started = crate::channel::monotonic_now();
            while let Ok(current) = current.lock() {
                let left = Duration::from_millis(limit).saturating_sub(started.elapsed());
                if *current != *after || left.is_zero() || abandoned() {
                    break;
                }
                drop(changed.wait_timeout(current, left.min(Duration::from_millis(100))));
            }
        }
        Ok(())
    }
}
