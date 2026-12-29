// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! User-scoped local owner administration and pairing endpoints.

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use core::time::Duration;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;

use net_access::{
    AccessError, AdminRequest, AdminResponse, PairingClientRequest, PairingClientResponse,
};
use net_local_ipc::{LocalConnection, LocalEndpoint, LocalIpcError, LocalListener, PeerValidator};

use crate::access::AccessRuntime;

const WORKERS: usize = 2;
const QUEUE: usize = 32;

fn now_secs() -> u64 {
    #[allow(
        clippy::disallowed_methods,
        reason = "owner endpoint uses wall clock for expiry decisions"
    )]
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

fn error_code(error: &AccessError) -> net_access::ErrorCode {
    net_access::ErrorCode::from(error)
}

fn reply(result: Result<AdminResponse, AccessError>) -> AdminResponse {
    result.unwrap_or_else(|error| AdminResponse::Error {
        code: error_code(&error),
        message: error.to_string(),
    })
}

fn admin_handle(runtime: &Arc<AccessRuntime>, request: AdminRequest) -> AdminResponse {
    let now = now_secs();
    match request {
        AdminRequest::SubmitCommand { command } => {
            let remote = command.inspect().is_ok_and(|body| {
                matches!(
                    body.action,
                    net_access::command::OwnerCommand::SetRemote { .. }
                )
            });
            reply(runtime.apply_command(&command).and_then(|sequence| {
                let detail = if remote {
                    runtime.remote_listen_addr()?.map_or_else(
                        || String::from("remote listener disabled"),
                        |address| format!("remote listener enabled at {address}"),
                    )
                } else {
                    format!("applied command {sequence}")
                };
                Ok(AdminResponse::Accepted { detail })
            }))
        }
        AdminRequest::Settings => reply(runtime.with_service(|service| {
            Ok(AdminResponse::Settings {
                settings: service.settings(),
            })
        })),
        AdminRequest::ListDirectories => reply(runtime.with_service(|service| {
            Ok(AdminResponse::Directories {
                directories: service.directory_report(),
            })
        })),
        AdminRequest::DeliveryReport => reply(runtime.with_service(|service| {
            Ok(AdminResponse::DeliveryReport {
                report: service.delivery_report(),
            })
        })),
        AdminRequest::Info => match runtime.service_key() {
            Ok(service) => AdminResponse::Info {
                owner: runtime.owner().clone(),
                service,
                revocation_epoch: runtime.revocation_epoch().unwrap_or(0),
                local_control: runtime.local_control_path().display().to_string(),
                remote_certificate: runtime.tls_certificate().to_vec(),
                remote_tls_fingerprint: runtime.tls_fingerprint(),
            },
            Err(error) => AdminResponse::Error {
                code: error_code(&error),
                message: String::from("access service is unavailable"),
            },
        },
        AdminRequest::ListPending => match runtime.pending_pairings(now) {
            Ok(pending) => AdminResponse::Pending { pending },
            Err(error) => AdminResponse::Error {
                code: error_code(&error),
                message: String::from("pairing state is unavailable"),
            },
        },
        AdminRequest::Snapshot => match runtime
            .service()
            .lock()
            .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))
            .and_then(|service| service.public_snapshot())
        {
            Ok(snapshot) => AdminResponse::Snapshot { snapshot },
            Err(error) => AdminResponse::Error {
                code: error_code(&error),
                message: String::from("access state is unavailable"),
            },
        },
        AdminRequest::SubmitApproval { id, approval } => {
            match runtime.complete_pairing(&id, &approval, now) {
                Ok(grant_id) => AdminResponse::Accepted {
                    detail: format!("approved grant {}", grant_id.as_str()),
                },
                Err(error) => AdminResponse::Error {
                    code: error_code(&error),
                    message: String::from("approval verification failed"),
                },
            }
        }
        AdminRequest::DenyPairing { id } => match runtime.deny_pairing(&id, now) {
            Ok(()) => AdminResponse::Accepted {
                detail: String::from("pairing request denied"),
            },
            Err(error) => AdminResponse::Error {
                code: error_code(&error),
                message: String::from("pairing request was not pending"),
            },
        },
        AdminRequest::SubmitRevocation { record } => {
            match runtime.apply_revocation_epoch(&record, now) {
                Ok(epoch) => AdminResponse::Accepted {
                    detail: format!("revocation epoch {epoch}"),
                },
                Err(error) => AdminResponse::Error {
                    code: error_code(&error),
                    message: String::from("revocation was rejected"),
                },
            }
        }
        AdminRequest::RegisterGrant { grant } => match runtime.register_grant(grant, now) {
            Ok(id) => AdminResponse::Accepted {
                detail: format!("registered grant {}", id.as_str()),
            },
            Err(error) => AdminResponse::Error {
                code: error_code(&error),
                message: String::from("grant verification failed"),
            },
        },
        AdminRequest::RegisterInvitation { invitation } => {
            match runtime.register_invitation(invitation, now) {
                Ok(()) => AdminResponse::Accepted {
                    detail: String::from("invitation registered"),
                },
                Err(error) => AdminResponse::Error {
                    code: error_code(&error),
                    message: String::from("invitation was rejected"),
                },
            }
        }
        AdminRequest::EnrollService {
            enrollment,
            private_key,
        } => match runtime.enroll_service(&enrollment, &private_key, now) {
            Ok(service) => AdminResponse::Accepted {
                detail: format!(
                    "enrolled service {} key {}",
                    service.mailbox, service.key_id
                ),
            },
            Err(error) => AdminResponse::Error {
                code: error_code(&error),
                message: String::from("service enrollment was rejected"),
            },
        },
        AdminRequest::ListServices => match runtime.list_services() {
            Ok(services) => AdminResponse::Services { services },
            Err(error) => AdminResponse::Error {
                code: error_code(&error),
                message: String::from("service key state is unavailable"),
            },
        },
        AdminRequest::ListPendingOperations => match runtime.pending_operations(now) {
            Ok(pending) => AdminResponse::PendingOperations { pending },
            Err(error) => AdminResponse::Error {
                code: error_code(&error),
                message: String::from("pending operations are unavailable"),
            },
        },
        AdminRequest::SubmitDecision { decision } => {
            reply(runtime.decide_operation(*decision, now).map(|operation| {
                AdminResponse::Decided {
                    operation: Box::new(operation),
                }
            }))
        }
        AdminRequest::PublishDeviceDirectory {
            mailbox,
            directory,
            binding,
            consent,
        } => reply(
            runtime
                .publish_consented_directory(
                    &mailbox,
                    &directory,
                    binding.as_ref(),
                    consent.as_ref(),
                )
                .map(|version| AdminResponse::Accepted {
                    detail: format!("published directory {mailbox} version {version}"),
                }),
        ),
        AdminRequest::ListInvitations => match runtime.list_invitations(now) {
            Ok(invitations) => AdminResponse::Invitations { invitations },
            Err(error) => AdminResponse::Error {
                code: error_code(&error),
                message: String::from("invitation state is unavailable"),
            },
        },
        AdminRequest::RemoteStatus => match runtime.remote_listen_addr() {
            Ok(address) => AdminResponse::RemoteStatus {
                enabled: address.is_some(),
                listen: address.map(|value| value.to_string()),
            },
            Err(error) => AdminResponse::Error {
                code: error_code(&error),
                message: String::from("remote listener state is unavailable"),
            },
        },
    }
}

