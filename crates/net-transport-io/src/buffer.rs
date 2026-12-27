// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Shared fixed-size buffer pool primitives for packet workers.

use alloc::sync::Arc;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

use crate::error::IoError;

/// Buffer pool allocation counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BufferPoolStats {
    /// Buffers allocated from the heap.
    pub allocated: u64,
    /// Buffers reused from the pool.
    pub reused: u64,
    /// Buffers currently checked out.
    pub checked_out: u64,
    /// Buffers currently retained by the pool.
    pub pooled: usize,
}

/// Shared buffer pool state guarded by a mutex and atomic counters.
#[derive(Debug)]
struct PoolInner {
    /// Fixed size of each buffer in bytes.
    buffer_size: usize,
    /// Maximum number of buffers retained for reuse.
    max_buffers: usize,
    /// Idle buffers ready for reuse.
    buffers: Mutex<Vec<Vec<u8>>>,
    /// Heap allocations performed.
    allocated: AtomicU64,
    /// Reuse hits from the pool.
    reused: AtomicU64,
    /// Buffers currently checked out by callers.
    checked_out: AtomicU64,
}

/// Cloneable fixed-size buffer pool safe to share across worker threads.
#[derive(Debug, Clone)]
pub struct BufferPool {
    /// Shared pool state.
    inner: Arc<PoolInner>,
}

impl BufferPool {
    /// Creates a pool of fixed-size buffers.
    ///
    /// # Errors
    ///
    /// Returns [`IoError::InvalidConfig`] when the buffer size or capacity is zero.
    pub fn new(buffer_size: usize, max_buffers: usize) -> Result<Self, IoError> {
        if buffer_size == 0 || max_buffers == 0 {
            return Err(IoError::InvalidConfig(
                "buffer pool size and capacity must be non-zero",
            ));
        }
        Ok(Self {
            inner: Arc::new(PoolInner {
                buffer_size,
                max_buffers,
                buffers: Mutex::new(Vec::with_capacity(max_buffers)),
                allocated: AtomicU64::new(0),
                reused: AtomicU64::new(0),
                checked_out: AtomicU64::new(0),
            }),
        })
    }

    /// Returns the fixed size of every buffer in bytes.
    #[must_use]
    pub fn buffer_size(&self) -> usize {
        self.inner.buffer_size
    }

    /// Acquires a zeroed buffer, reusing a pooled allocation when available.
    #[must_use]
    pub fn acquire(&self) -> PooledBuffer {
        let maybe_reused = {
            let mut guard = lock_or_recover(&self.inner.buffers);
            guard.pop()
        };
        let data = maybe_reused.map_or_else(
            || {
                self.inner.allocated.fetch_add(1, Ordering::Relaxed);
                // `vec!` already zero-initializes freshly allocated storage.
                vec![0_u8; self.inner.buffer_size]
            },
            |mut buffer| {
                self.inner.reused.fetch_add(1, Ordering::Relaxed);
                buffer.fill(0);
                buffer
            },
        );
        let checked = self.inner.checked_out.fetch_add(1, Ordering::Relaxed);
        debug_assert!(checked < u64::MAX);
        PooledBuffer {
            pool: Arc::clone(&self.inner),
            data,
        }
    }

    /// Returns current allocation and reuse counters.
    #[must_use]
    pub fn stats(&self) -> BufferPoolStats {
        let pooled = lock_or_recover(&self.inner.buffers).len();
        BufferPoolStats {
            allocated: self.inner.allocated.load(Ordering::Relaxed),
            reused: self.inner.reused.load(Ordering::Relaxed),
            checked_out: self.inner.checked_out.load(Ordering::Relaxed),
            pooled,
        }
    }
}

/// Locks a mutex, recovering the guard if another thread panicked.
fn lock_or_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// A checked-out fixed-size buffer that returns to its pool on drop.
#[derive(Debug)]
pub struct PooledBuffer {
    /// Pool that owns this allocation.
    pool: Arc<PoolInner>,
    /// Fixed-size buffer bytes.
    data: Vec<u8>,
}

impl PooledBuffer {
    /// Returns the immutable buffer contents.
    #[must_use]
    pub fn as_slice(&self) -> &[u8] {
        &self.data
    }

    /// Returns the mutable buffer contents.
    pub fn as_mut_slice(&mut self) -> &mut [u8] {
        &mut self.data
    }

    /// Returns the fixed buffer length.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.data.len()
    }

    /// Returns whether the buffer is empty (only possible if constructed unusually).
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
}

impl AsRef<[u8]> for PooledBuffer {
    fn as_ref(&self) -> &[u8] {
        &self.data
    }
}

impl AsMut<[u8]> for PooledBuffer {
    fn as_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }
}

impl Drop for PooledBuffer {
    fn drop(&mut self) {
        self.pool.checked_out.fetch_sub(1, Ordering::Relaxed);
        let mut guard = match self.pool.buffers.try_lock() {
            Ok(guard) => guard,
            Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return,
        };
        if guard.len() < self.pool.max_buffers {
            let data = core::mem::take(&mut self.data);
            guard.push(data);
        }
    }
}
