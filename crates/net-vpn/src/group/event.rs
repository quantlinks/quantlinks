// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Signed, hash-chained group events and their wire encoding.

use alloc::sync::Arc;

use net_crypto::{Signature, SignatureKeyPair, VerifyingKey};
use serde::{Deserialize, Serialize};

use super::GroupError;
use super::codec::{EventId, Id, Reader, put_len};
use super::state::{Action, Consent};

const FORMAT: u8 = 1;
const KEY_LEN: usize = net_crypto::suite::ML_DSA_87_PUBLIC_KEY_LEN;
const SIG_LEN: usize = net_crypto::suite::ML_DSA_87_SIGNATURE_LEN;
/// Largest encoded event body.
pub const MAX_BODY: usize = 6 * 1024;
/// Largest encoded event.
pub const MAX_EVENT: usize = 6 + MAX_BODY + 2 * KEY_LEN + 2 * SIG_LEN;
/// Default byte budget of one sync batch, well under the 2 MiB channel limit.
pub const BATCH_BYTES: usize = 512 * 1024;
/// Largest accepted sync batch.
pub const MAX_BATCH_BYTES: usize = 1536 * 1024;
/// Most events in one sync batch.
pub const MAX_BATCH_EVENTS: usize = 256;

const EVENT_DOMAIN: &[u8] = b"quantlinks.vpn.event.v1\0";
const ID_DOMAIN: &[u8] = b"quantlinks.vpn.event-id.v1\0";
const CONSENT_DOMAIN: &[u8] = b"quantlinks.vpn.consent.v1\0";
const HAS_KEY: u8 = 1;
const HAS_CONSENT: u8 = 2;

fn sign(key: &SignatureKeyPair, domain: &[u8], body: &[u8]) -> Result<Vec<u8>, GroupError> {
    let message = [domain, body].concat();
    net_crypto::sign(key.secret_key(), &message)
        .map(|signature| signature.as_bytes().to_vec())
        .map_err(|_| GroupError::Crypto)
}

pub(crate) fn verify(
    key: &VerifyingKey,
    domain: &[u8],
    body: &[u8],
    signature: &[u8],
) -> Result<(), GroupError> {
    let signature = Signature::from_bytes(signature).map_err(|_| GroupError::BadSignature)?;
    let message = [domain, body].concat();
    net_crypto::verify(key, &message, &signature).map_err(|_| GroupError::BadSignature)
}

fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, GroupError> {
    serde_json::to_vec(value).map_err(|_| GroupError::Malformed("cannot encode"))
}

/// Decodes JSON and requires the one canonical encoding.
fn decode<T: Serialize + for<'de> Deserialize<'de>>(bytes: &[u8]) -> Result<T, GroupError> {
    let value: T = serde_json::from_slice(bytes).map_err(|_| GroupError::Malformed("bad body"))?;
    if encode(&value)? != bytes {
        return Err(GroupError::Malformed("body is not canonical"));
    }
    Ok(value)
}

/// Signed content of an event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventBody {
    /// Group, or all zeroes in the genesis event.
    pub network: Id,
    /// Preceding event, or all zeroes in the genesis event.
    pub parent: EventId,
    /// Distance from genesis.
    pub seq: u32,
    /// Signer.
    pub author: Id,
    /// Author's clock, never earlier than the parent's.
    pub time_ms: u64,
    /// Change applied.
    pub action: Action,
}

/// An invitee's signed acceptance of an invitation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedConsent {
    /// Terms accepted.
    pub consent: Consent,
    key: Vec<u8>,
    signature: Vec<u8>,
}

impl SignedConsent {
    /// Signs consent as the invitee.
    pub fn sign(key: &SignatureKeyPair, consent: Consent) -> Result<Self, GroupError> {
        let public = key.public_key().as_bytes().to_vec();
        if Id::of_key(&public)? != consent.invitee {
            return Err(GroupError::Denied("only the invitee may consent"));
        }
        let signature = sign(key, CONSENT_DOMAIN, &encode(&consent)?)?;
        Ok(Self {
            consent,
            key: public,
            signature,
        })
    }

    fn verified(&self) -> Result<VerifyingKey, GroupError> {
        verify_consent(&self.consent, &self.key, &self.signature)
    }

