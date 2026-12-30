// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Minimal privileged TUN helper.
//!
//! The installed system service hosts [`Helper`]. An unprivileged daemon
//! connects over a local socket, and each connection owns one device. The
//! helper only opens a device, assigns an overlay address, points validated
//! routes into it, and relays packets. Closing the connection removes it.

#![allow(
    clippy::pedantic,
    clippy::nursery,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::as_conversions,
    clippy::missing_docs_in_private_items,
    clippy::std_instead_of_core,
    clippy::std_instead_of_alloc,
    clippy::shadow_reuse,
    clippy::shadow_unrelated,
    clippy::shadow_same,
    reason = "helper plumbing uses fixed-size frames checked on entry and bounded counters"
)]

mod device;
mod ipc;

use alloc::collections::VecDeque;
use alloc::sync::Arc;
use core::net::Ipv6Addr;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::io::{self, Read, Write};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

pub use device::{Backend, Device, Dialect, HostBackend, HostCommand, MemoryDevice};
pub use ipc::Allowed;

use crate::group::{MAX_ROUTES, Route, TUNNEL_MTU, is_global, is_overlay_space, parse_packet};

/// Where the installed system service listens.
pub const DEFAULT_ENDPOINT: &str = ipc::DEFAULT_ENDPOINT;

const VERSION: u8 = 1;
const OPEN: u8 = 1;
const OPENED: u8 = 2;
const REFUSED: u8 = 3;
const PACKET: u8 = 4;
const ROUTES: u8 = 5;
const PROBE: u8 = 6;
const MAX_FRAME: usize = 4096;
const MAX_DEVICES: usize = 16;
const MAX_PER_USER: usize = 8;
const HANDSHAKE: Duration = Duration::from_secs(10);
const IDLE: Duration = Duration::from_millis(2);
const POLL: Duration = Duration::from_millis(250);

/// Request that opens one device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenRequest {
    /// Protocol version.
    pub version: u8,
    /// Overlay address to assign.
    pub address: Ipv6Addr,
    /// Extra routes into the device.
    pub routes: Vec<Route>,
    /// Whether packets for other destinations may be delivered to the host.
    pub forward: bool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn same_net(a: Ipv6Addr, b: Ipv6Addr) -> bool {
    a.octets()[..8] == b.octets()[..8]
}

fn routable(address: Ipv6Addr) -> bool {
    is_global(address) || address.octets()[0] & 0xfe == 0xfc
}

/// Whether the helper relays `packet` from the client to the host.
#[must_use]
pub fn deliverable(request: &OpenRequest, packet: &[u8]) -> bool {
    let Ok(parsed) = parse_packet(packet) else {
        return false;
    };
    if !routable(parsed.source) || parsed.source == request.address {
        return false;
    }
    parsed.destination == request.address
        || (request.forward
            && same_net(parsed.source, request.address)
            && routable(parsed.destination)
            && !same_net(parsed.destination, request.address))
}

fn write_frame(stream: &mut impl Write, kind: u8, body: &[u8]) -> io::Result<()> {
    if body.len() > MAX_FRAME {
        return Err(io::Error::other("helper frame too large"));
    }
    let mut out = Vec::with_capacity(body.len() + 3);
    out.push(kind);
    out.extend_from_slice(&(body.len() as u16).to_be_bytes());
    out.extend_from_slice(body);
    stream.write_all(&out)
}

/// Incremental frame reader that survives read timeouts.
#[derive(Default)]
struct Frames(Vec<u8>);

impl Frames {
    fn next(&mut self) -> io::Result<Option<(u8, Vec<u8>)>> {
        if self.0.len() < 3 {
            return Ok(None);
        }
        let len = usize::from(u16::from_be_bytes([self.0[1], self.0[2]]));
        if len > MAX_FRAME {
            return Err(io::Error::other("helper frame too large"));
        }
        if self.0.len() < 3 + len {
            return Ok(None);
        }
        let frame = (self.0[0], self.0[3..3 + len].to_vec());
        self.0.drain(..3 + len);
        Ok(Some(frame))
    }

