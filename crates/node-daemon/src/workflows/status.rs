// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Typed node status, change events, and stable error codes.

#[path = "status/codes.rs"]
pub(crate) mod codes;
#[path = "status/events.rs"]
mod events;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde_json::{Value, json};

pub(crate) use events::emit;

use super::util::*;
use super::{Ctx, Feature, PeerView, Reply, unknown};
use crate::connectivity::ConnectivityMode;
use crate::role::Surface;
use crate::workloads::WORKLOAD_TUN_VPN;

const MAX_CONTACTS: usize = 1024;

pub(crate) fn open(ctx: &Ctx) -> WfResult<Vec<Arc<dyn Feature>>> {
    Ok(vec![Arc::new(Status {
        watch: Mutex::new(events::Watch::new(ctx)),
    })])
}

/// A value that may not have been measured.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", content = "value", rename_all = "snake_case")]
enum Measured<T> {
    Measured(T),
    Unknown,
}

impl<T> From<Option<T>> for Measured<T> {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Unknown, Self::Measured)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum ConnectionState {
    /// At least one peer is reachable.
    Online,
    /// Links exist but none is confirmed yet.
    Connecting,
    /// The transport runs and no peer is reachable.
    Offline,
    Paused,
    EmergencyStopped,
    ShuttingDown,
    /// No transport is running, so reachability is not observed.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Reachability {
    Online,
    Connecting,
    /// Linked, but the peer cannot speak the current protocol.
    Incompatible,
    /// Reachable only through a learned multi-hop route.
    Routed,
    Offline,
    Blocked,
    Unknown,
}

#[derive(Debug, Serialize)]
struct Connection {
    state: ConnectionState,
    reason: String,
    since_ms: Measured<u64>,
    peers_online: usize,
    peers_connecting: usize,
    /// Median round-trip time over reachable peers.
    latency_ms: Measured<u64>,
    transport: Measured<Transport>,
}

#[derive(Debug, Serialize)]
struct Transport {
    udp_bound: Option<String>,
    lan_discovery: bool,
    radio: bool,
    tx_frames: u64,
    rx_frames: u64,
    errors: u64,
}

#[derive(Debug, Serialize)]
struct ContactStatus {
    id: String,
    endpoint: Option<String>,
    name: String,
    verified: bool,
    reachability: Reachability,
    latency_ms: Measured<u64>,
    hops: Measured<u8>,
    queued: usize,
}

