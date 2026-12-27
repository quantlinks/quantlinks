// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Daemon-owned lifecycle wrapper for the authenticated public telemetry
//! ingest HTTP service.

#![allow(
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    clippy::needless_pass_by_value,
    reason = "telemetry ingest runtime wraps the bounded collector server and maps bind/spawn errors"
)]

use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use core::net::SocketAddr;
use core::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};

use net_telemetry_collector::{
    CollectorError, CollectorServer, CollectorServiceConfig, TelemetryCollector,
};

use crate::error::DaemonError;

/// Status snapshot for the daemon-owned telemetry ingest service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelemetryIngestStatus {
    /// Whether the worker is still accepting requests.
    pub running: bool,
    /// Bound listen address.
    pub listen: String,
    /// Collector aggregation window milliseconds.
    pub window_ms: u64,
    /// Minimum distinct-node public cell threshold.
    pub threshold: u32,
    /// Handled HTTP requests.
    pub requests: u64,
    /// Accepted telemetry submissions.
    pub accepted: u64,
    /// Rejected telemetry requests.
    pub rejected: u64,
}

/// Starts and owns one background authenticated public telemetry ingest worker.
pub struct TelemetryIngestRuntime {
    server: Arc<CollectorServer>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    listen: SocketAddr,
    window_ms: u64,
    threshold: u32,
}

impl core::fmt::Debug for TelemetryIngestRuntime {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("TelemetryIngestRuntime")
            .field("listen", &self.listen)
            .field("window_ms", &self.window_ms)
            .field("threshold", &self.threshold)
            .field("running", &self.is_running())
            .finish_non_exhaustive()
    }
}

impl TelemetryIngestRuntime {
    /// Binds the collector service and spawns its background worker thread.
    pub fn start(
        listen: SocketAddr,
        window_ms: u64,
        threshold: u32,
        config: CollectorServiceConfig,
    ) -> Result<Self, DaemonError> {
        let collector = TelemetryCollector::new(window_ms, threshold).map_err(collector_error)?;
        let server = CollectorServer::bind(listen, collector, config)
            .map_err(|error| DaemonError::Io(format!("telemetry ingest bind failed: {error}")))?;
        let bound = server.local_addr().map_err(|error| {
            DaemonError::Io(format!("telemetry ingest address failed: {error}"))
        })?;
        let shared_server = Arc::new(server);
        let stop = Arc::new(AtomicBool::new(false));
        let worker_server = Arc::clone(&shared_server);
        let worker_stop = Arc::clone(&stop);
        let worker = thread::Builder::new()
            .name(String::from("ql-telemetry-ingest"))
            .spawn(move || {
                let _result = worker_server.serve_until(&worker_stop);
            })
            .map_err(|error| {
                DaemonError::Operation(format!("telemetry ingest worker spawn failed: {error}"))
            })?;
        Ok(Self {
            server: shared_server,
            stop,
            worker: Some(worker),
            listen: bound,
            window_ms,
            threshold,
        })
    }

    /// Returns whether the worker stop flag has not been set yet.
    #[must_use]
    pub fn is_running(&self) -> bool {
        !self.stop.load(Ordering::Relaxed)
    }

    /// Returns the bound listen address.
    #[must_use]
    pub const fn local_addr(&self) -> SocketAddr {
        self.listen
    }

    /// Returns a bounded status snapshot.
    #[must_use]
    pub fn status(&self) -> TelemetryIngestStatus {
        TelemetryIngestStatus {
            running: self.is_running(),
            listen: self.listen.to_string(),
            window_ms: self.window_ms,
            threshold: self.threshold,
            requests: self.server.request_count(),
            accepted: self.server.accepted_count(),
            rejected: self.server.rejected_count(),
        }
    }

    /// Stops the worker and waits for its thread to exit.
    pub fn shutdown(mut self) {
        self.stop_worker();
    }

    fn stop_worker(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.server.wake();
        if let Some(worker) = self.worker.take() {
            let _joined = worker.join();
        }
    }
}

impl Drop for TelemetryIngestRuntime {
    fn drop(&mut self) {
        self.stop_worker();
    }
}

fn collector_error(error: CollectorError) -> DaemonError {
    DaemonError::Operation(format!("telemetry collector config invalid: {error}"))
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::arithmetic_side_effects,
        clippy::std_instead_of_core,
        clippy::std_instead_of_alloc,
        reason = "telemetry ingest runtime tests use fixed loopback HTTP requests"
    )]

    use core::time::Duration;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    use super::*;

    fn http_get(address: SocketAddr, path: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(address).unwrap();
        let _timeout = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: {address}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(request.as_bytes()).unwrap();
        let mut response = Vec::new();
        let mut buffer = [0_u8; 1_024];
        loop {
            match stream.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => {
                    if let Some(chunk) = buffer.get(..read) {
                        response.extend_from_slice(chunk);
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => break,
                Err(error) => panic!("telemetry ingest HTTP read failed: {error}"),
            }
        }
        let text = String::from_utf8(response).unwrap();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        let status = head
            .lines()
            .next()
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse::<u16>()
            .unwrap();
        (status, body.to_string())
    }

    #[test]
    fn starts_serves_health_and_stops_cleanly() {
        let runtime = TelemetryIngestRuntime::start(
            "127.0.0.1:0".parse().unwrap(),
            60_000,
            2,
            CollectorServiceConfig::default(),
        )
        .unwrap();
        let address = runtime.local_addr();
        assert!(runtime.status().running);
        let (status, body) = http_get(address, "/healthz");
        assert_eq!(status, 200);
        assert!(body.contains("\"status\":\"ok\""));
        let snapshot = runtime.status();
        assert_eq!(snapshot.listen, address.to_string());
        assert_eq!(snapshot.window_ms, 60_000);
        assert_eq!(snapshot.threshold, 2);
        assert!(snapshot.requests >= 1);
        assert_eq!(snapshot.accepted, 0);
        runtime.shutdown();
    }

    #[test]
    fn rejects_invalid_collector_bounds() {
        assert!(
            TelemetryIngestRuntime::start(
                "127.0.0.1:0".parse().unwrap(),
                0,
                2,
                CollectorServiceConfig::default(),
            )
            .is_err()
        );
        assert!(
            TelemetryIngestRuntime::start(
                "127.0.0.1:0".parse().unwrap(),
                60_000,
                1,
                CollectorServiceConfig::default(),
            )
            .is_err()
        );
    }
}
