// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Local transfer and file operations.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};

use net_resource::{
    EndReason, MAX_DESCRIPTOR_MESSAGE_BYTES, MAX_DESCRIPTOR_MIME_BYTES, MAX_DESCRIPTOR_NAME_BYTES,
    OfferDescriptor, ResourceId, TransferPurpose, valid_file_name, valid_message_id, valid_mime,
};
use serde_json::{Value, json};

use super::super::util::*;
use super::super::{Ctx, Reply, unknown};
use super::{MAX_RELEASED, Meta, NAME, State, Transfers, find, links, peer_id, refused, runtime};
use super::{set_meta, share_link, update_files};
use crate::resource::{
    MAX_OFFERS, MAX_OFFERS_PER_PEER, MAX_SENDS, MAX_TRANSFER_BYTES, ResourceRuntime,
    TransferRecord, TransferState,
};
use crate::workspace::{
    AttachmentRecord, MAX_ATTACHMENTS, MAX_FILE_REFS, MAX_FILE_STORE_BYTES, NewFile,
    WorkspaceExtrasStore,
};

const DEFAULT_MIME: &str = "application/octet-stream";
const MAX_RELEASE: usize = 4096;

pub(super) fn limits() -> Value {
    json!({
        "max_file_bytes": MAX_TRANSFER_BYTES,
        "max_name_bytes": MAX_DESCRIPTOR_NAME_BYTES,
        "max_mime_bytes": MAX_DESCRIPTOR_MIME_BYTES,
        "max_message_id_bytes": MAX_DESCRIPTOR_MESSAGE_BYTES,
        "max_offers_per_peer": MAX_OFFERS_PER_PEER,
        "max_offers": MAX_OFFERS,
        "max_outgoing": MAX_SENDS,
        "max_files": MAX_ATTACHMENTS,
        "max_store_bytes": MAX_FILE_STORE_BYTES,
        "max_refs_per_file": MAX_FILE_REFS,
        "purposes": ["file", "attachment", "voice_note", "video_note"],
    })
}

fn clean_name(name: &str) -> WfResult<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if valid_file_name(&name) {
        Ok(name)
    } else {
        Err(invalid(
            "name must be a file name of 1 to 255 bytes without path separators",
        ))
    }
}

fn clean_mime(mime: &str) -> WfResult<String> {
    let mime = mime.trim();
    if mime.is_empty() {
        return Ok(DEFAULT_MIME.to_owned());
    }
    if valid_mime(mime) {
        Ok(mime.to_owned())
    } else {
        Err(invalid("mime must look like type/subtype"))
    }
}

fn check_size(bytes: &[u8]) -> WfResult<()> {
    if bytes.is_empty() {
        return Err(invalid("empty files cannot be transferred"));
    }
    if bytes.len() as u64 > MAX_TRANSFER_BYTES {
        return Err(invalid("file exceeds the 8 MiB limit"));
    }
    Ok(())
}

fn purpose_arg(args: &Value, fallback: TransferPurpose) -> WfResult<TransferPurpose> {
    match opt_arg(args, "purpose") {
        "" => Ok(fallback),
        other => TransferPurpose::parse(other)
            .ok_or_else(|| invalid("purpose must be file, attachment, voice_note, or video_note")),
    }
}

fn flag(args: &Value, key: &str, fallback: bool) -> WfResult<bool> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(fallback),
        Some(Value::Bool(value)) => Ok(*value),
        Some(_) => Err(invalid(format!("{key} must be true or false"))),
    }
}

fn optional(value: &str) -> Value {
    if value.is_empty() {
        Value::Null
    } else {
        json!(value)
    }
}

fn live_file<'a>(files: &'a WorkspaceExtrasStore, id: &str) -> Option<&'a AttachmentRecord> {
    files.file(id).filter(|file| file.state != "deleted")
}