#[derive(Debug, Serialize)]
struct PeerStatus {
    endpoint: String,
    reachability: Reachability,
    latency_ms: Measured<u64>,
    contact: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Capability {
    Available,
    Unavailable,
    Unknown,
}

impl Capability {
    fn of(value: Option<&Value>) -> Self {
        match value {
            Some(Value::Bool(true)) => Self::Available,
            Some(Value::Bool(false)) => Self::Unavailable,
            Some(Value::String(text)) => match text.as_str() {
                "available" | "supported" | "enabled" | "yes" => Self::Available,
                "unavailable" | "unsupported" | "disabled" | "no" => Self::Unavailable,
                _ => Self::Unknown,
            },
            Some(Value::Object(map)) => Self::of(
                map.get("available")
                    .or_else(|| map.get("supported"))
                    .or_else(|| map.get("state")),
            ),
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Serialize)]
struct VpnStatus {
    /// `active`, `inactive`, `unavailable`, `stopped`, or `unknown`.
    state: &'static str,
    reason: String,
    /// `vpn` when the VPN feature answered, otherwise `host`.
    source: &'static str,
    capabilities: BTreeMap<&'static str, Capability>,
    configured: Value,
    effective: Measured<Value>,
    detail: Value,
}

const VPN_CAPABILITIES: [&str; 5] = [
    "groups",
    "split_tunnel",
    "full_tunnel",
    "kill_switch",
    "exit_node",
];

fn reachability(view: &PeerView) -> Reachability {
    match view.state {
        "online" => Reachability::Online,
        "unsupported" => Reachability::Incompatible,
        _ => Reachability::Connecting,
    }
}

fn latency(view: &PeerView) -> Measured<u64> {
    view.rtt_ms.filter(|_| view.state == "online").into()
}

fn connection(ctx: &Ctx, peers: &[PeerView]) -> Connection {
    let transport = ctx.daemon.frame_transport_status().filter(|t| t.enabled);
    let online = peers.iter().filter(|p| p.state == "online").count();
    let connecting = peers.iter().filter(|p| p.state == "connecting").count();
    let mut samples: Vec<u64> = peers
        .iter()
        .filter(|p| p.state == "online")
        .filter_map(|p| p.rtt_ms)
        .collect();
    samples.sort_unstable();
    let median = samples.get(samples.len() / 2).copied();
    let mode = locked(&ctx.daemon.connectivity).mode().clone();
    let (state, reason, since) = if ctx.lifecycle.shutting_down() {
        (ConnectionState::ShuttingDown, String::new(), None)
    } else if ctx.daemon.emergency_stop_is_latched().unwrap_or(true) {
        let since = match mode {
            ConnectivityMode::Paused { since_ms, .. } => Some(since_ms),
            _ => None,
        };
        (
            ConnectionState::EmergencyStopped,
            "emergency stop is latched".into(),
            since,
        )
    } else if let ConnectivityMode::Paused { since_ms, reason } = mode {
        (ConnectionState::Paused, reason, Some(since_ms))
    } else if online > 0 {
        (ConnectionState::Online, String::new(), None)
    } else if connecting > 0 {
        (ConnectionState::Connecting, String::new(), None)
    } else if transport.is_some() {
        (ConnectionState::Offline, String::new(), None)
    } else {
        (
            ConnectionState::Unknown,
            "no network transport is running".into(),
            None,
        )
    };
    Connection {
        state,
        reason,
        since_ms: since.into(),
        peers_online: online,
        peers_connecting: connecting,
        latency_ms: median.into(),
        transport: transport
            .map(|t| Transport {
                udp_bound: t.udp_bound,
                lan_discovery: t.lan_discovery,
                radio: t.radio_bridge,
                tx_frames: t.tx_frames + t.mesh_tx_frames,
                rx_frames: t.rx_frames + t.mesh_rx_frames,
                errors: t.tx_errors + t.rx_errors,
            })
            .into(),
    }
}

fn contacts(ctx: &Ctx, peers: &[PeerView], state: ConnectionState) -> Vec<ContactStatus> {
    let now = ctx.now();
    let routes: BTreeMap<String, u8> = locked(&ctx.daemon.mesh)
        .paths_at(now)
        .into_iter()
        .map(|path| (path.destination, path.hops))
        .collect();
    let mut queued: BTreeMap<String, usize> = BTreeMap::new();
    for item in &locked(&ctx.core).doc.outbox {
        *queued.entry(item.peer.clone()).or_default() += 1;
    }
    let records: Vec<_> = {
        let store = locked(&ctx.daemon.contacts);
        store
            .contacts()
            .iter()
            .take(MAX_CONTACTS)
            .map(|record| {
                let id = record.identity();
                let blocked = record.blocked || id.as_deref().is_some_and(|i| store.is_blocked(i));
                (record.clone(), id, blocked)
            })
            .collect()
    };
    let observing = matches!(
        state,
        ConnectionState::Online | ConnectionState::Connecting | ConnectionState::Offline
    );
    records
        .into_iter()
        .map(|(record, endpoint, blocked)| {
            let id = endpoint.as_deref().unwrap_or("");
            let view = peers.iter().find(|p| !id.is_empty() && p.peer == id);
            let hops = routes.get(id).copied();
            let reach = if blocked {
                Reachability::Blocked
            } else if let Some(view) = view {
                reachability(view)
            } else if endpoint.is_none() || !observing {
                Reachability::Unknown
            } else if hops.is_some() {
                Reachability::Routed
            } else {
                Reachability::Offline
            };
            let name = [&record.petname, &record.claimed_name, &record.peer]
                .into_iter()
                .find(|n| !n.is_empty())
                .cloned()
                .unwrap_or_default();
            ContactStatus {
                reachability: reach,
                latency_ms: view.map_or(Measured::Unknown, latency),
                hops: hops.into(),
                queued: queued.get(id).copied().unwrap_or(0),
                verified: record.verified,
                id: record.peer,
                endpoint,
                name,
            }
        })
        .collect()
}

fn vpn(ctx: &Ctx) -> WfResult<VpnStatus> {
    let (config, host) = {
        let inner = ctx.daemon.lock()?;
        (inner.config.vpn.clone(), inner.host.snapshot().ok())
    };
    let configured = json!({
        "enabled": config.enabled,
        "split_tunnel": config.split_tunnel,
        "routes": config.routes,
        "dns_mode": config.dns_mode,
        "kill_switch": config.kill_switch,
        "exit_node": config.exit_node,
    });
    let tunnels = locked(&ctx.daemon.fastpath)
        .statuses()
        .iter()
        .filter(|s| s.tun_attached)
        .count();
    let effective: Measured<Value> = host
        .as_ref()
        .map(|h| {
            json!({
                "routes": h.routes,
                "dns_mode": h.resolver,
                "kill_switch": h.firewall_enabled,
                "exit_node": h.exit_node,
                "tunnels": h.tunnels.len() + tunnels,
            })
        })
        .into();
    let mut out = VpnStatus {
        state: "unknown",
        reason: String::new(),
        source: "host",
        capabilities: VPN_CAPABILITIES
            .iter()
            .map(|name| (*name, Capability::Unknown))
            .collect(),
        configured,
        effective,
        detail: Value::Null,
    };
    let gate = ctx.gate("vpn");
    let closed = if !ctx.supports(Surface::TunVpn) {
        Some(("unavailable", "this node's role has no VPN".to_owned()))
    } else if ctx.daemon.workload_is_stopped(WORKLOAD_TUN_VPN) {
        Some(("stopped", "the tun-vpn workload is stopped".to_owned()))
    } else if !gate.open {
        Some(("unavailable", gate.reason))
    } else {
        None
    };
    if let Some((state, reason)) = closed {
        out.state = state;
        out.reason = reason;
        out.capabilities
            .values_mut()
            .for_each(|c| *c = Capability::Unavailable);
        return Ok(out);
    }
    if let Some(h) = &host {
        let live = tunnels > 0 || !h.tunnels.is_empty();
        out.state = if live { "active" } else { "inactive" };
    }
    if ctx.feature("vpn").is_some() {
        match ctx.invoke("vpn.status", json!({}), &[]) {
            Ok(reply) => {
                let detail = reply.value;
                out.source = "vpn";
                let caps = detail
                    .get("capabilities")
                    .or_else(|| detail.get("effective_capabilities"));
                for (name, slot) in &mut out.capabilities {
                    *slot = Capability::of(caps.and_then(|c| c.get(*name)));
                }
                let reported = detail
                    .get("active")
                    .or_else(|| detail.get("connected"))
                    .and_then(Value::as_bool);
                match (reported, detail.get("state").and_then(Value::as_str)) {
                    (Some(true), _) | (None, Some("active" | "connected" | "up")) => {
                        out.state = "active";
                    }
                    (Some(false), _)
                    | (None, Some("inactive" | "disconnected" | "down" | "off" | "idle")) => {
                        out.state = "inactive";
                    }
                    (None, Some("unavailable")) => {
                        out.state = "unavailable";
                        out.reason = detail
                            .get("reason")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned();
                    }
                    (None, Some("stopped")) => {
                        out.state = "stopped";
                        out.reason = detail
                            .get("reason")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned();
                    }
                    _ => {}
                }
                out.detail = detail;
            }
            Err(error) => {
                out.state = "unknown";
                out.reason = error.to_string();
            }
        }
    }
    Ok(out)
}

struct Status {
    watch: Mutex<events::Watch>,
}

impl Feature for Status {
    fn name(&self) -> &'static str {
        "status"
    }

