// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Runtime split: tokio control plane and helpers selecting compio completion
//! workers for Linux disk-to-socket bulk paths.

use net_transport_proto::{TransportError, TransportTuning};
use tokio::sync::mpsc;

use crate::error::IoError;
use crate::offload::OffloadCapabilities;

/// Worker selection for bulk disk-to-socket paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkWorkerKind {
    /// Optional Linux compio `io_uring` completion worker.
    CompioIoUring,
    /// Synchronous multi-queue fallback worker.
    SyncFallback,
}

/// Selects the bulk I/O worker based on feature support and probe results.
#[must_use]
pub const fn select_bulk_worker(capabilities: OffloadCapabilities) -> BulkWorkerKind {
    if capabilities.io_uring && cfg!(feature = "compio") {
        BulkWorkerKind::CompioIoUring
    } else {
        BulkWorkerKind::SyncFallback
    }
}

/// Command sent to the tokio control plane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlCommand {
    /// Liveness check with a caller-chosen identifier.
    Ping(u64),
    /// Replaces the active transport tuning after proto validation.
    RefreshTuning(TransportTuning),
    /// Shuts down the control loop.
    Shutdown,
}

/// Event emitted by the tokio control plane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlEvent {
    /// Ready acknowledgement emitted when the control task starts.
    Ready,
    /// Reply to [`ControlCommand::Ping`].
    Pong(u64),
    /// Tuning was validated and applied.
    TuningApplied {
        /// Effective constrained flag.
        constrained: bool,
        /// Effective ECN pass-through flag.
        ecn_enabled: bool,
    },
    /// Tuning failed proto validation.
    TuningRejected {
        /// Validation failure reason.
        reason: &'static str,
    },
    /// Control loop stopped cleanly.
    Stopped,
}

/// Tokio-backed control plane that validates and dispatches transport policy.
#[derive(Debug)]
pub struct ControlPlane {
    /// Tokio runtime hosting the control task.
    runtime: tokio::runtime::Runtime,
    /// Command sender to the control task.
    commands: mpsc::Sender<ControlCommand>,
    /// Event receiver from the control task.
    events: mpsc::Receiver<ControlEvent>,
}

impl ControlPlane {
    /// Starts the control task on a dedicated tokio runtime.
    ///
    /// # Errors
    ///
    /// Returns [`IoError::InvalidConfig`] for zero channel capacity or runtime
    /// creation failures.
    pub fn start(channel_capacity: usize) -> Result<Self, IoError> {
        if channel_capacity == 0 {
            return Err(IoError::InvalidConfig(
                "control channel capacity must be non-zero",
            ));
        }
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .map_err(|error| IoError::Io(std::io::Error::other(error)))?;
        let (command_tx, mut command_rx) = mpsc::channel(channel_capacity);
        let (event_tx, event_rx) = mpsc::channel(channel_capacity);
        runtime.spawn(async move {
            if event_tx.send(ControlEvent::Ready).await.is_err() {
                return;
            }
            while let Some(command) = command_rx.recv().await {
                match command {
                    ControlCommand::Ping(id) => {
                        if event_tx.send(ControlEvent::Pong(id)).await.is_err() {
                            break;
                        }
                    }
                    ControlCommand::RefreshTuning(tuning) => {
                        let event = match tuning.to_noq_transport_config() {
                            Ok(_config) => ControlEvent::TuningApplied {
                                constrained: tuning.constrained,
                                ecn_enabled: tuning.ecn_enabled,
                            },
                            Err(TransportError::InvalidConfig(reason)) => {
                                ControlEvent::TuningRejected { reason }
                            }
                            Err(_) => ControlEvent::TuningRejected {
                                reason: "proto tuning validation failed",
                            },
                        };
                        if event_tx.send(event).await.is_err() {
                            break;
                        }
                    }
                    ControlCommand::Shutdown => {
                        let _sent = event_tx.send(ControlEvent::Stopped).await;
                        break;
                    }
                }
            }
        });
        Ok(Self {
            runtime,
            commands: command_tx,
            events: event_rx,
        })
    }

    /// Executes one request/response exchange on the tokio runtime.
    ///
    /// # Errors
    ///
    /// Returns [`IoError::ChannelClosed`] if either channel is closed.
    pub fn request(&mut self, command: ControlCommand) -> Result<ControlEvent, IoError> {
        let commands = self.commands.clone();
        let events = &mut self.events;
        self.runtime.block_on(async move {
            commands
                .send(command)
                .await
                .map_err(|_| IoError::ChannelClosed)?;
            events.recv().await.ok_or(IoError::ChannelClosed)
        })
    }

    /// Receives the startup readiness event.
    ///
    /// # Errors
    ///
    /// Returns [`IoError::ChannelClosed`] if the control task terminated.
    pub fn wait_ready(&mut self) -> Result<ControlEvent, IoError> {
        let events = &mut self.events;
        self.runtime
            .block_on(async move { events.recv().await.ok_or(IoError::ChannelClosed) })
    }

    /// Sends the shutdown command if possible and drops the runtime.
    ///
    /// # Errors
    ///
    /// Returns [`IoError::ChannelClosed`] if the shutdown acknowledgement is
    /// unavailable.
    pub fn shutdown(mut self) -> Result<(), IoError> {
        let event = self.request(ControlCommand::Shutdown)?;
        if matches!(event, ControlEvent::Stopped) {
            Ok(())
        } else {
            Err(IoError::ChannelClosed)
        }
    }
}
