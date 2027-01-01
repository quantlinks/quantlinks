// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Media sessions: consent, codecs, push-to-talk, the local media process
//! channel, and live frame transport.

use std::collections::{BTreeMap, VecDeque};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use net_media::{MediaChannel, MediaClass, MediaDirection, PttAction, PttConfig, PttController};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::core_state::{NewRequest, Request, RequestState};
use super::util::*;
use super::{Ctx, Feature, Inbound, Reply, unknown};
use crate::error::DaemonError;
use crate::workloads::WORKLOAD_MEDIA_ENGINE;

const NAME: &str = "media";
const STORE: &str = "media";
const KIND_REQUEST: &str = "media_request";
const DEFAULT_SESSION_MS: u64 = 5 * 60 * 1000;
const MAX_SESSION_MS: u64 = 4 * 3600 * 1000;
const MAX_SESSIONS: usize = 64;
const MAX_MODES: usize = 8;
const MAX_PREVIEW_BYTES: usize = 512 * 1024;
const PREVIEW_INTERVAL_MS: u64 = 400;
const PTT_LEASE_MS: u64 = 2_000;
const HEARTBEAT_MS: u64 = 1_000;
const HEARTBEAT_TIMEOUT_MS: u64 = 10_000;
const MAX_OUTBOUND_FRAMES: usize = 256;
const MAX_NOTE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Session {
    id: String,
    peer: String,
    from: String,
    to: String,
    direction: String,
    modes: Vec<String>,
    mode: String,
    state: String,
    created_ms: u64,
    started_ms: u64,
    ended_ms: u64,
    expires_ms: u64,
    reason: String,
    codec: String,
    bitrate_bps: u32,
    fps: u8,
    key: String,
    ptt_state: String,
    ptt_lease_ms: u64,
    ptt_remote: bool,
    frames_sent: u64,
    frames_received: u64,
    bytes_sent: u64,
    bytes_received: u64,
    preview_ms: u64,
    preview: String,
    process_state: String,
    process_error: String,
    heartbeat_ms: u64,
    note_transfer: String,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            id: String::new(),
            peer: String::new(),
            from: String::new(),
            to: String::new(),
            direction: String::from("send"),
            modes: Vec::new(),
            mode: String::new(),
            state: String::from("pending"),
            created_ms: 0,
            started_ms: 0,
            ended_ms: 0,
            expires_ms: 0,
            reason: String::new(),
            codec: String::new(),
            bitrate_bps: 0,
            fps: 0,
            key: String::new(),
            ptt_state: String::from("idle"),
            ptt_lease_ms: 0,
            ptt_remote: false,
            frames_sent: 0,
            frames_received: 0,
            bytes_sent: 0,
            bytes_received: 0,
            preview_ms: 0,
            preview: String::new(),
            process_state: String::new(),
            process_error: String::new(),
            heartbeat_ms: 0,
            note_transfer: String::new(),
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    sessions: BTreeMap<String, Session>,
    order: Vec<String>,
}

struct Bridge {
    endpoint: String,
    token: String,
    stop: Arc<AtomicBool>,
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(connection) = net_local_ipc::LocalConnection::connect(
            &net_local_ipc::LocalEndpoint::new(self.endpoint.clone()),
        ) {
            drop(connection);
        }
    }
}

struct Runtime {
    bridge: Option<Bridge>,
    child: Option<Child>,
    process_alive: bool,
    process_expected: bool,
    process_error: String,
    last_heartbeat_ms: u64,
    channels: BTreeMap<String, MediaChannel>,
    ptt: BTreeMap<String, PttController>,
    outbound_frames: VecDeque<(String, u32, Vec<u8>)>,
    recordings: BTreeMap<String, Vec<u8>>,
}

impl Default for Runtime {
    fn default() -> Self {
        Self {
            bridge: None,
            child: None,
            process_alive: false,
            process_expected: false,
            process_error: String::new(),
            last_heartbeat_ms: 0,
            channels: BTreeMap::new(),
            ptt: BTreeMap::new(),
            outbound_frames: VecDeque::new(),
            recordings: BTreeMap::new(),
        }
    }
}

pub(crate) fn open(ctx: &Ctx) -> WfResult<Vec<Arc<dyn Feature>>> {
    let saved: Saved = ctx.load(NAME).unwrap_or_default();
    let bridge = start_bridge(ctx);
    Ok(vec![Arc::new(Media {
        state: Mutex::new(saved),
        runtime: Mutex::new(Runtime {
            bridge,
            ..Runtime::default()
        }),
    })])
}

fn start_bridge(ctx: &Ctx) -> Option<Bridge> {
    let dir = ctx.daemon.state_dir.clone()?;
    let role = ctx.daemon.lock().ok()?.role.key().to_owned();
    let endpoint = net_local_ipc::LocalEndpoint::for_state_dir(&dir, &format!("{role}-media"));
    let name = endpoint.name().to_owned();
    let listener = net_local_ipc::LocalListener::bind(endpoint).ok()?;
    let token = hex(&random::<24>().ok()?);
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    let weak = ctx.this.clone();
    let bridge_token = token.clone();
    std::thread::Builder::new()
        .name("ql-media-bridge".into())
        .spawn(move || {
            let validator = net_local_ipc::PeerValidator::current_user().ok();
            while !stopped.load(Ordering::Relaxed) {
                let Ok(connection) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(25));
                    continue;
                };
                if stopped.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(peers) = connection.peer_credentials() else {
                    continue;
                };
                if validator
                    .as_ref()
                    .is_none_or(|check| check.validate(&peers).is_err())
                {
                    continue;
                }
                serve_bridge_connection(connection, &bridge_token, &weak, &stopped);
            }
        })
        .ok()?;
    Some(Bridge {
        endpoint: name,
        token,
        stop,
    })
}

fn serve_bridge_connection(
    mut connection: net_local_ipc::LocalConnection,
    token: &str,
    weak: &Weak<Ctx>,
    stopped: &AtomicBool,
) {
    drop(connection.set_io_timeouts(Duration::from_secs(30)));
    let Ok(hello) = connection.read_json_line::<Value>() else {
        return;
    };
    if hello.get("op").and_then(Value::as_str) != Some("hello")
        || hello.get("token").and_then(Value::as_str) != Some(token)
    {
        drop(connection.write_json_line(&json!({
            "ok": false,
            "error": "media process authentication failed"
        })));
        return;
    }
    drop(connection.write_json_line(&json!({ "ok": true })));
    let result = loop {
        if stopped.load(Ordering::Relaxed) {
            break Ok(());
        }
        let message = match connection.read_json_line::<Value>() {
            Ok(message) => message,
            Err(error) => break Err(error),
        };
        let Some(ctx) = weak.upgrade() else {
            break Ok(());
        };
        let reply = dispatch_bridge(&ctx, &message);
        if connection.write_json_line(&reply).is_err() {
            break Ok(());
        }
    };
    if let Some(ctx) = weak.upgrade() {
        drop(dispatch_bridge(&ctx, &json!({ "op": "disconnected" })));
    }
    let _ignored = result;
}

