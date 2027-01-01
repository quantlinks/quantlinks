// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Signed sites with publisher-enforced visibility, verified on-demand
//! fetching, isolated previews, share links, and link resolution.

#[path = "sites/fetch.rs"]
mod fetch;
#[path = "sites/links.rs"]
mod links;
#[path = "sites/picker.rs"]
mod picker;
#[path = "sites/preview.rs"]
mod preview;
#[path = "sites/rpc.rs"]
mod rpc;
#[path = "sites/shares.rs"]
mod shares;
#[path = "sites/walk.rs"]
mod walk;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use net_auth::DidKey;
use net_crypto::SignatureKeyPair;
use net_web::publication::{
    MAX_DESCRIPTION_BYTES, MAX_PUBLICATIONS, MAX_PUBLISHED_ASSET_BYTES, MAX_PUBLISHED_ASSETS,
    MAX_PUBLISHED_MANIFEST_BYTES, MAX_PUBLISHED_SITE_BYTES, MAX_TITLE_BYTES, Publication,
    PublicationId, PublicationSet, SignedPublication, asset_root, check_published_manifest,
};
use net_web::{SignedSiteManifest, SiteAsset, SiteManifest};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use self::rpc::{Deadline, Res, Rpc, fail};
use super::util::*;
use super::{Ctx, Feature, Inbound, Reply, unknown};
use crate::role::Surface;

const DOC: &str = "sites";
const BLOBS: &str = "sites";
const MAX_SELECTED: usize = 256;
const MAX_TOMBSTONES: usize = 32;
const MAX_HOSTED_BYTES: u64 = 512 * 1024 * 1024;
const REFRESH_MS: u64 = 60_000;

