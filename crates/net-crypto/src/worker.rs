// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Bounded worker pool for CPU-heavy signature operations.

extern crate alloc;

use alloc::collections::VecDeque;
use alloc::sync::Arc;
use core::any::Any;
use core::fmt;
use core::panic::AssertUnwindSafe;
use std::panic::catch_unwind;
use std::sync::mpsc;
use std::sync::{Condvar, Mutex};
use std::thread::{self, JoinHandle};

use crate::error::Error;
use crate::provider::{AwsLcProvider, Provider, Signature, SigningKey, VerifyingKey};
use crate::suite::Suite;

/// A queued unit of work.
type Job = Box<dyn FnOnce() + Send + 'static>;
/// Result type sent through oneshot channels, including panic payloads.
type TaskResult<T> = Result<T, Box<dyn Any + Send + 'static>>;

/// Shared queue state for the bounded worker pool.
struct QueueState {
    /// Pending jobs in FIFO order.
    jobs: VecDeque<Job>,
    /// Whether the pool is shutting down.
    closed: bool,
}

/// Shared state and condition variables.
struct SharedQueue {
    /// Queue state behind a mutex.
    state: Mutex<QueueState>,
    /// Signalled when a job becomes available or the pool closes.
    not_empty: Condvar,
    /// Signalled when queue capacity becomes available.
    not_full: Condvar,
}

impl SharedQueue {
    /// Locks the queue, recovering from poison.
    fn lock(&self) -> std::sync::MutexGuard<'_, QueueState> {
        match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

/// Worker loop consuming jobs from a shared bounded queue.
fn worker_loop(shared: &Arc<SharedQueue>) {
    loop {
        let next_job = {
            let mut state = shared.lock();
            loop {
                if let Some(job) = state.jobs.pop_front() {
                    shared.not_full.notify_one();
                    break Some(job);
                }
                if state.closed {
                    break None;
                }
                state = match shared.not_empty.wait(state) {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
            }
        };
        match next_job {
            Some(job) => {
                drop(catch_unwind(AssertUnwindSafe(job)));
            }
            None => return,
        }
    }
}

/// Bounded pool of worker threads for ML-DSA signing and verification.
///
/// The queue length is bounded; submitters block when full, providing
/// backpressure to network reactors. Dropping the pool drains workers.
pub struct SigningPool {
    /// Shared queue.
    shared: Arc<SharedQueue>,
    /// Worker join handles.
    workers: Vec<JoinHandle<()>>,
    /// Configured worker count.
    worker_count: usize,
    /// Configured queue capacity.
    queue_capacity: usize,
}

impl fmt::Debug for SigningPool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SigningPool")
            .field("shared", &"<shared queue>")
            .field("workers", &self.workers.len())
            .field("worker_count", &self.worker_count)
            .field("queue_capacity", &self.queue_capacity)
            .finish()
    }
}

impl SigningPool {
    /// Creates a pool with `worker_count` threads and a bounded queue of
    /// `queue_capacity` jobs.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidWorkerPool`] if either value is zero, or
    /// [`Error::WorkerPoolClosed`] if a worker thread cannot be spawned.
    pub fn new(worker_count: usize, queue_capacity: usize) -> Result<Self, Error> {
        if worker_count == 0 {
            return Err(Error::InvalidWorkerPool("worker count must be non-zero"));
        }
        if queue_capacity == 0 {
            return Err(Error::InvalidWorkerPool("queue capacity must be non-zero"));
        }
        let shared = Arc::new(SharedQueue {
            state: Mutex::new(QueueState {
                jobs: VecDeque::with_capacity(queue_capacity),
                closed: false,
            }),
            not_empty: Condvar::new(),
            not_full: Condvar::new(),
        });
        let mut workers = Vec::with_capacity(worker_count);
        for index in 0..worker_count {
            let shared_clone = Arc::clone(&shared);
            let builder = thread::Builder::new().name(format!("net-crypto-signer-{index}"));
            if let Ok(handle) = builder.spawn(move || worker_loop(&shared_clone)) {
                workers.push(handle);
            } else {
                shutdown_workers(&shared, &mut workers);
                return Err(Error::WorkerPoolClosed);
            }
        }
        Ok(Self {
            shared,
            workers,
            worker_count,
            queue_capacity,
        })
    }

    /// Returns the configured number of workers.
    #[must_use]
    pub const fn worker_count(&self) -> usize {
        self.worker_count
    }

    /// Returns the configured queue capacity.
    #[must_use]
    pub const fn queue_capacity(&self) -> usize {
        self.queue_capacity
    }

    /// Submits a closure to the pool and blocks until it completes.
    ///
    /// Blocks if the queue is full, providing backpressure.
    ///
    /// # Errors
    ///
    /// Returns [`Error::WorkerPoolClosed`] if the pool is closed, the job
    /// panics, or the result channel is dropped.
    pub fn submit<F, T>(&self, task: F) -> Result<T, Error>
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send + 'static,
    {
        let (sender, receiver) = mpsc::sync_channel::<Box<dyn Any + Send>>(1);
        let job: Job = Box::new(move || {
            let result: TaskResult<T> = catch_unwind(AssertUnwindSafe(task));
            let boxed: Box<dyn Any + Send> = Box::new(result);
            drop(sender.send(boxed));
        });
        {
            let mut state = self.shared.lock();
            while state.jobs.len() >= self.queue_capacity && !state.closed {
                state = match self.shared.not_full.wait(state) {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
            }
            if state.closed {
                return Err(Error::WorkerPoolClosed);
            }
            state.jobs.push_back(job);
            self.shared.not_empty.notify_one();
            drop(state);
        }
        let boxed = receiver.recv().map_err(|_| Error::WorkerPoolClosed)?;
        let result = boxed
            .downcast::<TaskResult<T>>()
            .map_err(|_| Error::WorkerPoolClosed)?;
        let task_result: TaskResult<T> = *result;
        task_result.map_err(|_| Error::WorkerPoolClosed)
    }

    /// Signs a message on the pool using Suite v1.
    ///
    /// # Errors
    ///
    /// Returns a pool or signing error.
    pub fn sign(&self, secret_key: Arc<SigningKey>, message: Vec<u8>) -> Result<Signature, Error> {
        self.submit(move || AwsLcProvider::new().sign(&Suite::V1, &secret_key, &message))?
    }

    /// Verifies a signature on the pool using Suite v1.
    ///
    /// # Errors
    ///
    /// Returns a pool error or [`Error::AuthenticationFailed`].
    pub fn verify(
        &self,
        public_key: Arc<VerifyingKey>,
        message: Vec<u8>,
        signature: Signature,
    ) -> Result<(), Error> {
        self.submit(move || {
            AwsLcProvider::new().verify(&Suite::V1, &public_key, &message, &signature)
        })?
    }
}

impl Drop for SigningPool {
    fn drop(&mut self) {
        shutdown_workers(&self.shared, &mut self.workers);
    }
}

/// Closes the shared queue and joins every started worker thread.
fn shutdown_workers(shared: &Arc<SharedQueue>, workers: &mut Vec<JoinHandle<()>>) {
    {
        let mut state = shared.lock();
        state.closed = true;
        shared.not_empty.notify_all();
        shared.not_full.notify_all();
        drop(state);
    }
    for handle in workers.drain(..) {
        drop(handle.join());
    }
}
