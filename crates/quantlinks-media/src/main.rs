// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Per-user Quantlinks media process. Connects to the daemon over an
//! authenticated local socket, opens devices only for authorized sessions,
//! exchanges encoded frames, and shows a native capture indicator.
#![allow(
    clippy::disallowed_methods,
    clippy::missing_docs_in_private_items,
    clippy::same_item_push,
    reason = "the media process owns its device loop, wall clock, and launch environment"
)]

mod codec;
mod devices;

use std::collections::{BTreeMap, HashMap};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use codec::{AudioCodec, VideoCodec};
use devices::{AudioInput, AudioOutput, VideoInput};
use net_local_ipc::{LocalConnection, LocalEndpoint};
use serde_json::{Value, json};

const POLL_MS: u64 = 40;
const FRAME_AUDIO_SAMPLES: usize = 960;
const PREVIEW_EVERY_MS: u64 = 400;

struct Session {
    mode: String,
    send: bool,
    capture_audio: bool,
    capture_video: bool,
    play_audio: bool,
    play_video: bool,
    ptt: String,
    codec: String,
    bitrate_bps: u32,
    fps: u8,
    audio_in: Option<AudioInput>,
    audio_out: Option<AudioOutput>,
    video_in: Option<VideoInput>,
    audio_codec: Option<AudioCodec>,
    video_codec: Option<VideoCodec>,
    video_decoder: Option<VideoCodec>,
    last_audio: Instant,
    last_video: Instant,
    last_preview: Instant,
    timestamp_ms: u32,
    failed: bool,
}

impl Session {
    fn stop(&mut self) {
        self.audio_in.take();
        self.audio_out.take();
        self.video_in.take();
    }
}

struct Indicator {
    child: Child,
}

impl Drop for Indicator {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

fn spawn_indicator(session: &str, label: &str) -> Option<Indicator> {
    if std::env::var_os("QUANTLINKS_MEDIA_NO_INDICATOR").is_some() {
        return None;
    }
    let message = format!("Quantlinks media capture active: {label} ({session})");
    let mut command = if cfg!(target_os = "macos") {
        let mut command = Command::new("osascript");
        command
            .arg("-e")
            .arg(format!(
                "display notification \"{}\" with title \"Quantlinks\"",
                message.replace('"', "'")
            ))
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    } else if cfg!(target_os = "windows") {
        let mut command = Command::new("powershell.exe");
        command
            .arg("-NoProfile")
            .arg("-Command")
            .arg(format!(
                "Add-Type -AssemblyName System.Windows.Forms; $n=New-Object System.Windows.Forms.NotifyIcon; $n.Icon=[System.Drawing.SystemIcons]::Information; $n.Visible=$true; $n.ShowBalloonTip(5000,'Quantlinks','{}','Info'); Start-Sleep -Seconds 6; $n.Dispose()",
                message.replace('\'', "''")
            ))
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    } else if std::env::var_os("DISPLAY").is_some() {
        let mut command = Command::new("notify-send");
        command
            .arg("--urgency=low")
            .arg("Quantlinks")
            .arg(&message)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    } else {
        return None;
    };
    command.spawn().ok().map(|child| Indicator { child })
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    out
}

fn unhex(text: &str) -> Result<Vec<u8>, String> {
    let digit = |c: u8| match c {
        b'0'..=b'9' => Ok(c - b'0'),
        b'a'..=b'f' => Ok(c - b'a' + 10),
        b'A'..=b'F' => Ok(c - b'A' + 10),
        _ => Err(String::from("invalid hex")),
    };
    let raw = text.as_bytes();
    if !raw.len().is_multiple_of(2) {
        return Err(String::from("invalid hex"));
    }
    raw.chunks(2)
        .map(|pair| Ok((digit(pair[0])? << 4) | digit(pair[1])?))
        .collect()
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(char::from(TABLE[((triple >> 18) & 63) as usize]));
        out.push(char::from(TABLE[((triple >> 12) & 63) as usize]));
        if chunk.len() > 1 {
            out.push(char::from(TABLE[((triple >> 6) & 63) as usize]));
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(char::from(TABLE[(triple & 63) as usize]));
        } else {
            out.push('=');
        }
    }
    out
}

