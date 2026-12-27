// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Error types for `net-crypto`.

use core::fmt;

/// Errors returned by cryptographic and framing operations.
///
/// Errors never contain secret material and are safe to log.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// A key had an unexpected length.
    InvalidKeyLength {
        /// Required length in bytes.
        expected: usize,
        /// Supplied length in bytes.
        actual: usize,
    },
    /// A nonce had an unexpected length.
    InvalidNonceLength {
        /// Required length in bytes.
        expected: usize,
        /// Supplied length in bytes.
        actual: usize,
    },
    /// A sealed ciphertext was too short to contain a nonce and tag.
    InvalidCiphertextLength {
        /// Minimum required length in bytes.
        minimum: usize,
        /// Supplied length in bytes.
        actual: usize,
    },
    /// A seed had an unexpected length.
    InvalidSeedLength {
        /// Required length in bytes.
        expected: usize,
        /// Supplied length in bytes.
        actual: usize,
    },
    /// A signature had an unexpected length.
    InvalidSignatureLength {
        /// Required length in bytes.
        expected: usize,
        /// Supplied length in bytes.
        actual: usize,
    },
    /// A public or private key was rejected by the backend.
    KeyRejected,
    /// A binary object was malformed.
    InvalidEncoding(&'static str),
    /// The suite identifier is not in the registry.
    UnsupportedSuite(u16),
    /// The suite does not support the requested operation.
    UnsupportedOperation,
    /// The object kind tag is not recognized.
    UnknownObjectKind(u8),
    /// A wire object exceeded the maximum accepted length.
    PayloadTooLarge {
        /// Maximum accepted length in bytes.
        maximum: usize,
        /// Supplied length in bytes.
        actual: usize,
    },
    /// Authenticated decryption failed.
    AuthenticationFailed,
    /// The cryptographic backend reported a failure.
    CryptographicFailure,
    /// No offered suite satisfied the policy.
    NoCommonSuite,
    /// A suite policy was invalid.
    InvalidSuitePolicy(&'static str),
    /// Requested HKDF output exceeds the SHA-384 limit.
    HkdfOutputTooLong {
        /// Requested output length in bytes.
        requested: usize,
        /// Maximum output length in bytes.
        maximum: usize,
    },
    /// The TLS provider could not be configured as required.
    TlsConfiguration(&'static str),
    /// A DID document failed validation.
    InvalidIdentityDocument(&'static str),
    /// A successor/rotation chain failed validation.
    InvalidRotationChain(&'static str),
    /// A recovery share or threshold configuration was invalid.
    InvalidRecovery(&'static str),
    /// The signing worker pool is closed or failed.
    WorkerPoolClosed,
    /// Worker pool configuration was invalid.
    InvalidWorkerPool(&'static str),
    /// A secret length was invalid.
    InvalidSecretLength {
        /// Required length in bytes.
        expected: usize,
        /// Supplied length in bytes.
        actual: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidKeyLength { expected, actual } => {
                write!(
                    f,
                    "invalid key length: expected {expected} bytes, got {actual}"
                )
            }
            Self::InvalidNonceLength { expected, actual } => {
                write!(
                    f,
                    "invalid nonce length: expected {expected} bytes, got {actual}"
                )
            }
            Self::InvalidCiphertextLength { minimum, actual } => {
                write!(
                    f,
                    "invalid ciphertext length: need at least {minimum} bytes, got {actual}"
                )
            }
            Self::InvalidSeedLength { expected, actual } => {
                write!(
                    f,
                    "invalid seed length: expected {expected} bytes, got {actual}"
                )
            }
            Self::InvalidSignatureLength { expected, actual } => {
                write!(
                    f,
                    "invalid signature length: expected {expected} bytes, got {actual}"
                )
            }
            Self::KeyRejected => f.write_str("key rejected by cryptographic backend"),
            Self::InvalidEncoding(reason) => write!(f, "invalid encoding: {reason}"),
            Self::UnsupportedSuite(id) => write!(f, "unsupported suite id {id}"),
            Self::UnsupportedOperation => f.write_str("operation unsupported by suite"),
            Self::UnknownObjectKind(kind) => write!(f, "unknown object kind {kind}"),
            Self::PayloadTooLarge { maximum, actual } => {
                write!(
                    f,
                    "payload too large: maximum {maximum} bytes, got {actual}"
                )
            }
            Self::AuthenticationFailed => f.write_str("authentication failed"),
            Self::CryptographicFailure => f.write_str("cryptographic backend failure"),
            Self::NoCommonSuite => f.write_str("no common suite above the policy floor"),
            Self::InvalidSuitePolicy(reason) => write!(f, "invalid suite policy: {reason}"),
            Self::HkdfOutputTooLong { requested, maximum } => {
                write!(
                    f,
                    "HKDF output too long: requested {requested}, maximum {maximum}"
                )
            }
            Self::TlsConfiguration(reason) => write!(f, "TLS configuration error: {reason}"),
            Self::InvalidIdentityDocument(reason) => {
                write!(f, "invalid identity document: {reason}")
            }
            Self::InvalidRotationChain(reason) => write!(f, "invalid rotation chain: {reason}"),
            Self::InvalidRecovery(reason) => write!(f, "invalid recovery material: {reason}"),
            Self::WorkerPoolClosed => f.write_str("signing worker pool is closed"),
            Self::InvalidWorkerPool(reason) => write!(f, "invalid worker pool: {reason}"),
            Self::InvalidSecretLength { expected, actual } => {
                write!(
                    f,
                    "invalid secret length: expected {expected} bytes, got {actual}"
                )
            }
        }
    }
}

impl core::error::Error for Error {}
