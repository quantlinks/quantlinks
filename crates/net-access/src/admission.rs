// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Admission limits and work budgets applied before a peer authenticates.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::integer_division,
    clippy::redundant_pub_crate,
    reason = "counters are bounded by validated admission limits"
)]

use core::net::{IpAddr, Ipv6Addr};
use core::time::Duration;
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::channel::monotonic_now;
use crate::error::AccessError;

/// Largest frame accepted from a peer that has not authenticated.
pub const MAX_HANDSHAKE_FRAME: usize = 128 * 1024;
/// Largest post-admission polling frame on a pairing channel.
pub const MAX_POLL_FRAME: usize = 1024;
/// IPv6 prefix length treated as one source.
pub const IPV6_PREFIX: u8 = 64;
const MAX_TRACKED: usize = 4096;

/// One step of a recorded admission sequence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "step", rename_all = "kebab-case", deny_unknown_fields)]
pub enum AdmissionStep {
    /// A handshake arrives and asks for `purpose`.
    Arrive {
        /// Peer address.
        from: IpAddr,
        /// Milliseconds.
        at: u64,
        /// Requested purpose.
        purpose: Purpose,
        /// Whether the handshake then completes.
        complete: bool,
    },
    /// An admitted connection, counted from zero in arrival order, ends.
    Leave {
        /// Which connection.
        index: usize,
    },
    /// Signature work is charged.
    Spend {
        /// Milliseconds.
        at: u64,
        /// Operations.
        count: u32,
    },
}

/// Replays a recorded admission sequence.
///
/// # Errors
///
/// Rejects invalid limits and departures of unknown connections.
pub fn replay(
    limits: AdmissionLimits,
    steps: &[AdmissionStep],
) -> Result<Vec<Option<Refusal>>, AccessError> {
    limits.validate()?;
    let mut table = AdmissionTable::new(limits);
    let mut live = Vec::new();
    let mut out = Vec::new();
    for step in steps {
        out.push(match *step {
            AdmissionStep::Arrive {
                from,
                at,
                purpose,
                complete,
            } => {
                let outcome = table.begin(from, at).and_then(|()| {
                    table.assign(from, purpose).inspect_err(|_| {
                        table.end(from, true, Purpose::Control);
                    })?;
                    if complete {
                        table.established(source_of(from), purpose);
                    }
                    live.push(Some((from, !complete, purpose)));
                    Ok(())
                });
                outcome.err()
            }
            AdmissionStep::Leave { index } => {
                let (from, pending, purpose) = live
                    .get_mut(index)
                    .and_then(Option::take)
                    .ok_or_else(|| AccessError::Invalid("no such connection".into()))?;
                table.end(from, pending, purpose);
                None
            }
            AdmissionStep::Spend { at, count } => table.spend(count, at).err(),
        });
    }
    Ok(out)
}

/// Limits one listener enforces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct AdmissionLimits {
    /// Connections in total.
    pub connections: u32,
    /// Connections only control sessions may take.
    pub reserved_control: u32,
    /// Pairing connections in total.
    pub pairing: u32,
    /// Connections from one source.
    pub per_source: u32,
    /// Connections of one source only control sessions may take.
    pub reserved_per_source: u32,
    /// Unfinished handshakes in total.
    pub handshakes: u32,
    /// Unfinished handshakes from one source.
    pub handshakes_per_source: u32,
    /// Signature operations running at once.
    pub signature_workers: u32,
    /// Handshakes admitted per second.
    pub handshake_rate: u32,
    /// Handshakes admitted per second from one source.
    pub handshake_rate_per_source: u32,
    /// Pre-authentication signature operations per second.
    pub signature_rate: u32,
    /// Burst allowance in seconds of each rate.
    pub burst_secs: u32,
    /// Time for the whole handshake, from first packet to admission.
    pub handshake_millis: u64,
}

