// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Delegation tokens, token identifiers, and invocation bindings.

use alloc::string::String;

use net_crypto::hash::sha384;
use net_crypto::{Signature, SignatureKeyPair};

use crate::capability::{Capability, decode_capabilities, encode_capabilities};
use crate::codec::{Reader, put_bytes, put_str, put_u64};
use crate::did::DidKey;
use crate::error::AuthError;
use crate::time::{Lease, TimeConfidence};

/// Maximum delegation chain length (root plus leaves).
pub const MAX_CHAIN_LEN: usize = 8;
/// Token wire format version.
pub const TOKEN_VERSION: u8 = 1;
/// Domain separator for delegation token signatures.
const TOKEN_DOMAIN: &[u8] = b"quantlinks.ucan.delegation.v1";
/// Domain separator for invocation bindings.
const INVOCATION_DOMAIN: &[u8] = b"quantlinks.ucan.invocation.v1";
/// Token identifier length (SHA-384 digest).
pub const TOKEN_ID_LEN: usize = 48;
/// Invocation nonce length.
pub const INVOCATION_NONCE_LEN: usize = 16;

/// SHA-384 identifier of a delegation token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TokenId([u8; TOKEN_ID_LEN]);

impl TokenId {
    /// Constructs a token ID from raw digest bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; TOKEN_ID_LEN]) -> Self {
        Self(bytes)
    }

    /// Borrows the raw digest bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; TOKEN_ID_LEN] {
        &self.0
    }
}

/// A signed pq-ucan delegation token (linear proof chain model).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delegation {
    /// Wire format version.
    version: u8,
    /// Issuer principal.
    issuer: DidKey,
    /// Audience/delegate principal.
    audience: DidKey,
    /// Resource owner/subject principal.
    subject: DidKey,
    /// Capabilities granted (attenuated at every hop).
    capabilities: Vec<Capability>,
    /// Validity lease.
    lease: Lease,
    /// Parent token ID for attenuated delegations.
    parent: Option<TokenId>,
    /// Unique nonce preventing token replay/collision.
    nonce: [u8; INVOCATION_NONCE_LEN],
    /// Issuer signature over the canonical fields.
    signature: Signature,
}

/// Builds the signed payload for a delegation from pre-encoded DID strings.
#[allow(
    clippy::too_many_arguments,
    reason = "canonical payload builder mirrors the token fields"
)]
fn delegation_payload_with_dids(
    version: u8,
    issuer: &str,
    audience: &str,
    subject: &str,
    capabilities: &[Capability],
    lease: Lease,
    parent: Option<TokenId>,
    nonce: &[u8; INVOCATION_NONCE_LEN],
) -> Result<Vec<u8>, AuthError> {
    let mut payload = Vec::new();
    payload.extend_from_slice(TOKEN_DOMAIN);
    payload.push(version);
    put_str(&mut payload, issuer)?;
    put_str(&mut payload, audience)?;
    put_str(&mut payload, subject)?;
    encode_capabilities(&mut payload, capabilities)?;
    match lease.not_before() {
        Some(start) => {
            payload.push(1);
            put_u64(&mut payload, start);
        }
        None => payload.push(0),
    }
    put_u64(&mut payload, lease.not_after());
    match parent {
        Some(id) => {
            payload.push(1);
            payload.extend_from_slice(id.as_bytes());
        }
        None => payload.push(0),
    }
    payload.extend_from_slice(nonce);
    Ok(payload)
}

/// Canonical DID strings used to sign and identify a delegation.
struct DelegationDids {
    /// Issuer DID string.
    issuer: String,
    /// Audience DID string.
    audience: String,
    /// Subject DID string.
    subject: String,
}

impl DelegationDids {
    /// Encodes all three principal DIDs once.
    fn from_token(token: &Delegation) -> Self {
        Self {
            issuer: token.issuer.to_did_string(),
            audience: token.audience.to_did_string(),
            subject: token.subject.to_did_string(),
        }
    }
}

