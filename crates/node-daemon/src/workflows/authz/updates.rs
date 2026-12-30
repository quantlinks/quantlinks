// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Daemon-scheduled update checks and apply bound to the reviewed manifest.

use std::collections::BTreeMap;
use std::sync::Mutex;

use net_update::{InstalledRelease, SignedReleaseManifest, UpdateError};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::super::util::*;
use super::super::{Ctx, NewRequest, Reply, unknown};
use super::restore;
use crate::error::DaemonError;
use crate::update::{
    apply_outcome_to_api, parse_signed_manifest_json, plan_to_api, resolve_update_artifact,
    validate_source_url,
};

const DOC: &str = "authz-updates";
const DEFAULT_INTERVAL: u64 = 24 * 3600;
const MIN_INTERVAL: u64 = 300;
const MAX_INTERVAL: u64 = 30 * 24 * 3600;
const RETRY_MS: u64 = 30 * 60 * 1000;
const MAX_PLANS: usize = 16;

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Verdict {
    #[default]
    NeverChecked,
    UpToDate,
    Available,
    Failed,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Doc {
    manifest_url: String,
    artifact_url: String,
    automatic: bool,
    interval_secs: u64,
    verdict: Verdict,
    last_check_ms: u64,
    last_success_ms: u64,
    error: String,
    candidate: Option<Candidate>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Candidate {
    digest: String,
    manifest: String,
    plan: Value,
    counter: u64,
    from_feed: bool,
}

#[derive(Default)]
struct State {
    doc: Doc,
    checking: bool,
    applying: bool,
    /// Bumped when the feed changes so a stale check is discarded.
    generation: u64,
    /// Digest of the manifest last reviewed through the legacy plan RPC.
    reviewed: BTreeMap<String, String>,
}

#[derive(Default)]
pub(crate) struct Updates {
    state: Mutex<State>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Args {
    manifest_url: Option<String>,
    artifact_url: Option<String>,
    automatic: Option<bool>,
    interval_secs: Option<u64>,
    manifest: Option<Value>,
    digest: Option<String>,
    artifact_path: Option<String>,
}

fn manifest_digest(signed: &SignedReleaseManifest) -> WfResult<String> {
    digest_hex(&signed.manifest.signing_bytes()?)
}

fn release_json(release: &InstalledRelease) -> Value {
    json!({
        "slot": release.slot.as_str(),
        "release_id": release.release_id,
        "counter": release.counter,
        "full_release_hash_hex": hex(&release.full_release_hash),
        "artifact_sha384_hex": hex(&release.artifact_sha384),
    })
}

fn engine(ctx: &Ctx) -> WfResult<&Mutex<net_update::UpdateEngine>> {
    ctx.daemon
        .update
        .as_deref()
        .ok_or_else(|| unavailable("update control plane is not configured"))
}

fn fetch(ctx: &Ctx, url: &str) -> WfResult<String> {
    if ctx.paused() {
        return Err(unavailable("networking is paused"));
    }
    validate_source_url(ctx.daemon.update_source_base.as_deref(), url)?;
    let bytes = net_update::fetch_http_url(url, net_api::MAX_UPDATE_MANIFEST_BYTES)?;
    String::from_utf8(bytes).map_err(|_| DaemonError::Update("remote manifest is not UTF-8".into()))
}

/// Judges a manifest. `None` means the node is already up to date.
fn judge(ctx: &Ctx, manifest: String, from_feed: bool) -> WfResult<Option<Candidate>> {
    let signed = parse_signed_manifest_json(&manifest)?;
    let engine = locked(engine(ctx)?);
    match engine.plan(&signed) {
        Ok(plan) => Ok(Some(Candidate {
            digest: manifest_digest(&signed)?,
            manifest,
            plan: to_value(&plan_to_api(&plan))?,
            counter: plan.proposed_counter,
            from_feed,
        })),
        // The engine reports this only after verifying signature and channel.
        Err(UpdateError::RollbackRejected { proposed, stored }) => {
            if proposed == stored
                && let Some(active) = engine.active_release()?
                && active.counter == stored
                && active.full_release_hash != signed.manifest.full_release_hash
            {
                return Err(DaemonError::Update(
                    "the feed offers a different release with the installed counter".into(),
                ));
            }
            Ok(None)
        }
        Err(error) => Err(error.into()),
    }
}

impl Doc {
    fn interval(&self) -> u64 {
        if self.interval_secs == 0 {
            DEFAULT_INTERVAL
        } else {
            self.interval_secs
        }
    }

    fn next_check(&self) -> Option<u64> {
        if !self.automatic || self.manifest_url.is_empty() {
            return None;
        }
        let mut wait = self.interval() * 1000;
        if self.verdict == Verdict::Failed {
            wait = wait.min(RETRY_MS);
        }
        Some(self.last_check_ms.saturating_add(wait))
    }

    fn record(&mut self, now: u64, outcome: &WfResult<Option<Candidate>>) {
        self.last_check_ms = now;
        match outcome {
            Ok(candidate) => {
                self.last_success_ms = now;
                self.error.clear();
                self.verdict = if candidate.is_some() {
                    Verdict::Available
                } else {
                    Verdict::UpToDate
                };
                self.candidate.clone_from(candidate);
            }
            Err(error) => {
                self.verdict = Verdict::Failed;
                self.error = error.to_string().chars().take(500).collect();
            }
        }
    }

    /// Drops a candidate that another path has since installed.
    fn reconcile(&mut self, stored: u64) {
        if self.candidate.as_ref().is_some_and(|c| c.counter <= stored) {
            self.candidate = None;
            if self.verdict == Verdict::Available {
                self.verdict = Verdict::UpToDate;
            }
        }
    }
}

/// Runs a due background check off the workflow thread.
pub(crate) fn tick(ctx: &Ctx) {
    if ctx.daemon.update.is_none() {
        return;
    }
    let updates = &ctx.authz.updates;
    {
        let mut state = locked(&updates.state);
        let now = ctx.now();
        let Some(next) = state.doc.next_check() else {
            return;
        };
        // A clock moved backwards must not postpone checks indefinitely.
        let skewed = state.doc.last_check_ms > now + 60_000;
        if state.checking || state.applying || (now < next && !skewed) {
            return;
        }
        if ctx.paused() {
            return;
        }
        state.checking = true;
    }
    let Some(owned) = super::super::alive(&ctx.this) else {
        locked(&updates.state).checking = false;
        return;
    };
    let spawned = std::thread::Builder::new()
        .name("ql-update-check".into())
        .spawn(move || {
            drop(owned.authz.updates.run_check(&owned));
        });
    if spawned.is_err() {
        locked(&updates.state).checking = false;
    }
}

impl Updates {
    pub(crate) fn restore(&self, ctx: &Ctx) {
        locked(&self.state).doc = restore(ctx, DOC);
    }

    pub(crate) fn note_plan(&self, url: &str, signed: &SignedReleaseManifest) {
        if url.is_empty() {
            return;
        }
        if let Ok(digest) = manifest_digest(signed) {
            let mut state = locked(&self.state);
            if state.reviewed.len() >= MAX_PLANS {
                state.reviewed.clear();
            }
            state.reviewed.insert(url.into(), digest);
        }
    }

    pub(crate) fn check_plan(&self, url: &str, signed: &SignedReleaseManifest) -> WfResult<()> {
        if url.is_empty() {
            return Ok(());
        }
        let reviewed = locked(&self.state).reviewed.get(url).cloned();
        match reviewed {
            Some(digest) if digest != manifest_digest(signed)? => Err(DaemonError::Update(
                "the manifest at this URL changed after it was reviewed; plan again".into(),
            )),
            _ => Ok(()),
        }
    }

    pub(crate) fn call(&self, ctx: &Ctx, op: &str, args: Value, payload: &[u8]) -> WfResult<Reply> {
        let args: Args = parse(args)?;
        match op {
            "status" => self.status(ctx).map(Reply::from),
            "configure" => self.configure(ctx, args),
            "check" => self.check(ctx, args, payload),
            "apply" => self.apply(ctx, &args, payload),
            _ => Err(unknown(op)),
        }
    }

    fn installed(ctx: &Ctx) -> WfResult<(u64, Option<InstalledRelease>, &'static str)> {
        let engine = locked(engine(ctx)?);
        Ok((
            engine.stored_counter()?,
            engine.active_release()?,
            engine.allowed_channel().as_str(),
        ))
    }

    fn status(&self, ctx: &Ctx) -> WfResult<Value> {
        if ctx.daemon.update.is_none() {
            return Ok(json!({
                "configured": false,
                "state": "unavailable",
                "running_version": env!("CARGO_PKG_VERSION"),
                "source_base": null,
                "feed": null,
                "checking": false,
                "applying": false,
                "last_check_ms": 0,
                "last_success_ms": 0,
                "next_check_ms": null,
                "error": "",
                "current": null,
                "stored_counter": 0,
                "channel": null,
                "available": null,
            }));
        }
        let (stored, current, channel) = Self::installed(ctx)?;
        let state = locked(&self.state);
        let mut doc = state.doc.clone();
        doc.reconcile(stored);
        let available = doc.candidate.as_ref().map(|c| {
            json!({
                "digest": c.digest,
                "plan": c.plan,
                "from_feed": c.from_feed,
                "artifact_url": if c.from_feed && !doc.artifact_url.is_empty() {
                    Some(&doc.artifact_url)
                } else {
                    None
                },
            })
        });
        Ok(json!({
            "configured": true,
            "state": doc.verdict,
            "running_version": env!("CARGO_PKG_VERSION"),
            "source_base": ctx.daemon.update_source_base,
            "feed": {
                "manifest_url": doc.manifest_url,
                "artifact_url": doc.artifact_url,
                "automatic": doc.automatic,
                "interval_secs": doc.interval(),
            },
            "checking": state.checking,
            "applying": state.applying,
            "last_check_ms": doc.last_check_ms,
            "last_success_ms": doc.last_success_ms,
            "next_check_ms": doc.next_check(),
            "error": doc.error,
            "current": current.as_ref().map(release_json),
            "stored_counter": stored,
            "channel": channel,
            "available": available,
        }))
    }

    pub(crate) fn snapshot(&self, ctx: &Ctx) -> Value {
        if ctx.daemon.update.is_none() {
            return json!({ "configured": false, "state": "unavailable" });
        }
        let state = locked(&self.state);
        let doc = &state.doc;
        json!({
            "configured": true,
            "state": doc.verdict,
            "checking": state.checking,
            "last_check_ms": doc.last_check_ms,
            "release_id": doc.candidate.as_ref().map(|c| c.plan["release_id"].clone()),
            "digest": doc.candidate.as_ref().map(|c| c.digest.clone()),
        })
    }

    fn configure(&self, ctx: &Ctx, args: Args) -> WfResult<Reply> {
        engine(ctx)?;
        let base = ctx.daemon.update_source_base.as_deref();
        for url in [&args.manifest_url, &args.artifact_url]
            .into_iter()
            .flatten()
        {
            if !url.is_empty() {
                validate_source_url(base, url)?;
            }
        }
        if let Some(secs) = args.interval_secs
            && !(MIN_INTERVAL..=MAX_INTERVAL).contains(&secs)
        {
            return Err(invalid(format!(
                "interval_secs must be between {MIN_INTERVAL} and {MAX_INTERVAL}"
            )));
        }
        let mut state = locked(&self.state);
        let mut doc = state.doc.clone();
        if let Some(url) = args.manifest_url
            && url != doc.manifest_url
        {
            if url.is_empty() {
                doc.automatic = false;
            } else if doc.manifest_url.is_empty() {
                doc.automatic = true;
            }
            doc.manifest_url = url;
            doc.artifact_url.clear();
            doc.verdict = Verdict::NeverChecked;
            doc.last_check_ms = 0;
            doc.last_success_ms = 0;
            doc.error.clear();
            doc.candidate = None;
        }
        if let Some(url) = args.artifact_url {
            doc.artifact_url = url;
        }
        if let Some(automatic) = args.automatic {
            doc.automatic = automatic;
        }
        if let Some(secs) = args.interval_secs {
            doc.interval_secs = secs;
        }
        if doc.manifest_url.is_empty() && (doc.automatic || !doc.artifact_url.is_empty()) {
            return Err(invalid("manifest_url is required"));
        }
        ctx.save(DOC, &doc)?;
        state.doc = doc;
        state.generation += 1;
        drop(state);
        self.status(ctx).map(Reply::from)
    }

    fn check(&self, ctx: &Ctx, args: Args, payload: &[u8]) -> WfResult<Reply> {
        engine(ctx)?;
        let inline = match args.manifest {
            Some(Value::String(text)) => Some(text),
            Some(Value::Null) | None if payload.is_empty() => None,
            Some(Value::Null) | None => Some(
                String::from_utf8(payload.to_vec())
                    .map_err(|_| invalid("manifest is not UTF-8"))?,
            ),
            Some(other) => Some(other.to_string()),
        };
        if let Some(manifest) = inline {
            if manifest.len() > net_api::MAX_UPDATE_MANIFEST_BYTES {
                return Err(invalid("manifest is too large"));
            }
            let outcome = judge(ctx, manifest, false);
            let mut state = locked(&self.state);
            state.doc.record(ctx.now(), &outcome);
            ctx.save(DOC, &state.doc)?;
            outcome?;
        } else {
            {
                let mut state = locked(&self.state);
                if state.doc.manifest_url.is_empty() {
                    return Err(invalid("no update feed is configured"));
                }
                if state.checking {
                    return Err(unavailable("an update check is already running"));
                }
                state.checking = true;
            }
            self.run_check(ctx)?;
        }
        self.status(ctx).map(Reply::from)
    }

    /// Checks the stored feed. The caller has set `checking`.
    fn run_check(&self, ctx: &Ctx) -> WfResult<()> {
        let (url, generation) = {
            let state = locked(&self.state);
            (state.doc.manifest_url.clone(), state.generation)
        };
        let outcome = fetch(ctx, &url).and_then(|manifest| judge(ctx, manifest, true));
        let mut state = locked(&self.state);
        state.checking = false;
        ctx.changed();
        if state.generation != generation {
            return Err(unavailable("the update feed changed during the check"));
        }
        state.doc.record(ctx.now(), &outcome);
        ctx.save(DOC, &state.doc)?;
        drop(state);
        if let Some(candidate) = outcome? {
            let release = opt_arg(&candidate.plan, "release_id").to_owned();
            drop(ctx.request(NewRequest {
                feature: "updates",
                kind: "update_available",
                actor: "",
                target: &candidate.digest,
                summary: &format!("Update {release} is available"),
                detail: json!({
                    "digest": candidate.digest,
                    "release_id": release,
                    "counter": candidate.counter,
                }),
                notice: true,
                ..NewRequest::default()
            }));
        }
        Ok(())
    }

    fn apply(&self, ctx: &Ctx, args: &Args, payload: &[u8]) -> WfResult<Reply> {
        let engine = engine(ctx)?;
        let wanted = args
            .digest
            .as_deref()
            .filter(|d| !d.is_empty())
            .ok_or_else(|| invalid("digest of the reviewed manifest is required"))?;
        let (candidate, feed_artifact) = {
            let mut state = locked(&self.state);
            if state.applying {
                return Err(unavailable("an update is already being applied"));
            }
            let candidate = state
                .doc
                .candidate
                .clone()
                .ok_or_else(|| missing("no reviewed update is available; check first"))?;
            if candidate.digest != wanted {
                return Err(invalid(
                    "the available update changed after it was reviewed; review it again",
                ));
            }
            state.applying = true;
            let url = if candidate.from_feed {
                state.doc.artifact_url.clone()
            } else {
                String::new()
            };
            (candidate, url)
        };
        struct Done<'a>(&'a Updates);
        impl Drop for Done<'_> {
            fn drop(&mut self) {
                locked(&self.0.state).applying = false;
            }
        }
        let done = Done(self);
        let signed = parse_signed_manifest_json(&candidate.manifest)?;
        if manifest_digest(&signed)? != wanted {
            return Err(invalid("the stored manifest does not match its digest"));
        }
        locked(engine).plan(&signed)?;
        let path = args.artifact_path.as_deref().unwrap_or("");
        let url = match args.artifact_url.as_deref() {
            Some(url) => url,
            None if payload.is_empty() && path.is_empty() => feed_artifact.as_str(),
            None => "",
        };
        if !url.is_empty() && ctx.paused() {
            return Err(unavailable("networking is paused"));
        }
        let artifact =
            resolve_update_artifact(payload, path, url, ctx.daemon.update_source_base.as_deref())?;
        ctx.daemon.require_emergency_stop_cleared()?;
        let outcome = {
            let mut engine = locked(engine);
            let outcome = engine.apply(&signed, &artifact)?;
            apply_outcome_to_api(&outcome, engine.stored_counter()?)
        };
        ctx.log(
            if outcome.activated { "info" } else { "warn" },
            &format!(
                "update apply activated={} slot={} stored_counter={}",
                outcome.activated, outcome.slot, outcome.stored_counter
            ),
        );
        {
            let mut state = locked(&self.state);
            state.doc.reconcile(outcome.stored_counter);
            ctx.save(DOC, &state.doc)?;
        }
        drop(done);
        Ok(json!({
            "digest": wanted,
            "outcome": to_value(&outcome)?,
            "status": self.status(ctx)?,
        })
        .into())
    }
}
