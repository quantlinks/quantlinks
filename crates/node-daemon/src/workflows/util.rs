// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Encoding, storage, and signing helpers shared by workflow features.

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use net_crypto::{Signature, SignatureKeyPair, VerifyingKey};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::DaemonError;

pub(crate) type WfResult<T> = Result<T, DaemonError>;

pub(crate) fn invalid(message: impl Into<String>) -> DaemonError {
    DaemonError::Config(message.into())
}

pub(crate) fn denied(message: impl Into<String>) -> DaemonError {
    DaemonError::PolicyRefused(message.into())
}

pub(crate) fn missing(message: impl Into<String>) -> DaemonError {
    DaemonError::Operation(message.into())
}

pub(crate) fn unavailable(message: impl Into<String>) -> DaemonError {
    DaemonError::Unsupported(message.into())
}

pub(crate) fn storage(message: impl Into<String>) -> DaemonError {
    DaemonError::Io(message.into())
}

pub(crate) fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    out
}

pub(crate) fn unhex(text: &str) -> WfResult<Vec<u8>> {
    let digit = |c: u8| match c {
        b'0'..=b'9' => Ok(c - b'0'),
        b'a'..=b'f' => Ok(c - b'a' + 10),
        b'A'..=b'F' => Ok(c - b'A' + 10),
        _ => Err(invalid("invalid hex")),
    };
    let raw = text.as_bytes();
    if !raw.len().is_multiple_of(2) {
        return Err(invalid("invalid hex"));
    }
    raw.chunks(2)
        .map(|pair| Ok((digit(pair[0])? << 4) | digit(pair[1])?))
        .collect()
}

pub(crate) fn is_hex(text: &str, len: usize) -> bool {
    text.len() == len && text.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

pub(crate) fn random<const N: usize>() -> WfResult<[u8; N]> {
    net_crypto::random_array::<N>().map_err(|_| storage("randomness unavailable"))
}

pub(crate) fn random_id() -> WfResult<String> {
    Ok(hex(&random::<16>()?))
}

pub(crate) fn digest(bytes: &[u8]) -> WfResult<[u8; 48]> {
    net_crypto::hash::sha384(bytes).map_err(|_| storage("hash unavailable"))
}

pub(crate) fn digest_hex(bytes: &[u8]) -> WfResult<String> {
    Ok(hex(&digest(bytes)?))
}

/// Normalizes a 32-hex mesh endpoint.
pub(crate) fn endpoint(text: &str) -> WfResult<String> {
    let value = text.trim().to_ascii_lowercase();
    if is_hex(&value, 32) {
        Ok(value)
    } else {
        Err(invalid("a 32-character peer endpoint is required"))
    }
}

/// Derives the mesh endpoint from a `did:key` identifier.
pub(crate) fn did_endpoint(value: &str) -> Option<String> {
    if !value.starts_with("did:key:") {
        return None;
    }
    let did = net_auth::DidKey::parse(value).ok()?;
    endpoint_of(did.verifying_key().as_bytes()).ok()
}

pub(crate) fn endpoint_of(public_key: &[u8]) -> WfResult<String> {
    net_mesh::EndpointId::from_public_key(public_key)
        .map(|id| id.to_string())
        .map_err(|_| invalid("invalid public key"))
}

/// Validates bounded single-line display text.
pub(crate) fn text(value: &str, max: usize, what: &str) -> WfResult<String> {
    let value = value.trim();
    if value.len() > max || value.chars().any(char::is_control) {
        return Err(invalid(format!("{what} is invalid or too long")));
    }
    Ok(value.to_owned())
}

pub(crate) fn parse<T: DeserializeOwned>(args: Value) -> WfResult<T> {
    serde_json::from_value(args).map_err(|error| invalid(format!("invalid arguments: {error}")))
}

pub(crate) fn to_value<T: Serialize>(value: &T) -> WfResult<Value> {
    serde_json::to_value(value).map_err(|_| storage("cannot encode result"))
}

pub(crate) fn arg<'a>(args: &'a Value, key: &str) -> WfResult<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| invalid(format!("{key} is required")))
}

pub(crate) fn opt_arg<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Writes a private file atomically and durably.
pub(crate) fn write_file(path: &Path, bytes: &[u8]) -> WfResult<()> {
    let fail = |error: std::io::Error| storage(format!("cannot write workflow state: {error}"));
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(fail)?;
    }
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{}.tmp", hex(&random::<4>()?)));
    let temp = std::path::PathBuf::from(name);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let written = options.open(&temp).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()
    });
    let result = written.and_then(|()| fs::rename(&temp, path));
    if result.is_err() {
        drop(fs::remove_file(&temp));
    }
    result.map_err(fail)
}

pub(crate) fn read_file(path: &Path, max: u64) -> WfResult<Option<Vec<u8>>> {
    match fs::metadata(path) {
        Ok(meta) if meta.len() > max => Err(storage("workflow state exceeds its limit")),
        Ok(_) => fs::read(path)
            .map(Some)
            .map_err(|error| storage(format!("cannot read workflow state: {error}"))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(storage(format!("cannot read workflow state: {error}"))),
    }
}

pub(crate) fn remove_file(path: &Path) {
    drop(fs::remove_file(path));
}

fn signing_input(domain: &str, body: &[u8]) -> Vec<u8> {
    let mut input = Vec::with_capacity(domain.len() + body.len() + 12);
    input.extend_from_slice(b"quantlinks.");
    input.extend_from_slice(domain.as_bytes());
    input.push(0);
    input.extend_from_slice(body);
    input
}

/// A domain-separated ML-DSA-87 signature over exact JSON bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Signed {
    pub(crate) key: String,
    pub(crate) body: String,
    pub(crate) signature: String,
}

impl Signed {
    pub(crate) fn sign<T: Serialize>(
        identity: &SignatureKeyPair,
        domain: &str,
        body: &T,
    ) -> WfResult<Self> {
        let body = serde_json::to_string(body).map_err(|_| storage("cannot encode record"))?;
        let signature = net_crypto::sign(
            identity.secret_key(),
            &signing_input(domain, body.as_bytes()),
        )
        .map_err(|_| storage("cannot sign record"))?;
        Ok(Self {
            key: hex(identity.public_key().as_bytes()),
            body,
            signature: hex(signature.as_bytes()),
        })
    }

    /// Verifies the signature and returns the signer's endpoint and the body.
    pub(crate) fn open<T: DeserializeOwned>(&self, domain: &str) -> WfResult<(String, T)> {
        let key = unhex(&self.key)?;
        let verifying = VerifyingKey::from_bytes(&key).map_err(|_| invalid("invalid key"))?;
        let signature = Signature::from_bytes(&unhex(&self.signature)?)
            .map_err(|_| invalid("invalid signature"))?;
        net_crypto::verify(
            &verifying,
            &signing_input(domain, self.body.as_bytes()),
            &signature,
        )
        .map_err(|_| denied("signature verification failed"))?;
        let body = serde_json::from_str(&self.body).map_err(|_| invalid("invalid record"))?;
        Ok((endpoint_of(&key)?, body))
    }
}
