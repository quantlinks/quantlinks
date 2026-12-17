//! Envelope-specific capability carriage: E0 grants, E1 chains, E2+ bindings.

use net_crypto::hash::sha384;

use crate::codec::{Reader, put_bytes};
use crate::error::AuthError;
use crate::token::{Delegation, MAX_CHAIN_LEN, TokenId};

/// Length of an E0 grant handle.
pub const E0_GRANT_HANDLE_LEN: usize = 8;
/// Length of an E0 grant MAC.
pub const E0_GRANT_MAC_LEN: usize = 8;
/// Minimum MAC key length for E0 grants.
pub const E0_MAC_KEY_MIN_LEN: usize = 32;
/// SHA-384 HMAC block size in bytes.
const SHA384_BLOCK_LEN: usize = 128;

/// Operating envelope class for capability carriage decisions.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvelopeClass {
    /// E0 constrained plane (5 bps – 10 kbps).
    E0,
    /// E1 narrowband (10 kbps – 1 Mbps).
    E1,
    /// E2/E3 broadband/fiber.
    E2Plus,
}

/// How a capability is carried for an envelope.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarriageMode {
    /// E0 8-byte handle + 8-byte MAC derived from session key.
    E0SessionGrant,
    /// E1 per-session chain (never per-message).
    E1SessionChain,
    /// E2+ full chain bound to TLS exporter/control stream.
    E2PlusFullChain,
}

/// Validates whether a carriage mode is permitted for an envelope.
///
/// # Errors
///
/// Returns [`AuthError::EnvelopeNotAllowed`] for forbidden combinations,
/// including any per-message chain below E2.
pub const fn validate_carriage(
    envelope: EnvelopeClass,
    mode: CarriageMode,
) -> Result<(), AuthError> {
    let allowed = matches!(
        (envelope, mode),
        (EnvelopeClass::E0, CarriageMode::E0SessionGrant)
            | (EnvelopeClass::E1, CarriageMode::E1SessionChain)
            | (EnvelopeClass::E2Plus, CarriageMode::E2PlusFullChain)
    );
    if allowed {
        Ok(())
    } else {
        Err(AuthError::EnvelopeNotAllowed(
            "carriage mode not permitted for envelope",
        ))
    }
}

/// Returns whether per-message capability chains are allowed (E2+ only).
#[must_use]
pub const fn per_message_chain_allowed(envelope: EnvelopeClass) -> bool {
    matches!(envelope, EnvelopeClass::E2Plus)
}

/// E0 grant: 8-byte grant handle plus 8-byte MAC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct E0Grant {
    /// Grant handle derived from the token ID.
    handle: [u8; E0_GRANT_HANDLE_LEN],
    /// Truncated HMAC-SHA384 tag over the handle.
    mac: [u8; E0_GRANT_MAC_LEN],
}

impl E0Grant {
    /// Mints an E0 grant for a delegation token using the session MAC key.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidEncoding`] if the MAC key is shorter than
    /// [`E0_MAC_KEY_MIN_LEN`], or if token ID computation fails.
    pub fn mint(token: &Delegation, mac_key: &[u8]) -> Result<Self, AuthError> {
        if mac_key.len() < E0_MAC_KEY_MIN_LEN {
            return Err(AuthError::InvalidEncoding("MAC key too short"));
        }
        let token_id = token.id()?;
        let handle: [u8; E0_GRANT_HANDLE_LEN] = token_id
            .as_bytes()
            .get(..E0_GRANT_HANDLE_LEN)
            .ok_or(AuthError::InvalidEncoding("token id too short"))?
            .try_into()
            .map_err(|_| AuthError::InvalidEncoding("token id too short"))?;
        let tag = hmac_sha384(mac_key, &handle)?;
        let mac: [u8; E0_GRANT_MAC_LEN] = tag
            .get(..E0_GRANT_MAC_LEN)
            .ok_or(AuthError::InvalidEncoding("HMAC output too short"))?
            .try_into()
            .map_err(|_| AuthError::InvalidEncoding("HMAC output too short"))?;
        Ok(Self { handle, mac })
    }

    /// Returns the grant handle.
    #[must_use]
    pub const fn handle(&self) -> &[u8; E0_GRANT_HANDLE_LEN] {
        &self.handle
    }

    /// Returns the truncated MAC.
    #[must_use]
    pub const fn mac(&self) -> &[u8; E0_GRANT_MAC_LEN] {
        &self.mac
    }

    /// Verifies the grant against a token and session MAC key.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidSignature`] if handle or MAC do not match.
    pub fn verify(&self, token: &Delegation, mac_key: &[u8]) -> Result<(), AuthError> {
        let expected = Self::mint(token, mac_key)?;
        let handle_ok = constant_time_eq(&self.handle, &expected.handle);
        let mac_ok = constant_time_eq(&self.mac, &expected.mac);
        if handle_ok && mac_ok {
            Ok(())
        } else {
            Err(AuthError::InvalidSignature)
        }
    }