    /// Wire form.
    pub fn to_bytes(&self) -> Result<Vec<u8>, GroupError> {
        let mut out = self.key.clone();
        out.extend_from_slice(&self.signature);
        out.extend_from_slice(&encode(&self.consent)?);
        Ok(out)
    }

    /// Parses and verifies the wire form.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, GroupError> {
        if bytes.len() > KEY_LEN + SIG_LEN + 1024 {
            return Err(GroupError::Malformed("consent too large"));
        }
        let mut reader = Reader(bytes);
        let key = reader.take(KEY_LEN)?.to_vec();
        let signature = reader.take(SIG_LEN)?.to_vec();
        let consent = decode(reader.0)?;
        let signed = Self {
            consent,
            key,
            signature,
        };
        signed.verified()?;
        Ok(signed)
    }
}

fn verify_consent(
    consent: &Consent,
    key: &[u8],
    signature: &[u8],
) -> Result<VerifyingKey, GroupError> {
    if Id::of_key(key)? != consent.invitee {
        return Err(GroupError::BadSignature);
    }
    let key = VerifyingKey::from_bytes(key).map_err(|_| GroupError::BadSignature)?;
    verify(&key, CONSENT_DOMAIN, &encode(consent)?, signature)?;
    Ok(key)
}

/// One event whose encoding was checked. Signatures are checked when the
/// event enters a [`super::GroupLog`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    id: EventId,
    body: Arc<EventBody>,
    raw: Arc<[u8]>,
    body_len: usize,
}

impl Event {
    fn assemble(
        body: EventBody,
        key: &SignatureKeyPair,
        carry_key: bool,
        consent: Option<&SignedConsent>,
    ) -> Result<Self, GroupError> {
        let encoded = encode(&body)?;
        if encoded.len() > MAX_BODY {
            return Err(GroupError::Limit("event is too large"));
        }
        let signature = sign(key, EVENT_DOMAIN, &encoded)?;
        let mut raw = Vec::with_capacity(encoded.len() + SIG_LEN + 6);
        raw.push(FORMAT);
        put_len(&mut raw, encoded.len());
        raw.extend_from_slice(&encoded);
        let mut flags = 0;
        if carry_key {
            flags |= HAS_KEY;
        }
        if consent.is_some() {
            flags |= HAS_CONSENT;
        }
        raw.push(flags);
        if carry_key {
            raw.extend_from_slice(key.public_key().as_bytes());
        }
        if let Some(consent) = consent {
            raw.extend_from_slice(&consent.key);
            raw.extend_from_slice(&consent.signature);
        }
        raw.extend_from_slice(&signature);
        Ok(Self {
            id: EventId::digest(&[ID_DOMAIN, &encoded])?,
            body: Arc::new(body),
            raw: raw.into(),
            body_len: encoded.len(),
        })
    }

    pub(crate) fn genesis(
        key: &SignatureKeyPair,
        time_ms: u64,
        action: Action,
    ) -> Result<Self, GroupError> {
        let body = EventBody {
            network: Id::default(),
            parent: EventId::default(),
            seq: 0,
            author: Id::of_key(key.public_key().as_bytes())?,
            time_ms,
            action,
        };
        Self::assemble(body, key, true, None)
    }

    pub(crate) fn child(
        key: &SignatureKeyPair,
        body: EventBody,
        consent: Option<&SignedConsent>,
    ) -> Result<Self, GroupError> {
        Self::assemble(body, key, false, consent)
    }

    /// Decodes one event without checking signatures.
    pub fn decode(bytes: &[u8]) -> Result<Self, GroupError> {
        if bytes.len() > MAX_EVENT {
            return Err(GroupError::Malformed("event too large"));
        }
        let mut reader = Reader(bytes);
        if reader.byte()? != FORMAT {
            return Err(GroupError::Malformed("unsupported event format"));
        }
        let body_len = reader.u32()?;
        if body_len > MAX_BODY {
            return Err(GroupError::Malformed("event body too large"));
        }
        let encoded = reader.take(body_len)?;
        let flags = reader.byte()?;
        let expected = match flags {
            0 => 0,
            HAS_KEY => KEY_LEN,
            HAS_CONSENT => KEY_LEN + SIG_LEN,
            _ => return Err(GroupError::Malformed("bad event flags")),
        };
        if reader.0.len() != expected + SIG_LEN {
            return Err(GroupError::Malformed("event length mismatch"));
        }
        let body: EventBody = decode(encoded)?;
        let wanted = match body.action {
            Action::Genesis { .. } => HAS_KEY,
            Action::Join { .. } => HAS_CONSENT,
            _ => 0,
        };
        if flags != wanted {
            return Err(GroupError::Malformed("event flags do not match its action"));
        }
        Ok(Self {
            id: EventId::digest(&[ID_DOMAIN, encoded])?,
            body: Arc::new(body),
            raw: bytes.into(),
            body_len,
        })
    }