fn dispatch_bridge(ctx: &Ctx, message: &Value) -> Value {
    let Some(feature) = ctx.feature(NAME) else {
        return json!({ "ok": false, "error": "media feature is unavailable" });
    };
    let op = message.get("op").and_then(Value::as_str).unwrap_or("");
    let (name, args) = match op {
        "poll" => ("internal_poll", json!({})),
        "frame" => (
            "internal_frame",
            json!({
                "session": opt_arg(message, "session"),
                "timestamp_ms": message.get("timestamp_ms").and_then(Value::as_u64).unwrap_or(0),
                "payload_hex": opt_arg(message, "payload_hex"),
            }),
        ),
        "preview" => (
            "internal_preview",
            json!({
                "session": opt_arg(message, "session"),
                "image": opt_arg(message, "image"),
            }),
        ),
        "status" => (
            "internal_status",
            json!({
                "session": opt_arg(message, "session"),
                "state": opt_arg(message, "state"),
                "error": opt_arg(message, "error"),
            }),
        ),
        "heartbeat" => ("internal_heartbeat", json!({})),
        "disconnected" => ("internal_disconnected", json!({})),
        _ => ("internal_unknown", json!({})),
    };
    match feature.call(ctx, name, args, &[]) {
        Ok(reply) => json!({ "ok": true, "result": reply.value }),
        Err(error) => json!({ "ok": false, "error": error.to_string() }),
    }
}

fn gated(ctx: &Ctx) -> WfResult<()> {
    if ctx.daemon.workload_is_stopped(WORKLOAD_MEDIA_ENGINE) {
        return Err(DaemonError::Supervisor(String::from(
            "the media-engine workload is stopped",
        )));
    }
    ctx.require_gate("media")
}

fn modes(args: &Value) -> WfResult<Vec<String>> {
    let mut modes: Vec<String> = Vec::new();
    if let Some(mode) = args.get("mode").and_then(Value::as_str) {
        modes.push(mode.to_owned());
    }
    for mode in args
        .get("modes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let mode = mode
            .as_str()
            .ok_or_else(|| invalid("media modes must be strings"))?;
        modes.push(mode.to_owned());
    }
    if modes.is_empty() {
        return Err(invalid("at least one media mode is required"));
    }
    if modes.len() > MAX_MODES {
        return Err(invalid("too many media modes"));
    }
    let mut out = Vec::new();
    for raw in modes {
        let mode = match raw.as_str() {
            "voice-note" | "voice_note" | "audio" => "voice-note",
            "video-note" | "video_note" => "video-note",
            "ptt" | "push-to-talk" => "ptt",
            "live-video" | "live_video" | "video" => "live-video",
            _ => return Err(invalid("unknown media mode")),
        };
        if !out.iter().any(|value| value == mode) {
            out.push(mode.to_owned());
        }
    }
    Ok(out)
}

fn check_mode_enabled(config: &net_config::ConfigDocument, modes: &[String]) -> WfResult<()> {
    if modes.iter().any(|mode| mode == "ptt") && !config.media.ptt_enabled {
        return Err(invalid(
            "media.ptt_enabled is off; enable push-to-talk in settings first",
        ));
    }
    if modes
        .iter()
        .any(|mode| mode == "video-note" || mode == "live-video")
        && !config.media.video_enabled
    {
        return Err(invalid(
            "media.video_enabled is off; enable video in settings first",
        ));
    }
    Ok(())
}

fn session_class(session: &Session) -> MediaClass {
    match session.mode.as_str() {
        "ptt" => MediaClass::PushToTalk,
        "live-video" => MediaClass::OneWayLiveVideo,
        _ => MediaClass::AsyncNote,
    }
}

fn session_view(session: &Session, alive: bool) -> Value {
    let direction = if session.direction == "send" {
        "outgoing"
    } else {
        "incoming"
    };
    json!({
        "id": session.id,
        "session_id": session.id,
        "peer": session.peer,
        "from": session.from,
        "to": session.to,
        "direction": if session.from == session.peer { "incoming" } else { "outgoing" },
        "media_direction": direction,
        "kind": session.mode,
        "mode": session.mode,
        "modes": session.modes,
        "state": session.state,
        "created_ms": session.created_ms,
        "started_ms": session.started_ms,
        "ended_ms": session.ended_ms,
        "expires_ms": session.expires_ms,
        "reason": session.reason,
        "codec": session.codec,
        "bitrate_bps": session.bitrate_bps,
        "fps": session.fps,
        "ptt_state": session.ptt_state,
        "ptt_remote": session.ptt_remote,
        "frames_sent": session.frames_sent,
        "frames_received": session.frames_received,
        "bytes_sent": session.bytes_sent,
        "bytes_received": session.bytes_received,
        "preview": if session.preview.is_empty() { Value::Null } else { json!(session.preview) },
        "preview_ms": session.preview_ms,
        "process_state": session.process_state,
        "process_error": session.process_error,
        "media_process_available": alive,
        "note_transfer": if session.note_transfer.is_empty() { Value::Null } else { json!(session.note_transfer) },
    })
}

fn session_id_bytes(text: &str) -> WfResult<[u8; 16]> {
    let raw = unhex(text)?;
    raw.try_into()
        .map_err(|_| invalid("media session id must be 32 hex characters"))
}

fn aad(session: &Session) -> Vec<u8> {
    format!("quantlinks.media.session.v1:{}", session.id).into_bytes()
}

struct Media {
    state: Mutex<Saved>,
    runtime: Mutex<Runtime>,
}

impl Media {
    fn persist(&self, ctx: &Ctx, saved: &Saved) -> WfResult<()> {
        ctx.save(STORE, saved)
    }

    fn store_session(&self, ctx: &Ctx, saved: &mut Saved, session: Session) -> WfResult<()> {
        let id = session.id.clone();
        saved.sessions.insert(id.clone(), session);
        saved.order.retain(|entry| entry != &id);
        saved.order.push(id);
        while saved.sessions.len() > MAX_SESSIONS {
            let Some(oldest) = saved.order.first().cloned() else {
                break;
            };
            saved.order.remove(0);
            saved.sessions.remove(&oldest);
        }
        self.persist(ctx, saved)
    }