impl Default for AdmissionLimits {
    fn default() -> Self {
        Self {
            connections: 192,
            reserved_control: 48,
            pairing: 8,
            per_source: 64,
            reserved_per_source: 16,
            handshakes: 32,
            handshakes_per_source: 12,
            signature_workers: 4,
            handshake_rate: 128,
            handshake_rate_per_source: 48,
            signature_rate: 512,
            burst_secs: 2,
            handshake_millis: 10_000,
        }
    }
}

impl AdmissionLimits {
    /// Limits for a local listener, whose peers share one source.
    #[must_use]
    pub fn local() -> Self {
        Self {
            connections: 128,
            reserved_control: 32,
            pairing: 0,
            per_source: 128,
            reserved_per_source: 32,
            handshakes: 32,
            handshakes_per_source: 32,
            handshake_rate: 256,
            handshake_rate_per_source: 256,
            signature_rate: 1024,
            ..Self::default()
        }
    }

    /// Rejects limits that would refuse everything or reserve nothing.
    pub fn validate(&self) -> Result<(), AccessError> {
        let sound = self.connections <= 4096
            && (1..self.connections).contains(&self.reserved_control)
            && (1..=self.connections).contains(&self.per_source)
            && (1..self.per_source).contains(&self.reserved_per_source)
            && self.pairing < self.connections - self.reserved_control
            && self.handshakes > 0
            && (1..=self.handshakes).contains(&self.handshakes_per_source)
            && (1..=64).contains(&self.signature_workers)
            && self.handshake_rate > 0
            && self.handshake_rate_per_source > 0
            && self.signature_rate > 0
            && (1..=60).contains(&self.burst_secs)
            && (100..=60_000).contains(&self.handshake_millis);
        if sound {
            Ok(())
        } else {
            Err(AccessError::Invalid("invalid admission limits".into()))
        }
    }

    /// Time allowed for one whole handshake.
    #[must_use]
    pub const fn deadline(&self) -> Duration {
        Duration::from_millis(self.handshake_millis)
    }
}

/// A quarter of handshake capacity is kept for control sessions.
const fn data_handshakes(total: u32) -> u32 {
    match total {
        0 | 1 => total,
        2..=7 => total - 1,
        _ => total - total / 4,
    }
}

/// The unit limits apply to: one IPv4 address or one IPv6 /64.
#[must_use]
pub fn source_of(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(v6) => IpAddr::V6(Ipv6Addr::from_bits(v6.to_bits() & (u128::MAX << 64))),
        v4 @ IpAddr::V4(_) => v4,
    }
}

/// What a connection is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum Purpose {
    /// Control session.
    Control,
    /// Transfer or stream.
    Data,
    /// Pairing.
    Pairing,
}

/// Why admission was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum Refusal {
    /// The listener or source is full.
    Full,
    /// Too many handshakes are unfinished.
    Busy,
    /// Only capacity reserved for control remains.
    Reserved,
    /// A rate budget is spent.
    Budget,
}

/// Token bucket measured in thousandths of an operation.
#[derive(Debug, Clone, Copy)]
struct Bucket {
    milli: u64,
    at: u64,
}

impl Bucket {
    fn capacity(rate: u32, burst: u32) -> u64 {
        u64::from(rate) * u64::from(burst) * 1000
    }

    fn full(rate: u32, burst: u32, now: u64) -> Self {
        Self {
            milli: Self::capacity(rate, burst),
            at: now,
        }
    }

    fn refill(&mut self, rate: u32, burst: u32, now: u64) {
        let gained = now.saturating_sub(self.at).saturating_mul(u64::from(rate));
        self.milli = self
            .milli
            .saturating_add(gained)
            .min(Self::capacity(rate, burst));
        self.at = self.at.max(now);
    }

    fn take(&mut self, rate: u32, burst: u32, now: u64, count: u64) -> bool {
        self.refill(rate, burst, now);
        let Some(left) = self.milli.checked_sub(count * 1000) else {
            return false;
        };
        self.milli = left;
        true
    }
}

#[derive(Debug, Clone, Copy)]
struct Source {
    connections: u32,
    data: u32,
    handshakes: u32,
    pending_data: u32,
    budget: Bucket,
}

