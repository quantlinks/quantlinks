// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Error types for `net-auth`.

use core::fmt;

/// Errors returned by capability, DID, lease, and revocation operations.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    /// A DID or did:key string was malformed or used the wrong multicodec.
    InvalidDid(&'static str),
    /// A token, invocation, bundle, or chain was malformed.
    InvalidEncoding(&'static str),
    /// A cryptographic signature failed verification.
    InvalidSignature,
    /// A token has no capabilities.
    EmptyCapabilities,
    /// A lease window was invalid.
    InvalidLease(&'static str),
    /// A token's not-before time is in the future.
    TokenNotYetValid,
    /// A token's not-after time has passed.
    TokenExpired,
    /// The time estimate is too uncertain to evaluate the lease safely.
    InsufficientTimeConfidence,
    /// A delegation chain exceeded the depth limit.
    ChainTooDeep,
    /// A delegation chain was empty.
    EmptyChain,
    /// The chain's first issuer is not the subject/resource owner.
    RootIssuerNotSubject,
    /// A proof pointer did not reference the preceding token.
    InvalidProofLink,
    /// The subject changed along the chain.
    SubjectChanged,
    /// A delegate attempted to broaden a capability.
    CapabilityExpansion(&'static str),
    /// A child lease extends outside its parent lease.
    LeaseExpansion,
    /// A token is missing a capability required by its parent.
    MissingCapability,
    /// A token was revoked in the active revocation epoch.
    Revoked,
    /// A revocation epoch bundle was signed by an untrusted issuer.
    UntrustedRevocationIssuer,
    /// A revocation epoch was older than or equal to the current epoch.
    RevocationReplay,
    /// A revocation bundle's lease/issued-at was outside the valid window.
    RevocationLeaseInvalid(&'static str),
    /// A capability carriage mode is not allowed for this envelope.
    EnvelopeNotAllowed(&'static str),
    /// A byte range was invalid.
    InvalidByteRange,
    /// The signing or cryptographic backend failed.
    CryptographicFailure,
    /// A required operation is not supported by the suite.
    UnsupportedOperation,
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDid(reason) => write!(f, "invalid DID: {reason}"),
            Self::InvalidEncoding(reason) => write!(f, "invalid encoding: {reason}"),
            Self::InvalidSignature => f.write_str("signature verification failed"),
            Self::EmptyCapabilities => f.write_str("token has no capabilities"),
            Self::InvalidLease(reason) => write!(f, "invalid lease: {reason}"),
            Self::TokenNotYetValid => f.write_str("token is not yet valid"),
            Self::TokenExpired => f.write_str("token has expired"),
            Self::InsufficientTimeConfidence => {
                f.write_str("time confidence insufficient for lease window")
            }
            Self::ChainTooDeep => f.write_str("delegation chain exceeds depth limit"),
            Self::EmptyChain => f.write_str("delegation chain is empty"),
            Self::RootIssuerNotSubject => {
                f.write_str("chain root issuer does not match resource subject")
            }
            Self::InvalidProofLink => f.write_str("proof link does not match preceding token"),
            Self::SubjectChanged => f.write_str("subject changed along delegation chain"),
            Self::CapabilityExpansion(reason) => write!(f, "capability expansion: {reason}"),
            Self::LeaseExpansion => f.write_str("child lease extends outside parent lease"),
            Self::MissingCapability => f.write_str("child capability has no parent grant"),
            Self::Revoked => f.write_str("token has been revoked"),
            Self::UntrustedRevocationIssuer => {
                f.write_str("revocation bundle issuer is not trusted")
            }
            Self::RevocationReplay => f.write_str("revocation bundle epoch is stale or replayed"),
            Self::RevocationLeaseInvalid(reason) => {
                write!(f, "revocation bundle time window invalid: {reason}")
            }
            Self::EnvelopeNotAllowed(reason) => {
                write!(f, "capability carriage not allowed: {reason}")
            }
            Self::InvalidByteRange => f.write_str("invalid blob byte range"),
            Self::CryptographicFailure => f.write_str("cryptographic backend failure"),
            Self::UnsupportedOperation => f.write_str("operation unsupported"),
        }
    }
}

impl core::error::Error for AuthError {}