fn file_view(files: &WorkspaceExtrasStore, file: &AttachmentRecord) -> Value {
    let meta = files.file_meta(&file.id);
    let removed = file.state == "deleted";
    let purpose = if meta.purpose.is_empty() {
        "attachment"
    } else {
        meta.purpose.as_str()
    };
    json!({
        "attachment_id": file.id,
        "name": file.name,
        "mime": file.mime,
        "size": file.size,
        "direction": file.direction,
        "state": if removed { "removed" } else { file.state.as_str() },
        "removed": removed,
        "purpose": purpose,
        "peer": optional(&meta.peer),
        "conversation": file.conversation,
        "message_ids": files.file_refs(&file.id),
        "transfer_id": optional(&meta.transfer),
        "digest": optional(&meta.blob),
        "created_ms": file.created_at_ms,
    })
}

fn view(runtime: &ResourceRuntime, files: &WorkspaceExtrasStore, t: &TransferRecord) -> Value {
    let meta = Meta::of(t);
    let removed = meta.removed
        || (!meta.attachment_id.is_empty() && live_file(files, &meta.attachment_id).is_none());
    let available = !removed
        && if meta.attachment_id.is_empty() {
            runtime.holds_bytes(&t.id)
        } else {
            true
        };
    let state = match t.state {
        TransferState::Active if t.incoming => "receiving",
        TransferState::Active => "sending",
        other => other.as_str(),
    };
    let cancellable = matches!(t.state, TransferState::Pending | TransferState::Active);
    json!({
        "id": t.id,
        "ref": runtime.wire_id(&t.id),
        "resource_id": t.resource_id,
        "direction": if t.incoming { "incoming" } else { "outgoing" },
        "peer": t.peer,
        "state": state,
        "name": t.name,
        "mime": t.mime,
        "purpose": t.purpose,
        "size": t.size,
        "bytes_transferred": t.progress,
        "digest": t.digest,
        "verification": t.verification,
        "message_id": optional(&meta.linked),
        "attachment_id": optional(&meta.attachment_id),
        "request_id": optional(&meta.request_id),
        "auto_accepted": meta.auto_accepted,
        "reason": optional(&t.reason),
        "ended_by": if t.reason.is_empty() {
            Value::Null
        } else if t.ended_by_peer {
            json!("peer")
        } else {
            json!("local")
        },
        "cancel_pending": runtime.cancel_pending(&t.id),
        "available": available,
        "removed": removed,
        "can_accept": t.incoming && t.state == TransferState::Pending,
        "can_cancel": cancellable,
        "created_ms": t.created_ms,
        "updated_ms": t.updated_ms,
    })
}

/// Snapshot of both stores, taken without nesting their locks.
struct Stores {
    files: WorkspaceExtrasStore,
}

impl Stores {
    fn load(ctx: &Ctx) -> Self {
        Self {
            files: locked(&ctx.daemon.extras).clone(),
        }
    }

    fn views(&self, ctx: &Ctx, keep: impl Fn(&TransferRecord, &Meta) -> bool) -> Vec<Value> {
        runtime(ctx, |r| {
            r.transfers()
                .iter()
                .rev()
                .filter(|t| {
                    let meta = Meta::of(t);
                    !meta.hidden && keep(t, &meta)
                })
                .map(|t| view(r, &self.files, t))
                .collect()
        })
    }
}

fn one(ctx: &Ctx, id: &str) -> WfResult<Value> {
    let stores = Stores::load(ctx);
    runtime(ctx, |r| {
        r.transfer(id)
            .map(|t| view(r, &stores.files, &t))
            .ok_or_else(|| missing("transfer not found"))
    })
}

/// What `id` or `attachment_id` names.
enum Target {
    Transfer(Box<TransferRecord>),
    File(String),
}

fn target(ctx: &Ctx, args: &Value) -> WfResult<Target> {
    let file = opt_arg(args, "attachment_id");
    if !file.is_empty() {
        return Ok(Target::File(file.to_owned()));
    }
    let id = arg(args, "id")?;
    if id.starts_with("attachment-") {
        return Ok(Target::File(id.to_owned()));
    }
    find(ctx, id).map(|t| Target::Transfer(Box::new(t)))
}

struct Content {
    info: Value,
    name: String,
    bytes: Vec<u8>,
}

