// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Signed VPN groups, membership sync, and the tunnel data plane.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use core::net::Ipv6Addr;
use net_vpn::group::{
    Action, Forwarding, Gateway, GroupError, GroupLog, Head, Hello, Id, Mode, Policy, Route,
    SignedConsent, Tunnel, decode_batch, encode_batch, parse_packet, udp_packet,
};
use net_vpn::helper::{Device, RemoteDevice};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::core_state::{DEFAULT_TTL_MS, NewRequest};
use super::util::*;
use super::{Ctx, Feature, Inbound, Reply, Request, RequestState, unknown};
use crate::error::DaemonError;
use crate::workloads::WORKLOAD_TUN_VPN;

const NAME: &str = "vpn";
const STORE: &str = "vpn";
const BLOB: &str = "vpn";
const MAX_NETWORKS: usize = 32;
const MAX_INVITES: usize = 64;
const INVITE_TTL_MS: u64 = 24 * 3600 * 1000;
const KIND_INVITE: &str = "vpn_invite";
const KIND_TRANSFER: &str = "vpn_transfer";
const KIND_POLICY: &str = "vpn_policy";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    networks: BTreeMap<String, Net>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Net {
    id: String,
    name: String,
    created_ms: u64,
    forwarding: Forwarding,
    /// Whether the user asked this node to connect when allowed.
    connect: bool,
    /// Whether this node should connect automatically while eligible.
    #[serde(default = "default_auto_connect")]
    auto_connect: bool,
    invites: Vec<Invite>,
    pending_policy: String,
}

const fn default_auto_connect() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Invite {
    id: String,
    peer: String,
    grant: bool,
    expires_ms: u64,
    state: String,
}

struct Active {
    tunnel: Tunnel,
    device: Option<RemoteDevice>,
    forwarding: Forwarding,
    device_error: String,
}

pub(crate) fn open(ctx: &Ctx) -> WfResult<Vec<Arc<dyn Feature>>> {
    let saved: Saved = ctx.load(NAME).unwrap_or_default();
    let mut logs = BTreeMap::new();
    for net in saved.networks.values() {
        let Some(bytes) = ctx.get_blob(BLOB, &net.id)? else {
            continue;
        };
        match GroupLog::from_bytes(&bytes) {
            Ok(log) => {
                logs.insert(net.id.clone(), log);
            }
            Err(error) => ctx.log(
                "warn",
                &format!("vpn network {} state is corrupt: {error}", net.id),
            ),
        }
    }
    Ok(vec![Arc::new(Vpn {
        state: Mutex::new(State { saved, logs }),
        active: Mutex::new(BTreeMap::new()),
        auto_attempts: Mutex::new(BTreeMap::new()),
    })])
}

struct State {
    saved: Saved,
    logs: BTreeMap<String, GroupLog>,
}

struct Vpn {
    state: Mutex<State>,
    active: Mutex<BTreeMap<String, Active>>,
    auto_attempts: Mutex<BTreeMap<String, u64>>,
}

fn gerr(error: GroupError) -> DaemonError {
    match error {
        GroupError::Denied(why) | GroupError::Limit(why) => denied(why),
        GroupError::Invalid(why) | GroupError::Malformed(why) => invalid(why),
        GroupError::StaleEpoch => invalid("the VPN group epoch has changed"),
        GroupError::UnknownParent => invalid("earlier group history is missing"),
        GroupError::BadSignature => denied("signature verification failed"),
        GroupError::Crypto => storage("cryptographic operation failed"),
    }
}

fn id_of_key(public_key: &[u8]) -> WfResult<Id> {
    Id::of_key(public_key).map_err(gerr)
}

fn me_id(ctx: &Ctx) -> WfResult<(Arc<net_crypto::SignatureKeyPair>, Id)> {
    let key = ctx.identity()?;
    let id = id_of_key(key.public_key().as_bytes())?;
    Ok((key, id))
}

fn peer_of(id: &Id) -> String {
    id.to_string()
}

fn parse_peer(text: &str) -> WfResult<Id> {
    let value = endpoint(text)?;
    value
        .parse::<Id>()
        .map_err(|_| invalid("a 32-character member id is required"))
}

fn resolve_peer(ctx: &Ctx, text: &str) -> WfResult<Id> {
    let value = ctx.resolve_peer(text)?;
    value
        .parse::<Id>()
        .map_err(|_| invalid("a 32-character member id is required"))
}

fn route_list(policy: &Policy) -> Vec<String> {
    let mut out = Vec::new();
    for gateway in &policy.gateways {
        for route in &gateway.routes {
            out.push(route.to_string());
        }
    }
    out
}

fn view_state(net: &Net, log: &GroupLog, me: Id, active: Option<&Active>, now: u64) -> Value {
    let state = log.state();
    let members: Vec<Value> = state
        .members
        .iter()
        .map(|(id, member)| {
            json!({
                "peer": peer_of(id),
                "role": match member.role {
                    net_vpn::group::Role::Owner => "owner",
                    net_vpn::group::Role::Admin => "admin",
                    net_vpn::group::Role::Member => "member",
                },
                "admin": matches!(member.role, net_vpn::group::Role::Admin | net_vpn::group::Role::Owner),
                "connect": member.granted,
                "granted": member.granted,
                "state": "active",
                "address": member.address.to_string(),
                "accepted_policy": member.accepted_policy,
                "joined": member.joined.to_string(),
                "disconnected": member.disconnected.map(|id| id.to_string()),
            })
        })
        .collect();
    let gateways: Vec<Value> = state
        .policy
        .gateways
        .iter()
        .map(|gateway| {
            json!({
                "member": gateway.member.to_string(),
                "routes": gateway.routes.iter().map(ToString::to_string).collect::<Vec<_>>(),
                "exit": gateway.exit,
            })
        })
        .collect();
    let my = state.members.get(&me);
    let links: Vec<Value> = active.map_or_else(Vec::new, |a| {
        a.tunnel
            .links()
            .into_iter()
            .map(|link| {
                json!({
                    "peer": link.peer.to_string(),
                    "session": link.session.map(|s| s.to_string()),
                    "epoch": link.epoch,
                    "sent_packets": link.counters.sent_packets,
                    "sent_bytes": link.counters.sent_bytes,
                    "received_packets": link.counters.received_packets,
                    "received_bytes": link.counters.received_bytes,
                    "dropped": link.counters.dropped,
                })
            })
            .collect()
    });
    let invites: Vec<Value> = net
        .invites
        .iter()
        .filter(|invite| invite.expires_ms > now)
        .map(|invite| {
            json!({
                "id": invite.id,
                "network": net.id,
                "peer": invite.peer,
                "grant": invite.grant,
                "expires_ms": invite.expires_ms,
                "state": invite.state,
            })
        })
        .collect();
    json!({
        "id": net.id,
        "network": net.id,
        "name": state.name,
        "owner": state.owner.to_string(),
        "me": me.to_string(),
        "local_connected": active.is_some(),
        "connected": active.is_some(),
        "address": my.map(|m| m.address.to_string()),
        "members": members,
        "member_count": state.members.len(),
        "policy": {
            "gateways": gateways,
            "revision": state.policy_revision.to_string(),
        },
        "routes": route_list(&state.policy),
        "exit_node": net.forwarding.exit.map(|id| id.to_string()).unwrap_or_default(),
        "forwarding": net.forwarding,
        "epoch": state.epoch,
        "epoch_id": state.epoch_id.to_string(),
        "service_running": state.service_running,
        "auto_connect": net.auto_connect,
        "deleted": state.deleted,
        "created_ms": net.created_ms,
        "updated_ms": state.updated_ms,
        "transfer": state.transfer.map(|t| json!({
            "proposal": t.proposal.to_string(),
            "successor": t.successor.to_string(),
        })),
        "accepted_policy": my.map(|m| m.accepted_policy).unwrap_or(false),
        "may_connect": state.may_connect(me).is_ok(),
        "connected_links": links,
        "counters": active.map(|a| json!({
            "sent_packets": a.tunnel.counters().sent_packets,
            "sent_bytes": a.tunnel.counters().sent_bytes,
            "received_packets": a.tunnel.counters().received_packets,
            "received_bytes": a.tunnel.counters().received_bytes,
            "dropped": a.tunnel.counters().dropped,
        })),
        "gateways_live": active.map(|a| a.tunnel.gateways_live()),
        "device_error": active.map(|a| a.device_error.clone()).unwrap_or_default(),
        "invites": invites,
        "invites_pending": state.transfer.is_some() && state.transfer.is_some_and(|t| peer_of(&t.successor) == me.to_string()),
    })
}

