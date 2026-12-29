// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Reference live-media sender and receiver over a reliable relay stream.
//!
//! Each stream message carries one `net-media` frame. Nothing is dropped in
//! transit: a congested sender learns that before a frame is sequenced, and
//! the receiver paces playback with a playout buffer.

use std::time::{Duration, Instant};

use net_access::AccessError;
use net_access::relay::secure::Role;
use net_media::{
    MAX_MEDIA_FRAME_BYTES, MediaCipher, MediaDirection, MediaError, MediaFrame, MediaKey,
    PlayoutBuffer,
};
pub use net_media::{MAX_MEDIA_FRAME_PAYLOAD, MediaClass, PlayoutPacket, PlayoutStats};

use crate::relay::{
    PathReport, Polled, RelayEvent, RelayReceiver, RelaySender, RelayStream, ServiceType,
};

const BUFFERED: usize = 256;

fn media(error: MediaError) -> AccessError {
    match error {
        MediaError::TamperDetected => AccessError::Authentication,
        other => AccessError::Invalid(other.to_string()),
    }
}

fn cipher(
    secret: &[u8],
    class: MediaClass,
    direction: MediaDirection,
) -> Result<MediaCipher, AccessError> {
    Ok(MediaCipher::new(
        MediaKey::derive(secret, class, direction).map_err(media)?,
        direction,
    ))
}

/// Both directions of a media session.
#[derive(Debug)]
pub struct LiveMedia {
    /// Outgoing media.
    pub sender: MediaSender,
    /// Incoming media.
    pub receiver: MediaReceiver,
}

/// Seals and sends media frames in order.
#[derive(Debug)]
pub struct MediaSender {
    inner: RelaySender,
    cipher: MediaCipher,
    sequence: u32,
    patience: Duration,
}

/// Opens media frames and releases them on a playback schedule.
#[derive(Debug)]
pub struct MediaReceiver {
    inner: RelayReceiver,
    cipher: MediaCipher,
    sequence: u32,
    buffer: PlayoutBuffer,
    started: Instant,
    ended: bool,
    jitter: u64,
    change: Option<(PathReport, bool)>,
}

fn millis(since: Instant) -> u64 {
    net_access::channel::monotonic_now()
        .saturating_duration_since(since)
        .as_millis() as u64
}

impl LiveMedia {
    /// Takes over a stream to a `live-media` endpoint. The stream is
    /// consumed so that each media key is used by one sender only.
    pub fn start(
        stream: RelayStream,
        class: MediaClass,
        jitter_ms: u64,
    ) -> Result<Self, AccessError> {
        if stream.info().kind != ServiceType::LiveMedia
            || stream.sender().max_payload() < MAX_MEDIA_FRAME_BYTES
        {
            return Err(AccessError::Invalid(
                "live media needs a live-media endpoint".into(),
            ));
        }
        let (out, back) = match stream.role() {
            Role::Caller => (MediaDirection::Uplink, MediaDirection::Downlink),
            Role::Host => (MediaDirection::Downlink, MediaDirection::Uplink),
        };
        let (sealing, opening) = (
            cipher(stream.exported(), class, out)?,
            cipher(stream.exported(), class, back)?,
        );
        let rtt = stream.info().path.rtt_ms.unwrap_or(0);
        let (sender, receiver) = stream.split();
        Ok(Self {
            sender: MediaSender {
                inner: sender,
                cipher: sealing,
                sequence: 0,
                patience: Duration::from_millis(200),
            },
            receiver: MediaReceiver {
                inner: receiver,
                cipher: opening,
                sequence: 0,
                buffer: PlayoutBuffer::new(rtt / 2, jitter_ms),
                started: net_access::channel::monotonic_now(),
                ended: false,
                jitter: jitter_ms,
                change: None,
            },
        })
    }
}

impl MediaSender {
    /// How long [`Self::send`] waits for credit.
    pub const fn set_patience(&mut self, patience: Duration) {
        self.patience = patience;
    }

    /// Sends one encoded frame. Returns `false` without consuming a
    /// sequence number when the path stayed congested.
    pub fn send(&mut self, timestamp_ms: u32, payload: &[u8]) -> Result<bool, AccessError> {
        if payload.is_empty() || payload.len() > MAX_MEDIA_FRAME_PAYLOAD {
            return Err(AccessError::Invalid(
                "media frame length is outside limits".into(),
            ));
        }
        let next = self.sequence.checked_add(1).ok_or(AccessError::Expired)?;
        let (cipher, sequence) = (&self.cipher, self.sequence);
        let sent = self.inner.try_send(
            payload.len() + net_media::MEDIA_FRAME_OVERHEAD,
            self.patience,
            || {
                cipher
                    .seal(sequence, timestamp_ms, &[], payload)
                    .and_then(|frame| frame.encode())
                    .map_err(media)
            },
        );
        match sent {
            Ok(true) => self.sequence = next,
            Ok(false) => {}
            // A frame that may have been sealed never shares its sequence.
            Err(_) => self.sequence = next,
        }
        sent
    }

    /// Ends the session after the frames already sent.
    pub fn close(&mut self) -> Result<(), AccessError> {
        self.inner.close()
    }
}

impl MediaReceiver {
    fn take(&mut self, wait: Duration) -> Result<bool, AccessError> {
        match self.inner.poll(wait)? {
            Polled::Waiting => return Ok(false),
            Polled::Event(event) => self.handle(Some(event))?,
            Polled::Closed => self.handle(None)?,
        }
        Ok(true)
    }

    fn handle(&mut self, event: Option<RelayEvent>) -> Result<(), AccessError> {
        match event {
            Some(RelayEvent::Data(bytes)) => {
                let frame = MediaFrame::decode(&bytes).map_err(media)?;
                if frame.sequence != self.sequence {
                    return Err(AccessError::Authentication);
                }
                let payload = self.cipher.open(&frame, &[]).map_err(media)?;
                self.sequence = self.sequence.checked_add(1).ok_or(AccessError::Expired)?;
                self.buffer
                    .push(frame.sequence, millis(self.started), payload)
                    .map_err(media)?;
            }
            Some(RelayEvent::Path { path, suitable }) => {
                self.buffer.adapt(path.rtt_ms.unwrap_or(0) / 2, self.jitter);
                self.change = Some((*path, suitable));
            }
            None => self.ended = true,
        }
        Ok(())
    }

    /// Collects arrivals, waiting up to `wait` when none are buffered, and
    /// returns the frames due for playback.
    pub fn poll(&mut self, wait: Duration) -> Result<Vec<PlayoutPacket>, AccessError> {
        let mut wait = if self.buffer.pending_len() == 0 {
            wait
        } else {
            Duration::ZERO
        };
        while self.buffer.pending_len() < BUFFERED && !self.ended && self.take(wait)? {
            wait = Duration::ZERO;
        }
        let now = if self.ended {
            u64::MAX
        } else {
            millis(self.started)
        };
        Ok(self.buffer.pop_due(now))
    }

    /// The latest path change and whether the path still qualifies.
    pub const fn path_change(&mut self) -> Option<(PathReport, bool)> {
        self.change.take()
    }

    /// Whether the session ended and every frame was played.
    #[must_use]
    pub fn finished(&self) -> bool {
        self.ended && self.buffer.pending_len() == 0
    }

    /// Playback counters.
    #[must_use]
    pub const fn stats(&self) -> PlayoutStats {
        self.buffer.stats()
    }
}