fn read_file_content(ctx: &Ctx, id: &str) -> WfResult<Content> {
    let dir = super::files_dir(ctx)?;
    let files = locked(&ctx.daemon.extras);
    let file = files
        .file(id)
        .ok_or_else(|| missing("attachment not found"))?;
    if file.state == "deleted" {
        return Err(missing("this file was removed"));
    }
    Ok(Content {
        info: json!({
            "attachment_id": file.id,
            "name": file.name,
            "mime": file.mime,
            "size": file.size,
        }),
        name: file.name.clone(),
        bytes: files.read_file(dir, id)?,
    })
}

fn content(ctx: &Ctx, args: &Value) -> WfResult<Content> {
    let record = match target(ctx, args)? {
        Target::File(id) => return read_file_content(ctx, &id),
        Target::Transfer(record) => record,
    };
    let meta = Meta::of(&record);
    if meta.removed {
        return Err(missing("this file was removed"));
    }
    let bytes = if meta.attachment_id.is_empty() {
        runtime(ctx, |r| r.transfer_bytes(&record.id))
            .ok_or_else(|| missing("the content of this transfer is not available"))?
    } else {
        read_file_content(ctx, &meta.attachment_id)?.bytes
    };
    Ok(Content {
        info: json!({
            "id": record.id,
            "attachment_id": optional(&meta.attachment_id),
            "name": record.name,
            "mime": record.mime,
            "size": record.size,
            "digest": record.digest,
        }),
        name: record.name,
        bytes,
    })
}

fn destination(ctx: &Ctx, text: &str, name: &str) -> WfResult<PathBuf> {
    let path = Path::new(text);
    if text.is_empty() || text.len() > 4096 || !path.is_absolute() {
        return Err(invalid("path must be an absolute local path"));
    }
    if path.components().any(|part| part == Component::ParentDir) {
        return Err(invalid("path must not contain .."));
    }
    let (parent, leaf) = if path.is_dir() {
        (path, std::ffi::OsStr::new(name))
    } else {
        (
            path.parent().ok_or_else(|| invalid("invalid path"))?,
            path.file_name().ok_or_else(|| invalid("invalid path"))?,
        )
    };
    let parent =
        fs::canonicalize(parent).map_err(|e| invalid(format!("cannot use that folder: {e}")))?;
    let mut protected: Vec<PathBuf> = ctx.daemon.state_dir.iter().cloned().collect();
    if let Ok(config) = ctx.config() {
        protected.extend(config.store_forward.location.map(PathBuf::from));
    }
    let inside = protected
        .iter()
        .filter_map(|p| fs::canonicalize(p).ok())
        .any(|p| parent.starts_with(p));
    let marked = parent.ancestors().any(|dir| {
        [
            "netd-session.json",
            "workspace-extras.json",
            "resource-transfers.json",
        ]
        .iter()
        .any(|marker| dir.join(marker).exists())
    });
    if inside || marked {
        return Err(denied("files cannot be saved inside daemon state"));
    }
    Ok(parent.join(leaf))
}

fn write_out(path: &Path, bytes: &[u8], overwrite: bool) -> WfResult<()> {
    let failed = |e: std::io::Error| storage(format!("cannot save file: {e}"));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let existing = fs::symlink_metadata(path).ok();
    if let Some(meta) = &existing {
        if !overwrite {
            return Err(invalid("a file already exists at that path"));
        }
        if !meta.is_file() {
            return Err(invalid("only a regular file can be overwritten"));
        }
    }
    let temp = if existing.is_some() {
        path.with_file_name(format!(".quantlinks-{}.tmp", random_id()?))
    } else {
        path.to_path_buf()
    };
    let mut file = options.open(&temp).map_err(failed)?;
    let mut result = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if result.is_ok() && existing.is_some() {
        result = fs::rename(&temp, path);
    }
    if let Err(error) = result {
        drop(fs::remove_file(&temp));
        return Err(failed(error));
    }
    Ok(())
}