    fn snapshot(&self, ctx: &Ctx) -> Value {
        let peers = ctx.peers();
        let connection = connection(ctx, &peers);
        let contacts = contacts(ctx, &peers, connection.state);
        json!({ "connection": connection, "contacts": contacts })
    }

    fn tick(&self, ctx: &Ctx) {
        let mono = ctx.mono();
        if !locked(&self.watch).due(mono) {
            return;
        }
        let sample = events::Sample::take(ctx);
        let batch = locked(&self.watch).observe(sample, mono);
        for (class, event) in batch {
            emit(ctx, class, event);
        }
    }

    fn call(&self, ctx: &Ctx, op: &str, args: Value, _payload: &[u8]) -> WfResult<Reply> {
        match op {
            "snapshot" | "status" => {
                let peers = ctx.peers();
                let connection = connection(ctx, &peers);
                let contacts = contacts(ctx, &peers, connection.state);
                let peers: Vec<PeerStatus> = peers
                    .iter()
                    .map(|p| PeerStatus {
                        endpoint: p.peer.clone(),
                        reachability: reachability(p),
                        latency_ms: latency(p),
                        contact: ctx.is_contact(&p.peer),
                    })
                    .collect();
                let now = ctx.now();
                let (role, generation, floor) = {
                    let inner = ctx.daemon.lock()?;
                    (
                        inner.role.key(),
                        inner.generation,
                        inner.config.crypto.suite_floor,
                    )
                };
                let custody = locked(&ctx.daemon.services).custody_view(now);
                let outbox = locked(&ctx.core).doc.outbox.len();
                let airtime: Measured<Value> = custody
                    .as_ref()
                    .and_then(|c| c.airtime.as_ref())
                    .map(|a| {
                        json!({
                            "interface": a.interface,
                            "used_permille": a.used_permille,
                            "limit_permille": a.limit_permille,
                            "utilization_permille": a.utilization_permille,
                            "compliant": a.compliant,
                        })
                    })
                    .into();
                let stored: Measured<Value> = custody
                    .as_ref()
                    .map(|c| json!({ "depth": c.entries, "capacity": c.capacity }))
                    .into();
                let suite = events::suite(floor, now);
                Ok(json!({
                    "now_ms": now,
                    "role": role,
                    "generation": generation,
                    "endpoint": ctx.me(),
                    "connection": connection,
                    "peers": peers,
                    "contacts": contacts,
                    "vpn": vpn(ctx)?,
                    "queues": {
                        "outbox": { "depth": outbox, "capacity": super::MAX_OUTBOX },
                        "custody": stored,
                    },
                    "airtime": airtime,
                    "suite": { "id": suite.suite_id, "state": suite.state },
                })
                .into())
            }
            "connection.status" => Reply::of(&connection(ctx, &ctx.peers())),
            "contacts.list" | "contact.list" => {
                let peers = ctx.peers();
                let state = connection(ctx, &peers).state;
                Ok(json!({ "contacts": contacts(ctx, &peers, state) }).into())
            }
            "contacts.get" => {
                let wanted = arg(&args, "contact")?;
                let peers = ctx.peers();
                let state = connection(ctx, &peers).state;
                let found = contacts(ctx, &peers, state)
                    .into_iter()
                    .find(|c| c.id == wanted || c.endpoint.as_deref() == Some(wanted))
                    .ok_or_else(|| codes::coded("not_found", missing("contact not found")))?;
                Reply::of(&found)
            }
            "vpn.status" => Reply::of(&vpn(ctx)?),
            "errors.list" => {
                let list: Vec<Value> = codes::CODES
                    .iter()
                    .map(|(code, text)| json!({ "code": code, "description": text }))
                    .collect();
                Ok(json!({ "format": "[code:<code>] <message>", "codes": list }).into())
            }
            "events.list" | "events.poll" => {
                let after = args.get("after").and_then(Value::as_u64).unwrap_or(0);
                let limit = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .map_or(100, |n| n.clamp(1, 500)) as usize;
                let inner = ctx.daemon.lock()?;
                let list: Vec<Value> = inner
                    .events
                    .iter()
                    .filter(|e| e.sequence > after)
                    .take(limit)
                    .map(|e| {
                        let name = net_api::EventClass::all()
                            .into_iter()
                            .find(|c| c.code() == e.class)
                            .map_or("unspecified", net_api::EventClass::name);
                        json!({ "class": name, "event": e })
                    })
                    .collect();
                Ok(json!({
                    "epoch": inner.event_epoch.to_string(),
                    "latest": inner.next_event_sequence,
                    "events": list,
                })
                .into())
            }
            _ => Err(unknown(op)),
        }
    }
}
