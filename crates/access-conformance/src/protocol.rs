// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Authority, handshake, and ticket rules.

use serde_json::{Value, json};

use crate::*;

pub(crate) fn resource_id(id: &str) -> Outcome<()> {
    ensure(
        (1..=128).contains(&id.len()) && !id.chars().any(char::is_whitespace),
        "invalid resource identifier",
    )
}

fn applies(capability: &str, kind: &str) -> bool {
    let kinds: &[&str] = match capability {
        "network-observe" => &["node", "interface", "link"],
        "interface-read" | "interface-configure" => &["interface"],
        "radio-read" | "radio-configure" => &["radio"],
        "peer-read" | "contact-manage" => &["peer"],
        "path-read" => &["path"],
        "access-request" => &["node"],
        "service-read" | "service-register" => &["service"],
        "object-list" | "directory-resolve" | "directory-publish" => &["mailbox"],
        "object-transfer" | "object-send" => &["object", "mailbox"],
        _ => &[],
    };
    kinds.contains(&kind)
}

pub(crate) fn check_rule(rule: &Value) -> Outcome<()> {
    let capability = text(rule, "capability")?;
    let selectors = list(at(rule, "resources"))?;
    ensure(!selectors.is_empty(), "rule without selectors")?;
    for selector in selectors {
        ensure(
            applies(capability, text(selector, "kind")?),
            "inapplicable rule",
        )?;
    }
    Ok(())
}

pub(crate) fn covers(selector: &Value, kind: &Value, id: &Value) -> bool {
    at(selector, "kind") == kind && (at(selector, "id").is_null() || at(selector, "id") == id)
}

pub(crate) fn narrow(parent: &[Value], requested: &[Value]) -> Outcome<()> {
    let max = schema().limit("narrowed_rules")? as usize;
    ensure(requested.len() <= max, "too many rules")?;
    for rule in requested {
        check_rule(rule)?;
        let selectors = list(at(rule, "resources"))?;
        ensure(selectors.len() <= max, "too many selectors")?;
        for wanted in selectors {
            if let Some(id) = at(wanted, "id").as_str() {
                resource_id(id)?;
            }
            let held = parent
                .iter()
                .filter(|held| at(held, "capability") == at(rule, "capability"))
                .flat_map(|held| list(at(held, "resources")).unwrap_or_default())
                .any(|held| covers(held, at(wanted, "kind"), at(wanted, "id")));
            ensure(held, "rule exceeds authority")?;
        }
    }
    Ok(())
}

pub(crate) fn grant(grant: &Value, owner: &[u8], now: u64) -> Outcome<String> {
    let body = at(grant, "body");
    ensure(field(body, "issuer")? == owner, "wrong issuer")?;
    let message = signed("integration.grant.v1", "GrantBody", body)?;
    verify(owner, &message, &field(grant, "signature")?)?;
    let expires = num(body, "expires_at")?;
    let rules = list(at(body, "rules"))?;
    ensure(
        now < expires && num(body, "issued_at")? < expires && !rules.is_empty(),
        "invalid or expired grant",
    )?;
    rules.iter().try_for_each(check_rule)?;
    Ok(hex(&digest(&message)?[..24]))
}

fn tuple(name: &str, kind: &str, value: &Value) -> Outcome<Vec<u8>> {
    Ok(signed_tuple(name, &schema().fields(kind, value, 1)?))
}

fn record_bytes(record: &Value) -> Vec<u8> {
    signed_tuple(
        "integration.revocation.v1",
        &["epoch", "revoked", "issued_at"].map(|k| plain(at(record, k))),
    )
}

fn lists(record: &Value, id: &Value) -> bool {
    at(record, "revoked")
        .as_array()
        .is_some_and(|all| all.contains(id))
}

/// Verifies a revocation record and returns whether it lists `id`.
pub(crate) fn revocation(record: &Value, owner: &[u8], id: &Value) -> Outcome<(String, bool)> {
    ensure(
        num(record, "epoch")? > 0 && list(at(record, "revoked"))?.len() <= 4096,
        "invalid epoch",
    )?;
    let message = record_bytes(record);
    verify(owner, &message, &field(record, "signature")?)?;
    Ok((digest_hex(&message)?, lists(record, id)))
}

pub(crate) fn follows(next: &Value, previous: &Value) -> Outcome<()> {
    let (new, old) = (num(next, "epoch")?, num(previous, "epoch")?);
    list(at(next, "revoked"))?;
    let kept = list(at(previous, "revoked"))?;
    let ok = if new == old {
        record_bytes(next) == record_bytes(previous)
    } else {
        new > old && kept.iter().all(|id| lists(next, id))
    };
    ensure(ok, "revocation record does not follow")
}

