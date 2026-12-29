// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Independent client for the quantlinks access protocol.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::format_collect,
    clippy::suspicious_operation_groupings,
    clippy::redundant_pub_crate,
    clippy::arbitrary_source_item_ordering,
    clippy::multiple_crate_versions,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::missing_docs_in_private_items,
    clippy::missing_const_for_fn,
    clippy::needless_pass_by_value,
    clippy::option_if_let_else,
    clippy::needless_pass_by_ref_mut,
    clippy::must_use_candidate,
    clippy::used_underscore_binding,
    clippy::shadow_reuse,
    clippy::shadow_unrelated,
    clippy::too_many_lines,
    clippy::unnested_or_patterns,
    clippy::std_instead_of_core,
    clippy::std_instead_of_alloc,
    clippy::large_enum_variant,
    clippy::missing_errors_doc,
    clippy::doc_markdown,
    clippy::too_many_arguments,
    clippy::redundant_closure_for_method_calls,
    clippy::type_complexity,
    clippy::significant_drop_tightening,
    clippy::manual_let_else,
    clippy::needless_continue,
    clippy::too_long_first_doc_paragraph,
    clippy::items_after_statements,
    clippy::struct_excessive_bools,
    clippy::similar_names,
    clippy::many_single_char_names,
    clippy::unused_self,
    clippy::single_match_else,
    clippy::map_unwrap_or,
    clippy::missing_panics_doc,
    clippy::match_same_arms,
    clippy::implicit_clone,
    clippy::redundant_closure,
    clippy::uninlined_format_args,
    clippy::cloned_instead_of_copied,
    clippy::match_wildcard_for_single_variants,
    clippy::needless_collect,
    clippy::if_not_else,
    clippy::manual_assert,
    clippy::str_to_string,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::integer_division,
    clippy::integer_division_remainder_used,
    clippy::shadow_same,
    clippy::wildcard_imports,
    clippy::struct_field_names,
    unused_qualifications,
    reason = "conformance client favors plain protocol code; indices are checked against bounded in-memory inputs"
)]

mod codec;
pub mod content;
mod governance;
mod protocol;
mod relay;
#[cfg(unix)]
pub mod scenario;
#[cfg(unix)]
pub mod session;
pub mod vectors;

use std::sync::OnceLock;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::Value;

pub use codec::Schema;

/// Why an input or peer message was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused(pub String);

impl core::fmt::Display for Refused {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.0)
    }
}

impl core::error::Error for Refused {}

impl From<net_crypto::Error> for Refused {
    fn from(error: net_crypto::Error) -> Self {
        Self(error.to_string())
    }
}
impl From<serde_json::Error> for Refused {
    fn from(error: serde_json::Error) -> Self {
        Self(error.to_string())
    }
}
impl From<std::io::Error> for Refused {
    fn from(error: std::io::Error) -> Self {
        Self(error.to_string())
    }
}

/// Result of a conformance operation.
pub type Outcome<T> = Result<T, Refused>;

pub(crate) fn refuse<T>(why: &str) -> Outcome<T> {
    Err(Refused(why.to_owned()))
}

pub(crate) fn ensure(condition: bool, why: &str) -> Outcome<()> {
    if condition { Ok(()) } else { refuse(why) }
}

/// The published access schema.
pub fn schema() -> &'static Schema {
    static SCHEMA: OnceLock<Schema> = OnceLock::new();
    SCHEMA.get_or_init(|| Schema::parse(include_str!("../../../docs/access-schema.json")))
}

const NULL: Value = Value::Null;

pub(crate) fn at<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap_or(&NULL)
}
pub(crate) fn text<'a>(value: &'a Value, key: &str) -> Outcome<&'a str> {
    string(at(value, key))
}
pub(crate) fn string(value: &Value) -> Outcome<&str> {
    value
        .as_str()
        .ok_or_else(|| Refused("expected text".into()))
}
pub(crate) fn num(value: &Value, key: &str) -> Outcome<u64> {
    at(value, key)
        .as_u64()
        .ok_or_else(|| Refused(format!("{key} is not a number")))
}
pub(crate) fn flag(value: &Value, key: &str) -> Outcome<bool> {
    at(value, key)
        .as_bool()
        .ok_or_else(|| Refused(format!("{key} is not a boolean")))
}
pub(crate) fn list(value: &Value) -> Outcome<&[Value]> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| Refused("expected a list".into()))
}

/// Lowercase hexadecimal.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn is_hex(text: &str) -> bool {
    text.bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Decodes lowercase hexadecimal.
pub fn unhex(text: &str) -> Outcome<Vec<u8>> {
    ensure(text.len().is_multiple_of(2) && is_hex(text), "bad hex")?;
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            u8::from_str_radix(core::str::from_utf8(pair).unwrap_or("x"), 16)
                .map_err(|_| Refused("bad hex".into()))
        })
        .collect()
}