/// Counts observed on one listener.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AdmissionStats {
    /// Connections held now.
    pub connections: u32,
    /// Connections other than control held now.
    pub data: u32,
    /// Unfinished handshakes now.
    pub handshakes: u32,
    /// Connections refused since the listener started.
    pub refused: u64,
    /// Stateless retries sent since the listener started.
    pub retries: u64,
}

/// Time-injected admission state for one listener.
#[derive(Debug)]
pub struct AdmissionTable {
    limits: AdmissionLimits,
    sources: HashMap<IpAddr, Source>,
    shared: Bucket,
    signatures: Bucket,
    pairing: u32,
    pending_data: u32,
    stats: AdmissionStats,
}

impl AdmissionTable {
    /// An empty table.
    #[must_use]
    pub fn new(limits: AdmissionLimits) -> Self {
        Self {
            sources: HashMap::new(),
            shared: Bucket::full(limits.handshake_rate, limits.burst_secs, 0),
            signatures: Bucket::full(limits.signature_rate, limits.burst_secs, 0),
            limits,
            pairing: 0,
            pending_data: 0,
            stats: AdmissionStats::default(),
        }
    }

    /// Current counts.
    #[must_use]
    pub const fn stats(&self) -> AdmissionStats {
        self.stats
    }

    fn counted(&mut self, outcome: Result<(), Refusal>) -> Result<(), Refusal> {
        if outcome.is_err() {
            self.stats.refused = self.stats.refused.saturating_add(1);
        }
        outcome
    }

    /// Admits a new handshake from `address` at `now` milliseconds.
    pub fn begin(&mut self, address: IpAddr, now: u64) -> Result<(), Refusal> {
        let outcome = self.try_begin(source_of(address), now);
        self.counted(outcome)
    }

    fn try_begin(&mut self, key: IpAddr, now: u64) -> Result<(), Refusal> {
        let limits = self.limits;
        if self.stats.connections >= limits.connections {
            return Err(Refusal::Full);
        }
        if self.stats.handshakes >= limits.handshakes {
            return Err(Refusal::Busy);
        }
        let (rate, burst) = (limits.handshake_rate_per_source, limits.burst_secs);
        if self.sources.len() >= MAX_TRACKED && !self.sources.contains_key(&key) {
            self.sources.retain(|_, source| {
                source.budget.refill(rate, burst, now);
                source.connections > 0 || source.budget.milli < Bucket::capacity(rate, burst)
            });
            if self.sources.len() >= MAX_TRACKED {
                return Err(Refusal::Budget);
            }
        }
        let mut source = self.sources.get(&key).copied().unwrap_or_else(|| Source {
            connections: 0,
            data: 0,
            handshakes: 0,
            pending_data: 0,
            budget: Bucket::full(rate, burst, now),
        });
        if source.connections >= limits.per_source {
            return Err(Refusal::Full);
        }
        if source.handshakes >= limits.handshakes_per_source {
            return Err(Refusal::Busy);
        }
        let mut shared = self.shared;
        if !source.budget.take(rate, burst, now, 1)
            || !shared.take(limits.handshake_rate, burst, now, 1)
        {
            return Err(Refusal::Budget);
        }
        self.shared = shared;
        source.connections += 1;
        source.handshakes += 1;
        self.sources.insert(key, source);
        self.stats.connections += 1;
        self.stats.handshakes += 1;
        Ok(())
    }

    /// Assigns an unfinished handshake its purpose.
    pub fn assign(&mut self, address: IpAddr, purpose: Purpose) -> Result<(), Refusal> {
        let outcome = self.try_assign(source_of(address), purpose);
        self.counted(outcome)
    }

