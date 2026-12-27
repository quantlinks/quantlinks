// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Synchronous multi-queue worker hooks backed by shared buffer pools.

use std::sync::mpsc;

use crate::buffer::BufferPool;
use crate::error::IoError;

/// Per-worker execution context supplied to synchronous jobs.
#[derive(Debug)]
pub struct WorkerContext {
    /// Zero-based worker slot index.
    pub worker_index: usize,
    /// Shared fixed-size buffer pool clone for this worker.
    pub buffers: BufferPool,
}

/// Type-erased synchronous job dispatched to a worker slot.
type WorkerJob = Box<dyn FnOnce(&mut WorkerContext) + Send + 'static>;

/// Fixed-size pool of dedicated OS worker threads for multi-queue I/O hooks.
#[derive(Debug)]
pub struct WorkerPool {
    /// One command channel per isolated worker thread.
    senders: Vec<mpsc::Sender<WorkerJob>>,
    /// Buffer pool cloned into each worker context.
    buffers: BufferPool,
}

impl WorkerPool {
    /// Spawns `worker_count` isolated worker threads with a shared buffer pool.
    ///
    /// # Errors
    ///
    /// Returns configuration errors for zero workers or zero buffers, or OS
    /// thread spawn errors.
    pub fn new(
        worker_count: usize,
        buffer_size: usize,
        buffers_per_worker: usize,
    ) -> Result<Self, IoError> {
        if worker_count == 0 {
            return Err(IoError::InvalidConfig("worker count must be non-zero"));
        }
        if buffer_size == 0 || buffers_per_worker == 0 {
            return Err(IoError::InvalidConfig(
                "worker buffer size and count must be non-zero",
            ));
        }
        let buffers = BufferPool::new(buffer_size, buffers_per_worker)?;
        let mut senders = Vec::with_capacity(worker_count);
        for index in 0..worker_count {
            let (sender, receiver) = mpsc::channel::<WorkerJob>();
            let worker_buffers = buffers.clone();
            let spawn_result = std::thread::Builder::new()
                .name(format!("quantlinks-io-{index}"))
                .spawn(move || {
                    let mut context = WorkerContext {
                        worker_index: index,
                        buffers: worker_buffers,
                    };
                    for job in receiver {
                        job(&mut context);
                    }
                });
            if let Err(error) = spawn_result {
                return Err(IoError::Io(error));
            }
            senders.push(sender);
        }
        Ok(Self { senders, buffers })
    }

    /// Returns the number of isolated worker threads.
    #[must_use]
    pub fn worker_count(&self) -> usize {
        self.senders.len()
    }

    /// Returns a clone of the shared buffer pool.
    #[must_use]
    pub fn buffer_pool(&self) -> BufferPool {
        self.buffers.clone()
    }

    /// Dispatches a synchronous job to a specific worker slot.
    ///
    /// # Errors
    ///
    /// Returns [`IoError::WorkerUnavailable`] for an out-of-range slot or
    /// [`IoError::ChannelClosed`] when the worker thread exited.
    pub fn spawn_on(
        &self,
        worker_index: usize,
        job: impl FnOnce(&mut WorkerContext) + Send + 'static,
    ) -> Result<(), IoError> {
        let Some(sender) = self.senders.get(worker_index) else {
            return Err(IoError::WorkerUnavailable(worker_index));
        };
        sender
            .send(Box::new(job))
            .map_err(|_| IoError::ChannelClosed)
    }
}
