// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! End-to-end protection between the two applications of a stream.
//!
//! The caller sends an ephemeral ML-KEM key signed with its application key
//! and naming the host it expects. The host answers with an encapsulation
//! signed over the whole transcript. The caller then proves possession of
//! the derived keys before the host treats the stream as live. Every record
//! after that binds the transcript and its position in one direction.

use net_crypto::aead::open_record;
use net_crypto::{
    AeadKey, AwsLcProvider, KemCiphertext, KemKeyPair, KemPublicKey, Provider, Suite,
};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::{Established, RelayLimits, ServiceType, invalid, malformed};
use crate::content::{SEALED_OVERHEAD, seal_with_key};
use crate::error::AccessError;
use crate::key::{KeyPair, PublicKey, SignatureBytes, verify_signature};
use crate::wire::decode_canonical;

const VERSION: u8 = 1;
const HELLO_DOMAIN: &[u8] = b"quantlinks.access.relay-hello.v1\0";
const REPLY_DOMAIN: &[u8] = b"quantlinks.access.relay-reply.v1\0";
const RECORD_DOMAIN: &[u8] = b"quantlinks.access.relay-record.v1\0";
const SIGNATURE: usize = net_crypto::suite::ML_DSA_87_SIGNATURE_LEN;
/// Largest encoded handshake message.
pub const MAX_HANDSHAKE: usize = 24 * 1024;
/// Bytes a sealed record adds to its payload.
pub const RECORD_OVERHEAD: usize = SEALED_OVERHEAD + 1;

/// Terms both applications agree on inside the handshake.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct Terms {
    version: u8,
    call: String,
    service_id: String,
    kind: ServiceType,
    limits: RelayLimits,
    host: String,
}

impl Terms {
    fn of(ready: &Established) -> Self {
        Self {
            version: VERSION,
            call: ready.call.clone(),
            service_id: ready.service_id.clone(),
            kind: ready.kind,
            limits: ready.limits,
            host: ready.host.clone(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", schemars(rename = "RelayHello"))]
pub(crate) struct Hello {
    terms: Terms,
    #[serde(with = "crate::wire::public_key")]
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "crate::schema::public_key")
    )]
    caller: PublicKey,
    #[serde(with = "crate::wire::bytes")]
    #[cfg_attr(feature = "schema", schemars(schema_with = "crate::schema::bytes"))]
    ephemeral: Vec<u8>,
    fresh: [u8; 32],
}

#[derive(Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", schemars(rename = "RelayAnswer"))]
pub(crate) struct Reply {
    #[serde(with = "crate::wire::public_key")]
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "crate::schema::public_key")
    )]
    host: PublicKey,
    #[serde(with = "crate::wire::bytes")]
    #[cfg_attr(feature = "schema", schemars(schema_with = "crate::schema::bytes"))]
    encapsulated: Vec<u8>,
}

fn seal_message(
    key: &KeyPair,
    context: &[u8],
    body: &impl Serialize,
) -> Result<Vec<u8>, AccessError> {
    let body = serde_json::to_vec(body)?;
    let signature = key.sign(&[context, &body].concat())?;
    Ok([signature.as_bytes(), &body].concat())
}

fn open_message<T: Serialize + serde::de::DeserializeOwned>(
    context: &[u8],
    message: &[u8],
    signer: impl FnOnce(&T) -> &PublicKey,
) -> Result<T, AccessError> {
    if message.len() > MAX_HANDSHAKE || message.len() <= SIGNATURE {
        return Err(malformed());
    }
    let (signature, body) = message.split_at(SIGNATURE);
    let parsed: T = decode_canonical(body)?;
    verify_signature(
        signer(&parsed),
        &[context, body].concat(),
        &SignatureBytes::from_bytes(signature.to_vec()),
    )?;
    Ok(parsed)
}

fn context(hello: &[u8]) -> Result<Vec<u8>, AccessError> {
    Ok([REPLY_DOMAIN, net_crypto::hash::sha384(hello)?.as_slice()].concat())
}

/// Which end of the stream this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The application that opened the stream.
    Caller,
    /// The application hosting the endpoint.
    Host,
}

/// One authenticated record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Record {
    /// Proves possession of the session keys.
    Confirm,
    /// Application payload.
    Data(Vec<u8>),
    /// Orderly end of this direction.
    Close,
}

/// Seals or opens the records of one direction in order.
pub struct Half {
    key: AeadKey,
    transcript: [u8; 48],
    next: u64,
}

impl core::fmt::Debug for Half {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("Half")
    }
}

impl Half {
    fn associated(&mut self) -> Result<Vec<u8>, AccessError> {
        let position = self.next;
        self.next = position.checked_add(1).ok_or(AccessError::Expired)?;
        Ok([RECORD_DOMAIN, &self.transcript, &position.to_be_bytes()].concat())
    }

    /// Seals the next record.
    pub fn seal(&mut self, record: &Record) -> Result<Vec<u8>, AccessError> {
        let plain = Zeroizing::new(match record {
            Record::Confirm => vec![0],
            Record::Data(bytes) => [&[1_u8][..], bytes].concat(),
            Record::Close => vec![2],
        });
        let associated = self.associated()?;
        seal_with_key(&self.key, &associated, &plain)
    }

