// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Local UDP DNS stub/forwarder and persisted blocklist policy.
//!
//! The stub answers blocked names with NXDOMAIN and optionally forwards other
//! questions to a configured upstream UDP resolver. Management remains local
//! IPC/loopback; rule updates are validated by `net-resolver`.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    clippy::manual_let_else,
    clippy::map_unwrap_or,
    clippy::needless_pass_by_value,
    clippy::option_if_let_else,
    clippy::redundant_closure_for_method_calls,
    clippy::semicolon_if_nothing_returned,
    clippy::shadow_reuse,
    clippy::similar_names,
    clippy::single_match_else,
    clippy::std_instead_of_core,
    clippy::too_many_lines,
    reason = "DNS stub loop performs bounded packet parsing and blocking UDP forwarding"
)]

use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use std::fs;
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::path::Path;
use std::sync::Mutex;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use net_resolver::{Blocklist, canonical_name};
use serde::{Deserialize, Serialize};

use crate::error::DaemonError;

/// File name for persisted DNS blocklist/allowlist policy.
pub const DNS_POLICY_FILE_NAME: &str = "dns-policy.json";
const POLICY_VERSION: u32 = 1;
const MAX_POLICY_FILE_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct DnsPolicyDocument {
    version: u32,
    blocklist_text: String,
    allowlist_text: String,
}

/// Durable blocklist/allowlist policy with validated compiled matcher.
#[derive(Debug, Clone)]
pub struct DnsPolicyStore {
    document: DnsPolicyDocument,
    blocklist: Blocklist,
}

fn build_blocklist(blocked: &str, allowed: &str) -> Result<Blocklist, DaemonError> {
    let mut list = Blocklist::parse_allowed(allowed)
        .map_err(|error| DaemonError::InvalidConfig(format!("invalid DNS allowlist: {error}")))?;
    list.extend_blocked(blocked)
        .map_err(|error| DaemonError::InvalidConfig(format!("invalid DNS blocklist: {error}")))?;
    Ok(list)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), DaemonError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|_| DaemonError::Io(String::from("cannot create DNS policy directory")))?;
    }
    let temp = path.with_extension("tmp");
    fs::write(&temp, bytes)
        .map_err(|_| DaemonError::Io(String::from("cannot write DNS policy")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        drop(fs::set_permissions(
            &temp,
            fs::Permissions::from_mode(0o600),
        ));
    }
    fs::rename(&temp, path).map_err(|_| DaemonError::Io(String::from("cannot persist DNS policy")))
}

impl Default for DnsPolicyStore {
    fn default() -> Self {
        Self {
            document: DnsPolicyDocument {
                version: POLICY_VERSION,
                blocklist_text: String::new(),
                allowlist_text: String::new(),
            },
            blocklist: Blocklist::new(),
        }
    }
}

impl DnsPolicyStore {
    /// Loads persisted policy; missing files start with an empty blocklist.
    pub fn open(state_dir: &Path) -> Result<Self, DaemonError> {
        let path = state_dir.join(DNS_POLICY_FILE_NAME);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(_) => {
                return Err(DaemonError::Io(String::from(
                    "cannot read DNS policy state",
                )));
            }
        };
        if bytes.len() > MAX_POLICY_FILE_BYTES {
            return Err(DaemonError::Operation(String::from(
                "DNS policy state exceeds size limit",
            )));
        }
        let document: DnsPolicyDocument = serde_json::from_slice(&bytes)
            .map_err(|_| DaemonError::Operation(String::from("invalid DNS policy state")))?;
        if document.version != POLICY_VERSION {
            return Err(DaemonError::Operation(String::from(
                "unsupported DNS policy state version",
            )));
        }
        let blocklist = build_blocklist(&document.blocklist_text, &document.allowlist_text)?;
        Ok(Self {
            document,
            blocklist,
        })
    }

    /// Returns raw blocklist/allowlist text.
    #[must_use]
    pub fn texts(&self) -> (&str, &str) {
        (&self.document.blocklist_text, &self.document.allowlist_text)
    }

    /// Returns the compiled matcher.
    #[must_use]
    pub const fn blocklist(&self) -> &Blocklist {
        &self.blocklist
    }

    /// Validates, compiles, and atomically persists a new policy.
    pub fn update(
        &mut self,
        state_dir: Option<&Path>,
        blocklist_text: &str,
        allowlist_text: &str,
    ) -> Result<(), DaemonError> {
        let blocklist = build_blocklist(blocklist_text, allowlist_text)?;
        let document = DnsPolicyDocument {
            version: POLICY_VERSION,
            blocklist_text: blocklist_text.to_string(),
            allowlist_text: allowlist_text.to_string(),
        };
        let bytes = serde_json::to_vec(&document)
            .map_err(|_| DaemonError::Operation(String::from("cannot encode DNS policy")))?;
        if bytes.len() > MAX_POLICY_FILE_BYTES {
            return Err(DaemonError::Operation(String::from(
                "DNS policy state exceeds size limit",
            )));
        }
        if let Some(dir) = state_dir {
            write_atomic(&dir.join(DNS_POLICY_FILE_NAME), &bytes)?;
        }
        self.document = document;
        self.blocklist = blocklist;
        Ok(())
    }
}