    /// Encodes the grant as 16 bytes.
    ///
    /// # Errors
    ///
    /// Returns an encoding error if the internal length check fails (unreachable).
    pub fn encode(&self) -> Result<[u8; E0_GRANT_HANDLE_LEN + E0_GRANT_MAC_LEN], AuthError> {
        let mut bytes = Vec::with_capacity(E0_GRANT_HANDLE_LEN + E0_GRANT_MAC_LEN);
        bytes.extend_from_slice(&self.handle);
        bytes.extend_from_slice(&self.mac);
        bytes
            .try_into()
            .map_err(|_| AuthError::InvalidEncoding("E0 grant encoding length mismatch"))
    }

    /// Decodes a 16-byte grant.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidEncoding`] if the input is not 16 bytes.
    pub fn decode(bytes: &[u8]) -> Result<Self, AuthError> {
        if bytes.len() != E0_GRANT_HANDLE_LEN + E0_GRANT_MAC_LEN {
            return Err(AuthError::InvalidEncoding("invalid E0 grant length"));
        }
        let mut reader = Reader::new(bytes);
        let handle: [u8; E0_GRANT_HANDLE_LEN] = reader
            .take(E0_GRANT_HANDLE_LEN)?
            .try_into()
            .map_err(|_| AuthError::InvalidEncoding("invalid E0 grant handle"))?;
        let mac: [u8; E0_GRANT_MAC_LEN] = reader
            .take(E0_GRANT_MAC_LEN)?
            .try_into()
            .map_err(|_| AuthError::InvalidEncoding("invalid E0 grant mac"))?;
        reader.finish()?;
        Ok(Self { handle, mac })
    }
}

/// Computes HMAC-SHA384.
fn hmac_sha384(key: &[u8], data: &[u8]) -> Result<[u8; 48], AuthError> {
    let block_key: [u8; SHA384_BLOCK_LEN] = if key.len() > SHA384_BLOCK_LEN {
        let hashed = sha384(key).map_err(|_| AuthError::CryptographicFailure)?;
        let mut block = [0_u8; SHA384_BLOCK_LEN];
        if let Some(slot) = block.get_mut(..hashed.len()) {
            slot.copy_from_slice(&hashed);
        }
        block
    } else {
        let mut block = [0_u8; SHA384_BLOCK_LEN];
        if let Some(slot) = block.get_mut(..key.len()) {
            slot.copy_from_slice(key);
        }
        block
    };
    let mut inner = Vec::with_capacity(SHA384_BLOCK_LEN.saturating_add(data.len()));
    inner.extend(block_key.iter().map(|b| b ^ 0x36));
    inner.extend_from_slice(data);
    let inner_hash = sha384(&inner).map_err(|_| AuthError::CryptographicFailure)?;
    let mut outer = Vec::with_capacity(SHA384_BLOCK_LEN.saturating_add(inner_hash.len()));
    outer.extend(block_key.iter().map(|b| b ^ 0x5c));
    outer.extend_from_slice(&inner_hash);
    sha384(&outer).map_err(|_| AuthError::CryptographicFailure)
}

/// Constant-time comparison of equal-length byte slices.
fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (a, b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

/// Encodes a delegation chain for E1 per-session carriage.
///
/// # Errors
///
/// Returns an error for empty/too-long chains or token encoding failure.
pub fn encode_e1_session_chain(chain: &[Delegation]) -> Result<Vec<u8>, AuthError> {
    if chain.is_empty() {
        return Err(AuthError::EmptyChain);
    }
    if chain.len() > MAX_CHAIN_LEN {
        return Err(AuthError::ChainTooDeep);
    }
    let mut out = Vec::new();
    out.push(1);
    let count =
        u16::try_from(chain.len()).map_err(|_| AuthError::InvalidEncoding("chain too long"))?;
    out.extend_from_slice(&count.to_be_bytes());
    for token in chain {
        put_bytes(&mut out, &token.encode()?)?;
    }
    Ok(out)
}

/// Decodes an E1 per-session delegation chain.
///
/// # Errors
///
/// Returns [`AuthError::InvalidEncoding`] for malformed or oversized input.
pub fn decode_e1_session_chain(bytes: &[u8]) -> Result<Vec<Delegation>, AuthError> {
    let mut reader = Reader::new(bytes);
    if reader.u8()? != 1 {
        return Err(AuthError::InvalidEncoding("unsupported E1 chain version"));
    }
    let count = usize::from(reader.u16()?);
    if count == 0 || count > MAX_CHAIN_LEN {
        return Err(AuthError::InvalidEncoding("invalid chain count"));
    }
    let mut chain = Vec::with_capacity(count);
    for _ in 0..count {
        chain.push(Delegation::decode(&reader.bytes()?)?);
    }
    reader.finish()?;
    Ok(chain)
}

/// Returns a token ID re-export helper for grant tests.
///
/// # Errors
///
/// Returns an error if the token cannot be encoded.
pub fn token_id(token: &Delegation) -> Result<TokenId, AuthError> {
    token.id()
}