/// Appends canonical token bytes using pre-encoded DID strings.
#[allow(
    clippy::too_many_arguments,
    reason = "canonical token encoder mirrors the signed token fields"
)]
fn encode_token_into_with_dids(
    out: &mut Vec<u8>,
    version: u8,
    dids: &DelegationDids,
    capabilities: &[Capability],
    lease: Lease,
    parent: Option<TokenId>,
    nonce: &[u8; INVOCATION_NONCE_LEN],
    signature: &Signature,
) -> Result<(), AuthError> {
    out.push(version);
    put_str(out, &dids.issuer)?;
    put_str(out, &dids.audience)?;
    put_str(out, &dids.subject)?;
    encode_capabilities(out, capabilities)?;
    match lease.not_before() {
        Some(start) => {
            out.push(1);
            put_u64(out, start);
        }
        None => out.push(0),
    }
    put_u64(out, lease.not_after());
    match parent {
        Some(id) => {
            out.push(1);
            out.extend_from_slice(id.as_bytes());
        }
        None => out.push(0),
    }
    out.extend_from_slice(nonce);
    put_bytes(out, signature.as_bytes())?;
    Ok(())
}

impl Delegation {
    /// Issues a delegation token with a system-generated nonce.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid capabilities/lease or if signing fails.
    pub fn issue(
        issuer_key: &SignatureKeyPair,
        audience: DidKey,
        subject: DidKey,
        capabilities: Vec<Capability>,
        lease: Lease,
        parent: Option<TokenId>,
    ) -> Result<Self, AuthError> {
        let nonce = net_crypto::random_array::<INVOCATION_NONCE_LEN>()
            .map_err(|_| AuthError::CryptographicFailure)?;
        Self::issue_with_nonce(
            issuer_key,
            audience,
            subject,
            capabilities,
            lease,
            parent,
            nonce,
        )
    }

    /// Issues a delegation token with a caller-supplied nonce.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid capabilities/lease or if signing fails.
    pub fn issue_with_nonce(
        issuer_key: &SignatureKeyPair,
        audience: DidKey,
        subject: DidKey,
        capabilities: Vec<Capability>,
        lease: Lease,
        parent: Option<TokenId>,
        nonce: [u8; INVOCATION_NONCE_LEN],
    ) -> Result<Self, AuthError> {
        if capabilities.is_empty() {
            return Err(AuthError::EmptyCapabilities);
        }
        if capabilities.len() > 64 {
            return Err(AuthError::InvalidEncoding("too many capabilities"));
        }
        for capability in &capabilities {
            capability.validate()?;
        }
        let issuer = DidKey::from_verifying_key(issuer_key.public_key().clone());
        let dids = DelegationDids {
            issuer: issuer.to_did_string(),
            audience: audience.to_did_string(),
            subject: subject.to_did_string(),
        };
        let payload = delegation_payload_with_dids(
            TOKEN_VERSION,
            &dids.issuer,
            &dids.audience,
            &dids.subject,
            &capabilities,
            lease,
            parent,
            &nonce,
        )?;
        let signature = net_crypto::sign(issuer_key.secret_key(), &payload)
            .map_err(|_| AuthError::CryptographicFailure)?;
        Ok(Self {
            version: TOKEN_VERSION,
            issuer,
            audience,
            subject,
            capabilities,
            lease,
            parent,
            nonce,
            signature,
        })
    }

    /// Attenuates this token into a child token held by a sub-delegate.
    ///
    /// # Errors
    ///
    /// Returns an error if `issuer_key` does not match this token's audience,
    /// the child lease/capabilities expand authority, or signing fails.
    pub fn attenuate(
        &self,
        issuer_key: &SignatureKeyPair,
        audience: DidKey,
        capabilities: Vec<Capability>,
        lease: Lease,
    ) -> Result<Self, AuthError> {
        if issuer_key.public_key() != self.audience.verifying_key() {
            return Err(AuthError::InvalidProofLink);
        }
        if !self.lease.contains(&lease) {
            return Err(AuthError::LeaseExpansion);
        }
        crate::capability::verify_attenuation(&self.capabilities, &capabilities)?;
        Self::issue(
            issuer_key,
            audience,
            self.subject.clone(),
            capabilities,
            lease,
            Some(self.id()?),
        )
    }

    /// Returns the token wire version.
    #[must_use]
    pub const fn version(&self) -> u8 {
        self.version
    }

    /// Returns the issuer principal.
    #[must_use]
    pub const fn issuer(&self) -> &DidKey {
        &self.issuer
    }

    /// Returns the audience/delegate principal.
    #[must_use]
    pub const fn audience(&self) -> &DidKey {
        &self.audience
    }

    /// Returns the subject/resource owner principal.
    #[must_use]
    pub const fn subject(&self) -> &DidKey {
        &self.subject
    }

    /// Returns the granted capabilities.
    #[must_use]
    pub fn capabilities(&self) -> &[Capability] {
        &self.capabilities
    }

    /// Returns the validity lease.
    #[must_use]
    pub const fn lease(&self) -> Lease {
        self.lease
    }

