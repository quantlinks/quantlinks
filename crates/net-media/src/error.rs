// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Error types for media policy, PTT, playout, bundles, and keys.

use core::fmt;

/// Error returned by `net-media`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaError {
    /// Invalid configuration or parameters.
    InvalidConfig(&'static str),
    /// Malformed encoding or metadata.
    InvalidEncoding(&'static str),
    /// Media policy or envelope refusal.
    PolicyRejected(&'static str),
    /// Live media rejected at E0 (use async notes instead).
    LiveMediaAtE0,
    /// Half-duplex/talk-over violation.
    HalfDuplexViolation,
    /// Channel busy indicator refusal.
    ChannelBusy,
    /// No active contact/blackout prevents live media.
    NoContact,
    /// Unsupported codec or provider.
    CodecUnsupported,
    /// PTT state machine error.
    PttInvalid(&'static str),
    /// Media frame or bundle tamper/authentication failure.
    TamperDetected,
    /// Media payload/budget exceeds limit.
    FrameTooLarge,
    /// Quality hook or playout error.
    Playout(&'static str),
}

impl fmt::Display for MediaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(reason) => write!(f, "invalid media config: {reason}"),
            Self::InvalidEncoding(reason) => write!(f, "invalid media encoding: {reason}"),
            Self::PolicyRejected(reason) => write!(f, "media policy rejected: {reason}"),
            Self::LiveMediaAtE0 => f.write_str("live media is forbidden at E0; use async notes"),
            Self::HalfDuplexViolation => f.write_str("half-duplex talk-over is forbidden"),
            Self::ChannelBusy => f.write_str("channel busy indicator active"),
            Self::NoContact => f.write_str("no active contact; async media path is required"),
            Self::CodecUnsupported => f.write_str("media codec or provider unsupported"),
            Self::PttInvalid(reason) => write!(f, "invalid PTT state transition: {reason}"),
            Self::TamperDetected => f.write_str("media authentication/tamper verification failed"),
            Self::FrameTooLarge => f.write_str("media frame or payload exceeds limit"),
            Self::Playout(reason) => write!(f, "media playout error: {reason}"),
        }
    }
}

impl core::error::Error for MediaError {}