    /// Reads more bytes. Returns false on timeout.
    fn fill(&mut self, stream: &mut impl Read) -> io::Result<bool> {
        let mut buffer = [0; 8192];
        match stream.read(&mut buffer) {
            Ok(0) => Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(len) => {
                self.0.extend_from_slice(&buffer[..len]);
                Ok(true)
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) =>
            {
                Ok(false)
            }
            Err(error) => Err(error),
        }
    }

    fn wait(&mut self, stream: &mut impl Read) -> io::Result<(u8, Vec<u8>)> {
        loop {
            if let Some(frame) = self.next()? {
                return Ok(frame);
            }
            if !self.fill(stream)? {
                return Err(io::ErrorKind::TimedOut.into());
            }
        }
    }
}

struct Active {
    key: u64,
    user: String,
    address: Ipv6Addr,
    routes: Vec<Route>,
}

#[derive(Default)]
struct Table {
    next: u64,
    active: Vec<Active>,
}

impl Table {
    fn check(&self, key: u64, address: Ipv6Addr, routes: &[Route]) -> Result<(), String> {
        if !is_overlay_space(address) || address.octets()[8..] == [0; 8] {
            return Err("address is outside the overlay range".into());
        }
        if routes.len() > MAX_ROUTES {
            return Err("too many routes".into());
        }
        if routes.iter().any(|route| route.contains(address)) {
            return Err("route overlaps the overlay".into());
        }
        for other in self.active.iter().filter(|other| other.key != key) {
            if same_net(other.address, address) {
                return Err("this overlay network is already open on this host".into());
            }
            if routes.iter().any(|route| {
                route.contains(other.address) || other.routes.iter().any(|r| r.overlaps(route))
            }) || other.routes.iter().any(|route| route.contains(address))
            {
                return Err("route conflicts with another tunnel on this host".into());
            }
        }
        Ok(())
    }

    fn claim(&mut self, user: &str, request: &OpenRequest) -> Result<u64, String> {
        if request.version != VERSION {
            return Err("unsupported helper protocol".into());
        }
        if self.active.len() >= MAX_DEVICES
            || self.active.iter().filter(|a| a.user == user).count() >= MAX_PER_USER
        {
            return Err("too many tunnels are open".into());
        }
        self.next += 1;
        self.check(self.next, request.address, &request.routes)?;
        self.active.push(Active {
            key: self.next,
            user: user.to_owned(),
            address: request.address,
            routes: request.routes.clone(),
        });
        Ok(self.next)
    }
}

struct Claim {
    table: Arc<Mutex<Table>>,
    key: u64,
}

impl Drop for Claim {
    fn drop(&mut self) {
        lock(&self.table).active.retain(|a| a.key != self.key);
    }
}

/// Running helper. Dropping it stops accepting and closes every device.
pub struct Helper {
    endpoint: String,
    stop: Arc<AtomicBool>,
}

impl core::fmt::Debug for Helper {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Helper")
            .field("endpoint", &self.endpoint)
            .finish_non_exhaustive()
    }
}

impl Helper {
    /// Starts serving on `endpoint` in background threads.
    pub fn start(endpoint: &str, allowed: Allowed, backend: Arc<dyn Backend>) -> io::Result<Self> {
        let listener = ipc::Listener::bind(endpoint, &allowed)?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let table = Arc::new(Mutex::new(Table::default()));
        std::thread::Builder::new()
            .name("ql-tun-helper".into())
            .spawn(move || {
                let live = Arc::new(Mutex::new(0_usize));
                loop {
                    let accepted = listener.accept(&allowed);
                    if stopped.load(Ordering::Relaxed) {
                        break;
                    }
                    let Ok((mut stream, user)) = accepted else {
                        std::thread::sleep(POLL);
                        continue;
                    };
                    stream.timeouts(HANDSHAKE, HANDSHAKE);
                    let Some(user) = user else {
                        drop(write_frame(
                            &mut stream,
                            REFUSED,
                            b"this local user is not allowed to open tunnels",
                        ));
                        continue;
                    };
                    {
                        let mut count = lock(&live);
                        if *count >= MAX_DEVICES * 2 {
                            continue;
                        }
                        *count += 1;
                    }
                    let (backend, table, stop, live) = (
                        Arc::clone(&backend),
                        Arc::clone(&table),
                        Arc::clone(&stopped),
                        Arc::clone(&live),
                    );
                    let counter = Arc::clone(&live);
                    let spawned = std::thread::Builder::new()
                        .name("ql-tun-relay".into())
                        .spawn(move || {
                            drop(serve(stream, &user, backend.as_ref(), &table, &stop));
                            *lock(&live) -= 1;
                        });
                    if spawned.is_err() {
                        *lock(&counter) -= 1;
                    }
                }
            })?;
        Ok(Self {
            endpoint: endpoint.to_owned(),
            stop,
        })
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        drop(ipc::connect(&self.endpoint));
    }
}