    /// Returns the parent token ID, if any.
    #[must_use]
    pub const fn parent(&self) -> Option<TokenId> {
        self.parent
    }

    /// Returns the token nonce.
    #[must_use]
    pub const fn nonce(&self) -> &[u8; INVOCATION_NONCE_LEN] {
        &self.nonce
    }

    /// Verifies the issuer's signature over the token.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidSignature`] if verification fails.
    pub fn verify_signature(&self) -> Result<(), AuthError> {
        if self.version != TOKEN_VERSION {
            return Err(AuthError::InvalidEncoding("unsupported token version"));
        }
        let dids = DelegationDids::from_token(self);
        let payload = delegation_payload_with_dids(
            self.version,
            &dids.issuer,
            &dids.audience,
            &dids.subject,
            &self.capabilities,
            self.lease,
            self.parent,
            &self.nonce,
        )?;
        net_crypto::verify(self.issuer.verifying_key(), &payload, &self.signature)
            .map_err(|_| AuthError::InvalidSignature)
    }

    /// Verifies the signature and computes the token identifier with one
    /// canonical encoding pass.
    ///
    /// # Errors
    ///
    /// Returns signature, version, or encoding errors.
    pub fn verify_signature_with_id(&self) -> Result<TokenId, AuthError> {
        if self.version != TOKEN_VERSION {
            return Err(AuthError::InvalidEncoding("unsupported token version"));
        }
        let dids = DelegationDids::from_token(self);
        let payload = delegation_payload_with_dids(
            self.version,
            &dids.issuer,
            &dids.audience,
            &dids.subject,
            &self.capabilities,
            self.lease,
            self.parent,
            &self.nonce,
        )?;
        net_crypto::verify(self.issuer.verifying_key(), &payload, &self.signature)
            .map_err(|_| AuthError::InvalidSignature)?;
        let mut out = Vec::new();
        encode_token_into_with_dids(
            &mut out,
            self.version,
            &dids,
            &self.capabilities,
            self.lease,
            self.parent,
            &self.nonce,
            &self.signature,
        )?;
        let digest = sha384(&out).map_err(|_| AuthError::CryptographicFailure)?;
        Ok(TokenId::from_bytes(digest))
    }

    /// Computes the token's SHA-384 identifier.
    ///
    /// # Errors
    ///
    /// Returns an encoding error if the token cannot be encoded.
    pub fn id(&self) -> Result<TokenId, AuthError> {
        let dids = DelegationDids::from_token(self);
        let mut out = Vec::new();
        encode_token_into_with_dids(
            &mut out,
            self.version,
            &dids,
            &self.capabilities,
            self.lease,
            self.parent,
            &self.nonce,
            &self.signature,
        )?;
        let digest = sha384(&out).map_err(|_| AuthError::CryptographicFailure)?;
        Ok(TokenId::from_bytes(digest))
    }

    /// Encodes the token canonically.
    ///
    /// # Errors
    ///
    /// Returns an encoding error for oversized fields.
    pub fn encode(&self) -> Result<Vec<u8>, AuthError> {
        let mut out = Vec::new();
        self.encode_into(&mut out)?;
        Ok(out)
    }

    /// Appends the canonical token encoding to `out`.
    fn encode_into(&self, out: &mut Vec<u8>) -> Result<(), AuthError> {
        let dids = DelegationDids::from_token(self);
        encode_token_into_with_dids(
            out,
            self.version,
            &dids,
            &self.capabilities,
            self.lease,
            self.parent,
            &self.nonce,
            &self.signature,
        )
    }

