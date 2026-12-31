// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Capability share links served by the publisher.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use net_web::publication::{Link, SHARE_TOKEN_LEN, share_link};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::super::util::*;
use super::super::{Ctx, Feature, Inbound, Reply, unknown};
use super::rpc::{self, Deadline, Res, Rpc, fail};
use super::walk;

const DOC: &str = "shares";
const BLOBS: &str = "shares";
const MAX_SHARE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 256 * 1024 * 1024;
const MAX_ACTIVE: usize = 128;
const MAX_ENDED: usize = 256;
const MAX_RECIPIENTS: usize = 64;
const DEFAULT_TTL_MS: u64 = 7 * 24 * 3600 * 1000;
const MAX_TTL_MS: u64 = 365 * 24 * 3600 * 1000;
const CHUNK: u64 = 1024 * 1024;
const MAX_NAME: usize = 255;
const MAX_LABEL: usize = 128;
const MAX_MIME: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    Active,
    Expired,
    Revoked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Share {
    id: String,
    owner: String,
    token: String,
    name: String,
    label: String,
    mime: String,
    size: u64,
    digest: String,
    created_ms: u64,
    /// Zero means the share lasts until revoked.
    expires_ms: u64,
    recipients: BTreeSet<String>,
    status: Status,
    ended_ms: u64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Doc {
    shares: Vec<Share>,
}

pub(super) struct Shares {
    doc: Mutex<Doc>,
    rpc: Arc<Rpc>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct CreateArgs {
    path: String,
    name: String,
    label: String,
    mime: String,
    ttl_ms: Option<u64>,
    recipients: Vec<String>,
}

fn clean_name(name: &str) -> Res<String> {
    let name = text(name, MAX_NAME, "name")?;
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\']) {
        return Err(fail("invalid_request", "a plain file name is required"));
    }
    Ok(name)
}

fn clean_mime(mime: &str) -> Res<String> {
    let mime = text(mime, MAX_MIME, "mime")?;
    if mime.is_empty() || !mime.is_ascii() || !mime.contains('/') {
        return Err(fail("invalid_request", "invalid content type"));
    }
    Ok(mime)
}

impl Share {
    fn status(&self, now: u64) -> Status {
        if self.status == Status::Active && self.expires_ms != 0 && now >= self.expires_ms {
            Status::Expired
        } else {
            self.status
        }
    }

    fn usable(&self, now: u64) -> Result<(), &'static str> {
        match self.status(now) {
            Status::Active => Ok(()),
            Status::Expired => Err("expired"),
            Status::Revoked => Err("revoked"),
        }
    }

    fn view(&self, now: u64) -> Value {
        let status = self.status(now);
        json!({
            "id": self.id,
            "link": (status == Status::Active).then(|| share_link(&self.owner, &self.token)),
            "name": self.name,
            "label": self.label,
            "mime": self.mime,
            "size": self.size,
            "created_ms": self.created_ms,
            "expires_ms": self.expires_ms,
            "recipients": self.recipients,
            "state": status,
        })
    }

    fn end(&mut self, ctx: &Ctx, status: Status, now: u64) {
        ctx.drop_blob(BLOBS, &self.id);
        self.status = status;
        self.ended_ms = now;
    }
}

impl Doc {
    fn prune(&mut self) {
        let ended = self
            .shares
            .iter()
            .filter(|s| s.status != Status::Active)
            .count();
        let mut excess = ended.saturating_sub(MAX_ENDED);
        self.shares.retain(|s| {
            if excess > 0 && s.status != Status::Active {
                excess -= 1;
                false
            } else {
                true
            }
        });
    }
}

/// Compares tokens without an early exit.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0_u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

fn content(meta: Value, bytes: Vec<u8>) -> Reply {
    Reply::with_payload(meta, bytes)
}

