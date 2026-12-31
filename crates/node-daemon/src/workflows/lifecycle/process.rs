// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Foreground supervision for daemon entrypoints: serves local clients until
//! a shutdown request or termination signal, then stops gracefully.

use std::io::Write as _;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::Duration;

use super::logs::{KEPT_LOGS, MAX_LOG_BYTES, rotate_captured};
use super::{locked, shut_down};
use crate::daemon::Daemon;
use crate::error::DaemonError;
use crate::local::LocalServer;
use crate::service::DaemonState;

/// Longest time a signal-triggered shutdown may take before the process exits.
const SHUTDOWN_DEADLINE: Duration = Duration::from_secs(12);

fn note(text: &str) {
    drop(writeln!(std::io::stderr().lock(), "netd: {text}"));
}

#[cfg(unix)]
async fn next_signal(ready: mpsc::Sender<Result<(), String>>) -> &'static str {
    use tokio::signal::unix::{SignalKind, signal};
    let handlers = (
        signal(SignalKind::terminate()),
        signal(SignalKind::interrupt()),
    );
    let (mut term, mut int) = match handlers {
        (Ok(term), Ok(int)) => (term, int),
        _ => {
            drop(ready.send(Err("cannot install signal handlers".into())));
            return std::future::pending().await;
        }
    };
    drop(ready.send(Ok(())));
    std::future::poll_fn(|cx| {
        if term.poll_recv(cx).is_ready() {
            std::task::Poll::Ready("SIGTERM")
        } else if int.poll_recv(cx).is_ready() {
            std::task::Poll::Ready("SIGINT")
        } else {
            std::task::Poll::Pending
        }
    })
    .await
}

#[cfg(windows)]
async fn next_signal(ready: mpsc::Sender<Result<(), String>>) -> &'static str {
    use tokio::signal::windows;
    let handlers = (
        windows::ctrl_c(),
        windows::ctrl_break(),
        windows::ctrl_close(),
        windows::ctrl_shutdown(),
    );
    let (mut c, mut brk, mut close, mut down) = match handlers {
        (Ok(c), Ok(brk), Ok(close), Ok(down)) => (c, brk, close, down),
        _ => {
            drop(ready.send(Err("cannot install console handlers".into())));
            return std::future::pending().await;
        }
    };
    drop(ready.send(Ok(())));
    std::future::poll_fn(|cx| {
        if c.poll_recv(cx).is_ready() {
            std::task::Poll::Ready("ctrl_c")
        } else if brk.poll_recv(cx).is_ready() {
            std::task::Poll::Ready("ctrl_break")
        } else if close.poll_recv(cx).is_ready() {
            std::task::Poll::Ready("ctrl_close")
        } else if down.poll_recv(cx).is_ready() {
            std::task::Poll::Ready("ctrl_shutdown")
        } else {
            std::task::Poll::Pending
        }
    })
    .await
}

fn watch_signals(sender: mpsc::Sender<&'static str>) -> Result<(), DaemonError> {
    let fail = |error: String| DaemonError::Io(format!("signal handling unavailable: {error}"));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()
        .map_err(|error| fail(error.to_string()))?;
    let (ready, installed) = mpsc::channel();
    std::thread::Builder::new()
        .name("ql-signals".into())
        .spawn(move || {
            let name = runtime.block_on(next_signal(ready));
            if sender.send(name).is_err() {
                return;
            }
            // Keep the handlers installed for the rest of the process.
            runtime.block_on(std::future::pending::<()>());
        })
        .map_err(|error| fail(error.to_string()))?;
    installed
        .recv()
        .map_err(|error| fail(error.to_string()))?
        .map_err(fail)
}

fn watch_captured_log(path: PathBuf) {
    drop(rotate_captured(&path, MAX_LOG_BYTES, KEPT_LOGS));
    drop(
        std::thread::Builder::new()
            .name("ql-log-rotate".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_secs(60));
                    drop(rotate_captured(&path, MAX_LOG_BYTES, KEPT_LOGS));
                }
            }),
    );
}

/// Serves local clients until shutdown is requested through the API, the web
/// bridge, or a termination signal. `managed_by` names the service manager
/// that started this process, when there is one.
///
/// # Errors
///
/// Returns local server failures and any failed shutdown steps.
pub(crate) fn serve(
    daemon: &Daemon,
    server: LocalServer<DaemonState>,
    managed_by: Option<&str>,
) -> Result<(), DaemonError> {
    let state = daemon.state();
    let Some(ctx) = state.workflow_ctx() else {
        return server.serve_forever();
    };
    let (signals, received) = mpsc::channel();
    if let Err(error) = watch_signals(signals) {
        note(&error.to_string());
    }
    if let Some(manager) = managed_by {
        *locked(&ctx.lifecycle.managed_by) = manager.to_owned();
        if let Some(dir) = &state.state_dir {
            watch_captured_log(dir.join(super::user_service::CAPTURED_LOG));
        }
    }
    ctx.lifecycle.supervised.store(true, Ordering::Relaxed);
    let controller = daemon.shutdown_controller();
    let server = server.with_shutdown(std::sync::Arc::clone(&controller));
    #[cfg(unix)]
    let socket = PathBuf::from(server.endpoint().name());
    let (done, finished) = mpsc::channel();
    std::thread::Builder::new()
        .name("ql-local".into())
        .spawn(move || drop(done.send(server.serve_forever())))
        .map_err(|error| DaemonError::Io(error.to_string()))?;

    let mut server_error = None;
    loop {
        if controller.is_requested() {
            for _ in 0..200 {
                if controller.response_flushed() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            std::thread::sleep(Duration::from_millis(50));
            break;
        }
        let trigger = match received.recv_timeout(Duration::from_millis(25)) {
            Ok(name) => Some(name),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                std::thread::sleep(Duration::from_millis(25));
                None
            }
        };
        let trigger = match (trigger, finished.try_recv()) {
            (Some(name), _) => name,
            (None, Ok(result)) => {
                server_error = Some(result.err().unwrap_or_else(|| {
                    DaemonError::LocalIpc("local server stopped unexpectedly".into())
                }));
                "local_server_failure"
            }
            (None, Err(_)) => continue,
        };
        let (stopped, wait) = mpsc::channel();
        let worker = std::sync::Arc::clone(&ctx);
        std::thread::spawn(move || drop(stopped.send(shut_down(&worker, trigger))));
        if wait.recv_timeout(SHUTDOWN_DEADLINE).is_err() {
            return Err(DaemonError::Operation(format!(
                "shutdown after {trigger} did not finish in time"
            )));
        }
        break;
    }
    #[cfg(unix)]
    drop(std::fs::remove_file(socket));
    if let Some(error) = server_error {
        return Err(error);
    }
    let report = locked(&ctx.lifecycle.report).clone().unwrap_or_default();
    if report.failures.is_empty() {
        Ok(())
    } else {
        Err(DaemonError::Operation(format!(
            "shutdown incomplete: {}",
            report.summary()
        )))
    }
}
