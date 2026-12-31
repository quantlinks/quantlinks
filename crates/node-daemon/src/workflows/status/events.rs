// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Turns observed state changes into API events.

use std::collections::{BTreeMap, VecDeque};

use net_api::{ApiEvent, EventClass};
use serde_json::{Value, json};

use super::super::super::push_event;
use super::super::Ctx;
use super::super::util::*;
use crate::resource::TransferState;
use crate::workloads::gating::CustodyView;

const EVERY_MS: u64 = 1_000;
const CHURN_WINDOW_MS: u64 = 60_000;
const MAX_LOG_LINES: usize = 50;
const MAX_BATCH: usize = 128;
const MONTH_MS: u64 = 2_629_800_000;

type Batch = Vec<(EventClass, ApiEvent)>;

/// Publishes one event. `fill` sets the payload field matching `class`.
pub(crate) fn emit(ctx: &Ctx, class: EventClass, event: ApiEvent) {
    if let Ok(mut inner) = ctx.daemon.lock() {
        let now = inner.clock_ms.max(inner.virtual_ms);
        push_event(&mut inner, class, |slot| {
            *slot = ApiEvent {
                sequence: slot.sequence,
                timestamp_ms: now,
                class: slot.class,
                ..event
            };
        });
    }
}

fn small(value: u64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

pub(super) fn suite(floor: u16, now: u64) -> net_api::SuiteStatusEvent {
    let registry = net_crypto::SuiteRegistry::new();
    let found = registry
        .status(now / MONTH_MS)
        .into_iter()
        .find(|s| s.id().get() == floor);
    let (state, overlap) = match found {
        Some(s) => (
            match s.state() {
                net_crypto::SuiteState::Active => "active",
                net_crypto::SuiteState::Deprecated => "deprecated",
                net_crypto::SuiteState::Disabled => "disabled",
                net_crypto::SuiteState::Removed => "removed",
                _ => "unknown",
            },
            s.deprecated_at_month()
                .map_or(0, |m| m + u64::from(s.overlap_months())),
        ),
        None => ("unknown", 0),
    };
    net_api::SuiteStatusEvent {
        suite_id: u32::from(floor),
        state: state.into(),
        overlap_until_month: overlap,
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Path {
    id: String,
    rtt: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Transfer {
    done: u64,
    total: u64,
    state: String,
    live: bool,
}

/// One observation of everything that produces events.
#[derive(Debug, Clone, Default)]
pub(super) struct Sample {
    paths: BTreeMap<String, Path>,
    transfers: BTreeMap<String, Transfer>,
    media: BTreeMap<String, net_api::MediaStateEvent>,
    plugins: BTreeMap<String, net_api::PluginLifecycleEvent>,
    custody: Option<CustodyView>,
    outbox: usize,
    suite: net_api::SuiteStatusEvent,
    logs: Vec<net_api::LogLine>,
    log_sequence: u64,
}

fn field<'a>(value: &'a Value, keys: &[&str]) -> &'a str {
    keys.iter()
        .map(|key| opt_arg(value, key))
        .find(|text| !text.is_empty())
        .unwrap_or("")
}

fn number(value: &Value, keys: &[&str]) -> u32 {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_u64))
        .map_or(0, small)
}

/// Reads media sessions from whatever shape the media feature reports.
fn media_sessions(value: &Value) -> BTreeMap<String, net_api::MediaStateEvent> {
    let mut items: Vec<&Value> = Vec::new();
    if let Some(list) = value.as_array() {
        items.extend(list);
    }
    for key in ["sessions", "calls", "active"] {
        match value.get(key) {
            Some(Value::Array(list)) => items.extend(list),
            Some(one @ Value::Object(_)) => items.push(one),
            _ => {}
        }
    }
    for key in ["session", "call", "current"] {
        if let Some(one @ Value::Object(_)) = value.get(key) {
            items.push(one);
        }
    }
    items
        .into_iter()
        .take(64)
        .filter_map(|item| {
            let id = field(item, &["session_id", "id", "call_id"]);
            (!id.is_empty()).then(|| {
                (
                    id.to_owned(),
                    net_api::MediaStateEvent {
                        session_id: id.into(),
                        kind: field(item, &["kind", "media", "mode"]).into(),
                        state: field(item, &["state", "status", "phase"]).into(),
                        bitrate_bps: number(item, &["bitrate_bps", "bitrate"]),
                        fps: number(item, &["fps"]),
                    },
                )
            })
        })
        .collect()
}

