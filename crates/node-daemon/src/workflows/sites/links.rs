// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! One entry point that resolves `p2p://` links.

use std::sync::Arc;

use net_web::publication::{Link, LinkError, MAX_LINK_BYTES, encode_path};
use serde_json::{Value, json};

use super::super::util::*;
use super::super::{Ctx, Feature, Reply, unknown};
use super::Sites;
use super::rpc::{Deadline, Fail, fail};
use super::shares::Shares;

const MAX_TEXT: usize = 64 * 1024;
const MAX_FOUND: usize = 32;

pub(super) struct Links {
    pub(super) sites: Arc<Sites>,
    pub(super) shares: Arc<Shares>,
}

fn kind(link: &Link) -> &'static str {
    match link {
        Link::Site { .. } => "site",
        Link::Share { .. } | Link::LegacyShare(_) => "share",
        Link::Contact(_) => "contact",
    }
}

/// A sync invite link, which the sync feature interprets.
fn sync_link(text: &str) -> Option<&str> {
    let text = text.trim();
    (text.len() <= MAX_LINK_BYTES
        && text.starts_with("p2p://sync/")
        && !text.chars().any(|c| c.is_control() || c.is_whitespace()))
    .then_some(text)
}

/// Asks the owning feature to interpret a link. `Ok(None)` means that
/// feature is not available here.
fn delegate(ctx: &Ctx, op: &str, link: &str) -> Result<Option<Value>, Fail> {
    let feature = op.split('.').next().unwrap_or("");
    if ctx.feature(feature).is_none() {
        return Ok(None);
    }
    match ctx.invoke(op, json!({ "link": link }), &[]) {
        Ok(reply) => Ok(Some(reply.value)),
        Err(crate::error::DaemonError::Config(message))
            if message.starts_with("unknown operation") =>
        {
            Ok(None)
        }
        Err(crate::error::DaemonError::Config(message)) => Err(fail("invalid_link", message)),
        Err(error) => Err(error.into()),
    }
}

fn parse_link(text: &str) -> Result<Link, Fail> {
    Link::parse(text).map_err(|error| match error {
        LinkError::Invalid => fail("invalid_link", "this is not a valid p2p:// link"),
        LinkError::Unsupported => fail("unsupported_link", "this kind of link is not supported"),
    })
}

fn describe(link: &Link) -> Value {
    match link {
        Link::Site { id, path } => json!({
            "kind": "site",
            "id": id.to_string(),
            "publisher": id.publisher(),
            "path": path,
            "link": format!("p2p://site/{id}{}", encode_path(path)),
        }),
        Link::Share { endpoint, token } => json!({
            "kind": "share",
            "publisher": endpoint,
            "legacy": false,
            "link": net_web::publication::share_link(endpoint, token),
        }),
        Link::LegacyShare(id) => json!({
            "kind": "share",
            "legacy": true,
            "legacy_id": id,
            "link": format!("p2p://share/{id}"),
        }),
        Link::Contact(raw) => json!({ "kind": "contact", "link": raw }),
    }
}

fn failure(kind: &str, error: &Fail) -> Reply {
    json!({
        "ok": false,
        "kind": kind,
        "error": { "code": error.code, "message": error.message },
    })
    .into()
}

/// Finds supported links in message text. Offsets are UTF-16 code units.
fn find(text: &str) -> Value {
    let mut end = text.len().min(MAX_TEXT);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let text = &text[..end];
    let lower = text.to_ascii_lowercase();
    let mut found = Vec::new();
    let mut at = 0;
    while found.len() < MAX_FOUND {
        let Some(offset) = lower[at..].find("p2p://") else {
            break;
        };
        let start = at + offset;
        let rest = &text[start..];
        let len = rest
            .find(|c: char| c.is_whitespace() || c.is_control() || "<>\"'`".contains(c))
            .unwrap_or(rest.len());
        at = start + len;
        if len > MAX_LINK_BYTES
            || text[..start]
                .chars()
                .next_back()
                .is_some_and(char::is_alphanumeric)
        {
            continue;
        }
        let candidate = rest[..len].trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '}']);
        let entry = match Link::parse(candidate) {
            Ok(link) => Some(describe(&link)),
            Err(_) => sync_link(candidate).map(|raw| json!({ "kind": "sync", "link": raw })),
        };
        if let Some(mut entry) = entry {
            let begin = text[..start].encode_utf16().count();
            entry["start"] = json!(begin);
            entry["end"] = json!(begin + candidate.encode_utf16().count());
            found.push(entry);
        }
    }
    json!({ "links": found })
}

impl Links {
    fn open(&self, ctx: &Ctx, args: &Value) -> Reply {
        if let Some(raw) = sync_link(opt_arg(args, "link")) {
            return match delegate(ctx, "sync.invite.preview", raw) {
                Ok(Some(invite)) => {
                    json!({ "ok": true, "kind": "sync", "link": raw, "invite": invite }).into()
                }
                Ok(None) => failure(
                    "unknown",
                    &fail("unsupported_link", "this kind of link is not supported"),
                ),
                Err(error) => failure("sync", &error),
            };
        }
        let link = match parse_link(opt_arg(args, "link")) {
            Ok(link) => link,
            Err(error) => return failure("unknown", &error),
        };
        let kind = kind(&link);
        let deadline = Deadline::from_args(ctx, args);
        let result = match &link {
            Link::Contact(raw) => delegate(ctx, "contacts.link.preview", raw)
                .map(|contact| Reply::from(json!({ "contact": contact }))),
            Link::Share { endpoint, token } => self.shares.fetch(ctx, endpoint, token, deadline),
            Link::LegacyShare(id) => Shares::legacy(ctx, id),
            Link::Site { id, path } => {
                if args.get("preview").and_then(Value::as_bool) == Some(true) {
                    let mut request = json!({ "id": id.to_string(), "path": path });
                    if let Some(wait) = args.get("timeout_ms") {
                        request["timeout_ms"] = wait.clone();
                    }
                    self.sites
                        .preview_open(ctx, &request, deadline)
                        .and_then(|preview| {
                            let site = self.sites.get(ctx, &request)?;
                            Ok(Reply::from(json!({ "site": site, "preview": preview })))
                        })
                } else {
                    self.sites.fetch_local(ctx, *id, path, deadline)
                }
            }
        };
        match result {
            Ok(mut reply) => {
                let mut value = describe(&link);
                value["ok"] = json!(true);
                if kind == "share" {
                    value["share"] = reply.value;
                } else if let (Some(out), Value::Object(extra)) =
                    (value.as_object_mut(), reply.value)
                {
                    out.extend(extra);
                }
                reply.value = value;
                reply
            }
            Err(error) => failure(kind, &error),
        }
    }
}

impl Feature for Links {
    fn name(&self) -> &'static str {
        "links"
    }

    fn call(&self, ctx: &Ctx, op: &str, args: Value, _payload: &[u8]) -> WfResult<Reply> {
        match op {
            "open" => Ok(self.open(ctx, &args)),
            "get" if sync_link(opt_arg(&args, "link")).is_some() => Ok(json!({
                "ok": true,
                "kind": "sync",
                "link": opt_arg(&args, "link").trim(),
            })
            .into()),
            "get" => Ok(match parse_link(opt_arg(&args, "link")) {
                Ok(link) => {
                    let mut value = describe(&link);
                    value["ok"] = json!(true);
                    value.into()
                }
                Err(error) => failure("unknown", &error),
            }),
            "list" => Ok(find(opt_arg(&args, "text")).into()),
            _ => Err(unknown(op)),
        }
    }
}