    fn try_assign(&mut self, key: IpAddr, purpose: Purpose) -> Result<(), Refusal> {
        let limits = self.limits;
        let Some(source) = self
            .sources
            .get_mut(&key)
            .filter(|s| s.connections > s.data)
        else {
            return Err(Refusal::Full);
        };
        if purpose == Purpose::Control {
            return Ok(());
        }
        if self.stats.data >= limits.connections.saturating_sub(limits.reserved_control)
            || source.data >= limits.per_source.saturating_sub(limits.reserved_per_source)
            || self.pending_data >= data_handshakes(limits.handshakes)
            || source.pending_data >= data_handshakes(limits.handshakes_per_source)
            || (purpose == Purpose::Pairing && self.pairing >= limits.pairing)
        {
            return Err(Refusal::Reserved);
        }
        source.data += 1;
        source.pending_data += 1;
        self.pending_data += 1;
        self.stats.data += 1;
        if purpose == Purpose::Pairing {
            self.pairing += 1;
        }
        Ok(())
    }

    /// Spends budget for pre-authentication signature work.
    pub fn spend(&mut self, count: u32, now: u64) -> Result<(), Refusal> {
        if count == 0 || count > 64 {
            return self.counted(Err(Refusal::Budget));
        }
        let spent = self.signatures.take(
            self.limits.signature_rate,
            self.limits.burst_secs,
            now,
            u64::from(count),
        );
        self.counted(if spent { Ok(()) } else { Err(Refusal::Budget) })
    }

    fn established(&mut self, key: IpAddr, purpose: Purpose) {
        if let Some(source) = self.sources.get_mut(&key) {
            if purpose != Purpose::Control {
                source.pending_data = source.pending_data.saturating_sub(1);
                self.pending_data = self.pending_data.saturating_sub(1);
            }
            source.handshakes -= 1;
            self.stats.handshakes -= 1;
        }
    }

    /// Releases a connection returned by [`Self::begin`].
    fn end(&mut self, address: IpAddr, pending: bool, purpose: Purpose) {
        let key = source_of(address);
        if self.sources.get(&key).is_none_or(|s| s.connections == 0) {
            return;
        }
        if pending {
            self.established(key, purpose);
        }
        self.stats.connections -= 1;
        let limits = self.limits;
        if let Some(source) = self.sources.get_mut(&key) {
            source.connections -= 1;
            if purpose != Purpose::Control {
                source.data = source.data.saturating_sub(1);
                self.stats.data = self.stats.data.saturating_sub(1);
            }
            if purpose == Purpose::Pairing {
                self.pairing = self.pairing.saturating_sub(1);
            }
            if source.connections == 0
                && source.budget.milli
                    == Bucket::capacity(limits.handshake_rate_per_source, limits.burst_secs)
            {
                self.sources.remove(&key);
            }
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Shared admission state of a running listener.
#[derive(Debug)]
pub(crate) struct Admission {
    limits: AdmissionLimits,
    table: Mutex<AdmissionTable>,
    workers: Mutex<u32>,
    freed: Condvar,
    started: Instant,
}

fn refused(reason: Refusal) -> AccessError {
    AccessError::Transport(format!("admission refused: {reason:?}"))
}

impl Admission {
    pub(crate) fn new(limits: AdmissionLimits) -> Result<Arc<Self>, AccessError> {
        limits.validate()?;
        Ok(Arc::new(Self {
            limits,
            table: Mutex::new(AdmissionTable::new(limits)),
            workers: Mutex::new(0),
            freed: Condvar::new(),
            started: monotonic_now(),
        }))
    }

    fn now(&self) -> u64 {
        u64::try_from(
            monotonic_now()
                .saturating_duration_since(self.started)
                .as_millis(),
        )
        .unwrap_or(u64::MAX)
    }

    pub(crate) fn stats(&self) -> AdmissionStats {
        lock(&self.table).stats()
    }

    pub(crate) fn retried(&self) {
        let mut table = lock(&self.table);
        table.stats.retries = table.stats.retries.saturating_add(1);
    }

    pub(crate) fn begin(self: &Arc<Self>, address: IpAddr) -> Result<Permit, Refusal> {
        let now = self.now();
        lock(&self.table).begin(address, now)?;
        Ok(Permit(Mutex::new(Held {
            admission: Arc::clone(self),
            key: source_of(address),
            pending: true,
            purpose: Purpose::Control,
            deadline: monotonic_now() + self.limits.deadline(),
        })))
    }

    fn work<T>(
        &self,
        count: u32,
        work: impl FnOnce() -> Result<T, AccessError>,
    ) -> Result<T, AccessError> {
        let now = self.now();
        lock(&self.table).spend(count, now).map_err(refused)?;
        let limit = self.limits.signature_workers;
        let mut workers = self
            .freed
            .wait_timeout_while(lock(&self.workers), self.limits.deadline(), |used| {
                *used >= limit
            })
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .0;
        if *workers >= limit {
            return Err(refused(Refusal::Busy));
        }
        *workers += 1;
        drop(workers);
        let _slot = Slot(self);
        work()
    }
}

struct Slot<'a>(&'a Admission);

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        *lock(&self.0.workers) -= 1;
        self.0.freed.notify_one();
    }
}