/// Highest revocation epoch a client has seen.
#[derive(Debug, Clone, Default)]
pub(crate) struct Mark {
    pub(crate) epoch: u64,
    pub(crate) record: Value,
    pub(crate) unsigned: Vec<Value>,
}

impl Mark {
    pub(crate) fn advance(&mut self, epoch: u64, record: &Value, floor: u64) -> Outcome<bool> {
        ensure(epoch >= floor.min(self.epoch), "epoch rollback")?;
        let offered = if record.is_null() {
            0
        } else {
            num(record, "epoch")?
        };
        ensure(offered <= epoch, "record ahead of epoch")?;
        let raced = epoch < self.epoch;
        let known = at(&self.record, "epoch").as_u64().unwrap_or(0);
        if !self.record.is_null() {
            if offered < known {
                ensure(raced, "record rollback")?;
                return Ok(false);
            }
            follows(record, &self.record)?;
        }
        if raced {
            return Ok(false);
        }
        let newer = offered > known;
        if newer {
            ensure(self.unsigned.iter().all(|id| lists(record, id)), "rollback")?;
            self.unsigned.clear();
            self.record = record.clone();
        }
        let changed = newer || epoch != self.epoch;
        self.epoch = epoch;
        Ok(changed)
    }

    pub(crate) fn observe(
        &mut self,
        trust: &Trust,
        notice: &Value,
        binding: &[u8],
    ) -> Outcome<Value> {
        let body = notice_body(trust, notice, binding)?;
        self.advance(num(&body, "epoch")?, at(notice, "record"), self.epoch)?;
        Ok(body)
    }
}

/// Keys and grant a client pinned when it was approved.
#[derive(Debug, Clone)]
pub(crate) struct Trust {
    pub(crate) owner: Vec<u8>,
    pub(crate) service: Vec<u8>,
    pub(crate) grant: String,
}

pub(crate) fn notice_body(trust: &Trust, notice: &Value, binding: &[u8]) -> Outcome<Value> {
    let encoded = field(notice, "body")?;
    ensure(encoded.len() <= 4096, "notice too large")?;
    let message = prefixed("integration.epoch-notice.v2", &encoded);
    verify(&trust.service, &message, &field(notice, "signature")?)?;
    let body = schema().exact("EpochBody", &encoded)?;
    ensure(
        *text(&body, "owner")? == digest_hex(&trust.owner)?
            && text(&body, "grant_id")? == trust.grant
            && field(&body, "binding")? == binding,
        "notice is for another channel",
    )?;
    let record = at(notice, "record");
    let claimed = text(&body, "record")?;
    if record.is_null() {
        ensure(claimed.is_empty(), "record missing")?;
        return Ok(body);
    }
    let (seen, listed) = revocation(record, &trust.owner, at(&body, "grant_id"))?;
    let (inner, outer) = (num(record, "epoch")?, num(&body, "epoch")?);
    let revoked = flag(&body, "revoked")?;
    ensure(
        seen == claimed
            && inner <= outer
            && (revoked || !listed)
            && (inner < outer || listed == revoked),
        "notice contradicts its record",
    )?;
    Ok(body)
}

pub(crate) fn negotiate(offered: &Value, supported: &Value) -> Outcome<Vec<Value>> {
    let offered = list(offered)?;
    let supported = list(supported)?;
    for name in supported {
        string(name)?;
    }
    ensure(offered.len() <= 64, "too many capabilities")?;
    let mut agreed = Vec::new();
    for name in offered {
        ensure(string(name)?.len() <= 64, "capability name too long")?;
        if supported.contains(name) && !agreed.contains(name) {
            agreed.push(name.clone());
        }
    }
    Ok(agreed)
}

fn bind(mut message: Vec<u8>, exporter: Option<&[u8]>) -> Vec<u8> {
    if let Some(exporter) = exporter {
        message.extend(b"\0exporter\0");
        message.extend(exporter);
    }
    message
}