fn write_log(ctx: &Ctx, log: &GroupLog) -> WfResult<()> {
    ctx.put_blob(BLOB, &log.network().to_string(), &log.to_bytes())
}

fn save_state(ctx: &Ctx, state: &State) -> WfResult<()> {
    ctx.save(STORE, &state.saved)
}

fn insert_log(ctx: &Ctx, state: &mut State, log: GroupLog, net: Option<Net>) -> WfResult<()> {
    let id = log.network().to_string();
    let created = log.state().created_ms;
    state.logs.insert(id.clone(), log);
    if !state.saved.networks.contains_key(&id) {
        let mut net = net.unwrap_or_default();
        net.id.clone_from(&id);
        if net.name.is_empty() {
            net.name = state
                .logs
                .get(&id)
                .map(|log| log.state().name.clone())
                .unwrap_or_default();
        }
        net.created_ms = if net.created_ms == 0 {
            created
        } else {
            net.created_ms
        };
        state.saved.networks.insert(id.clone(), net);
    }
    write_log(
        ctx,
        state
            .logs
            .get(&id)
            .ok_or_else(|| storage("vpn state missing"))?,
    )?;
    save_state(ctx, state)
}

fn require_net<'a>(state: &'a State, id: &str) -> WfResult<(&'a Net, &'a GroupLog)> {
    let log = state
        .logs
        .get(id)
        .ok_or_else(|| missing("VPN network not found"))?;
    let net = state
        .saved
        .networks
        .get(id)
        .ok_or_else(|| missing("VPN network not found"))?;
    Ok((net, log))
}

fn policy_arg(args: &Value) -> WfResult<Policy> {
    let entries = args
        .get("gateways")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut gateways = Vec::new();
    for entry in entries {
        let member = parse_peer(arg(&entry, "member")?)?;
        let exit = entry.get("exit").and_then(Value::as_bool).unwrap_or(false);
        let mut routes = Vec::new();
        for route in entry
            .get("routes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let text = route
                .as_str()
                .ok_or_else(|| invalid("route must be a string"))?;
            routes.push(text.parse::<Route>().map_err(gerr)?);
        }
        gateways.push(Gateway {
            member,
            routes,
            exit,
        });
    }
    Ok(Policy { gateways }.normalized())
}

impl State {
    fn persist(&self, ctx: &Ctx) -> WfResult<()> {
        save_state(ctx, self)
    }

    fn request_sync(&self, ctx: &Ctx, id: &str) -> WfResult<()> {
        broadcast_head_vpn(ctx, self, id, None);
        Ok(())
    }
}

const VPN_DISABLED: &str = "vpn.enabled is off; enable VPN in settings first";

fn gate(ctx: &Ctx) -> WfResult<()> {
    if ctx.daemon.workload_is_stopped(WORKLOAD_TUN_VPN) {
        return Err(DaemonError::Supervisor(String::from(
            "the tun-vpn workload is stopped",
        )));
    }
    if !ctx.config()?.vpn.enabled {
        return Err(invalid(VPN_DISABLED));
    }
    ctx.require_gate("vpn")
}

fn forward_from_net(net: &Net, log: &GroupLog) -> Forwarding {
    let mut forwarding = net.forwarding;
    if let Some(exit) = forwarding.exit
        && !log.state().members.contains_key(&exit)
    {
        forwarding.exit = None;
        if forwarding.mode == Mode::Full {
            forwarding.mode = Mode::Split;
        }
    }
    if forwarding.mode == Mode::Full && forwarding.exit.is_none() {
        forwarding.exit = log
            .state()
            .policy
            .gateways
            .iter()
            .find(|gateway| gateway.exit)
            .map(|gateway| gateway.member);
        if forwarding.exit.is_none() {
            forwarding.mode = Mode::Split;
        }
    }
    forwarding
}

fn open_device(tunnel: &Tunnel, forwarding: Forwarding) -> Result<RemoteDevice, String> {
    let endpoint = std::env::var("QUANTLINKS_TUN_HELPER")
        .unwrap_or_else(|_| net_vpn::helper::DEFAULT_ENDPOINT.to_owned());
    let routes: Vec<Route> = tunnel
        .routes()
        .into_iter()
        .map(|(route, _)| route)
        .collect();
    RemoteDevice::open(&endpoint, tunnel.address(), routes, forwarding.serve)
}

fn tunnel_state(state: &State, id: &str) -> WfResult<(net_vpn::group::GroupState, Forwarding)> {
    let (net, log) = require_net(state, id)?;
    Ok((log.state().clone(), forward_from_net(net, log)))
}

fn connect_network(
    ctx: &Ctx,
    state: &mut State,
    active: &mut BTreeMap<String, Active>,
    id: &str,
    forwarding: Option<Forwarding>,
) -> WfResult<Value> {
    gate(ctx)?;
    let (_key, me) = me_id(ctx)?;
    let (net, log) = require_net(state, id)?;
    if log.state().deleted {
        return Err(denied("this VPN network was deleted"));
    }
    let mut forwarding = forwarding.unwrap_or_else(|| forward_from_net(net, log));
    if forwarding.mode == Mode::Overlay && net.forwarding.mode != Mode::Overlay {
        forwarding.mode = net.forwarding.mode;
    }
    if forwarding.mode == Mode::Full && forwarding.exit.is_none() {
        forwarding = forward_from_net(net, log);
    }
    let tunnel = Tunnel::new(log.state(), me, forwarding).map_err(gerr)?;
    let device = open_device(&tunnel, forwarding).map_err(|error| {
        if error.contains("No such file or directory") || error.contains("os error 2") {
            unavailable(
                "the VPN TUN helper is not running; install and start quantlinks-tun-helper",
            )
        } else {
            unavailable(format!("cannot open the VPN tunnel device: {error}"))
        }
    })?;
    let address = tunnel.address().to_string();
    if let Some(net) = state.saved.networks.get_mut(id) {
        net.connect = true;
        net.forwarding = forwarding;
    }
    state.persist(ctx)?;
    active.insert(
        id.to_owned(),
        Active {
            tunnel,
            device: Some(device),
            forwarding,
            device_error: String::new(),
        },
    );
    Ok(json!({
        "connected": true,
        "network": id,
        "address": address,
        "forwarding": forwarding,
    }))
}