fn media(ctx: &Ctx) -> BTreeMap<String, net_api::MediaStateEvent> {
    let Some(feature) = ctx.feature("media") else {
        return BTreeMap::new();
    };
    let found = media_sessions(&feature.snapshot(ctx));
    if !found.is_empty() {
        return found;
    }
    ["media.list", "media.status"]
        .iter()
        .find_map(|op| ctx.invoke(op, json!({}), &[]).ok())
        .map_or_else(BTreeMap::new, |reply| media_sessions(&reply.value))
}

impl Sample {
    pub(super) fn take(ctx: &Ctx) -> Self {
        let now = ctx.now();
        let mut paths = BTreeMap::new();
        for path in locked(&ctx.daemon.mesh).paths_at(now) {
            paths.insert(
                path.destination,
                Path {
                    id: format!("mesh:{}:{}", path.interface, path.next_hop),
                    rtt: 0,
                },
            );
        }
        for session in locked(&ctx.daemon.fastpath).statuses() {
            let peer = if session.peer_key_prefix.is_empty() {
                session.remote.clone()
            } else {
                session.peer_key_prefix.clone()
            };
            if !peer.is_empty() {
                paths.insert(
                    peer,
                    Path {
                        id: format!("fastpath:{}:{}", session.path, session.remote),
                        rtt: 0,
                    },
                );
            }
        }
        for peer in ctx.peers() {
            if peer.state != "connecting" {
                paths.insert(
                    peer.peer,
                    Path {
                        id: "link".into(),
                        rtt: peer.rtt_ms.unwrap_or(0),
                    },
                );
            }
        }
        let transfers = {
            let runtime = locked(&ctx.daemon.resources);
            let records = runtime.transfers();
            let mut map = BTreeMap::new();
            for status in runtime.statuses() {
                if records.iter().any(|r| r.resource_id == status.resource_id) {
                    continue;
                }
                map.insert(
                    status.resource_id,
                    Transfer {
                        done: status.bytes_received.min(status.total_bytes),
                        total: status.total_bytes,
                        live: matches!(status.state.as_str(), "sending" | "receiving"),
                        state: status.state,
                    },
                );
            }
            for r in records {
                let state = match r.state {
                    TransferState::Active if r.incoming => "receiving",
                    TransferState::Active => "sending",
                    other => other.as_str(),
                };
                map.insert(
                    r.id,
                    Transfer {
                        done: r.progress.min(r.size),
                        total: r.size,
                        state: state.into(),
                        live: r.state == TransferState::Active,
                    },
                );
            }
            map
        };
        let (custody, health) = {
            let services = locked(&ctx.daemon.services);
            (services.custody_view(now), services.plugin_views())
        };
        let plugins = health
            .into_iter()
            .map(|p| {
                let status = match p.status {
                    net_plugins::PluginStatus::Loaded => "loaded",
                    net_plugins::PluginStatus::Running => "running",
                    net_plugins::PluginStatus::Stopped => "stopped",
                    net_plugins::PluginStatus::Failed => "failed",
                    _ => "unknown",
                };
                (
                    p.plugin_id.clone(),
                    net_api::PluginLifecycleEvent {
                        plugin_id: p.plugin_id,
                        status: status.into(),
                        fuel_used: p.accounting.fuel_used,
                        memory_bytes: p.accounting.memory_bytes,
                        disk_bytes: p.accounting.disk_bytes,
                        cause: p.last_error.unwrap_or_default(),
                    },
                )
            })
            .collect();
        let outbox = locked(&ctx.core).doc.outbox.len();
        let (floor, logs, log_sequence) = ctx.daemon.lock().map_or_else(
            |_| (0, Vec::new(), 0),
            |inner| {
                let skip = inner.logs.len().saturating_sub(MAX_LOG_LINES);
                (
                    inner.config.crypto.suite_floor,
                    inner.logs.iter().skip(skip).cloned().collect(),
                    inner.next_log_sequence,
                )
            },
        );
        Self {
            paths,
            transfers,
            media: media(ctx),
            plugins,
            custody,
            outbox,
            suite: suite(floor, now),
            logs,
            log_sequence,
        }
    }
}

#[derive(Default)]
struct Churn {
    log: VecDeque<(u64, u8)>,
}

impl Churn {
    fn add(&mut self, mono: u64, kind: u8) {
        if self.log.len() >= 1024 {
            self.log.pop_front();
        }
        self.log.push_back((mono, kind));
    }

    fn event(&mut self, mono: u64) -> net_api::PathChurnEvent {
        while self
            .log
            .front()
            .is_some_and(|(at, _)| mono.saturating_sub(*at) > CHURN_WINDOW_MS)
        {
            self.log.pop_front();
        }
        let count = |kind: u8| small(self.log.iter().filter(|(_, k)| *k == kind).count() as u64);
        net_api::PathChurnEvent {
            window_ms: CHURN_WINDOW_MS,
            added: count(0),
            removed: count(1),
            migrations: count(2),
        }
    }
}