    fn end(
        &self,
        ctx: &Ctx,
        saved: &mut Saved,
        id: &str,
        reason: &str,
        notify_peer: bool,
    ) -> WfResult<()> {
        let Some(session) = saved.sessions.get_mut(id) else {
            return Err(missing("media session not found"));
        };
        if !matches!(session.state.as_str(), "pending" | "active") {
            return Ok(());
        }
        session.state = String::from("ended");
        session.ended_ms = ctx.now();
        session.reason = reason.to_owned();
        session.ptt_state = String::from("idle");
        session.preview.clear();
        let peer = session.peer.clone();
        let outgoing = session.direction == "send";
        self.persist(ctx, saved)?;
        {
            let mut runtime = locked(&self.runtime);
            runtime.channels.remove(id);
            runtime.ptt.remove(id);
            runtime.recordings.remove(id);
            runtime.outbound_frames.retain(|(sid, ..)| sid != id);
        }
        if notify_peer && !peer.is_empty() {
            ctx.notify(
                &peer,
                NAME,
                "stop",
                json!({ "session": id, "reason": reason }),
            );
        }
        if !outgoing {
            ctx.settle_where(RequestState::Cancelled, |r| {
                r.feature == NAME && r.target == id && r.state == RequestState::Pending
            });
        }
        ctx.changed();
        Ok(())
    }

    fn ensure_channel(ctx: &Ctx, runtime: &mut Runtime, session: &Session) -> WfResult<()> {
        if runtime.channels.contains_key(&session.id) {
            return Ok(());
        }
        let key = unhex(&session.key)?;
        if key.len() < 32 {
            return Err(invalid("media session key is invalid"));
        }
        let send = if session.direction == "send" {
            MediaDirection::Uplink
        } else {
            MediaDirection::Downlink
        };
        let channel = MediaChannel::with_direction(&key, session_class(session), send, 120, 20)
            .map_err(|_| storage("cannot derive media session keys"))?;
        runtime.channels.insert(session.id.clone(), channel);
        if session.mode == "ptt" {
            let mut controller = PttController::new(PttConfig::default());
            let _action = controller.update_contact(ctx.online(&session.peer), false);
            runtime.ptt.insert(session.id.clone(), controller);
        }
        Ok(())
    }

    fn ensure_process(&self, ctx: &Ctx) -> WfResult<()> {
        let mut runtime = locked(&self.runtime);
        if let Some(child) = runtime.child.as_mut() {
            match child.try_wait() {
                Ok(None) => {
                    return Ok(());
                }
                _ => {
                    runtime.child = None;
                    runtime.process_alive = false;
                }
            }
        }
        let Some(bridge) = runtime.bridge.as_ref() else {
            runtime.process_error = String::from("the local media channel is unavailable");
            return Err(unavailable(runtime.process_error.clone()));
        };
        let binary = std::env::var_os("QUANTLINKS_MEDIA_BIN").map_or_else(
            || {
                let name = if cfg!(windows) {
                    "quantlinks-media.exe"
                } else {
                    "quantlinks-media"
                };
                std::env::current_exe()
                    .ok()
                    .and_then(|exe| exe.parent().map(|dir| dir.join(name)))
                    .unwrap_or_else(|| std::path::PathBuf::from(name))
            },
            std::path::PathBuf::from,
        );
        if !binary.exists() {
            runtime.process_error =
                format!("the media process is not available at {}", binary.display());
            return Err(unavailable(runtime.process_error.clone()));
        }
        let mut command = Command::new(&binary);
        command
            .env("QUANTLINKS_MEDIA_ENDPOINT", &bridge.endpoint)
            .env("QUANTLINKS_MEDIA_TOKEN", &bridge.token)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if ctx.development() && std::env::var_os("QUANTLINKS_MEDIA_VIRTUAL").is_none() {
            command.env("QUANTLINKS_MEDIA_VIRTUAL", "1");
        }
        match command.spawn() {
            Ok(child) => {
                runtime.child = Some(child);
                runtime.process_expected = true;
                runtime.process_error.clear();
                Ok(())
            }
            Err(error) => {
                runtime.process_error = format!("cannot start the media process: {error}");
                Err(unavailable(runtime.process_error.clone()))
            }
        }
    }

    fn check_process(&self, _ctx: &Ctx) {
        let mut runtime = locked(&self.runtime);
        if let Some(child) = runtime.child.as_mut() {
            if let Ok(Some(_status)) = child.try_wait() {
                runtime.child = None;
                runtime.process_alive = false;
                runtime.process_error = String::from("the media process exited");
            }
        }
    }

    fn replace_session(&self, saved: &mut Saved, session: Session) -> WfResult<()> {
        let id = session.id.clone();
        saved.sessions.insert(id.clone(), session);
        if !saved.order.iter().any(|entry| entry == &id) {
            saved.order.push(id);
        }
        Ok(())
    }
}

fn session_flag(config: &net_config::ConfigDocument) -> Value {
    json!({
        "ptt_enabled": config.media.ptt_enabled,
        "video_enabled": config.media.video_enabled,
        "max_video_fps": config.media.max_video_fps,
        "max_video_bitrate_bps": config.media.max_video_bitrate_bps,
    })
}