struct Held {
    admission: Arc<Admission>,
    key: IpAddr,
    pending: bool,
    purpose: Purpose,
    deadline: Instant,
}

impl Drop for Held {
    fn drop(&mut self) {
        lock(&self.admission.table).end(self.key, self.pending, self.purpose);
    }
}

/// One admitted connection; dropping it returns its capacity.
pub(crate) struct Permit(Mutex<Held>);

impl Permit {
    pub(crate) fn deadline(&self) -> Instant {
        lock(&self.0).deadline
    }

    pub(crate) fn assign(&self, purpose: Purpose) -> Result<(), AccessError> {
        let mut held = lock(&self.0);
        lock(&held.admission.table)
            .assign(held.key, purpose)
            .map_err(refused)?;
        held.purpose = purpose;
        Ok(())
    }

    pub(crate) fn work<T>(
        &self,
        count: u32,
        work: impl FnOnce() -> Result<T, AccessError>,
    ) -> Result<T, AccessError> {
        let admission = {
            let held = lock(&self.0);
            if !held.pending {
                drop(held);
                return work();
            }
            if monotonic_now() >= held.deadline {
                return Err(AccessError::Transport("handshake deadline passed".into()));
            }
            Arc::clone(&held.admission)
        };
        admission.work(count, work)
    }

    pub(crate) fn established(&self) -> Result<(), AccessError> {
        let mut held = lock(&self.0);
        if held.pending && monotonic_now() >= held.deadline {
            return Err(AccessError::Transport("handshake deadline passed".into()));
        }
        if held.pending {
            held.pending = false;
            lock(&held.admission.table).established(held.key, held.purpose);
        }
        Ok(())
    }
}

pub(crate) fn fuzz(data: &[u8]) {
    let mut table = AdmissionTable::new(AdmissionLimits {
        connections: 8,
        reserved_control: 2,
        pairing: 1,
        per_source: 4,
        reserved_per_source: 1,
        handshakes: 3,
        handshakes_per_source: 2,
        handshake_rate: 4,
        handshake_rate_per_source: 2,
        signature_rate: 4,
        burst_secs: 1,
        ..AdmissionLimits::default()
    });
    let mut live: Vec<(IpAddr, Purpose)> = Vec::new();
    let mut now = 0_u64;
    for step in data.iter().copied().take(4096) {
        let address = IpAddr::from([10, 0, 0, step >> 5]);
        let purpose = match (step >> 3) & 1 {
            0 => Purpose::Data,
            _ => Purpose::Pairing,
        };
        now += u64::from(step >> 4) * 20;
        match step & 3 {
            0 => {
                if table.begin(address, now).is_ok() {
                    let purpose = if table.assign(address, purpose).is_ok() {
                        purpose
                    } else {
                        Purpose::Control
                    };
                    live.push((address, purpose));
                }
            }
            1 => {
                if let Some((address, purpose)) = live.pop() {
                    table.end(address, true, purpose);
                }
            }
            2 => {
                table.spend(1, now).ok();
            }
            _ => {
                let stats = table.stats();
                assert!(stats.connections <= 8 && stats.data <= 6 && stats.handshakes <= 3);
            }
        }
    }
    if let Ok(limits) = serde_json::from_slice::<AdmissionLimits>(data) {
        drop(limits.validate());
    }
}