impl Transfers {
    pub(super) fn operate(
        &self,
        ctx: &Ctx,
        state: &mut State,
        op: &str,
        args: &Value,
        payload: &[u8],
    ) -> WfResult<Reply> {
        let value = match op {
            "upload" => Self::upload(ctx, args, payload)?,
            "send" => Self::send(ctx, args, payload)?,
            "list" => {
                self.link_pending(ctx, state);
                Self::list(ctx, args)
            }
            "get" => one(ctx, &find(ctx, arg(args, "id")?)?.id)?,
            "for_message" | "message.list" => {
                self.link_pending(ctx, state);
                Self::for_message(ctx, args)?
            }
            "files.list" => Self::list_files(ctx, args),
            "files.get" => {
                let id = match opt_arg(args, "attachment_id") {
                    "" => arg(args, "id")?,
                    id => id,
                };
                let files = locked(&ctx.daemon.extras);
                let file = files
                    .file(id)
                    .ok_or_else(|| missing("attachment not found"))?;
                file_view(&files, file)
            }
            "limits.get" => limits(),
            "accept" => {
                let record = find(ctx, arg(args, "id")?)?;
                self.accept(ctx, &record)?;
                one(ctx, &record.id)?
            }
            "decline" => {
                let record = find(ctx, arg(args, "id")?)?;
                self.decline(ctx, &record, EndReason::User)?;
                one(ctx, &record.id)?
            }
            "cancel" => {
                let record = find(ctx, arg(args, "id")?)?;
                self.cancel(ctx, &record, EndReason::User)?;
                one(ctx, &record.id)?
            }
            "read" => {
                let content = content(ctx, args)?;
                return Ok(Reply::with_payload(content.info, content.bytes));
            }
            "save" => {
                let overwrite = flag(args, "overwrite", false)?;
                let content = content(ctx, args)?;
                let path = destination(ctx, arg(args, "path")?, &content.name)?;
                write_out(&path, &content.bytes, overwrite)?;
                json!({ "path": path.to_string_lossy(), "size": content.bytes.len() })
            }
            "remove" => self.remove(ctx, args)?,
            "release" => self.release(ctx, state, args)?,
            "clear" => Self::clear(ctx),
            _ => return Err(unknown(op)),
        };
        Ok(value.into())
    }

    fn upload(ctx: &Ctx, args: &Value, payload: &[u8]) -> WfResult<Value> {
        check_size(payload)?;
        let name = clean_name(arg(args, "name")?)?;
        let mime = clean_mime(opt_arg(args, "mime"))?;
        let purpose = purpose_arg(args, TransferPurpose::Attachment)?;
        let conversation = match opt_arg(args, "conversation") {
            "" => "local".to_owned(),
            other => text(other, 256, "conversation")?,
        };
        let now = ctx.now();
        update_files(ctx, |files, dir| {
            let id = files.store_file(
                dir,
                &NewFile {
                    conversation: &conversation,
                    received: false,
                    name: &name,
                    mime: &mime,
                    purpose: purpose.as_str(),
                    peer: "",
                    transfer: "",
                    share_link: "",
                    message_id: "",
                    now,
                },
                payload,
            )?;
            let file = files
                .file(&id)
                .ok_or_else(|| missing("attachment not found"))?;
            Ok(file_view(files, file))
        })
    }

