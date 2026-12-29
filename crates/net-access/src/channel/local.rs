// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Capacity and shutdown shared by local listeners.

#![allow(
    clippy::redundant_pub_crate,
    reason = "shared with the local carriers through a re-export"
)]

use core::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;

use super::{Channel, ChannelWatch};
use crate::admission::{Admission, AdmissionLimits, AdmissionStats, Permit, Purpose};

struct Live {
    stopped: bool,
    channels: Vec<ChannelWatch>,
}

/// Connections accepted by one local listener.
pub(crate) struct LocalGate {
    admission: Arc<Admission>,
    live: Mutex<Live>,
}

impl core::fmt::Debug for LocalGate {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("LocalGate")
    }
}

impl LocalGate {
    pub(crate) fn new(limits: AdmissionLimits) -> Result<Arc<Self>, crate::AccessError> {
        Ok(Arc::new(Self {
            admission: Admission::new(limits)?,
            live: Mutex::new(Live {
                stopped: false,
                channels: Vec::new(),
            }),
        }))
    }

    fn live(&self) -> MutexGuard<'_, Live> {
        self.live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn stats(&self) -> AdmissionStats {
        self.admission.stats()
    }

    /// Admits `channel` and runs `serve` on its own thread, or drops it.
    pub(crate) fn serve(
        self: &Arc<Self>,
        channel: Channel,
        purpose: Purpose,
        serve: impl FnOnce(Channel, Arc<Self>) + Send + 'static,
    ) {
        let Some(permit) = self.permit(purpose) else {
            return;
        };
        let channel = channel.admitted(permit);
        if !self.track(&channel) {
            return;
        }
        let gate = Arc::clone(self);
        drop(
            thread::Builder::new()
                .name("ql-access-local".into())
                .spawn(move || serve(channel, gate)),
        );
    }

    // Announces a data channel and holds capacity while it arrives.
    #[cfg(windows)]
    pub(crate) fn defer(
        self: &Arc<Self>,
        announce: impl FnOnce() -> Result<(), crate::AccessError>,
        accept: impl FnOnce() -> Option<Channel> + Send + 'static,
        serve: impl FnOnce(Channel) + Send + 'static,
    ) -> Result<(), crate::AccessError> {
        let permit = self.permit(Purpose::Data);
        announce()?;
        let Some(permit) = permit else {
            return Ok(());
        };
        let gate = Arc::clone(self);
        drop(thread::Builder::new().spawn(move || {
            if let Some(channel) = accept() {
                let channel = channel.admitted(permit);
                if gate.track(&channel) {
                    serve(channel);
                }
            }
        }));
        Ok(())
    }

    fn permit(&self, purpose: Purpose) -> Option<Permit> {
        let permit = self.admission.begin(IpAddr::V4(Ipv4Addr::LOCALHOST)).ok()?;
        permit.assign(purpose).ok()?;
        Some(permit)
    }

    fn track(&self, channel: &Channel) -> bool {
        let mut live = self.live();
        if live.stopped {
            return false;
        }
        live.channels.retain(ChannelWatch::is_alive);
        live.channels.push(channel.watch());
        true
    }

    /// Ends every connection and refuses new ones.
    pub(crate) fn stop(&self) {
        let channels = {
            let mut live = self.live();
            live.stopped = true;
            core::mem::take(&mut live.channels)
        };
        for channel in channels {
            channel.close();
        }
    }
}