pub(super) struct Watch {
    last: Sample,
    next: u64,
    churn: Churn,
    /// Transfer start sample: (mono, bytes).
    rates: BTreeMap<String, (u64, u64)>,
}

macro_rules! push {
    ($batch:expr, $class:ident, $field:ident, $value:expr) => {
        $batch.push((
            EventClass::$class,
            ApiEvent {
                $field: Some($value),
                ..ApiEvent::default()
            },
        ))
    };
}

impl Watch {
    /// Takes the baseline. Nothing is emitted for state present at startup.
    pub(super) fn new(ctx: &Ctx) -> Self {
        Self::from(Sample::take(ctx))
    }

    fn from(last: Sample) -> Self {
        Self {
            last,
            next: EVERY_MS,
            churn: Churn::default(),
            rates: BTreeMap::new(),
        }
    }

    pub(super) fn due(&mut self, mono: u64) -> bool {
        if mono < self.next {
            return false;
        }
        self.next = mono + EVERY_MS;
        true
    }

    fn paths(&mut self, now: &Sample, mono: u64, out: &mut Batch) {
        let before = out.len();
        let mut note = |peer: &str, path: &Path, kind: &str, code: u8| {
            self.churn.add(mono, code);
            push!(
                out,
                PeerPath,
                peer_path,
                net_api::PeerPathEvent {
                    peer_id: peer.into(),
                    path_id: path.id.clone(),
                    kind: kind.into(),
                    rtt_ms: path.rtt,
                }
            );
        };
        for (peer, path) in &now.paths {
            match self.last.paths.get(peer) {
                None => note(peer, path, "added", 0),
                Some(old) if old.id != path.id => note(peer, path, "migrated", 2),
                Some(_) => {}
            }
        }
        for (peer, path) in &self.last.paths {
            if !now.paths.contains_key(peer) {
                note(peer, path, "removed", 1);
            }
        }
        if out.len() > before {
            push!(out, PathChurn, path_churn, self.churn.event(mono));
        }
    }

    fn transfers(&mut self, now: &Sample, mono: u64, out: &mut Batch) {
        self.rates
            .retain(|id, _| now.transfers.get(id).is_some_and(|t| t.live));
        for (id, t) in &now.transfers {
            let mut eta = None;
            if t.live {
                let (start, base) = *self.rates.entry(id.clone()).or_insert((mono, t.done));
                let moved = t.done.saturating_sub(base);
                let elapsed = mono.saturating_sub(start);
                if moved > 0 && elapsed > 0 {
                    let left = u128::from(t.total - t.done);
                    let ms = left * u128::from(elapsed) / u128::from(moved);
                    eta = Some(u64::try_from(ms).unwrap_or(u64::MAX));
                }
            }
            if self.last.transfers.get(id) == Some(t) {
                continue;
            }
            push!(
                out,
                TransferProgress,
                transfer,
                net_api::TransferProgressEvent {
                    transfer_id: id.clone(),
                    bytes_done: t.done,
                    total_bytes: t.total,
                    state: t.state.clone(),
                    time_to_complete_ms: eta.unwrap_or(0),
                }
            );
            if let Some(eta_ms) = eta {
                push!(
                    out,
                    TimeToComplete,
                    time_to_complete,
                    net_api::TimeToCompleteEvent {
                        transfer_id: id.clone(),
                        remaining_bytes: t.total - t.done,
                        eta_ms,
                    }
                );
            }
        }
    }

    fn custody(&self, now: &Sample, out: &mut Batch) {
        let mut queue = |name: &str, depth: usize, capacity: usize| {
            push!(
                out,
                QueueDepth,
                queue_depth,
                net_api::QueueDepthEvent {
                    queue: name.into(),
                    depth: small(depth as u64),
                    capacity: small(capacity as u64),
                }
            );
        };
        if now.outbox != self.last.outbox {
            queue("outbox", now.outbox, super::super::MAX_OUTBOX);
        }
        let Some(c) = &now.custody else { return };
        let empty = CustodyView::default();
        let old = self.last.custody.as_ref().unwrap_or(&empty);
        if c.entries != old.entries {
            queue("custody", c.entries, c.capacity);
        }
        if let Some(a) = &c.airtime
            && old.airtime.as_ref() != Some(a)
        {
            push!(
                out,
                AirtimeUtilization,
                airtime,
                net_api::AirtimeEvent {
                    interface: a.interface.clone(),
                    utilization_permille: a.utilization_permille,
                    duty_cycle_permille: a.used_permille,
                    compliant: a.compliant,
                }
            );
            push!(
                out,
                DutyCycleCompliance,
                duty_cycle,
                net_api::DutyCycleEvent {
                    interface: a.interface.clone(),
                    used_permille: a.used_permille,
                    limit_permille: a.limit_permille,
                    compliant: a.compliant,
                }
            );
        }
        for w in &c.windows {
            if !old.windows.contains(w) {
                push!(
                    out,
                    ContactWindow,
                    contact_window,
                    net_api::ContactWindowEvent {
                        peer_id: w.peer.clone(),
                        start_ms: w.start_ms,
                        end_ms: w.end_ms,
                        active: w.active,
                    }
                );
            }
        }
    }

