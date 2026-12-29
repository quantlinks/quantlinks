// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Carrier plumbing for application relay channels.

#![allow(clippy::redundant_pub_crate, reason = "shares crate-visible helpers")]

use std::thread;

use super::{
    Admitted, Cancellation, Channel, ChannelCloser, ChannelReader, ChannelWriter, DataTicket,
    NoticeFrame, POLL, Shared, Watch, authenticate, lock, monotonic_now, unix_now,
};
use crate::epoch::EpochNotice;
use crate::error::AccessError;
use crate::key::KeyPair;
use crate::protocol::{RelayLane, end_reason};
use crate::relay::hub::{Lane, Next};
use crate::relay::{EndReason, FRAME_RANGE, RelayFrame};
use crate::stream::ServiceTicket;

fn authorized(service: &Shared, lane: &RelayLane) -> Result<(), EndReason> {
    lock(service)
        .and_then(|guard| guard.authorize_lane(lane, unix_now()))
        .map_err(|error| end_reason(&error))
}

pub(super) fn serve(
    mut channel: Channel,
    service: &Shared,
    authority: &RelayLane,
    joined: Result<Lane, EndReason>,
    admitted: Admitted,
) -> Result<(), AccessError> {
    let watched = match admitted.ready(&mut channel, service, (0, 0), NoticeFrame::Relay) {
        Ok(watched) => watched,
        Err(error) => {
            if let Ok(lane) = &joined {
                authority.hub.detach(lane, end_reason(&error));
            }
            return Err(error);
        }
    };
    let outcome = match joined {
        Ok(lane) => pump(channel, service, authority, &lane, &watched.cancellation),
        Err(reason) => RelayFrame::End(reason).write(&mut channel),
    };
    watched.finish(outcome)
}

fn stop(authority: &RelayLane, lane: &Lane, reason: EndReason) {
    authority.hub.with(|state, now| match lane {
        Lane::Listener(name, owner) => state.stop_listening(name, *owner, reason, now),
        Lane::Call(key, side) => state.end(*key, *side, reason, now),
    });
}

fn pump(
    channel: Channel,
    service: &Shared,
    authority: &RelayLane,
    lane: &Lane,
    cancellation: &Cancellation,
) -> Result<(), AccessError> {
    channel.set_timeout(None);
    let (mut reader, mut writer, _closer) = channel.split();
    let closer = cancellation.clone();
    let (owned, held, target) = (Shared::clone(service), authority.clone(), lane.clone());
    let spawned = thread::Builder::new()
        .name("ql-relay-out".into())
        .spawn(move || {
            let mut checked = monotonic_now();
            loop {
                let next = held.hub.next(&target, POLL);
                let due = matches!(next, Next::Frame(_)) || checked.elapsed() >= POLL;
                if due {
                    checked = monotonic_now();
                    if let Err(reason) = authorized(&owned, &held) {
                        stop(&held, &target, reason);
                        // Revocation speaks through its signed notice.
                        if reason != EndReason::Revoked {
                            drop(RelayFrame::End(reason).write(&mut writer));
                        }
                        break;
                    }
                }
                match next {
                    Next::Frame(frame) => {
                        if frame.write(&mut writer).is_err() || matches!(frame, RelayFrame::End(_))
                        {
                            break;
                        }
                    }
                    Next::Idle => {}
                    Next::Gone => break,
                }
            }
            closer.run();
        });
    let handle = match spawned {
        Ok(handle) => handle,
        Err(error) => {
            authority.hub.detach(lane, EndReason::Busy);
            return Err(error.into());
        }
    };
    let limit = match lane {
        Lane::Listener(..) => 0,
        Lane::Call(..) => usize::try_from(FRAME_RANGE.1).unwrap_or(usize::MAX),
    };
    let mut gone = false;
    let reason = loop {
        let frame = match RelayFrame::read(&mut reader, limit) {
            Ok(frame) => frame,
            Err(AccessError::Encoding(_)) => break EndReason::Violation,
            Err(_) => {
                gone = true;
                break EndReason::Disconnected;
            }
        };
        if let Err(reason) = authorized(service, authority) {
            break reason;
        }
        match lane {
            Lane::Listener(..) => {
                break if frame == RelayFrame::End(EndReason::Closed) {
                    EndReason::Closed
                } else {
                    EndReason::Violation
                };
            }
            Lane::Call(key, side) => {
                if !authority
                    .hub
                    .with(|state, now| state.send(*key, *side, frame, now))
                {
                    break EndReason::Disconnected;
                }
            }
        }
    };
    if gone {
        // The client is gone; do not wait on writing to it.
        cancellation.run();
    }
    stop(authority, lane, reason);
    drop(handle.join());
    authority.hub.detach(lane, reason);
    Ok(())
}

/// Checks and explains revocation on one client channel.
#[derive(Debug)]
pub(crate) struct LaneWatch(Watch);

impl LaneWatch {
    pub(crate) fn check(&self) -> Result<(), AccessError> {
        self.0.check()
    }

    pub(crate) fn explain(&self, error: AccessError) -> AccessError {
        self.0.explain(error)
    }

    /// Reads one frame the server may legitimately send.
    pub(crate) fn read(&self, reader: &mut ChannelReader) -> Result<RelayFrame, AccessError> {
        let frame = RelayFrame::read(reader, usize::try_from(FRAME_RANGE.1).unwrap_or(usize::MAX))
            .map_err(|error| self.0.explain(error))?;
        match frame {
            RelayFrame::Notice(bytes) => {
                let notice: EpochNotice = serde_json::from_slice(&bytes)?;
                Err(self.0.last(&notice))
            }
            RelayFrame::Call(_) => Err(AccessError::Encoding("unexpected relay frame".into())),
            other => {
                self.0.check()?;
                Ok(other)
            }
        }
    }
}

type Parts = (ChannelReader, ChannelWriter, ChannelCloser, LaneWatch);

pub(crate) fn join(
    mut channel: Channel,
    ticket: &ServiceTicket,
    application: &KeyPair,
) -> Result<Parts, AccessError> {
    let (_, watch) = authenticate(
        &mut channel,
        DataTicket::Stream(ticket.clone()),
        application,
    )?;
    channel.set_timeout(None);
    let (reader, writer, closer) = channel.split();
    Ok((reader, writer, closer, LaneWatch(watch)))
}