    fn send(ctx: &Ctx, args: &Value, payload: &[u8]) -> WfResult<Value> {
        let peer = ctx.target(arg(args, "peer")?)?;
        let destination = peer_id(&peer)?;
        let message_id = opt_arg(args, "message_id").to_owned();
        if !valid_message_id(&message_id) {
            return Err(invalid("message_id is invalid"));
        }
        let wire_message = if message_id.is_empty() {
            String::new()
        } else {
            links::Index::load(ctx).outbound(&message_id, &peer)?
        };
        let mut attachment = opt_arg(args, "attachment_id").to_owned();
        let stored = if attachment.is_empty() {
            None
        } else {
            if !payload.is_empty() {
                return Err(invalid("send either an attachment_id or a payload"));
            }
            let files = locked(&ctx.daemon.extras);
            let file = live_file(&files, &attachment)
                .cloned()
                .ok_or_else(|| missing("attachment not found"))?;
            let refs = files.file_refs(&attachment);
            if refs.len() >= MAX_FILE_REFS && !refs.contains(&message_id) {
                return Err(unavailable("this file is attached to too many messages"));
            }
            Some((file, files.file_meta(&attachment).purpose))
        };
        let fallback = match &stored {
            Some((_, purpose)) => {
                TransferPurpose::parse(purpose).unwrap_or(TransferPurpose::Attachment)
            }
            None if !message_id.is_empty() => TransferPurpose::Attachment,
            None => TransferPurpose::File,
        };
        let purpose = purpose_arg(args, fallback)?;

        if stored.is_some() && !message_id.is_empty() {
            let repeat = runtime(ctx, |r| r.transfers()).into_iter().find(|t| {
                let meta = Meta::of(t);
                !t.incoming
                    && t.peer == peer
                    && meta.attachment_id == attachment
                    && meta.linked == message_id
                    && (t.state.live() || t.state == TransferState::Complete)
            });
            if let Some(repeat) = repeat {
                return one(ctx, &repeat.id);
            }
        }

        let pick = |key: &str, saved: Option<&str>| -> String {
            match opt_arg(args, key) {
                "" => saved.unwrap_or("").to_owned(),
                given => given.to_owned(),
            }
        };
        let saved = stored.as_ref().map(|(file, _)| file);
        let name = clean_name(&pick("name", saved.map(|f| f.name.as_str())))?;
        let mut mime = pick("mime", saved.map(|f| f.mime.as_str()));
        if opt_arg(args, "mime").is_empty() && !mime.is_empty() && !valid_mime(&mime) {
            mime.clear();
        }
        let mime = clean_mime(&mime)?;
        let bytes = if stored.is_some() {
            read_file_content(ctx, &attachment)?.bytes
        } else {
            payload.to_vec()
        };
        check_size(&bytes)?;

        let created = stored.is_none() && purpose != TransferPurpose::File;
        if created {
            let now = ctx.now();
            attachment = update_files(ctx, |files, dir| {
                files.store_file(
                    dir,
                    &NewFile {
                        conversation: &peer,
                        received: false,
                        name: &name,
                        mime: &mime,
                        purpose: purpose.as_str(),
                        peer: &peer,
                        transfer: "",
                        share_link: "",
                        message_id: "",
                        now,
                    },
                    &bytes,
                )
            })?;
        }
        let resource = ResourceId::from_content(&bytes).map_err(refused)?;
        let meta = Meta {
            attachment_id: attachment.clone(),
            linked: message_id.clone(),
            seen: true,
            ..Meta::default()
        };
        let descriptor = OfferDescriptor {
            transfer: resource,
            purpose,
            name,
            mime,
            message_id: wire_message,
        };
        let started = runtime(ctx, |r| {
            r.start_described(destination, bytes, descriptor, meta.value())
        })
        .map_err(refused)
        .and_then(|record| {
            if !attachment.is_empty() {
                let link = share_link(&record.resource_id);
                let marked = update_files(ctx, |files, _| {
                    files.file_sent(&attachment, &peer, &message_id, &link)
                });
                if let Err(error) = marked {
                    drop(runtime(ctx, |r| r.cancel_transfer(&record.id)));
                    return Err(error);
                }
            }
            Ok(record)
        });
        match started {
            Ok(record) => {
                ctx.daemon.wake_transport_worker();
                one(ctx, &record.id)
            }
            Err(error) => {
                if created {
                    drop(update_files(ctx, |files, dir| {
                        files.remove_file(dir, &attachment)
                    }));
                }
                Err(error)
            }
        }
    }

    fn list(ctx: &Ctx, args: &Value) -> Value {
        let message = opt_arg(args, "message_id");
        let peer = opt_arg(args, "peer");
        let direction = opt_arg(args, "direction");
        let wanted = opt_arg(args, "state");
        let mut list = Stores::load(ctx).views(ctx, |t, meta| {
            (message.is_empty() || meta.linked == message)
                && (peer.is_empty() || t.peer.eq_ignore_ascii_case(peer))
                && match direction {
                    "incoming" => t.incoming,
                    "outgoing" => !t.incoming,
                    _ => true,
                }
                && (wanted != "live" || t.state.live())
        });
        if !wanted.is_empty() && wanted != "live" {
            list.retain(|t| t["state"] == wanted);
        }
        json!({ "transfers": list, "limits": limits() })
    }