/// Live DNS stub counters and configuration snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DnsStubStatus {
    /// Whether the stub worker is active.
    pub enabled: bool,
    /// Bound listen address.
    pub listen: String,
    /// Configured upstream resolver, if any.
    pub upstream: String,
    /// Total valid queries handled.
    pub queries: u64,
    /// Queries blocked with NXDOMAIN.
    pub blocked: u64,
    /// Queries forwarded upstream successfully.
    pub forwarded: u64,
    /// Malformed or forwarding errors.
    pub errors: u64,
}

/// Background UDP DNS stub/forwarder worker.
pub struct DnsStubRuntime {
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<DnsStubStatus>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl core::fmt::Debug for DnsStubRuntime {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let status = self
            .status
            .lock()
            .map_or_else(|poison| poison.into_inner().clone(), |guard| guard.clone());
        f.debug_struct("DnsStubRuntime")
            .field("status", &status)
            .finish_non_exhaustive()
    }
}

impl DnsStubRuntime {
    /// Binds the local UDP stub and starts forwarding/blocking queries.
    pub fn start(
        listen: &str,
        upstream: Option<&str>,
        blocklist: Arc<Mutex<Blocklist>>,
    ) -> Result<Self, DaemonError> {
        let listen_addr = listen
            .to_socket_addrs()
            .map_err(|error| {
                DaemonError::InvalidConfig(format!("invalid dns.stub_listen: {error}"))
            })?
            .next()
            .ok_or_else(|| {
                DaemonError::InvalidConfig(String::from("dns.stub_listen resolved empty"))
            })?;
        let upstream_addr: Option<SocketAddr> = match upstream {
            Some(value) if !value.trim().is_empty() => Some(
                value
                    .to_socket_addrs()
                    .map_err(|error| {
                        DaemonError::InvalidConfig(format!("invalid dns.upstream: {error}"))
                    })?
                    .next()
                    .ok_or_else(|| {
                        DaemonError::InvalidConfig(String::from("dns.upstream resolved empty"))
                    })?,
            ),
            _ => None,
        };
        let socket = UdpSocket::bind(listen_addr).map_err(|error| {
            DaemonError::Io(format!("DNS stub bind {listen_addr} failed: {error}"))
        })?;
        socket
            .set_read_timeout(Some(Duration::from_millis(200)))
            .map_err(|error| DaemonError::Io(format!("DNS stub timeout failed: {error}")))?;
        let bound = socket
            .local_addr()
            .map(|addr| addr.to_string())
            .unwrap_or_else(|_| listen.to_string());
        let status = Arc::new(Mutex::new(DnsStubStatus {
            enabled: true,
            listen: bound,
            upstream: upstream_addr
                .map(|addr| addr.to_string())
                .unwrap_or_default(),
            ..DnsStubStatus::default()
        }));
        let worker_status = Arc::clone(&status);
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let worker = thread::Builder::new()
            .name(String::from("ql-dns-stub"))
            .spawn(move || {
                stub_worker(socket, upstream_addr, blocklist, worker_stop, worker_status)
            })
            .map_err(|error| DaemonError::Operation(format!("DNS stub spawn failed: {error}")))?;
        Ok(Self {
            stop,
            status,
            worker: Mutex::new(Some(worker)),
        })
    }

    /// Returns a status snapshot.
    #[must_use]
    pub fn status(&self) -> DnsStubStatus {
        self.status
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    /// Stops the worker and joins it. Idempotent.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.status
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .enabled = false;
        let worker = self
            .worker
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take();
        if let Some(worker) = worker {
            let _joined = worker.join();
        }
    }
}