fn serve(
    mut stream: ipc::Stream,
    user: &str,
    backend: &dyn Backend,
    table: &Arc<Mutex<Table>>,
    stop: &AtomicBool,
) -> io::Result<()> {
    let mut frames = Frames::default();
    let (kind, body) = frames.wait(&mut stream)?;
    if kind == PROBE {
        return write_frame(&mut stream, OPENED, b"");
    }
    if kind != OPEN {
        return write_frame(&mut stream, REFUSED, b"expected an open request");
    }
    let opened = serde_json::from_slice::<OpenRequest>(&body)
        .map_err(|_| String::from("invalid open request"))
        .and_then(|request| {
            let key = lock(table).claim(user, &request)?;
            let claim = Claim {
                table: Arc::clone(table),
                key,
            };
            let mut device = backend.open(request.address)?;
            device.set_routes(&request.routes)?;
            Ok((request, claim, device))
        });
    let (request, claim, mut device) = match opened {
        Ok(opened) => opened,
        Err(reason) => return write_frame(&mut stream, REFUSED, reason.as_bytes()),
    };
    write_frame(&mut stream, OPENED, device.name().as_bytes())?;
    stream.timeouts(POLL, Duration::from_secs(2));

    let done = Arc::new(AtomicBool::new(false));
    type PendingFrames = Arc<Mutex<VecDeque<(u8, Vec<u8>)>>>;
    let pending: PendingFrames = Arc::default();
    let reader = {
        let (mut stream, done, pending) = (stream.clone(), Arc::clone(&done), Arc::clone(&pending));
        std::thread::Builder::new()
            .name("ql-tun-read".into())
            .spawn(move || {
                'outer: while !done.load(Ordering::Relaxed) {
                    loop {
                        match frames.next() {
                            Ok(Some(frame)) => {
                                let mut queue = lock(&pending);
                                if frame.0 != PACKET || queue.len() < 1024 {
                                    if queue.len() >= 2048 {
                                        break 'outer;
                                    }
                                    queue.push_back(frame);
                                }
                            }
                            Ok(None) => break,
                            Err(_) => break 'outer,
                        }
                    }
                    if frames.fill(&mut stream).is_err() {
                        break;
                    }
                }
                done.store(true, Ordering::Relaxed);
            })?
    };

    let mut buffer = vec![0; TUNNEL_MTU + 64];
    let result = (|| -> io::Result<()> {
        while !done.load(Ordering::Relaxed) && !stop.load(Ordering::Relaxed) {
            let mut busy = false;
            let batch: Vec<_> = lock(&pending).drain(..).collect();
            for (kind, body) in batch {
                busy = true;
                match kind {
                    PACKET => {
                        if deliverable(&request, &body) {
                            drop(device.write(&body));
                        }
                    }
                    ROUTES => {
                        let routes: Vec<Route> =
                            serde_json::from_slice(&body).map_err(io::Error::other)?;
                        {
                            let mut table = lock(table);
                            table
                                .check(claim.key, request.address, &routes)
                                .map_err(io::Error::other)?;
                            if let Some(entry) =
                                table.active.iter_mut().find(|a| a.key == claim.key)
                            {
                                entry.routes.clone_from(&routes);
                            }
                        }
                        device.set_routes(&routes).map_err(io::Error::other)?;
                    }
                    _ => return Err(io::Error::other("unexpected helper frame")),
                }
            }
            for _ in 0..64 {
                let len = device.read(&mut buffer).map_err(io::Error::other)?;
                if len == 0 {
                    break;
                }
                busy = true;
                if len <= TUNNEL_MTU {
                    write_frame(&mut stream, PACKET, &buffer[..len])?;
                }
            }
            if !busy {
                std::thread::sleep(IDLE);
            }
        }
        Ok(())
    })();
    done.store(true, Ordering::Relaxed);
    stream.shutdown();
    drop(reader.join());
    drop(device);
    drop(claim);
    result
}