impl Vpn {
    fn respond(&self, ctx: &Ctx, op: &str, args: Value, payload: &[u8]) -> WfResult<Reply> {
        let (_key, me) = me_id(ctx)?;
        let mut guard = locked(&self.state);
        let st = &mut *guard;
        let now = ctx.now();
        let value = match op {
            "status" => {
                let gate = ctx.gate("vpn");
                let enabled = ctx.config().map(|c| c.vpn.enabled).unwrap_or(false);
                let active = locked(&self.active);
                let connected = active.len();
                let mut links = 0usize;
                let mut sent = 0u64;
                let mut received = 0u64;
                for item in active.values() {
                    links += item.tunnel.links().len();
                    sent += item.tunnel.counters().sent_packets;
                    received += item.tunnel.counters().received_packets;
                }
                let open = gate.open && enabled;
                let reason = if !gate.open {
                    gate.reason.clone()
                } else if !enabled {
                    VPN_DISABLED.to_owned()
                } else {
                    String::new()
                };
                json!({
                    "state": if !open { "unavailable" } else if connected > 0 { "active" } else { "inactive" },
                    "reason": reason,
                    "active": connected > 0,
                    "connected": connected > 0,
                    "networks": st.saved.networks.len(),
                    "connected_networks": connected,
                    "links": links,
                    "sent_packets": sent,
                    "received_packets": received,
                    "development": gate.development,
                    "capabilities": {
                        "groups": open,
                        "split_tunnel": open,
                        "full_tunnel": open,
                        "kill_switch": open && ctx.config().map(|c| c.vpn.kill_switch).unwrap_or(false),
                        "exit_node": open,
                        "tun_helper": net_vpn::helper::probe(&std::env::var("QUANTLINKS_TUN_HELPER").unwrap_or_else(|_| net_vpn::helper::DEFAULT_ENDPOINT.to_owned())).is_ok(),
                    },
                })
            }
            "limits" => json!({
                "max_networks": MAX_NETWORKS,
                "max_invites": MAX_INVITES,
                "max_members": net_vpn::group::MAX_MEMBERS,
                "max_gateways": net_vpn::group::MAX_GATEWAYS,
                "max_routes": net_vpn::group::MAX_ROUTES,
                "max_name_bytes": net_vpn::group::MAX_NAME,
                "max_invite_ms": net_vpn::group::MAX_INVITE_MS,
                "invite_ttl_ms": INVITE_TTL_MS,
                "modes": ["overlay", "split", "full"],
            }),
            "list" => {
                let active = locked(&self.active);
                let networks: Vec<Value> = st
                    .logs
                    .iter()
                    .filter_map(|(id, log)| {
                        let net = st.saved.networks.get(id)?;
                        Some(view_state(net, log, me, active.get(id), now))
                    })
                    .collect();
                json!({
                    "networks": networks,
                    "deleted": st
                        .saved
                        .networks
                        .values()
                        .filter(|net| st.logs.get(&net.id).is_none())
                        .map(|net| net.id.clone())
                        .collect::<Vec<_>>(),
                })
            }
            "get" => {
                let id = arg(&args, "network")?;
                let (net, log) = require_net(st, id)?;
                let active = locked(&self.active);
                view_state(net, log, me, active.get(id), now)
            }
            "create" => {
                gate(ctx)?;
                let name = arg(&args, "name")?;
                net_vpn::group::check_name(name).map_err(gerr)?;
                if st.saved.networks.len() >= MAX_NETWORKS {
                    return Err(invalid("VPN network limit reached"));
                }
                let entropy = Id::from_bytes(random::<16>()?);
                let running = args
                    .get("service_running")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let log = GroupLog::create(&_key, name, entropy, running, now).map_err(gerr)?;
                let id = log.network().to_string();
                let nick = args
                    .get("nickname")
                    .and_then(Value::as_str)
                    .unwrap_or(name)
                    .to_owned();
                let auto_connect = args
                    .get("auto_connect")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let net = Net {
                    id: id.clone(),
                    name: nick,
                    created_ms: now,
                    connect: false,
                    auto_connect,
                    forwarding: Forwarding::default(),
                    invites: Vec::new(),
                    pending_policy: String::new(),
                };
                insert_log(ctx, st, log, Some(net))?;
                if let Some(peer_text) = args.get("peer").and_then(Value::as_str)
                    && !peer_text.trim().is_empty()
                {
                    let peer = resolve_peer(ctx, peer_text)?;
                    if peer == me {
                        return Err(invalid("cannot invite this node"));
                    }
                    let grant = args
                        .get("grant")
                        .or_else(|| args.get("connect"))
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let ttl = args
                        .get("ttl_ms")
                        .and_then(Value::as_u64)
                        .unwrap_or(INVITE_TTL_MS)
                        .min(net_vpn::group::MAX_INVITE_MS);
                    let invite = Id::from_bytes(random::<16>()?);
                    let (body, tag) = {
                        let (_net, log) = require_net(st, &id)?;
                        let consent = log
                            .offer(me, peer, invite, grant, now, now.saturating_add(ttl))
                            .map_err(gerr)?;
                        (
                            json!({
                                "network": log.network().to_string(),
                                "name": log.state().name,
                                "consent": consent,
                                "owner": log.state().owner.to_string(),
                            }),
                            format!("vpn:{}:{}", log.network(), invite),
                        )
                    };
                    ctx.send_full(&peer_of(&peer), NAME, "offer", body, &[], &tag, ttl)?;
                    let entry = Invite {
                        id: invite.to_string(),
                        peer: peer_of(&peer),
                        grant,
                        expires_ms: now.saturating_add(ttl),
                        state: String::from("pending"),
                    };
                    if let Some(net) = st.saved.networks.get_mut(&id) {
                        net.invites.retain(|i| i.expires_ms > now);
                        net.invites.push(entry);
                    }
                    st.persist(ctx)?;
                }
                let (net, log) = require_net(st, &id)?;
                view_state(net, log, me, None, now)
            }
            "set_auto_connect" => {
                let id = arg(&args, "network")?;
                let enabled = args
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .ok_or_else(|| invalid("enabled is required"))?;
                if let Some(net) = st.saved.networks.get_mut(id) {
                    net.auto_connect = enabled;
                } else {
                    return Err(missing("VPN network not found"));
                }
                st.persist(ctx)?;
                let (net, log) = require_net(st, id)?;
                let active = locked(&self.active);
                view_state(net, log, me, active.get(id), now)
            }
            "invite" => {
                gate(ctx)?;
                let id = arg(&args, "network")?;
                let peer = resolve_peer(ctx, arg(&args, "peer")?)?;
                let grant = args
                    .get("grant")
                    .or_else(|| args.get("connect"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let ttl = args
                    .get("ttl_ms")
                    .and_then(Value::as_u64)
                    .unwrap_or(INVITE_TTL_MS)
                    .min(net_vpn::group::MAX_INVITE_MS);
                if peer == me {
                    return Err(invalid("cannot invite this node"));
                }
                let (net, log) = require_net(st, id)?;
                if net.invites.len() >= MAX_INVITES {
                    return Err(invalid("too many open VPN invites"));
                }
                let log_state = log.state();
                if !log_state.administers(me) {
                    return Err(denied("only an owner or administrator may invite"));
                }
                if log_state.members.contains_key(&peer) {
                    return Err(invalid("this peer is already a member"));
                }
                let invite = Id::from_bytes(random::<16>()?);
                let consent = log
                    .offer(me, peer, invite, grant, now, now.saturating_add(ttl))
                    .map_err(gerr)?;
                let body = json!({
                    "network": log.network().to_string(),
                    "name": log.state().name,
                    "consent": consent,
                    "owner": log.state().owner.to_string(),
                });
                let tag = format!("vpn:{}:{}", log.network(), invite);
                ctx.send_full(&peer_of(&peer), NAME, "offer", body, &[], &tag, ttl)?;
                let entry = Invite {
                    id: invite.to_string(),
                    peer: peer_of(&peer),
                    grant,
                    expires_ms: now.saturating_add(ttl),
                    state: String::from("pending"),
                };
                if let Some(net) = st.saved.networks.get_mut(id) {
                    net.invites.retain(|i| i.expires_ms > now);
                    net.invites.push(entry.clone());
                }
                st.persist(ctx)?;
                json!({
                    "invite": entry.id,
                    "network": id,
                    "peer": entry.peer,
                    "grant": entry.grant,
                    "expires_ms": entry.expires_ms,
                    "state": "pending",
                })
            }
            "cancel_invite" => {
                let id = arg(&args, "network")?;
                let invite = arg(&args, "invite")?;
                let tag = {
                    let (_net, log) = require_net(st, id)?;
                    if !log.state().administers(me) {
                        return Err(denied("only an owner or administrator may cancel"));
                    }
                    format!("vpn:{}:{}", log.network(), invite)
                };
                ctx.withdraw(&tag);
                if let Some(net) = st.saved.networks.get_mut(id) {
                    net.invites.retain(|i| i.id != invite);
                }
                st.persist(ctx)?;
                json!({ "cancelled": true, "invite": invite })
            }
            "remove_member" => {
                gate(ctx)?;
                let (network_id, action) = {
                    let id = arg(&args, "network")?;
                    let peer = resolve_peer(ctx, arg(&args, "peer")?)?;
                    let (_, log) = require_net(st, id)?;
                    (log.network().to_string(), Action::Remove { member: peer })
                };
                let now = ctx.now();
                let log = st
                    .logs
                    .get_mut(&network_id)
                    .ok_or_else(|| missing("VPN network not found"))?;
                log.author(&_key, now, action).map_err(gerr)?;
                write_log(ctx, log)?;
                broadcast_head_vpn(ctx, st, &network_id, None);
                st.persist(ctx)?;
                let (net, log) = require_net(st, &network_id)?;
                let active = locked(&self.active);
                view_state(net, log, me, active.get(&network_id), now)
            }
            "leave" => {
                let id = arg(&args, "network")?;
                let net_id = {
                    let (_net, log) = require_net(st, id)?;
                    log.network().to_string()
                };
                let log = st
                    .logs
                    .get_mut(&net_id)
                    .ok_or_else(|| missing("VPN network not found"))?;
                log.author(&_key, now, Action::Leave).map_err(gerr)?;
                write_log(ctx, log)?;
                let mut active = locked(&self.active);
                active.remove(&net_id);
                st.saved.networks.remove(&net_id);
                save_state(ctx, st)?;
                json!({ "left": true, "network": net_id })
            }
            "set_grant" => {
                gate(ctx)?;
                let id = arg(&args, "network")?;
                let peer = resolve_peer(ctx, arg(&args, "peer")?)?;
                let granted = args
                    .get("granted")
                    .or_else(|| args.get("connect"))
                    .and_then(Value::as_bool)
                    .ok_or_else(|| invalid("granted is required"))?;
                let log = st
                    .logs
                    .get_mut(id)
                    .ok_or_else(|| missing("VPN network not found"))?;
                log.author(
                    &_key,
                    now,
                    Action::SetGrant {
                        member: peer,
                        granted,
                    },
                )
                .map_err(gerr)?;
                write_log(ctx, log)?;
                broadcast_head_vpn(ctx, st, id, None);
                st.persist(ctx)?;
                if !granted {
                    {
                        let (group, forwarding) = tunnel_state(st, id)?;
                        self.update_tunnel(ctx, id, &group, forwarding);
                    }
                }
                let (net, log) = require_net(st, id)?;
                let active = locked(&self.active);
                view_state(net, log, me, active.get(id), now)
            }
            "set_admin" => {
                let id = arg(&args, "network")?;
                let peer = resolve_peer(ctx, arg(&args, "peer")?)?;
                let admin = args
                    .get("admin")
                    .and_then(Value::as_bool)
                    .ok_or_else(|| invalid("admin is required"))?;
                let log = st
                    .logs
                    .get_mut(id)
                    .ok_or_else(|| missing("VPN network not found"))?;
                log.author(
                    &_key,
                    now,
                    Action::SetAdmin {
                        member: peer,
                        admin,
                    },
                )
                .map_err(gerr)?;
                write_log(ctx, log)?;
                broadcast_head_vpn(ctx, st, id, None);
                st.persist(ctx)?;
                let (net, log) = require_net(st, id)?;
                let active = locked(&self.active);
                view_state(net, log, me, active.get(id), now)
            }
            "set_service" => {
                gate(ctx)?;
                let id = arg(&args, "network")?;
                let running = args
                    .get("running")
                    .and_then(Value::as_bool)
                    .ok_or_else(|| invalid("running is required"))?;
                let log = st
                    .logs
                    .get_mut(id)
                    .ok_or_else(|| missing("VPN network not found"))?;
                log.author(&_key, now, Action::SetService { running })
                    .map_err(gerr)?;
                write_log(ctx, log)?;
                broadcast_head_vpn(ctx, st, id, None);
                st.persist(ctx)?;
                if !running {
                    {
                        let (group, forwarding) = tunnel_state(st, id)?;
                        self.update_tunnel(ctx, id, &group, forwarding);
                    }
                }
                let (net, log) = require_net(st, id)?;
                let active = locked(&self.active);
                view_state(net, log, me, active.get(id), now)
            }
            "disconnect_member" => {
                gate(ctx)?;
                let id = arg(&args, "network")?;
                let peer = resolve_peer(ctx, arg(&args, "peer")?)?;
                let log = st
                    .logs
                    .get_mut(id)
                    .ok_or_else(|| missing("VPN network not found"))?;
                log.author(&_key, now, Action::Disconnect { member: peer })
                    .map_err(gerr)?;
                write_log(ctx, log)?;
                broadcast_head_vpn(ctx, st, id, None);
                st.persist(ctx)?;
                {
                    let (group, forwarding) = tunnel_state(st, id)?;
                    self.update_tunnel(ctx, id, &group, forwarding);
                }
                let (net, log) = require_net(st, id)?;
                let active = locked(&self.active);
                view_state(net, log, me, active.get(id), now)
            }
            "propose_transfer" => {
                let id = arg(&args, "network")?;
                let successor = resolve_peer(ctx, arg(&args, "successor")?)?;
                let log = st
                    .logs
                    .get_mut(id)
                    .ok_or_else(|| missing("VPN network not found"))?;
                log.author(&_key, now, Action::ProposeTransfer { successor })
                    .map_err(gerr)?;
                write_log(ctx, log)?;
                broadcast_head_vpn(ctx, st, id, None);
                st.persist(ctx)?;
                let (net, log) = require_net(st, id)?;
                let active = locked(&self.active);
                view_state(net, log, me, active.get(id), now)
            }
            "accept_transfer" => {
                let id = arg(&args, "network")?;
                let log = st
                    .logs
                    .get_mut(id)
                    .ok_or_else(|| missing("VPN network not found"))?;
                let proposal = log
                    .state()
                    .transfer
                    .map(|t| t.proposal)
                    .ok_or_else(|| missing("no ownership transfer is pending"))?;
                log.author(&_key, now, Action::AcceptTransfer { proposal })
                    .map_err(gerr)?;
                write_log(ctx, log)?;
                broadcast_head_vpn(ctx, st, id, None);
                st.persist(ctx)?;
                let (net, log) = require_net(st, id)?;
                let active = locked(&self.active);
                view_state(net, log, me, active.get(id), now)
            }
            "close_transfer" => {
                let id = arg(&args, "network")?;
                let log = st
                    .logs
                    .get_mut(id)
                    .ok_or_else(|| missing("VPN network not found"))?;
                let proposal = log
                    .state()
                    .transfer
                    .map(|t| t.proposal)
                    .ok_or_else(|| missing("no ownership transfer is pending"))?;
                log.author(&_key, now, Action::CloseTransfer { proposal })
                    .map_err(gerr)?;
                write_log(ctx, log)?;
                broadcast_head_vpn(ctx, st, id, None);
                st.persist(ctx)?;
                let (net, log) = require_net(st, id)?;
                let active = locked(&self.active);
                view_state(net, log, me, active.get(id), now)
            }
            "set_policy" => {
                gate(ctx)?;
                let id = arg(&args, "network")?;
                let policy = policy_arg(&args)?;
                let mode = args
                    .get("mode")
                    .and_then(Value::as_str)
                    .and_then(|m| match m {
                        "overlay" => Some(Mode::Overlay),
                        "split" => Some(Mode::Split),
                        "full" => Some(Mode::Full),
                        _ => None,
                    });
                let exit = match args.get("exit") {
                    Some(Value::String(text)) if !text.is_empty() => Some(parse_peer(text)?),
                    _ => None,
                };
                let log = st
                    .logs
                    .get_mut(id)
                    .ok_or_else(|| missing("VPN network not found"))?;
                log.author(
                    &_key,
                    now,
                    Action::SetPolicy {
                        policy: policy.clone(),
                    },
                )
                .map_err(gerr)?;
                if let Some(net) = st.saved.networks.get_mut(id) {
                    if let Some(mode) = mode {
                        net.forwarding.mode = mode;
                    }
                    if exit.is_some() {
                        net.forwarding.exit = exit;
                    }
                    if net.forwarding.mode == Mode::Full {
                        for gateway in &policy.gateways {
                            if gateway.exit {
                                net.forwarding.exit = Some(gateway.member);
                                break;
                            }
                        }
                    }
                    net.pending_policy = log.state().policy_revision.to_string();
                }
                write_log(ctx, log)?;
                broadcast_head_vpn(ctx, st, id, None);
                st.persist(ctx)?;
                {
                    let (group, forwarding) = tunnel_state(st, id)?;
                    self.update_tunnel(ctx, id, &group, forwarding);
                }
                let (net, log) = require_net(st, id)?;
                let active = locked(&self.active);
                view_state(net, log, me, active.get(id), now)
            }
            "accept_policy" => {
                let id = arg(&args, "network")?;
                let log = st
                    .logs
                    .get_mut(id)
                    .ok_or_else(|| missing("VPN network not found"))?;
                let revision = log.state().policy_revision;
                log.author(&_key, now, Action::AcceptPolicy { revision })
                    .map_err(gerr)?;
                write_log(ctx, log)?;
                broadcast_head_vpn(ctx, st, id, None);
                st.persist(ctx)?;
                let (net, log) = require_net(st, id)?;
                let active = locked(&self.active);
                view_state(net, log, me, active.get(id), now)
            }
            "delete" => {
                gate(ctx)?;
                let id = arg(&args, "network")?;
                let log = st
                    .logs
                    .get_mut(id)
                    .ok_or_else(|| missing("VPN network not found"))?;
                log.author(&_key, now, Action::Delete).map_err(gerr)?;
                write_log(ctx, log)?;
                broadcast_head_vpn(ctx, st, id, None);
                let mut active = locked(&self.active);
                if let Some(mut stalled) = active.remove(id) {
                    stalled.device.take();
                }
                st.saved.networks.remove(id);
                save_state(ctx, st)?;
                json!({ "deleted": true, "network": id })
            }
            "connect" => {
                let id = arg(&args, "network")?.to_owned();
                let forwarding = args.get("mode").and_then(Value::as_str).map(|mode| {
                    let parsed = match mode {
                        "overlay" => Mode::Overlay,
                        "split" => Mode::Split,
                        "full" => Mode::Full,
                        _ => Mode::Overlay,
                    };
                    Forwarding {
                        mode: parsed,
                        exit: args
                            .get("exit")
                            .and_then(Value::as_str)
                            .and_then(|text| parse_peer(text).ok()),
                        serve: args.get("serve").and_then(Value::as_bool).unwrap_or(false),
                    }
                });
                let mut active = locked(&self.active);
                if active.contains_key(&id) {
                    let (net, log) = require_net(st, &id)?;
                    view_state(net, log, me, active.get(&id), now)
                } else {
                    connect_network(ctx, st, &mut active, &id, forwarding)?
                }
            }
            "disconnect" => {
                let id = arg(&args, "network")?;
                let mut active = locked(&self.active);
                if let Some(mut stalled) = active.remove(id) {
                    stalled.device.take();
                }
                if let Some(net) = st.saved.networks.get_mut(id) {
                    net.connect = false;
                    net.auto_connect = false;
                }
                st.persist(ctx)?;
                let (net, log) = require_net(st, id)?;
                view_state(net, log, me, None, now)
            }
            "sync" => {
                let id = arg(&args, "network")?;
                st.request_sync(ctx, id)?;
                json!({ "requested": true, "network": id })
            }
            "parse_packet" | "packet.decode" => {
                let bytes = payload_or_args(&args, payload)?;
                let packet = parse_packet(&bytes).map_err(gerr)?;
                json!({
                    "source": packet.source.to_string(),
                    "destination": packet.destination.to_string(),
                    "protocol": packet.protocol,
                })
            }
            "udp_packet" => {
                let source: Ipv6Addr = arg(&args, "source")?
                    .parse()
                    .map_err(|_| invalid("invalid IPv6 source"))?;
                let destination: Ipv6Addr = arg(&args, "destination")?
                    .parse()
                    .map_err(|_| invalid("invalid IPv6 destination"))?;
                let packet = udp_packet(source, destination, 1, 2, payload).map_err(gerr)?;
                return Ok(Reply::with_payload(json!({ "size": packet.len() }), packet));
            }
            other => return Err(unknown(other)),
        };
        Ok(value.into())
    }

    fn update_tunnel(
        &self,
        ctx: &Ctx,
        id: &str,
        group: &net_vpn::group::GroupState,
        forwarding: Forwarding,
    ) {
        let mut active = locked(&self.active);
        let remove = {
            let Some(entry) = active.get_mut(id) else {
                return;
            };
            match entry.tunnel.update(group) {
                Ok(_) => {
                    entry.forwarding = forwarding;
                    false
                }
                Err(_) => true,
            }
        };
        if remove && let Some(mut stalled) = active.remove(id) {
            stalled.device.take();
            ctx.log("warn", "VPN connection ended because access was revoked");
        }
    }

    fn pump_network(&self, ctx: &Ctx, id: &str, active: &mut Active, now: u64) {
        let Ok((_key, _)) = me_id(ctx) else {
            return;
        };
        let state = locked(&self.state);
        let Some(log) = state.logs.get(id) else {
            return;
        };
        let Some(net) = state.saved.networks.get(id) else {
            return;
        };
        let forwarding = forward_from_net(net, log);
        let reachable: Vec<Id> = active
            .tunnel
            .candidates()
            .into_iter()
            .filter(|peer| ctx.online(&peer_of(peer)))
            .collect();
        let due = active
            .tunnel
            .tick(now, &reachable, || random::<16>().ok().map(Id::from_bytes));
        if active.forwarding != forwarding {
            active.tunnel.set_forwarding(forwarding);
            active.forwarding = forwarding;
        }
        // Device packets are read in the outer loop; here we only send
        // protocol output.
        for (peer, hello) in due.hellos {
            let Ok(bytes) = serde_json::to_vec(&hello) else {
                continue;
            };
            let mut body = Vec::with_capacity(bytes.len() + 1);
            body.push(1);
            body.extend_from_slice(&bytes);
            let _ignored = ctx.datagram(&peer_of(&peer), NAME, &body);
        }
        for (peer, datagram) in due.datagrams {
            let mut body = Vec::with_capacity(datagram.len() + 1);
            body.push(2);
            body.extend_from_slice(&datagram);
            let _ignored = ctx.datagram(&peer_of(&peer), NAME, &body);
        }
        for peer in due.expired {
            ctx.log(
                "debug",
                &format!("VPN session with {peer} timed out in {id}"),
            );
        }
    }

    fn pump_device(&self, ctx: &Ctx, id: &str, active: &mut Active, now: u64) {
        let mut buffer = [0_u8; net_vpn::group::TUNNEL_MTU + 64];
        for _ in 0..32 {
            let Some(device) = active.device.as_mut() else {
                return;
            };
            let len = match device.read(&mut buffer) {
                Ok(0) => return,
                Ok(len) => len,
                Err(error) => {
                    active.device_error = error.clone();
                    active.device.take();
                    ctx.log("warn", &format!("VPN device ended: {error}"));
                    return;
                }
            };
            let packet = &buffer[..len];
            match active.tunnel.outbound(packet, now) {
                Ok((peer, frames)) => {
                    for frame in frames {
                        let mut body = Vec::with_capacity(frame.len() + 1);
                        body.push(2);
                        body.extend_from_slice(&frame);
                        let _ignored = ctx.datagram(&peer_of(&peer), NAME, &body);
                    }
                }
                Err(error) => {
                    ctx.log("debug", &format!("VPN packet dropped in {id}: {error}"));
                }
            }
        }
    }
}

fn _key_network_id(log: &GroupLog) -> String {
    log.network().to_string()
}

fn payload_or_args(args: &Value, payload: &[u8]) -> WfResult<Vec<u8>> {
    if !payload.is_empty() {
        return Ok(payload.to_vec());
    }
    if let Some(text) = args.get("packet_hex").and_then(Value::as_str) {
        return unhex(text);
    }
    Err(invalid("packet bytes are required"))
}

impl Feature for Vpn {
    fn name(&self) -> &'static str {
        NAME
    }

    fn call(&self, ctx: &Ctx, op: &str, args: Value, payload: &[u8]) -> WfResult<Reply> {
        self.respond(ctx, op, args, payload)
    }

    fn snapshot(&self, ctx: &Ctx) -> Value {
        let Ok((_key, me)) = me_id(ctx) else {
            return json!({ "networks": [], "available": false });
        };
        let state = locked(&self.state);
        let active = locked(&self.active);
        let now = ctx.now();
        let networks: Vec<Value> = state
            .logs
            .iter()
            .filter_map(|(id, log)| {
                let net = state.saved.networks.get(id)?;
                Some(view_state(net, log, me, active.get(id), now))
            })
            .collect();
        json!({
            "networks": networks,
            "connected": active.len(),
            "available": true,
        })
    }

    fn receive(&self, ctx: &Ctx, message: Inbound) -> WfResult<()> {
        let (_key, me) = me_id(ctx)?;
        let now = ctx.now();
        let from = parse_peer(&message.from)?;
        match message.op.as_str() {
            "offer" => {
                gate(ctx)?;
                let network: Id = arg(&message.body, "network")?
                    .parse()
                    .map_err(|_| invalid("invalid VPN network id"))?;
                let name = opt_arg(&message.body, "name").to_owned();
                let consent: net_vpn::group::Consent = serde_json::from_value(
                    message.body.get("consent").cloned().unwrap_or(Value::Null),
                )
                .map_err(|_| invalid("invalid VPN invitation"))?;
                if consent.inviter != from || consent.network != network {
                    return Err(invalid("VPN invitation does not match its sender"));
                }
                if consent.invitee != me {
                    return Err(denied("VPN invitation is for another identity"));
                }
                if consent.expires_ms <= now {
                    return Err(invalid("VPN invitation expired"));
                }
                let request = ctx.request(NewRequest {
                    feature: NAME,
                    kind: KIND_INVITE,
                    actor: &message.from,
                    target: &network.to_string(),
                    summary: &format!("Invitation to join VPN {name}"),
                    detail: json!({
                        "network": network.to_string(),
                        "invite": consent.invite.to_string(),
                        "name": name,
                        "grant": consent.grant,
                        "expires_ms": consent.expires_ms,
                        "consent": consent,
                    }),
                    ttl_ms: consent.expires_ms.saturating_sub(now),
                    key: &consent.invite.to_string(),
                    notice: false,
                })?;
                if request.state == RequestState::Pending {
                    ctx.changed();
                }
                Ok(())
            }
            "decline" => {
                let network = arg(&message.body, "network")?;
                let invite = arg(&message.body, "invite")?;
                let state = locked(&self.state);
                drop(state);
                let mut guard = locked(&self.state);
                if let Some(net) = guard.saved.networks.get_mut(network)
                    && let Some(entry) = net.invites.iter_mut().find(|i| i.id == invite)
                {
                    entry.state = String::from("declined");
                    guard.persist(ctx)?;
                }
                Ok(())
            }
            "consent" => {
                if message.payload.is_empty() {
                    return Err(invalid("signed VPN consent is missing"));
                }
                let signed = SignedConsent::from_bytes(&message.payload).map_err(gerr)?;
                let network = signed.consent.network;
                let id = network.to_string();
                if signed.consent.invitee != from {
                    return Err(denied("consent was signed by another identity"));
                }
                let mut guard = locked(&self.state);
                let log = guard
                    .logs
                    .get_mut(&id)
                    .ok_or_else(|| missing("VPN network not found"))?;
                if log.state().members.contains_key(&from) {
                    return Ok(());
                }
                log.admit(&_key, now, &signed).map_err(gerr)?;
                write_log(ctx, log)?;
                let bytes = log.to_bytes();
                if let Some(net) = guard.saved.networks.get_mut(&id) {
                    net.invites
                        .retain(|i| i.id != signed.consent.invite.to_string());
                }
                guard.persist(ctx)?;
                let _ignored = ctx.send_full(
                    &message.from,
                    NAME,
                    "state",
                    json!({ "network": id }),
                    &bytes,
                    &format!("vpn:{}:state", id),
                    DEFAULT_TTL_MS,
                );
                /* ctx.send_full returns io; ignore */
                broadcast_head_vpn(ctx, &guard, &id, Some(from));

                Ok(())
            }
            "state" => {
                let id = arg(&message.body, "network")?;
                let mut guard = locked(&self.state);
                let merged = match guard.logs.get(id) {
                    Some(log) => {
                        let mut log = log.clone();
                        let events = decode_batch(&message.payload, net_vpn::group::MAX_EVENTS)
                            .map_err(gerr)?;
                        for event in events {
                            log.insert(event).map_err(gerr)?;
                        }
                        log
                    }
                    None => GroupLog::from_bytes(&message.payload).map_err(gerr)?,
                };
                if merged.network().to_string() != id {
                    return Err(invalid("VPN state is for another network"));
                }
                let old_head = guard.logs.get(id).map(GroupLog::head);
                let changed = old_head != Some(merged.head());
                let name = merged.state().name.clone();
                let created = merged.state().created_ms;
                insert_log(
                    ctx,
                    &mut guard,
                    merged,
                    Some(Net {
                        id: id.to_owned(),
                        name,
                        created_ms: created,
                        ..Net::default()
                    }),
                )?;
                if changed {
                    self.handle_state_update(ctx, &mut guard, id, now)?;
                }
                Ok(())
            }
            "head" => {
                let id = arg(&message.body, "network")?;
                let theirs: Head = serde_json::from_value(
                    message.body.get("head").cloned().unwrap_or(Value::Null),
                )
                .map_err(|_| invalid("invalid VPN head"))?;
                let reply = message
                    .body
                    .get("reply")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let guard = locked(&self.state);
                let Some(log) = guard.logs.get(id) else {
                    return Ok(());
                };
                let batch = log.missing_for(from, &theirs);
                let our_head = log.announce();
                drop(guard);
                if batch.count > 0 {
                    ctx.send_full(
                        &message.from,
                        NAME,
                        "events",
                        json!({ "network": id }),
                        &batch.bytes,
                        &format!("vpn:{}:events", id),
                        DEFAULT_TTL_MS,
                    )?;
                }
                if !reply {
                    ctx.send(
                        &message.from,
                        NAME,
                        "head",
                        json!({ "network": id, "head": our_head, "reply": true }),
                    )?;
                }
                Ok(())
            }
            "events" => {
                let id = arg(&message.body, "network")?;
                let batch = decode_batch(&message.payload, net_vpn::group::MAX_BATCH_EVENTS)
                    .map_err(gerr)?;
                if batch.is_empty() {
                    return Ok(());
                }
                let mut guard = locked(&self.state);
                let log = guard
                    .logs
                    .get_mut(id)
                    .ok_or_else(|| missing("VPN network not found"))?;
                let mut extended = false;
                let mut displaced_all = Vec::new();
                for event in batch {
                    match log.insert(event).map_err(gerr)? {
                        net_vpn::group::Inserted::Extended => extended = true,
                        net_vpn::group::Inserted::Replaced(displaced) => {
                            extended = true;
                            displaced_all.extend(displaced);
                        }
                        _ => {}
                    }
                }
                if !displaced_all.is_empty() {
                    let fresh = log.repropose(&_key, now, &displaced_all).map_err(gerr)?;
                    if !fresh.is_empty() {
                        extended = true;
                        let _ignored = ctx.send_full(
                            &message.from,
                            NAME,
                            "events",
                            json!({ "network": id }),
                            &encode_batch(&fresh),
                            &format!("vpn:{}:events", id),
                            DEFAULT_TTL_MS,
                        );
                    }
                }
                write_log(ctx, log)?;
                if extended {
                    broadcast_head_vpn(ctx, &guard, id, None);
                    self.handle_state_update(ctx, &mut guard, id, now)?;
                }
                Ok(())
            }
            "policy_accept" | "transfer_result" => Ok(()),
            other => Err(unknown(other)),
        }
    }

    fn decide(&self, ctx: &Ctx, request: &Request, accept: bool) -> WfResult<()> {
        let (_key, me) = me_id(ctx)?;
        match request.kind.as_str() {
            KIND_INVITE => {
                let consent: net_vpn::group::Consent = serde_json::from_value(
                    request
                        .detail
                        .get("consent")
                        .cloned()
                        .unwrap_or(Value::Null),
                )
                .map_err(|_| invalid("invalid VPN invitation"))?;
                if consent.invitee != me {
                    return Err(denied("VPN invitation is for another identity"));
                }
                if accept {
                    gate(ctx)?;
                }
                if !accept {
                    ctx.notify(
                        &request.actor,
                        NAME,
                        "decline",
                        json!({
                            "network": consent.network.to_string(),
                            "invite": consent.invite.to_string(),
                        }),
                    );
                    return Ok(());
                }
                let signed = SignedConsent::sign(&_key, consent.clone()).map_err(gerr)?;
                let bytes = signed.to_bytes().map_err(gerr)?;
                let expires = consent.expires_ms.saturating_sub(ctx.now()).max(60_000);
                ctx.send_full(
                    &request.actor,
                    NAME,
                    "consent",
                    json!({ "network": consent.network.to_string() }),
                    &bytes,
                    &format!("vpn:{}:consent", consent.invite),
                    expires,
                )?;
                Ok(())
            }
            KIND_TRANSFER => {
                let id = &request.target;
                let mut guard = locked(&self.state);
                let log = guard
                    .logs
                    .get_mut(id)
                    .ok_or_else(|| missing("VPN network not found"))?;
                let proposal = log
                    .state()
                    .transfer
                    .filter(|t| t.successor == me)
                    .map(|t| t.proposal)
                    .ok_or_else(|| missing("no ownership transfer is pending"))?;
                let action = if accept {
                    Action::AcceptTransfer { proposal }
                } else {
                    Action::CloseTransfer { proposal }
                };
                log.author(&_key, ctx.now(), action).map_err(gerr)?;
                write_log(ctx, log)?;
                broadcast_head_vpn(ctx, &guard, id, None);
                guard.persist(ctx)
            }
            KIND_POLICY => {
                if !accept {
                    return Ok(());
                }
                let id = &request.target;
                let mut guard = locked(&self.state);
                let log = guard
                    .logs
                    .get_mut(id)
                    .ok_or_else(|| missing("VPN network not found"))?;
                let revision = log.state().policy_revision;
                log.author(&_key, ctx.now(), Action::AcceptPolicy { revision })
                    .map_err(gerr)?;
                write_log(ctx, log)?;
                broadcast_head_vpn(ctx, &guard, id, None);
                guard.persist(ctx)
            }
            _ => Err(invalid("this request cannot be decided")),
        }
    }

    fn linked(&self, ctx: &Ctx, peer: &str) {
        let Ok(peer_id) = parse_peer(peer) else {
            return;
        };
        let guard = locked(&self.state);
        for (id, log) in &guard.logs {
            if log.state().members.contains_key(&peer_id) {
                let head = log.announce();
                let _ignored = ctx.send(
                    peer,
                    NAME,
                    "head",
                    json!({
                        "network": id,
                        "head": head,
                        "reply": false,
                    }),
                );
            }
        }
    }

    fn unlinked(&self, ctx: &Ctx, peer: &str) {
        let Ok(peer_id) = parse_peer(peer) else {
            return;
        };
        let mut active = locked(&self.active);
        for item in active.values_mut() {
            item.tunnel.close(peer_id);
        }
        ctx.changed();
    }

    fn blocked(&self, ctx: &Ctx, peer: &str) {
        let Ok(peer_id) = parse_peer(peer) else {
            return;
        };
        let mut active = locked(&self.active);
        for item in active.values_mut() {
            item.tunnel.close(peer_id);
        }
        ctx.changed();
    }

    fn suspend(&self, ctx: &Ctx) {
        let mut active = locked(&self.active);
        for (id, mut item) in std::mem::take(&mut *active) {
            item.device.take();
            ctx.log("info", &format!("VPN session ended for {id}"));
        }
        ctx.changed();
    }

    fn datagram(&self, ctx: &Ctx, from: &str, bytes: &[u8]) {
        let Ok(peer) = parse_peer(from) else {
            return;
        };
        if bytes.is_empty() {
            return;
        }
        let now = ctx.now();
        let mut active = locked(&self.active);
        match bytes[0] {
            1 => {
                let Ok(hello) = serde_json::from_slice::<Hello>(&bytes[1..]) else {
                    return;
                };
                let id = hello.network.to_string();
                let Some(item) = active.get_mut(&id) else {
                    return;
                };
                let fresh = || random::<16>().ok().map(Id::from_bytes);
                match item
                    .tunnel
                    .on_hello(peer, &hello, fresh().unwrap_or_default(), now)
                {
                    Ok(Some(reply)) => {
                        if let Ok(body) = serde_json::to_vec(&reply) {
                            let mut out = Vec::with_capacity(body.len() + 1);
                            out.push(1);
                            out.extend_from_slice(&body);
                            let _ignored = ctx.datagram(from, NAME, &out);
                        }
                    }
                    Ok(None) => {}
                    Err(GroupError::StaleEpoch) => {
                        item.tunnel.close(peer);
                    }
                    Err(_) => {}
                }
            }
            2 => {
                let frame_bytes = &bytes[1..];
                let Ok(frame) = net_vpn::group::Frame::parse(frame_bytes) else {
                    return;
                };
                let mut found = None;
                for (id, item) in active.iter_mut() {
                    if item.tunnel.owns(peer, &frame) {
                        if let Ok(Some(packet)) = item.tunnel.inbound(peer, frame_bytes, now) {
                            found = Some((id.clone(), packet));
                        }
                        break;
                    }
                }
                if let Some((_id, packet)) = found {
                    for item in active.values_mut() {
                        if item.tunnel.owns(peer, &frame)
                            && let Some(device) = item.device.as_mut()
                        {
                            drop(device.write(&packet));
                            break;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn tick(&self, ctx: &Ctx) {
        let now = ctx.now();
        if ctx.paused() || !ctx.gate("vpn").open {
            let mut active = locked(&self.active);
            for (_, mut item) in active.split_off(&String::new()) {
                item.device.take();
            }
            return;
        }
        {
            let mut active = locked(&self.active);
            for (id, item) in active.iter_mut() {
                self.pump_device(ctx, id, item, now);
                self.pump_network(ctx, id, item, now);
            }
        }
        self.auto_connect(ctx, now);
    }

    fn pump(&self, ctx: &Ctx) -> bool {
        if !locked(&self.active).is_empty() {
            let now = ctx.now();
            let mut active = locked(&self.active);
            for (id, item) in active.iter_mut() {
                self.pump_device(ctx, id, item, now);
                self.pump_network(ctx, id, item, now);
            }
            return true;
        }
        false
    }

    fn expects_bulk(&self, _ctx: &Ctx, peer: &str, total: u64) -> bool {
        let Ok(peer_id) = parse_peer(peer) else {
            return false;
        };
        let guard = locked(&self.state);
        guard.logs.values().any(|log| {
            log.state().members.contains_key(&peer_id)
                && log.to_bytes().len() as u64 + 2_097_152 >= total
        })
    }
}

/// broadcasts our head to members after a local change
fn broadcast_head_vpn(ctx: &Ctx, state: &State, id: &str, except: Option<Id>) {
    let Some(log) = state.logs.get(id) else {
        return;
    };
    let Ok(me) = id_of_key(
        &ctx.identity()
            .map(|key| key.public_key().as_bytes().to_vec())
            .unwrap_or_default(),
    ) else {
        return;
    };
    let head = log.announce();
    for peer in log.state().members.keys() {
        if *peer == me || Some(*peer) == except {
            continue;
        }
        let _ignored = ctx.send(
            &peer_of(peer),
            NAME,
            "head",
            json!({ "network": id, "head": head, "reply": false }),
        );
    }
}

impl Vpn {
    fn auto_connect(&self, ctx: &Ctx, now: u64) {
        let Ok((_key, me)) = me_id(ctx) else {
            return;
        };
        let enabled = ctx
            .config()
            .map(|config| config.vpn.enabled)
            .unwrap_or(false);
        if !enabled {
            return;
        }
        let mut state = locked(&self.state);
        let due: Vec<String> = state
            .saved
            .networks
            .iter()
            .filter_map(|(id, net)| {
                if !net.auto_connect {
                    return None;
                }
                let log = state.logs.get(id)?;
                let group = log.state();
                if !group.service_running || group.deleted || group.may_connect(me).is_err() {
                    return None;
                }
                let member = group.members.get(&me)?;
                if !member.granted || !member.accepted_policy {
                    return None;
                }
                if locked(&self.active).contains_key(id) {
                    return None;
                }
                Some(id.clone())
            })
            .collect();
        for id in due {
            let recent = locked(&self.auto_attempts)
                .get(&id)
                .is_some_and(|at| now.saturating_sub(*at) < 5_000);
            if recent {
                continue;
            }
            let mut active = locked(&self.active);
            match connect_network(ctx, &mut state, &mut active, &id, None) {
                Ok(_) => {
                    locked(&self.auto_attempts).remove(&id);
                    ctx.changed();
                }
                Err(error) => {
                    locked(&self.auto_attempts).insert(id.clone(), now);
                    ctx.log(
                        "warn",
                        &format!("VPN auto-connect for {id} failed: {error}"),
                    );
                }
            }
        }
    }

    fn handle_state_update(
        &self,
        ctx: &Ctx,
        state: &mut State,
        id: &str,
        _now: u64,
    ) -> WfResult<()> {
        let me = me_id(ctx)?.1;
        let Some(log) = state.logs.get(id) else {
            return Ok(());
        };
        let group = log.state();
        // Close or advance the tunnel runtime when membership changes.
        let active_changed = {
            let mut active = locked(&self.active);
            active
                .get_mut(id)
                .is_some_and(|item| item.tunnel.update(group).is_err())
        };
        if active_changed {
            if let Some(mut item) = locked(&self.active).remove(id) {
                item.device.take();
            }
            if let Some(net) = state.saved.networks.get_mut(id) {
                net.connect = false;
            }
        }
        // Pending ownership transfer for this node.
        if let Some(transfer) = group.transfer
            && transfer.successor == me
        {
            let key = format!("vpn-transfer:{}:{}", id, transfer.proposal);
            let existing = ctx.requests().into_iter().any(|r| {
                r.feature == NAME
                    && r.kind == KIND_TRANSFER
                    && r.target == id
                    && r.state == RequestState::Pending
            });
            if !existing {
                let _ignored = ctx.request(NewRequest {
                    feature: NAME,
                    kind: KIND_TRANSFER,
                    actor: &group.owner.to_string(),
                    target: id,
                    summary: &format!("Transfer ownership of VPN {} to this node", group.name),
                    detail: json!({
                        "network": id,
                        "name": group.name,
                        "successor": me.to_string(),
                        "proposal": transfer.proposal.to_string(),
                    }),
                    ttl_ms: DEFAULT_TTL_MS,
                    key: &key,
                    notice: false,
                });
            }
        }
        // Policy change that redirects traffic needs this connector's consent.
        if group
            .members
            .get(&me)
            .is_some_and(|m| !m.accepted_policy && m.granted)
            && !group.deleted
        {
            let existing = ctx.requests().into_iter().any(|r| {
                r.feature == NAME
                    && r.kind == KIND_POLICY
                    && r.target == id
                    && r.state == RequestState::Pending
            });
            if !existing {
                let _ignored = ctx.request(NewRequest {
                    feature: NAME,
                    kind: KIND_POLICY,
                    actor: &group.owner.to_string(),
                    target: id,
                    summary: &format!("Accept new traffic policy for VPN {}", group.name),
                    detail: json!({
                        "network": id,
                        "name": group.name,
                        "revision": group.policy_revision.to_string(),
                    }),
                    ttl_ms: DEFAULT_TTL_MS,
                    key: &format!("vpn-policy:{}:{}", id, group.policy_revision),
                    notice: false,
                });
            }
        }
        if let Some(net) = state.saved.networks.get_mut(id)
            && net.connect
            && !locked(&self.active).contains_key(id)
        {
            let should = group.may_connect(me).is_ok();
            if !should {
                net.connect = false;
            } else if group.epoch > 0 {
                // Reconnect through the API/widgets; automatic reconnect opens a
                // fresh device only when the user requested it.
            }
        }
        ctx.changed();
        Ok(())
    }
}
