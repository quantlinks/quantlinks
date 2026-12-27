// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Hot-plug/failure tracker for air-interface drivers.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use crate::driver::{DriverStatus, InterfaceKind};
use crate::error::IfaceError;

/// Stable hot-plug interface identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DriverId(u16);

impl DriverId {
    /// Creates a driver id.
    #[must_use]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    /// Returns the raw driver id.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }
}

/// Tracked interface record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterfaceRecord {
    /// Interface id.
    pub id: DriverId,
    /// Interface kind.
    pub kind: InterfaceKind,
    /// Current status.
    pub status: DriverStatus,
}

/// Hot-plug/failure event kind.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotplugEventKind {
    /// Interface attached.
    Attached,
    /// Interface detached.
    Detached,
    /// Interface failed.
    Failed(&'static str),
}

/// Hot-plug event with virtual timestamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HotplugEvent {
    /// Interface id.
    pub id: DriverId,
    /// Interface kind.
    pub kind: InterfaceKind,
    /// Event kind.
    pub event: HotplugEventKind,
    /// Virtual time in milliseconds.
    pub at_ms: u64,
}

/// Deterministic hot-plug/failure tracker.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HotplugTracker {
    /// Next id.
    next_id: u16,
    /// Tracked interfaces.
    interfaces: BTreeMap<DriverId, InterfaceRecord>,
    /// Pending events.
    events: Vec<HotplugEvent>,
}

impl HotplugTracker {
    /// Creates an empty tracker.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            next_id: 1,
            interfaces: BTreeMap::new(),
            events: Vec::new(),
        }
    }

    /// Attaches a new interface and returns its id.
    ///
    /// # Errors
    ///
    /// Returns [`IfaceError::Hotplug`] if the id space is exhausted.
    pub fn attach(&mut self, kind: InterfaceKind, at_ms: u64) -> Result<DriverId, IfaceError> {
        let id = DriverId::new(self.next_id);
        let next = self
            .next_id
            .checked_add(1)
            .ok_or(IfaceError::Hotplug("hotplug id space exhausted"))?;
        self.next_id = next;
        let _previous = self.interfaces.insert(
            id,
            InterfaceRecord {
                id,
                kind,
                status: DriverStatus::Attached,
            },
        );
        self.events.push(HotplugEvent {
            id,
            kind,
            event: HotplugEventKind::Attached,
            at_ms,
        });
        Ok(id)
    }

    /// Detaches an attached interface.
    ///
    /// # Errors
    ///
    /// Returns [`IfaceError::Hotplug`] for unknown interfaces.
    pub fn detach(&mut self, id: DriverId, at_ms: u64) -> Result<(), IfaceError> {
        let record = self
            .interfaces
            .get_mut(&id)
            .ok_or(IfaceError::Hotplug("unknown interface id"))?;
        record.status = DriverStatus::Detached;
        let kind = record.kind;
        self.events.push(HotplugEvent {
            id,
            kind,
            event: HotplugEventKind::Detached,
            at_ms,
        });
        Ok(())
    }

    /// Reports a failure for an interface.
    ///
    /// # Errors
    ///
    /// Returns [`IfaceError::Hotplug`] for unknown interfaces.
    pub fn report_failure(
        &mut self,
        id: DriverId,
        reason: &'static str,
        at_ms: u64,
    ) -> Result<(), IfaceError> {
        let record = self
            .interfaces
            .get_mut(&id)
            .ok_or(IfaceError::Hotplug("unknown interface id"))?;
        record.status = DriverStatus::Failed(reason);
        let kind = record.kind;
        self.events.push(HotplugEvent {
            id,
            kind,
            event: HotplugEventKind::Failed(reason),
            at_ms,
        });
        Ok(())
    }

    /// Returns the status of an interface.
    #[must_use]
    pub fn status(&self, id: DriverId) -> Option<DriverStatus> {
        self.interfaces.get(&id).map(|record| record.status)
    }

    /// Returns the number of tracked interfaces.
    #[must_use]
    pub fn interface_count(&self) -> usize {
        self.interfaces.len()
    }

    /// Drains pending hot-plug events.
    pub fn poll_events(&mut self) -> Vec<HotplugEvent> {
        core::mem::take(&mut self.events)
    }
}
