// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Vectors for the session handshake, grants, tickets, and object opening.

use net_crypto::{KemKeyPair, KemPublicKey, KemSecretKey};
use serde_json::{Value, json};

use super::{bad, bytes, number, text, typed, unhex};
use crate::capability::{CapabilityRule, narrow};
use crate::channel::DataTicket;
use crate::error::AccessError;
use crate::key::{PublicKey, hex};
use crate::protocol::{
    CHALLENGE_DOMAIN, ClientHello, ClientProof, PROTOCOL_VERSION, ServerChallenge,
    proof_transcript, session_binding, transcript_between,
};
use crate::transfer::TicketReplayCache;

fn compact(input: &Value, name: &str) -> Result<Vec<u8>, AccessError> {
    crate::wire::decode_base64(text(input, name)?)
}

fn key(input: &Value, name: &str) -> Result<PublicKey, AccessError> {
    PublicKey::new(compact(input, name)?)
}

fn verify_ticket(ticket: &DataTicket, service: &PublicKey, now: u64) -> Result<Value, AccessError> {
    Ok(match ticket {
        DataTicket::Transfer(ticket) => {
            let verified = ticket.verify(service, now)?;
            json!({"kind": "transfer", "purpose": verified.purpose, "offset": verified.offset, "length": verified.length})
        }
        DataTicket::Stream(ticket) => {
            let verified = ticket.verify(service, now)?;
            json!({"kind": "stream", "service": verified.service_id})
        }
    })
}

pub(super) fn evaluate(kind: &str, input: &Value) -> Option<Result<Value, AccessError>> {
    Some(match kind {
        "frame" => (|| {
            let encoded = bytes(input, "bytes")?;
            let mut cursor = encoded.as_slice();
            let request: crate::Request = crate::read_frame(&mut cursor)?;
            Ok(json!({"canonical": serde_json::to_string(&request)?, "rest": cursor.len()}))
        })(),
        "attenuation" => (|| {
            let parent: Vec<CapabilityRule> = typed(input, "parent")?;
            let requested: Vec<CapabilityRule> = typed(input, "requested")?;
            Ok(json!({"rules": narrow(&parent, &requested)?}))
        })(),
        "handshake" => (|| {
            let hello: ClientHello = typed(input, "hello")?;
            let challenge: ServerChallenge = typed(input, "challenge")?;
            let proof: ClientProof = typed(input, "proof")?;
            let exporter: Option<String> = typed(input, "exporter")?;
            let exporter: Option<[u8; 48]> = exporter
                .map(|text| unhex(&text)?.try_into().map_err(|_| bad("exporter")))
                .transpose()?;
            if hello.version != PROTOCOL_VERSION {
                return Err(AccessError::Invalid("unsupported protocol version".into()));
            }
            if challenge.server.identifier() != text(input, "service")? {
                return Err(AccessError::Authentication);
            }
            crate::key::verify_signature(
                &challenge.server,
                &transcript_between(
                    CHALLENGE_DOMAIN,
                    &hello,
                    &challenge.owner,
                    &challenge.server,
                    (challenge.server_nonce, &challenge.capabilities),
                )?,
                &challenge.signature,
            )?;
            if crate::protocol::negotiate(&challenge.capabilities, &hello.capabilities)?
                != challenge.capabilities
            {
                return Err(AccessError::Authentication);
            }
            let message = proof_transcript(&hello, &challenge, exporter.as_ref())?;
            crate::key::verify_signature(&hello.subject, &message, &proof.signature)?;
            let binding = session_binding(message, exporter.as_ref())?;
            Ok(json!({"binding": hex(&binding), "agreed": challenge.capabilities}))
        })(),
        "grant" => (|| {
            let grant: crate::Grant = typed(input, "grant")?;
            grant.verify(&key(input, "owner")?, number(input, "now")?)?;
            Ok(json!({"id": grant.id()?}))
        })(),
        "revocation" => (|| {
            let record: crate::RevocationEpoch = typed(input, "record")?;
            record.verify(&key(input, "owner")?, 0)?;
            if let Some(previous) = typed::<Option<crate::RevocationEpoch>>(input, "previous")? {
                record.follows(&previous)?;
            }
            Ok(
                json!({"digest": record.digest()?, "revokes": record.revokes(&typed(input, "grant")?)}),
            )
        })(),
        "ticket" => (|| {
            verify_ticket(
                &typed(input, "ticket")?,
                &key(input, "service")?,
                number(input, "now")?,
            )
        })(),
        "ticket-replay" => (|| {
            let mut cache = TicketReplayCache::default();
            let steps: Vec<([u8; 24], u64, u64)> = typed(input, "steps")?;
            let results: Vec<bool> = steps
                .into_iter()
                .take(256)
                .map(|(id, expires, now)| {
                    now < expires && cache.consume_id(id, expires, now).is_ok()
                })
                .collect();
            Ok(json!({"consumed": results}))
        })(),
        "pairing" => (|| {
            let approval: crate::PairingApproval = typed(input, "approval")?;
            let id = approval.verify(&key(input, "owner")?, number(input, "now")?)?;
            Ok(json!({"id": id, "code": crate::authenticating_string(&approval.transcript)?}))
        })(),
        "stream-frame" => (|| {
            let frame: crate::StreamFrame = serde_json::from_str(text(input, "json")?)?;
            frame.validate()?;
            Ok(json!({"canonical": serde_json::to_string(&frame)?}))
        })(),
        "object-range" => (|| {
            let header =
                crate::ObjectHeader::verify(&bytes(input, "header")?, number(input, "now")?)?;
            header
                .layout()
                .verify(number(input, "index")?, &bytes(input, "chunk")?)?;
            Ok(json!({}))
        })(),
        "object-open" => (|| {
            let object = crate::ObjectDocument::decode(&bytes(input, "bytes")?)?;
            let pair = KemKeyPair::new(
                KemSecretKey::from_bytes(&compact(input, "device_private")?)?,
                KemPublicKey::from_bytes(&compact(input, "device_public")?)?,
            );
            let opened = object.open(
                &crate::EncryptionKeyPair::from_kem_keypair(&pair)?,
                number(input, "now")?,
            )?;
            Ok(json!({"metadata": opened.metadata, "plaintext": hex(&opened.plaintext)}))
        })(),
        _ => return None,
    })
}

pub(super) fn fuzz(data: &[u8]) {
    super::parse::<ClientProof>(data);
    super::parse::<DataTicket>(data);
    super::parse::<crate::Grant>(data);
    super::parse::<crate::RevocationEpoch>(data);
    super::parse::<crate::PairingApproval>(data);
    if let Ok((parent, requested)) =
        serde_json::from_slice::<(Vec<CapabilityRule>, Vec<CapabilityRule>)>(data)
    {
        drop(narrow(&parent, &requested));
    }
}