fn bmp_base64(width: usize, height: usize, rgb: &[u8]) -> String {
    let row_bytes = width * 3;
    let padded = (row_bytes + 3) & !3;
    let image_size = padded * height;
    let file_size = 54 + image_size;
    let mut out = Vec::with_capacity(file_size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(file_size as u32).to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(&54_u32.to_le_bytes());
    out.extend_from_slice(&40_u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&24_u16.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(&(image_size as u32).to_le_bytes());
    out.extend_from_slice(&2_835_u32.to_le_bytes());
    out.extend_from_slice(&2_835_u32.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    for row in (0..height).rev() {
        for col in 0..width {
            let base = (row * width + col) * 3;
            let r = rgb.get(base).copied().unwrap_or(0);
            let g = rgb.get(base + 1).copied().unwrap_or(0);
            let b = rgb.get(base + 2).copied().unwrap_or(0);
            out.push(b);
            out.push(g);
            out.push(r);
        }
        if padded > row_bytes {
            out.extend(std::iter::repeat_n(0_u8, padded - row_bytes));
        }
    }
    format!("data:image/bmp;base64,{}", base64(&out))
}

struct Client {
    connection: LocalConnection,
}

impl Client {
    fn connect() -> Result<Self, String> {
        let endpoint_name = std::env::var("QUANTLINKS_MEDIA_ENDPOINT")
            .map_err(|_| String::from("QUANTLINKS_MEDIA_ENDPOINT is not set"))?;
        let token = std::env::var("QUANTLINKS_MEDIA_TOKEN")
            .map_err(|_| String::from("QUANTLINKS_MEDIA_TOKEN is not set"))?;
        let endpoint = LocalEndpoint::new(endpoint_name);
        let mut connection = LocalConnection::connect(&endpoint)
            .map_err(|error| format!("cannot connect to daemon: {error}"))?;
        connection
            .set_io_timeouts(Duration::from_secs(10))
            .map_err(|error| format!("cannot set media channel timeouts: {error}"))?;
        connection
            .write_json_line(&json!({ "op": "hello", "token": token }))
            .map_err(|error| format!("cannot authenticate with daemon: {error}"))?;
        let reply: Value = connection
            .read_json_line()
            .map_err(|error| format!("daemon did not answer hello: {error}"))?;
        if reply.get("ok").and_then(Value::as_bool) != Some(true) {
            return Err(String::from("daemon refused the media process"));
        }
        Ok(Self { connection })
    }

    fn request(&mut self, message: Value) -> Result<Value, String> {
        self.connection
            .write_json_line(&message)
            .map_err(|error| format!("media channel write failed: {error}"))?;
        let reply: Value = self
            .connection
            .read_json_line()
            .map_err(|error| format!("media channel read failed: {error}"))?;
        if reply.get("ok").and_then(Value::as_bool) == Some(false) {
            return Err(reply
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("daemon rejected media message")
                .to_owned());
        }
        Ok(reply.get("result").cloned().unwrap_or(Value::Null))
    }
}

fn self_test() -> Result<(), String> {
    let mut audio = AudioCodec::new(16_000, true)?;
    let pcm: Vec<i16> = (0..960).map(|i| ((i % 32) as i16 - 16) * 800).collect();
    let encoded = audio.encode(&pcm)?;
    let decoded = audio.decode(&encoded)?;
    if decoded.is_empty() {
        return Err(String::from("audio self-test produced no samples"));
    }
    let mut video = VideoCodec::new(160, 120, 500_000, true)?;
    let rgb = vec![96_u8; 160 * 120 * 3];
    let encoded = video.encode(&rgb)?;
    let decoded = video.decode(&encoded)?;
    if decoded.len() != rgb.len() {
        return Err(String::from("video self-test frame size mismatch"));
    }
    let mut microphone = net_media::VirtualMicrophone::new(2, 960)
        .map_err(|error| format!("virtual microphone failed: {error:?}"))?;
    net_media::AudioCapture::start(&mut microphone)
        .map_err(|error| format!("virtual microphone start failed: {error:?}"))?;
    let samples = net_media::AudioCapture::read_pcm(&mut microphone, 960)
        .map_err(|error| format!("virtual microphone read failed: {error:?}"))?;
    if samples.len() != 960 {
        return Err(String::from(
            "virtual microphone returned the wrong sample count",
        ));
    }
    let mut camera = net_media::VirtualCamera::new(160, 120, 2)
        .map_err(|error| format!("virtual camera failed: {error:?}"))?;
    net_media::VideoCapture::start(&mut camera)
        .map_err(|error| format!("virtual camera start failed: {error:?}"))?;
    let frame = net_media::VideoCapture::read_frame(&mut camera)
        .map_err(|error| format!("virtual camera read failed: {error:?}"))?;
    if frame.width != 160 || frame.height != 120 || frame.rgb.len() != 160 * 120 * 3 {
        return Err(String::from("virtual camera returned an unexpected frame"));
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "Usage: quantlinks-media [--self-test] [--help]\nPer-user media capture and playback process. Normally started by netd."
        );
        return;
    }
    if args.iter().any(|arg| arg == "--self-test") {
        match self_test() {
            Ok(()) => {
                println!("quantlinks-media: self-test passed");
                return;
            }
            Err(error) => {
                eprintln!("quantlinks-media: self-test failed: {error}");
                std::process::exit(1);
            }
        }
    }
    let virtual_mode = std::env::var_os("QUANTLINKS_MEDIA_VIRTUAL").is_some();
    let mut client = match Client::connect() {
        Ok(client) => client,
        Err(error) => {
            eprintln!("quantlinks-media: {error}");
            std::process::exit(1);
        }
    };
    let mut sessions: BTreeMap<String, Session> = BTreeMap::new();
    let mut indicators: HashMap<String, Indicator> = HashMap::new();
    let _stop = Arc::new(Mutex::new(false));
    loop {
        let result = match client.request(json!({ "op": "poll" })) {
            Ok(result) => result,
            Err(error) => {
                eprintln!("quantlinks-media: {error}");
                return;
            }
        };
        let mut seen = Vec::new();
        for action in result
            .get("actions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let id = action
                .get("session")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            if id.is_empty() {
                continue;
            }
            let mode = action
                .get("mode")
                .and_then(Value::as_str)
                .unwrap_or("voice-note")
                .to_owned();
            let send = action
                .get("capture_audio")
                .and_then(Value::as_bool)
                .unwrap_or(false)
                || action
                    .get("capture_video")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
            let session = sessions.entry(id.clone()).or_insert_with(|| Session {
                mode: mode.clone(),
                send,
                capture_audio: false,
                capture_video: false,
                play_audio: false,
                play_video: false,
                ptt: String::from("idle"),
                codec: action
                    .get("codec")
                    .and_then(Value::as_str)
                    .unwrap_or("opus")
                    .to_owned(),
                bitrate_bps: action
                    .get("bitrate_bps")
                    .and_then(Value::as_u64)
                    .unwrap_or(16_000) as u32,
                fps: action.get("fps").and_then(Value::as_u64).unwrap_or(0) as u8,
                audio_in: None,
                audio_out: None,
                video_in: None,
                audio_codec: None,
                video_codec: None,
                video_decoder: None,
                last_audio: Instant::now() - Duration::from_secs(1),
                last_video: Instant::now() - Duration::from_secs(1),
                last_preview: Instant::now() - Duration::from_secs(1),
                timestamp_ms: 0,
                failed: false,
            });
            session.mode.clone_from(&mode);
            session.send = send;
            session.capture_audio = action
                .get("capture_audio")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            session.capture_video = action
                .get("capture_video")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            session.play_audio = action
                .get("play_audio")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            session.play_video = action
                .get("play_video")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            session.ptt = action
                .get("ptt")
                .and_then(Value::as_str)
                .unwrap_or("idle")
                .to_owned();
            session.codec = action
                .get("codec")
                .and_then(Value::as_str)
                .unwrap_or("opus")
                .to_owned();
            session.bitrate_bps = action
                .get("bitrate_bps")
                .and_then(Value::as_u64)
                .unwrap_or(16_000) as u32;
            session.fps = action.get("fps").and_then(Value::as_u64).unwrap_or(0) as u8;
            seen.push(id);
        }
        sessions.retain(|id, session| {
            let keep = seen.contains(id);
            if !keep {
                session.stop();
                indicators.remove(id);
            }
            keep
        });
        for id in &seen {
            let Some(session) = sessions.get_mut(id) else {
                continue;
            };
            if session.failed {
                continue;
            }
            let want_audio_in = session.mode != "ptt" && session.capture_audio
                || session.mode == "ptt" && session.ptt == "press";
            let want_video_in = session.capture_video;
            let setup = (|| -> Result<(), String> {
                if session.audio_codec.is_none() {
                    session.audio_codec = Some(AudioCodec::new(session.bitrate_bps, virtual_mode)?);
                }
                if want_audio_in && session.audio_in.is_none() {
                    session.audio_in = Some(AudioInput::start(virtual_mode)?);
                }
                if !want_audio_in {
                    session.audio_in.take();
                }
                if (session.play_audio || session.play_video) && session.audio_out.is_none() {
                    session.audio_out = Some(AudioOutput::start(virtual_mode)?);
                }
                if want_video_in && session.video_in.is_none() {
                    let width = 160;
                    let height = 120;
                    session.video_in = Some(VideoInput::start(virtual_mode, width, height)?);
                    session.video_codec = Some(VideoCodec::new(
                        width,
                        height,
                        session.bitrate_bps,
                        virtual_mode,
                    )?);
                }
                if !want_video_in {
                    session.video_in.take();
                }
                if session.play_video && session.video_decoder.is_none() {
                    session.video_decoder = Some(VideoCodec::new(
                        160,
                        120,
                        session.bitrate_bps,
                        virtual_mode,
                    )?);
                }
                Ok(())
            })();
            if let Err(error) = setup {
                session.failed = true;
                drop(client.request(json!({
                    "op": "status",
                    "session": id,
                    "state": "error",
                    "error": error,
                })));
                continue;
            }
            if (want_audio_in || want_video_in)
                && !indicators.contains_key(id)
                && let Some(indicator) = spawn_indicator(id, &session.mode)
            {
                indicators.insert(id.clone(), indicator);
            }
            if !want_audio_in && !want_video_in {
                indicators.remove(id);
            }
            let mut timestamp = Vec::new();
            let due_audio = session.audio_in.is_some()
                && session.last_audio.elapsed() >= Duration::from_millis(20);
            if due_audio {
                session.last_audio = Instant::now();
                let pcm = session
                    .audio_in
                    .as_mut()
                    .map(|input| input.read_pcm(FRAME_AUDIO_SAMPLES))
                    .unwrap_or_default();
                if !pcm.is_empty() {
                    session.timestamp_ms = session.timestamp_ms.wrapping_add(20);
                    if let Some(codec) = session.audio_codec.as_mut()
                        && let Ok(encoded) = codec.encode(&pcm)
                    {
                        timestamp.push(encoded);
                    }
                }
            }
            let due_video = session.video_in.is_some()
                && session.last_video.elapsed()
                    >= Duration::from_millis(1_000 / u64::from(session.fps.max(1)));
            if due_video {
                session.last_video = Instant::now();
                session.timestamp_ms = session.timestamp_ms.wrapping_add(40);
                let frame = session
                    .video_in
                    .as_mut()
                    .and_then(|input| input.read().ok());
                if let Some(frame) = frame {
                    if let Some(codec) = session.video_codec.as_mut()
                        && let Ok(encoded) = codec.encode(&frame.rgb)
                    {
                        timestamp.push(encoded);
                    }
                    if session.last_preview.elapsed() >= Duration::from_millis(PREVIEW_EVERY_MS) {
                        session.last_preview = Instant::now();
                        drop(client.request(json!({
                            "op": "preview",
                            "session": id,
                            "image": bmp_base64(frame.width, frame.height, &frame.rgb),
                        })));
                    }
                }
            }
            for payload in timestamp {
                drop(client.request(json!({
                    "op": "frame",
                    "session": id,
                    "timestamp_ms": session.timestamp_ms,
                    "payload_hex": hex(&payload),
                })));
            }
        }
        for frame in result
            .get("frames")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let id = frame
                .get("session")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let Some(session) = sessions.get_mut(&id) else {
                continue;
            };
            let payload = frame
                .get("payload_hex")
                .and_then(Value::as_str)
                .and_then(|text| unhex(text).ok())
                .unwrap_or_default();
            if payload.is_empty() {
                continue;
            }
            let video_mode = matches!(session.mode.as_str(), "video-note" | "live-video");
            if video_mode {
                if let Some(codec) = session.video_decoder.as_mut()
                    && let Ok(rgb) = codec.decode(&payload)
                {
                    drop(client.request(json!({
                        "op": "preview",
                        "session": id,
                        "image": bmp_base64(codec.width(), codec.height(), &rgb),
                    })));
                }
            } else if let Some(codec) = session.audio_codec.as_mut()
                && let Ok(pcm) = codec.decode(&payload)
                && (session.play_audio || session.mode == "ptt")
            {
                if session.audio_out.is_none() {
                    session.audio_out = AudioOutput::start(virtual_mode).ok();
                }
                if let Some(output) = session.audio_out.as_mut() {
                    output.write_pcm(&pcm);
                }
            }
        }
        drop(client.request(json!({ "op": "heartbeat" })));
        std::thread::sleep(Duration::from_millis(POLL_MS));
    }
}
