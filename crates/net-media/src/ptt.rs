// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Push-to-talk half-duplex state machine, channel-busy indicator, explicit
//! "over" signalling, and high-latency UI hint.

use crate::error::MediaError;

/// PTT controller configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PttConfig {
    /// Maximum continuous talk time in virtual milliseconds before auto-over.
    pub max_talk_ms: u64,
}

impl Default for PttConfig {
    fn default() -> Self {
        Self {
            max_talk_ms: 120_000,
        }
    }
}

impl PttConfig {
    /// Creates a validated PTT config.
    ///
    /// # Errors
    ///
    /// Returns config error for zero max talk time.
    pub const fn new(max_talk_ms: u64) -> Result<Self, MediaError> {
        if max_talk_ms == 0 {
            return Err(MediaError::InvalidConfig(
                "PTT max talk time must be non-zero",
            ));
        }
        Ok(Self { max_talk_ms })
    }
}

/// PTT state.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PttState {
    /// Idle/ready.
    Idle,
    /// Local user is transmitting.
    Transmitting,
    /// Remote peer is transmitting.
    Receiving,
    /// Channel-busy indicator active.
    ChannelBusy,
}

/// PTT action emitted by a state transition.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PttAction {
    /// Start local voice transmission.
    StartTransmitting,
    /// Send explicit "over" signalling and stop transmitting.
    SendOver,
    /// Remote transmission started.
    ReceiveStart,
    /// Remote "over" received; reception ended.
    ReceiveEnded,
    /// Indicate channel busy (talk-over prevented).
    IndicateBusy,
    /// No contact/blackout; expose async media path instead of spinner.
    ContactUnavailable,
}

/// UI-facing media path hint.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaUiHint {
    /// Live PTT is available during an active contact.
    LivePtt,
    /// Only asynchronous notes are available (outside contact/blackout).
    AsyncNoteOnly,
}

/// Half-duplex push-to-talk controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PttController {
    /// Config.
    config: PttConfig,
    /// Current state.
    state: PttState,
    /// Whether contact is currently available.
    contact_up: bool,
    /// Whether the link is in blackout.
    blackout: bool,
    /// Channel busy indicator.
    channel_busy: bool,
    /// Local transmit start time.
    started_ms: u64,
    /// Number of explicit over signals emitted.
    over_count: u64,
}

impl PttController {
    /// Creates an idle PTT controller with no contact.
    #[must_use]
    pub const fn new(config: PttConfig) -> Self {
        Self {
            config,
            state: PttState::Idle,
            contact_up: false,
            blackout: false,
            channel_busy: false,
            started_ms: 0,
            over_count: 0,
        }
    }

    /// Returns the current state.
    #[must_use]
    pub const fn state(&self) -> PttState {
        self.state
    }

    /// Returns whether contact is up.
    #[must_use]
    pub const fn contact_up(&self) -> bool {
        self.contact_up
    }

    /// Returns whether blackout is active.
    #[must_use]
    pub const fn blackout(&self) -> bool {
        self.blackout
    }

    /// Returns the channel-busy indicator.
    #[must_use]
    pub const fn channel_busy(&self) -> bool {
        self.channel_busy
    }

    /// Returns emitted explicit-over count.
    #[must_use]
    pub const fn over_count(&self) -> u64 {
        self.over_count
    }

    /// Returns UI hint: live PTT only during contact outside blackout, otherwise
    /// async-only path (no spinner).
    #[must_use]
    pub const fn ui_hint(&self) -> MediaUiHint {
        if self.contact_up && !self.blackout {
            MediaUiHint::LivePtt
        } else {
            MediaUiHint::AsyncNoteOnly
        }
    }

    /// Updates contact/blackout status; contact loss resets live state.
    pub const fn update_contact(&mut self, contact_up: bool, blackout: bool) -> PttAction {
        self.contact_up = contact_up;
        self.blackout = blackout;
        if !contact_up || blackout {
            self.state = PttState::Idle;
            self.channel_busy = false;
            PttAction::ContactUnavailable
        } else {
            PttAction::StartTransmitting
        }
    }