    /// Identifier, a digest of the signed body.
    #[must_use]
    pub const fn id(&self) -> EventId {
        self.id
    }

    /// Signed content.
    #[must_use]
    pub fn body(&self) -> &EventBody {
        &self.body
    }

    /// Wire form.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.raw
    }

    fn encoded(&self) -> &[u8] {
        &self.raw[5..5 + self.body_len]
    }

    fn extra(&self) -> &[u8] {
        &self.raw[6 + self.body_len..self.raw.len() - SIG_LEN]
    }

    pub(crate) fn verify(&self, key: &VerifyingKey) -> Result<(), GroupError> {
        let signature = &self.raw[self.raw.len() - SIG_LEN..];
        verify(key, EVENT_DOMAIN, self.encoded(), signature)
    }

    pub(crate) fn genesis_key(&self) -> Result<VerifyingKey, GroupError> {
        let body = &self.body;
        if !matches!(body.action, Action::Genesis { .. })
            || body.seq != 0
            || body.network != Id::default()
            || body.parent != EventId::default()
        {
            return Err(GroupError::Invalid("not a genesis event"));
        }
        if Id::of_key(self.extra())? != body.author {
            return Err(GroupError::BadSignature);
        }
        let key = VerifyingKey::from_bytes(self.extra()).map_err(|_| GroupError::BadSignature)?;
        self.verify(&key)?;
        Ok(key)
    }

    pub(crate) fn consent_key(&self) -> Result<Option<(Id, VerifyingKey)>, GroupError> {
        let Action::Join { consent } = &self.body.action else {
            return Ok(None);
        };
        let (key, signature) = self.extra().split_at(KEY_LEN);
        Ok(Some((
            consent.invitee,
            verify_consent(consent, key, signature)?,
        )))
    }

    pub(crate) fn consent(&self) -> Option<SignedConsent> {
        let Action::Join { consent } = &self.body.action else {
            return None;
        };
        let (key, signature) = self.extra().split_at(KEY_LEN);
        Some(SignedConsent {
            consent: consent.clone(),
            key: key.to_vec(),
            signature: signature.to_vec(),
        })
    }

    /// Network identifier derived from a genesis event.
    pub fn network_id(&self) -> Result<Id, GroupError> {
        Id::digest(&[b"quantlinks.vpn.network.v1\0", self.id.as_bytes()])
    }
}

/// Frames events as one length-prefixed sequence.
#[must_use]
pub fn encode_batch<'a>(events: impl IntoIterator<Item = &'a Event>) -> Vec<u8> {
    let mut out = Vec::new();
    for event in events {
        put_len(&mut out, event.raw.len());
        out.extend_from_slice(&event.raw);
    }
    out
}

/// Decodes a sequence framed by [`encode_batch`], accepting at most
/// `max_events` events.
pub fn decode_batch(bytes: &[u8], max_events: usize) -> Result<Vec<Event>, GroupError> {
    let mut reader = Reader(bytes);
    let mut events = Vec::new();
    while !reader.0.is_empty() {
        if events.len() >= max_events {
            return Err(GroupError::Limit("too many events in one batch"));
        }
        let len = reader.u32()?;
        events.push(Event::decode(reader.take(len)?)?);
    }
    Ok(events)
}

/// Decodes a sync batch received from a peer.
pub fn decode_sync_batch(bytes: &[u8]) -> Result<Vec<Event>, GroupError> {
    if bytes.len() > MAX_BATCH_BYTES {
        return Err(GroupError::Limit("sync batch too large"));
    }
    decode_batch(bytes, MAX_BATCH_EVENTS)
}