impl Feature for Media {
    fn name(&self) -> &'static str {
        NAME
    }

    fn call(&self, ctx: &Ctx, op: &str, args: Value, payload: &[u8]) -> WfResult<Reply> {
        let now = ctx.now();
        let mut saved = locked(&self.state);
        let config = ctx.config()?;
        let value = match op {
            "internal_poll" => {
                self.check_process(ctx);
                let mut runtime = locked(&self.runtime);
                runtime.process_alive = true;
                runtime.last_heartbeat_ms = now;
                let mut actions = Vec::new();
                for session in saved.sessions.values_mut() {
                    if session.state != "active" {
                        continue;
                    }
                    Media::ensure_channel(ctx, &mut runtime, session)?;
                    if session.mode == "ptt" {
                        if session.ptt_state == "press" && session.ptt_lease_ms < now {
                            session.ptt_state = String::from("idle");
                            session.ptt_lease_ms = 0;
                            ctx.notify(
                                &session.peer,
                                NAME,
                                "ptt",
                                json!({ "session": session.id, "state": "release" }),
                            );
                        }
                    }
                    let send_side = session.direction == "send";
                    let ptt_local = session.ptt_state == "press";
                    let ptt_control = if session.mode == "ptt" {
                        if ptt_local {
                            "press"
                        } else if session.ptt_remote {
                            "remote"
                        } else {
                            "idle"
                        }
                    } else {
                        "idle"
                    };
                    let capture_audio = match session.mode.as_str() {
                        "ptt" => ptt_local && !session.ptt_remote,
                        _ => send_side,
                    };
                    let capture_video =
                        send_side && matches!(session.mode.as_str(), "video-note" | "live-video");
                    let play_audio = if session.mode == "ptt" {
                        true
                    } else {
                        !send_side
                    };
                    let play_video =
                        !send_side && matches!(session.mode.as_str(), "video-note" | "live-video");
                    actions.push(json!({
                        "session": session.id,
                        "mode": session.mode,
                        "codec": session.codec,
                        "bitrate_bps": session.bitrate_bps,
                        "fps": session.fps,
                        "capture_audio": capture_audio,
                        "capture_video": capture_video,
                        "play_audio": play_audio,
                        "play_video": play_video,
                        "ptt": ptt_control,
                    }));
                }
                let frames: Vec<Value> = runtime
                    .outbound_frames
                    .drain(..)
                    .map(|(session, timestamp_ms, payload)| {
                        json!({
                            "session": session,
                            "timestamp_ms": timestamp_ms,
                            "payload_hex": hex(&payload),
                        })
                    })
                    .collect();
                json!({
                    "ok": true,
                    "actions": actions,
                    "frames": frames,
                    "heartbeat_ms": HEARTBEAT_MS,
                })
            }
            "internal_frame" => {
                let id = arg(&args, "session")?;
                let session = saved
                    .sessions
                    .get(id)
                    .cloned()
                    .ok_or_else(|| missing("media session not found"))?;
                if session.state != "active" {
                    return Err(invalid("media session is not active"));
                }
                let payload_bytes = unhex(opt_arg(&args, "payload_hex"))?;
                let timestamp = args
                    .get("timestamp_ms")
                    .and_then(Value::as_u64)
                    .unwrap_or(now) as u32;
                let mut runtime = locked(&self.runtime);
                if session.process_state == "recording" {
                    let recording = runtime.recordings.entry(id.to_owned()).or_default();
                    if recording.len().saturating_add(payload_bytes.len()) > MAX_NOTE_BYTES {
                        return Err(invalid("media note exceeds the recording limit"));
                    }
                    recording.extend_from_slice(&payload_bytes);
                    ctx.changed();
                    return Ok(json!({ "ok": true, "recorded": recording.len() }).into());
                }
                Media::ensure_channel(ctx, &mut runtime, &session)?;
                let channel = runtime
                    .channels
                    .get_mut(id)
                    .ok_or_else(|| storage("media channel missing"))?;
                let frames = channel
                    .seal(timestamp, &aad(&session), &payload_bytes)
                    .map_err(|error| storage(format!("media frame encode failed: {error}")))?;
                let sid = session_id_bytes(id)?;
                let peer = session.peer.clone();
                drop(runtime);
                for frame in frames {
                    let mut wave = Vec::with_capacity(1 + sid.len() + frame.len());
                    wave.push(3);
                    wave.extend_from_slice(&sid);
                    wave.extend_from_slice(&frame);
                    if !ctx.datagram(&peer, NAME, &wave) {
                        break;
                    }
                }
                if let Some(session) = saved.sessions.get_mut(id) {
                    session.frames_sent = session.frames_sent.saturating_add(1);
                    session.bytes_sent = session
                        .bytes_sent
                        .saturating_add(u64::try_from(payload_bytes.len()).unwrap_or(0));
                }
                self.persist(ctx, &saved)?;
                ctx.changed();
                json!({ "ok": true })
            }
            "internal_preview" => {
                let id = arg(&args, "session")?;
                let image = opt_arg(&args, "image");
                if image.len() > MAX_PREVIEW_BYTES {
                    return Err(invalid("media preview frame is too large"));
                }
                if let Some(session) = saved.sessions.get_mut(id) {
                    if session.state != "active" {
                        return Err(invalid("media session is not active"));
                    }
                    if now.saturating_sub(session.preview_ms) >= PREVIEW_INTERVAL_MS {
                        session.preview_ms = now;
                        session.preview = image.to_owned();
                        ctx.changed();
                    }
                }
                json!({ "ok": true })
            }
            "internal_status" => {
                let id = arg(&args, "session")?;
                if let Some(session) = saved.sessions.get_mut(id) {
                    session.process_state = opt_arg(&args, "state").to_owned();
                    session.process_error = opt_arg(&args, "error").to_owned();
                    if !session.process_error.is_empty() {
                        session.reason = session.process_error.clone();
                    }
                    ctx.changed();
                }
                json!({ "ok": true })
            }
            "internal_heartbeat" => {
                let mut runtime = locked(&self.runtime);
                runtime.process_alive = true;
                runtime.last_heartbeat_ms = now;
                json!({ "ok": true })
            }
            "internal_disconnected" => {
                let mut runtime = locked(&self.runtime);
                runtime.process_alive = false;
                runtime.process_expected = false;
                runtime.child = None;
                runtime.process_error = String::from("the media process stopped");
                drop(runtime);
                let active: Vec<String> = saved
                    .sessions
                    .values()
                    .filter(|session| session.state == "active")
                    .map(|session| session.id.clone())
                    .collect();
                for id in active {
                    drop(self.end(ctx, &mut saved, &id, "media process lost", true));
                }
                json!({ "ok": true })
            }
            "internal_unknown" => return Err(unknown("bridge")),
            "status" => {
                self.check_process(ctx);
                let gate = ctx.gate("media");
                let gate_reason = if gate.reason.is_empty() {
                    "Media is unavailable on this node."
                } else {
                    gate.reason.as_str()
                };
                let runtime = locked(&self.runtime);
                let active = saved
                    .sessions
                    .values()
                    .filter(|session| session.state == "active")
                    .count();
                json!({
                    "available": gate.open
                        && ctx.supports(crate::role::Surface::Media)
                        && (config.media.ptt_enabled || config.media.video_enabled),
                    "state": if !gate.open {
                        "unavailable"
                    } else if active > 0 {
                        "active"
                    } else if runtime.process_alive {
                        "idle"
                    } else {
                        "inactive"
                    },
                    "reason": gate.reason,
                    "gate_open": gate.open,
                    "development": gate.development,
                    "sessions": active,
                    "flags": session_flag(&config),
                    "process": {
                        "available": runtime.bridge.is_some(),
                        "alive": runtime.process_alive,
                        "error": runtime.process_error,
                        "endpoint": runtime.bridge.as_ref().map(|b| b.endpoint.clone()),
                    },
                    "capabilities": {
                        "voice_notes": gate.open,
                        "video_notes": gate.open && config.media.video_enabled,
                        "ptt": gate.open && config.media.ptt_enabled,
                        "live_video": gate.open && config.media.video_enabled,
                        "push_to_talk": gate.open && config.media.ptt_enabled,
                        "one_way_video": gate.open && config.media.video_enabled,
                    },
                    "reasons": {
                        "voice-note": if gate.open { "" } else { gate_reason },
                        "video-note": if !gate.open {
                            gate_reason
                        } else if !config.media.video_enabled {
                            "Video is off; enable it under Media and call controls."
                        } else {
                            ""
                        },
                        "ptt": if !gate.open {
                            gate_reason
                        } else if !config.media.ptt_enabled {
                            "Push-to-talk is off; enable it under Media and call controls."
                        } else {
                            ""
                        },
                        "live-video": if !gate.open {
                            gate_reason
                        } else if !config.media.video_enabled {
                            "Video is off; enable it under Media and call controls."
                        } else {
                            ""
                        },
                    },
                })
            }
            "limits" => json!({
                "max_sessions": MAX_SESSIONS,
                "max_modes": MAX_MODES,
                "max_session_ms": MAX_SESSION_MS,
                "default_session_ms": DEFAULT_SESSION_MS,
                "max_preview_bytes": MAX_PREVIEW_BYTES,
                "preview_interval_ms": PREVIEW_INTERVAL_MS,
                "ptt_lease_ms": PTT_LEASE_MS,
                "heartbeat_ms": HEARTBEAT_MS,
                "heartbeat_timeout_ms": HEARTBEAT_TIMEOUT_MS,
                "modes": ["voice-note", "video-note", "ptt", "live-video"],
                "codecs": {
                    "audio": ["opus"],
                    "video": ["av1", "vp9"],
                },
            }),
            "list" | "status.sessions" => {
                let runtime = locked(&self.runtime);
                let include_ended = args
                    .get("include_ended")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let sessions: Vec<Value> = saved
                    .order
                    .iter()
                    .rev()
                    .filter_map(|id| saved.sessions.get(id))
                    .filter(|session| {
                        include_ended || !matches!(session.state.as_str(), "ended" | "declined")
                    })
                    .map(|session| session_view(session, runtime.process_alive))
                    .collect();
                json!({ "sessions": sessions, "active": runtime.process_alive })
            }
            "get" => {
                let id = arg(&args, "session")?;
                let session = saved
                    .sessions
                    .get(id)
                    .ok_or_else(|| missing("media session not found"))?;
                let alive = locked(&self.runtime).process_alive;
                session_view(session, alive)
            }
            "request" => {
                gated(ctx)?;
                let modes = modes(&args)?;
                check_mode_enabled(&config, &modes)?;
                let peer = ctx.live_target(arg(&args, "peer")?)?;
                let mode = modes[0].clone();
                let direction = match opt_arg(&args, "direction") {
                    "" | "send" | "outgoing" => "send",
                    "receive" | "incoming" => "receive",
                    _ => return Err(invalid("direction must be send or receive")),
                };
                let ttl = args
                    .get("expires_ms")
                    .and_then(Value::as_u64)
                    .unwrap_or(DEFAULT_SESSION_MS)
                    .min(MAX_SESSION_MS);
                let (codec, bitrate, fps) = codec_settings(&args, &mode, &config)?;
                let id = random_id()?;
                let key = hex(&random::<32>()?);
                let session = Session {
                    id: id.clone(),
                    peer: peer.clone(),
                    from: ctx.me(),
                    to: peer.clone(),
                    direction: direction.to_owned(),
                    modes: modes.clone(),
                    mode: mode.clone(),
                    state: String::from("pending"),
                    created_ms: now,
                    expires_ms: now.saturating_add(ttl),
                    codec: codec.clone(),
                    bitrate_bps: bitrate,
                    fps,
                    key: key.clone(),
                    ..Session::default()
                };
                let view = session_view(&session, false);
                self.replace_session(&mut saved, session)?;
                self.persist(ctx, &saved)?;
                ctx.send_full(
                    &peer,
                    NAME,
                    "request",
                    json!({
                        "session": id,
                        "key": key,
                        "modes": modes,
                        "mode": mode,
                        "direction": direction,
                        "codec": codec,
                        "bitrate_bps": bitrate,
                        "fps": fps,
                        "expires_ms": now.saturating_add(ttl),
                        "name": ctx.me(),
                    }),
                    &[],
                    &format!("media:request:{id}"),
                    ttl,
                )?;
                ctx.changed();
                view
            }
            "accept" => {
                let id = arg(&args, "session")?;
                let session = saved
                    .sessions
                    .get(id)
                    .cloned()
                    .ok_or_else(|| missing("media session not found"))?;
                if session.direction != "receive" || session.state != "pending" {
                    return Err(invalid("only an incoming pending request can be accepted"));
                }
                gated(ctx)?;
                check_mode_enabled(&config, &session.modes)?;
                let mut accepted = session.clone();
                accepted.state = String::from("active");
                accepted.started_ms = now;
                accepted.heartbeat_ms = now;
                self.replace_session(&mut saved, accepted.clone())?;
                self.persist(ctx, &saved)?;
                ctx.send(
                    &accepted.peer,
                    NAME,
                    "accept",
                    json!({ "session": accepted.id }),
                )?;
                let _ignored = self.ensure_process(ctx);
                if let Some(stored) = saved.sessions.get_mut(id) {
                    if let Ok(runtime) = self.runtime.lock()
                        && !runtime.process_alive
                    {
                        stored.process_error = runtime.process_error.clone();
                    }
                    let view = session_view(stored, locked(&self.runtime).process_alive);
                    ctx.changed();
                    view
                } else {
                    session_view(&accepted, false)
                }
            }
            "decline" => {
                let id = arg(&args, "session")?;
                let session = saved
                    .sessions
                    .get_mut(id)
                    .ok_or_else(|| missing("media session not found"))?;
                if session.state != "pending" {
                    return Err(invalid("this media request is no longer pending"));
                }
                if session.direction == "receive" {
                    session.state = String::from("declined");
                    session.ended_ms = now;
                    session.reason = String::from("declined");
                    let peer = session.peer.clone();
                    let view = session_view(session, false);
                    self.persist(ctx, &saved)?;
                    ctx.notify(
                        &peer,
                        NAME,
                        "decline",
                        json!({ "session": id, "reason": "declined" }),
                    );
                    ctx.settle_where(RequestState::Declined, |r| {
                        r.feature == NAME && r.target == id
                    });
                    ctx.changed();
                    view
                } else {
                    let peer = session.peer.clone();
                    let view = session_view(session, false);
                    self.persist(ctx, &saved)?;
                    ctx.notify(
                        &peer,
                        NAME,
                        "decline",
                        json!({ "session": id, "reason": "cancelled" }),
                    );
                    drop(self.end(ctx, &mut saved, id, "cancelled", false));
                    view
                }
            }
            "clear" | "dismiss" => {
                let before = saved.sessions.len();
                saved
                    .sessions
                    .retain(|_, session| matches!(session.state.as_str(), "pending" | "active"));
                let active_ids: Vec<String> = saved.sessions.keys().cloned().collect();
                saved.order.retain(|id| active_ids.contains(id));
                let removed = before.saturating_sub(saved.sessions.len());
                self.persist(ctx, &saved)?;
                ctx.changed();
                json!({ "removed": removed })
            }
            "stop" | "end" => {
                let id = arg(&args, "session")?;
                self.end(ctx, &mut saved, id, "stopped", true)?;
                let session = saved
                    .sessions
                    .get(id)
                    .ok_or_else(|| missing("media session not found"))?;
                session_view(session, locked(&self.runtime).process_alive)
            }
            "ptt.press" | "ptt_press" => {
                let id = arg(&args, "session")?;
                let session = saved
                    .sessions
                    .get_mut(id)
                    .ok_or_else(|| missing("media session not found"))?;
                if session.state != "active" || session.mode != "ptt" {
                    return Err(invalid("push-to-talk requires an active ptt session"));
                }
                if !config.media.ptt_enabled {
                    return Err(invalid("media.ptt_enabled is off"));
                }
                if !ctx.online(&session.peer) {
                    return Err(unavailable("the peer is not connected"));
                }
                let mut runtime = locked(&self.runtime);
                let controller = runtime.ptt.entry(id.to_owned()).or_insert_with(|| {
                    let mut ctrl = PttController::new(PttConfig::default());
                    let _action = ctrl.update_contact(true, false);
                    ctrl
                });
                match controller.press_talk(now) {
                    Ok(PttAction::StartTransmitting) => {}
                    Ok(_) => return Err(invalid("push-to-talk floor is unavailable")),
                    Err(error) => return Err(invalid(format!("push-to-talk refused: {error}"))),
                }
                session.ptt_state = String::from("press");
                session.ptt_lease_ms = now.saturating_add(PTT_LEASE_MS);
                let peer = session.peer.clone();
                let view = session_view(session, runtime.process_alive);
                drop(runtime);
                self.persist(ctx, &saved)?;
                ctx.notify(
                    &peer,
                    NAME,
                    "ptt",
                    json!({ "session": id, "state": "press" }),
                );
                ctx.changed();
                view
            }
            "ptt.release" | "ptt_release" => {
                let id = arg(&args, "session")?;
                let session = saved
                    .sessions
                    .get_mut(id)
                    .ok_or_else(|| missing("media session not found"))?;
                if session.state != "active" {
                    return Err(invalid("media session is not active"));
                }
                let mut runtime = locked(&self.runtime);
                if let Some(controller) = runtime.ptt.get_mut(id) {
                    drop(controller.release_talk());
                }
                session.ptt_state = String::from("idle");
                session.ptt_lease_ms = 0;
                let peer = session.peer.clone();
                let view = session_view(session, runtime.process_alive);
                drop(runtime);
                self.persist(ctx, &saved)?;
                ctx.notify(
                    &peer,
                    NAME,
                    "ptt",
                    json!({ "session": id, "state": "release" }),
                );
                ctx.changed();
                view
            }
            "note.upload" => {
                let peer = ctx.target(arg(&args, "peer")?)?;
                let mode = opt_arg(&args, "mode");
                let purpose = match mode {
                    "video-note" | "video_note" | "video" => "video_note",
                    _ => "voice_note",
                };
                let name = opt_arg(&args, "name");
                let name = if name.is_empty() {
                    if purpose == "video_note" {
                        "note.webm"
                    } else {
                        "note.opus"
                    }
                } else {
                    name
                };
                let mime = opt_arg(&args, "mime");
                let mime = if mime.is_empty() {
                    if purpose == "video_note" {
                        "video/av1"
                    } else {
                        "audio/opus"
                    }
                } else {
                    mime
                };
                let reply = ctx.invoke(
                    "transfers.send",
                    json!({
                        "peer": peer,
                        "purpose": purpose,
                        "name": name,
                        "mime": mime,
                    }),
                    payload,
                )?;
                json!({
                    "transfer": reply.value.get("id").cloned().unwrap_or(Value::Null),
                    "purpose": purpose,
                })
            }
            "note.record.start" | "record.start" => {
                gated(ctx)?;
                let mode = opt_arg(&args, "mode");
                let mode = if mode == "video-note" || mode == "video_note" {
                    "video-note"
                } else {
                    "voice-note"
                };
                check_mode_enabled(&config, &[mode.to_owned()])?;
                let peer = ctx.target(arg(&args, "peer")?)?;
                let id = random_id()?;
                let session = Session {
                    id: id.clone(),
                    peer,
                    from: ctx.me(),
                    to: ctx.me(),
                    direction: String::from("send"),
                    modes: vec![mode.to_owned()],
                    mode: mode.to_owned(),
                    state: String::from("active"),
                    created_ms: now,
                    started_ms: now,
                    expires_ms: now.saturating_add(MAX_SESSION_MS),
                    codec: if mode == "video-note" { "av1" } else { "opus" }.to_owned(),
                    bitrate_bps: if mode == "video-note" {
                        config.media.max_video_bitrate_bps
                    } else {
                        16_000
                    },
                    fps: if mode == "video-note" {
                        config.media.max_video_fps
                    } else {
                        0
                    },
                    key: hex(&random::<32>()?),
                    process_state: String::from("recording"),
                    ..Session::default()
                };
                let view = session_view(&session, false);
                self.replace_session(&mut saved, session)?;
                self.persist(ctx, &saved)?;
                let _ignored = self.ensure_process(ctx);
                view
            }
            "note.record.stop" | "record.stop" => {
                let id = arg(&args, "session")?;
                let recorded = locked(&self.runtime)
                    .recordings
                    .remove(id)
                    .unwrap_or_default();
                let payload = if payload.is_empty() {
                    recorded.as_slice()
                } else {
                    payload
                };
                if payload.is_empty() {
                    return Err(invalid("no media was recorded"));
                }
                let session = saved
                    .sessions
                    .get(id)
                    .cloned()
                    .ok_or_else(|| missing("media recording not found"))?;
                let purpose = if session.mode == "video-note" {
                    "video_note"
                } else {
                    "voice_note"
                };
                let name = if purpose == "video_note" {
                    "note.av1"
                } else {
                    "note.opus"
                };
                let mime = if purpose == "video_note" {
                    "video/av1"
                } else {
                    "audio/opus"
                };
                let reply = ctx.invoke(
                    "transfers.send",
                    json!({
                        "peer": session.peer,
                        "purpose": purpose,
                        "name": name,
                        "mime": mime,
                    }),
                    payload,
                )?;
                let transfer = reply.value.get("id").cloned().unwrap_or(Value::Null);
                if let Some(stored) = saved.sessions.get_mut(id) {
                    stored.note_transfer = transfer.as_str().unwrap_or("").to_owned();
                    stored.state = String::from("ended");
                    stored.ended_ms = now;
                    stored.reason = String::from("recorded");
                    stored.preview.clear();
                }
                self.persist(ctx, &saved)?;
                ctx.changed();
                json!({ "session": id, "transfer": transfer, "purpose": purpose })
            }
            "process.start" | "start" => {
                gated(ctx)?;
                self.ensure_process(ctx)?;
                let runtime = locked(&self.runtime);
                json!({
                    "started": true,
                    "alive": runtime.process_alive,
                    "error": runtime.process_error,
                })
            }
            other => return Err(unknown(other)),
        };
        Ok(value.into())
    }

    fn snapshot(&self, _ctx: &Ctx) -> Value {
        let saved = locked(&self.state);
        let runtime = locked(&self.runtime);
        let sessions: Vec<Value> = saved
            .sessions
            .values()
            .map(|session| session_view(session, runtime.process_alive))
            .collect();
        json!({
            "sessions": sessions,
            "active": runtime.process_alive,
            "process_alive": runtime.process_alive,
        })
    }

    fn receive(&self, ctx: &Ctx, message: Inbound) -> WfResult<()> {
        let now = ctx.now();
        let mut saved = locked(&self.state);
        match message.op.as_str() {
            "request" => {
                gated(ctx)?;
                let config = ctx.config()?;
                let id = arg(&message.body, "session")?;
                let peer = ctx.target(&message.from)?;
                let modes = modes(&message.body)?;
                check_mode_enabled(&config, &modes)?;
                let mode = modes[0].clone();
                let key = arg(&message.body, "key")?;
                let key_bytes = unhex(key)?;
                if key_bytes.len() != 32 {
                    return Err(invalid("media session key must be 32 bytes"));
                }
                let direction = match opt_arg(&message.body, "direction") {
                    "receive" | "incoming" => "send",
                    _ => "receive",
                };
                let (codec, bitrate, fps) = codec_settings(&message.body, &mode, &config)?;
                let expires = message
                    .body
                    .get("expires_ms")
                    .and_then(Value::as_u64)
                    .unwrap_or(now.saturating_add(DEFAULT_SESSION_MS))
                    .min(now.saturating_add(MAX_SESSION_MS));
                if expires <= now {
                    return Err(invalid("media request expired"));
                }
                let session = Session {
                    id: id.to_owned(),
                    peer: peer.clone(),
                    from: message.from.clone(),
                    to: ctx.me(),
                    direction: direction.to_owned(),
                    modes: modes.clone(),
                    mode: mode.clone(),
                    state: String::from("pending"),
                    created_ms: now,
                    expires_ms: expires,
                    codec: codec.clone(),
                    bitrate_bps: bitrate,
                    fps,
                    key: key.to_owned(),
                    ..Session::default()
                };
                self.replace_session(&mut saved, session)?;
                self.persist(ctx, &saved)?;
                let request = ctx.request(NewRequest {
                    feature: NAME,
                    kind: KIND_REQUEST,
                    actor: &message.from,
                    target: id,
                    summary: &format!("Incoming media request ({mode})"),
                    detail: json!({
                        "session": id,
                        "session_id": id,
                        "peer": peer,
                        "mode": mode,
                        "modes": modes,
                        "direction": direction,
                        "codec": codec,
                        "bitrate_bps": bitrate,
                        "fps": fps,
                        "expires_ms": expires,
                    }),
                    ttl_ms: expires.saturating_sub(now),
                    key: id,
                    notice: false,
                })?;
                if request.state == RequestState::Pending {
                    ctx.changed();
                }
                Ok(())
            }
            "accept" => {
                let id = arg(&message.body, "session")?;
                let Some(session) = saved.sessions.get_mut(id) else {
                    return Ok(());
                };
                if session.direction != "send" || session.state != "pending" {
                    return Ok(());
                }
                if session.expires_ms <= now {
                    drop(self.end(ctx, &mut saved, id, "expired", false));
                    return Ok(());
                }
                session.state = String::from("active");
                session.started_ms = now;
                session.heartbeat_ms = now;
                self.persist(ctx, &saved)?;
                let _ignored = self.ensure_process(ctx);
                ctx.changed();
                Ok(())
            }
            "decline" => {
                let id = arg(&message.body, "session")?;
                if let Some(session) = saved.sessions.get_mut(id) {
                    if session.state == "pending" {
                        session.state = String::from("declined");
                        session.ended_ms = now;
                        session.reason = String::from("declined by peer");
                        self.persist(ctx, &saved)?;
                        ctx.changed();
                    }
                }
                Ok(())
            }
            "stop" => {
                let id = arg(&message.body, "session")?;
                let reason = opt_arg(&message.body, "reason");
                let reason = if reason.is_empty() {
                    "stopped by peer"
                } else {
                    reason
                };
                drop(self.end(ctx, &mut saved, id, reason, false));
                Ok(())
            }
            "ptt" => {
                let id = arg(&message.body, "session")?;
                let state = arg(&message.body, "state")?;
                let Some(session) = saved.sessions.get_mut(id) else {
                    return Ok(());
                };
                if session.state != "active" || session.mode != "ptt" {
                    return Ok(());
                }
                if state == "press" {
                    if session.ptt_state == "press" {
                        // Both sides pressed at the same time; reject later press.
                        session.reason = String::from("ptt collision");
                    }
                    session.ptt_remote = true;
                    if let Some(controller) = locked(&self.runtime).ptt.get_mut(id) {
                        controller.set_channel_busy(session.ptt_state != "press");
                    }
                } else {
                    session.ptt_remote = false;
                    if let Some(controller) = locked(&self.runtime).ptt.get_mut(id) {
                        controller.set_channel_busy(false);
                    }
                }
                self.persist(ctx, &saved)?;
                ctx.changed();
                Ok(())
            }
            "heartbeat" => {
                let id = arg(&message.body, "session")?;
                if let Some(session) = saved.sessions.get_mut(id) {
                    if session.state == "active" {
                        session.heartbeat_ms = now;
                    }
                }
                Ok(())
            }
            other => Err(unknown(other)),
        }
    }

    fn decide(&self, ctx: &Ctx, request: &Request, accept: bool) -> WfResult<()> {
        if request.kind != KIND_REQUEST {
            return Err(invalid("this request cannot be decided"));
        }
        let id = request.target.clone();
        if accept {
            drop(self.call(ctx, "accept", json!({ "session": id }), &[])?);
        } else {
            drop(self.call(ctx, "decline", json!({ "session": id }), &[])?);
        }
        Ok(())
    }

    fn datagram(&self, ctx: &Ctx, from: &str, bytes: &[u8]) {
        if bytes.len() < 1 + 16 + 2 || bytes[0] != 3 {
            return;
        }
        let Ok(sid) = <[u8; 16]>::try_from(&bytes[1..17]) else {
            return;
        };
        let id = hex(&sid);
        let now = ctx.now();
        let mut saved = locked(&self.state);
        let Some(session) = saved.sessions.get(&id).cloned() else {
            return;
        };
        if session.state != "active" || session.peer != from {
            return;
        }
        let mut runtime = locked(&self.runtime);
        if Media::ensure_channel(ctx, &mut runtime, &session).is_err() {
            return;
        }
        let Some(channel) = runtime.channels.get_mut(&id) else {
            return;
        };
        match channel.open(&bytes[17..], &aad(&session), now) {
            Ok(done) => {
                let played = channel.pop_due(now);
                if done {
                    if let Some(entry) = saved.sessions.get_mut(&id) {
                        entry.frames_received = entry.frames_received.saturating_add(1);
                        entry.bytes_received = entry.bytes_received.saturating_add(
                            u64::try_from(played.iter().map(Vec::len).sum::<usize>()).unwrap_or(0),
                        );
                    }
                }
                for payload in played {
                    if runtime.outbound_frames.len() >= MAX_OUTBOUND_FRAMES {
                        runtime.outbound_frames.pop_front();
                    }
                    runtime.outbound_frames.push_back((
                        id.clone(),
                        u32::try_from(now).unwrap_or(u32::MAX),
                        payload,
                    ));
                }
                ctx.changed();
            }
            Err(error) => {
                ctx.log("debug", &format!("media frame refused: {error}"));
            }
        }
    }

    fn linked(&self, ctx: &Ctx, peer: &str) {
        let mut saved = locked(&self.state);
        for session in saved.sessions.values_mut() {
            if session.peer == peer && session.state == "active" && session.mode != "ptt" {
                session.heartbeat_ms = ctx.now();
            }
        }
    }

    fn unlinked(&self, ctx: &Ctx, peer: &str) {
        let mut saved = locked(&self.state);
        let ids: Vec<String> = saved
            .sessions
            .values()
            .filter(|session| {
                session.peer == peer && matches!(session.state.as_str(), "pending" | "active")
            })
            .map(|session| session.id.clone())
            .collect();
        for id in ids {
            drop(self.end(ctx, &mut saved, &id, "link lost", false));
        }
    }

    fn blocked(&self, ctx: &Ctx, peer: &str) {
        let mut saved = locked(&self.state);
        let ids: Vec<String> = saved
            .sessions
            .values()
            .filter(|session| {
                session.peer == peer && matches!(session.state.as_str(), "pending" | "active")
            })
            .map(|session| session.id.clone())
            .collect();
        for id in ids {
            drop(self.end(ctx, &mut saved, &id, "blocked", false));
        }
    }

    fn suspend(&self, ctx: &Ctx) {
        let mut saved = locked(&self.state);
        let ids: Vec<String> = saved
            .sessions
            .values()
            .filter(|session| matches!(session.state.as_str(), "pending" | "active"))
            .map(|session| session.id.clone())
            .collect();
        for id in ids {
            drop(self.end(ctx, &mut saved, &id, "paused", true));
        }
    }

    fn tick(&self, ctx: &Ctx) {
        let now = ctx.now();
        self.check_process(ctx);
        let mut saved = locked(&self.state);
        let runtime = locked(&self.runtime);
        let process_lost = runtime.process_expected
            && runtime.child.is_none()
            && !runtime.process_alive
            && saved
                .sessions
                .values()
                .any(|session| session.state == "active");
        drop(runtime);
        if process_lost {
            let ids: Vec<String> = saved
                .sessions
                .values()
                .filter(|session| session.state == "active")
                .map(|session| session.id.clone())
                .collect();
            for id in ids {
                drop(self.end(ctx, &mut saved, &id, "media process lost", true));
            }
            return;
        }
        let mut expired = Vec::new();
        let mut silent = Vec::new();
        let mut heartbeats = Vec::new();
        for session in saved.sessions.values_mut() {
            if session.state == "pending" && session.expires_ms <= now {
                expired.push((session.id.clone(), "expired"));
            }
            if session.state == "active" {
                if session.mode == "ptt"
                    && session.ptt_state == "press"
                    && session.ptt_lease_ms < now
                {
                    session.ptt_state = String::from("idle");
                    session.ptt_lease_ms = 0;
                }
                if session.heartbeat_ms > 0
                    && now.saturating_sub(session.heartbeat_ms) > HEARTBEAT_TIMEOUT_MS
                {
                    silent.push((session.id.clone(), "heartbeat timeout"));
                } else if session.expires_ms > 0 && now > session.expires_ms {
                    expired.push((session.id.clone(), "expired"));
                }
                if session.peer != ctx.me()
                    && now.saturating_sub(session.heartbeat_ms) >= HEARTBEAT_MS
                {
                    heartbeats.push((session.peer.clone(), session.id.clone()));
                    session.heartbeat_ms = now;
                }
            }
        }
        for (peer, id) in heartbeats {
            ctx.notify(&peer, NAME, "heartbeat", json!({ "session": id }));
        }
        for (id, reason) in expired.into_iter().chain(silent) {
            drop(self.end(ctx, &mut saved, &id, reason, true));
        }
    }

    fn allowed_when_stopped(&self, op: &str) -> bool {
        matches!(
            op,
            "stop" | "end" | "decline" | "clear" | "list" | "get" | "status" | "limits"
        )
    }

    fn expects_bulk(&self, _ctx: &Ctx, _peer: &str, _total: u64) -> bool {
        false
    }
}