impl Shares {
    pub(super) fn load(ctx: &Ctx, rpc: Arc<Rpc>) -> WfResult<Self> {
        let doc: Doc = ctx.load(DOC)?;
        if let Some(dir) = ctx.dir(BLOBS) {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !doc
                    .shares
                    .iter()
                    .any(|s| s.id == name && s.status == Status::Active)
                {
                    ctx.drop_blob(BLOBS, &name);
                }
            }
        }
        Ok(Self {
            doc: Mutex::new(doc),
            rpc,
        })
    }

    fn create(&self, ctx: &Ctx, args: Value, payload: &[u8]) -> Res<Value> {
        let args: CreateArgs = parse(args)?;
        let owner = ctx.me();
        if owner.is_empty() {
            return Err(fail("unavailable", "this node has no identity key"));
        }
        let ttl = args.ttl_ms.unwrap_or(DEFAULT_TTL_MS);
        if ttl > MAX_TTL_MS {
            return Err(fail("invalid_request", "expiry is more than a year away"));
        }
        if args.recipients.len() > MAX_RECIPIENTS {
            return Err(fail("invalid_request", "too many recipients"));
        }
        let recipients = args
            .recipients
            .iter()
            .map(|peer| ctx.target(peer))
            .collect::<WfResult<BTreeSet<_>>>()?;
        let label = text(&args.label, MAX_LABEL, "label")?;
        let (name, bytes) = if args.path.is_empty() {
            if payload.len() as u64 > MAX_SHARE_BYTES {
                return Err(fail("too_large", "shared content exceeds 16 MiB"));
            }
            (clean_name(&args.name)?, payload.to_vec())
        } else {
            if !payload.is_empty() {
                return Err(fail("invalid_request", "give a path or content, not both"));
            }
            let (found, bytes) = walk::read_one(ctx, &args.path, MAX_SHARE_BYTES)?;
            let name = if args.name.is_empty() {
                found
            } else {
                args.name
            };
            (clean_name(&name)?, bytes)
        };
        let mime = if args.mime.is_empty() {
            walk::mime(&name).to_owned()
        } else {
            clean_mime(&args.mime)?
        };
        let now = ctx.now();
        let share = Share {
            id: random_id()?,
            owner,
            token: hex(&random::<SHARE_TOKEN_LEN>()?),
            label: if label.is_empty() {
                super::clip(&name, MAX_LABEL)
            } else {
                label
            },
            name,
            mime,
            size: bytes.len() as u64,
            digest: digest_hex(&bytes)?,
            created_ms: now,
            expires_ms: if ttl == 0 { 0 } else { now + ttl },
            recipients,
            status: Status::Active,
            ended_ms: 0,
        };
        let mut doc = locked(&self.doc);
        let active: Vec<&Share> = doc
            .shares
            .iter()
            .filter(|s| s.status == Status::Active)
            .collect();
        let used: u64 = active.iter().map(|s| s.size).sum();
        if active.len() >= MAX_ACTIVE || used + share.size > MAX_TOTAL_BYTES {
            return Err(fail("too_large", "too much shared content; revoke a share"));
        }
        ctx.put_blob(BLOBS, &share.id, &bytes)?;
        let view = share.view(now);
        doc.shares.push(share);
        if let Err(error) = ctx.save(DOC, &*doc) {
            if let Some(share) = doc.shares.pop() {
                ctx.drop_blob(BLOBS, &share.id);
            }
            return Err(error.into());
        }
        Ok(view)
    }

    fn list(&self, ctx: &Ctx) -> Value {
        let now = ctx.now();
        let me = ctx.me();
        let shares: Vec<Value> = locked(&self.doc)
            .shares
            .iter()
            .rev()
            .filter(|s| s.owner == me)
            .map(|s| s.view(now))
            .collect();
        json!({
            "shares": shares,
            "limits": {
                "max_shares": MAX_ACTIVE,
                "max_bytes": MAX_SHARE_BYTES,
                "default_ttl_ms": DEFAULT_TTL_MS,
                "max_ttl_ms": MAX_TTL_MS,
            },
        })
    }

    fn revoke(&self, ctx: &Ctx, id: &str) -> Res<Value> {
        let now = ctx.now();
        let mut doc = locked(&self.doc);
        let share = doc
            .shares
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| fail("not_found", "no such share"))?;
        if share.status == Status::Active {
            let status = match share.status(now) {
                Status::Expired => Status::Expired,
                _ => Status::Revoked,
            };
            share.end(ctx, status, now);
        }
        let view = share.view(now);
        doc.prune();
        ctx.save(DOC, &*doc)?;
        Ok(view)
    }

    fn forget(&self, ctx: &Ctx, id: &str) -> Res<Value> {
        let mut doc = locked(&self.doc);
        let before = doc.shares.len();
        doc.shares.retain(|s| s.id != id);
        let removed = doc.shares.len() != before;
        if removed {
            ctx.save(DOC, &*doc)?;
            ctx.drop_blob(BLOBS, id);
        }
        Ok(json!({ "removed": removed }))
    }

    fn find(&self, ctx: &Ctx, token: &str, viewer: Option<&str>) -> Result<Share, &'static str> {
        let me = ctx.me();
        let share = locked(&self.doc)
            .shares
            .iter()
            .find(|s| s.owner == me && same(&s.token, token))
            .cloned()
            .ok_or("not_found")?;
        if let Some(viewer) = viewer
            && !share.recipients.is_empty()
            && !share.recipients.contains(viewer)
        {
            return Err("not_found");
        }
        share.usable(ctx.now())?;
        Ok(share)
    }

    fn bytes(ctx: &Ctx, share: &Share) -> Result<Vec<u8>, &'static str> {
        ctx.get_blob(BLOBS, &share.id)
            .ok()
            .flatten()
            .filter(|bytes| bytes.len() as u64 == share.size)
            .ok_or("unavailable")
    }

    fn serve(&self, ctx: &Ctx, message: &Inbound) -> Result<(Value, Vec<u8>), &'static str> {
        let token = opt_arg(&message.body, "token");
        if !is_hex(token, SHARE_TOKEN_LEN * 2) {
            return Err("not_found");
        }
        let share = self.find(ctx, token, Some(&message.from))?;
        let offset = message
            .body
            .get("offset")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        if offset > share.size {
            return Err("unavailable");
        }
        let bytes = Self::bytes(ctx, &share)?;
        let end = (offset + CHUNK).min(share.size);
        Ok((
            json!({
                "name": share.name,
                "label": share.label,
                "mime": share.mime,
                "size": share.size,
                "digest": share.digest,
                "expires_ms": share.expires_ms,
            }),
            bytes[offset as usize..end as usize].to_vec(),
        ))
    }

    pub(super) fn fetch(
        &self,
        ctx: &Ctx,
        publisher: &str,
        token: &str,
        deadline: Deadline,
    ) -> Res<Reply> {
        let corrupt = || fail("verification_failed", "shared content failed verification");
        if publisher == ctx.me() {
            let share = self.find(ctx, token, None).map_err(rpc::describe)?;
            let bytes = Self::bytes(ctx, &share).map_err(rpc::describe)?;
            if digest_hex(&bytes)? != share.digest {
                return Err(corrupt());
            }
            return Ok(content(
                json!({
                    "publisher": publisher,
                    "local": true,
                    "legacy": false,
                    "name": share.name,
                    "label": share.label,
                    "mime": share.mime,
                    "size": share.size,
                    "digest": share.digest,
                    "expires_ms": share.expires_ms,
                }),
                bytes,
            ));
        }
        rpc::reachable(ctx, publisher)?;
        let _slot = self.rpc.waiter()?;
        let ask = |offset: u64| {
            self.rpc.call(
                ctx,
                publisher,
                "shares",
                "fetch",
                json!({ "token": token, "offset": offset }),
                deadline,
            )
        };
        let first = ask(0)?;
        let meta = &first.body;
        let size = meta
            .get("size")
            .and_then(Value::as_u64)
            .ok_or_else(corrupt)?;
        if size > MAX_SHARE_BYTES {
            return Err(fail("too_large", "shared content exceeds 16 MiB"));
        }
        let name = clean_name(opt_arg(meta, "name")).map_err(|_| corrupt())?;
        let mime = clean_mime(opt_arg(meta, "mime")).map_err(|_| corrupt())?;
        let label = text(opt_arg(meta, "label"), MAX_LABEL, "label").map_err(|_| corrupt())?;
        let digest = opt_arg(meta, "digest").to_owned();
        let expires = meta.get("expires_ms").and_then(Value::as_u64).unwrap_or(0);
        let mut bytes = first.payload;
        if bytes.len() as u64 != size.min(CHUNK) {
            return Err(corrupt());
        }
        while (bytes.len() as u64) < size {
            let offset = bytes.len() as u64;
            let next = ask(offset)?;
            if next.payload.len() as u64 != (size - offset).min(CHUNK)
                || opt_arg(&next.body, "digest") != digest
            {
                return Err(corrupt());
            }
            bytes.extend(next.payload);
        }
        if digest_hex(&bytes)? != digest {
            return Err(corrupt());
        }
        Ok(content(
            json!({
                "publisher": publisher,
                "local": false,
                "legacy": false,
                "name": name,
                "label": label,
                "mime": mime,
                "size": size,
                "digest": digest,
                "expires_ms": expires,
            }),
            bytes,
        ))
    }

    /// Resolves a pre-token `share-N` link from this node's own records.
    pub(super) fn legacy(ctx: &Ctx, id: &str) -> Res<Reply> {
        let link = locked(&ctx.daemon.extras)
            .share_links()
            .iter()
            .find(|link| link.id == id)
            .cloned()
            .ok_or_else(|| {
                fail(
                    "legacy_not_found",
                    "older share links open only on the device that created them",
                )
            })?;
        if link.expires_at_ms != 0 && link.expires_at_ms <= ctx.now() {
            return Err(rpc::describe("expired"));
        }
        let read =
            net_api::ApiStateSource::read_share_link(&ctx.daemon, id, 0).map_err(|error| {
                let message = error.to_string();
                if message.contains("exceeds read limit") {
                    fail("too_large", message)
                } else {
                    fail("content_unavailable", message)
                }
            })?;
        let name = std::path::Path::new(&read.target)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(id)
            .to_owned();
        let mime = if read.kind == "site" {
            "text/html; charset=utf-8"
        } else {
            walk::mime(&name)
        };
        Ok(content(
            json!({
                "publisher": ctx.me(),
                "local": true,
                "legacy": true,
                "legacy_id": id,
                "legacy_kind": read.kind,
                "name": name,
                "label": if read.label.is_empty() { name.clone() } else { read.label },
                "mime": mime,
                "size": read.content.len(),
                "digest": digest_hex(&read.content)?,
                "expires_ms": link.expires_at_ms,
            }),
            read.content,
        ))
    }
}

