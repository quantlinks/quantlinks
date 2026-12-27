// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Make-before-break path change queueing.

use alloc::vec::Vec;

use crate::error::ResilienceError;

/// Path-change phase.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathChangePhase {
    /// Old path active.
    OldActive,
    /// New path prepared and queueing frames.
    NewPrepared,
    /// Switched to new path.
    Switched,
}

/// Make-before-break queue keeping traffic queued for the new path before the
/// old path is torn down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MakeBeforeBreakQueue {
    /// Old path id.
    old_path: u32,
    /// New path id when prepared.
    new_path: Option<u32>,
    /// Current phase.
    phase: PathChangePhase,
    /// Frames queued for the new path.
    queued: Vec<Vec<u8>>,
    /// Maximum queued frames.
    max_queue: usize,
}

impl MakeBeforeBreakQueue {
    /// Creates a queue for an active old path.
    ///
    /// # Errors
    ///
    /// Returns config error for zero queue capacity.
    pub const fn new(old_path: u32, max_queue: usize) -> Result<Self, ResilienceError> {
        if max_queue == 0 {
            return Err(ResilienceError::InvalidConfig(
                "make-before-break queue capacity must be non-zero",
            ));
        }
        Ok(Self {
            old_path,
            new_path: None,
            phase: PathChangePhase::OldActive,
            queued: Vec::new(),
            max_queue,
        })
    }

    /// Returns the old path id.
    #[must_use]
    pub const fn old_path(&self) -> u32 {
        self.old_path
    }

    /// Returns the prepared new path id, if any.
    #[must_use]
    pub const fn new_path(&self) -> Option<u32> {
        self.new_path
    }

    /// Returns the current phase.
    #[must_use]
    pub const fn phase(&self) -> PathChangePhase {
        self.phase
    }

    /// Returns queued frame count.
    #[must_use]
    pub const fn queued_len(&self) -> usize {
        self.queued.len()
    }

    /// Prepares a new path for queueing.
    ///
    /// # Errors
    ///
    /// Returns path-change errors if already prepared/switched or path is same.
    pub fn prepare_new_path(&mut self, new_path: u32) -> Result<(), ResilienceError> {
        if self.phase != PathChangePhase::OldActive {
            return Err(ResilienceError::PathChange(
                "path already prepared or switched",
            ));
        }
        if new_path == self.old_path {
            return Err(ResilienceError::PathChange(
                "new path must differ from old path",
            ));
        }
        self.new_path = Some(new_path);
        self.phase = PathChangePhase::NewPrepared;
        Ok(())
    }

    /// Queues a frame for the prepared new path.
    ///
    /// # Errors
    ///
    /// Returns path-change errors before prepare, after switch, or when full.
    pub fn queue_frame(&mut self, frame: Vec<u8>) -> Result<(), ResilienceError> {
        if self.phase != PathChangePhase::NewPrepared {
            return Err(ResilienceError::PathChange(
                "frames can only queue after new path prepare",
            ));
        }
        if self.queued.len() >= self.max_queue {
            return Err(ResilienceError::PathChange("make-before-break queue full"));
        }
        self.queued.push(frame);
        Ok(())
    }

    /// Switches to the new path and returns queued frames in order.
    ///
    /// # Errors
    ///
    /// Returns path-change error if new path was not prepared.
    pub fn switch(&mut self) -> Result<Vec<Vec<u8>>, ResilienceError> {
        if self.phase != PathChangePhase::NewPrepared {
            return Err(ResilienceError::PathChange(
                "switch requires a prepared new path",
            ));
        }
        self.phase = PathChangePhase::Switched;
        Ok(core::mem::take(&mut self.queued))
    }
}