    fn for_message(ctx: &Ctx, args: &Value) -> WfResult<Value> {
        let ids: Vec<String> = match args.get("message_ids") {
            Some(Value::Array(_)) => parse(args["message_ids"].clone())?,
            _ => vec![arg(args, "message_id")?.to_owned()],
        };
        if ids.len() > MAX_RELEASE {
            return Err(invalid("too many message ids"));
        }
        let stores = Stores::load(ctx);
        let mut out = serde_json::Map::new();
        let mut grouped: BTreeMap<String, Vec<Value>> = ids
            .iter()
            .filter(|id| !id.is_empty())
            .map(|id| (id.clone(), Vec::new()))
            .collect();
        runtime(ctx, |r| {
            for t in r.transfers() {
                let meta = Meta::of(&t);
                if meta.hidden {
                    continue;
                }
                if let Some(items) = grouped.get_mut(&meta.linked) {
                    let mut item = view(r, &stores.files, &t);
                    item["transfer_id"] = json!(t.id);
                    items.push(item);
                }
            }
        });
        for file in stores.files.attachments() {
            for id in stores.files.file_refs(&file.id) {
                let Some(items) = grouped.get_mut(&id) else {
                    continue;
                };
                if items
                    .iter()
                    .any(|item| item["attachment_id"] == file.id.as_str())
                {
                    continue;
                }
                let mut item = file_view(&stores.files, file);
                item["id"] = Value::Null;
                item["transfer_id"] = Value::Null;
                item["message_id"] = json!(id);
                item["available"] = json!(file.state != "deleted");
                items.push(item);
            }
        }
        for (id, items) in grouped {
            out.insert(id, Value::Array(items));
        }
        let single = ids
            .first()
            .and_then(|id| out.get(id))
            .cloned()
            .unwrap_or_else(|| json!([]));
        Ok(json!({ "attachments": single, "messages": out }))
    }

    fn list_files(ctx: &Ctx, args: &Value) -> Value {
        let direction = opt_arg(args, "direction");
        let conversation = opt_arg(args, "conversation");
        let wanted = opt_arg(args, "state");
        let files = locked(&ctx.daemon.extras);
        let list: Vec<Value> = files
            .attachments()
            .iter()
            .rev()
            .filter(|f| f.state != "deleted")
            .filter(|f| direction.is_empty() || f.direction == direction)
            .filter(|f| conversation.is_empty() || f.conversation == conversation)
            .filter(|f| wanted.is_empty() || f.state == wanted)
            .map(|f| file_view(&files, f))
            .collect();
        json!({ "files": list })
    }

    fn remove(&self, ctx: &Ctx, args: &Value) -> WfResult<Value> {
        let file = match target(ctx, args)? {
            Target::File(id) => id,
            Target::Transfer(record) => {
                let mut meta = Meta::of(&record);
                if record.state == TransferState::Verifying {
                    return Err(unavailable("this transfer is being stored; try again"));
                }
                if meta.attachment_id.is_empty() {
                    if record.state.live() {
                        self.cancel(ctx, &record, EndReason::User)?;
                    }
                    runtime(ctx, |r| r.forget_bytes(&record.id));
                    let mut placeholders = Vec::new();
                    if meta.linked.is_empty() || record.state != TransferState::Complete {
                        meta.hidden = true;
                    } else {
                        meta.removed = true;
                        placeholders.push(meta.linked.clone());
                    }
                    set_meta(ctx, &record.id, &meta);
                    return Ok(json!({
                        "removed": true,
                        "attachment_id": null,
                        "placeholders": placeholders,
                    }));
                }
                meta.attachment_id
            }
        };
        let (existed, placeholders) = update_files(ctx, |files, dir| {
            let entry = files
                .file(&file)
                .ok_or_else(|| missing("attachment not found"))?;
            if entry.state == "deleted" {
                return Ok((false, files.file_refs(&file)));
            }
            Ok((true, files.remove_file(dir, &file)?))
        })?;
        for record in runtime(ctx, |r| r.transfers()) {
            let mut meta = Meta::of(&record);
            if meta.attachment_id != file {
                continue;
            }
            if record.state.live() {
                drop(self.cancel(ctx, &record, EndReason::User));
            }
            meta.removed = true;
            meta.hidden = meta.linked.is_empty();
            set_meta(ctx, &record.id, &meta);
        }
        Ok(json!({
            "removed": existed,
            "attachment_id": file,
            "placeholders": placeholders,
        }))
    }

