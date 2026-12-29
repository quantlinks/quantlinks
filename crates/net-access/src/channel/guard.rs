// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Applies admission and one overall handshake deadline to a channel.

use std::io::{self, Read};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use core::sync::atomic::{AtomicBool, Ordering};

use super::{
    Carrier, Channel, ChannelControl, ChannelReader, HANDSHAKE_TIMEOUT, SharedControl,
    monotonic_now,
};
use crate::admission::{MAX_HANDSHAKE_FRAME, Permit};
use crate::error::AccessError;

/// Deadline shared between a reader and the handshake using it.
#[derive(Clone)]
pub(super) struct Limit {
    deadline: Instant,
    permit: Option<Weak<Permit>>,
}

struct Bounded {
    inner: Box<dyn Read + Send>,
    _permit: Arc<Permit>,
}

impl Read for Bounded {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buffer)
    }
}

impl Channel {
    /// Holds `permit` for as long as this channel's reader lives and bounds
    /// its handshake.
    pub(crate) fn admitted(mut self, permit: Permit) -> Self {
        let permit = Arc::new(permit);
        let allowed = permit.deadline().saturating_duration_since(monotonic_now());
        self.control
            .set_timeout(Some(allowed.max(Duration::from_millis(1))));
        self.limit = Some(Limit {
            deadline: permit.deadline(),
            permit: Some(Arc::downgrade(&permit)),
        });
        let closed = Arc::new(AtomicBool::new(false));
        self.closed = Some(Arc::clone(&closed));
        self.control = Arc::new(Tracked {
            inner: Arc::clone(&self.control),
            closed,
        });
        let inner = core::mem::replace(&mut self.reader, ChannelReader(Box::new(io::empty())));
        self.reader = ChannelReader(Box::new(Bounded {
            inner: inner.0,
            _permit: permit,
        }));
        self
    }

    pub(super) fn abandoned(&self) -> bool {
        self.closed
            .as_ref()
            .is_some_and(|closed| closed.load(Ordering::SeqCst))
    }

    fn permit(&self) -> Result<Option<Arc<Permit>>, AccessError> {
        match self.limit.as_ref().and_then(|limit| limit.permit.as_ref()) {
            Some(permit) => permit.upgrade().map(Some).ok_or(AccessError::Denied),
            None => Ok(None),
        }
    }

    /// Transport exporter of this channel.
    #[must_use]
    pub fn exporter(&self) -> Option<[u8; 48]> {
        self.control.exporter()
    }

    /// The exporter every proof on a QUIC channel must be bound to.
    pub(crate) fn required_exporter(&self) -> Result<Option<[u8; 48]>, AccessError> {
        let exporter = self.exporter();
        if exporter.is_none() && matches!(self.carrier(), Carrier::Quic { .. }) {
            return Err(AccessError::BindingMismatch);
        }
        Ok(exporter)
    }

    pub(crate) fn begin_handshake(&mut self) {
        if self.limit.is_none() {
            self.control.set_timeout(Some(HANDSHAKE_TIMEOUT));
            self.limit = monotonic_now()
                .checked_add(HANDSHAKE_TIMEOUT)
                .map(|deadline| Limit {
                    deadline,
                    permit: None,
                });
        }
    }

    /// Reads one frame from a peer that has not authenticated.
    pub(crate) fn read_handshake<T: serde::de::DeserializeOwned>(
        &mut self,
    ) -> Result<T, AccessError> {
        let deadline = self
            .limit
            .as_ref()
            .map_or_else(monotonic_now, |limit| limit.deadline);
        let mut reader = Until {
            channel: self,
            deadline,
        };
        crate::protocol::read_frame_within(&mut reader, MAX_HANDSHAKE_FRAME)
    }

    /// Runs signature work charged to this handshake.
    pub(crate) fn work<T>(
        &self,
        count: u32,
        work: impl FnOnce() -> Result<T, AccessError>,
    ) -> Result<T, AccessError> {
        match self.permit()? {
            Some(permit) => permit.work(count, work),
            None => work(),
        }
    }

    /// Releases handshake capacity once the peer authenticated.
    pub(crate) fn established(&mut self) -> Result<(), AccessError> {
        if let Some(permit) = self.permit()? {
            permit.established()?;
        }
        self.limit = None;
        Ok(())
    }
}

/// Remembers that this side ended an admitted channel.
struct Tracked {
    inner: SharedControl,
    closed: Arc<AtomicBool>,
}

impl ChannelControl for Tracked {
    fn set_timeout(&self, timeout: Option<Duration>) {
        self.inner.set_timeout(timeout);
    }
    fn shutdown(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.inner.shutdown();
    }
    fn exporter(&self) -> Option<[u8; 48]> {
        self.inner.exporter()
    }
    fn carrier(&self) -> Carrier {
        self.inner.carrier()
    }
    fn rtt(&self) -> Option<Duration> {
        self.inner.rtt()
    }
}

/// Reads under one deadline even on carriers without a permit.
struct Until<'a> {
    channel: &'a mut Channel,
    deadline: Instant,
}

impl Read for Until<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let left = self.deadline.saturating_duration_since(monotonic_now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.channel
            .control
            .set_timeout(Some(left.max(Duration::from_millis(1))));
        self.channel.read(buffer)
    }
}