impl Feature for Shares {
    fn name(&self) -> &'static str {
        "shares"
    }

    fn call(&self, ctx: &Ctx, op: &str, args: Value, payload: &[u8]) -> WfResult<Reply> {
        let value = match op {
            "list" => self.list(ctx),
            "create" => self.create(ctx, args, payload)?,
            "revoke" => self.revoke(ctx, arg(&args, "id")?)?,
            "remove" => self.forget(ctx, arg(&args, "id")?)?,
            "fetch" => match Link::parse(arg(&args, "link")?) {
                Ok(Link::Share { endpoint, token }) => {
                    let deadline = Deadline::from_args(ctx, &args);
                    return Ok(self.fetch(ctx, &endpoint, &token, deadline)?);
                }
                Ok(Link::LegacyShare(id)) => return Ok(Self::legacy(ctx, &id)?),
                _ => return Err(fail("invalid_link", "this is not a share link").into()),
            },
            _ => return Err(unknown(op)),
        };
        Ok(value.into())
    }

    fn snapshot(&self, ctx: &Ctx) -> Value {
        let now = ctx.now();
        let active = locked(&self.doc)
            .shares
            .iter()
            .filter(|s| s.status(now) == Status::Active)
            .count();
        json!({ "active": active })
    }

    fn receive(&self, ctx: &Ctx, message: Inbound) -> WfResult<()> {
        match message.op.as_str() {
            "fetch" => rpc::serve(&self.rpc, ctx, "shares", &message, || {
                self.serve(ctx, &message)
            }),
            "answer" => {
                self.rpc.complete(message);
                Ok(())
            }
            _ => Err(invalid("unexpected shares message")),
        }
    }

    fn tick(&self, ctx: &Ctx) {
        let now = ctx.now();
        let mut doc = locked(&self.doc);
        let mut any = false;
        for share in &mut doc.shares {
            if share.status == Status::Active && share.status(now) == Status::Expired {
                share.end(ctx, Status::Expired, now);
                any = true;
            }
        }
        if any {
            doc.prune();
            drop(ctx.save(DOC, &*doc));
        }
    }

    fn allowed_when_stopped(&self, op: &str) -> bool {
        matches!(op, "revoke" | "remove")
    }
}