/// Checks that a helper is listening and accepts this user.
pub fn probe(endpoint: &str) -> Result<(), String> {
    let mut stream = ipc::connect(endpoint).map_err(|e| e.to_string())?;
    stream.timeouts(Duration::from_secs(1), Duration::from_secs(1));
    drop(write_frame(&mut stream, PROBE, b""));
    answer(&mut Frames::default(), &mut stream).map(drop)
}

fn answer(frames: &mut Frames, stream: &mut ipc::Stream) -> Result<String, String> {
    let (kind, body) = frames.wait(stream).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&body).into_owned();
    match kind {
        OPENED => Ok(text),
        REFUSED => Err(text),
        _ => Err("unexpected helper reply".into()),
    }
}

/// Client side of one device held by the helper.
pub struct RemoteDevice {
    name: String,
    stream: ipc::Stream,
    inbox: Arc<Mutex<VecDeque<Vec<u8>>>>,
    closed: Arc<AtomicBool>,
}

impl core::fmt::Debug for RemoteDevice {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("RemoteDevice")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl RemoteDevice {
    /// Asks the helper at `endpoint` for a device.
    pub fn open(
        endpoint: &str,
        address: Ipv6Addr,
        routes: Vec<Route>,
        forward: bool,
    ) -> Result<Self, String> {
        let mut stream = ipc::connect(endpoint).map_err(|e| e.to_string())?;
        stream.timeouts(HANDSHAKE, HANDSHAKE);
        let request = OpenRequest {
            version: VERSION,
            address,
            routes,
            forward,
        };
        let body = serde_json::to_vec(&request).map_err(|e| e.to_string())?;
        drop(write_frame(&mut stream, OPEN, &body));
        let mut frames = Frames::default();
        let name = answer(&mut frames, &mut stream)?;
        stream.timeouts(POLL, Duration::from_millis(200));
        let inbox: Arc<Mutex<VecDeque<Vec<u8>>>> = Arc::default();
        let closed = Arc::new(AtomicBool::new(false));
        let (mut reader, queue, gone) = (stream.clone(), Arc::clone(&inbox), Arc::clone(&closed));
        std::thread::Builder::new()
            .name("ql-tun-client".into())
            .spawn(move || {
                'outer: while !gone.load(Ordering::Relaxed) {
                    loop {
                        match frames.next() {
                            Ok(Some((PACKET, packet))) => {
                                let mut queue = lock(&queue);
                                if queue.len() < 1024 {
                                    queue.push_back(packet);
                                }
                            }
                            Ok(None) => break,
                            _ => break 'outer,
                        }
                    }
                    if frames.fill(&mut reader).is_err() {
                        break;
                    }
                }
                gone.store(true, Ordering::Relaxed);
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            name,
            stream,
            inbox,
            closed,
        })
    }
}

impl Device for RemoteDevice {
    fn name(&self) -> &str {
        &self.name
    }

    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, String> {
        let Some(packet) = lock(&self.inbox).pop_front() else {
            return if self.closed.load(Ordering::Relaxed) {
                Err("the tunnel helper closed this device".into())
            } else {
                Ok(0)
            };
        };
        let slot = buffer.get_mut(..packet.len()).ok_or("packet too large")?;
        slot.copy_from_slice(&packet);
        Ok(packet.len())
    }

    fn write(&mut self, packet: &[u8]) -> Result<(), String> {
        write_frame(&mut self.stream, PACKET, packet).map_err(|e| {
            // A partial frame would corrupt the stream.
            self.closed.store(true, Ordering::Relaxed);
            self.stream.shutdown();
            e.to_string()
        })
    }

    fn set_routes(&mut self, routes: &[Route]) -> Result<(), String> {
        let body = serde_json::to_vec(routes).map_err(|e| e.to_string())?;
        write_frame(&mut self.stream, ROUTES, &body).map_err(|e| e.to_string())
    }
}

impl Drop for RemoteDevice {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Relaxed);
        self.stream.shutdown();
    }
}