fn pairing_handle(runtime: &AccessRuntime, request: PairingClientRequest) -> PairingClientResponse {
    let now = now_secs();
    match request {
        PairingClientRequest::Begin {
            request: pairing_request,
        } => match runtime.submit_pairing(&pairing_request, now) {
            Ok(pending) => PairingClientResponse::Pending { pending },
            Err(error) => PairingClientResponse::from(&error),
        },
        PairingClientRequest::Poll { id } => {
            if let Ok(grant) = runtime.completed_pairing(&id, now) {
                return PairingClientResponse::Approved { grant };
            }
            match runtime.pending_pairings(now) {
                Ok(pending) => match pending.into_iter().find(|entry| entry.id == id) {
                    Some(pending) => PairingClientResponse::Pending { pending },
                    None => PairingClientResponse::Notice {
                        code: net_access::ErrorCode::Expired,
                    },
                },
                Err(error) => PairingClientResponse::from(&error),
            }
        }
        PairingClientRequest::Cancel { id } => match runtime.deny_pairing(&id, now) {
            Ok(()) => PairingClientResponse::Notice {
                code: net_access::ErrorCode::Expired,
            },
            Err(error) => PairingClientResponse::from(&error),
        },
    }
}

struct ServerLoop {
    endpoint: LocalEndpoint,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl ServerLoop {
    fn bind<F>(endpoint: LocalEndpoint, handler: F) -> Result<Self, LocalIpcError>
    where
        F: Fn(&mut LocalConnection) -> Result<(), LocalIpcError> + Send + Sync + 'static,
    {
        let listener = LocalListener::bind(endpoint.clone())?;
        let validator = PeerValidator::current_user()?;
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let shared = Arc::new((handler, validator));
        let thread = thread::spawn(move || {
            let (sender, receiver) = mpsc::sync_channel::<LocalConnection>(QUEUE);
            let receiver = Arc::new(std::sync::Mutex::new(receiver));
            let mut workers = Vec::new();
            for _ in 0..WORKERS {
                let receiver = Arc::clone(&receiver);
                let shared = Arc::clone(&shared);
                workers.push(thread::spawn(move || {
                    loop {
                        let connection = {
                            let Ok(guard) = receiver.lock() else {
                                break;
                            };
                            guard.recv()
                        };
                        let Ok(mut connection) = connection else {
                            break;
                        };
                        let Ok(credentials) = connection.peer_credentials() else {
                            continue;
                        };
                        if shared.1.validate(&credentials).is_err() {
                            continue;
                        }
                        drop((shared.0)(&mut connection));
                    }
                }));
            }
            while !thread_stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok(connection) => {
                        drop(connection.set_io_timeouts(Duration::from_secs(5)));
                        if sender.send(connection).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            drop(sender);
            for worker in workers {
                drop(worker.join());
            }
        });
        Ok(Self {
            endpoint,
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for ServerLoop {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        drop(LocalConnection::connect(&self.endpoint));
        if let Some(handle) = self.thread.take() {
            drop(handle.join());
        }
    }
}

/// Bound owner administration endpoint.
pub struct AccessAdminServer {
    inner: ServerLoop,
}

impl core::fmt::Debug for AccessAdminServer {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("AccessAdminServer")
            .field("endpoint", &self.inner.endpoint)
            .finish_non_exhaustive()
    }
}

impl AccessAdminServer {
    /// Binds the owner-only admin endpoint. Holding it does not grant the
    /// ability to approve anything: only a valid owner signature is accepted.
    ///
    /// # Errors
    ///
    /// Returns local IPC bind errors.
    pub fn bind(state_dir: &Path, runtime: Arc<AccessRuntime>) -> Result<Self, LocalIpcError> {
        let endpoint = LocalEndpoint::for_state_dir(state_dir, "access-admin");
        let inner = ServerLoop::bind(endpoint, move |connection| {
            let request: AdminRequest = connection.read_json_line()?;
            let response = admin_handle(&runtime, request);
            connection.write_json_line(&response)
        })?;
        Ok(Self { inner })
    }

    /// Returns the admin endpoint.
    #[must_use]
    pub const fn endpoint(&self) -> &LocalEndpoint {
        &self.inner.endpoint
    }
}

/// Bound pairing request endpoint. Requests grant nothing until owner approval.
pub struct AccessPairingServer {
    inner: ServerLoop,
}

impl core::fmt::Debug for AccessPairingServer {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("AccessPairingServer")
            .field("endpoint", &self.inner.endpoint)
            .finish_non_exhaustive()
    }
}

impl AccessPairingServer {
    /// Binds the dedicated pairing endpoint.
    ///
    /// # Errors
    ///
    /// Returns local IPC bind errors.
    pub fn bind(state_dir: &Path, runtime: Arc<AccessRuntime>) -> Result<Self, LocalIpcError> {
        let endpoint = LocalEndpoint::for_state_dir(state_dir, "access-pairing");
        let inner = ServerLoop::bind(endpoint, move |connection| {
            let request: PairingClientRequest = connection.read_json_line()?;
            let response = pairing_handle(&runtime, request);
            connection.write_json_line(&response)
        })?;
        Ok(Self { inner })
    }

    /// Returns the pairing endpoint.
    #[must_use]
    pub const fn endpoint(&self) -> &LocalEndpoint {
        &self.inner.endpoint
    }
}

type Endpoints = (
    AccessAdminServer,
    AccessPairingServer,
    net_access::local::LocalHandoffServer,
);

/// Binds every local access endpoint. The admin endpoint comes last, so a
/// client that reaches it finds the others open too.
fn bind_all(dir: &Path, runtime: &Arc<AccessRuntime>) -> Result<Endpoints, crate::DaemonError> {
    let failed = |what: &str, error: &dyn core::fmt::Display| {
        crate::DaemonError::Operation(format!("access {what} endpoint: {error}"))
    };
    let local = runtime
        .bind_local_server()
        .map_err(|error| failed("control", &error))?;
    let pairing = AccessPairingServer::bind(dir, Arc::clone(runtime))
        .map_err(|error| failed("pairing", &error))?;
    let admin = AccessAdminServer::bind(dir, Arc::clone(runtime))
        .map_err(|error| failed("admin", &error))?;
    Ok((admin, pairing, local))
}

/// The local third-party access endpoints of one running daemon. Dropping
/// this closes them.
pub struct AccessServices {
    _endpoints: Option<Endpoints>,
    stop: Option<mpsc::Sender<()>>,
    watcher: Option<thread::JoinHandle<()>>,
}

impl core::fmt::Debug for AccessServices {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("AccessServices")
            .field("watching", &self.watcher.is_some())
            .finish_non_exhaustive()
    }
}

impl Drop for AccessServices {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(watcher) = self.watcher.take() {
            drop(watcher.join());
        }
    }
}

impl AccessServices {
    /// Serves the daemon's access runtime. When no owner key exists yet and
    /// `wait` is set, access starts as soon as one is installed, so first-time
    /// setup needs no restart. Only the user who controls the state directory
    /// can install that key. A failure at that point goes to `report`.
    ///
    /// # Errors
    ///
    /// Returns bind or thread spawn failures.
    pub fn serve(
        daemon: &crate::Daemon,
        state_dir: &Path,
        wait: bool,
        report: fn(&str),
    ) -> Result<Self, crate::DaemonError> {
        let mut services = Self {
            _endpoints: None,
            stop: None,
            watcher: None,
        };
        if let Some(runtime) = daemon.access_runtime() {
            services._endpoints = Some(bind_all(state_dir, runtime)?);
        } else if wait {
            let (stop, stopped) = mpsc::channel::<()>();
            let dir = state_dir.to_path_buf();
            let state = daemon.state().clone();
            let watcher = thread::Builder::new()
                .name(String::from("ql-access-await"))
                .spawn(move || {
                    let tick = Duration::from_millis(250);
                    while stopped.recv_timeout(tick) == Err(mpsc::RecvTimeoutError::Timeout) {
                        // An unreadable key may still be in the middle of a write.
                        let Ok(Some(owner)) = crate::read_owner_public(&dir) else {
                            continue;
                        };
                        let opened = AccessRuntime::open(&dir, state, owner)
                            .map_err(|error| {
                                crate::DaemonError::Operation(format!("access: {error}"))
                            })
                            .and_then(|runtime| bind_all(&dir, &runtime));
                        match opened {
                            Ok(endpoints) => {
                                let _stopped = stopped.recv();
                                drop(endpoints);
                            }
                            Err(error) => report(&format!("netd: {error}")),
                        }
                        return;
                    }
                })
                .map_err(|error| {
                    crate::DaemonError::Operation(format!("access watcher: {error}"))
                })?;
            services.stop = Some(stop);
            services.watcher = Some(watcher);
        }
        Ok(services)
    }
}

/// Client helper for one owner admin request.
///
/// # Errors
///
/// Returns local IPC errors.
pub fn admin_call(
    state_dir: &Path,
    request: &AdminRequest,
) -> Result<AdminResponse, LocalIpcError> {
    let endpoint = LocalEndpoint::for_state_dir(state_dir, "access-admin");
    let mut connection = LocalConnection::connect(&endpoint)?;
    connection.write_json_line(request)?;
    connection.read_json_line()
}

/// Client helper for one pairing request.
///
/// # Errors
///
/// Returns local IPC errors.
pub fn pairing_call(
    state_dir: &Path,
    request: &PairingClientRequest,
) -> Result<PairingClientResponse, LocalIpcError> {
    let endpoint = LocalEndpoint::for_state_dir(state_dir, "access-pairing");
    let mut connection = LocalConnection::connect(&endpoint)?;
    connection.write_json_line(request)?;
    connection.read_json_line()
}