    pub(super) fn observe(&mut self, now: Sample, mono: u64) -> Batch {
        let mut out = Batch::new();
        self.paths(&now, mono, &mut out);
        self.transfers(&now, mono, &mut out);
        for (id, m) in &now.media {
            let old = self.last.media.get(id);
            if old.is_none_or(|o| o.state != m.state || o.kind != m.kind) {
                push!(out, MediaState, media, m.clone());
            }
        }
        for (id, m) in &self.last.media {
            if !now.media.contains_key(id) {
                let mut ended = m.clone();
                ended.state = "ended".into();
                push!(out, MediaState, media, ended);
            }
        }
        for (id, p) in &now.plugins {
            if self.last.plugins.get(id) != Some(p) {
                push!(out, PluginLifecycle, plugin, p.clone());
            }
        }
        self.custody(&now, &mut out);
        if now.suite != self.last.suite {
            push!(out, SuiteStatus, suite, now.suite.clone());
        }
        out.truncate(MAX_BATCH);
        let seen = self.last.log_sequence;
        if now.log_sequence > seen {
            let lines: Vec<_> = now
                .logs
                .iter()
                .filter(|line| line.sequence > seen)
                .cloned()
                .collect();
            let dropped = (now.log_sequence - seen).saturating_sub(lines.len() as u64);
            push!(
                out,
                LogTail,
                log_tail,
                net_api::LogTailEvent {
                    lines,
                    dropped_lines: small(dropped),
                }
            );
        }
        self.last = now;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workloads::gating::{AirtimeView, WindowView};

    #[test]
    fn every_observed_class_is_emitted_on_change() {
        let mut watch = Watch::from(Sample::default());
        assert!(watch.observe(Sample::default(), 1_000).is_empty());
        let mut s = Sample::default();
        s.paths.insert(
            "p".into(),
            Path {
                id: "a".into(),
                rtt: 5,
            },
        );
        let transfer = |done| Transfer {
            done,
            total: 100,
            state: "sending".into(),
            live: true,
        };
        s.transfers.insert("t".into(), transfer(10));
        s.media = media_sessions(
            &json!({ "sessions": [{ "id": "m", "kind": "audio", "state": "ringing" }] }),
        );
        s.plugins
            .insert("x".into(), net_api::PluginLifecycleEvent::default());
        s.custody = Some(CustodyView {
            entries: 1,
            capacity: 10,
            airtime: Some(AirtimeView {
                interface: "e0".into(),
                used_permille: 5,
                limit_permille: 10,
                utilization_permille: 500,
                compliant: true,
            }),
            windows: vec![WindowView {
                peer: "p".into(),
                start_ms: 0,
                end_ms: 10,
                active: true,
            }],
        });
        s.suite.suite_id = 1;
        s.log_sequence = 3;
        s.logs.push(net_api::LogLine {
            sequence: 3,
            ..Default::default()
        });
        let mut all = watch.observe(s.clone(), 2_000);
        let tail = all.iter().find_map(|(_, e)| e.log_tail.clone()).unwrap();
        assert_eq!(tail.dropped_lines, 2);
        s.transfers.insert("t".into(), transfer(40));
        s.paths.insert(
            "p".into(),
            Path {
                id: "b".into(),
                rtt: 5,
            },
        );
        let next = watch.observe(s, 3_000);
        let eta = next
            .iter()
            .find_map(|(_, e)| e.time_to_complete.clone())
            .unwrap();
        assert_eq!(eta.eta_ms, 2_000);
        let churn = next.iter().find_map(|(_, e)| e.path_churn.clone()).unwrap();
        assert_eq!((churn.added, churn.migrations), (1, 1));
        all.extend(next);
        for class in EventClass::all() {
            let direct = matches!(
                class,
                EventClass::WorkloadTransition
                    | EventClass::PolicyProvenance
                    | EventClass::EmergencyStop
            );
            assert!(direct || all.iter().any(|(c, _)| *c == class), "{class:?}");
        }
    }
}
