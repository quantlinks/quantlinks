//! Local authority binding: peer credential validation and per-launch bearer
//! session tokens.

use alloc::string::String;
use core::fmt;

use crate::error::DaemonError;

/// Number of random bytes in a launch session token.
pub const SESSION_TOKEN_BYTES: usize = 32;

/// Per-launch bearer token issued for local socket and loopback web clients.
#[derive(Clone, PartialEq, Eq)]
pub struct SessionToken {
    /// Hex-encoded token secret.
    secret: String,
}

impl SessionToken {
    /// Generates a new random launch token.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::Identity`] if OS randomness is unavailable.
    pub fn generate() -> Result<Self, DaemonError> {
        let bytes = net_crypto::random_array::<SESSION_TOKEN_BYTES>()
            .map_err(|_| DaemonError::Identity(String::from("launch token RNG failed")))?;
        Ok(Self {
            secret: hex_encode(&bytes),
        })
    }

    /// Parses a token from its hex form (minimum 32 lowercase hex chars).
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::InvalidConfig`] for malformed tokens.
    pub fn parse(secret: &str) -> Result<Self, DaemonError> {
        if secret.len() < 32
            || !secret
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(DaemonError::InvalidConfig(String::from(
                "session token must be at least 32 lowercase hex characters",
            )));
        }
        Ok(Self {
            secret: String::from(secret),
        })
    }

    /// Validates a presented bearer token in constant time.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::UnauthorizedSession`] on a missing/wrong token.
    pub fn validate(&self, candidate: &str) -> Result<(), DaemonError> {
        if constant_time_eq(self.secret.as_bytes(), candidate.as_bytes()) {
            Ok(())
        } else {
            Err(DaemonError::UnauthorizedSession(String::from(
                "invalid launch bearer token",
            )))
        }
    }

    /// Exposes the token to an in-process launch handshake client.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.secret
    }
}

impl fmt::Debug for SessionToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionToken([redacted])")
    }
}

/// Encodes bytes as lowercase hexadecimal.
fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let high = usize::from(*byte >> 4);
        let low = usize::from(*byte & 0x0f);
        if let (Some(h), Some(l)) = (HEX.get(high), HEX.get(low)) {
            out.push(char::from(*h));
            out.push(char::from(*l));
        }
    }
    out
}

/// Constant-time byte comparison for secrets.
fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (lhs, rhs) in left.iter().zip(right.iter()) {
        diff |= lhs ^ rhs;
    }
    diff == 0
}

/// Peer credentials returned by the OS local socket or named pipe layer.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerCredentials {
    /// Effective Unix UID when available.
    pub uid: Option<u32>,
    /// Peer process ID when available (`SO_PEERCRED`,
    /// `LOCAL_PEERCRED`, or `GetNamedPipeClientProcessId`).
    pub pid: Option<u32>,
}

impl PeerCredentials {
    /// Creates peer credentials from OS-provided values.
    #[must_use]
    pub const fn new(uid: Option<u32>, pid: Option<u32>) -> Self {
        Self { uid, pid }
    }
}

/// Validates connecting peer credentials against the local authority binding.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerValidator {
    /// Expected Unix effective UID, when matching by UID.
    expected_uid: Option<u32>,
    /// Expected peer process ID, when pinned to one process.
    expected_pid: Option<u32>,
    /// Require an OS-provided UID.
    require_uid: bool,
    /// Require an OS-provided peer PID.
    require_pid: bool,
}

impl PeerValidator {
    /// Creates a validator with explicit expected values.
    #[must_use]
    #[allow(
        clippy::similar_names,
        reason = "uid/pid fields mirror OS credential terminology"
    )]
    pub const fn new(
        expected_uid: Option<u32>,
        expected_pid: Option<u32>,
        require_uid: bool,
        require_pid: bool,
    ) -> Self {
        Self {
            expected_uid,
            expected_pid,
            require_uid,
            require_pid,
        }
    }

    /// Creates a validator bound to the current user.
    ///
    /// On Unix this pins the effective UID. On Windows this requires the
    /// named-pipe client PID obtained via `GetNamedPipeClientProcessId`.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::Identity`] if the current user cannot be read.
    pub fn current_user() -> Result<Self, DaemonError> {
        #[cfg(unix)]
        {
            let uid = nix::unistd::geteuid().as_raw();
            Ok(Self {
                expected_uid: Some(uid),
                expected_pid: None,
                require_uid: true,
                require_pid: false,
            })
        }
        #[cfg(windows)]
        {
            Ok(Self {
                expected_uid: None,
                expected_pid: None,
                require_uid: false,
                require_pid: true,
            })
        }
        #[cfg(not(any(unix, windows)))]
        {
            Err(DaemonError::Identity(String::from(
                "local peer credentials unsupported on this platform",
            )))
        }
    }

    /// Returns the expected UID.
    #[must_use]
    pub const fn expected_uid(&self) -> Option<u32> {
        self.expected_uid
    }

    /// Returns the expected PID.
    #[must_use]
    pub const fn expected_pid(&self) -> Option<u32> {
        self.expected_pid
    }

    /// Validates peer credentials, rejecting missing or mismatched peers.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::UnauthenticatedPeer`] when required credentials
    /// are absent and [`DaemonError::UnauthorizedPeer`] when they mismatch.
    pub fn validate(&self, credentials: &PeerCredentials) -> Result<(), DaemonError> {
        if credentials.uid.is_none() && credentials.pid.is_none() {
            return Err(DaemonError::UnauthenticatedPeer);
        }
        if self.require_uid && credentials.uid.is_none() {
            return Err(DaemonError::UnauthenticatedPeer);
        }
        if self.require_pid && credentials.pid.is_none() {
            return Err(DaemonError::UnauthenticatedPeer);
        }
        if let Some(expected_uid) = self.expected_uid
            && credentials.uid != Some(expected_uid)
        {
            return Err(DaemonError::UnauthorizedPeer(alloc::format!(
                "expected uid {expected_uid}, got {:?}",
                credentials.uid
            )));
        }
        if let Some(expected_pid) = self.expected_pid
            && credentials.pid != Some(expected_pid)
        {
            return Err(DaemonError::UnauthorizedPeer(alloc::format!(
                "expected pid {expected_pid}, got {:?}",
                credentials.pid
            )));
        }
        if self.expected_uid.is_none()
            && self.expected_pid.is_none()
            && !self.require_uid
            && !self.require_pid
        {
            return Err(DaemonError::UnauthenticatedPeer);
        }
        Ok(())
    }
}