    fn release(&self, ctx: &Ctx, state: &mut State, args: &Value) -> WfResult<Value> {
        let ids: Vec<String> = parse(
            args.get("message_ids")
                .cloned()
                .ok_or_else(|| invalid("message_ids is required"))?,
        )?;
        if ids.len() > MAX_RELEASE || ids.iter().any(|id| id.len() > 256) {
            return Err(invalid("message_ids is outside limits"));
        }
        let remove = flag(args, "remove_files", true)?;
        self.link_pending(ctx, state);
        let mut cancelled = Vec::new();
        for record in runtime(ctx, |r| r.transfers()) {
            let mut meta = Meta::of(&record);
            // The caller may have deleted the message before it was linked.
            if record.incoming
                && meta.linked.is_empty()
                && !meta.detached
                && !record.message_id.is_empty()
                && ids.contains(&record.message_id)
            {
                meta.linked.clone_from(&record.message_id);
            }
            if meta.linked.is_empty() || !ids.contains(&meta.linked) {
                continue;
            }
            let stoppable = matches!(record.state, TransferState::Pending | TransferState::Active);
            // An unanswered offer for a deleted message has nowhere to go.
            if stoppable && (remove || (record.incoming && record.state == TransferState::Pending))
            {
                drop(self.cancel(ctx, &record, EndReason::User));
                cancelled.push(record.id.clone());
            }
            if remove && record.state == TransferState::Verifying {
                meta.discard = true;
            }
            if remove && meta.attachment_id.is_empty() {
                runtime(ctx, |r| r.forget_bytes(&record.id));
            }
            meta.linked.clear();
            meta.detached = true;
            meta.hidden = meta.hidden || meta.removed;
            set_meta(ctx, &record.id, &meta);
        }
        let (removed, kept) = if ctx.daemon.state_dir.is_some() {
            update_files(ctx, |files, dir| files.release_files(dir, &ids, remove))?
        } else {
            (Vec::new(), Vec::new())
        };
        for record in runtime(ctx, |r| r.transfers()) {
            let mut meta = Meta::of(&record);
            if removed.contains(&meta.attachment_id) {
                if matches!(record.state, TransferState::Pending | TransferState::Active) {
                    drop(self.cancel(ctx, &record, EndReason::User));
                    cancelled.push(record.id.clone());
                }
                meta.removed = true;
                meta.hidden = true;
                set_meta(ctx, &record.id, &meta);
            }
        }
        for id in ids {
            if !id.is_empty() && !state.released.messages.contains(&id) {
                state.released.messages.push_back(id);
            }
        }
        while state.released.messages.len() > MAX_RELEASED {
            state.released.messages.pop_front();
        }
        ctx.save(NAME, &state.released)?;
        Ok(json!({ "removed": removed, "kept": kept, "cancelled": cancelled }))
    }

    /// Hides finished transfers from listings. Message links survive.
    fn clear(ctx: &Ctx) -> Value {
        let mut cleared = 0;
        for record in runtime(ctx, |r| r.transfers()) {
            let mut meta = Meta::of(&record);
            if record.state.live() || meta.hidden || !meta.linked.is_empty() {
                continue;
            }
            runtime(ctx, |r| r.forget_bytes(&record.id));
            meta.hidden = true;
            set_meta(ctx, &record.id, &meta);
            cleared += 1;
        }
        json!({ "cleared": cleared })
    }
}