    /// Opens the next record. Reordered, replayed, or altered records fail.
    pub fn open(&mut self, sealed: &[u8]) -> Result<Record, AccessError> {
        let associated = self.associated()?;
        let plain = open_record(
            &AwsLcProvider::new(),
            &Suite::V1,
            &self.key,
            &associated,
            sealed,
        )
        .map_err(|_| AccessError::Authentication)?;
        match plain.split_first() {
            Some((0, [])) => Ok(Record::Confirm),
            Some((1, [_, ..])) => Ok(Record::Data(plain[1..].to_vec())),
            Some((2, [])) => Ok(Record::Close),
            _ => Err(malformed()),
        }
    }
}

/// Keys derived from one handshake.
#[derive(Debug)]
pub struct Session {
    /// This end's role.
    pub role: Role,
    /// Authenticated key of the other application.
    pub peer: PublicKey,
    /// Sealing half.
    pub send: Half,
    /// Opening half.
    pub receive: Half,
    /// Keying material for protocols carried inside the stream.
    pub exported: Zeroizing<Vec<u8>>,
}

/// Derives `[caller to host, host to caller, exported]` from a shared secret.
pub fn derive(
    shared: &[u8],
    transcript: &[u8; 48],
) -> Result<[Zeroizing<Vec<u8>>; 3], AccessError> {
    let expand = |label: &[u8]| -> Result<Zeroizing<Vec<u8>>, AccessError> {
        let info = [&b"quantlinks.access.relay.v1/"[..], label].concat();
        Ok(net_crypto::hash::hkdf_sha384(
            transcript, shared, &info, 32,
        )?)
    };
    Ok([expand(b"caller")?, expand(b"host")?, expand(b"export")?])
}

impl Session {
    fn new(
        role: Role,
        peer: PublicKey,
        shared: &[u8],
        hello: &[u8],
        reply: &[u8],
    ) -> Result<Self, AccessError> {
        let transcript = net_crypto::hash::sha384(&[context(hello)?.as_slice(), reply].concat())?;
        let [forward, backward, exported] = derive(shared, &transcript)?;
        let half = |key: &[u8]| -> Result<Half, AccessError> {
            Ok(Half {
                key: AeadKey::from_bytes(key)?,
                transcript,
                next: 0,
            })
        };
        let (forward, backward) = (half(&forward)?, half(&backward)?);
        let (send, receive) = match role {
            Role::Caller => (forward, backward),
            Role::Host => (backward, forward),
        };
        Ok(Self {
            role,
            peer,
            send,
            receive,
            exported,
        })
    }
}

/// Caller state between the two handshake messages.
pub struct Calling {
    ephemeral: KemKeyPair,
    hello: Vec<u8>,
    host: String,
}

impl core::fmt::Debug for Calling {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("Calling")
    }
}

impl Calling {
    /// Starts a handshake toward the host named in `ready`.
    pub fn start(caller: &KeyPair, ready: &Established) -> Result<(Self, Vec<u8>), AccessError> {
        let public = caller.public_key();
        if public.identifier() != ready.caller {
            return Err(AccessError::BindingMismatch);
        }
        let ephemeral = AwsLcProvider::new().kem_generate(&Suite::V1)?;
        let hello = seal_message(
            caller,
            HELLO_DOMAIN,
            &Hello {
                terms: Terms::of(ready),
                caller: public,
                ephemeral: ephemeral.public_key().as_bytes().to_vec(),
                fresh: net_crypto::random_array::<32>()?,
            },
        )?;
        if hello.len() > MAX_HANDSHAKE {
            return Err(invalid("handshake is too large"));
        }
        Ok((
            Self {
                ephemeral,
                hello: hello.clone(),
                host: ready.host.clone(),
            },
            hello,
        ))
    }

    /// Verifies the host's answer and derives keys.
    pub fn finish(self, reply: &[u8]) -> Result<Session, AccessError> {
        let parsed: Reply =
            open_message(&context(&self.hello)?, reply, |parsed: &Reply| &parsed.host)?;
        if parsed.host.identifier() != self.host {
            return Err(AccessError::Authentication);
        }
        let encapsulated = KemCiphertext::from_bytes(&parsed.encapsulated)?;
        let shared = AwsLcProvider::new().kem_decapsulate(
            &Suite::V1,
            self.ephemeral.secret_key(),
            &encapsulated,
        )?;
        Session::new(
            Role::Caller,
            parsed.host,
            shared.as_bytes(),
            &self.hello,
            reply,
        )
    }
}

/// Answers a caller's first message as the host.
pub fn answer(
    host: &KeyPair,
    ready: &Established,
    hello: &[u8],
) -> Result<(Session, Vec<u8>), AccessError> {
    let public = host.public_key();
    if public.identifier() != ready.host {
        return Err(AccessError::BindingMismatch);
    }
    let parsed: Hello = open_message(HELLO_DOMAIN, hello, |parsed: &Hello| &parsed.caller)?;
    if parsed.terms != Terms::of(ready) || parsed.caller.identifier() != ready.caller {
        return Err(AccessError::BindingMismatch);
    }
    let ephemeral = KemPublicKey::from_bytes(&parsed.ephemeral)?;
    let (encapsulated, shared) = AwsLcProvider::new().kem_encapsulate(&Suite::V1, &ephemeral)?;
    let reply = seal_message(
        host,
        &context(hello)?,
        &Reply {
            host: public,
            encapsulated: encapsulated.as_bytes().to_vec(),
        },
    )?;
    let session = Session::new(Role::Host, parsed.caller, shared.as_bytes(), hello, &reply)?;
    Ok((session, reply))
}

pub(crate) fn fuzz(data: &[u8]) {
    drop(open_message::<Hello>(HELLO_DOMAIN, data, |parsed| {
        &parsed.caller
    }));
}