fn codec_settings(
    args: &Value,
    mode: &str,
    config: &net_config::ConfigDocument,
) -> WfResult<(String, u32, u8)> {
    let video = matches!(mode, "video-note" | "live-video");
    let default_codec = if video { "av1" } else { "opus" };
    let codec = opt_arg(args, "codec");
    let codec = if codec.is_empty() {
        String::from(default_codec)
    } else {
        codec.to_owned()
    };
    if video {
        if codec != "av1" && codec != "vp9" {
            return Err(invalid("video codec must be av1 or vp9"));
        }
        let bitrate = args
            .get("bitrate_bps")
            .and_then(Value::as_u64)
            .unwrap_or(u64::from(config.media.max_video_bitrate_bps));
        if bitrate < 100_000 || bitrate > u64::from(config.media.max_video_bitrate_bps) {
            return Err(invalid(
                "video bitrate must be between 100 kbps and the configured limit",
            ));
        }
        let fps = args
            .get("fps")
            .and_then(Value::as_u64)
            .unwrap_or(u64::from(config.media.max_video_fps));
        if fps == 0 || fps > u64::from(config.media.max_video_fps) || fps > 5 {
            return Err(invalid(
                "video fps must be between 1 and the configured limit",
            ));
        }
        Ok((
            codec,
            u32::try_from(bitrate).unwrap_or(u32::MAX),
            u8::try_from(fps).unwrap_or(5),
        ))
    } else {
        if codec != "opus" {
            return Err(invalid("audio codec must be opus"));
        }
        let bitrate = args
            .get("bitrate_bps")
            .and_then(Value::as_u64)
            .unwrap_or(16_000);
        if !(6_000..=24_000).contains(&bitrate) {
            return Err(invalid("audio bitrate must be 6-24 kbps"));
        }
        Ok((codec, u32::try_from(bitrate).unwrap_or(16_000), 0))
    }
}