pub(crate) fn open(ctx: &Ctx) -> WfResult<Vec<Arc<dyn Feature>>> {
    if !ctx.supports(Surface::UserIdentity) {
        return Ok(Vec::new());
    }
    let rpc = Arc::new(Rpc::default());
    let sites = Sites::load(ctx, Arc::clone(&rpc))?;
    let shares = Arc::new(shares::Shares::load(ctx, rpc)?);
    let links = Arc::new(links::Links {
        sites: Arc::clone(&sites),
        shares: Arc::clone(&shares),
    });
    Ok(vec![Arc::new(SitesFeature(sites)), shares, links])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Visibility {
    Public,
    #[default]
    Contacts,
    Selected,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Audience {
    visibility: Visibility,
    selected: BTreeSet<String>,
}

impl Audience {
    fn build(ctx: &Ctx, visibility: Visibility, selected: &[String]) -> Res<Self> {
        if visibility != Visibility::Selected {
            return Ok(Self {
                visibility,
                selected: BTreeSet::new(),
            });
        }
        if selected.len() > MAX_SELECTED {
            return Err(fail("invalid_request", "too many selected people"));
        }
        let selected = selected
            .iter()
            .map(|peer| ctx.target(peer))
            .collect::<WfResult<BTreeSet<_>>>()?;
        Ok(Self {
            visibility,
            selected,
        })
    }

    fn admits(&self, ctx: &Ctx, peer: &str) -> bool {
        if ctx.is_blocked(peer) {
            return false;
        }
        match self.visibility {
            Visibility::Public => true,
            Visibility::Contacts => ctx.is_contact(peer),
            Visibility::Selected => self.selected.contains(peer),
        }
    }
}

/// Persisted form of a hosted site.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Stored {
    id: String,
    record: String,
    audience: Audience,
    source: String,
    created_ms: u64,
    blobs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Mark {
    sequence: u64,
    digest: String,
    seen_ms: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Doc {
    hosted: Vec<Stored>,
    /// Newest revision accepted for each remote site.
    marks: BTreeMap<String, Mark>,
}

/// A verified revision held in memory.
struct Revision {
    id: String,
    publisher: String,
    signed: SignedPublication,
    record: Vec<u8>,
    manifest_bytes: Vec<u8>,
    manifest: Option<SiteManifest>,
}

impl Revision {
    fn decode(record: Vec<u8>, manifest_bytes: Vec<u8>) -> Res<Self> {
        let broken = |error: net_web::WebError| fail("verification_failed", error.to_string());
        let set = PublicationSet::decode(&record).map_err(broken)?;
        let [signed] = set.records() else {
            return Err(fail("verification_failed", "expected one publication"));
        };
        let manifest = if signed.record().withdrawn {
            None
        } else {
            Some(set.open_manifest(&manifest_bytes).map_err(broken)?.manifest)
        };
        Ok(Self {
            id: signed.id().to_string(),
            publisher: signed.id().publisher(),
            signed: signed.clone(),
            record,
            manifest_bytes,
            manifest,
        })
    }

    fn body(&self) -> &Publication {
        self.signed.record()
    }

    fn assets(&self) -> &[SiteAsset] {
        self.manifest
            .as_ref()
            .map_or(&[], |manifest| manifest.assets.as_slice())
    }

    /// Maps a request path to an asset index.
    fn find(&self, path: &str) -> Option<usize> {
        let assets = self.assets();
        let exact = |wanted: &str| assets.iter().position(|asset| asset.path == wanted);
        if path.is_empty() || path == "/" {
            return exact(&self.body().entry);
        }
        if path.ends_with('/') {
            return exact(&format!("{path}index.html"))
                .or_else(|| exact(&format!("{path}index.htm")));
        }
        exact(path).or_else(|| exact(&format!("{path}.html")))
    }
}

struct Hosted {
    stored: Stored,
    revision: Arc<Revision>,
}

#[derive(Default)]
struct State {
    hosted: BTreeMap<String, Hosted>,
    marks: BTreeMap<String, Mark>,
    remote: fetch::Remote,
}

impl State {
    fn doc(&self) -> Doc {
        Doc {
            hosted: self.hosted.values().map(|h| h.stored.clone()).collect(),
            marks: self.marks.clone(),
        }
    }

    fn save(&self, ctx: &Ctx) -> WfResult<()> {
        ctx.save(DOC, &self.doc())
    }

    fn live(&self) -> impl Iterator<Item = &Hosted> {
        self.hosted
            .values()
            .filter(|hosted| !hosted.revision.body().withdrawn)
    }

    /// Deletes blobs no hosted site references.
    fn collect(&self, ctx: &Ctx, candidates: impl IntoIterator<Item = String>) {
        let used: BTreeSet<&String> = self.hosted.values().flat_map(|h| &h.stored.blobs).collect();
        for key in candidates {
            if !used.contains(&key) {
                ctx.drop_blob(BLOBS, &key);
            }
        }
    }
}

struct Sites {
    state: Mutex<State>,
    /// Serializes local mutations, which read files outside `state`.
    writer: Mutex<()>,
    rpc: Arc<Rpc>,
    previews: preview::Previews,
    fetch_lock: Mutex<()>,
    refreshed: Mutex<u64>,
}

fn summary(signed: &SignedPublication) -> Value {
    let body = signed.record();
    json!({
        "id": signed.id().to_string(),
        "address": signed.id().address(),
        "publisher": signed.id().publisher(),
        "title": body.title,
        "description": body.description,
        "entry": body.entry,
        "sequence": body.sequence,
        "published_ms": body.published_at_ms,
        "asset_count": body.asset_count,
        "total_bytes": body.total_bytes,
    })
}

fn hosted_view(hosted: &Hosted) -> Value {
    let mut view = summary(&hosted.revision.signed);
    view["local"] = json!(true);
    view["visibility"] = json!(hosted.stored.audience.visibility);
    view["selected"] = json!(hosted.stored.audience.selected);
    view["source"] = json!(hosted.stored.source);
    view["created_ms"] = json!(hosted.stored.created_ms);
    view
}

fn asset_list(revision: &Revision) -> Value {
    revision
        .assets()
        .iter()
        .map(|asset| json!({ "path": asset.path, "size": asset.size, "mime": asset.content_type }))
        .collect()
}

fn manifest_key(body: &Publication) -> String {
    hex(&body.manifest)
}

fn site_id(args: &Value) -> Res<PublicationId> {
    let text = arg(args, "id")?.trim();
    if text.len() > 6 && text.is_char_boundary(6) && text[..6].eq_ignore_ascii_case("p2p://") {
        return match net_web::publication::Link::parse(text) {
            Ok(net_web::publication::Link::Site { id, .. }) => Ok(id),
            _ => Err(fail("invalid_link", "this is not a site address")),
        };
    }
    PublicationId::parse(&text.to_ascii_lowercase())
        .map_err(|_| fail("invalid_request", "invalid site id"))
}

fn sign_record(key: &SignatureKeyPair, body: Publication) -> Res<Vec<u8>> {
    let signed = SignedPublication::sign(body, key)
        .map_err(|error| fail("invalid_request", error.to_string()))?;
    PublicationSet::new(key.public_key(), vec![signed])
        .and_then(|set| set.encode())
        .map_err(|error| fail("internal", error.to_string()))
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct PublishArgs {
    path: String,
    title: Option<String>,
    description: Option<String>,
    entry: Option<String>,
    visibility: Option<Visibility>,
    selected: Option<Vec<String>>,
}

struct Content {
    source: String,
    manifest: Vec<u8>,
    digest: [u8; 48],
    entry: String,
    count: u64,
    total: u64,
    blobs: Vec<String>,
    skipped: usize,
}

fn normalize_path(path: &str) -> String {
    if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{path}")
    }
}

/// Reads a directory, signs its manifest, and stores the blobs.
fn ingest(
    ctx: &Ctx,
    key: &SignatureKeyPair,
    path: &str,
    entry: Option<&str>,
    previous: Option<&str>,
) -> Res<Content> {
    let walked = walk::walk(ctx, path)?;
    let broken = |error: net_web::WebError| fail("invalid_path", error.to_string());
    let mut assets = Vec::with_capacity(walked.files.len());
    for (name, bytes) in &walked.files {
        let root = asset_root(bytes).map_err(broken)?;
        assets.push(
            SiteAsset::new(name, root, bytes.len() as u64, walk::mime(name), false)
                .map_err(broken)?,
        );
    }
    let has = |name: &str| assets.iter().any(|asset| asset.path == name);
    let entry = match entry {
        Some(entry) => {
            let entry = normalize_path(entry);
            if !has(&entry) {
                return Err(fail("invalid_request", "the entry file is not in the site"));
            }
            entry
        }
        None => previous
            .into_iter()
            .chain(["/index.html", "/index.htm"])
            .find(|name| has(name))
            .map(str::to_owned)
            .or_else(|| {
                assets
                    .iter()
                    .find(|a| a.content_type.starts_with("text/html"))
                    .or_else(|| assets.first())
                    .map(|a| a.path.clone())
            })
            .unwrap_or_default(),
    };
    let did = DidKey::from_verifying_key(key.public_key().clone());
    let manifest =
        SiteManifest::new(did.clone(), did, assets, Vec::new(), Vec::new()).map_err(broken)?;
    let total = check_published_manifest(&manifest).map_err(broken)?;
    let signed = SignedSiteManifest::sign(manifest, key).map_err(broken)?;
    let (bytes, digest) = signed.verify_and_encode().map_err(broken)?;
    if bytes.len() > MAX_PUBLISHED_MANIFEST_BYTES {
        return Err(fail("too_large", "the site manifest is too large"));
    }
    let mut blobs = BTreeSet::new();
    for (asset, (_, data)) in signed.manifest.assets.iter().zip(&walked.files) {
        let name = hex(&asset.root_hash);
        if blobs.insert(name.clone()) && ctx.blob_len(BLOBS, &name) != Some(asset.size) {
            ctx.put_blob(BLOBS, &name, data)?;
        }
    }
    let name = hex(&digest);
    ctx.put_blob(BLOBS, &name, &bytes)?;
    blobs.insert(name);
    Ok(Content {
        source: path.to_owned(),
        manifest: bytes,
        digest,
        entry,
        count: signed.manifest.assets.len() as u64,
        total,
        blobs: blobs.into_iter().collect(),
        skipped: walked.skipped_hidden,
    })
}

fn clip(text: &str, max: usize) -> String {
    let mut out = String::new();
    for ch in text.chars().filter(|ch| !ch.is_control()) {
        if out.len() + ch.len_utf8() > max {
            break;
        }
        out.push(ch);
    }
    out.trim().to_owned()
}

fn title_arg(title: &str) -> Res<String> {
    let title = text(title, MAX_TITLE_BYTES, "title")?;
    if title.is_empty() {
        return Err(fail("invalid_request", "title is required"));
    }
    Ok(title)
}

impl Sites {
    fn load(ctx: &Ctx, rpc: Arc<Rpc>) -> WfResult<Arc<Self>> {
        let doc: Doc = ctx.load(DOC)?;
        let mut state = State {
            marks: doc.marks,
            ..State::default()
        };
        let mut damaged = false;
        for stored in doc.hosted {
            let loaded = (|| {
                let record = unhex(&stored.record).ok()?;
                let set = PublicationSet::decode(&record).ok()?;
                let body = set.records().first()?.record();
                let manifest = if body.withdrawn {
                    Vec::new()
                } else {
                    ctx.get_blob(BLOBS, &manifest_key(body)).ok()??
                };
                Revision::decode(record, manifest).ok()
            })();
            match loaded {
                Some(revision) if revision.id == stored.id => {
                    state.hosted.insert(
                        stored.id.clone(),
                        Hosted {
                            stored,
                            revision: Arc::new(revision),
                        },
                    );
                }
                _ => {
                    damaged = true;
                    ctx.log("warn", "a damaged hosted site was skipped");
                }
            }
        }
        if !damaged && let Some(dir) = ctx.dir(BLOBS) {
            let names: Vec<String> = std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|entry| entry.file_name().into_string().ok())
                .collect();
            state.collect(ctx, names);
        }
        Self::advertise(ctx, &state);
        Ok(Arc::new(Self {
            state: Mutex::new(state),
            writer: Mutex::new(()),
            rpc,
            previews: preview::Previews::default(),
            fetch_lock: Mutex::new(()),
            refreshed: Mutex::new(0),
        }))
    }

    /// Hands only public sites to the shared service catalog.
    fn advertise(ctx: &Ctx, state: &State) {
        let me = ctx.me();
        let sites = state
            .live()
            .filter(|h| h.stored.audience.visibility == Visibility::Public)
            .filter(|h| h.revision.publisher == me)
            .filter_map(|h| {
                let body = h.revision.body();
                let label = clip(&body.title, net_overlay::MAX_SERVICE_LABEL_BYTES);
                net_overlay::ServiceDescriptor::new(
                    format!(
                        "{}{}",
                        crate::service_directory::PUBLISHED_SITE_PREFIX,
                        &h.revision.id[32..]
                    ),
                    net_overlay::ServiceKind::Site,
                    if label.is_empty() { "Site" } else { &label },
                    h.revision.signed.id().address(),
                    body.published_at_ms,
                    0,
                )
                .ok()
            })
            .collect();
        locked(&ctx.daemon.service_directory).set_public_sites(sites);
    }

    /// Commits one hosted site and tells affected peers to refresh.
    fn commit(&self, ctx: &Ctx, stored: Stored, revision: Revision) -> Res<Value> {
        let id = stored.id.clone();
        let mut state = locked(&self.state);
        let new_blobs = stored.blobs.clone();
        let audience = stored.audience.clone();
        let previous = state.hosted.insert(
            id.clone(),
            Hosted {
                stored,
                revision: Arc::new(revision),
            },
        );
        if let Err(error) = state.save(ctx) {
            match previous {
                Some(old) => state.hosted.insert(id, old),
                None => state.hosted.remove(&id),
            };
            state.collect(ctx, new_blobs);
            return Err(error.into());
        }
        let view = hosted_view(&state.hosted[&id]);
        let mut before = None;
        if let Some(old) = previous {
            state.collect(ctx, old.stored.blobs);
            before = Some(old.stored.audience);
        }
        Self::advertise(ctx, &state);
        drop(state);
        self.previews.close_site(&id);
        for peer in ctx.online_peers() {
            if audience.admits(ctx, &peer)
                || before.as_ref().is_some_and(|old| old.admits(ctx, &peer))
            {
                drop(ctx.send_once(&peer, "sites", "changed", json!({}), &[]));
            }
        }
        Ok(view)
    }

    fn check_quota(&self, replacing: &str, adding: u64) -> Res<()> {
        let state = locked(&self.state);
        let used: u64 = state
            .live()
            .filter(|h| h.stored.id != replacing)
            .map(|h| h.revision.body().total_bytes)
            .sum();
        if used + adding > MAX_HOSTED_BYTES {
            return Err(fail("too_large", "hosted sites exceed the storage limit"));
        }
        Ok(())
    }

    fn discard(&self, ctx: &Ctx, blobs: Vec<String>) {
        locked(&self.state).collect(ctx, blobs);
    }

    fn publish(&self, ctx: &Ctx, args: Value) -> Res<Value> {
        let args: PublishArgs = parse(args)?;
        let key = ctx.identity()?;
        let audience = Audience::build(
            ctx,
            args.visibility.unwrap_or_default(),
            args.selected.as_deref().unwrap_or_default(),
        )?;
        let title = match &args.title {
            Some(title) if !title.trim().is_empty() => title_arg(title)?,
            _ => {
                let name = std::path::Path::new(&args.path)
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map(|name| clip(name, MAX_TITLE_BYTES))
                    .unwrap_or_default();
                if name.is_empty() {
                    "Site".to_owned()
                } else {
                    name
                }
            }
        };
        let description = text(
            args.description.as_deref().unwrap_or(""),
            MAX_DESCRIPTION_BYTES,
            "description",
        )?;
        let _writer = locked(&self.writer);
        if locked(&self.state).live().count() >= MAX_PUBLICATIONS {
            return Err(fail("too_large", "too many hosted sites"));
        }
        let content = ingest(ctx, &key, &args.path, args.entry.as_deref(), None)?;
        let now = ctx.now();
        let result = (|| {
            self.check_quota("", content.total)?;
            let record = sign_record(
                &key,
                Publication {
                    nonce: random::<16>()?,
                    sequence: 1,
                    published_at_ms: now,
                    withdrawn: false,
                    title,
                    description,
                    entry: content.entry.clone(),
                    manifest: content.digest,
                    asset_count: content.count,
                    total_bytes: content.total,
                },
            )?;
            let revision = Revision::decode(record.clone(), content.manifest.clone())?;
            let stored = Stored {
                id: revision.id.clone(),
                record: hex(&record),
                audience,
                source: content.source.clone(),
                created_ms: now,
                blobs: content.blobs.clone(),
            };
            self.commit(ctx, stored, revision)
        })();
        match result {
            Ok(mut view) => {
                view["skipped_hidden"] = json!(content.skipped);
                Ok(view)
            }
            Err(error) => {
                self.discard(ctx, content.blobs);
                Err(error)
            }
        }
    }

    fn own(&self, ctx: &Ctx, args: &Value) -> Res<(Stored, Arc<Revision>, Arc<SignatureKeyPair>)> {
        let id = site_id(args)?.to_string();
        let key = ctx.identity()?;
        let me = ctx.me();
        locked(&self.state)
            .hosted
            .get(&id)
            .filter(|h| !h.revision.body().withdrawn && h.revision.publisher == me)
            .map(|h| (h.stored.clone(), Arc::clone(&h.revision), key))
            .ok_or_else(|| fail("not_found", "this node hosts no such site"))
    }

    fn revise(
        &self,
        ctx: &Ctx,
        key: &SignatureKeyPair,
        mut stored: Stored,
        mut body: Publication,
        manifest: Vec<u8>,
    ) -> Res<Value> {
        body.sequence += 1;
        body.published_at_ms = ctx.now();
        let record = sign_record(key, body)?;
        stored.record = hex(&record);
        let revision = Revision::decode(record, manifest)?;
        self.commit(ctx, stored, revision)
    }

    fn republish(&self, ctx: &Ctx, args: Value) -> Res<Value> {
        let _writer = locked(&self.writer);
        let (mut stored, current, key) = self.own(ctx, &args)?;
        let args: PublishArgs = parse(args)?;
        let mut body = current.body().clone();
        if let Some(title) = &args.title {
            body.title = title_arg(title)?;
        }
        if let Some(description) = &args.description {
            body.description = text(description, MAX_DESCRIPTION_BYTES, "description")?;
        }
        if args.visibility.is_some() || args.selected.is_some() {
            stored.audience = Self::next_audience(ctx, &stored.audience, &args)?;
        }
        let path = if args.path.is_empty() {
            stored.source.clone()
        } else {
            args.path.clone()
        };
        let content = ingest(ctx, &key, &path, args.entry.as_deref(), Some(&body.entry))?;
        body.entry.clone_from(&content.entry);
        body.manifest = content.digest;
        body.asset_count = content.count;
        body.total_bytes = content.total;
        stored.source = content.source;
        stored.blobs.clone_from(&content.blobs);
        let result = self
            .check_quota(&stored.id, content.total)
            .and_then(|()| self.revise(ctx, &key, stored, body, content.manifest));
        match result {
            Ok(mut view) => {
                view["skipped_hidden"] = json!(content.skipped);
                Ok(view)
            }
            Err(error) => {
                self.discard(ctx, content.blobs);
                Err(error)
            }
        }
    }

    fn next_audience(ctx: &Ctx, current: &Audience, args: &PublishArgs) -> Res<Audience> {
        let visibility = args.visibility.unwrap_or(current.visibility);
        let selected = args
            .selected
            .clone()
            .unwrap_or_else(|| current.selected.iter().cloned().collect());
        Audience::build(ctx, visibility, &selected)
    }

    fn set_visibility(&self, ctx: &Ctx, args: Value) -> Res<Value> {
        let _writer = locked(&self.writer);
        let (mut stored, current, key) = self.own(ctx, &args)?;
        let args: PublishArgs = parse(args)?;
        if args.visibility.is_none() {
            return Err(fail("invalid_request", "visibility is required"));
        }
        stored.audience = Self::next_audience(ctx, &stored.audience, &args)?;
        self.revise(
            ctx,
            &key,
            stored,
            current.body().clone(),
            current.manifest_bytes.clone(),
        )
    }

    fn unpublish(&self, ctx: &Ctx, args: Value) -> Res<Value> {
        let _writer = locked(&self.writer);
        let (mut stored, current, key) = self.own(ctx, &args)?;
        let id = stored.id.clone();
        let mut body = current.body().clone();
        body.withdrawn = true;
        body.description.clear();
        stored.blobs.clear();
        stored.source.clear();
        self.revise(ctx, &key, stored, body, Vec::new())?;
        let mut state = locked(&self.state);
        let mut gone: Vec<(u64, String)> = state
            .hosted
            .values()
            .filter(|h| h.revision.body().withdrawn)
            .map(|h| (h.revision.body().published_at_ms, h.stored.id.clone()))
            .collect();
        if gone.len() > MAX_TOMBSTONES {
            gone.sort();
            for (_, old) in gone.iter().take(gone.len() - MAX_TOMBSTONES) {
                state.hosted.remove(old);
            }
            drop(state.save(ctx));
        }
        Ok(json!({ "id": id, "unpublished": true }))
    }

    fn list(&self, ctx: &Ctx) -> Value {
        let me = ctx.me();
        let state = locked(&self.state);
        let sites: Vec<Value> = state
            .live()
            .filter(|h| h.revision.publisher == me)
            .map(hosted_view)
            .collect();
        json!({
            "sites": sites,
            "limits": {
                "max_sites": MAX_PUBLICATIONS,
                "max_files": MAX_PUBLISHED_ASSETS,
                "max_file_bytes": MAX_PUBLISHED_ASSET_BYTES,
                "max_site_bytes": MAX_PUBLISHED_SITE_BYTES,
                "max_selected": MAX_SELECTED,
            },
        })
    }

    fn get(&self, ctx: &Ctx, args: &Value) -> Res<Value> {
        let id = site_id(args)?;
        let key = id.to_string();
        let state = locked(&self.state);
        if let Some(hosted) = state.hosted.get(&key) {
            if hosted.revision.body().withdrawn {
                return Err(rpc::describe("unpublished"));
            }
            let mut view = hosted_view(hosted);
            view["assets"] = asset_list(&hosted.revision);
            return Ok(view);
        }
        state
            .remote
            .view(ctx, &id.publisher(), &key)
            .ok_or_else(|| fail("not_found", "this site is not known locally"))
    }

    /// People the publisher can choose for a `selected` audience.
    fn audience(&self, ctx: &Ctx, args: &Value) -> Res<Value> {
        let chosen = if opt_arg(args, "id").is_empty() {
            BTreeSet::new()
        } else {
            self.own(ctx, args)?.0.audience.selected
        };
        let me = ctx.me();
        let mut people: BTreeMap<String, Value> = BTreeMap::new();
        {
            let contacts = locked(&ctx.daemon.contacts);
            for contact in contacts.contacts() {
                let Some(peer) = contact.identity() else {
                    continue;
                };
                if peer == me || contacts.is_blocked(&peer) {
                    continue;
                }
                let name = if contact.petname.is_empty() {
                    &contact.claimed_name
                } else {
                    &contact.petname
                };
                people.insert(
                    peer.clone(),
                    json!({ "peer": peer, "name": name, "contact": true, "verified": contact.verified }),
                );
            }
        }
        for peer in chosen.iter().cloned().chain(ctx.online_peers()) {
            if !ctx.is_blocked(&peer) {
                people.entry(peer.clone()).or_insert_with(
                    || json!({ "peer": peer, "name": "", "contact": false, "verified": false }),
                );
            }
        }
        let list: Vec<Value> = people
            .into_iter()
            .map(|(peer, mut person)| {
                person["selected"] = json!(chosen.contains(&peer));
                person["online"] = json!(ctx.online(&peer));
                person
            })
            .collect();
        Ok(json!({ "people": list }))
    }

    fn dispatch(self: &Arc<Self>, ctx: &Ctx, op: &str, args: Value) -> Res<Reply> {
        let deadline = Deadline::from_args(ctx, &args);
        let value = match op {
            "list" => self.list(ctx),
            "get" => self.get(ctx, &args)?,
            "audience.list" => self.audience(ctx, &args)?,
            "publish" => self.publish(ctx, args)?,
            "pick_directory" => {
                let path = picker::pick()?;
                json!({ "path": path })
            }
            "republish" => self.republish(ctx, args)?,
            "set_visibility" => self.set_visibility(ctx, args)?,
            "unpublish" => self.unpublish(ctx, args)?,
            "peer.list" => self.peer_list(ctx, &args)?,
            "peer.refresh" => self.peer_refresh(ctx, &args, deadline)?,
            "publishers.list" => {
                let state = locked(&self.state);
                let peers: Vec<String> = state
                    .remote
                    .publishers()
                    .into_iter()
                    .filter(|peer| !ctx.is_blocked(peer))
                    .collect();
                json!({ "peers": peers })
            }
            "open" => {
                let (revision, _slot) = self.open_local(ctx, site_id(&args)?, deadline)?;
                self.describe_open(&revision)
            }
            "fetch" => {
                let id = site_id(&args)?;
                let path = normalize_path(opt_arg(&args, "path"));
                return self.fetch_local(ctx, id, &path, deadline);
            }
            "preview_open" => self.preview_open(ctx, &args, deadline)?,
            "preview_close" => {
                let closed = self.previews.close(arg(&args, "preview_id")?);
                json!({ "closed": closed })
            }
            "preview_extend" => self.previews.extend(ctx, arg(&args, "preview_id")?)?,
            _ => return Err(unknown(op).into()),
        };
        Ok(value.into())
    }
}

struct SitesFeature(Arc<Sites>);

impl Feature for SitesFeature {
    fn name(&self) -> &'static str {
        "sites"
    }

    fn call(&self, ctx: &Ctx, op: &str, args: Value, _payload: &[u8]) -> WfResult<Reply> {
        Ok(self.0.dispatch(ctx, op, args)?)
    }

    fn snapshot(&self, ctx: &Ctx) -> Value {
        let me = ctx.me();
        let state = locked(&self.0.state);
        let hosted = state.live().filter(|h| h.revision.publisher == me).count();
        json!({
            "hosted": hosted,
            "known_remote": state.remote.count(),
            "previews": self.0.previews.count(),
        })
    }

    fn receive(&self, ctx: &Ctx, message: Inbound) -> WfResult<()> {
        self.0.receive(ctx, message)
    }

    fn linked(&self, ctx: &Ctx, peer: &str) {
        self.0.ask_listing(ctx, peer);
    }

    fn unlinked(&self, _ctx: &Ctx, peer: &str) {
        self.0
            .rpc
            .abort(Some(peer), "peer_offline", "the publisher disconnected");
    }

    fn blocked(&self, ctx: &Ctx, peer: &str) {
        self.0
            .rpc
            .abort(Some(peer), "blocked", "this identity is blocked");
        self.0.forget(ctx, peer);
    }

    fn tick(&self, ctx: &Ctx) {
        self.0.previews.expire(ctx);
        self.0.retry_listings(ctx);
        let now = ctx.mono();
        {
            let mut last = locked(&self.0.refreshed);
            if now.saturating_sub(*last) < REFRESH_MS {
                return;
            }
            *last = now;
        }
        for peer in ctx.online_peers() {
            self.0.ask_listing(ctx, &peer);
        }
    }

    fn suspend(&self, _ctx: &Ctx) {
        self.0.rpc.abort(None, "paused", "networking stopped");
        self.0.previews.close_all();
    }

    fn allowed_when_stopped(&self, op: &str) -> bool {
        matches!(op, "preview_close" | "unpublish")
    }
}