pub(crate) fn fixed<const N: usize>(bytes: &[u8]) -> Outcome<[u8; N]> {
    bytes
        .try_into()
        .map_err(|_| Refused(format!("expected {N} bytes")))
}

pub(crate) fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}
pub(crate) fn unb64(text: &str) -> Outcome<Vec<u8>> {
    let decoded = URL_SAFE_NO_PAD
        .decode(text)
        .map_err(|_| Refused("bad base64url".into()))?;
    ensure(b64(&decoded) == text, "non-canonical base64url")?;
    Ok(decoded)
}

/// Reads bytes written either as base64url or as a list of numbers.
pub(crate) fn raw(value: &Value) -> Outcome<Vec<u8>> {
    if let Some(text) = value.as_str() {
        return unb64(text);
    }
    list(value)?
        .iter()
        .map(|v| {
            v.as_u64()
                .and_then(|n| u8::try_from(n).ok())
                .ok_or_else(|| Refused("bad byte".into()))
        })
        .collect()
}

pub(crate) fn digest(bytes: &[u8]) -> Outcome<[u8; 48]> {
    Ok(net_crypto::hash::sha384(bytes)?)
}
pub(crate) fn digest_hex(bytes: &[u8]) -> Outcome<String> {
    Ok(hex(&digest(bytes)?))
}

/// A registered domain separator and its terminating zero byte.
pub(crate) fn domain(name: &str) -> Vec<u8> {
    let mut out = b"quantlinks.".to_vec();
    out.extend(name.as_bytes());
    out.push(0);
    out
}

pub(crate) fn prefixed(name: &str, body: &[u8]) -> Vec<u8> {
    let mut out = domain(name);
    out.extend(body);
    out
}

/// Domain followed by the canonical encoding of a named type.
pub(crate) fn signed(name: &str, kind: &str, value: &Value) -> Outcome<Vec<u8>> {
    Ok(prefixed(name, schema().encode(kind, value)?.as_bytes()))
}

/// Domain followed by a compact JSON array.
pub(crate) fn signed_tuple(name: &str, parts: &[String]) -> Vec<u8> {
    prefixed(name, format!("[{}]", parts.join(",")).as_bytes())
}

pub(crate) fn plain(value: &Value) -> String {
    value.to_string()
}

pub(crate) fn verify(key: &[u8], message: &[u8], signature: &[u8]) -> Outcome<()> {
    Ok(net_crypto::verify(
        &net_crypto::VerifyingKey::from_bytes(key)?,
        message,
        &net_crypto::Signature::from_bytes(signature)?,
    )?)
}

pub(crate) fn u32_at(bytes: &[u8], offset: usize) -> Outcome<u32> {
    let slice = bytes.get(offset..offset + 4).unwrap_or_default();
    Ok(u32::from_be_bytes(fixed(slice)?))
}

/// An ML-DSA-87 signing identity.
pub struct Signer(net_crypto::SignatureKeyPair);

impl core::fmt::Display for Signer {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.identifier().unwrap_or_default())
    }
}

impl core::fmt::Debug for Signer {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Signer(..)")
    }
}

impl Signer {
    /// Creates a fresh identity.
    pub fn generate() -> Outcome<Self> {
        Ok(Self(net_crypto::generate_identity()?))
    }

    /// Public key bytes.
    #[must_use]
    pub fn public(&self) -> &[u8] {
        self.0.public_key().as_bytes()
    }

    /// Public identifier: the SHA-384 of the public key in hex.
    pub fn identifier(&self) -> Outcome<String> {
        digest_hex(self.public())
    }

    pub(crate) fn sign(&self, message: &[u8]) -> Outcome<Vec<u8>> {
        Ok(net_crypto::sign(self.0.secret_key(), message)?
            .as_bytes()
            .to_vec())
    }
}

pub(crate) fn field(value: &Value, key: &str) -> Outcome<Vec<u8>> {
    raw(at(value, key))
}
pub(crate) fn hexed(value: &Value, key: &str) -> Outcome<Vec<u8>> {
    unhex(text(value, key)?)
}
pub(crate) fn typed(kind: &str, value: &Value, key: &str) -> Outcome<Value> {
    schema().normalize(kind, value.get(key).unwrap_or(&NULL))
}
pub(crate) fn optional(value: &Value, key: &str) -> Outcome<Option<Vec<u8>>> {
    match at(value, key) {
        Value::Null => Ok(None),
        other => {
            let bytes = unhex(string(other)?)?;
            fixed::<48>(&bytes)?;
            Ok(Some(bytes))
        }
    }
}