    /// Decodes and structurally validates a token.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidEncoding`] or [`AuthError::InvalidLease`] for
    /// malformed bytes.
    pub fn decode(bytes: &[u8]) -> Result<Self, AuthError> {
        let mut reader = Reader::new(bytes);
        let version = reader.u8()?;
        if version != TOKEN_VERSION {
            return Err(AuthError::InvalidEncoding("unsupported token version"));
        }
        let issuer = DidKey::parse(&reader.string()?)?;
        let audience = DidKey::parse(&reader.string()?)?;
        let subject = DidKey::parse(&reader.string()?)?;
        let capabilities = decode_capabilities(&mut reader)?;
        if capabilities.len() > 64 {
            return Err(AuthError::InvalidEncoding("too many capabilities"));
        }
        let not_before = match reader.u8()? {
            0 => None,
            1 => Some(reader.u64()?),
            _ => return Err(AuthError::InvalidEncoding("invalid lease flag")),
        };
        let not_after = reader.u64()?;
        let lease = Lease::new(not_before, not_after)?;
        let parent = match reader.u8()? {
            0 => None,
            1 => {
                let raw: [u8; TOKEN_ID_LEN] = reader
                    .take(TOKEN_ID_LEN)?
                    .try_into()
                    .map_err(|_| AuthError::InvalidEncoding("truncated parent id"))?;
                Some(TokenId::from_bytes(raw))
            }
            _ => return Err(AuthError::InvalidEncoding("invalid parent flag")),
        };
        let nonce: [u8; INVOCATION_NONCE_LEN] = reader
            .take(INVOCATION_NONCE_LEN)?
            .try_into()
            .map_err(|_| AuthError::InvalidEncoding("truncated nonce"))?;
        let signature = Signature::from_bytes(&reader.bytes()?)
            .map_err(|_| AuthError::InvalidEncoding("invalid signature encoding"))?;
        reader.finish()?;
        Ok(Self {
            version,
            issuer,
            audience,
            subject,
            capabilities,
            lease,
            parent,
            nonce,
            signature,
        })
    }
}

/// Computes the SHA-384 digest of encoded E1 session chain bytes.
///
/// # Errors
///
/// Returns [`AuthError::CryptographicFailure`] if hashing fails.
pub fn session_chain_digest(bytes: &[u8]) -> Result<[u8; 48], AuthError> {
    sha384(bytes).map_err(|_| AuthError::CryptographicFailure)
}

/// Builds the signed payload for an invocation binding.
fn invocation_payload(
    token_id: TokenId,
    capability: &Capability,
    session_binding: &[u8; 48],
    lease: Lease,
    invoker: &DidKey,
    nonce: &[u8; INVOCATION_NONCE_LEN],
) -> Result<Vec<u8>, AuthError> {
    let mut payload = Vec::new();
    payload.extend_from_slice(INVOCATION_DOMAIN);
    payload.extend_from_slice(token_id.as_bytes());
    capability.encode(&mut payload)?;
    payload.extend_from_slice(session_binding);
    match lease.not_before() {
        Some(start) => {
            payload.push(1);
            put_u64(&mut payload, start);
        }
        None => payload.push(0),
    }
    put_u64(&mut payload, lease.not_after());
    put_str(&mut payload, &invoker.to_did_string())?;
    payload.extend_from_slice(nonce);
    Ok(payload)
}

/// Capability invocation bound to a session transcript/TLS exporter hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvocationBinding {
    /// Delegation leaf token ID used by this invocation.
    token_id: TokenId,
    /// Invoked capability (must be attenuated by the leaf token).
    capability: Capability,
    /// SHA-384 hash of the session TLS exporter/control-stream transcript.
    session_binding: [u8; 48],
    /// Invocation validity lease.
    lease: Lease,
    /// Invoking principal (the leaf token audience).
    invoker: DidKey,
    /// Invocation nonce.
    nonce: [u8; INVOCATION_NONCE_LEN],
    /// Invoker signature over the binding.
    signature: Signature,
}

impl InvocationBinding {
    /// Creates and signs an invocation bound to a session exporter hash.
    ///
    /// # Errors
    ///
    /// Returns an error if the invoker is not the leaf audience, the capability
    /// expands the leaf grant, or signing fails.
    pub fn sign(
        leaf: &Delegation,
        invoker_key: &SignatureKeyPair,
        capability: Capability,
        session_binding: [u8; 48],
        lease: Lease,
    ) -> Result<Self, AuthError> {
        let nonce = net_crypto::random_array::<INVOCATION_NONCE_LEN>()
            .map_err(|_| AuthError::CryptographicFailure)?;
        if invoker_key.public_key() != leaf.audience().verifying_key() {
            return Err(AuthError::InvalidProofLink);
        }
        capability.validate()?;
        crate::capability::verify_attenuation(
            leaf.capabilities(),
            core::slice::from_ref(&capability),
        )?;
        if !leaf.lease().contains(&lease) {
            return Err(AuthError::LeaseExpansion);
        }
        let token_id = leaf.id()?;
        let invoker = DidKey::from_verifying_key(invoker_key.public_key().clone());
        let payload = invocation_payload(
            token_id,
            &capability,
            &session_binding,
            lease,
            &invoker,
            &nonce,
        )?;
        let signature = net_crypto::sign(invoker_key.secret_key(), &payload)
            .map_err(|_| AuthError::CryptographicFailure)?;
        Ok(Self {
            token_id,
            capability,
            session_binding,
            lease,
            invoker,
            nonce,
            signature,
        })
    }