impl Drop for DnsStubRuntime {
    fn drop(&mut self) {
        self.stop();
    }
}

fn parse_question(packet: &[u8]) -> Option<(u16, String, usize)> {
    if packet.len() < 12 {
        return None;
    }
    let id = u16::from_be_bytes([*packet.first()?, *packet.get(1)?]);
    let qdcount = u16::from_be_bytes([*packet.get(4)?, *packet.get(5)?]);
    if qdcount == 0 {
        return None;
    }
    let mut offset = 12_usize;
    let mut labels: Vec<String> = Vec::new();
    loop {
        let length = usize::from(*packet.get(offset)?);
        offset += 1;
        if length == 0 {
            break;
        }
        if length > 63 {
            return None;
        }
        let end = offset.checked_add(length)?;
        let slice = packet.get(offset..end)?;
        let label = core::str::from_utf8(slice).ok()?;
        labels.push(label.to_string());
        offset = end;
    }
    let question_end = offset.checked_add(4)?;
    if question_end > packet.len() {
        return None;
    }
    let name = the_canonical(&labels.join("."))?;
    Some((id, name, question_end))
}

fn the_canonical(name: &str) -> Option<String> {
    if name.is_empty() {
        return Some(String::from("."));
    }
    canonical_name(name).ok()
}

fn error_response(id: u16, question: &[u8], rcode: u8) -> Vec<u8> {
    let flags = 0x8180_u16 | u16::from(rcode & 0x0f);
    let mut out = Vec::with_capacity(12 + question.len());
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(&flags.to_be_bytes());
    out.extend_from_slice(&1_u16.to_be_bytes());
    out.extend_from_slice(&0_u16.to_be_bytes());
    out.extend_from_slice(&0_u16.to_be_bytes());
    out.extend_from_slice(&0_u16.to_be_bytes());
    out.extend_from_slice(question);
    out
}

fn stub_worker(
    socket: UdpSocket,
    upstream: Option<SocketAddr>,
    blocklist: Arc<Mutex<Blocklist>>,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<DnsStubStatus>>,
) {
    let mut buffer = vec![0_u8; 4096];
    while !stop.load(Ordering::Relaxed) {
        let (length, from) = match socket.recv_from(&mut buffer) {
            Ok(value) => value,
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    || error.kind() == std::io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(_) => {
                status
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .errors += 1;
                continue;
            }
        };
        let packet = buffer[..length.min(buffer.len())].to_vec();
        let Some((id, name, question_end)) = parse_question(&packet) else {
            status
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .errors += 1;
            continue;
        };
        {
            let mut guard = status.lock().unwrap_or_else(|poison| poison.into_inner());
            guard.queries += 1;
        }
        let blocked = blocklist
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_blocked(&name);
        if blocked {
            let response = error_response(id, &packet[12..question_end], 3);
            let _sent = socket.send_to(&response, from);
            let mut guard = status.lock().unwrap_or_else(|poison| poison.into_inner());
            guard.blocked += 1;
            continue;
        }
        let Some(upstream) = upstream else {
            let response = error_response(id, &packet[12..question_end], 2);
            let _sent = socket.send_to(&response, from);
            let mut guard = status.lock().unwrap_or_else(|poison| poison.into_inner());
            guard.errors += 1;
            continue;
        };
        let forwarder = match UdpSocket::bind("0.0.0.0:0") {
            Ok(sock) => sock,
            Err(_) => {
                let response = error_response(id, &packet[12..question_end], 2);
                let _sent = socket.send_to(&response, from);
                let mut guard = status.lock().unwrap_or_else(|poison| poison.into_inner());
                guard.errors += 1;
                continue;
            }
        };
        let _timeout = forwarder.set_read_timeout(Some(Duration::from_secs(2)));
        let forwarded = forwarder.send_to(&packet, upstream).is_ok()
            && match forwarder.recv_from(&mut buffer) {
                Ok((reply_len, _)) => {
                    let reply = &buffer[..reply_len.min(buffer.len())];
                    socket.send_to(reply, from).is_ok()
                }
                Err(_) => false,
            };
        let mut guard = status.lock().unwrap_or_else(|poison| poison.into_inner());
        if forwarded {
            guard.forwarded += 1;
        } else {
            guard.errors += 1;
            let response = error_response(id, &packet[12..question_end], 2);
            let _sent = socket.send_to(&response, from);
        }
    }
    status
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .enabled = false;
}