    /// Sets/clears the channel-busy indicator.
    pub const fn set_channel_busy(&mut self, busy: bool) {
        self.channel_busy = busy;
        if busy {
            if matches!(self.state, PttState::Idle | PttState::ChannelBusy) {
                self.state = PttState::ChannelBusy;
            }
        } else if matches!(self.state, PttState::ChannelBusy) {
            self.state = PttState::Idle;
        }
    }

    /// Local user presses talk; enforces contact availability, channel busy,
    /// and half-duplex (no talk-over while receiving).
    ///
    /// # Errors
    ///
    /// Returns [`MediaError::NoContact`], [`MediaError::ChannelBusy`],
    /// [`MediaError::HalfDuplexViolation`], or [`MediaError::PttInvalid`].
    pub const fn press_talk(&mut self, now_ms: u64) -> Result<PttAction, MediaError> {
        if !self.contact_up || self.blackout {
            return Err(MediaError::NoContact);
        }
        if self.channel_busy {
            self.state = PttState::ChannelBusy;
            return Err(MediaError::ChannelBusy);
        }
        match self.state {
            PttState::Idle => {
                self.state = PttState::Transmitting;
                self.started_ms = now_ms;
                Ok(PttAction::StartTransmitting)
            }
            PttState::Receiving => Err(MediaError::HalfDuplexViolation),
            PttState::Transmitting => Err(MediaError::PttInvalid(
                "talk press while already transmitting",
            )),
            PttState::ChannelBusy => Err(MediaError::ChannelBusy),
        }
    }

    /// Local user releases talk: emits explicit over signalling.
    ///
    /// # Errors
    ///
    /// Returns [`MediaError::PttInvalid`] unless transmitting.
    pub fn release_talk(&mut self) -> Result<PttAction, MediaError> {
        if self.state != PttState::Transmitting {
            return Err(MediaError::PttInvalid(
                "release requires transmitting state",
            ));
        }
        self.state = PttState::Idle;
        self.over_count = self.over_count.saturating_add(1);
        Ok(PttAction::SendOver)
    }

    /// Advances virtual time; auto-emits explicit over at max talk duration.
    ///
    /// # Errors
    ///
    /// Returns PTT state errors if inconsistent.
    pub fn tick(&mut self, now_ms: u64) -> Result<Option<PttAction>, MediaError> {
        if self.state == PttState::Transmitting
            && now_ms.saturating_sub(self.started_ms) >= self.config.max_talk_ms
        {
            self.state = PttState::Idle;
            self.over_count = self.over_count.saturating_add(1);
            return Ok(Some(PttAction::SendOver));
        }
        Ok(None)
    }

    /// Handles a remote talk press; returns channel-busy indicator if local is
    /// transmitting or busy, otherwise enters receiving state.
    pub fn on_remote_press(&mut self, _now_ms: u64) -> PttAction {
        if !self.contact_up || self.blackout {
            return PttAction::ContactUnavailable;
        }
        if self.state == PttState::Transmitting || self.channel_busy {
            return PttAction::IndicateBusy;
        }
        if self.state == PttState::Idle || self.state == PttState::ChannelBusy {
            self.state = PttState::Receiving;
            return PttAction::ReceiveStart;
        }
        PttAction::IndicateBusy
    }

    /// Handles remote explicit over.
    ///
    /// # Errors
    ///
    /// Returns [`MediaError::PttInvalid`] unless receiving.
    pub fn on_remote_over(&mut self) -> Result<PttAction, MediaError> {
        if self.state != PttState::Receiving {
            return Err(MediaError::PttInvalid(
                "remote over requires receiving state",
            ));
        }
        self.state = PttState::Idle;
        Ok(PttAction::ReceiveEnded)
    }
}