    /// Returns the referenced leaf token ID.
    #[must_use]
    pub const fn token_id(&self) -> TokenId {
        self.token_id
    }

    /// Returns the invoked capability.
    #[must_use]
    pub const fn capability(&self) -> &Capability {
        &self.capability
    }

    /// Returns the session exporter/transcript hash.
    #[must_use]
    pub const fn session_binding(&self) -> &[u8; 48] {
        &self.session_binding
    }

    /// Returns the invocation lease.
    #[must_use]
    pub const fn lease(&self) -> Lease {
        self.lease
    }

    /// Returns the invoking principal.
    #[must_use]
    pub const fn invoker(&self) -> &DidKey {
        &self.invoker
    }

    /// Verifies the invocation against the leaf delegation, session binding,
    /// and lease time confidence.
    ///
    /// # Errors
    ///
    /// Returns signature, binding, attenuation, lease, or time-confidence errors.
    pub fn verify(
        &self,
        leaf: &Delegation,
        expected_session_binding: &[u8; 48],
        time: &TimeConfidence,
    ) -> Result<(), AuthError> {
        leaf.verify_signature()?;
        leaf.lease().check_time(time)?;
        if self.token_id != leaf.id()? {
            return Err(AuthError::InvalidProofLink);
        }
        if self.invoker != *leaf.audience() {
            return Err(AuthError::InvalidProofLink);
        }
        self.capability.validate()?;
        crate::capability::verify_attenuation(
            leaf.capabilities(),
            core::slice::from_ref(&self.capability),
        )?;
        if !leaf.lease().contains(&self.lease) {
            return Err(AuthError::LeaseExpansion);
        }
        if self.session_binding != *expected_session_binding {
            return Err(AuthError::InvalidProofLink);
        }
        self.lease.check_time(time)?;
        let payload = invocation_payload(
            self.token_id,
            &self.capability,
            &self.session_binding,
            self.lease,
            &self.invoker,
            &self.nonce,
        )?;
        net_crypto::verify(self.invoker.verifying_key(), &payload, &self.signature)
            .map_err(|_| AuthError::InvalidSignature)
    }

    /// Encodes the invocation binding canonically.
    ///
    /// # Errors
    ///
    /// Returns an encoding error for oversized fields.
    pub fn encode(&self) -> Result<Vec<u8>, AuthError> {
        let mut out = Vec::new();
        out.extend_from_slice(self.token_id.as_bytes());
        self.capability.encode(&mut out)?;
        out.extend_from_slice(&self.session_binding);
        match self.lease.not_before() {
            Some(start) => {
                out.push(1);
                put_u64(&mut out, start);
            }
            None => out.push(0),
        }
        put_u64(&mut out, self.lease.not_after());
        put_str(&mut out, &self.invoker.to_did_string())?;
        out.extend_from_slice(&self.nonce);
        put_bytes(&mut out, self.signature.as_bytes())?;
        Ok(out)
    }

    /// Decodes an invocation binding.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidEncoding`] for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, AuthError> {
        let mut reader = Reader::new(bytes);
        let token_id: [u8; TOKEN_ID_LEN] = reader
            .take(TOKEN_ID_LEN)?
            .try_into()
            .map_err(|_| AuthError::InvalidEncoding("truncated token id"))?;
        let capability = Capability::decode(&mut reader)?;
        let session_binding: [u8; 48] = reader
            .take(48)?
            .try_into()
            .map_err(|_| AuthError::InvalidEncoding("truncated session binding"))?;
        let not_before = match reader.u8()? {
            0 => None,
            1 => Some(reader.u64()?),
            _ => return Err(AuthError::InvalidEncoding("invalid lease flag")),
        };
        let not_after = reader.u64()?;
        let lease = Lease::new(not_before, not_after)?;
        let invoker = DidKey::parse(&reader.string()?)?;
        let nonce: [u8; INVOCATION_NONCE_LEN] = reader
            .take(INVOCATION_NONCE_LEN)?
            .try_into()
            .map_err(|_| AuthError::InvalidEncoding("truncated nonce"))?;
        let signature = Signature::from_bytes(&reader.bytes()?)
            .map_err(|_| AuthError::InvalidEncoding("invalid signature encoding"))?;
        reader.finish()?;
        Ok(Self {
            token_id: TokenId::from_bytes(token_id),
            capability,
            session_binding,
            lease,
            invoker,
            nonce,
            signature,
        })
    }
}