/// Checks a server challenge and returns the message the client signs.
pub(crate) fn proof_message(
    hello: &Value,
    challenge: &Value,
    exporter: Option<&[u8]>,
) -> Outcome<Vec<u8>> {
    ensure(
        num(hello, "version")? == schema().registry("version").as_u64().unwrap_or(0),
        "version",
    )?;
    let encoded = schema().encode("ClientHello", hello)?;
    let nonce = plain(at(challenge, "server_nonce"));
    let agreed = plain(at(challenge, "capabilities"));
    let message = signed_tuple(
        "integration.challenge.v1",
        &[
            encoded.clone(),
            plain(at(challenge, "owner")),
            plain(at(challenge, "server")),
            format!("[{nonce},{agreed}]"),
        ],
    );
    verify(
        &field(challenge, "server")?,
        &message,
        &field(challenge, "signature")?,
    )?;
    let chosen = negotiate(at(challenge, "capabilities"), at(hello, "capabilities"))?;
    ensure(
        Value::Array(chosen) == *at(challenge, "capabilities"),
        "bad capabilities",
    )?;
    Ok(bind(
        signed_tuple("integration.proof.v1", &[encoded, nonce, agreed]),
        exporter,
    ))
}

pub(crate) fn session_binding(proof: &[u8], exporter: Option<&[u8]>) -> Outcome<[u8; 48]> {
    digest(&bind(prefixed("integration.binding.v1", proof), exporter))
}

pub(crate) fn data_message(
    challenge: &Value,
    ticket: &Value,
    exporter: Option<&[u8]>,
    epochs: bool,
) -> Outcome<Vec<u8>> {
    let mut message = signed_tuple(
        "integration.data-proof.v2",
        &[
            plain(at(challenge, "nonce")),
            schema().encode("DataTicket", ticket)?,
            plain(&json!(exporter)),
        ],
    );
    if epochs {
        message.extend(b"\0epochs");
    }
    Ok(message)
}

/// Verifies a ticket and returns its kind and contents.
pub(crate) fn ticket<'a>(
    outer: &'a Value,
    service: &[u8],
    now: u64,
) -> Outcome<(&'a str, &'a Value)> {
    let kind = text(outer, "kind")?;
    let inner = at(outer, "ticket");
    ensure(now < num(inner, "expires_at")?, "ticket expired")?;
    let message = if kind == "transfer" {
        let length = num(inner, "length")?;
        ensure(
            (1..=schema().limit("container")?).contains(&length)
                && num(inner, "offset")?.checked_add(length).is_some(),
            "invalid range",
        )?;
        tuple("integration.ticket.v1", "TransferTicket", inner)?
    } else {
        service_id(text(inner, "service_id")?)?;
        tuple("integration.stream-ticket.v1", "ServiceTicket", inner)?
    };
    verify(service, &message, &field(inner, "signature")?)?;
    Ok((kind, inner))
}

pub(crate) fn service_id(id: &str) -> Outcome<()> {
    resource_id(id)?;
    ensure(
        !id.chars().any(char::is_control),
        "invalid service identifier",
    )
}

pub(crate) fn pairing_code(transcript: &Value) -> Outcome<String> {
    let seen = digest(&signed(
        "integration.sas.v1",
        "PairingTranscript",
        transcript,
    )?)?;
    let folded = seen[..8].iter().fold(0_u32, |v, b| {
        v.wrapping_mul(257).wrapping_add(u32::from(*b))
    });
    Ok(format!("{:06}", folded % 1_000_000))
}

pub(crate) fn approval(approval: &Value, owner: &[u8], now: u64) -> Outcome<String> {
    let transcript = at(approval, "transcript");
    let granted = at(approval, "grant");
    ensure(
        field(transcript, "server")? == owner
            && at(at(granted, "body"), "subject") == at(transcript, "client"),
        "approval does not match",
    )?;
    let id = grant(granted, owner, now)?;
    let mut message = signed("integration.pairing.v1", "PairingTranscript", transcript)?;
    message.extend(id.bytes());
    verify(owner, &message, &field(approval, "confirmation")?)?;
    Ok(id)
}

pub(crate) fn command(command: &Value, owner: &[u8], service: &[u8], now: u64) -> Outcome<u64> {
    let encoded = field(command, "body")?;
    ensure(encoded.len() <= 524_288, "command too large")?;
    let message = prefixed("access.command.v1", &encoded);
    verify(owner, &message, &field(command, "signature")?)?;
    let body = schema().exact("CommandBody", &encoded)?;
    let expires = num(&body, "expires_at")?;
    ensure(
        *text(&body, "service")? == digest_hex(service)?
            && now < expires
            && expires - now <= 604_800,
        "command not valid here",
    )?;
    num(&body, "sequence")
}

pub(crate) fn frame_length(prefix: &[u8], stage: &str) -> Outcome<usize> {
    let length = u64::from(u32::from_be_bytes(fixed(prefix)?));
    ensure(
        (1..=schema().limit(stage)?).contains(&length),
        "bad frame length",
    )?;
    Ok(length as usize)
}
