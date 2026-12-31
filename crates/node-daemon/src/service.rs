// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Daemon state source implementing the `net-api` plan/apply, workload,
//! emergency-stop, log-tail, and subscribe contracts over real daemon policy,
//! journal, host, and supervisor components.

use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::sync::Mutex;
use std::time::Instant;

use tokio_stream::StreamExt;
use tokio_stream::wrappers::ReceiverStream;

use net_api::{
    ApiError, ApiEvent, ApiStateSource, ApplyConfigResponse, ApplyUpdateResponse, ConfigChange,
    ConfigExplainEntry, ConfigPlanResponse, DiagnosticsMetric, DiagnosticsMetricLabel,
    DiagnosticsService, DiagnosticsSnapshot, DiagnosticsSubsystem, DiagnosticsUpdateSummary,
    DoctorResponse, EmergencyStopEvent, EmergencyStopResponse, EnqueueDelegationResponse,
    EventClass, EventStream, ExplainConfigResponse, FastPathRendezvousInfo,
    IngestMessageFramesResponse, LeakCheckResult, LeakTestResponse, ListDelegationsResponse,
    ListMessagesResponse, ListSupportBundlesResponse, ListWorkloadsResponse, LogLine,
    LogTailResponse, MarkMessagesReadResponse, MessageFrame, NodeStatus, OperationHandle,
    PolicyProvenanceEvent, RevokeDelegationResponse, SendMessageResponse,
    StartResourceTransferResponse, SupportAgentBundleInfo, SupportBundleInfo,
    SupportBundlePreviewResponse, SupportInboxActionResponse, SupportInboxInfo,
    SupportRedactionCount, SupportRedactionSummary, SupportShareInfo, SupportSubmissionInfo,
    TelemetryConsentInfo, TransmitMessagesResponse, UpdatePlanResponse, WorkloadStatus,
    WriteSupportBundleResponse,
};
use net_auth::{RevocationBundle, RevocationState, TimeConfidence};
use net_config::{
    ChangeClass, ChangeKind, ConfigChange as ConfigDiffChange, ConfigDocument, ConfigPlan,
    ConfigPlanner, ConfigResolver, DnsConfig, MessagingConfig, StoreForwardConfig,
};
use net_obs::{Redactor, SupportArtifact, SupportBundleDraft, collect_host_metrics};
use net_overlay::{MAX_SERVICE_DESCRIPTORS, ServiceDescriptor, ServiceKind, SignedServiceCatalog};
use net_supervisor::{
    BudgetGovernor, EmergencyStopHooks, HealthConfig, ResourceGovernor, RestartPolicy,
    WorkloadKind, WorkloadState, WorkloadSupervisor,
};
use net_telemetry::{OwnerAuthorization, TelemetryScope};

use crate::audit::{ControlAuditEntry, ControlAuditLog};
use crate::connectivity::{ConnectivityMode, ConnectivityStore};
use crate::contribution::ContributionLimits;
use crate::dns_stub::{DnsPolicyStore, DnsStubRuntime};
use crate::error::DaemonError;
use crate::fastpath::FastPathRuntime;
use crate::frame_transport::{FrameTransportRuntime, FrameTransportStatus};
use crate::host::{HostNetwork, NetworkIntent};
use crate::journal::{
    Doctor, JournalStore, JournaledNetworkState, ReconcileReport, reconcile_network_state,
};
use crate::mesh::MeshRuntime;
use crate::mesh_link::MeshLinkRuntime;
use crate::obs::{ObservabilityEvent, ObservabilityHook};
use crate::policy::{PolicyEnforcer, PolicyEvaluation};
use crate::resource::{ResourceRuntime, ResourceTransferStatus};
use crate::role::{NodeRole, RoleProfile, Surface};
use crate::service_directory::ServiceDirectory;
use crate::support::SupportRuntime;
use crate::telemetry::TelemetryRuntime;
use crate::telemetry_ingest::TelemetryIngestRuntime;
use crate::update::{
    apply_outcome_to_api, plan_to_api, resolve_signed_manifest, resolve_update_artifact,
};
use crate::workloads::{WorkloadServiceSnapshot, WorkloadServices, workload_ids_for_role};
use crate::workspace::{
    AttachmentRecord, ContactRecord, ContactStore, ProfileRecord, ProfileStore,
    WorkspaceExtrasStore,
};

#[path = "workflows/mod.rs"]
mod workflows;

/// Maximum retained log lines in daemon memory.
pub const MAX_RETAINED_LOG_LINES: usize = 4_096;
/// Maximum retained push events in daemon memory.
const MAX_RETAINED_EVENTS: usize = 1_024;
/// Maximum bytes returned for one share-link read.
const MAX_SHARE_READ_BYTES: u64 = 8 * 1024 * 1024;
/// Host metrics cache lifetime for diagnostics requests.
const HOST_METRICS_TTL: Duration = Duration::from_secs(1);
/// Durable emergency-stop latch file name.
const EMERGENCY_STOP_FILE_NAME: &str = "emergency-stop.json";
/// Durable plugin revocation bundle file name.
const REVOCATION_BUNDLE_FILE_NAME: &str = "revocation-bundle.bin";
/// Durable pinned support-owner identity keys.
const SUPPORT_OWNERS_FILE_NAME: &str = "support-owners.json";

/// Daemon state shared between API, local socket, and lifecycle controllers.
#[derive(Clone)]
pub struct DaemonState {
    /// Shared mutable daemon inner state.
    inner: Arc<Mutex<DaemonInner>>,
    /// Shared live workload services.
    services: Arc<Mutex<WorkloadServices>>,
    /// Optional live signed-update engine.
    update: Option<Arc<Mutex<net_update::UpdateEngine>>>,
    /// Optional allowlisted update-source base URL.
    update_source_base: Option<String>,
    /// Durable state directory, when configured.
    state_dir: Option<std::path::PathBuf>,
    /// Last prepared support-bundle draft awaiting review/write.
    support_bundle_draft: Arc<Mutex<Option<SupportBundleDraft>>>,
    /// Shared clock milliseconds for background transport polling.
    clock: Arc<AtomicU64>,
    /// Live automatic UDP/radio frame transport worker.
    transport: Arc<Mutex<Option<Arc<FrameTransportRuntime>>>>,
    /// Messaging transport configuration retained for resume after pause.
    transport_config: MessagingConfig,
    /// Whether the configured radio modem was enabled at startup.
    transport_radio_enabled: bool,
    /// Whether UDP LAN discovery was enabled at startup.
    transport_lan_discovery: bool,
    /// Shared mesh interface binding and router.
    mesh: Arc<Mutex<MeshRuntime>>,
    /// Shared authenticated mesh link sessions and handshake state.
    mesh_links: Arc<Mutex<MeshLinkRuntime>>,
    /// Shared node signing identity for inbound link handshakes.
    mesh_link_identity: Arc<Mutex<Option<Arc<net_crypto::SignatureKeyPair>>>>,
    /// Shared constrained resource runtime and resume state.
    resources: Arc<Mutex<ResourceRuntime>>,
    /// Fast-path session path status and TUN pumps.
    fastpath: Arc<Mutex<FastPathRuntime>>,
    /// Telemetry consent and persisted owner grant state.
    telemetry: Arc<Mutex<TelemetryRuntime>>,
    /// Private support inbox policy and persistence.
    support: Arc<Mutex<SupportRuntime>>,
    /// Optional daemon-owned authenticated public telemetry ingest worker.
    telemetry_ingest: Arc<Mutex<Option<TelemetryIngestRuntime>>>,
    /// Rate-limited host metrics cache.
    host_metrics: Arc<Mutex<HostMetricsCache>>,
    /// Durable local contacts (local preference records only).
    contacts: Arc<Mutex<ContactStore>>,
    /// Durable learned signed service catalogs and local catalog sequence.
    service_directory: Arc<Mutex<ServiceDirectory>>,
    /// Durable local saved connection profiles.
    profiles: Arc<Mutex<ProfileStore>>,
    /// Persisted offline/pause connectivity intent.
    connectivity: Arc<Mutex<ConnectivityStore>>,
    /// Live bandwidth and storage contribution policy.
    contribution: Arc<Mutex<ContributionLimits>>,
    /// Durable share-link and sync-folder metadata.
    extras: Arc<Mutex<WorkspaceExtrasStore>>,
    /// Local DNS stub/forwarder configuration retained for resume.
    dns_config: DnsConfig,
    /// Persisted DNS blocklist/allowlist policy.
    dns_policy: Arc<Mutex<DnsPolicyStore>>,
    /// Live compiled DNS blocklist shared with the stub worker.
    dns_blocklist: Arc<Mutex<net_resolver::Blocklist>>,
    /// Live local DNS stub/forwarder worker.
    dns_stub: Arc<Mutex<Option<DnsStubRuntime>>>,
    /// Node plugin/token revocation state restored from durable storage.
    revocations: Arc<Mutex<RevocationState>>,
    /// Pinned support-inbox owner identity public keys.
    support_owners: Arc<Mutex<BTreeSet<Vec<u8>>>>,
    /// Daemon-owned workflow runtime.
    workflows: Arc<Mutex<Option<Arc<workflows::Workflows>>>>,
}

/// Cached host metric samples with collection timestamp.
#[derive(Default)]
struct HostMetricsCache {
    /// When the cached samples were collected.
    collected_at: Option<Instant>,
    /// Last collected samples.
    samples: Vec<net_obs::MetricSample>,
}

/// Mutable daemon state protected by one mutex.
struct DaemonInner {
    /// Advertised role.
    role: NodeRole,
    /// Role profile matrix row.
    profile: RoleProfile,
    /// Active configuration generation.
    generation: u64,
    /// Active validated configuration.
    config: ConfigDocument,
    /// Signed policy enforcer.
    policy: PolicyEnforcer,
    /// Effective policy provenance.
    policy_provenance: Vec<PolicyProvenanceEvent>,
    /// Operation handles keyed by id.
    operations: BTreeMap<String, OperationHandle>,
    /// Next operation sequence.
    next_operation: u64,
    /// Push events (bounded ring retention).
    events: VecDeque<ApiEvent>,
    /// Live subscription senders; closed channels are pruned on publish.
    subscribers: Vec<tokio::sync::mpsc::Sender<ApiEvent>>,
    /// Next event sequence.
    next_event_sequence: u64,
    /// Unique identifier for this daemon's event-buffer lifetime.
    event_epoch: u64,
    /// Bounded log lines (oldest dropped from the front).
    logs: VecDeque<LogLine>,
    /// Next log sequence.
    next_log_sequence: u64,
    /// Virtual time in milliseconds for deterministic records.
    virtual_ms: u64,
    /// Injected daemon clock in milliseconds.
    clock_ms: u64,
    /// Anchor for a clock that advances in production.
    live_clock: Option<(Instant, u64)>,
    /// Pending capability delegations exposed to the control plane.
    delegations: Vec<net_api::DelegationRecord>,
    /// Workload supervisor.
    supervisor: WorkloadSupervisor,
    /// Host network interface.
    host: Box<dyn HostNetwork>,
    /// Durable network-state journal.
    journal: Box<dyn JournalStore>,
    /// Observability hook sink.
    observability: Box<dyn ObservabilityHook>,
    /// Boot reconciliation report.
    boot_report: ReconcileReport,
    /// Durable hash-chained control-plane audit log.
    audit: ControlAuditLog,
}

impl DaemonInner {
    /// Time for telemetry and support decisions.
    fn decision_ms(&self) -> u64 {
        self.clock_ms.max(self.virtual_ms)
    }
}

impl fmt::Debug for DaemonState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let summary = self.inner.lock().map_or_else(
            |_| String::from("<poisoned>"),
            |inner| {
                format!(
                    "role={} generation={} workloads={}",
                    inner.role.key(),
                    inner.generation,
                    inner.supervisor.workloads().len()
                )
            },
        );
        f.debug_struct("DaemonState")
            .field("summary", &summary)
            .field("services", &"<live workload services>")
            .finish_non_exhaustive()
    }
}

/// Prepared desired configuration and plan for plan/apply.
struct PreparedConfig {
    /// Desired validated config.
    document: ConfigDocument,
    /// Desired network intent.
    intent: NetworkIntent,
    /// Policy evaluation/provenance.
    policy: PolicyEvaluation,
    /// Native config plan.
    plan: ConfigPlan,
    /// API plan response.
    response: ConfigPlanResponse,
}

impl DaemonState {
    /// Boots daemon state: validates role/config/policy, reconciles the journal
    /// against the host interface, starts default workloads, and records boot.
    ///
    /// # Errors
    ///
    /// Returns role, policy, reconciliation, journal, or supervisor errors.
    #[allow(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "bootstrap wires role, config, policy, host, journal, observability, state dir, mesh binding, resources, fast-path runtime, audit log, and injected clock"
    )]
    pub fn bootstrap(
        role: NodeRole,
        initial_document: ConfigDocument,
        policy: PolicyEnforcer,
        mut host: Box<dyn HostNetwork>,
        journal: Box<dyn JournalStore>,
        observability: Box<dyn ObservabilityHook>,
        state_dir: Option<&std::path::Path>,
        clock_ms: u64,
    ) -> Result<Self, DaemonError> {
        let persisted = journal.read()?;
        let document = persisted
            .as_ref()
            .and_then(|entry| entry.config.clone())
            .unwrap_or(initial_document);
        let profile = role.profile();
        profile.check_document(&document)?;
        let evaluation = policy.enforce(role, &document)?;
        let effective_store_forward = effective_store_forward(&document);
        let mut opened_services = WorkloadServices::open_with_store_forward(
            profile,
            state_dir,
            evaluation.regulatory.clone(),
            &effective_store_forward,
        )?;
        opened_services.configure_radio(&document.radio)?;
        let (local_id, auto_e0, relay_enabled) = messaging_settings(&document, role);
        opened_services.configure_messaging(local_id, auto_e0, relay_enabled)?;
        let clock_secs = clock_ms.checked_div(1_000).unwrap_or(0);
        let time = TimeConfidence::new(clock_secs, 250)
            .map_err(|error| DaemonError::Operation(error.to_string()))?;
        let revocations = load_revocation_state(state_dir, &time)?;
        let skipped_plugins = if document.plugins.enabled {
            let envelope = document.node.preset.to_intent_preset().default_envelope();
            let (_loaded, skipped) =
                opened_services.load_installed_plugins(role, envelope, &time, &revocations)?;
            skipped
        } else {
            Vec::new()
        };
        let services = Arc::new(Mutex::new(opened_services));
        let contacts = Arc::new(Mutex::new(match state_dir {
            Some(dir) => ContactStore::open(dir)?,
            None => ContactStore::default(),
        }));
        services
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("workload services lock poisoned")))?
            .messaging_parts()
            .0
            .attach_policy(Arc::clone(&contacts));
        let messaging_config = document.messaging.clone();
        let radio_enabled = document.radio.enabled;
        let lan_discovery = role.profile().supports(Surface::Broadband)
            && !matches!(
                document.node.preset,
                net_config::PresetName::Field | net_config::PresetName::DeepSpace
            );
        let clock = Arc::new(AtomicU64::new(clock_ms));
        let mesh = Arc::new(Mutex::new(MeshRuntime::from_config(&document)));
        let mesh_links = Arc::new(Mutex::new(MeshLinkRuntime::new()));
        let mesh_link_identity = Arc::new(Mutex::new(None));
        let resources = Arc::new(Mutex::new(ResourceRuntime::open(state_dir)?));
        let contribution = Arc::new(Mutex::new(ContributionLimits::from_config(
            &document.contribution,
        )));
        let connectivity_store =
            state_dir.map_or_else(ConnectivityStore::default, ConnectivityStore::open);
        let emergency_latched_at_boot = emergency_stop_latched_on_disk(state_dir);
        let paused_at_boot = connectivity_store.is_paused() || emergency_latched_at_boot;
        let transport = if paused_at_boot {
            None
        } else {
            FrameTransportRuntime::start(
                &messaging_config,
                radio_enabled,
                lan_discovery,
                Arc::clone(&contacts),
                Arc::clone(&services),
                Arc::clone(&clock),
                Arc::clone(&mesh),
                Arc::clone(&mesh_links),
                Arc::clone(&mesh_link_identity),
                Arc::clone(&resources),
                Arc::clone(&contribution),
            )?
            .map(Arc::new)
        };
        let report = reconcile_network_state(host.as_mut(), journal.as_ref())?;
        let audit = ControlAuditLog::open(state_dir)?;

        let governor: Box<dyn ResourceGovernor> = Box::new(BudgetGovernor::default());
        let mut supervisor =
            WorkloadSupervisor::new(RestartPolicy::default(), HealthConfig::default(), governor);
        for workload_id in workload_ids_for_role(role) {
            let kind = workload_kind(workload_id);
            supervisor.register_workload(workload_id, kind)?;
            supervisor.start(workload_id)?;
            supervisor.mark_ready(workload_id)?;
            supervisor.mark_running(workload_id)?;
            supervisor.record_health(workload_id, net_supervisor::HealthStatus::Healthy)?;
            let _verdict = supervisor.record_resources(
                workload_id,
                net_supervisor::ResourceSample {
                    cpu_permille: 0,
                    memory_bytes: 0,
                    fuel_used: 0,
                },
                0,
            )?;
        }

        let fastpath = Arc::new(Mutex::new(FastPathRuntime::new()));
        let telemetry = Arc::new(Mutex::new(TelemetryRuntime::open(state_dir)?));
        let support = Arc::new(Mutex::new(SupportRuntime::open(state_dir)?));
        let telemetry_ingest = Arc::new(Mutex::new(None));
        let delegations = load_delegations(state_dir)?;
        let profiles = Arc::new(Mutex::new(match state_dir {
            Some(dir) => ProfileStore::open(dir)?,
            None => ProfileStore::default(),
        }));
        let service_directory = Arc::new(Mutex::new(match state_dir {
            Some(dir) => ServiceDirectory::open(dir)?,
            None => ServiceDirectory::default(),
        }));
        let connectivity = Arc::new(Mutex::new(connectivity_store));
        let extras = Arc::new(Mutex::new(match state_dir {
            Some(dir) => WorkspaceExtrasStore::open(dir)?,
            None => WorkspaceExtrasStore::default(),
        }));
        let dns_config = document.dns.clone();
        let dns_policy_store = match state_dir {
            Some(dir) => DnsPolicyStore::open(dir)?,
            None => DnsPolicyStore::default(),
        };
        let dns_blocklist = Arc::new(Mutex::new(dns_policy_store.blocklist().clone()));
        let dns_policy = Arc::new(Mutex::new(dns_policy_store));
        let dns_stub = if dns_config.stub_enabled && !paused_at_boot {
            Some(DnsStubRuntime::start(
                &dns_config.stub_listen,
                dns_config.upstream.as_deref(),
                Arc::clone(&dns_blocklist),
            )?)
        } else {
            None
        };
        let inner = DaemonInner {
            role,
            profile,
            generation: report.restored_generation,
            config: document,
            policy,
            policy_provenance: evaluation.provenance,
            operations: BTreeMap::new(),
            next_operation: 0,
            events: VecDeque::new(),
            subscribers: Vec::new(),
            next_event_sequence: 0,
            event_epoch: next_event_epoch(clock_ms),
            logs: VecDeque::new(),
            next_log_sequence: 0,
            virtual_ms: 0,
            clock_ms,
            live_clock: None,
            delegations,
            supervisor,
            host,
            journal,
            observability,
            boot_report: report,
            audit,
        };
        let state = Self {
            inner: Arc::new(Mutex::new(inner)),
            services,
            update: None,
            update_source_base: None,
            state_dir: state_dir.map(std::path::PathBuf::from),
            support_bundle_draft: Arc::new(Mutex::new(None)),
            clock,
            transport: Arc::new(Mutex::new(transport)),
            transport_config: messaging_config,
            transport_radio_enabled: radio_enabled,
            transport_lan_discovery: lan_discovery,
            mesh,
            mesh_links,
            mesh_link_identity,
            resources,
            fastpath,
            telemetry,
            support,
            telemetry_ingest,
            host_metrics: Arc::new(Mutex::new(HostMetricsCache::default())),
            contacts,
            service_directory,
            profiles,
            connectivity,
            extras,
            contribution,
            dns_config,
            dns_policy,
            dns_blocklist,
            dns_stub: Arc::new(Mutex::new(dns_stub)),
            revocations: Arc::new(Mutex::new(revocations)),
            support_owners: Arc::new(Mutex::new(load_support_owners(state_dir))),
            workflows: Arc::default(),
        };
        {
            let mut guard = state.lock()?;
            let role_key = guard.role.key().to_string();
            let restored_from_journal = guard.boot_report.restored_from_journal;
            let message = format!(
                "daemon started role={role_key} restored_from_journal={restored_from_journal}"
            );
            push_log(&mut guard, "info", &message);
            if paused_at_boot {
                push_log(
                    &mut guard,
                    "warn",
                    "connectivity paused on startup; transport and sessions disabled",
                );
            }
            if emergency_latched_at_boot {
                push_log(
                    &mut guard,
                    "warn",
                    "emergency stop latch restored; connectivity remains stopped",
                );
            }
            for plugin_id in &skipped_plugins {
                push_log(
                    &mut guard,
                    "warn",
                    &format!("skipped installed plugin {plugin_id} during boot reload"),
                );
            }
            notify(
                &mut guard,
                &ObservabilityEvent::Started {
                    role: role_key,
                    restored_from_journal,
                },
            );
        }
        if emergency_latched_at_boot {
            state.restore_emergency_stop_latch()?;
        }
        let telemetry_config = state.lock()?.config.telemetry.clone();
        if telemetry_config.ingest_enabled && !emergency_latched_at_boot {
            let listen = telemetry_config.ingest_listen.parse().map_err(|error| {
                DaemonError::InvalidConfig(format!("telemetry.ingest_listen is invalid: {error}"))
            })?;
            let token_file = telemetry_config
                .ingest_admin_token_file
                .as_deref()
                .ok_or_else(|| {
                    DaemonError::InvalidConfig(String::from(
                        "telemetry.ingest_enabled requires telemetry.ingest_admin_token_file",
                    ))
                })?;
            let admin_token = crate::telemetry_export::load_admin_token_file(token_file)?;
            let _started = state.start_telemetry_ingest(
                listen,
                telemetry_config.ingest_window_ms,
                telemetry_config.ingest_threshold,
                net_telemetry_collector::CollectorServiceConfig {
                    admin_token: Some(admin_token),
                    ..net_telemetry_collector::CollectorServiceConfig::default()
                },
            )?;
        }
        Ok(state)
    }

    /// Returns the persisted connectivity intent.
    ///
    /// # Errors
    ///
    /// Returns a lock error when the connectivity state mutex is poisoned.
    pub fn connectivity_mode(&self) -> Result<ConnectivityMode, DaemonError> {
        let guard = self
            .connectivity
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("connectivity lock poisoned")))?;
        Ok(guard.mode().clone())
    }

    /// Stops the active DNS stub worker if one is running.
    fn stop_dns_stub(&self) {
        let guard = self
            .dns_stub
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(runtime) = guard.as_ref() {
            runtime.stop();
        }
    }

    /// Starts or restarts the configured DNS stub worker.
    fn start_dns_stub(&self) -> Result<(), DaemonError> {
        if !self.dns_config.stub_enabled {
            return Ok(());
        }
        let mut guard = self
            .dns_stub
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("DNS stub lock poisoned")))?;
        if guard
            .as_ref()
            .is_some_and(|runtime| runtime.status().enabled)
        {
            return Ok(());
        }
        let _previous = guard.take();
        let blocklist =
            {
                let policy = self.dns_policy.lock().map_err(|_| {
                    DaemonError::Operation(String::from("DNS policy lock poisoned"))
                })?;
                let mut shared = self.dns_blocklist.lock().map_err(|_| {
                    DaemonError::Operation(String::from("DNS blocklist lock poisoned"))
                })?;
                *shared = policy.blocklist().clone();
                Arc::clone(&self.dns_blocklist)
            };
        *guard = Some(DnsStubRuntime::start(
            &self.dns_config.stub_listen,
            self.dns_config.upstream.as_deref(),
            blocklist,
        )?);
        Ok(())
    }

    /// Persists paused connectivity intent; requires a configured state directory.
    ///
    /// # Errors
    ///
    /// Returns validation, state-directory, lock, or persistence errors.
    pub fn pause_connectivity(&self, reason: &str, now_ms: u64) -> Result<(), DaemonError> {
        let dir = self.state_dir.as_ref().ok_or_else(|| {
            DaemonError::Operation(String::from("state directory is not configured"))
        })?;
        {
            let mut guard = self
                .connectivity
                .lock()
                .map_err(|_| DaemonError::Operation(String::from("connectivity lock poisoned")))?;
            guard.pause(dir, reason, now_ms)?;
        }
        self.stop_transport_worker()?;
        self.stop_dns_stub();
        let (fast_paths, links) = self.clear_live_sessions()?;
        let message = format!(
            "connectivity paused reason_bytes={} cleared_fast_paths={fast_paths} cleared_mesh_links={links}",
            reason.len()
        );
        if let Ok(mut inner) = self.lock() {
            push_log(&mut inner, "warn", &message);
        }
        Ok(())
    }

    /// Returns whether the durable emergency-stop latch is active.
    fn emergency_stop_is_latched(&self) -> Result<bool, DaemonError> {
        if emergency_stop_latched_on_disk(self.state_dir.as_deref()) {
            return Ok(true);
        }
        let inner = self.lock()?;
        Ok(inner.supervisor.is_emergency_stopped())
    }

    /// Rejects mutating operations while emergency stop remains latched.
    fn require_emergency_stop_cleared(&self) -> Result<(), DaemonError> {
        if self.emergency_stop_is_latched()? {
            return Err(DaemonError::Supervisor(String::from(
                "emergency stop is latched",
            )));
        }
        Ok(())
    }

    /// Re-applies the emergency-stop runtime state after a restart.
    fn restore_emergency_stop_latch(&self) -> Result<(), DaemonError> {
        self.stop_transport_worker()?;
        self.stop_dns_stub();
        self.stop_telemetry_ingest()?;
        let mut guard = self.lock()?;
        if let Ok(mut services) = self.services.lock() {
            services.emergency_stop();
        }
        let inner = &mut *guard;
        if !inner.supervisor.is_emergency_stopped() {
            let DaemonInner {
                supervisor, host, ..
            } = inner;
            let mut hooks = HostEmergencyHooks {
                host: host.as_mut(),
            };
            let _report = supervisor.emergency_stop(&mut hooks);
        }
        Ok(())
    }

    /// Persists the emergency-stop latch when a state directory is configured.
    fn persist_emergency_stop_latch(&self, reason: &str, now_ms: u64) -> Result<(), DaemonError> {
        let Some(dir) = &self.state_dir else {
            return Ok(());
        };
        persist_emergency_stop_latch(dir, reason, now_ms)
    }

    /// Persists online connectivity intent; requires a configured state directory.
    ///
    /// # Errors
    ///
    /// Returns state-directory, lock, or persistence errors.
    pub fn resume_connectivity(&self) -> Result<(), DaemonError> {
        self.require_emergency_stop_cleared()?;
        let dir = self.state_dir.as_ref().ok_or_else(|| {
            DaemonError::Operation(String::from("state directory is not configured"))
        })?;
        self.start_transport_worker()?;
        if let Err(error) = self.start_dns_stub() {
            drop(self.stop_transport_worker());
            return Err(error);
        }
        let mut guard = self
            .connectivity
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("connectivity lock poisoned")))?;
        if let Err(error) = guard.resume(dir) {
            drop(guard);
            drop(self.stop_transport_worker());
            self.stop_dns_stub();
            return Err(error);
        }
        drop(guard);
        if let Ok(mut inner) = self.lock() {
            push_log(&mut inner, "info", "connectivity resumed");
        }
        Ok(())
    }

    /// Returns a snapshot of durable local contact preference records.
    ///
    /// # Errors
    ///
    /// Returns a lock error when the store mutex is poisoned.
    pub fn contacts_snapshot(&self) -> Result<Vec<ContactRecord>, DaemonError> {
        let guard = self
            .contacts
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("contacts state lock poisoned")))?;
        Ok(guard.contacts().to_vec())
    }

    /// Builds current local service descriptors from role/config/share links.
    fn local_service_descriptors_for(
        &self,
        identity: &net_crypto::SignatureKeyPair,
        local_id: &str,
        now_ms: u64,
    ) -> Result<Vec<ServiceDescriptor>, DaemonError> {
        let (media_enabled, vpn_enabled, plugins_enabled) = {
            let inner = self.lock()?;
            (
                inner.config.media.ptt_enabled || inner.config.media.video_enabled,
                inner.config.vpn.enabled,
                inner.config.plugins.enabled,
            )
        };
        let endpoint = net_mesh::EndpointId::from_public_key(identity.public_key().as_bytes())
            .map_or_else(|_| local_id.to_string(), |id| id.to_string());
        let mut descriptors = Vec::new();
        descriptors.push(service_descriptor(
            "chat",
            ServiceKind::Chat,
            "Messages",
            local_id,
            now_ms,
            0,
        )?);
        descriptors.push(service_descriptor(
            "file-transfer",
            ServiceKind::FileTransfer,
            "File transfer",
            &endpoint,
            now_ms,
            0,
        )?);
        if media_enabled {
            descriptors.push(service_descriptor(
                "media",
                ServiceKind::Media,
                "Voice and video calls",
                local_id,
                now_ms,
                0,
            )?);
        }
        if vpn_enabled {
            descriptors.push(service_descriptor(
                "vpn",
                ServiceKind::Vpn,
                "Private VPN",
                &endpoint,
                now_ms,
                0,
            )?);
        }
        if plugins_enabled {
            descriptors.push(service_descriptor(
                "plugins",
                ServiceKind::Plugin,
                "Sandboxed plugins",
                local_id,
                now_ms,
                0,
            )?);
        }
        let share_links = {
            let guard = self.extras.lock().map_err(|_| {
                DaemonError::Operation(String::from("workspace extras lock poisoned"))
            })?;
            guard.share_links().to_vec()
        };
        for link in share_links {
            if descriptors.len() >= MAX_SERVICE_DESCRIPTORS {
                break;
            }
            if link.expires_at_ms != 0 && now_ms >= link.expires_at_ms {
                continue;
            }
            let (kind, prefix) = match link.kind.as_str() {
                "site" => (ServiceKind::Site, "site"),
                "file" => (ServiceKind::FileTransfer, "file"),
                _ => continue,
            };
            let label = if link.label.trim().is_empty() {
                format!("{prefix} share")
            } else {
                link.label.clone()
            };
            let id = format!("{prefix}-{}", link.id);
            descriptors.push(service_descriptor(
                &id,
                kind,
                &label,
                &format!("p2p://share/{}", link.id),
                now_ms,
                link.expires_at_ms,
            )?);
        }
        Ok(descriptors)
    }

    /// Returns the local signed service catalog, minting or updating it if needed.
    ///
    /// # Errors
    ///
    /// Returns lock, validation, signing, or persistence errors.
    pub fn local_service_catalog(
        &self,
        now_ms: u64,
    ) -> Result<Option<SignedServiceCatalog>, DaemonError> {
        let identity = self
            .mesh_link_identity
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("identity lock poisoned")))?
            .clone();
        let Some(identity_key) = identity else {
            return Ok(None);
        };
        let local_id = {
            let inner = self.lock()?;
            inner
                .config
                .node
                .display_name
                .clone()
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| inner.role.key().to_string())
        };
        let descriptors = self.local_service_descriptors_for(&identity_key, &local_id, now_ms)?;
        let mut directory = self
            .service_directory
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("service directory lock poisoned")))?;
        let catalog = directory.ensure_local_catalog(&identity_key, descriptors)?;
        Ok(Some(catalog))
    }

    /// Verifies and records a signed service catalog DHT record from a peer.
    ///
    /// Returns the owner DID string. Stale/replayed sequences are rejected.
    ///
    /// # Errors
    ///
    /// Returns decode, signature, rollback, limit, lock, or persistence errors.
    pub fn ingest_service_descriptor_record(&self, encoded: &[u8]) -> Result<String, DaemonError> {
        let mut directory = self
            .service_directory
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("service directory lock poisoned")))?;
        directory.ingest_record(encoded)
    }

    /// Returns verified, unexpired service descriptors for a contact peer.
    ///
    /// Matches the local identity (DID, endpoint, or messaging id) or a learned
    /// signed catalog by DID or identity-derived endpoint identifier.
    ///
    /// # Errors
    ///
    /// Returns lock, catalog building, or validation errors.
    pub fn service_descriptors_for_peer(
        &self,
        peer: &str,
        now_ms: u64,
    ) -> Result<Vec<net_api::WorkspaceServiceDescriptor>, DaemonError> {
        let trimmed = peer.trim();
        let local_identity = self
            .mesh_link_identity
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("identity lock poisoned")))?
            .clone();
        if let Some(identity) = &local_identity {
            let local_did =
                net_auth::DidKey::from_verifying_key(identity.public_key().clone()).to_did_string();
            let local_endpoint =
                net_mesh::EndpointId::from_public_key(identity.public_key().as_bytes())
                    .map(|id| id.to_string())
                    .ok();
            let local_message_id = {
                let inner = self.lock()?;
                inner
                    .config
                    .node
                    .display_name
                    .clone()
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or_else(|| inner.role.key().to_string())
            };
            if trimmed == local_did
                || local_endpoint.as_deref() == Some(trimmed.to_ascii_lowercase().as_str())
                || trimmed == local_message_id
            {
                let Some(catalog) = self.local_service_catalog(now_ms)? else {
                    return Ok(Vec::new());
                };
                return Ok(workspace_service_descriptors(&catalog, now_ms));
            }
        }
        let directory = self
            .service_directory
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("service directory lock poisoned")))?;
        Ok(directory
            .catalog_for_peer(trimmed)
            .map_or_else(Vec::new, |catalog| {
                workspace_service_descriptors(catalog, now_ms)
            }))
    }

    /// Refreshes locally advertised and cached service descriptors for a contact.
    ///
    /// # Errors
    ///
    /// Returns contact lookup, lock, signing, or persistence errors.
    pub fn refresh_contact_services(&self, peer: &str, now_ms: u64) -> Result<bool, DaemonError> {
        let key = self
            .contacts_snapshot()?
            .iter()
            .find(|contact| contact.peer == peer.trim())
            .map(Self::contact_service_key)
            .ok_or_else(|| DaemonError::Operation(String::from("contact not found")))?;
        let local = self.local_service_catalog(now_ms)?;
        let learned = self
            .service_directory
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("service directory lock poisoned")))?
            .catalog_for_peer(&key)
            .is_some();
        Ok(local.is_some() || learned)
    }

    /// Maps one persisted contact plus discovered descriptors to its API record.
    fn workspace_contact_with_services(
        &self,
        contact: ContactRecord,
        now_ms: u64,
    ) -> Result<net_api::WorkspaceContact, DaemonError> {
        let services = self.contact_services(&contact, now_ms)?;
        Ok(net_api::WorkspaceContact {
            peer: contact.peer,
            petname: contact.petname,
            claimed_name: contact.claimed_name,
            note: contact.note,
            verified: contact.verified,
            blocked: contact.blocked,
            created_at_ms: contact.created_at_ms,
            services,
            endpoint: contact.endpoint,
        })
    }

    /// Returns a snapshot of durable saved connection profiles.
    ///
    /// # Errors
    ///
    /// Returns a lock error when the store mutex is poisoned.
    pub fn profiles_snapshot(&self) -> Result<Vec<ProfileRecord>, DaemonError> {
        let guard = self
            .profiles
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("profiles state lock poisoned")))?;
        Ok(guard.profiles().to_vec())
    }

    /// Adds or updates a local contact preference and persists it when a state directory is set.
    ///
    /// # Errors
    ///
    /// Returns validation, lock, or persistence errors.
    pub fn upsert_contact(
        &self,
        peer: &str,
        petname: &str,
        claimed_name: &str,
        endpoint: &str,
        now_ms: u64,
    ) -> Result<bool, DaemonError> {
        self.upsert_contact_checked(peer, petname, claimed_name, endpoint, false, now_ms)
    }

    /// Sets local verification state for a contact and persists it.
    ///
    /// # Errors
    ///
    /// Returns lookup, lock, or persistence errors.
    pub fn set_contact_verified(&self, peer: &str, verified: bool) -> Result<(), DaemonError> {
        let mut guard = self
            .contacts
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("contacts state lock poisoned")))?;
        guard.set_verified(peer, verified)?;
        if let Some(dir) = &self.state_dir {
            guard.save(dir)?;
        }
        Ok(())
    }

    /// Sets local block state for a contact and persists it.
    ///
    /// # Errors
    ///
    /// Returns lookup, lock, or persistence errors.
    pub fn set_contact_blocked(&self, peer: &str, blocked: bool) -> Result<(), DaemonError> {
        let mut guard = self
            .contacts
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("contacts state lock poisoned")))?;
        guard.set_blocked(peer, blocked)?;
        if let Some(dir) = &self.state_dir {
            guard.save(dir)?;
        }
        let identity = guard.find(peer.trim()).and_then(ContactRecord::identity);
        drop(guard);
        if blocked && let Some(identity) = identity {
            self.enforce_workflow_block(&identity);
        }
        Ok(())
    }

    /// Removes a local contact and persists the result.
    ///
    /// # Errors
    ///
    /// Returns lock or persistence errors.
    pub fn remove_contact(&self, peer: &str) -> Result<bool, DaemonError> {
        let mut guard = self
            .contacts
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("contacts state lock poisoned")))?;
        let removed = guard.remove(peer);
        if removed && let Some(dir) = &self.state_dir {
            guard.save(dir)?;
        }
        Ok(removed)
    }

    /// Saves or replaces a labeled profile patch and persists it.
    ///
    /// # Errors
    ///
    /// Returns validation, limit, lock, or persistence errors.
    pub fn save_workspace_profile(
        &self,
        name: &str,
        description: &str,
        toml: &str,
        now_ms: u64,
    ) -> Result<bool, DaemonError> {
        let mut guard = self
            .profiles
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("profiles state lock poisoned")))?;
        let replaced = guard.save_profile(name, description, toml, now_ms)?;
        if let Some(dir) = &self.state_dir {
            guard.save(dir)?;
        }
        Ok(replaced)
    }

    /// Deletes a saved profile and persists the result.
    ///
    /// # Errors
    ///
    /// Returns lock or persistence errors.
    pub fn delete_workspace_profile(&self, name: &str) -> Result<bool, DaemonError> {
        let mut guard = self
            .profiles
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("profiles state lock poisoned")))?;
        let removed = guard.delete(name);
        if removed && let Some(dir) = &self.state_dir {
            guard.save(dir)?;
        }
        Ok(removed)
    }

    /// Sets the injected daemon clock used by observability timestamps.
    ///
    /// # Errors
    ///
    /// Returns lock errors.
    pub fn set_clock_ms(&self, clock_ms: u64) -> Result<(), DaemonError> {
        let mut inner = self.lock()?;
        inner.clock_ms = clock_ms;
        if inner.live_clock.is_some() {
            inner.live_clock = Some((net_access::channel::monotonic_now(), clock_ms));
        }
        inner.observability.set_clock_ms(clock_ms);
        self.clock.store(clock_ms, Ordering::Relaxed);
        Ok(())
    }

    /// Returns the live automatic frame transport status, when enabled.
    #[must_use]
    pub fn frame_transport_status(&self) -> Option<FrameTransportStatus> {
        let Ok(guard) = self.transport.lock() else {
            return None;
        };
        guard.as_ref().map(|runtime| runtime.status())
    }

    /// Stops the active frame transport worker without discarding its status.
    fn stop_transport_worker(&self) -> Result<(), DaemonError> {
        let guard = self
            .transport
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("transport lock poisoned")))?;
        if let Some(runtime) = guard.as_ref() {
            runtime.stop();
        }
        Ok(())
    }

    /// Wakes the active frame transport worker after outbound work.
    fn wake_transport_worker(&self) {
        if let Ok(guard) = self.transport.lock()
            && let Some(runtime) = guard.as_ref()
        {
            runtime.wake();
        }
    }

    /// Starts or restarts the configured frame transport worker.
    fn start_transport_worker(&self) -> Result<(), DaemonError> {
        let mut guard = self
            .transport
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("transport lock poisoned")))?;
        if guard
            .as_ref()
            .is_some_and(|runtime| runtime.status().enabled)
        {
            return Ok(());
        }
        let _previous = guard.take();
        let started = FrameTransportRuntime::start(
            &self.transport_config,
            self.transport_radio_enabled,
            self.transport_lan_discovery,
            Arc::clone(&self.contacts),
            Arc::clone(&self.services),
            Arc::clone(&self.clock),
            Arc::clone(&self.mesh),
            Arc::clone(&self.mesh_links),
            Arc::clone(&self.mesh_link_identity),
            Arc::clone(&self.resources),
            Arc::clone(&self.contribution),
        )?;
        *guard = started.map(Arc::new);
        Ok(())
    }

    /// Clears active fast-path and mesh-link session state on pause.
    fn clear_live_sessions(&self) -> Result<(usize, usize), DaemonError> {
        self.suspend_workflows();
        let fast_paths = {
            let mut runtime = self
                .fastpath
                .lock()
                .map_err(|_| DaemonError::Operation(String::from("fast-path lock poisoned")))?;
            runtime.clear_all()
        };
        let links = {
            let mut runtime = self
                .mesh_links
                .lock()
                .map_err(|_| DaemonError::Operation(String::from("mesh-link lock poisoned")))?;
            runtime.clear_sessions()
        };
        Ok((fast_paths, links))
    }

    /// Returns host metric samples, refreshing at most once per cache TTL.
    #[allow(
        clippy::disallowed_methods,
        reason = "host metrics cache TTL uses monotonic wall time independent of the injected daemon virtual clock"
    )]
    fn cached_host_metrics(&self) -> Vec<net_obs::MetricSample> {
        let Ok(mut cache) = self.host_metrics.lock() else {
            return collect_host_metrics("netd");
        };
        let stale = cache
            .collected_at
            .is_none_or(|collected_at| collected_at.elapsed() >= HOST_METRICS_TTL);
        if stale {
            cache.samples = collect_host_metrics("netd");
            cache.collected_at = Some(Instant::now());
        }
        cache.samples.clone()
    }

    /// Attaches a configured live signed-update engine.
    #[must_use]
    pub fn with_update_engine(mut self, engine: net_update::UpdateEngine) -> Self {
        self.update = Some(Arc::new(Mutex::new(engine)));
        self
    }

    /// Attaches the allowlisted update-source base URL.
    #[must_use]
    pub fn with_update_source_base(mut self, source_base: Option<String>) -> Self {
        self.update_source_base = source_base;
        self
    }

    /// Plans a signed release update through the live update engine.
    ///
    /// # Errors
    ///
    /// Returns configuration, manifest, signature, channel, rollback, slot, or
    /// lock errors.
    pub fn plan_signed_update(
        &self,
        signed_manifest_json: &str,
        manifest_url: &str,
    ) -> Result<UpdatePlanResponse, DaemonError> {
        let signed = resolve_signed_manifest(
            signed_manifest_json,
            manifest_url,
            self.update_source_base.as_deref(),
        )?;
        let engine = self.update.as_ref().ok_or_else(|| {
            DaemonError::Update(String::from("update control plane is not configured"))
        })?;
        let plan = {
            let guard = engine
                .lock()
                .map_err(|_| DaemonError::Operation(String::from("update engine lock poisoned")))?;
            guard.plan(&signed)?
        };
        self.authz_note_plan(manifest_url, &signed);
        let response = plan_to_api(&plan);
        let message = format!(
            "update plan release_id={} channel={} action={} stored_counter={} proposed_counter={}",
            response.release_id,
            response.channel,
            response.action,
            response.stored_counter,
            response.proposed_counter
        );
        {
            let mut inner = self.lock()?;
            push_log(&mut inner, "info", &message);
        }
        Ok(response)
    }

    /// Applies a signed release update through the live update engine.
    ///
    /// # Errors
    ///
    /// Returns configuration, artifact, manifest, signature, channel,
    /// rollback, slot, health, counter, or lock errors.
    pub fn apply_signed_update(
        &self,
        signed_manifest_json: &str,
        manifest_url: &str,
        artifact: &[u8],
        artifact_path: &str,
        artifact_url: &str,
    ) -> Result<ApplyUpdateResponse, DaemonError> {
        self.require_emergency_stop_cleared()?;
        let signed = resolve_signed_manifest(
            signed_manifest_json,
            manifest_url,
            self.update_source_base.as_deref(),
        )?;
        self.authz_check_plan(manifest_url, &signed)?;
        let artifact_bytes = resolve_update_artifact(
            artifact,
            artifact_path,
            artifact_url,
            self.update_source_base.as_deref(),
        )?;
        let engine = self.update.as_ref().ok_or_else(|| {
            DaemonError::Update(String::from("update control plane is not configured"))
        })?;
        let outcome = {
            let mut guard = engine
                .lock()
                .map_err(|_| DaemonError::Operation(String::from("update engine lock poisoned")))?;
            let outcome = guard.apply(&signed, &artifact_bytes)?;
            let stored_counter = guard.stored_counter()?;
            (outcome, stored_counter)
        };
        let response = apply_outcome_to_api(&outcome.0, outcome.1);
        let message = if response.activated {
            format!(
                "update activated slot={} release_id={} counter={} previous={}",
                response.slot,
                response
                    .release
                    .as_ref()
                    .map_or("", |release| release.release_id.as_str()),
                response.stored_counter,
                response
                    .previous
                    .as_ref()
                    .map_or("<none>", |release| release.release_id.as_str())
            )
        } else {
            format!(
                "update rolled back slot={} restored={} cause={}",
                response.slot,
                response
                    .release
                    .as_ref()
                    .map_or("<none>", |release| release.release_id.as_str()),
                response.cause
            )
        };
        {
            let mut inner = self.lock()?;
            let level = if response.activated { "info" } else { "warn" };
            push_log(&mut inner, level, &message);
        }
        Ok(response)
    }

    /// Returns comprehensive service diagnostics/metrics.
    ///
    /// # Errors
    ///
    /// Returns lock, update, host, or serialization errors.
    #[allow(
        clippy::too_many_lines,
        reason = "diagnostics snapshot assembles service metadata, subsystem health, runtime/update metrics, and logs in one deterministic response"
    )]
    pub fn diagnostics_snapshot(&self) -> Result<DiagnosticsSnapshot, DaemonError> {
        let decision_ms = self.lock()?.decision_ms();
        let (
            role,
            generation,
            virtual_ms,
            logs,
            subscriber_count,
            workload_count,
            obs,
            host_available,
        ) = {
            let inner = self.lock()?;
            let obs = inner.observability.diagnostics();
            let host_available = inner.host.snapshot().is_ok();
            let log_total = inner.logs.len();
            let log_start = log_total.saturating_sub(200);
            let mut logs = Vec::with_capacity(log_total.saturating_sub(log_start));
            logs.extend(inner.logs.iter().skip(log_start).cloned());
            (
                inner.role.key().to_string(),
                inner.generation,
                inner.virtual_ms,
                logs,
                u64::try_from(inner.subscribers.len()).unwrap_or(u64::MAX),
                u64::try_from(inner.supervisor.workloads().len()).unwrap_or(u64::MAX),
                obs,
                host_available,
            )
        };
        let fast_path_sessions = self
            .fastpath
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("fast-path lock poisoned")))?
            .statuses();
        let telemetry_consent = self
            .telemetry
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("telemetry lock poisoned")))?
            .status(decision_ms);
        let (support_summary, support_inbox_id) = {
            let support = self
                .support
                .lock()
                .map_err(|_| DaemonError::Operation(String::from("support lock poisoned")))?;
            (support.summary(decision_ms), support.inbox_id().to_string())
        };
        let telemetry_ingest = self
            .telemetry_ingest
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("telemetry ingest lock poisoned")))?
            .as_ref()
            .map(TelemetryIngestRuntime::status);
        let (mesh_detail, mesh_counters, mesh_interfaces, mesh_paths) = {
            let mesh = self
                .mesh
                .lock()
                .map_err(|_| DaemonError::Operation(String::from("mesh binding lock poisoned")))?;
            (
                mesh.diagnostics_detail(),
                mesh.counters(),
                u64::try_from(mesh.registry().interfaces().len()).unwrap_or(u64::MAX),
                mesh.paths_at(decision_ms)
                    .into_iter()
                    .map(|path| net_api::MeshPathInfo {
                        destination: path.destination,
                        next_hop: path.next_hop,
                        interface_id: path.interface,
                        hops: u32::from(path.hops),
                        sequence: path.sequence,
                        expires_at_ms: path.expires_at_ms,
                    })
                    .collect(),
            )
        };
        let resource_transfers = self
            .resources
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("resource runtime lock poisoned")))?
            .statuses();
        let mesh_link_sessions = self
            .mesh_links
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("mesh-link lock poisoned")))?
            .session_endpoints()
            .into_iter()
            .map(|endpoint| endpoint.to_string())
            .collect();
        let service_snapshot = self.service_snapshot().ok();
        let update_summary = self.update_diagnostics()?;
        let transport_status = self.frame_transport_status();
        let mut metrics: Vec<DiagnosticsMetric> = obs
            .metrics
            .iter()
            .map(diagnostics_metric_from_sample)
            .collect();
        for sample in self.cached_host_metrics() {
            metrics.push(diagnostics_metric_from_sample(&sample));
        }
        push_runtime_metric(&mut metrics, "daemon_config_generation", generation);
        push_runtime_metric(
            &mut metrics,
            "daemon_log_lines",
            u64::try_from(logs.len()).unwrap_or(u64::MAX),
        );
        push_runtime_metric(&mut metrics, "daemon_subscribers", subscriber_count);
        push_runtime_metric(&mut metrics, "daemon_workloads", workload_count);
        push_runtime_metric(
            &mut metrics,
            "daemon_observability_logs",
            u64::try_from(obs.log_count).unwrap_or(u64::MAX),
        );
        push_runtime_metric(&mut metrics, "daemon_mesh_interfaces", mesh_interfaces);
        push_runtime_metric(&mut metrics, "daemon_mesh_received", mesh_counters.received);
        push_runtime_metric(
            &mut metrics,
            "daemon_mesh_delivered",
            mesh_counters.delivered,
        );
        push_runtime_metric(
            &mut metrics,
            "daemon_mesh_forwarded",
            mesh_counters.forwarded,
        );
        push_runtime_metric(&mut metrics, "daemon_mesh_flooded", mesh_counters.flooded);
        push_runtime_metric(&mut metrics, "daemon_mesh_dropped", mesh_counters.dropped);
        push_runtime_metric(&mut metrics, "daemon_mesh_errors", mesh_counters.errors);
        if let Some(snapshot) = &service_snapshot {
            push_runtime_metric(
                &mut metrics,
                "daemon_blob_count",
                u64::try_from(snapshot.blob_count).unwrap_or(u64::MAX),
            );
            push_runtime_metric(&mut metrics, "daemon_blob_bytes", snapshot.blob_bytes);
            push_runtime_metric(
                &mut metrics,
                "daemon_sync_documents",
                u64::try_from(snapshot.sync_documents).unwrap_or(u64::MAX),
            );
            push_runtime_metric(
                &mut metrics,
                "daemon_sync_events",
                u64::try_from(snapshot.sync_events).unwrap_or(u64::MAX),
            );
            push_runtime_metric(
                &mut metrics,
                "daemon_dtn_entries",
                u64::try_from(snapshot.dtn_entries).unwrap_or(u64::MAX),
            );
            push_runtime_metric(
                &mut metrics,
                "daemon_store_forward_entries",
                u64::try_from(snapshot.store_forward_entries).unwrap_or(u64::MAX),
            );
            push_runtime_metric(
                &mut metrics,
                "daemon_store_forward_bytes",
                u64::try_from(snapshot.store_forward_bytes).unwrap_or(u64::MAX),
            );
            push_runtime_metric(
                &mut metrics,
                "daemon_store_forward_max_bytes",
                snapshot.store_forward_max_bytes,
            );
            push_runtime_metric(
                &mut metrics,
                "daemon_store_forward_max_entries",
                u64::from(snapshot.store_forward_max_entries),
            );
            push_runtime_metric(
                &mut metrics,
                "daemon_store_forward_message_expiry_secs",
                snapshot.store_forward_message_expiry_secs,
            );
            push_runtime_metric(
                &mut metrics,
                "daemon_plugins",
                u64::try_from(snapshot.plugins).unwrap_or(u64::MAX),
            );
        }
        let radio_status = service_snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.radio.clone());
        if let Some(radio) = &radio_status {
            push_runtime_metric(
                &mut metrics,
                "daemon_radio_attached",
                u64::from(radio.attached),
            );
            push_runtime_metric(&mut metrics, "daemon_radio_tx_frames", radio.tx_frames);
            push_runtime_metric(&mut metrics, "daemon_radio_rx_frames", radio.rx_frames);
            push_runtime_metric(&mut metrics, "daemon_radio_tx_errors", radio.tx_errors);
            push_runtime_metric(&mut metrics, "daemon_radio_rx_dropped", radio.rx_dropped);
            push_runtime_metric(
                &mut metrics,
                "daemon_radio_rx_queue",
                u64::try_from(radio.rx_queue).unwrap_or(u64::MAX),
            );
        }
        if let Some(transport) = &transport_status {
            push_runtime_metric(
                &mut metrics,
                "daemon_messaging_tx_frames",
                transport.tx_frames,
            );
            push_runtime_metric(
                &mut metrics,
                "daemon_messaging_rx_frames",
                transport.rx_frames,
            );
            push_runtime_metric(
                &mut metrics,
                "daemon_messaging_tx_errors",
                transport.tx_errors,
            );
            push_runtime_metric(
                &mut metrics,
                "daemon_messaging_rx_errors",
                transport.rx_errors,
            );
            push_runtime_metric(
                &mut metrics,
                "daemon_messaging_ingested_frames",
                transport.ingested_frames,
            );
        }
        metrics.sort_by(|left, right| {
            (&left.name, &left.kind, &left.value).cmp(&(&right.name, &right.kind, &right.value))
        });
        let state_dir = self
            .state_dir
            .as_ref()
            .map_or_default(|path| path.display().to_string());
        let service = DiagnosticsService {
            name: String::from("netd"),
            version: String::from(env!("CARGO_PKG_VERSION")),
            role: role.clone(),
            pid: std::process::id(),
            target: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            state_dir,
            telemetry_enabled: obs.telemetry_enabled,
            telemetry_mode: obs.telemetry_mode.clone(),
            update_configured: self.update.is_some(),
        };
        let fast_path_attached = fast_path_sessions
            .iter()
            .filter(|session| session.tun_attached)
            .count();
        let fast_path_to_quic = fast_path_sessions.iter().fold(0_u64, |total, session| {
            total.saturating_add(session.datagrams_to_quic)
        });
        let fast_path_from_quic = fast_path_sessions.iter().fold(0_u64, |total, session| {
            total.saturating_add(session.datagrams_from_quic)
        });
        let mut subsystems = vec![
            DiagnosticsSubsystem {
                name: String::from("daemon"),
                status: String::from("ok"),
                detail: format!("role={role} generation={generation}"),
            },
            DiagnosticsSubsystem {
                name: String::from("workloads"),
                status: String::from("ok"),
                detail: format!("count={workload_count}"),
            },
            DiagnosticsSubsystem {
                name: String::from("observability"),
                status: if obs.telemetry_enabled {
                    String::from("ok")
                } else {
                    String::from("disabled")
                },
                detail: format!(
                    "telemetry={} logs={} qlog_records={}",
                    obs.telemetry_mode, obs.log_count, obs.qlog_retained_records
                ),
            },
        ];
        if self.update.is_some() {
            subsystems.push(DiagnosticsSubsystem {
                name: String::from("update"),
                status: String::from("ok"),
                detail: format!(
                    "channel={} counter={} source_configured={}",
                    update_summary.allowed_channel,
                    update_summary.stored_counter,
                    update_summary.source_configured
                ),
            });
        } else {
            subsystems.push(DiagnosticsSubsystem {
                name: String::from("update"),
                status: String::from("disabled"),
                detail: String::from("update control plane not configured"),
            });
        }
        if let Some(radio) = &radio_status {
            subsystems.push(DiagnosticsSubsystem {
                name: String::from("radio"),
                status: if radio.attached {
                    String::from("ok")
                } else {
                    String::from("degraded")
                },
                detail: radio.detail(),
            });
        } else {
            subsystems.push(DiagnosticsSubsystem {
                name: String::from("radio"),
                status: String::from("disabled"),
                detail: String::from("external radio modem not configured"),
            });
        }
        subsystems.push(DiagnosticsSubsystem {
            name: String::from("mesh"),
            status: if mesh_interfaces > 0 {
                String::from("ok")
            } else {
                String::from("disabled")
            },
            detail: mesh_detail,
        });
        if let Some(snapshot) = &service_snapshot
            && let Some(location) = &snapshot.store_forward_location
        {
            subsystems.push(DiagnosticsSubsystem {
                name: String::from("store-forward"),
                status: String::from("ok"),
                detail: format!(
                    "location={} entries={}/{} bytes={}/{} message_expiry_secs={}",
                    location.display(),
                    snapshot.store_forward_entries,
                    snapshot.store_forward_max_entries,
                    snapshot.store_forward_bytes,
                    snapshot.store_forward_max_bytes,
                    snapshot.store_forward_message_expiry_secs
                ),
            });
        } else {
            subsystems.push(DiagnosticsSubsystem {
                name: String::from("store-forward"),
                status: String::from("disabled"),
                detail: String::from("store-and-forward runtime not configured"),
            });
        }
        if let Some(transport) = &transport_status {
            subsystems.push(DiagnosticsSubsystem {
                name: String::from("frame-transport"),
                status: String::from("ok"),
                detail: transport.detail(),
            });
        } else {
            subsystems.push(DiagnosticsSubsystem {
                name: String::from("frame-transport"),
                status: String::from("disabled"),
                detail: String::from("automatic UDP/radio frame transport not configured"),
            });
        }
        subsystems.push(DiagnosticsSubsystem {
            name: String::from("fast-path"),
            status: if fast_path_sessions.is_empty() {
                String::from("disabled")
            } else {
                String::from("ok")
            },
            detail: format!(
                "sessions={} tun_attached={} datagrams_to_quic={} datagrams_from_quic={}",
                fast_path_sessions.len(),
                fast_path_attached,
                fast_path_to_quic,
                fast_path_from_quic
            ),
        });
        subsystems.push(DiagnosticsSubsystem {
            name: String::from("host"),
            status: if host_available {
                String::from("ok")
            } else {
                String::from("degraded")
            },
            detail: String::from("host network interface snapshot"),
        });
        Ok(DiagnosticsSnapshot {
            service: Some(service),
            config_generation: generation,
            virtual_time_ms: virtual_ms,
            subsystems,
            metrics,
            logs,
            qlog_retained_records: obs.qlog_retained_records,
            qlog_retained_bytes: obs.qlog_retained_bytes,
            qlog_anomaly_records: obs.qlog_anomaly_records,
            qlog_dropped: obs.qlog_dropped,
            update: Some(update_summary),
            workload_count,
            subscriber_count,
            mesh_paths,
            resource_transfers: resource_transfers
                .into_iter()
                .map(|row| net_api::ResourceTransferInfo {
                    resource_id: row.resource_id,
                    direction: row.direction,
                    state: row.state,
                    chunks_received: row.chunks_received,
                    chunks_total: row.chunks_total,
                    bytes_received: row.bytes_received,
                    total_bytes: row.total_bytes,
                })
                .collect(),
            fast_path_sessions: fast_path_sessions
                .into_iter()
                .map(|row| net_api::FastPathSessionInfo {
                    session_id: row.session_id,
                    path: row.path,
                    remote: row.remote,
                    peer_key_prefix: row.peer_key_prefix,
                    tun_attached: row.tun_attached,
                    tun_mtu: u32::try_from(row.tun_mtu).unwrap_or(u32::MAX),
                    datagrams_to_quic: row.datagrams_to_quic,
                    datagrams_from_quic: row.datagrams_from_quic,
                })
                .collect(),
            telemetry_consent: Some(TelemetryConsentInfo {
                active: telemetry_consent.active,
                private_export: telemetry_consent.private_export,
                public_publish: telemetry_consent.public_publish,
                public_fields: telemetry_consent.public_fields,
                expires_at_ms: telemetry_consent.expires_at_ms,
                digest_hex: telemetry_consent.digest_hex,
            }),
            support_inbox: Some(SupportInboxInfo {
                inbox_id: support_inbox_id,
                pending_bundles: u64::try_from(support_summary.pending_bundles).unwrap_or(u64::MAX),
                active_invites: u64::try_from(support_summary.active_invites).unwrap_or(u64::MAX),
                authorized_readers: u64::try_from(support_summary.authorized_readers)
                    .unwrap_or(u64::MAX),
            }),
            telemetry_ingest: telemetry_ingest.map(|status| net_api::TelemetryIngestInfo {
                running: status.running,
                listen: status.listen,
                window_ms: status.window_ms,
                threshold: status.threshold,
                requests: status.requests,
                accepted: status.accepted,
                rejected: status.rejected,
            }),
            mesh_link_sessions,
        })
    }

    /// Builds the update diagnostics summary.
    fn update_diagnostics(&self) -> Result<DiagnosticsUpdateSummary, DaemonError> {
        let Some(engine) = self.update.as_ref() else {
            return Ok(DiagnosticsUpdateSummary {
                configured: false,
                source_configured: self.update_source_base.is_some(),
                allowed_channel: String::new(),
                active_slot: String::new(),
                active_release_id: String::new(),
                stored_counter: 0,
            });
        };
        let guard = engine
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("update engine lock poisoned")))?;
        let active = guard.active_release()?;
        Ok(DiagnosticsUpdateSummary {
            configured: true,
            source_configured: self.update_source_base.is_some(),
            allowed_channel: guard.allowed_channel().as_str().to_string(),
            active_slot: active
                .as_ref()
                .map_or_else(String::new, |release| release.slot.as_str().to_string()),
            active_release_id: active
                .as_ref()
                .map_or_else(String::new, |release| release.release_id.clone()),
            stored_counter: guard.stored_counter()?,
        })
    }

    /// Builds redacted artifacts for a support bundle.
    fn support_bundle_artifacts(&self) -> Result<Vec<SupportArtifact>, DaemonError> {
        let diagnostics = self.diagnostics_snapshot()?;
        let diagnostics_json = serde_json::to_string_pretty(&diagnostics)
            .map_err(|error| DaemonError::Observability(error.to_string()))?;
        let config_json = {
            let inner = self.lock()?;
            serde_json::to_string_pretty(&inner.config)
                .map_err(|error| DaemonError::Observability(error.to_string()))?
        };
        let logs_json = {
            let inner = self.lock()?;
            let start = inner.logs.len().saturating_sub(500);
            let logs: Vec<LogLine> = inner.logs.iter().skip(start).cloned().collect();
            serde_json::to_string_pretty(&logs)
                .map_err(|error| DaemonError::Observability(error.to_string()))?
        };
        let host_json = {
            let inner = self.lock()?;
            let snapshot = inner.host.snapshot()?;
            serde_json::to_string_pretty(&snapshot)
                .map_err(|error| DaemonError::Observability(error.to_string()))?
        };
        let workloads_json = {
            let inner = self.lock()?;
            let workloads: Vec<serde_json::Value> = inner
                .supervisor
                .workloads()
                .into_iter()
                .map(|workload| {
                    serde_json::json!({
                        "id": workload.id,
                        "kind": workload.kind.name(),
                        "state": workload.state.name(),
                        "restart_count": workload.restart_count,
                        "cause": workload.last_cause,
                    })
                })
                .collect();
            serde_json::to_string_pretty(&workloads)
                .map_err(|error| DaemonError::Observability(error.to_string()))?
        };
        let service_json = self
            .service_snapshot()
            .ok()
            .and_then(|snapshot| {
                serde_json::to_string_pretty(&serde_json::json!({
                    "state_dir": snapshot.state_dir.map(|path| path.display().to_string()),
                    "site_manifests": snapshot.site_manifests,
                    "site_aliases": snapshot.site_aliases,
                    "blob_count": snapshot.blob_count,
                    "blob_bytes": snapshot.blob_bytes,
                    "sync_documents": snapshot.sync_documents,
                    "sync_events": snapshot.sync_events,
                    "dtn_entries": snapshot.dtn_entries,
                    "dtn_sneakernet_bundles": snapshot.dtn_sneakernet_bundles,
                    "dtn_ledger_sequence": snapshot.dtn_ledger_sequence,
                    "store_forward_location": snapshot.store_forward_location.as_ref().map(|path| path.display().to_string()),
                    "store_forward_entries": snapshot.store_forward_entries,
                    "store_forward_bytes": snapshot.store_forward_bytes,
                    "store_forward_max_bytes": snapshot.store_forward_max_bytes,
                    "store_forward_max_entries": snapshot.store_forward_max_entries,
                    "store_forward_message_expiry_secs": snapshot.store_forward_message_expiry_secs,
                    "gateway_addr": snapshot.gateway_addr.map(|addr| addr.to_string()),
                    "plugins": snapshot.plugins,
                }))
                .ok()
            })
            .unwrap_or_else(|| String::from("{}"));
        Ok(vec![
            SupportArtifact::new("diagnostics.json", "application/json", &diagnostics_json),
            SupportArtifact::new("config.json", "application/json", &config_json),
            SupportArtifact::new("logs.json", "application/json", &logs_json),
            SupportArtifact::new("host.json", "application/json", &host_json),
            SupportArtifact::new("service.json", "application/json", &service_json),
            SupportArtifact::new("workloads.json", "application/json", &workloads_json),
        ])
    }

    /// Prepares a redacted support-bundle preview.
    ///
    /// # Errors
    ///
    /// Returns bundle/redaction/state errors.
    pub fn prepare_support_bundle_native(
        &self,
    ) -> Result<SupportBundlePreviewResponse, DaemonError> {
        let artifacts = self.support_bundle_artifacts()?;
        let draft = SupportBundleDraft::assemble(&artifacts)?;
        let preview = draft.review()?;
        {
            let mut stored = self.support_bundle_draft.lock().map_err(|_| {
                DaemonError::Operation(String::from("support bundle lock poisoned"))
            })?;
            *stored = Some(draft);
        }
        Ok(SupportBundlePreviewResponse {
            artifact_names: preview.artifact_names,
            digest_hex: preview.digest_hex,
            ready_for_approval: preview.ready_for_approval,
            redactions: Some(redaction_summary_to_api(&preview.redactions)),
        })
    }

    /// Writes an approved support bundle after digest/reviewer validation.
    ///
    /// # Errors
    ///
    /// Returns bundle/redaction/digest/state errors.
    pub fn write_support_bundle_native(
        &self,
        reviewer: &str,
        expected_digest_hex: &str,
    ) -> Result<WriteSupportBundleResponse, DaemonError> {
        let state_dir = self.state_dir.as_ref().ok_or_else(|| {
            DaemonError::Observability(String::from(
                "support bundle export requires a persistent --state-dir",
            ))
        })?;
        let draft = {
            let stored = self.support_bundle_draft.lock().map_err(|_| {
                DaemonError::Operation(String::from("support bundle lock poisoned"))
            })?;
            stored.clone().ok_or_else(|| {
                DaemonError::Observability(String::from(
                    "prepare a support bundle preview before writing it",
                ))
            })?
        };
        let preview = draft.review()?;
        if preview.digest_hex != expected_digest_hex.trim() {
            return Err(DaemonError::Observability(String::from(
                "support bundle digest does not match the reviewed preview",
            )));
        }
        let virtual_ms = self.lock()?.decision_ms();
        let approved = draft.approve(reviewer, virtual_ms)?;
        let digest_prefix: String = approved.digest_hex().chars().take(12).collect();
        let output_dir = state_dir
            .join("support-bundles")
            .join(format!("bundle-{digest_prefix}"));
        let written_dir = approved.write_to_dir(&output_dir)?;
        let manifest_path = written_dir.join("bundle-manifest.json");
        Ok(WriteSupportBundleResponse {
            output_dir: written_dir.display().to_string(),
            manifest_path: manifest_path.display().to_string(),
            artifact_names: preview.artifact_names,
            digest_hex: approved.digest_hex(),
            reviewer: approved.reviewer().to_string(),
            redactions: Some(redaction_summary_to_api(approved.redactions())),
        })
    }

    /// Starts an outbound constrained resource transfer to `destination`.
    ///
    /// # Errors
    ///
    /// Returns an operation error if the resource runtime lock is poisoned or
    /// the content cannot be offered.
    pub fn start_resource_transfer_native(
        &self,
        destination: net_mesh::EndpointId,
        content: Vec<u8>,
    ) -> Result<String, DaemonError> {
        if self
            .contacts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_blocked(&destination.to_string())
        {
            return Err(DaemonError::PolicyRefused(String::from(
                "this identity is blocked",
            )));
        }
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("resource runtime lock poisoned")))?;
        resources
            .start_outgoing(destination, content)
            .map_err(|error| DaemonError::Operation(error.to_string()))
    }

    /// Returns constrained resource transfer status rows.
    ///
    /// # Errors
    ///
    /// Returns an operation error if the resource runtime lock is poisoned.
    pub fn resource_transfers(&self) -> Result<Vec<ResourceTransferStatus>, DaemonError> {
        let resources = self
            .resources
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("resource runtime lock poisoned")))?;
        Ok(resources.statuses())
    }

    /// Configures the local mesh endpoint derived from the node identity.
    ///
    /// # Errors
    ///
    /// Returns an operation error if the mesh router cannot be configured or
    /// the daemon state lock is poisoned.
    pub fn set_mesh_local_endpoint(
        &self,
        endpoint: net_mesh::EndpointId,
    ) -> Result<(), DaemonError> {
        let mut mesh = self
            .mesh
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("mesh binding lock poisoned")))?;
        mesh.set_local_endpoint(endpoint)
            .map_err(|error| DaemonError::Operation(error.to_string()))
    }

    /// Configures the identity-derived mesh endpoint accepted as a local
    /// messaging destination alongside the display identity.
    ///
    /// # Errors
    ///
    /// Returns a service operation or lock error.
    pub fn set_messaging_local_endpoint(&self, endpoint: &str) -> Result<(), DaemonError> {
        self.with_services(|services| {
            services.set_messaging_local_endpoint(Some(endpoint.to_string()));
            Ok(())
        })
    }

    /// Starts an authenticated mesh link handshake to `destination` and queues
    /// chunked hello frames as mesh link packets.
    ///
    /// # Errors
    ///
    /// Returns link state, routing, or lock errors.
    pub fn mesh_link_initiate(
        &self,
        identity: &net_crypto::SignatureKeyPair,
        destination: net_mesh::EndpointId,
        now_ms: u64,
    ) -> Result<(), DaemonError> {
        let chunks = {
            let mut links = self
                .mesh_links
                .lock()
                .map_err(|_| DaemonError::Operation(String::from("mesh link lock poisoned")))?;
            links
                .initiate(identity, destination)
                .map_err(|error| DaemonError::Operation(error.to_string()))?
        };
        let mut mesh = self
            .mesh
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("mesh binding lock poisoned")))?;
        for chunk in chunks {
            if let Err(error) = mesh.originate_link(destination, chunk, now_ms) {
                let _ignored = mesh.originate_path_request(destination);
                return Err(DaemonError::Operation(error.to_string()));
            }
        }
        Ok(())
    }

    /// Processes one inbound mesh link payload, queueing handshake replies and
    /// decrypting established-session data frames.
    ///
    /// # Errors
    ///
    /// Returns link authentication/state, routing, or lock errors.
    pub fn mesh_link_receive(
        &self,
        source: net_mesh::EndpointId,
        payload: &[u8],
        identity: &net_crypto::SignatureKeyPair,
        now_ms: u64,
    ) -> Result<crate::mesh_link::LinkEvent, DaemonError> {
        let event = {
            let mut links = self
                .mesh_links
                .lock()
                .map_err(|_| DaemonError::Operation(String::from("mesh link lock poisoned")))?;
            links
                .handle_inbound(source, payload, identity)
                .map_err(|error| DaemonError::Operation(error.to_string()))?
        };
        if let crate::mesh_link::LinkEvent::HandshakeReply { remote, chunks } = &event {
            let mut mesh = self
                .mesh
                .lock()
                .map_err(|_| DaemonError::Operation(String::from("mesh binding lock poisoned")))?;
            for chunk in chunks {
                let _sequence = mesh
                    .originate_link(*remote, chunk.clone(), now_ms)
                    .map_err(|error| DaemonError::Operation(error.to_string()))?;
            }
        }
        Ok(event)
    }

    /// Encrypts and queues one application payload on an established mesh link.
    ///
    /// # Errors
    ///
    /// Returns session, routing, or lock errors.
    pub fn mesh_link_send(
        &self,
        remote: net_mesh::EndpointId,
        payload: &[u8],
        now_ms: u64,
    ) -> Result<(), DaemonError> {
        let frame = {
            let mut links = self
                .mesh_links
                .lock()
                .map_err(|_| DaemonError::Operation(String::from("mesh link lock poisoned")))?;
            links
                .seal(remote, payload)
                .map_err(|error| DaemonError::Operation(error.to_string()))?
        };
        let mut mesh = self
            .mesh
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("mesh binding lock poisoned")))?;
        let _sequence = mesh
            .originate_link(remote, frame, now_ms)
            .map_err(|error| DaemonError::Operation(error.to_string()))?;
        Ok(())
    }

    /// Returns mesh link session/counter status.
    ///
    /// # Errors
    ///
    /// Returns an error if the mesh link lock is poisoned.
    pub fn mesh_link_status(&self) -> Result<crate::mesh_link::MeshLinkStatus, DaemonError> {
        let links = self
            .mesh_links
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("mesh link lock poisoned")))?;
        Ok(links.status())
    }

    /// Installs the node signing identity used for inbound mesh link
    /// handshakes processed by the transport worker.
    ///
    /// # Errors
    ///
    /// Returns an operation error if the identity lock is poisoned.
    pub fn set_mesh_link_identity(
        &self,
        identity: Arc<net_crypto::SignatureKeyPair>,
    ) -> Result<(), DaemonError> {
        let mut slot = self.mesh_link_identity.lock().map_err(|_| {
            DaemonError::Operation(String::from("mesh link identity lock poisoned"))
        })?;
        *slot = Some(identity);
        Ok(())
    }

    /// Drains bounded decrypted mesh link data payloads received by the
    /// transport worker.
    ///
    /// # Errors
    ///
    /// Returns an error if the mesh link lock is poisoned.
    pub fn drain_mesh_link_data(
        &self,
    ) -> Result<Vec<(net_mesh::EndpointId, Vec<u8>)>, DaemonError> {
        let mut links = self
            .mesh_links
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("mesh link lock poisoned")))?;
        Ok(links.drain_received_data())
    }

    /// Returns a compact diagnostics detail line for the mesh binding.
    ///
    /// # Errors
    ///
    /// Returns an error if the mesh binding lock is poisoned.
    pub fn mesh_diagnostics_detail(&self) -> Result<String, DaemonError> {
        let mesh = self
            .mesh
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("mesh binding lock poisoned")))?;
        Ok(mesh.diagnostics_detail())
    }

    /// Returns this daemon's local mesh endpoint, when identity is configured.
    ///
    /// # Errors
    ///
    /// Returns a lock error if the mesh binding is poisoned.
    pub fn mesh_local_endpoint(&self) -> Result<Option<net_mesh::EndpointId>, DaemonError> {
        let mesh = self
            .mesh
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("mesh binding lock poisoned")))?;
        Ok(mesh.local_endpoint())
    }

    /// Returns unexpired learned mesh paths for API/UI display.
    ///
    /// # Errors
    ///
    /// Returns an error if the mesh binding lock is poisoned.
    pub fn mesh_paths(&self, now_ms: u64) -> Result<Vec<crate::mesh::MeshPathInfo>, DaemonError> {
        let mesh = self
            .mesh
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("mesh binding lock poisoned")))?;
        Ok(mesh.paths_at(now_ms))
    }

    /// Returns the configured mesh interface registry entries.
    ///
    /// # Errors
    ///
    /// Returns an error if the mesh binding lock is poisoned.
    pub fn mesh_interfaces(&self) -> Result<Vec<crate::mesh::MeshInterface>, DaemonError> {
        let mesh = self
            .mesh
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("mesh binding lock poisoned")))?;
        Ok(mesh.registry().interfaces().to_vec())
    }

    /// Enqueues one pending capability delegation for control-plane review.
    ///
    /// Duplicate delegation ids are idempotent and return `false`. The pending
    /// inbox is bounded to 256 records.
    ///
    /// # Errors
    ///
    /// Returns an invalid-config error for a missing/oversized id or an
    /// operation error when the pending inbox is full.
    pub fn enqueue_delegation(
        &self,
        record: net_api::DelegationRecord,
    ) -> Result<bool, DaemonError> {
        if record.id.trim().is_empty()
            || record.id.len() > 128
            || record.id.chars().any(char::is_control)
        {
            return Err(DaemonError::InvalidConfig(String::from(
                "delegation id must be 1-128 printable bytes",
            )));
        }
        workflows::validate_delegation_record(&record)?;
        let mut inner = self.lock()?;
        if inner.delegations.iter().any(|entry| entry.id == record.id) {
            return Ok(false);
        }
        if inner.delegations.len() >= 256 {
            return Err(DaemonError::Operation(String::from(
                "pending delegation inbox limit reached",
            )));
        }
        let id = record.id.clone();
        inner.delegations.push(record);
        if let Err(error) = persist_delegations(self.state_dir.as_deref(), &inner.delegations) {
            let _removed = inner.delegations.pop();
            return Err(error);
        }
        push_log(&mut inner, "info", &format!("delegation pending id={id}"));
        Ok(true)
    }

    /// Returns support inbox summary counts.
    ///
    /// # Errors
    ///
    /// Returns an operation error if the support lock is poisoned.
    pub fn support_inbox_summary(
        &self,
        now_ms: u64,
    ) -> Result<net_support::SupportInboxSummary, DaemonError> {
        let support = self
            .support
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("support lock poisoned")))?;
        Ok(support.summary(now_ms))
    }

    /// Returns the support inbox identifier in lowercase hex.
    ///
    /// # Errors
    ///
    /// Returns an operation error if the support lock is poisoned.
    pub fn support_inbox_id(&self) -> Result<String, DaemonError> {
        let support = self
            .support
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("support lock poisoned")))?;
        Ok(support.inbox_id().to_string())
    }

    /// Issues a one-use support invite for a named recipient;
    ///
    /// # Errors
    ///
    /// Returns an authorization/validation/persistence error.
    pub fn support_create_invite(
        &self,
        id: [u8; 16],
        recipient: [u8; 16],
        verification_code: u32,
        expires_at_ms: u64,
        now_ms: u64,
    ) -> Result<(), DaemonError> {
        let mut support = self
            .support
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("support lock poisoned")))?;
        support.create_invite(
            net_support::SupportId::from_bytes(id),
            net_support::SupportId::from_bytes(recipient),
            verification_code,
            expires_at_ms,
            now_ms,
        )
    }

    /// Authorizes a support reader capability with explicit scopes.
    ///
    /// # Errors
    ///
    /// Returns a validation or persistence error.
    pub fn support_authorize_reader(
        &self,
        reader: [u8; 16],
        scopes: BTreeSet<net_support::SupportScope>,
        expires_at_ms: u64,
        now_ms: u64,
    ) -> Result<(), DaemonError> {
        let mut support = self
            .support
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("support lock poisoned")))?;
        let _cap = support.authorize_reader(
            net_support::SupportId::from_bytes(reader),
            scopes,
            expires_at_ms,
            now_ms,
        )?;
        Ok(())
    }

    /// Submits one support bundle using an invite and sender grant.
    ///
    /// # Errors
    ///
    /// Returns an invalid-invite/grant/persistence error.
    pub fn support_submit_bundle(
        &self,
        invite_id: [u8; 16],
        grant: net_support::SupportBundleGrant,
        now_ms: u64,
    ) -> Result<String, DaemonError> {
        let mut support = self
            .support
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("support lock poisoned")))?;
        let id =
            support.submit_bundle(net_support::SupportId::from_bytes(invite_id), grant, now_ms)?;
        Ok(id.to_string())
    }

    /// Verifies and admits a signed support submission, storing its encrypted
    /// package bytes for later authorized reads.
    ///
    /// # Errors
    ///
    /// Returns verification, limit, persistence, or lock errors.
    pub fn support_submit_submission(
        &self,
        invite_id: [u8; 16],
        submission: net_support::SupportSubmission,
        now_ms: u64,
    ) -> Result<String, DaemonError> {
        let mut support = self
            .support
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("support lock poisoned")))?;
        let id = support.submit_support_submission(
            net_support::SupportId::from_bytes(invite_id),
            submission,
            now_ms,
        )?;
        Ok(id.to_string())
    }

    /// Reads one bundle package as an authorized agent, consuming the one-time
    /// grant and returning metadata plus encrypted package bytes.
    ///
    /// # Errors
    ///
    /// Returns unauthorized/already-read/unavailable or lock errors.
    pub fn support_read_bundle_package_as_agent(
        &self,
        reader: [u8; 16],
        bundle_id: [u8; 16],
        now_ms: u64,
    ) -> Result<(net_support::StoredSupportBundle, Vec<u8>), DaemonError> {
        let mut support = self
            .support
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("support lock poisoned")))?;
        support.read_bundle_package_as_agent(
            net_support::SupportId::from_bytes(reader),
            net_support::SupportId::from_bytes(bundle_id),
            now_ms,
        )
    }

    /// Reads one bundle as an authorized agent/reader (requires `Read` scope).
    ///
    /// # Errors
    ///
    /// Returns unauthorized/already-read/unavailable errors.
    pub fn support_read_as_agent(
        &self,
        reader: [u8; 16],
        bundle_id: [u8; 16],
        now_ms: u64,
    ) -> Result<net_support::StoredSupportBundle, DaemonError> {
        let mut support = self
            .support
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("support lock poisoned")))?;
        support.read_bundle_as_agent(
            net_support::SupportId::from_bytes(reader),
            net_support::SupportId::from_bytes(bundle_id),
            now_ms,
        )
    }

    /// Reads one bundle through the scoped agent adapter, returning an
    /// untrusted-content envelope with tool calls disabled.
    ///
    /// # Errors
    ///
    /// Returns unauthorized/already-read/unavailable or lock errors.
    pub fn support_agent_read_bundle(
        &self,
        reader: [u8; 16],
        bundle_id: [u8; 16],
        now_ms: u64,
    ) -> Result<crate::support_agent::SupportAgentBundle, DaemonError> {
        let mut support = self
            .support
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("support lock poisoned")))?;
        crate::support_agent::read_for_agent(
            &mut support,
            net_support::SupportId::from_bytes(reader),
            net_support::SupportId::from_bytes(bundle_id),
            now_ms,
        )
    }

    /// Authorizes an agent reply with separate `Respond` scope and fresh
    /// explicit user approval.
    ///
    /// # Errors
    ///
    /// Returns unauthorized, invalid/stale approval, or lock errors.
    pub fn support_agent_authorize_reply(
        &self,
        reader: [u8; 16],
        approval: &crate::support_agent::SupportAgentApproval,
        now_ms: u64,
    ) -> Result<crate::support_agent::SupportAgentReplyAuthorization, DaemonError> {
        let support = self
            .support
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("support lock poisoned")))?;
        crate::support_agent::authorize_reply(
            &support,
            net_support::SupportId::from_bytes(reader),
            approval,
            now_ms,
        )
    }

    /// Revokes a support reader capability immediately.
    ///
    /// # Errors
    ///
    /// Returns a lock or persistence error.
    pub fn support_revoke_reader(&self, reader: [u8; 16]) -> Result<(), DaemonError> {
        let mut support = self
            .support
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("support lock poisoned")))?;
        support.revoke_reader(net_support::SupportId::from_bytes(reader))
    }

    /// Builds an API action response with the updated inbox summary.
    fn support_action_response(
        &self,
        id: String,
        now_ms: u64,
    ) -> Result<SupportInboxActionResponse, DaemonError> {
        let support = self
            .support
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("support lock poisoned")))?;
        let summary = support.summary(now_ms);
        Ok(SupportInboxActionResponse {
            id,
            invite_message_hex: String::new(),
            inbox: Some(SupportInboxInfo {
                inbox_id: support.inbox_id().to_string(),
                pending_bundles: u64::try_from(summary.pending_bundles).unwrap_or(u64::MAX),
                active_invites: u64::try_from(summary.active_invites).unwrap_or(u64::MAX),
                authorized_readers: u64::try_from(summary.authorized_readers).unwrap_or(u64::MAX),
            }),
        })
    }

    /// Authorizes a support reply action (requires `Respond` scope).
    ///
    /// # Errors
    ///
    /// Returns unauthorized when the reader lacks respond scope.
    pub fn support_authorize_respond(
        &self,
        reader: [u8; 16],
        now_ms: u64,
    ) -> Result<(), DaemonError> {
        let support = self
            .support
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("support lock poisoned")))?;
        support
            .authorize_respond(net_support::SupportId::from_bytes(reader), now_ms)
            .map_err(|error| DaemonError::Operation(error.to_string()))
    }

    /// Encodes a signed invite wire message for one local invite id.
    pub fn support_invite_message_hex(
        &self,
        id: net_support::SupportId,
    ) -> Result<String, DaemonError> {
        let identity = self
            .mesh_link_identity
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("mesh link identity lock poisoned")))?
            .clone()
            .ok_or_else(|| {
                DaemonError::Operation(String::from(
                    "node signing identity is unavailable for support invite signing",
                ))
            })?;
        let signed = {
            let support = self
                .support
                .lock()
                .map_err(|_| DaemonError::Operation(String::from("support lock poisoned")))?;
            support.signed_invite(id, &identity)?
        };
        let wire = net_support::SupportTransportMessage::Invite(signed)
            .encode()
            .map_err(|error| DaemonError::Operation(error.to_string()))?;
        Ok(hex_bytes(&wire))
    }

    /// Seals and signs a reviewed support bundle for private sharing.
    pub fn support_share_bundle_native(
        &self,
        invite_message: &[u8],
        recipient_kem_public_key: &[u8],
        plaintext: Option<Vec<u8>>,
        package_expires_at_ms: u64,
        grant_expires_at_ms: u64,
        now_ms: u64,
    ) -> Result<SupportShareInfo, DaemonError> {
        let message = net_support::SupportTransportMessage::decode(invite_message)
            .map_err(|error| DaemonError::Operation(error.to_string()))?;
        let net_support::SupportTransportMessage::Invite(signed_invite) = message else {
            return Err(DaemonError::Operation(String::from(
                "support share requires a signed invite message",
            )));
        };
        let identity = self
            .mesh_link_identity
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("mesh link identity lock poisoned")))?
            .clone()
            .ok_or_else(|| {
                DaemonError::Operation(String::from(
                    "node signing identity is unavailable for support sharing",
                ))
            })?;
        let effective_now = if now_ms == 0 || self.clock_is_live() {
            self.lock()?.decision_ms()
        } else {
            now_ms
        };
        let payload = if let Some(bytes) = plaintext {
            bytes
        } else {
            let draft = self
                .support_bundle_draft
                .lock()
                .map_err(|_| DaemonError::Operation(String::from("support bundle lock poisoned")))?
                .clone()
                .ok_or_else(|| {
                    DaemonError::Operation(String::from(
                        "prepare a support bundle preview before sharing it",
                    ))
                })?;
            let _preview = draft
                .review()
                .map_err(|error| DaemonError::Operation(error.to_string()))?;
            draft
                .payload_bytes()
                .map_err(|error| DaemonError::Operation(error.to_string()))?
        };
        let default_expiry = effective_now
            .saturating_add(7 * 24 * 3_600_000)
            .min(signed_invite.invite.expires_at_ms);
        let package_expiry = if package_expires_at_ms == 0 {
            default_expiry
        } else {
            package_expires_at_ms
        };
        let grant_expiry = if grant_expires_at_ms == 0 {
            default_expiry
        } else {
            grant_expires_at_ms
        };
        let random_id = || -> Result<net_support::SupportId, DaemonError> {
            let bytes = net_crypto::random_array::<16>().map_err(|_| {
                DaemonError::Operation(String::from("support identifier generation failed"))
            })?;
            Ok(net_support::SupportId::from_bytes(bytes))
        };
        let bundle_id = random_id()?;
        let grant_id = random_id()?;
        self.require_known_support_owner(&signed_invite.signer_identity_key)?;
        let _kem =
            net_crypto::KemPublicKey::from_bytes(recipient_kem_public_key).map_err(|_| {
                DaemonError::Operation(String::from("recipient kem public key is invalid"))
            })?;
        let sender =
            net_support::SupportId::from_identity_public_key(identity.public_key().as_bytes());
        let (submission, wire) = net_support::prepare_share_submission(
            &signed_invite,
            &identity,
            sender,
            bundle_id,
            grant_id,
            recipient_kem_public_key,
            effective_now,
            package_expiry,
            grant_expiry,
            effective_now,
            &payload,
        )
        .map_err(|error| DaemonError::Operation(error.to_string()))?;
        Ok(SupportShareInfo {
            bundle_id: bundle_id.to_string(),
            grant_id: grant_id.to_string(),
            inbox_id: signed_invite.invite.inbox.to_string(),
            recipient_id: signed_invite.invite.recipient.to_string(),
            verification_code: signed_invite.invite.verification_code,
            package_size: u64::try_from(submission.package.len()).unwrap_or(u64::MAX),
            package_digest_hex: hex_bytes(&submission.grant.grant.package_digest),
            transport_message_hex: hex_bytes(&wire),
            created_at_ms: effective_now,
        })
    }

    /// Verifies a signed support transport submission and admits it locally.
    pub fn support_submit_transport_message(
        &self,
        message_bytes: &[u8],
        now_ms: u64,
    ) -> Result<SupportSubmissionInfo, DaemonError> {
        let message = net_support::SupportTransportMessage::decode(message_bytes)
            .map_err(|error| DaemonError::Operation(error.to_string()))?;
        let net_support::SupportTransportMessage::Submission(submission) = message else {
            return Err(DaemonError::Operation(String::from(
                "support inbox admission requires a submission message",
            )));
        };
        let effective_now = if now_ms == 0 || self.clock_is_live() {
            self.lock()?.decision_ms()
        } else {
            now_ms
        };
        let grant = submission
            .verify(effective_now)
            .map_err(|error| DaemonError::Operation(error.to_string()))?;
        if net_support::SupportId::from_identity_public_key(&submission.grant.signer_identity_key)
            != grant.sender
        {
            return Err(DaemonError::Operation(String::from(
                "support grant sender does not match signer identity",
            )));
        }
        let id = self.support_submit_submission(
            *submission.invite_id.as_bytes(),
            submission.clone(),
            effective_now,
        )?;
        Ok(SupportSubmissionInfo {
            bundle_id: id,
            invite_id: submission.invite_id.to_string(),
            sender: grant.sender.to_string(),
            recipient: grant.recipient.to_string(),
            package_size: grant.package_size,
            package_digest_hex: hex_bytes(&grant.package_digest),
            accepted: true,
            status: String::from("accepted"),
        })
    }

    /// Returns current telemetry consent status.
    ///
    /// # Errors
    ///
    /// Returns an operation error if the telemetry lock is poisoned or no clock is available.
    pub fn telemetry_consent_status(
        &self,
        now_ms: u64,
    ) -> Result<crate::telemetry::TelemetryConsentStatus, DaemonError> {
        let telemetry = self
            .telemetry
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("telemetry lock poisoned")))?;
        Ok(telemetry.status(now_ms))
    }

    /// Grants telemetry consent after owner authorization.
    ///
    /// # Errors
    ///
    /// Returns an authorization, validation, or persistence error.
    pub fn grant_telemetry_consent(
        &self,
        scope: TelemetryScope,
        authorization: &OwnerAuthorization,
        now_ms: u64,
        expires_at_ms: u64,
    ) -> Result<(), DaemonError> {
        let mut telemetry = self
            .telemetry
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("telemetry lock poisoned")))?;
        telemetry.grant(scope, authorization, now_ms, expires_at_ms)
    }

    /// Revokes telemetry consent immediately.
    ///
    /// # Errors
    ///
    /// Returns a persistence error if the cleared state cannot be written.
    pub fn revoke_telemetry_consent(&self) -> Result<(), DaemonError> {
        let mut telemetry = self
            .telemetry
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("telemetry lock poisoned")))?;
        telemetry.revoke()
    }

    /// Projects a public-safe telemetry snapshot under active consent.
    ///
    /// # Errors
    ///
    /// Returns a consent, bucket, or lock error.
    pub fn preview_public_telemetry(
        &self,
        observation: &net_telemetry::PublicObservation,
        now_ms: u64,
        window_ms: u64,
        bucket_ms: u64,
    ) -> Result<net_telemetry::PublicTelemetrySnapshot, DaemonError> {
        let telemetry = self
            .telemetry
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("telemetry lock poisoned")))?;
        telemetry
            .project_public(observation, now_ms, window_ms, bucket_ms)
            .map_err(|error| DaemonError::Operation(error.to_string()))
    }

    /// Starts the daemon-owned authenticated public telemetry ingest worker.
    ///
    /// # Errors
    ///
    /// Returns a configuration/bind/spawn error or operation error if the
    /// service is already running or the lock is poisoned.
    pub fn start_telemetry_ingest(
        &self,
        listen: core::net::SocketAddr,
        window_ms: u64,
        threshold: u32,
        config: net_telemetry_collector::CollectorServiceConfig,
    ) -> Result<crate::telemetry_ingest::TelemetryIngestStatus, DaemonError> {
        self.require_emergency_stop_cleared()?;
        let mut slot = self
            .telemetry_ingest
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("telemetry ingest lock poisoned")))?;
        if slot.is_some() {
            return Err(DaemonError::Operation(String::from(
                "telemetry ingest service is already running",
            )));
        }
        let runtime = TelemetryIngestRuntime::start(listen, window_ms, threshold, config)?;
        let status = runtime.status();
        *slot = Some(runtime);
        Ok(status)
    }

    /// Stops the daemon-owned telemetry ingest worker if running.
    ///
    /// # Errors
    ///
    /// Returns an operation error if the lock is poisoned.
    pub fn stop_telemetry_ingest(&self) -> Result<(), DaemonError> {
        let mut slot = self
            .telemetry_ingest
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("telemetry ingest lock poisoned")))?;
        let _stopped = slot.take();
        Ok(())
    }

    /// Stops live workloads, transport workers, tunnels, and host networking
    /// state in preparation for process exit.
    ///
    /// # Errors
    ///
    /// Returns state lock or fast-path shutdown errors.
    pub fn shutdown_all(&self) -> Result<Vec<String>, DaemonError> {
        let mut steps = Vec::new();
        self.stop_workflows();
        let stopped_fast_paths = self.stop_all_fast_path_sessions()?;
        steps.push(format!("fast_path_sessions={stopped_fast_paths}"));
        self.stop_transport_worker()?;
        steps.push(String::from("transport_worker"));
        self.stop_dns_stub();
        steps.push(String::from("dns_stub"));
        self.stop_telemetry_ingest()?;
        steps.push(String::from("telemetry_ingest"));
        if let Ok(mut services) = self.services.lock() {
            services.emergency_stop();
            steps.push(String::from("workload_services"));
        }
        let mut guard = self.lock()?;
        let (workloads, report) = {
            let DaemonInner {
                supervisor, host, ..
            } = &mut *guard;
            let workloads: Vec<String> = supervisor
                .workloads()
                .into_iter()
                .map(|workload| workload.id)
                .collect();
            let mut hooks = HostEmergencyHooks {
                host: host.as_mut(),
            };
            let report = supervisor.emergency_stop(&mut hooks);
            (workloads, report)
        };
        for workload in workloads {
            steps.push(format!("stopped_workload={workload}"));
        }
        for step in report.steps {
            let name = step.step.name();
            if step.ok {
                steps.push(String::from(name));
            } else {
                steps.push(format!("{name}=skipped"));
            }
        }
        push_log(&mut guard, "info", "daemon shutdown prepared for exit");
        Ok(steps)
    }

    /// Returns the telemetry ingest worker status when running.
    ///
    /// # Errors
    ///
    /// Returns an operation error if the lock is poisoned.
    pub fn telemetry_ingest_status(
        &self,
    ) -> Result<Option<crate::telemetry_ingest::TelemetryIngestStatus>, DaemonError> {
        let slot = self
            .telemetry_ingest
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("telemetry ingest lock poisoned")))?;
        Ok(slot.as_ref().map(TelemetryIngestRuntime::status))
    }

    /// Enrolls a rotating unlinkable public telemetry credential using the
    /// configured endpoint and admin token file.
    ///
    /// # Errors
    ///
    /// Returns config, token-file, lock, network, or persistence errors.
    pub fn telemetry_enroll_unlinkable(&self, expires_at_ms: u64) -> Result<String, DaemonError> {
        let telemetry_config = self.lock()?.config.telemetry.clone();
        let endpoint = telemetry_config.public_submit_url.ok_or_else(|| {
            DaemonError::InvalidConfig(String::from(
                "telemetry.public_submit_url is not configured",
            ))
        })?;
        let token_file = telemetry_config.ingest_admin_token_file.ok_or_else(|| {
            DaemonError::InvalidConfig(String::from(
                "telemetry.ingest_admin_token_file is not configured",
            ))
        })?;
        let admin_token = crate::telemetry_export::load_admin_token_file(&token_file)?;
        let credential =
            crate::telemetry_export::enroll_unlinkable(&endpoint, &admin_token, expires_at_ms)?;
        let id = crate::telemetry::hex_bytes(&credential.credential_id);
        let mut telemetry = self
            .telemetry
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("telemetry lock poisoned")))?;
        telemetry.store_public_credential(credential)?;
        Ok(id)
    }

    /// Projects a public observation under active consent and submits the
    /// minimized public-safe fields using the enrolled rotating credential.
    ///
    /// # Errors
    ///
    /// Returns consent, credential, configuration, lock, or network errors.
    pub fn telemetry_submit_public(
        &self,
        observation: &net_telemetry::PublicObservation,
        now_ms: u64,
        window_ms: u64,
        bucket_ms: u64,
    ) -> Result<u64, DaemonError> {
        let endpoint = self
            .lock()?
            .config
            .telemetry
            .public_submit_url
            .clone()
            .ok_or_else(|| {
                DaemonError::InvalidConfig(String::from(
                    "telemetry.public_submit_url is not configured",
                ))
            })?;
        let (sequence, credential, minimized) = {
            let mut telemetry = self
                .telemetry
                .lock()
                .map_err(|_| DaemonError::Operation(String::from("telemetry lock poisoned")))?;
            let snapshot = telemetry
                .project_public(observation, now_ms, window_ms, bucket_ms)
                .map_err(|error| DaemonError::Operation(error.to_string()))?;
            let sequence = telemetry.take_next_public_sequence()?;
            let credential = telemetry.public_credential().cloned().ok_or_else(|| {
                DaemonError::Operation(String::from("public telemetry credential is not enrolled"))
            })?;
            if now_ms >= credential.expires_at_ms {
                return Err(DaemonError::Operation(String::from(
                    "public telemetry credential has expired",
                )));
            }
            (
                sequence,
                credential,
                crate::telemetry_export::observation_from_projection(&snapshot),
            )
        };
        crate::telemetry_export::submit_public_observation(
            &endpoint,
            &credential,
            sequence,
            now_ms,
            alloc::vec![minimized],
        )?;
        Ok(sequence)
    }

    /// Returns fast-path session status rows.
    ///
    /// # Errors
    ///
    /// Returns an operation error if the fast-path lock is poisoned.
    pub fn fast_path_sessions(
        &self,
    ) -> Result<Vec<crate::fastpath::FastPathSessionStatus>, DaemonError> {
        let runtime = self
            .fastpath
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("fast-path lock poisoned")))?;
        Ok(runtime.statuses())
    }

    /// Registers an authenticated fast-path session after handshake and selects
    /// its direct or relayed path.
    pub fn register_fast_path_session(
        &self,
        handshake: &net_fastpath::AuthHandshake,
        remote: core::net::SocketAddr,
        direct_confirmed: bool,
        relay_available: bool,
    ) -> Result<String, DaemonError> {
        let mut runtime = self
            .fastpath
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("fast-path lock poisoned")))?;
        runtime.register_authenticated_session(handshake, remote, direct_confirmed, relay_available)
    }

    /// Updates the selected fast-path path for an existing session.
    pub fn update_fast_path_path(
        &self,
        session_id: &str,
        direct_confirmed: bool,
        relay_available: bool,
    ) -> Result<(), DaemonError> {
        let mut runtime = self
            .fastpath
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("fast-path lock poisoned")))?;
        runtime.update_path(session_id, direct_confirmed, relay_available)
    }

    /// Requests cooperative shutdown of one fast-path bridge loop.
    pub fn stop_fast_path_session(&self, session_id: &str) -> Result<(), DaemonError> {
        let mut runtime = self
            .fastpath
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("fast-path lock poisoned")))?;
        runtime.stop_session(session_id)
    }

    /// Requests cooperative shutdown of every fast-path bridge loop.
    pub fn stop_all_fast_path_sessions(&self) -> Result<usize, DaemonError> {
        let mut runtime = self
            .fastpath
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("fast-path lock poisoned")))?;
        Ok(runtime.stop_all())
    }

    /// Removes a fast-path session and signals any bridge loop to stop.
    pub fn remove_fast_path_session(&self, session_id: &str) -> Result<bool, DaemonError> {
        let mut runtime = self
            .fastpath
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("fast-path lock poisoned")))?;
        Ok(runtime.remove_session(session_id))
    }

    /// Runs one authenticated QUIC-to-TUN bridge tied to a registered session,
    /// updating session counters and detaching the TUN marker on exit.
    ///
    /// # Errors
    ///
    /// Returns unknown-session, MTU, bridge, TUN, or lock errors.
    pub async fn run_fast_path_tun_bridge(
        &self,
        session_id: &str,
        tun: Box<dyn net_vpn::TunDevice + Send>,
        connection: &net_transport_io::LiveConnection,
        max_rounds: u64,
        poll_interval: Duration,
    ) -> Result<net_fastpath::FastPathTunStats, DaemonError> {
        let runtime = Arc::clone(&self.fastpath);
        crate::fastpath::run_fast_path_tun_bridge(
            runtime,
            session_id,
            tun,
            connection,
            max_rounds,
            poll_interval,
        )
        .await
    }

    /// Returns the retained control-plane audit entries in sequence order.
    ///
    /// # Errors
    ///
    /// Returns an internal error if the state lock is poisoned.
    pub fn control_audit_entries(&self) -> Result<Vec<ControlAuditEntry>, DaemonError> {
        let inner = self.lock()?;
        Ok(inner.audit.entries().to_vec())
    }

    /// Returns the daemon role.
    ///
    /// # Errors
    ///
    /// Returns an operation error if the daemon state lock is poisoned.
    pub fn role(&self) -> Result<NodeRole, DaemonError> {
        Ok(self.lock()?.role)
    }

    /// Returns the active configuration generation.
    ///
    /// # Errors
    ///
    /// Returns an internal error if the state lock is poisoned.
    pub fn generation(&self) -> Result<u64, DaemonError> {
        Ok(self.lock()?.generation)
    }

    /// Returns a clone of the active configuration document.
    ///
    /// # Errors
    ///
    /// Returns an internal error if the state lock is poisoned.
    pub fn config(&self) -> Result<ConfigDocument, DaemonError> {
        Ok(self.lock()?.config.clone())
    }

    /// Returns the boot reconciliation report.
    ///
    /// # Errors
    ///
    /// Returns an internal error if the state lock is poisoned.
    pub fn boot_report(&self) -> Result<ReconcileReport, DaemonError> {
        Ok(self.lock()?.boot_report.clone())
    }

    /// Returns shared live workload services.
    #[must_use]
    pub fn services(&self) -> Arc<Mutex<WorkloadServices>> {
        Arc::clone(&self.services)
    }

    /// Applies a signed revocation bundle and persists it for plugin checks.
    ///
    /// # Errors
    ///
    /// Returns verification, time, lock, or persistence errors.
    pub fn apply_revocation_bundle(
        &self,
        bundle: &RevocationBundle,
        trusted_issuer: &net_auth::DidKey,
    ) -> Result<(), DaemonError> {
        let clock_ms = self.lock()?.clock_ms;
        let clock_secs = clock_ms.checked_div(1_000).unwrap_or(0);
        let time = TimeConfidence::new(clock_secs, 250)
            .map_err(|error| DaemonError::Operation(error.to_string()))?;
        {
            let mut revocations = self
                .revocations
                .lock()
                .map_err(|_| DaemonError::Operation(String::from("revocation lock poisoned")))?;
            revocations
                .apply_bundle(bundle, trusted_issuer, &time)
                .map_err(|error| DaemonError::Operation(error.to_string()))?;
        }
        persist_revocation_bundle(self.state_dir.as_deref(), bundle)
    }

    /// Starts a loaded plugin using the node's current revocation state.
    ///
    /// # Errors
    ///
    /// Returns role, token, wasm, lifecycle, or lock errors.
    pub fn start_plugin(&self, plugin_id: &str) -> Result<(), DaemonError> {
        let (role, envelope, clock_ms) = {
            let inner = self.lock()?;
            (
                inner.role,
                inner
                    .config
                    .node
                    .preset
                    .to_intent_preset()
                    .default_envelope(),
                inner.clock_ms,
            )
        };
        let clock_secs = clock_ms.checked_div(1_000).unwrap_or(0);
        let time = TimeConfidence::new(clock_secs, 250)
            .map_err(|error| DaemonError::Operation(error.to_string()))?;
        let revocations = self
            .revocations
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("revocation lock poisoned")))?
            .clone();
        self.with_services(|services| {
            services.start_plugin(plugin_id, role, envelope, &time, &revocations)
        })
    }

    /// Rechecks plugin authorization against current revocations and calls the guest entry.
    ///
    /// # Errors
    ///
    /// Returns role, lifecycle, fuel, guest, or lock errors.
    pub fn call_plugin_entry(
        &self,
        plugin_id: &str,
        request: &str,
    ) -> Result<Result<String, String>, DaemonError> {
        let clock_ms = self.lock()?.clock_ms;
        let clock_secs = clock_ms.checked_div(1_000).unwrap_or(0);
        let time = TimeConfidence::new(clock_secs, 250)
            .map_err(|error| DaemonError::Operation(error.to_string()))?;
        let revocations = self
            .revocations
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("revocation lock poisoned")))?
            .clone();
        self.with_services(|services| {
            services.call_plugin_entry(plugin_id, request, &time, &revocations)
        })
    }

    /// Pins a support-inbox owner identity public key for later share verification.
    ///
    /// # Errors
    ///
    /// Returns validation, lock, or persistence errors.
    pub fn pin_support_owner_identity(&self, public_key: &[u8]) -> Result<(), DaemonError> {
        if public_key.is_empty() {
            return Err(DaemonError::Operation(String::from(
                "support owner identity key is required",
            )));
        }
        let mut owners = self
            .support_owners
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("support owner lock poisoned")))?;
        owners.insert(public_key.to_vec());
        persist_support_owners(self.state_dir.as_deref(), &owners)
    }

    /// Requires the invite signer to be the local identity or a pinned owner.
    fn require_known_support_owner(&self, signer_identity_key: &[u8]) -> Result<(), DaemonError> {
        if let Ok(identity) = self.mesh_link_identity.lock()
            && identity
                .as_ref()
                .is_some_and(|key| key.public_key().as_bytes() == signer_identity_key)
        {
            return Ok(());
        }
        let owners = self
            .support_owners
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("support owner lock poisoned")))?;
        if owners
            .iter()
            .any(|known| known.as_slice() == signer_identity_key)
        {
            return Ok(());
        }
        Err(DaemonError::Operation(String::from(
            "support invite signer is not a pinned owner identity",
        )))
    }

    /// Clears the durable emergency-stop latch after an explicit operator action.
    ///
    /// # Errors
    ///
    /// Returns persistence errors. The in-process supervisor remains stopped
    /// until restart.
    pub fn clear_emergency_stop_latch(&self) -> Result<(), DaemonError> {
        let Some(dir) = &self.state_dir else {
            return Ok(());
        };
        match std::fs::remove_file(dir.join(EMERGENCY_STOP_FILE_NAME)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(DaemonError::Io(error.to_string())),
        }
    }

    /// Runs a closure against the live workload services.
    ///
    /// # Errors
    ///
    /// Returns service operation or lock errors.
    pub fn with_services<T>(
        &self,
        operation: impl FnOnce(&mut WorkloadServices) -> Result<T, DaemonError>,
    ) -> Result<T, DaemonError> {
        let services = self.services();
        let mut guard = services
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("workload service lock poisoned")))?;
        operation(&mut guard)
    }

    /// Binds and starts the loopback HTTP/3 gateway service on `port`.
    ///
    /// # Errors
    ///
    /// Returns role, TLS, bind, runtime, or service-lock errors.
    pub fn bind_http3_gateway(&self, port: u16) -> Result<core::net::SocketAddr, DaemonError> {
        let services = self.services();
        let addr = {
            let mut guard = services.lock().map_err(|_| {
                DaemonError::Operation(String::from("workload service lock poisoned"))
            })?;
            guard.bind_gateway(port)?
        };
        {
            let mut guard = services.lock().map_err(|_| {
                DaemonError::Operation(String::from("workload service lock poisoned"))
            })?;
            guard.serve_gateway(&services)?;
        }
        Ok(addr)
    }

    /// Returns a snapshot of live workload service state.
    ///
    /// # Errors
    ///
    /// Returns a lock error if service state is poisoned.
    pub fn service_snapshot(&self) -> Result<WorkloadServiceSnapshot, DaemonError> {
        let services = self.services();
        let guard = services
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("workload service lock poisoned")))?;
        Ok(guard.snapshot())
    }

    /// Authorizes a role-gated surface.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::RoleDenied`] for wrong-role surfaces.
    pub fn authorize_surface(&self, surface: Surface) -> Result<(), DaemonError> {
        self.lock()?.profile.authorize_surface(surface)
    }

    /// Lists supervisor workloads through the native type.
    ///
    /// # Errors
    ///
    /// Returns an internal error if the state lock is poisoned.
    pub fn native_workloads(&self) -> Result<Vec<net_supervisor::WorkloadStatus>, DaemonError> {
        Ok(self.lock()?.supervisor.workloads())
    }

    /// Repairs host state from the journal using `doctor --repair` logic.
    ///
    /// # Errors
    ///
    /// Returns journal/host errors.
    pub fn doctor_repair(&self) -> Result<ReconcileReport, DaemonError> {
        let mut guard = self.lock()?;
        let report = {
            let DaemonInner { host, journal, .. } = &mut *guard;
            Doctor::repair(host.as_mut(), journal.as_ref())?.reconcile
        };
        guard.boot_report = report.clone();
        let message = format!(
            "doctor repair restored_from_journal={} orphan_routes_removed={}",
            report.restored_from_journal,
            report.orphan_routes_removed.len()
        );
        push_log(&mut guard, "info", &message);
        notify(
            &mut guard,
            &ObservabilityEvent::DoctorRepair {
                restored_from_journal: report.restored_from_journal,
                orphan_routes_removed: report.orphan_routes_removed.len(),
            },
        );
        Ok(report)
    }

    /// Locks inner state or maps poisoning to a daemon error.
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, DaemonInner>, DaemonError> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("daemon state lock poisoned")))?;
        if let Some((anchor, base)) = inner.live_clock {
            let elapsed = net_access::channel::monotonic_now().saturating_duration_since(anchor);
            let now = base.saturating_add(u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX));
            inner.clock_ms = now.max(inner.clock_ms);
            self.clock.store(inner.clock_ms, Ordering::Relaxed);
        }
        Ok(inner)
    }

    /// Lets the daemon clock advance from its current value. Caller-supplied
    /// timestamps are ignored from then on.
    ///
    /// # Errors
    ///
    /// Returns lock errors.
    pub fn enable_live_clock(&self) -> Result<(), DaemonError> {
        let mut inner = self.lock()?;
        inner.live_clock = Some((net_access::channel::monotonic_now(), inner.clock_ms));
        Ok(())
    }

    fn clock_is_live(&self) -> bool {
        self.lock().is_ok_and(|inner| inner.live_clock.is_some())
    }

    /// Evaluates a desired TOML patch against generation, role, and policy.
    fn evaluate_locked(
        inner: &DaemonInner,
        expected_generation: u64,
        desired_toml: &str,
    ) -> Result<PreparedConfig, DaemonError> {
        if expected_generation != inner.generation {
            return Err(DaemonError::GenerationMismatch {
                expected: expected_generation,
                actual: inner.generation,
            });
        }
        let desired = workflows::desired_document(&inner.config, desired_toml)?;
        desired.validate()?;
        inner.profile.check_document(&desired)?;
        let evaluation = inner.policy.enforce(inner.role, &desired)?;
        workflows::check_transition(&inner.config, &desired)?;
        let current_effective = ConfigResolver::new(inner.config.clone())?.resolve()?;
        let desired_effective = ConfigResolver::new(desired.clone())?.resolve()?;
        let plan = ConfigPlanner::plan(
            &current_effective,
            &desired_effective,
            expected_generation,
            inner.generation,
        )?;
        let response = plan_response(&plan);
        Ok(PreparedConfig {
            intent: NetworkIntent::from_document(&desired),
            document: desired,
            policy: evaluation,
            plan,
            response,
        })
    }

    /// Applies one supervisor action and returns the resulting state name.
    fn apply_workload_action(
        supervisor: &mut WorkloadSupervisor,
        workload_id: &str,
        action: &str,
        now_ms: u64,
    ) -> Result<WorkloadState, DaemonError> {
        match action {
            "start" => {
                bring_up(supervisor, workload_id)?;
            }
            "stop" => {
                bring_down(supervisor, workload_id, now_ms)?;
            }
            "restart" => {
                bring_down(supervisor, workload_id, now_ms)?;
                bring_up(supervisor, workload_id)?;
            }
            other => {
                return Err(DaemonError::Operation(format!(
                    "unsupported workload action {other}"
                )));
            }
        }
        supervisor
            .state(workload_id)
            .cloned()
            .ok_or_else(|| DaemonError::Operation(format!("unknown workload {workload_id}")))
    }
}

/// Starts a stopped/failed workload through to running.
fn bring_up(supervisor: &mut WorkloadSupervisor, workload_id: &str) -> Result<(), DaemonError> {
    match supervisor.state(workload_id) {
        Some(WorkloadState::Running) => Ok(()),
        Some(WorkloadState::Stopped) => {
            supervisor.start(workload_id)?;
            supervisor.mark_ready(workload_id)?;
            supervisor.mark_running(workload_id)?;
            Ok(())
        }
        Some(WorkloadState::Failed { .. }) => {
            supervisor.reset(workload_id)?;
            supervisor.start(workload_id)?;
            supervisor.mark_ready(workload_id)?;
            supervisor.mark_running(workload_id)?;
            Ok(())
        }
        Some(_) => Err(DaemonError::Supervisor(String::from(
            "workload is mid-transition; cannot start",
        ))),
        None => Err(DaemonError::Operation(format!(
            "unknown workload {workload_id}"
        ))),
    }
}

/// Drains or resets a workload down to stopped.
fn bring_down(
    supervisor: &mut WorkloadSupervisor,
    workload_id: &str,
    now_ms: u64,
) -> Result<(), DaemonError> {
    match supervisor.state(workload_id) {
        Some(WorkloadState::Stopped) => Ok(()),
        Some(WorkloadState::Failed { .. }) => {
            supervisor.reset(workload_id)?;
            Ok(())
        }
        Some(WorkloadState::Running) => {
            supervisor.begin_drain(workload_id, now_ms.saturating_add(1_000), 0)?;
            supervisor.finish_drain(workload_id)?;
            Ok(())
        }
        Some(_) => Err(DaemonError::Supervisor(String::from(
            "workload is not running or stopped",
        ))),
        None => Err(DaemonError::Operation(format!(
            "unknown workload {workload_id}"
        ))),
    }
}

/// Returns the current wall-clock or virtual time used for workspace records.
fn daemon_current_time_ms(state: &DaemonState) -> Result<u64, ApiError> {
    let inner = state.lock().map_err(ApiError::from)?;
    Ok(inner.clock_ms.max(inner.virtual_ms))
}

impl DaemonState {
    pub(crate) fn access_routes(&self) -> crate::access_delivery::RouteParts {
        (Arc::clone(&self.mesh), Arc::clone(&self.fastpath))
    }

    pub(crate) fn access_catalogs(&self) -> crate::access_delivery::CatalogParts {
        // Seed the service descriptors that directory pointers sit beside.
        drop(self.local_service_catalog(net_access::channel::unix_now().saturating_mul(1_000)));
        (
            Arc::clone(&self.service_directory),
            Arc::clone(&self.mesh_link_identity),
        )
    }

    pub(crate) fn access_delivery_parts(
        &self,
    ) -> (
        Arc<crate::mesh_link::AccessPort>,
        Arc<Mutex<ResourceRuntime>>,
        bool,
    ) {
        let port = self
            .mesh_links
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .access_port();
        (
            port,
            Arc::clone(&self.resources),
            self.transport_radio_enabled,
        )
    }

    /// Drains outbound resource frames. Used by the frame transport worker and
    /// by deterministic loopback integration tests.
    ///
    /// # Errors
    ///
    /// Returns a lock error if the resource runtime is poisoned.
    pub fn access_drain_resource_outbound(
        &self,
    ) -> Result<Vec<crate::resource::ResourceOutbound>, DaemonError> {
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("resource runtime lock poisoned")))?;
        Ok(resources.drain_outbound())
    }

    /// Feeds one resource frame received from a peer into the resource runtime.
    ///
    /// # Errors
    ///
    /// Returns frame or lock failure.
    pub fn access_handle_resource_frame(
        &self,
        from: net_mesh::EndpointId,
        frame: net_resource::ResourceFrame,
    ) -> Result<(), DaemonError> {
        let mut resources = self
            .resources
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("resource runtime lock poisoned")))?;
        resources
            .handle_frame(from, frame)
            .map_err(|error| DaemonError::Operation(error.to_string()))
    }

    /// Applies one integration-authorized interface edit through the same
    /// validation, policy, plan/apply, journal, host, and mesh registry path as
    /// owner configuration. The caller has already authorized the resource.
    ///
    /// # Errors
    ///
    /// Returns validation, policy, persistence, host, or lock failure.
    pub fn access_apply_interface(
        &self,
        interface_name: &str,
        set: &BTreeMap<String, serde_json::Value>,
    ) -> Result<String, DaemonError> {
        use net_config::{MeshInterfaceKindConfig, MeshInterfaceRoleConfig};
        let mut inner = self.lock()?;
        if inner.supervisor.is_emergency_stopped() {
            return Err(DaemonError::Supervisor(String::from(
                "emergency stop is latched",
            )));
        }
        let mut desired = inner.config.clone();
        let index = desired
            .network
            .interfaces
            .iter()
            .position(|interface| interface.name == interface_name)
            .ok_or_else(|| DaemonError::InvalidConfig(String::from("unknown interface")))?;
        let mut next_name = interface_name.to_owned();
        for (field, value) in set {
            let interface = desired
                .network
                .interfaces
                .get_mut(index)
                .ok_or_else(|| DaemonError::InvalidConfig(String::from("unknown interface")))?;
            match field.as_str() {
                "name" => {
                    let name = value.as_str().ok_or_else(|| {
                        DaemonError::InvalidConfig(String::from("interface name must be a string"))
                    })?;
                    if name.is_empty() || name.len() > 64 || name.chars().any(char::is_control) {
                        return Err(DaemonError::InvalidConfig(String::from(
                            "interface name must be 1-64 printable bytes",
                        )));
                    }
                    interface.name = String::from(name);
                    next_name = String::from(name);
                }
                "enabled" => {
                    interface.enabled = value.as_bool().ok_or_else(|| {
                        DaemonError::InvalidConfig(String::from(
                            "interface enabled must be boolean",
                        ))
                    })?;
                }
                "mtu" => {
                    let mtu = value.as_u64().ok_or_else(|| {
                        DaemonError::InvalidConfig(String::from("interface mtu must be an integer"))
                    })?;
                    interface.mtu = u16::try_from(mtu).map_err(|_| {
                        DaemonError::InvalidConfig(String::from("interface mtu is out of range"))
                    })?;
                }
                "role" => {
                    let role = value.as_str().ok_or_else(|| {
                        DaemonError::InvalidConfig(String::from("interface role must be a string"))
                    })?;
                    interface.role = match role {
                        "local" => MeshInterfaceRoleConfig::Local,
                        "relay" => MeshInterfaceRoleConfig::Relay,
                        "uplink" => MeshInterfaceRoleConfig::Uplink,
                        _ => {
                            return Err(DaemonError::InvalidConfig(String::from(
                                "unknown interface role",
                            )));
                        }
                    };
                }
                "kind" => {
                    let kind = value.as_str().ok_or_else(|| {
                        DaemonError::InvalidConfig(String::from("interface kind must be a string"))
                    })?;
                    interface.kind = match kind {
                        "rnode" => MeshInterfaceKindConfig::Rnode,
                        "kiss" => MeshInterfaceKindConfig::Kiss,
                        "udp" => MeshInterfaceKindConfig::Udp,
                        "quic" => MeshInterfaceKindConfig::Quic,
                        "lan" => MeshInterfaceKindConfig::Lan,
                        "relay" => MeshInterfaceKindConfig::Relay,
                        _ => {
                            return Err(DaemonError::InvalidConfig(String::from(
                                "unknown interface kind",
                            )));
                        }
                    };
                }
                other => {
                    return Err(DaemonError::InvalidConfig(format!(
                        "field {other} is not managed through integration access"
                    )));
                }
            }
        }
        desired.validate()?;
        inner.profile.check_document(&desired)?;
        let _evaluation = inner.policy.enforce(inner.role, &desired)?;
        let current_effective = ConfigResolver::new(inner.config.clone())?.resolve()?;
        let desired_effective = ConfigResolver::new(desired.clone())?.resolve()?;
        let plan = ConfigPlanner::plan(
            &current_effective,
            &desired_effective,
            inner.generation,
            inner.generation,
        )?;
        let previous_journal = inner.journal.read()?;
        let mut mesh = self
            .mesh
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("mesh binding lock poisoned")))?;
        let applied = ConfigPlanner::apply(&plan, inner.generation)?;
        let intent = NetworkIntent::from_document(&desired);
        let journal_entry = JournaledNetworkState {
            generation: applied.generation,
            intent: intent.clone(),
            config: Some(desired.clone()),
        };
        inner.journal.write(&journal_entry)?;
        if let Err(error) = self.apply_host_intent(&mut inner, &intent) {
            let rollback = previous_journal.as_ref().map_or_else(
                || inner.journal.clear(),
                |previous| inner.journal.write(previous),
            );
            if let Err(rollback_error) = rollback {
                return Err(DaemonError::Journal(format!(
                    "host apply failed: {error}; journal rollback failed: {rollback_error}"
                )));
            }
            return Err(error);
        }
        let next_registry = crate::mesh::MeshInterfaceRegistry::from_config(&desired);
        *mesh.registry_mut() = next_registry;
        drop(mesh);
        inner.config = desired;
        inner.generation = applied.generation;
        inner.next_operation = inner.next_operation.saturating_add(1);
        let operation_id = format!("access-{}", inner.next_operation);
        let operation = OperationHandle {
            operation_id: operation_id.clone(),
            kind: String::from("apply_config"),
            state: String::from("completed"),
            progress_permille: 1_000,
            terminal_cause: String::new(),
        };
        let _previous = inner.operations.insert(operation_id, operation);
        let detail = format!(
            "generation={} changed_keys={} scope=integration",
            applied.generation,
            applied.changed_keys.len()
        );
        let timestamp_ms = inner.virtual_ms;
        let _entry = inner.audit.record(
            "access.interface.apply",
            "integration",
            "success",
            &detail,
            timestamp_ms,
        )?;
        push_log(
            &mut inner,
            "info",
            &format!("access interface apply generation={}", applied.generation),
        );
        Ok(next_name)
    }

    /// Applies integration-authorized radio settings through the same
    /// validation, policy, journal, host, radio runtime, mesh registry, and
    /// daemon lock as owner configuration.
    ///
    /// # Errors
    ///
    /// Returns validation, policy, persistence, runtime, or lock failure.
    pub fn access_apply_radio(
        &self,
        set: &BTreeMap<String, serde_json::Value>,
    ) -> Result<(), DaemonError> {
        let mut inner = self.lock()?;
        if inner.supervisor.is_emergency_stopped() {
            return Err(DaemonError::Supervisor(String::from(
                "emergency stop is latched",
            )));
        }
        let previous_document = inner.config.clone();
        let mut desired = previous_document.clone();
        for (field, value) in set {
            match field.as_str() {
                "enabled" => {
                    desired.radio.enabled = value.as_bool().ok_or_else(|| {
                        DaemonError::InvalidConfig(String::from("radio enabled must be boolean"))
                    })?;
                }
                "kind" => {
                    desired.radio.kind = serde_json::from_value(value.clone()).map_err(|_| {
                        DaemonError::InvalidConfig(String::from("unknown radio kind"))
                    })?;
                }
                "region_preset" => {
                    desired.radio.region_preset = if value.is_null() {
                        None
                    } else {
                        Some(serde_json::from_value(value.clone()).map_err(|_| {
                            DaemonError::InvalidConfig(String::from("unknown radio region preset"))
                        })?)
                    };
                }
                "device" => {
                    desired.radio.device = if value.is_null() {
                        None
                    } else {
                        Some(
                            value
                                .as_str()
                                .ok_or_else(|| {
                                    DaemonError::InvalidConfig(String::from(
                                        "radio device must be a string",
                                    ))
                                })?
                                .to_owned(),
                        )
                    };
                }
                "baud" => {
                    let baud = value.as_u64().ok_or_else(|| {
                        DaemonError::InvalidConfig(String::from("radio baud must be an integer"))
                    })?;
                    desired.radio.baud = u32::try_from(baud).map_err(|_| {
                        DaemonError::InvalidConfig(String::from("radio baud is out of range"))
                    })?;
                }
                "mtu" => {
                    let mtu = value.as_u64().ok_or_else(|| {
                        DaemonError::InvalidConfig(String::from("radio mtu must be an integer"))
                    })?;
                    desired.radio.mtu = u16::try_from(mtu).map_err(|_| {
                        DaemonError::InvalidConfig(String::from("radio mtu is out of range"))
                    })?;
                }
                "frequency_hz" => {
                    desired.radio.frequency_hz = optional_u32(value, "frequency_hz")?;
                }
                "bandwidth_khz" => {
                    desired.radio.bandwidth_khz = optional_u16(value, "bandwidth_khz")?;
                }
                "spreading_factor" => {
                    let parsed = optional_u8(value, "spreading_factor")?;
                    desired.radio.spreading_factor = parsed;
                }
                "coding_rate" => {
                    desired.radio.coding_rate = optional_u8(value, "coding_rate")?;
                }
                "tx_power_dbm" => {
                    desired.radio.tx_power_dbm = if value.is_null() {
                        None
                    } else {
                        let number = value.as_i64().ok_or_else(|| {
                            DaemonError::InvalidConfig(String::from(
                                "radio tx_power_dbm must be an integer",
                            ))
                        })?;
                        Some(i8::try_from(number).map_err(|_| {
                            DaemonError::InvalidConfig(String::from(
                                "radio tx_power_dbm is out of range",
                            ))
                        })?)
                    };
                }
                other => {
                    return Err(DaemonError::InvalidConfig(format!(
                        "field {other} is not managed through integration access"
                    )));
                }
            }
        }
        desired.validate()?;
        inner.profile.check_document(&desired)?;
        let _evaluation = inner.policy.enforce(inner.role, &desired)?;
        let current_effective = ConfigResolver::new(previous_document.clone())?.resolve()?;
        let desired_effective = ConfigResolver::new(desired.clone())?.resolve()?;
        let plan = ConfigPlanner::plan(
            &current_effective,
            &desired_effective,
            inner.generation,
            inner.generation,
        )?;
        let services = self.services();
        services
            .lock()
            .map_err(|_| DaemonError::Operation(String::from("workload service lock poisoned")))?
            .configure_radio(&desired.radio)?;
        let restore_radio = |state: &Self| {
            if let Ok(mut services) = state.services.lock() {
                let _result = services.configure_radio(&previous_document.radio);
            }
        };
        let previous_journal = inner.journal.read()?;
        let applied = ConfigPlanner::apply(&plan, inner.generation)?;
        let intent = NetworkIntent::from_document(&desired);
        let entry = JournaledNetworkState {
            generation: applied.generation,
            intent: intent.clone(),
            config: Some(desired.clone()),
        };
        if let Err(error) = inner.journal.write(&entry) {
            restore_radio(self);
            return Err(error);
        }
        if let Err(error) = self.apply_host_intent(&mut inner, &intent) {
            let rollback = previous_journal.as_ref().map_or_else(
                || inner.journal.clear(),
                |previous| inner.journal.write(previous),
            );
            restore_radio(self);
            if let Err(rollback_error) = rollback {
                return Err(DaemonError::Journal(format!(
                    "host apply failed: {error}; journal rollback failed: {rollback_error}"
                )));
            }
            return Err(error);
        }
        let next_registry = crate::mesh::MeshInterfaceRegistry::from_config(&desired);
        if let Ok(mut mesh) = self.mesh.lock() {
            *mesh.registry_mut() = next_registry;
        }
        inner.config = desired;
        inner.generation = applied.generation;
        inner.next_operation = inner.next_operation.saturating_add(1);
        let detail = format!(
            "generation={} changed_keys={} scope=integration radio",
            applied.generation,
            applied.changed_keys.len()
        );
        let timestamp_ms = inner.virtual_ms;
        let _entry = inner.audit.record(
            "access.radio.apply",
            "integration",
            "success",
            &detail,
            timestamp_ms,
        )?;
        push_log(
            &mut inner,
            "info",
            &format!("access radio apply generation={}", applied.generation),
        );
        Ok(())
    }
}

fn optional_u32(value: &serde_json::Value, field: &str) -> Result<Option<u32>, DaemonError> {
    if value.is_null() {
        return Ok(None);
    }
    let number = value
        .as_u64()
        .ok_or_else(|| DaemonError::InvalidConfig(format!("radio {field} must be an integer")))?;
    Ok(Some(u32::try_from(number).map_err(|_| {
        DaemonError::InvalidConfig(format!("radio {field} is out of range"))
    })?))
}

fn optional_u16(value: &serde_json::Value, field: &str) -> Result<Option<u16>, DaemonError> {
    if value.is_null() {
        return Ok(None);
    }
    let number = value
        .as_u64()
        .ok_or_else(|| DaemonError::InvalidConfig(format!("radio {field} must be an integer")))?;
    Ok(Some(u16::try_from(number).map_err(|_| {
        DaemonError::InvalidConfig(format!("radio {field} is out of range"))
    })?))
}

fn optional_u8(value: &serde_json::Value, field: &str) -> Result<Option<u8>, DaemonError> {
    if value.is_null() {
        return Ok(None);
    }
    let number = value
        .as_u64()
        .ok_or_else(|| DaemonError::InvalidConfig(format!("radio {field} must be an integer")))?;
    Ok(Some(u8::try_from(number).map_err(|_| {
        DaemonError::InvalidConfig(format!("radio {field} is out of range"))
    })?))
}

impl ApiStateSource for DaemonState {
    #[allow(
        clippy::too_many_arguments,
        reason = "state-source sync exchange mirrors request fields for one CRDT operation"
    )]
    fn sync_folder_exchange(
        &self,
        folder_id: &str,
        action: &str,
        document_id: &str,
        index: u32,
        text: &str,
        state_vector_hex: &str,
        delta_hex: &str,
    ) -> Result<net_api::SyncFolderExchangeResponse, ApiError> {
        {
            let extras = self.extras.lock().map_err(|_| {
                ApiError::from(DaemonError::Operation(String::from(
                    "workspace extras lock poisoned",
                )))
            })?;
            if !extras
                .sync_folders()
                .iter()
                .any(|entry| entry.id == folder_id)
            {
                return Err(ApiError::from(DaemonError::Operation(String::from(
                    "sync folder not found",
                ))));
            }
        }
        let doc_id = document_id.trim();
        if doc_id.is_empty() || doc_id.len() > 256 {
            return Err(ApiError::InvalidRequest(String::from(
                "document_id is required and must be <= 256 bytes",
            )));
        }
        self.sync_legacy_pull(folder_id, action, doc_id);
        let signing_key = self
            .mesh_link_identity
            .lock()
            .map_err(|_| {
                ApiError::from(DaemonError::Operation(String::from(
                    "mesh link identity lock poisoned",
                )))
            })?
            .clone();
        let (changed, delta_hex_out, text_out) = self
            .with_services(|services| match action {
                "create_document" => {
                    services.sync_add_document(document_id, net_sync::DocumentType::Structured)?;
                    let current_text = services.sync_document_text(doc_id)?;
                    Ok((true, String::new(), current_text))
                }
                "append_text" => {
                    let key = signing_key.as_ref().ok_or_else(|| {
                        DaemonError::Operation(String::from(
                            "node signing identity is unavailable for local sync operations",
                        ))
                    })?;
                    let op = net_sync::SyncDocumentOp::InsertText {
                        index,
                        text: text.to_string(),
                    };
                    let _event = services.sync_apply_local(doc_id, op, key)?;
                    let current_text = services.sync_document_text(doc_id)?;
                    Ok((true, String::new(), current_text))
                }
                "state_vector" => {
                    let state_vector = services.sync_state_vector(doc_id)?;
                    let current_text = services.sync_document_text(doc_id)?;
                    Ok((false, hex_bytes(&state_vector), current_text))
                }
                "delta" => {
                    let state_vector = if state_vector_hex.trim().is_empty() {
                        Vec::new()
                    } else {
                        decode_hex_bytes(state_vector_hex.trim()).map_err(|()| {
                            DaemonError::Operation(String::from("invalid sync state vector hex"))
                        })?
                    };
                    let delta = services.sync_delta_message(doc_id, &state_vector)?;
                    let current_text = services.sync_document_text(doc_id)?;
                    Ok((false, hex_bytes(&delta), current_text))
                }
                "apply_delta" => {
                    let delta = decode_hex_bytes(delta_hex.trim()).map_err(|()| {
                        DaemonError::Operation(String::from("invalid sync delta hex"))
                    })?;
                    if net_sync::DeltaMessage::decode(&delta)?.document_id != doc_id {
                        return Err(DaemonError::Operation(String::from(
                            "sync delta belongs to another document",
                        )));
                    }
                    services.sync_apply_delta(&delta)?;
                    let current_text = services.sync_document_text(doc_id)?;
                    Ok((true, String::new(), current_text))
                }
                _ => Err(DaemonError::InvalidConfig(String::from(
                    "unsupported sync folder exchange action",
                ))),
            })
            .map_err(ApiError::from)?;
        self.sync_legacy_push(folder_id, action, doc_id, &text_out);
        Ok(net_api::SyncFolderExchangeResponse {
            changed,
            document_id: doc_id.to_string(),
            text: text_out,
            delta_hex: delta_hex_out,
        })
    }

    #[allow(
        clippy::too_many_lines,
        reason = "share-link reads cover share descriptors and completed resource payloads with shared limits"
    )]
    fn read_share_link(
        &self,
        id: &str,
        max_bytes: u64,
    ) -> Result<net_api::ReadShareLinkResponse, ApiError> {
        let maybe_link = {
            let extras = self.extras.lock().map_err(|_| {
                ApiError::from(DaemonError::Operation(String::from(
                    "workspace extras lock poisoned",
                )))
            })?;
            extras
                .share_links()
                .iter()
                .find(|entry| entry.id == id)
                .cloned()
        };
        let limit_u64 = if max_bytes == 0 {
            MAX_SHARE_READ_BYTES
        } else {
            max_bytes.min(MAX_SHARE_READ_BYTES)
        };
        let Some(link) = maybe_link else {
            // Completed inbound resource transfers are readable through the
            // same read-only media path so a received file can be previewed or
            // downloaded without exposing a daemon-local filesystem path.
            let resource_content = {
                let resources = self.resources.lock().map_err(|_| {
                    ApiError::from(DaemonError::Operation(String::from(
                        "resource runtime lock poisoned",
                    )))
                })?;
                resources.local_payload(id).map(<[u8]>::to_vec)
            }
            .or_else(|| {
                let dir = self.state_dir.as_deref()?;
                self.extras.lock().ok()?.read_resource(dir, id)
            });
            let Some(content) = resource_content else {
                return Err(ApiError::from(DaemonError::Operation(String::from(
                    "share link or completed resource transfer not found",
                ))));
            };
            if u64::try_from(content.len()).unwrap_or(u64::MAX) > limit_u64 {
                return Err(ApiError::from(DaemonError::Operation(String::from(
                    "completed resource exceeds read limit",
                ))));
            }
            let digest = net_crypto::hash::sha512(&content).map_err(|_| {
                ApiError::from(DaemonError::Operation(String::from("share digest failed")))
            })?;
            let short_id: String = id.chars().take(12).collect();
            return Ok(net_api::ReadShareLinkResponse {
                id: id.to_string(),
                kind: String::from("resource"),
                target: id.to_string(),
                label: format!("received-{short_id}"),
                size_bytes: u64::try_from(content.len()).unwrap_or(u64::MAX),
                digest_hex: hex_bytes(&digest),
                content,
            });
        };
        let clock_ms = self.lock().map_err(ApiError::from)?.clock_ms;
        if link.expires_at_ms != 0 && link.expires_at_ms <= clock_ms {
            return Err(ApiError::from(DaemonError::Operation(String::from(
                "share link has expired",
            ))));
        }
        let limit = usize::try_from(limit_u64).unwrap_or(usize::MAX);
        let content = match link.kind.as_str() {
            "file" => {
                let metadata = std::fs::metadata(&link.target).map_err(|_| {
                    ApiError::from(DaemonError::Operation(String::from(
                        "shared file target is unavailable",
                    )))
                })?;
                if !metadata.is_file() {
                    return Err(ApiError::from(DaemonError::Operation(String::from(
                        "shared file target is not a regular file",
                    ))));
                }
                if metadata.len() > limit_u64 {
                    return Err(ApiError::from(DaemonError::Operation(String::from(
                        "shared file exceeds read limit",
                    ))));
                }
                std::fs::read(&link.target).map_err(|_| {
                    ApiError::from(DaemonError::Operation(String::from(
                        "shared file could not be read",
                    )))
                })?
            }
            "site" => self
                .with_services(|services| services.read_site_root_asset(&link.target, limit))
                .map_err(ApiError::from)?,
            _ => {
                return Err(ApiError::from(DaemonError::Operation(String::from(
                    "unsupported share link kind",
                ))));
            }
        };
        let digest = net_crypto::hash::sha512(&content).map_err(|_| {
            ApiError::from(DaemonError::Operation(String::from("share digest failed")))
        })?;
        Ok(net_api::ReadShareLinkResponse {
            id: link.id,
            kind: link.kind,
            target: link.target,
            label: link.label,
            size_bytes: u64::try_from(content.len()).unwrap_or(u64::MAX),
            digest_hex: hex_bytes(&digest),
            content,
        })
    }

    fn install_plugin(
        &self,
        manifest_path: &str,
        wasm_path: &str,
        token_chain_hex: &[String],
    ) -> Result<net_api::InstallPluginResponse, ApiError> {
        let (role, envelope, enabled, clock_ms) = {
            let inner = self.lock().map_err(ApiError::from)?;
            (
                inner.role,
                inner
                    .config
                    .node
                    .preset
                    .to_intent_preset()
                    .default_envelope(),
                inner.config.plugins.enabled,
                inner.clock_ms,
            )
        };
        if !enabled {
            return Err(ApiError::from(DaemonError::Operation(String::from(
                "plugins.enabled must be true before installing plugins",
            ))));
        }
        let clock_secs = clock_ms.checked_div(1_000).unwrap_or(0);
        let time = TimeConfidence::new(clock_secs, 250).map_err(ApiError::from)?;
        let revocations = self
            .revocations
            .lock()
            .map_err(|_| {
                ApiError::from(DaemonError::Operation(String::from(
                    "revocation lock poisoned",
                )))
            })?
            .clone();
        let plugin_id = self
            .with_services(|services| {
                services.install_plugin_files(
                    std::path::Path::new(manifest_path),
                    std::path::Path::new(wasm_path),
                    token_chain_hex,
                    role,
                    envelope,
                    &time,
                    &revocations,
                )
            })
            .map_err(ApiError::from)?;
        Ok(net_api::InstallPluginResponse {
            plugin_id,
            started: true,
        })
    }

    #[allow(
        clippy::too_many_lines,
        reason = "workspace snapshot maps persisted contacts, profiles, extras, pause state, and installed plugins"
    )]
    fn get_workspace(&self) -> Result<net_api::GetWorkspaceResponse, ApiError> {
        let now_ms = daemon_current_time_ms(self)?;
        let contacts = self
            .contacts_snapshot()
            .map_err(ApiError::from)?
            .into_iter()
            .map(|contact| {
                self.workspace_contact_with_services(contact, now_ms)
                    .map_err(ApiError::from)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let profiles = self
            .profiles_snapshot()
            .map_err(ApiError::from)?
            .into_iter()
            .map(|profile| net_api::WorkspaceProfile {
                name: profile.name,
                description: profile.description,
                toml: profile.toml,
                updated_at_ms: profile.updated_at_ms,
            })
            .collect();
        let mode = self.connectivity_mode().map_err(ApiError::from)?;
        let connectivity = match mode {
            ConnectivityMode::Online => net_api::ConnectivityStatus {
                paused: false,
                since_ms: 0,
                reason: String::new(),
            },
            ConnectivityMode::Paused { since_ms, reason } => net_api::ConnectivityStatus {
                paused: true,
                since_ms,
                reason,
            },
        };
        let (share_links, sync_folders, sync_conflicts, attachments, workflows_json) = {
            let guard = self.extras.lock().map_err(|_| {
                ApiError::from(DaemonError::Operation(String::from(
                    "workspace extras lock poisoned",
                )))
            })?;
            let share_links = guard
                .share_links()
                .iter()
                .map(|entry| net_api::WorkspaceShareLink {
                    id: entry.id.clone(),
                    kind: entry.kind.clone(),
                    target: entry.target.clone(),
                    label: entry.label.clone(),
                    created_at_ms: entry.created_at_ms,
                    expires_at_ms: entry.expires_at_ms,
                })
                .collect();
            let sync_folders = guard
                .sync_folders()
                .iter()
                .map(|entry| net_api::WorkspaceSyncFolder {
                    id: entry.id.clone(),
                    name: entry.name.clone(),
                    local_path: entry.local_path.clone(),
                    invite_code: entry.invite_code.clone(),
                    conflict_policy: entry.conflict_policy.clone(),
                    created_at_ms: entry.created_at_ms,
                    last_synced_ms: entry.last_synced_ms,
                })
                .collect();
            let sync_conflicts = guard
                .sync_conflicts()
                .iter()
                .map(|entry| net_api::WorkspaceSyncConflict {
                    id: entry.id.clone(),
                    folder_id: entry.folder_id.clone(),
                    path: entry.path.clone(),
                    detail: entry.detail.clone(),
                    resolution: entry.resolution.clone(),
                    resolved: entry.resolved,
                    created_at_ms: entry.created_at_ms,
                })
                .collect();
            let attachments = guard
                .attachments()
                .iter()
                .map(workspace_attachment_info)
                .collect();
            let workflows_json = guard.workflows_json().to_string();
            (
                share_links,
                sync_folders,
                sync_conflicts,
                attachments,
                workflows_json,
            )
        };
        let installed_plugins = if self.lock().map_err(ApiError::from)?.config.plugins.enabled {
            self.with_services(|services| services.installed_plugin_health())
                .map_err(ApiError::from)?
                .into_iter()
                .map(|health| net_api::WorkspaceInstalledPlugin {
                    plugin_id: health.plugin_id,
                    status: match health.status {
                        net_plugins::PluginStatus::Loaded => String::from("loaded"),
                        net_plugins::PluginStatus::Running => String::from("running"),
                        net_plugins::PluginStatus::Stopped => String::from("stopped"),
                        net_plugins::PluginStatus::Failed => String::from("failed"),
                        _ => String::from("unknown"),
                    },
                })
                .collect()
        } else {
            Vec::new()
        };
        Ok(net_api::GetWorkspaceResponse {
            contacts,
            profiles,
            connectivity: Some(connectivity),
            share_links,
            sync_folders,
            sync_conflicts,
            installed_plugins,
            attachments,
            workflows_json,
        })
    }

    fn mutate_contact(
        &self,
        action: &str,
        peer: &str,
        petname: &str,
        claimed_name: &str,
        endpoint: &str,
    ) -> Result<net_api::MutateContactResponse, ApiError> {
        let now_ms = daemon_current_time_ms(self)?;
        let changed = match action {
            "upsert" => self
                .upsert_contact(peer, petname, claimed_name, endpoint, now_ms)
                .map_err(ApiError::from)?,
            "rebind" => self
                .upsert_contact_checked(peer, petname, claimed_name, endpoint, true, now_ms)
                .map_err(ApiError::from)
                .map(|_| true)?,
            "verify" => {
                self.set_contact_verified(peer, true)
                    .map_err(ApiError::from)?;
                true
            }
            "unverify" => {
                self.set_contact_verified(peer, false)
                    .map_err(ApiError::from)?;
                true
            }
            "block" => {
                self.set_contact_blocked(peer, true)
                    .map_err(ApiError::from)?;
                true
            }
            "unblock" => {
                self.set_contact_blocked(peer, false)
                    .map_err(ApiError::from)?;
                true
            }
            "remove" => self.remove_contact(peer).map_err(ApiError::from)?,
            "refresh_services" => self
                .refresh_contact_services(peer, now_ms)
                .map_err(ApiError::from)?,
            _ => {
                return Err(ApiError::InvalidRequest(String::from(
                    "unsupported contact action",
                )));
            }
        };
        let contacts = self
            .contacts_snapshot()
            .map_err(ApiError::from)?
            .into_iter()
            .map(|contact| {
                self.workspace_contact_with_services(contact, now_ms)
                    .map_err(ApiError::from)
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(net_api::MutateContactResponse { changed, contacts })
    }

    fn save_profile(
        &self,
        name: &str,
        description: &str,
        toml: &str,
    ) -> Result<net_api::SaveProfileResponse, ApiError> {
        let now_ms = daemon_current_time_ms(self)?;
        let replaced = self
            .save_workspace_profile(name, description, toml, now_ms)
            .map_err(ApiError::from)?;
        let profiles = self
            .profiles_snapshot()
            .map_err(ApiError::from)?
            .into_iter()
            .map(|profile| net_api::WorkspaceProfile {
                name: profile.name,
                description: profile.description,
                toml: profile.toml,
                updated_at_ms: profile.updated_at_ms,
            })
            .collect();
        Ok(net_api::SaveProfileResponse { replaced, profiles })
    }

    fn delete_profile(&self, name: &str) -> Result<net_api::DeleteProfileResponse, ApiError> {
        let removed = self
            .delete_workspace_profile(name)
            .map_err(ApiError::from)?;
        let profiles = self
            .profiles_snapshot()
            .map_err(ApiError::from)?
            .into_iter()
            .map(|profile| net_api::WorkspaceProfile {
                name: profile.name,
                description: profile.description,
                toml: profile.toml,
                updated_at_ms: profile.updated_at_ms,
            })
            .collect();
        Ok(net_api::DeleteProfileResponse { removed, profiles })
    }

    fn get_dns_policy(&self) -> Result<net_api::GetDnsPolicyResponse, ApiError> {
        let (blocklist_text, allowlist_text, blocked_entries, allowed_entries) = {
            let policy = self.dns_policy.lock().map_err(|_| {
                ApiError::from(DaemonError::Operation(String::from(
                    "DNS policy lock poisoned",
                )))
            })?;
            let (blocked, allowed) = policy.texts();
            (
                String::from(blocked),
                String::from(allowed),
                u32::try_from(policy.blocklist().blocked_len()).unwrap_or(u32::MAX),
                u32::try_from(policy.blocklist().allowed_len()).unwrap_or(u32::MAX),
            )
        };
        let runtime_status = self
            .dns_stub
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .map(DnsStubRuntime::status);
        let status = runtime_status.unwrap_or_else(|| crate::dns_stub::DnsStubStatus {
            enabled: false,
            listen: self.dns_config.stub_listen.clone(),
            upstream: self.dns_config.upstream.clone().unwrap_or_default(),
            ..crate::dns_stub::DnsStubStatus::default()
        });
        Ok(net_api::GetDnsPolicyResponse {
            blocklist_text,
            allowlist_text,
            status: Some(net_api::DnsPolicyStatus {
                stub_enabled: status.enabled,
                listen: status.listen,
                upstream: status.upstream,
                queries: status.queries,
                blocked: status.blocked,
                forwarded: status.forwarded,
                errors: status.errors,
                blocked_entries,
                allowed_entries,
            }),
        })
    }

    fn update_dns_blocklist(
        &self,
        blocklist_text: &str,
        allowlist_text: &str,
    ) -> Result<net_api::UpdateDnsBlocklistResponse, ApiError> {
        {
            let mut policy = self.dns_policy.lock().map_err(|_| {
                ApiError::from(DaemonError::Operation(String::from(
                    "DNS policy lock poisoned",
                )))
            })?;
            policy
                .update(self.state_dir.as_deref(), blocklist_text, allowlist_text)
                .map_err(ApiError::from)?;
            let mut shared = self.dns_blocklist.lock().map_err(|_| {
                ApiError::from(DaemonError::Operation(String::from(
                    "DNS blocklist lock poisoned",
                )))
            })?;
            *shared = policy.blocklist().clone();
        }
        let policy = self.get_dns_policy()?;
        Ok(net_api::UpdateDnsBlocklistResponse {
            updated: true,
            blocklist_text: policy.blocklist_text,
            allowlist_text: policy.allowlist_text,
            status: policy.status,
        })
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "state-source mutation mirrors request fields for one workspace extras action"
    )]
    fn mutate_workspace_extras(
        &self,
        action: &str,
        id: &str,
        kind: &str,
        target: &str,
        label: &str,
        name: &str,
        conflict_policy: &str,
        expires_at_ms: u64,
        resolution: &str,
    ) -> Result<net_api::MutateWorkspaceExtrasResponse, ApiError> {
        self.sync_legacy_resolve(action, id, resolution)
            .map_err(ApiError::from)?;
        let mut guard = self.extras.lock().map_err(|_| {
            ApiError::from(DaemonError::Operation(String::from(
                "workspace extras lock poisoned",
            )))
        })?;
        let now_ms = daemon_current_time_ms(self)?;
        let mut content_hex = String::new();
        let changed = match action {
            "share_create" => {
                let _id = guard
                    .create_share_link(kind, target, label, expires_at_ms, now_ms)
                    .map_err(ApiError::from)?;
                true
            }
            "share_delete" => guard.delete_share_link(id),
            "attachment_upload" => {
                let dir = self.state_dir.as_ref().ok_or_else(|| {
                    ApiError::from(DaemonError::Operation(String::from(
                        "attachment storage is unavailable",
                    )))
                })?;
                let meta: serde_json::Value = serde_json::from_str(resolution).map_err(|_| {
                    ApiError::from(DaemonError::Operation(String::from(
                        "attachment metadata is invalid",
                    )))
                })?;
                let content = meta
                    .get("content_hex")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                let bytes = decode_hex_bytes(content).map_err(|()| {
                    ApiError::from(DaemonError::Operation(String::from(
                        "attachment content is invalid",
                    )))
                })?;
                if (expires_at_ms != 0 && u64::try_from(bytes.len()).ok() != Some(expires_at_ms))
                    || bytes.len() > crate::workspace::MAX_ATTACHMENT_BYTES
                {
                    return Err(ApiError::from(DaemonError::Operation(String::from(
                        "attachment size does not match content",
                    ))));
                }
                let share_link = meta
                    .get("share_link")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                let message_id = meta
                    .get("message_id")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                if kind.trim() == "received" {
                    return Err(ApiError::from(DaemonError::PolicyRefused(String::from(
                        "received attachments are created only by the daemon",
                    ))));
                }
                if kind.trim() != "outbound" {
                    return Err(ApiError::from(DaemonError::Operation(String::from(
                        "attachment direction must be outbound",
                    ))));
                }
                let _attachment_id = guard
                    .store_file(
                        dir,
                        &crate::workspace::NewFile {
                            conversation: target,
                            received: false,
                            name: label,
                            mime: name,
                            purpose: "attachment",
                            peer: "",
                            transfer: "",
                            share_link,
                            message_id,
                            now: now_ms,
                        },
                        &bytes,
                    )
                    .map_err(ApiError::from)?;
                true
            }
            "attachment_read" => {
                let dir = self.state_dir.as_ref().ok_or_else(|| {
                    ApiError::from(DaemonError::Operation(String::from(
                        "attachment storage is unavailable",
                    )))
                })?;
                if !guard
                    .attachments()
                    .iter()
                    .any(|entry| entry.id == id && entry.state != "deleted")
                {
                    return Err(ApiError::from(DaemonError::Operation(String::from(
                        "attachment not found",
                    ))));
                }
                let bytes = guard.read_file(dir, id).map_err(ApiError::from)?;
                content_hex = encode_hex_bytes(&bytes);
                false
            }
            "attachment_mark_sent" => {
                if guard
                    .file(id)
                    .is_some_and(|entry| entry.direction == "received")
                {
                    return Err(ApiError::from(DaemonError::PolicyRefused(String::from(
                        "received attachments cannot be relinked",
                    ))));
                }
                guard
                    .mark_attachment_sent(id, resolution, conflict_policy)
                    .map_err(ApiError::from)?;
                true
            }
            "attachment_delete" => {
                let deleted = guard.delete_attachment(id);
                if deleted && let Some(dir) = &self.state_dir {
                    guard.collect_file(dir, id).map_err(ApiError::from)?;
                }
                deleted
            }
            "attachment_delete_scope" => {
                let removed = guard.delete_attachments_in_scope(kind);
                if let Some(dir) = &self.state_dir {
                    for attachment_id in &removed {
                        guard
                            .collect_file(dir, attachment_id)
                            .map_err(ApiError::from)?;
                    }
                }
                !removed.is_empty()
            }
            "attachment_delete_many" => {
                let ids: Vec<String> = serde_json::from_str(resolution).map_err(|_| {
                    ApiError::from(DaemonError::Operation(String::from(
                        "attachment identifier list is invalid",
                    )))
                })?;
                let mut any = false;
                for attachment_id in &ids {
                    if guard.delete_attachment(attachment_id) {
                        any = true;
                        if let Some(dir) = &self.state_dir {
                            guard
                                .collect_file(dir, attachment_id)
                                .map_err(ApiError::from)?;
                        }
                    }
                }
                any
            }
            "message_delete" => {
                let request: serde_json::Value =
                    serde_json::from_str(resolution).map_err(|_| {
                        ApiError::from(DaemonError::Operation(String::from(
                            "message deletion request is invalid",
                        )))
                    })?;
                let message_ids: Vec<String> = request
                    .get("message_ids")
                    .cloned()
                    .map(serde_json::from_value)
                    .transpose()
                    .map_err(|_| {
                        ApiError::from(DaemonError::Operation(String::from(
                            "message identifier list is invalid",
                        )))
                    })?
                    .ok_or_else(|| {
                        ApiError::from(DaemonError::Operation(String::from(
                            "message identifier list is required",
                        )))
                    })?;
                if message_ids.is_empty() || message_ids.len() > 4096 {
                    return Err(ApiError::from(DaemonError::Operation(String::from(
                        "message identifier list is outside limits",
                    ))));
                }
                let remove_attachments = request
                    .get("remove_attachments")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(true);
                let removed = guard.delete_message_attachments(&message_ids, remove_attachments);
                if let Some(dir) = &self.state_dir {
                    for attachment_id in &removed {
                        guard
                            .collect_file(dir, attachment_id)
                            .map_err(ApiError::from)?;
                    }
                }
                let deleted = self
                    .with_services(|services| services.delete_messages(&message_ids))
                    .map_err(ApiError::from)?;
                deleted > 0 || !removed.is_empty()
            }
            "conversation_delete" => {
                let message_ids: Vec<String> = serde_json::from_str(resolution).map_err(|_| {
                    ApiError::from(DaemonError::Operation(String::from(
                        "message identifier list is invalid",
                    )))
                })?;
                let removed = guard.delete_conversation_attachments(target);
                if let Some(dir) = &self.state_dir {
                    for attachment_id in &removed {
                        guard
                            .collect_file(dir, attachment_id)
                            .map_err(ApiError::from)?;
                    }
                }
                let deleted = self
                    .with_services(|services| services.delete_messages(&message_ids))
                    .map_err(ApiError::from)?;
                deleted > 0 || !removed.is_empty()
            }
            "workflow_save" => {
                return Err(ApiError::InvalidRequest(String::from(
                    "workflow_save is retired; use WorkflowCall operations",
                )));
            }
            "sync_add" => {
                let _created = guard
                    .add_sync_folder(name, target, conflict_policy, now_ms)
                    .map_err(ApiError::from)?;
                true
            }
            "sync_rotate_invite" => {
                let _code = guard.rotate_sync_invite(id).map_err(ApiError::from)?;
                true
            }
            "sync_delete" => guard.delete_sync_folder(id),
            "sync_conflict_record" => {
                let _conflict = guard
                    .record_conflict(id, target, label, now_ms)
                    .map_err(ApiError::from)?;
                true
            }
            "sync_conflict_resolve" => {
                guard
                    .resolve_conflict(id, resolution)
                    .map_err(ApiError::from)?;
                true
            }
            _ => {
                return Err(ApiError::InvalidRequest(String::from(
                    "unsupported workspace extras action",
                )));
            }
        };
        if let Some(dir) = &self.state_dir {
            guard.save(dir).map_err(ApiError::from)?;
        }
        let share_links = guard
            .share_links()
            .iter()
            .map(|entry| net_api::WorkspaceShareLink {
                id: entry.id.clone(),
                kind: entry.kind.clone(),
                target: entry.target.clone(),
                label: entry.label.clone(),
                created_at_ms: entry.created_at_ms,
                expires_at_ms: entry.expires_at_ms,
            })
            .collect();
        let sync_folders = guard
            .sync_folders()
            .iter()
            .map(|entry| net_api::WorkspaceSyncFolder {
                id: entry.id.clone(),
                name: entry.name.clone(),
                local_path: entry.local_path.clone(),
                invite_code: entry.invite_code.clone(),
                conflict_policy: entry.conflict_policy.clone(),
                created_at_ms: entry.created_at_ms,
                last_synced_ms: entry.last_synced_ms,
            })
            .collect();
        let sync_conflicts = guard
            .sync_conflicts()
            .iter()
            .map(|entry| net_api::WorkspaceSyncConflict {
                id: entry.id.clone(),
                folder_id: entry.folder_id.clone(),
                path: entry.path.clone(),
                detail: entry.detail.clone(),
                resolution: entry.resolution.clone(),
                resolved: entry.resolved,
                created_at_ms: entry.created_at_ms,
            })
            .collect();
        let attachments = guard
            .attachments()
            .iter()
            .map(workspace_attachment_info)
            .collect();
        let workflows_json = guard.workflows_json().to_string();
        Ok(net_api::MutateWorkspaceExtrasResponse {
            changed,
            share_links,
            sync_folders,
            sync_conflicts,
            attachments,
            content_hex,
            workflows_json,
        })
    }

    fn set_connectivity_paused(
        &self,
        paused: bool,
        reason: &str,
        now_ms: u64,
    ) -> Result<net_api::SetConnectivityPausedResponse, ApiError> {
        let effective_now_ms = if now_ms == 0 || self.clock_is_live() {
            daemon_current_time_ms(self)?
        } else {
            now_ms
        };
        if paused {
            self.pause_connectivity(reason, effective_now_ms)
                .map_err(ApiError::from)?;
        } else {
            self.require_emergency_stop_cleared()
                .map_err(ApiError::from)?;
            self.resume_connectivity().map_err(ApiError::from)?;
        }
        Ok(net_api::SetConnectivityPausedResponse {
            paused,
            changed: true,
        })
    }

    fn node_status(&self) -> Result<NodeStatus, ApiError> {
        let (
            role,
            envelope,
            preset,
            generation,
            suite_id,
            config_contact_plan_active,
            policy_provenance,
            event_epoch,
            now_ms,
        ) = {
            let inner = self.lock().map_err(ApiError::from)?;
            let envelope = if inner.profile.e0_only
                || inner.config.node.preset == net_config::PresetName::Field
            {
                String::from("e0")
            } else {
                String::from("e2")
            };
            (
                inner.role.key().to_string(),
                envelope,
                inner.config.node.preset.key().to_string(),
                inner.generation,
                u32::from(inner.config.crypto.suite_floor),
                inner.config.resilience.contact_plan_id.is_some(),
                inner.policy_provenance.clone(),
                inner.event_epoch,
                inner.clock_ms.max(inner.virtual_ms),
            )
        };
        let mut peers = BTreeSet::new();
        if let Ok(fastpath) = self.fastpath.lock() {
            for session in fastpath.statuses() {
                let peer = session.peer_key_prefix.trim().to_string();
                if peer.is_empty() {
                    let remote = session.remote.trim().to_string();
                    if !remote.is_empty() {
                        peers.insert(remote);
                    }
                } else {
                    peers.insert(peer);
                }
            }
        }
        if let Ok(mesh) = self.mesh.lock() {
            for path in mesh.paths_at(now_ms) {
                if !path.destination.is_empty() {
                    peers.insert(path.destination);
                }
            }
        }
        if let Ok(links) = self.mesh_links.lock() {
            for endpoint in links.session_endpoints() {
                peers.insert(endpoint.to_string());
            }
        }
        let active_peers = u32::try_from(peers.len()).unwrap_or(u32::MAX);
        let (service_snapshot, contact_plan_active) = self.services.lock().map_or_else(
            |_| (WorkloadServiceSnapshot::default(), false),
            |services| {
                let snapshot = services.snapshot();
                let contact_plan_active = services.dtn_contact_plan().ok().flatten().is_some();
                (snapshot, contact_plan_active)
            },
        );
        let queue_depth = u32::try_from(service_snapshot.dtn_entries).unwrap_or(u32::MAX);
        let local_endpoint_hex = self
            .mesh
            .lock()
            .ok()
            .and_then(|mesh| mesh.local_endpoint())
            .map_or_else(String::new, |endpoint| endpoint.to_string());
        Ok(NodeStatus {
            role,
            envelope,
            preset,
            generation,
            active_peers,
            queue_depth,
            airtime_utilization_permille: 0,
            duty_cycle_compliant: true,
            suite_id,
            suite_state: String::from("active"),
            contact_window_active: config_contact_plan_active || contact_plan_active,
            policy_provenance,
            local_endpoint_hex,
            event_epoch,
        })
    }

    fn subscribe(&self, after_sequence: u64) -> Result<EventStream, ApiError> {
        let mut inner = self.lock().map_err(ApiError::from)?;
        let (sender, receiver) = tokio::sync::mpsc::channel::<ApiEvent>(256);
        inner.subscribers.push(sender);
        let mut initial = Vec::with_capacity(inner.events.len().min(MAX_RETAINED_EVENTS));
        for event in &inner.events {
            if event.sequence > after_sequence && initial.len() < MAX_RETAINED_EVENTS {
                initial.push(event.clone());
            }
        }
        let initial_stream =
            tokio_stream::iter(initial.into_iter().map(Ok::<ApiEvent, tonic::Status>));
        let live_stream = ReceiverStream::new(receiver).map(Ok::<ApiEvent, tonic::Status>);
        Ok(EventStream::new(initial_stream.chain(live_stream)))
    }

    fn plan_config(
        &self,
        expected_generation: u64,
        desired_toml: &str,
    ) -> Result<ConfigPlanResponse, ApiError> {
        let mut inner = self.lock().map_err(ApiError::from)?;
        let prepared = Self::evaluate_locked(&inner, expected_generation, desired_toml)
            .map_err(ApiError::from)?;
        let message = format!(
            "config plan expected_generation={} next_generation={} changes={}",
            prepared.response.expected_generation,
            prepared.response.next_generation,
            prepared.response.changes.len()
        );
        let detail = format!(
            "expected_generation={} next_generation={} changes={}",
            prepared.response.expected_generation,
            prepared.response.next_generation,
            prepared.response.changes.len()
        );
        let plan_timestamp_ms = inner.virtual_ms;
        let entry = inner.audit.record(
            "config.plan",
            "session:config",
            "success",
            &detail,
            plan_timestamp_ms,
        )?;
        push_log(
            &mut inner,
            "info",
            &format!(
                "audit action={} seq={} scope={} outcome={}",
                entry.action, entry.sequence, entry.scope, entry.outcome
            ),
        );
        push_log(&mut inner, "info", &message);
        Ok(prepared.response)
    }

    #[allow(
        clippy::too_many_lines,
        reason = "apply_config validates, reconfigures live services with rollback, journals, and emits events atomically"
    )]
    fn apply_config(
        &self,
        expected_generation: u64,
        desired_toml: &str,
    ) -> Result<ApplyConfigResponse, ApiError> {
        let mut inner = self.lock().map_err(ApiError::from)?;
        if inner.supervisor.is_emergency_stopped() {
            return Err(ApiError::from(DaemonError::Supervisor(String::from(
                "emergency stop is latched",
            ))));
        }
        let prepared = Self::evaluate_locked(&inner, expected_generation, desired_toml)
            .map_err(ApiError::from)?;
        let deferring = workflows::deferring();
        if !deferring && prepared.document.radio != inner.config.radio {
            return Err(ApiError::from(DaemonError::InvalidConfig(String::from(
                "radio configuration changes require a netd restart",
            ))));
        }
        if !deferring && prepared.document.messaging != inner.config.messaging {
            return Err(ApiError::from(DaemonError::InvalidConfig(String::from(
                "messaging transport changes require a netd restart",
            ))));
        }
        if !deferring && prepared.document.telemetry != inner.config.telemetry {
            return Err(ApiError::from(DaemonError::InvalidConfig(String::from(
                "telemetry ingest/export changes require a netd restart",
            ))));
        }
        let request_detail = format!(
            "expected_generation={} next_generation={} changes={}",
            prepared.response.expected_generation,
            prepared.response.next_generation,
            prepared.response.changes.len()
        );
        let request_timestamp_ms = inner.virtual_ms;
        let _requested = inner.audit.record(
            "config.apply.requested",
            "session:config",
            "pending",
            &request_detail,
            request_timestamp_ms,
        )?;
        let previous_store_forward = effective_store_forward(&inner.config);
        let next_store_forward = effective_store_forward(&prepared.document);
        let store_forward_changed = next_store_forward != previous_store_forward;
        let previous_messaging = messaging_settings(&inner.config, inner.role);
        let next_messaging = messaging_settings(&prepared.document, inner.role);
        let messaging_changed = previous_messaging != next_messaging;
        let service_config_changed = store_forward_changed || messaging_changed;
        if service_config_changed {
            let services = self.services();
            let mut guard = services.lock().map_err(|_| {
                ApiError::from(DaemonError::Operation(String::from(
                    "workload service lock poisoned",
                )))
            })?;
            if store_forward_changed {
                guard
                    .configure_store_forward(&next_store_forward)
                    .map_err(ApiError::from)?;
            }
            if messaging_changed {
                let next_local = next_messaging.0.clone();
                let next_auto_e0 = next_messaging.1;
                let next_relay = next_messaging.2;
                guard
                    .configure_messaging(next_local, next_auto_e0, next_relay)
                    .map_err(ApiError::from)?;
            }
        }
        let restore_service_config = |state: &Self| -> Result<(), DaemonError> {
            state.with_services(|services| {
                if store_forward_changed {
                    services.configure_store_forward(&previous_store_forward)?;
                }
                if messaging_changed {
                    let prev_local = previous_messaging.0.clone();
                    let prev_auto_e0 = previous_messaging.1;
                    let prev_relay = previous_messaging.2;
                    services.configure_messaging(prev_local, prev_auto_e0, prev_relay)?;
                }
                Ok(())
            })
        };
        let applied =
            ConfigPlanner::apply(&prepared.plan, inner.generation).map_err(DaemonError::from)?;
        let journal_entry = JournaledNetworkState {
            generation: applied.generation,
            intent: prepared.intent.clone(),
            config: Some(prepared.document.clone()),
        };
        let previous_journal = inner.journal.read().map_err(ApiError::from)?;
        if let Err(error) = inner.journal.write(&journal_entry) {
            if service_config_changed {
                let _restored = restore_service_config(self);
            }
            return Err(ApiError::from(error));
        }
        if let Err(error) = self.apply_host_intent(&mut inner, &prepared.intent) {
            let rollback = previous_journal.as_ref().map_or_else(
                || inner.journal.clear(),
                |previous| inner.journal.write(previous),
            );
            if service_config_changed {
                let _restored = restore_service_config(self);
            }
            if let Err(rollback_error) = rollback {
                return Err(ApiError::from(DaemonError::Journal(format!(
                    "host apply failed: {error}; journal rollback failed: {rollback_error}"
                ))));
            }
            return Err(ApiError::from(error));
        }
        let next_contribution = ContributionLimits::from_config(&prepared.document.contribution);
        let next_interfaces = crate::mesh::MeshInterfaceRegistry::from_config(&prepared.document);
        if let Ok(mut mesh) = self.mesh.lock() {
            *mesh.registry_mut() = next_interfaces;
        }
        inner.config = prepared.document;
        inner.generation = applied.generation;
        inner.policy_provenance = prepared.policy.provenance;
        if let Ok(mut limits) = self.contribution.lock() {
            *limits = next_contribution;
        }
        inner.next_operation = inner.next_operation.saturating_add(1);
        let operation_id = format!("apply-{}", inner.next_operation);
        let operation = OperationHandle {
            operation_id: operation_id.clone(),
            kind: String::from("apply_config"),
            state: String::from("completed"),
            progress_permille: 1_000,
            terminal_cause: String::new(),
        };
        let _previous = inner.operations.insert(operation_id, operation.clone());
        let detail = format!(
            "generation={} changed_keys={}",
            applied.generation,
            applied.changed_keys.len()
        );
        let completion_timestamp_ms = inner.virtual_ms;
        let audit_result = inner.audit.record(
            "config.apply.completed",
            "session:config",
            "success",
            &detail,
            completion_timestamp_ms,
        );
        match audit_result {
            Ok(entry) => push_log(
                &mut inner,
                "info",
                &format!(
                    "audit action={} seq={} scope={} outcome={}",
                    entry.action, entry.sequence, entry.scope, entry.outcome
                ),
            ),
            Err(error) => push_log(
                &mut inner,
                "warn",
                &format!("audit action=config.apply.completed outcome=write_failed error={error}"),
            ),
        }
        let message = format!(
            "config applied generation={} changed_keys={}",
            applied.generation,
            applied.changed_keys.len()
        );
        push_log(&mut inner, "info", &message);
        push_event(&mut inner, EventClass::PolicyProvenance, |event| {
            event.policy = Some(PolicyProvenanceEvent {
                key: String::from("config.generation"),
                value: applied.generation.to_string(),
                layers: vec![String::from("daemon")],
            });
        });
        notify(
            &mut inner,
            &ObservabilityEvent::ConfigApplied {
                generation: applied.generation,
                changed_keys: applied.changed_keys.len(),
            },
        );
        Ok(ApplyConfigResponse {
            operation: Some(operation),
            generation: applied.generation,
            changed_keys: applied.changed_keys,
        })
    }

    fn list_workloads(&self) -> Result<ListWorkloadsResponse, ApiError> {
        let inner = self.lock().map_err(ApiError::from)?;
        let workloads = inner
            .supervisor
            .workloads()
            .into_iter()
            .map(|workload| WorkloadStatus {
                id: workload.id,
                kind: workload.kind.name().to_string(),
                state: workload.state.name().to_string(),
                cause: workload.last_cause.unwrap_or_default(),
                restart_count: workload.restart_count,
            })
            .collect();
        Ok(ListWorkloadsResponse { workloads })
    }

    fn workload_action(
        &self,
        workload_id: &str,
        action: &str,
    ) -> Result<OperationHandle, ApiError> {
        self.gated_workload_action(workload_id, action)
            .map(|(handle, _warnings)| handle)
            .map_err(ApiError::from)
    }

    fn get_operation(&self, operation_id: &str) -> Result<Option<OperationHandle>, ApiError> {
        let inner = self.lock().map_err(ApiError::from)?;
        Ok(inner.operations.get(operation_id).cloned())
    }

    fn emergency_stop(&self, reason: &str) -> Result<EmergencyStopResponse, ApiError> {
        let now_ms = self
            .lock()
            .map_or(0, |inner| inner.clock_ms.max(inner.virtual_ms));
        self.persist_emergency_stop_latch(reason, now_ms)
            .map_err(ApiError::from)?;
        if self.state_dir.is_some() {
            let pause_reason = if reason.is_empty() {
                "emergency stop"
            } else {
                reason
            };
            if pause_reason.len() <= crate::connectivity::MAX_PAUSE_REASON_BYTES
                && !pause_reason.chars().any(|ch| ch < ' ' || ch == '\u{7f}')
            {
                let _paused = self.pause_connectivity(pause_reason, now_ms);
            } else {
                let _paused = self.pause_connectivity("emergency stop", now_ms);
            }
        }
        self.suspend_workflows();
        let stopped_fast_paths = self.stop_all_fast_path_sessions().map_err(ApiError::from)?;
        self.stop_transport_worker().map_err(ApiError::from)?;
        self.stop_dns_stub();
        self.stop_telemetry_ingest().map_err(ApiError::from)?;
        let mut guard = self.lock().map_err(ApiError::from)?;
        if let Ok(mut services) = self.services.lock() {
            services.emergency_stop();
        }
        let inner = &mut *guard;
        let report = {
            let DaemonInner {
                supervisor, host, ..
            } = inner;
            let mut hooks = HostEmergencyHooks {
                host: host.as_mut(),
            };
            supervisor.emergency_stop(&mut hooks)
        };
        let completed = report.all_ok();
        if completed {
            persist_stopped_network_intent(inner).map_err(ApiError::from)?;
        }
        let steps: Vec<String> = report.step_names().into_iter().map(String::from).collect();
        let response = EmergencyStopResponse {
            completed,
            steps: steps.clone(),
            identity_preserved: report.identity_preserved,
            ledger_preserved: report.ledger_preserved,
        };
        let event_completed = response.completed;
        push_event(inner, EventClass::EmergencyStop, move |event| {
            event.emergency_stop = Some(EmergencyStopEvent {
                reason: reason.to_string(),
                completed: event_completed,
                steps,
            });
        });
        inner.next_log_sequence = inner.next_log_sequence.saturating_add(1);
        let message = Redactor::new().redact_text(&format!(
            "emergency stop reason={reason} completed={} stopped_fast_paths={stopped_fast_paths}",
            response.completed
        ));
        inner.logs.push_back(LogLine {
            sequence: inner.next_log_sequence,
            timestamp_ms: inner.virtual_ms,
            level: String::from("warn"),
            message,
        });
        while inner.logs.len() > MAX_RETAINED_LOG_LINES {
            let _dropped = inner.logs.pop_front();
        }
        inner.observability.set_clock_ms(inner.clock_ms);
        inner
            .observability
            .on_event(&ObservabilityEvent::EmergencyStop {
                reason: reason.to_string(),
                all_ok: response.completed,
            });
        inner.next_operation = inner.next_operation.saturating_add(1);
        let operation_id = format!("emergency-{}", inner.next_operation);
        let _previous = inner.operations.insert(
            operation_id.clone(),
            OperationHandle {
                operation_id,
                kind: String::from("emergency_stop"),
                state: String::from(if completed { "completed" } else { "failed" }),
                progress_permille: if completed { 1_000 } else { 0 },
                terminal_cause: if completed {
                    String::new()
                } else {
                    String::from("emergency stop incomplete")
                },
            },
        );
        Ok(response)
    }

    fn explain_config(&self) -> Result<ExplainConfigResponse, ApiError> {
        let inner = self.lock().map_err(ApiError::from)?;
        let effective = ConfigResolver::new(inner.config.clone())
            .map_err(DaemonError::from)
            .map_err(ApiError::from)?
            .resolve()
            .map_err(DaemonError::from)
            .map_err(ApiError::from)?;
        let flattened = effective
            .flattened()
            .map_err(DaemonError::from)
            .map_err(ApiError::from)?;
        let mut entries = Vec::new();
        for (key, value) in flattened {
            let mut layers = Vec::new();
            if let Some(provenance) = effective.provenance().get(&key) {
                for item in provenance {
                    let detail = item
                        .detail
                        .as_ref()
                        .map_or_else(String::new, |detail| alloc::format!(":{detail}"));
                    layers.push(alloc::format!(
                        "{}:{}{detail}",
                        item.layer.name(),
                        item.source
                    ));
                }
            }
            entries.push(ConfigExplainEntry { key, value, layers });
        }
        Ok(ExplainConfigResponse { entries })
    }

    fn doctor(&self, repair: bool) -> Result<DoctorResponse, ApiError> {
        let mut guard = self.lock().map_err(ApiError::from)?;
        let (healthy, report) = if repair {
            let reconcile = {
                let DaemonInner { host, journal, .. } = &mut *guard;
                Doctor::repair(host.as_mut(), journal.as_ref())
                    .map_err(ApiError::from)?
                    .reconcile
            };
            guard.boot_report = reconcile.clone();
            let message = format!(
                "doctor repair restored_from_journal={} orphan_routes_removed={}",
                reconcile.restored_from_journal,
                reconcile.orphan_routes_removed.len()
            );
            push_log(&mut guard, "info", &message);
            notify(
                &mut guard,
                &ObservabilityEvent::DoctorRepair {
                    restored_from_journal: reconcile.restored_from_journal,
                    orphan_routes_removed: reconcile.orphan_routes_removed.len(),
                },
            );
            (true, reconcile)
        } else {
            let DaemonInner { host, journal, .. } = &*guard;
            let inspected =
                Doctor::inspect(host.as_ref(), journal.as_ref()).map_err(ApiError::from)?;
            (inspected.healthy, inspected.reconcile)
        };
        Ok(DoctorResponse {
            healthy,
            restored_from_journal: report.restored_from_journal,
            restored_generation: report.restored_generation,
            orphan_routes_removed: report.orphan_routes_removed,
            resolver_repaired: report.resolver_repaired,
            firewall_repaired: report.firewall_repaired,
        })
    }

    fn plan_update(
        &self,
        signed_manifest_json: &str,
        manifest_url: &str,
    ) -> Result<UpdatePlanResponse, ApiError> {
        self.plan_signed_update(signed_manifest_json, manifest_url)
            .map_err(ApiError::from)
    }

    fn apply_update(
        &self,
        signed_manifest_json: &str,
        manifest_url: &str,
        artifact: &[u8],
        artifact_path: &str,
        artifact_url: &str,
    ) -> Result<ApplyUpdateResponse, ApiError> {
        self.apply_signed_update(
            signed_manifest_json,
            manifest_url,
            artifact,
            artifact_path,
            artifact_url,
        )
        .map_err(ApiError::from)
    }

    fn get_diagnostics(&self) -> Result<DiagnosticsSnapshot, ApiError> {
        self.diagnostics_snapshot().map_err(ApiError::from)
    }

    fn grant_telemetry_consent(
        &self,
        private_export: bool,
        public_publish: bool,
        public_fields: &[String],
        _expires_at_ms: u64,
        owner_step_up: bool,
        _authorization_expires_at_ms: u64,
    ) -> Result<TelemetryConsentInfo, ApiError> {
        if !owner_step_up {
            return Err(ApiError::Unauthorized(String::from(
                "telemetry owner authorization lacks step-up",
            )));
        }
        let mut fields = BTreeSet::new();
        for name in public_fields {
            let field = crate::telemetry::parse_field(name).ok_or_else(|| {
                ApiError::InvalidRequest(format!("unknown telemetry field: {name}"))
            })?;
            fields.insert(field);
        }
        let scope = TelemetryScope {
            private_export,
            public_publish,
            public_fields: fields,
        };
        scope
            .validate()
            .map_err(|error| ApiError::InvalidRequest(error.to_string()))?;
        // Only a verified step-up grants consent; the daemon sets its expiry.
        let status = self.authz_redeem_consent(&scope)?;
        Ok(TelemetryConsentInfo {
            active: status.active,
            private_export: status.private_export,
            public_publish: status.public_publish,
            public_fields: status.public_fields,
            expires_at_ms: status.expires_at_ms,
            digest_hex: status.digest_hex,
        })
    }

    fn revoke_telemetry_consent(&self) -> Result<TelemetryConsentInfo, ApiError> {
        let now_ms = self.lock().map_err(ApiError::from)?.decision_ms();
        self.revoke_telemetry_consent().map_err(ApiError::from)?;
        self.authz_forget_consent();
        let status = self
            .telemetry_consent_status(now_ms)
            .map_err(ApiError::from)?;
        Ok(TelemetryConsentInfo {
            active: status.active,
            private_export: status.private_export,
            public_publish: status.public_publish,
            public_fields: status.public_fields,
            expires_at_ms: status.expires_at_ms,
            digest_hex: status.digest_hex,
        })
    }

    fn create_support_invite(
        &self,
        recipient_hex: &str,
        _verification_code: u32,
        ttl_seconds: u64,
    ) -> Result<SupportInboxActionResponse, ApiError> {
        let verification_code = self.authz_support_code().map_err(ApiError::from)?;
        let now_ms = self.lock().map_err(ApiError::from)?.decision_ms();
        let recipient = parse_support_id_hex(recipient_hex).map_err(ApiError::from)?;
        let id_bytes = net_crypto::random_array::<16>().map_err(|_| {
            ApiError::from(DaemonError::Operation(String::from(
                "invite identifier generation failed",
            )))
        })?;
        let invite_id = net_support::SupportId::from_bytes(id_bytes);
        let expires_at_ms = now_ms.saturating_add(ttl_seconds.saturating_mul(1_000));
        let id = invite_id.to_string();
        let recipient_bytes = *recipient.as_bytes();
        self.support_create_invite(
            *invite_id.as_bytes(),
            recipient_bytes,
            verification_code,
            expires_at_ms,
            now_ms,
        )
        .map_err(ApiError::from)?;
        let mut response = self
            .support_action_response(id, now_ms)
            .map_err(ApiError::from)?;
        response.invite_message_hex = self
            .support_invite_message_hex(invite_id)
            .map_err(ApiError::from)?;
        Ok(response)
    }

    fn authorize_support_reader(
        &self,
        reader_hex: &str,
        scopes: &[String],
        ttl_seconds: u64,
    ) -> Result<SupportInboxActionResponse, ApiError> {
        let now_ms = self.lock().map_err(ApiError::from)?.decision_ms();
        let reader = parse_support_id_hex(reader_hex).map_err(ApiError::from)?;
        let mut granted = BTreeSet::new();
        for scope in scopes {
            let parsed = match scope.trim().to_ascii_lowercase().as_str() {
                "list" => net_support::SupportScope::List,
                "read" => net_support::SupportScope::Read,
                "respond" => net_support::SupportScope::Respond,
                "delete" => net_support::SupportScope::Delete,
                _ => {
                    return Err(ApiError::InvalidRequest(format!(
                        "unknown support reader scope: {scope}"
                    )));
                }
            };
            granted.insert(parsed);
        }
        let expires_at_ms = now_ms.saturating_add(ttl_seconds.saturating_mul(1_000));
        let id = reader.to_string();
        self.support_authorize_reader(*reader.as_bytes(), granted, expires_at_ms, now_ms)
            .map_err(ApiError::from)?;
        self.support_action_response(id, now_ms)
            .map_err(ApiError::from)
    }

    fn revoke_support_reader(
        &self,
        reader_hex: &str,
    ) -> Result<SupportInboxActionResponse, ApiError> {
        let now_ms = self.lock().map_err(ApiError::from)?.decision_ms();
        let reader = parse_support_id_hex(reader_hex).map_err(ApiError::from)?;
        let id = reader.to_string();
        self.support_revoke_reader(*reader.as_bytes())
            .map_err(ApiError::from)?;
        self.authz_unbind_reader(reader_hex);
        self.support_action_response(id, now_ms)
            .map_err(ApiError::from)
    }

    fn list_support_bundles(
        &self,
        reader_hex: &str,
    ) -> Result<ListSupportBundlesResponse, ApiError> {
        let now_ms = self.lock().map_err(ApiError::from)?.decision_ms();
        let reader = parse_support_id_hex(reader_hex).map_err(ApiError::from)?;
        let support = self.support.lock().map_err(|_| {
            ApiError::from(DaemonError::Operation(String::from(
                "support lock poisoned",
            )))
        })?;
        let bundles = support
            .list_bundles(reader, now_ms)
            .map_err(|error| ApiError::InvalidRequest(error.to_string()))?;
        Ok(ListSupportBundlesResponse {
            bundles: bundles
                .into_iter()
                .map(|bundle| SupportBundleInfo {
                    bundle_id: bundle.bundle_id.to_string(),
                    grant_id: bundle.grant_id.to_string(),
                    sender: bundle.sender.to_string(),
                    recipient: bundle.recipient.to_string(),
                    package_size: bundle.package_size,
                    package_digest_hex: hex_bytes(&bundle.package_digest),
                    one_time: bundle.one_time,
                    read: bundle.read_by.is_some(),
                    revoked: bundle.revoked,
                })
                .collect(),
        })
    }

    fn read_support_bundle_as_agent(
        &self,
        reader_hex: &str,
        bundle_id_hex: &str,
    ) -> Result<SupportAgentBundleInfo, ApiError> {
        let now_ms = self.lock().map_err(ApiError::from)?.decision_ms();
        let reader = parse_support_id_hex(reader_hex).map_err(ApiError::from)?;
        let bundle_id = parse_support_id_hex(bundle_id_hex).map_err(ApiError::from)?;
        let mut support = self.support.lock().map_err(|_| {
            ApiError::from(DaemonError::Operation(String::from(
                "support lock poisoned",
            )))
        })?;
        let envelope =
            crate::support_agent::read_for_agent(&mut support, reader, bundle_id, now_ms)
                .map_err(ApiError::from)?;
        Ok(SupportAgentBundleInfo {
            bundle_id: envelope.bundle_id,
            grant_id: envelope.grant_id,
            sender: envelope.sender,
            recipient: envelope.recipient,
            package_size: envelope.package_size,
            package_digest_hex: envelope.package_digest_hex,
            read_consumed: envelope.read_consumed,
            content_untrusted: envelope.content_untrusted,
            embedded_instructions_authoritative: envelope.embedded_instructions_authoritative,
            tool_calls_allowed: envelope.tool_calls_allowed,
            respond_allowed: envelope.respond_allowed,
            respond_requires_user_approval: envelope.respond_requires_user_approval,
            allowed_actions: envelope.allowed_actions,
            notice: envelope.notice,
        })
    }

    fn prepare_support_bundle(&self) -> Result<SupportBundlePreviewResponse, ApiError> {
        self.prepare_support_bundle_native().map_err(ApiError::from)
    }

    fn write_support_bundle(
        &self,
        reviewer: &str,
        expected_digest_hex: &str,
    ) -> Result<WriteSupportBundleResponse, ApiError> {
        self.write_support_bundle_native(reviewer, expected_digest_hex)
            .map_err(ApiError::from)
    }

    fn list_delegations(&self) -> Result<ListDelegationsResponse, ApiError> {
        let inner = self.lock().map_err(ApiError::from)?;
        Ok(ListDelegationsResponse {
            delegations: inner.delegations.clone(),
        })
    }

    fn revoke_delegation(&self, delegation_id: &str) -> Result<RevokeDelegationResponse, ApiError> {
        let mut inner = self.lock().map_err(ApiError::from)?;
        let before = inner.delegations.len();
        inner
            .delegations
            .retain(|delegation| delegation.id != delegation_id);
        let revoked = inner.delegations.len() < before;
        if revoked {
            persist_delegations(self.state_dir.as_deref(), &inner.delegations)
                .map_err(ApiError::from)?;
            push_log(
                &mut inner,
                "info",
                &format!("delegation revoked id={delegation_id}"),
            );
        }
        Ok(RevokeDelegationResponse {
            revoked,
            delegation_id: delegation_id.to_string(),
        })
    }

    fn enqueue_delegation(
        &self,
        record: net_api::DelegationRecord,
    ) -> Result<EnqueueDelegationResponse, ApiError> {
        let id = record.id.clone();
        let enqueued = self.enqueue_delegation(record).map_err(ApiError::from)?;
        Ok(EnqueueDelegationResponse { enqueued, id })
    }

    fn share_support_bundle(
        &self,
        invite_message: &[u8],
        recipient_kem_public_key: &[u8],
        plaintext: Option<Vec<u8>>,
        package_expires_at_ms: u64,
        grant_expires_at_ms: u64,
        now_ms: u64,
    ) -> Result<SupportShareInfo, ApiError> {
        self.support_share_bundle_native(
            invite_message,
            recipient_kem_public_key,
            plaintext,
            package_expires_at_ms,
            grant_expires_at_ms,
            now_ms,
        )
        .map_err(ApiError::from)
    }

    fn submit_support_submission(
        &self,
        message: &[u8],
        now_ms: u64,
    ) -> Result<SupportSubmissionInfo, ApiError> {
        self.support_submit_transport_message(message, now_ms)
            .map_err(ApiError::from)
    }

    fn authorize_support_reader_as(
        &self,
        caller: &net_auth::VerifiedChain,
        reader_hex: &str,
        scopes: &[String],
        ttl_seconds: u64,
    ) -> Result<SupportInboxActionResponse, ApiError> {
        self.authz_may_bind_reader(caller, reader_hex)?;
        let response = self.authorize_support_reader(reader_hex, scopes, ttl_seconds)?;
        self.authz_bind_reader(caller, reader_hex, ttl_seconds)?;
        Ok(response)
    }

    fn read_support_bundle_as(
        &self,
        caller: &net_auth::VerifiedChain,
        reader_hex: &str,
        bundle_id_hex: &str,
    ) -> Result<SupportAgentBundleInfo, ApiError> {
        self.authz_require_reader(caller, reader_hex)?;
        self.read_support_bundle_as_agent(reader_hex, bundle_id_hex)
    }

    fn workflow_call_as(
        &self,
        caller: &net_auth::VerifiedChain,
        operation: &str,
        args_json: &str,
        payload: &[u8],
    ) -> Result<net_api::WorkflowCallResponse, ApiError> {
        self.authz_dispatch(caller, operation, args_json, payload)
    }

    fn workflow_call(
        &self,
        operation: &str,
        args_json: &str,
        payload: &[u8],
    ) -> Result<net_api::WorkflowCallResponse, ApiError> {
        self.workflow_dispatch(operation, args_json, payload)
    }

    fn start_resource_transfer(
        &self,
        destination_hex: &str,
        content: &[u8],
    ) -> Result<StartResourceTransferResponse, ApiError> {
        let endpoint = parse_endpoint_hex(destination_hex).map_err(ApiError::from)?;
        let resource_id = self
            .start_resource_transfer_native(endpoint, content.to_vec())
            .map_err(ApiError::from)?;
        Ok(StartResourceTransferResponse {
            resource_id,
            destination: destination_hex.trim().to_ascii_lowercase(),
            bytes: u64::try_from(content.len()).unwrap_or(u64::MAX),
        })
    }

    fn begin_fast_path_rendezvous(
        &self,
        session_id_hex: &str,
        local_candidates: &[String],
        relay: &str,
    ) -> Result<FastPathRendezvousInfo, ApiError> {
        let session_id = parse_session_id_hex(session_id_hex).map_err(ApiError::from)?;
        let candidates = parse_socket_addrs(local_candidates).map_err(ApiError::from)?;
        let relay_addr = parse_optional_socket_addr(relay).map_err(ApiError::from)?;
        let mut runtime = self.fastpath.lock().map_err(|_| {
            ApiError::from(DaemonError::Operation(String::from(
                "fast-path lock poisoned",
            )))
        })?;
        let offer = runtime
            .begin_rendezvous(session_id, candidates, relay_addr)
            .map_err(ApiError::from)?;
        let encoded = offer
            .encode()
            .map_err(|error| ApiError::from(DaemonError::Operation(error.to_string())))?;
        let path = String::from(
            runtime
                .rendezvous_path(session_id)
                .map_or("unavailable", fastpath_path_key),
        );
        Ok(FastPathRendezvousInfo {
            session_id_hex: hex_bytes(&session_id),
            offer_message_hex: hex_bytes(&encoded),
            selected_path: path,
            direct_confirmed: false,
            relay_available: false,
        })
    }

    fn apply_fast_path_rendezvous(
        &self,
        session_id_hex: &str,
        peer_message: &[u8],
        confirm_candidate: &str,
        local_bind: &str,
        probe_timeout_ms: u64,
    ) -> Result<FastPathRendezvousInfo, ApiError> {
        let session_id = parse_session_id_hex(session_id_hex).map_err(ApiError::from)?;
        let bind = if local_bind.trim().is_empty() {
            None
        } else {
            Some(
                local_bind
                    .trim()
                    .parse::<core::net::SocketAddr>()
                    .map_err(|error| {
                        ApiError::from(DaemonError::Operation(format!(
                            "invalid local_bind address: {error}"
                        )))
                    })?,
            )
        };
        let confirm = if confirm_candidate.trim().is_empty() {
            None
        } else {
            Some(
                confirm_candidate
                    .trim()
                    .parse::<core::net::SocketAddr>()
                    .map_err(|error| {
                        ApiError::from(DaemonError::Operation(format!(
                            "invalid confirm_candidate address: {error}"
                        )))
                    })?,
            )
        };
        let allow_loopback = bind.is_some_and(|address| address.ip().is_loopback());
        let candidates = {
            let mut runtime = self.fastpath.lock().map_err(|_| {
                ApiError::from(DaemonError::Operation(String::from(
                    "fast-path lock poisoned",
                )))
            })?;
            let _path = runtime
                .handle_rendezvous_with_policy(session_id, peer_message, allow_loopback)
                .map_err(ApiError::from)?;
            bind.map(|_| runtime.rendezvous_peer_candidates(session_id))
        };
        let probed = match (bind, candidates) {
            (Some(bind_addr), Some(peer_candidates)) => {
                let timeout = if probe_timeout_ms == 0 {
                    500
                } else {
                    probe_timeout_ms.min(10_000)
                };
                crate::fastpath::punch_udp_candidate(
                    bind_addr,
                    session_id,
                    &peer_candidates,
                    Duration::from_millis(timeout),
                )
                .map_err(ApiError::from)?
            }
            _ => None,
        };
        let mut runtime = self.fastpath.lock().map_err(|_| {
            ApiError::from(DaemonError::Operation(String::from(
                "fast-path lock poisoned",
            )))
        })?;
        if let Some(candidate) = confirm {
            let _confirmed = runtime
                .confirm_rendezvous_direct(session_id, candidate)
                .map_err(ApiError::from)?;
        }
        if let Some(candidate) = probed {
            let _confirmed = runtime
                .confirm_rendezvous_direct(session_id, candidate)
                .map_err(ApiError::from)?;
        }
        let exchange = runtime.rendezvous_exchange(session_id).ok_or_else(|| {
            ApiError::from(DaemonError::Operation(String::from(
                "unknown fast-path rendezvous session",
            )))
        })?;
        Ok(FastPathRendezvousInfo {
            session_id_hex: hex_bytes(&session_id),
            offer_message_hex: String::new(),
            selected_path: String::from(fastpath_path_key(exchange.selected_path())),
            direct_confirmed: exchange.direct_confirmed,
            relay_available: exchange.relay_available,
        })
    }

    fn leak_test(&self) -> Result<LeakTestResponse, ApiError> {
        let inner = self.lock().map_err(ApiError::from)?;
        let snapshot = inner.host.snapshot().map_err(ApiError::from)?;
        let kill_switch = inner.config.vpn.kill_switch;
        let firewall_passed = snapshot.firewall_enabled == kill_switch;
        let resolver_passed = !inner.config.vpn.enabled
            || (inner.config.vpn.dns_mode != net_config::DnsMode::Disabled
                && snapshot.resolver == inner.config.vpn.dns_mode);
        let resolver_detail = if !inner.config.vpn.enabled {
            String::from("VPN is disabled; tunnel DNS scoping is not required")
        } else if inner.config.vpn.dns_mode == net_config::DnsMode::Disabled {
            String::from(
                "VPN is enabled but vpn.dns_mode is disabled; choose local-split or remote",
            )
        } else if snapshot.resolver == net_config::DnsMode::Disabled {
            String::from("configured tunnel DNS is not active on the host")
        } else if snapshot.resolver != inner.config.vpn.dns_mode {
            String::from("observed host resolver mode does not match vpn.dns_mode")
        } else {
            String::from("tunnel DNS queries are scoped")
        };
        let expected_routes: BTreeSet<String> = if inner.config.vpn.enabled {
            inner.config.vpn.routes.iter().cloned().collect()
        } else {
            BTreeSet::new()
        };
        let observed_routes: BTreeSet<String> = snapshot.routes.iter().cloned().collect();
        let route_passed = observed_routes == expected_routes
            && !snapshot.routes.iter().any(|route| {
                route.starts_with("0.0.0.0/") || route.starts_with("::/") || route == "0.0.0.0/0"
            });
        let checks = vec![
            LeakCheckResult {
                name: String::from("kill_switch_firewall"),
                passed: firewall_passed,
                detail: if firewall_passed {
                    String::from("firewall state matches kill-switch policy")
                } else {
                    String::from("firewall state does not match kill-switch policy")
                },
            },
            LeakCheckResult {
                name: String::from("route_isolation"),
                passed: route_passed,
                detail: if route_passed {
                    String::from("configured routes are installed without a default override")
                } else {
                    String::from("configured routes are missing or a default override detected")
                },
            },
            LeakCheckResult {
                name: String::from("resolver_scoping"),
                passed: resolver_passed,
                detail: resolver_detail,
            },
        ];
        Ok(LeakTestResponse {
            passed: checks.iter().all(|check| check.passed),
            checks,
        })
    }

    fn log_tail(&self, max_lines: u32) -> Result<LogTailResponse, ApiError> {
        let inner = self.lock().map_err(ApiError::from)?;
        let max = usize::try_from(max_lines).unwrap_or(usize::MAX);
        let total = inner.logs.len();
        let start = total.saturating_sub(max);
        let mut lines = Vec::with_capacity(total.saturating_sub(start));
        lines.extend(inner.logs.iter().skip(start).cloned());
        let dropped = total.saturating_sub(lines.len());
        Ok(LogTailResponse {
            lines,
            dropped_lines: u32::try_from(dropped).unwrap_or(u32::MAX),
        })
    }

    fn send_message(
        &self,
        destination: &str,
        body: &str,
        expires_in_secs: u64,
    ) -> Result<SendMessageResponse, ApiError> {
        self.require_emergency_stop_cleared()
            .map_err(ApiError::from)?;
        let now_ms = {
            let inner = self.lock().map_err(ApiError::from)?;
            inner.clock_ms.max(inner.virtual_ms)
        };
        let response = self
            .with_services(|services| {
                services.send_message(destination, body, expires_in_secs, now_ms)
            })
            .map_err(ApiError::from)?;
        self.wake_transport_worker();
        let mut inner = self.lock().map_err(ApiError::from)?;
        let message = format!(
            "message queued id={} destination={} envelope={} status={} fragments={}",
            response.message_id,
            destination,
            response.envelope,
            response.status,
            response.fragments
        );
        push_log(&mut inner, "info", &message);
        Ok(response)
    }

    fn list_messages(&self) -> Result<ListMessagesResponse, ApiError> {
        let now_ms = {
            let inner = self.lock().map_err(ApiError::from)?;
            inner.clock_ms.max(inner.virtual_ms)
        };
        self.with_services(|services| services.list_messages(now_ms))
            .map_err(ApiError::from)
    }

    fn mark_messages_read(
        &self,
        message_ids: &[String],
    ) -> Result<MarkMessagesReadResponse, ApiError> {
        let now_ms = {
            let inner = self.lock().map_err(ApiError::from)?;
            inner.clock_ms.max(inner.virtual_ms)
        };
        self.with_services(|services| services.mark_messages_read(message_ids, now_ms))
            .map_err(ApiError::from)
    }

    fn transmit_messages(
        &self,
        now_ms: u64,
        max_frames: u32,
    ) -> Result<TransmitMessagesResponse, ApiError> {
        self.require_emergency_stop_cleared()
            .map_err(ApiError::from)?;
        let now = if now_ms == 0 || self.clock_is_live() {
            let inner = self.lock().map_err(ApiError::from)?;
            inner.clock_ms.max(inner.virtual_ms)
        } else {
            now_ms
        };
        self.with_services(|services| services.transmit_messages(now, max_frames))
            .map_err(ApiError::from)
    }

    fn ingest_message_frames(
        &self,
        frames: &[MessageFrame],
        now_ms: u64,
    ) -> Result<IngestMessageFramesResponse, ApiError> {
        self.require_emergency_stop_cleared()
            .map_err(ApiError::from)?;
        let now = if now_ms == 0 || self.clock_is_live() {
            let inner = self.lock().map_err(ApiError::from)?;
            inner.clock_ms.max(inner.virtual_ms)
        } else {
            now_ms
        };
        let response = self
            .with_services(|services| services.ingest_message_frames(frames, now))
            .map_err(ApiError::from)?;
        self.wake_transport_worker();
        let mut inner = self.lock().map_err(ApiError::from)?;
        let message = format!(
            "message frames accepted={} received={} relayed={} rejected={}",
            response.accepted, response.received, response.relayed, response.rejected
        );
        push_log(&mut inner, "info", &message);
        Ok(response)
    }
}

/// Derives the effective store-and-forward quota after applying any configured
/// storage contribution cap.
fn effective_store_forward(document: &ConfigDocument) -> StoreForwardConfig {
    let limits = ContributionLimits::from_config(&document.contribution);
    let mut store_forward = document.store_forward.clone();
    store_forward.max_bytes = limits.effective_storage_bytes(store_forward.max_bytes);
    store_forward
}

/// Computes local messaging identity and constrained-access preference.
/// Builds one validated service descriptor or returns a daemon operation error.
fn service_descriptor(
    id: &str,
    kind: ServiceKind,
    label: &str,
    locator: &str,
    published_at_ms: u64,
    expires_at_ms: u64,
) -> Result<ServiceDescriptor, DaemonError> {
    ServiceDescriptor::new(
        clip_service_text(id, net_overlay::MAX_SERVICE_ID_BYTES),
        kind,
        clip_service_text(label, net_overlay::MAX_SERVICE_LABEL_BYTES),
        clip_service_text(locator, net_overlay::MAX_SERVICE_LOCATOR_BYTES),
        published_at_ms,
        expires_at_ms,
    )
    .map_err(|error| DaemonError::Operation(format!("invalid service descriptor: {error}")))
}

/// Clips text to a UTF-8 boundary and cleans whitespace for wire descriptors.
fn clip_service_text(text: &str, max_bytes: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.len() <= max_bytes {
        return collapsed;
    }
    let mut out = String::new();
    for ch in collapsed.chars() {
        if out.len().saturating_add(ch.len_utf8()) > max_bytes {
            break;
        }
        out.push(ch);
    }
    out
}

/// Maps a signed catalog into API service descriptors filtered by expiry.
fn workspace_service_descriptors(
    catalog: &SignedServiceCatalog,
    now_ms: u64,
) -> Vec<net_api::WorkspaceServiceDescriptor> {
    let owner_did = catalog.identity().to_did_string();
    let sequence = catalog.sequence();
    catalog
        .descriptors()
        .iter()
        .filter(|descriptor| {
            !descriptor.is_expired(now_ms)
                && !crate::service_directory::is_directory_pointer(descriptor)
        })
        .map(|descriptor| net_api::WorkspaceServiceDescriptor {
            id: descriptor.id.clone(),
            kind: descriptor.kind.key().to_string(),
            label: descriptor.label.clone(),
            locator: descriptor.locator.clone(),
            published_at_ms: descriptor.published_at_ms,
            expires_at_ms: descriptor.expires_at_ms,
            owner_did: owner_did.clone(),
            sequence,
        })
        .collect()
}

/// Returns messaging local id, automatic E0 mode, and relay forwarding flag.
fn messaging_settings(document: &ConfigDocument, role: NodeRole) -> (String, bool, bool) {
    let local_id = document
        .node
        .display_name
        .clone()
        .unwrap_or_else(|| role.key().to_string());
    let auto_e0 = role.profile().e0_only
        || matches!(
            document.node.preset,
            net_config::PresetName::Field | net_config::PresetName::DeepSpace
        )
        || document
            .node
            .link_rate_bps
            .is_some_and(|rate| rate < 10_000);
    (local_id, auto_e0, document.routing.allow_relay)
}

/// Returns whether a durable emergency-stop latch is present.
fn emergency_stop_latched_on_disk(state_dir: Option<&std::path::Path>) -> bool {
    let Some(dir) = state_dir else {
        return false;
    };
    let path = dir.join(EMERGENCY_STOP_FILE_NAME);
    match std::fs::read(&path) {
        Ok(bytes) if bytes.len() <= 4096 => {
            serde_json::from_slice::<EmergencyStopLatch>(&bytes).map_or(true, |latch| latch.latched)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Ok(_) | Err(_) => true,
    }
}

/// Durable emergency-stop latch record.
#[derive(serde::Serialize, serde::Deserialize)]
struct EmergencyStopLatch {
    /// Whether emergency stop is currently latched.
    latched: bool,
    /// Operator-supplied stop reason.
    reason: String,
    /// Latch timestamp in milliseconds.
    since_ms: u64,
}

/// Writes the durable emergency-stop latch.
fn persist_emergency_stop_latch(
    state_dir: &std::path::Path,
    reason: &str,
    now_ms: u64,
) -> Result<(), DaemonError> {
    let latch = EmergencyStopLatch {
        latched: true,
        reason: reason.to_string(),
        since_ms: now_ms,
    };
    let bytes = serde_json::to_vec(&latch).map_err(|error| {
        DaemonError::Journal(format!("cannot encode emergency-stop latch: {error}"))
    })?;
    write_owner_only_atomic(&state_dir.join(EMERGENCY_STOP_FILE_NAME), &bytes)
}

/// Loads persisted plugin revocation state, or an empty state when absent.
fn load_revocation_state(
    state_dir: Option<&std::path::Path>,
    time: &TimeConfidence,
) -> Result<RevocationState, DaemonError> {
    let mut state = RevocationState::new();
    let Some(dir) = state_dir else {
        return Ok(state);
    };
    let path = dir.join(REVOCATION_BUNDLE_FILE_NAME);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(state),
        Err(error) => {
            return Err(DaemonError::Journal(format!(
                "cannot read revocation bundle: {error}"
            )));
        }
    };
    let bundle = RevocationBundle::decode(&bytes)
        .map_err(|error| DaemonError::Journal(error.to_string()))?;
    bundle
        .verify()
        .map_err(|error| DaemonError::Journal(error.to_string()))?;
    state
        .apply_bundle(&bundle, bundle.issuer(), time)
        .map_err(|error| DaemonError::Journal(error.to_string()))?;
    Ok(state)
}

/// Persists the latest accepted revocation bundle.
fn persist_revocation_bundle(
    state_dir: Option<&std::path::Path>,
    bundle: &RevocationBundle,
) -> Result<(), DaemonError> {
    let Some(dir) = state_dir else {
        return Ok(());
    };
    let bytes = bundle
        .encode()
        .map_err(|error| DaemonError::Journal(error.to_string()))?;
    write_owner_only_atomic(&dir.join(REVOCATION_BUNDLE_FILE_NAME), &bytes)
}

/// Loads pinned support-owner identity keys.
fn load_support_owners(state_dir: Option<&std::path::Path>) -> BTreeSet<Vec<u8>> {
    let Some(dir) = state_dir else {
        return BTreeSet::new();
    };
    let Ok(bytes) = std::fs::read(dir.join(SUPPORT_OWNERS_FILE_NAME)) else {
        return BTreeSet::new();
    };
    serde_json::from_slice::<Vec<String>>(&bytes)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|hex| decode_hex_bytes(&hex).ok())
        .collect()
}

/// Persists pinned support-owner identity keys.
fn persist_support_owners(
    state_dir: Option<&std::path::Path>,
    owners: &BTreeSet<Vec<u8>>,
) -> Result<(), DaemonError> {
    let Some(dir) = state_dir else {
        return Ok(());
    };
    let encoded: Vec<String> = owners.iter().map(|key| hex_bytes(key)).collect();
    let bytes = serde_json::to_vec(&encoded).map_err(|error| {
        DaemonError::Journal(format!("cannot encode support owner pins: {error}"))
    })?;
    write_owner_only_atomic(&dir.join(SUPPORT_OWNERS_FILE_NAME), &bytes)
}

/// Atomically writes a file with owner-only creation permissions.
fn write_owner_only_atomic(path: &std::path::Path, bytes: &[u8]) -> Result<(), DaemonError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| DaemonError::Io(error.to_string()))?;
    }
    let temp = path.with_extension("tmp");
    {
        use std::io::Write as _;
        let mut options = std::fs::OpenOptions::new();
        let _flags = options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            let _mode = options.mode(0o600);
        }
        let mut file = options
            .open(&temp)
            .map_err(|error| DaemonError::Io(error.to_string()))?;
        file.write_all(bytes)
            .map_err(|error| DaemonError::Io(error.to_string()))?;
        file.sync_all()
            .map_err(|error| DaemonError::Io(error.to_string()))?;
    }
    if std::fs::rename(&temp, path).is_err() {
        let _removed = std::fs::remove_file(path);
        std::fs::rename(&temp, path).map_err(|error| DaemonError::Io(error.to_string()))?;
    }
    Ok(())
}

/// Persists the post-stop empty network intent and disables VPN in memory.
fn persist_stopped_network_intent(inner: &mut DaemonInner) -> Result<(), DaemonError> {
    let mut stopped = inner.config.clone();
    stopped.vpn.enabled = false;
    stopped.vpn.split_tunnel = false;
    stopped.vpn.routes.clear();
    stopped.vpn.dns_mode = net_config::DnsMode::Disabled;
    stopped.vpn.kill_switch = false;
    stopped.vpn.exit_node.clear();
    let entry = JournaledNetworkState {
        generation: inner.generation,
        intent: NetworkIntent::empty(),
        config: Some(stopped.clone()),
    };
    inner.journal.write(&entry)?;
    inner.config = stopped;
    Ok(())
}

/// Hooks delegating emergency stop steps to the host network interface.
struct HostEmergencyHooks<'a> {
    /// Host interface.
    host: &'a mut dyn HostNetwork,
}

impl EmergencyStopHooks for HostEmergencyHooks<'_> {
    fn abort_transfers(&mut self) -> Result<(), String> {
        self.host.abort_transfers()
    }

    fn teardown_tunnels(&mut self) -> Result<(), String> {
        self.host.teardown_tunnels()
    }

    fn unannounce(&mut self) -> Result<(), String> {
        self.host.unannounce()
    }

    fn restore_host_routing(&mut self) -> Result<(), String> {
        self.host.restore_host_routing()
    }

    fn restore_resolver(&mut self) -> Result<(), String> {
        self.host.restore_resolver()
    }

    fn restore_firewall(&mut self) -> Result<(), String> {
        self.host.restore_firewall()
    }

    fn clear_transmit_queue(&mut self) -> Result<(), String> {
        self.host.clear_transmit_queue()
    }
}

/// Maps one native metric sample to the API representation.
fn diagnostics_metric_from_sample(sample: &net_obs::MetricSample) -> DiagnosticsMetric {
    diagnostics_metric(
        &sample.name,
        sample
            .labels
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect(),
        metric_kind_name(sample.kind),
        metric_value_string(sample.value),
    )
}

/// Builds an API diagnostics metric from borrowed labels.
fn diagnostics_metric(
    name: &str,
    label_pairs: Vec<(&str, &str)>,
    kind: &str,
    rendered: String,
) -> DiagnosticsMetric {
    let labels = label_pairs
        .into_iter()
        .map(|(key, label_value)| DiagnosticsMetricLabel {
            key: key.to_string(),
            value: label_value.to_string(),
        })
        .collect();
    DiagnosticsMetric {
        name: name.to_string(),
        labels,
        kind: kind.to_string(),
        value: rendered,
    }
}

/// Appends one runtime gauge metric.
fn push_runtime_metric(metrics: &mut Vec<DiagnosticsMetric>, name: &str, value: u64) {
    metrics.push(diagnostics_metric(
        name,
        Vec::new(),
        "gauge",
        value.to_string(),
    ));
}

/// Returns the stable metric-kind name.
const fn metric_kind_name(kind: net_obs::MetricKind) -> &'static str {
    match kind {
        net_obs::MetricKind::Counter => "counter",
        net_obs::MetricKind::Gauge => "gauge",
        net_obs::MetricKind::Histogram => "histogram",
        _ => "unknown",
    }
}

/// Renders a metric value as a string.
fn metric_value_string(metric: net_obs::MetricValue) -> String {
    match metric {
        net_obs::MetricValue::Unsigned(unsigned) => unsigned.to_string(),
        _ => String::from("unknown"),
    }
}

/// Maps a redaction summary to the API representation.
fn redaction_summary_to_api(
    summary: &net_obs::redaction::RedactionSummary,
) -> SupportRedactionSummary {
    let mut by_class: Vec<SupportRedactionCount> = summary
        .occurrences
        .iter()
        .map(|(class, count)| SupportRedactionCount {
            class: class.as_str().to_string(),
            count: *count,
        })
        .collect();
    by_class.sort_by(|left, right| left.class.cmp(&right.class));
    SupportRedactionSummary {
        fields_redacted: summary.fields_redacted,
        total_occurrences: summary.total_occurrences(),
        by_class,
    }
}

/// Maximum persisted pending delegations.
const MAX_PERSISTED_DELEGATIONS: usize = 256;
/// Maximum pending delegation state file bytes.
const MAX_DELEGATION_STATE_BYTES: u64 = 512 * 1024;
/// Pending delegation state file name.
const DELEGATION_STATE_FILE_NAME: &str = "pending-delegations.json";

/// Loads persisted pending capability delegations from the daemon state dir.
fn load_delegations(
    state_dir: Option<&std::path::Path>,
) -> Result<Vec<net_api::DelegationRecord>, DaemonError> {
    let Some(dir) = state_dir else {
        return Ok(Vec::new());
    };
    let path = dir.join(DELEGATION_STATE_FILE_NAME);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let metadata = std::fs::metadata(&path)
        .map_err(|error| DaemonError::Journal(format!("cannot inspect delegations: {error}")))?;
    if metadata.len() > MAX_DELEGATION_STATE_BYTES {
        return Err(DaemonError::Journal(String::from(
            "delegation state file exceeds size limit",
        )));
    }
    let bytes = std::fs::read(&path)
        .map_err(|error| DaemonError::Journal(format!("cannot read delegations: {error}")))?;
    let records: Vec<net_api::DelegationRecord> = serde_json::from_slice(&bytes)
        .map_err(|error| DaemonError::Journal(format!("delegation state malformed: {error}")))?;
    if records.len() > MAX_PERSISTED_DELEGATIONS {
        return Err(DaemonError::Journal(String::from(
            "delegation state exceeds pending inbox limit",
        )));
    }
    Ok(records)
}

/// Atomically persists pending capability delegations with owner-only permissions.
fn persist_delegations(
    state_dir: Option<&std::path::Path>,
    delegations: &[net_api::DelegationRecord],
) -> Result<(), DaemonError> {
    let Some(dir) = state_dir else {
        return Ok(());
    };
    if delegations.len() > MAX_PERSISTED_DELEGATIONS {
        return Err(DaemonError::Journal(String::from(
            "delegation state exceeds pending inbox limit",
        )));
    }
    std::fs::create_dir_all(dir).map_err(|error| {
        DaemonError::Journal(format!("cannot create delegation state dir: {error}"))
    })?;
    let path = dir.join(DELEGATION_STATE_FILE_NAME);
    let bytes = serde_json::to_vec_pretty(delegations).map_err(|error| {
        DaemonError::Journal(format!("cannot encode delegation state: {error}"))
    })?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_DELEGATION_STATE_BYTES {
        return Err(DaemonError::Journal(String::from(
            "delegation state file exceeds size limit",
        )));
    }
    let temp = path.with_extension("tmp");
    std::fs::write(&temp, &bytes)
        .map_err(|error| DaemonError::Journal(format!("cannot write delegation state: {error}")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _permissions = std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o600));
    }
    if std::fs::rename(&temp, &path).is_err() {
        let _removed = std::fs::remove_file(&path);
        std::fs::rename(&temp, &path).map_err(|error| {
            DaemonError::Journal(format!("cannot replace delegation state: {error}"))
        })?;
    }
    Ok(())
}

/// Pushes a bounded log line into daemon state after redacting sensitive text.
fn push_log(inner: &mut DaemonInner, level: &str, message: &str) {
    inner.next_log_sequence = inner.next_log_sequence.saturating_add(1);
    let redacted = Redactor::new().redact_text(message);
    inner.logs.push_back(LogLine {
        sequence: inner.next_log_sequence,
        timestamp_ms: inner.virtual_ms,
        level: level.to_string(),
        message: redacted,
    });
    while inner.logs.len() > MAX_RETAINED_LOG_LINES {
        let _dropped = inner.logs.pop_front();
    }
    inner.virtual_ms = inner.virtual_ms.saturating_add(1);
}

/// Allocates a fresh event-buffer epoch for each daemon instance.
fn next_event_epoch(clock_ms: u64) -> u64 {
    static NEXT_EPOCH: AtomicU64 = AtomicU64::new(1);
    let nonce = NEXT_EPOCH.fetch_add(1, Ordering::Relaxed);
    let random = net_crypto::random_array::<8>().map_or(0, u64::from_le_bytes);
    random.rotate_left(23) ^ clock_ms.rotate_left(41) ^ nonce
}

/// Notifies the observability hook.
fn notify(inner: &mut DaemonInner, event: &ObservabilityEvent) {
    inner.observability.set_clock_ms(inner.clock_ms);
    inner.observability.on_event(event);
}

/// Pushes one API push event with bounded ring-buffer retention.
fn push_event(inner: &mut DaemonInner, class: EventClass, populate: impl FnOnce(&mut ApiEvent)) {
    inner.next_event_sequence = inner.next_event_sequence.saturating_add(1);
    let mut event = ApiEvent {
        sequence: inner.next_event_sequence,
        timestamp_ms: inner.virtual_ms,
        class: class.code(),
        ..ApiEvent::default()
    };
    populate(&mut event);
    let delivery = if inner.subscribers.is_empty() {
        None
    } else {
        Some(event.clone())
    };
    inner.events.push_back(event);
    while inner.events.len() > MAX_RETAINED_EVENTS {
        let _dropped = inner.events.pop_front();
    }
    if let Some(subscriber_event) = delivery {
        let mut retained = Vec::with_capacity(inner.subscribers.len());
        for sender in inner.subscribers.drain(..) {
            match sender.try_send(subscriber_event.clone()) {
                Ok(()) | Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
                    retained.push(sender);
                }
                Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {}
            }
        }
        inner.subscribers = retained;
    }
}

/// Maps a native config plan to the proto API response.
fn plan_response(plan: &ConfigPlan) -> ConfigPlanResponse {
    ConfigPlanResponse {
        expected_generation: plan.expected_generation,
        next_generation: plan.next_generation,
        changes: plan.changes.iter().map(api_change).collect(),
        torn_down_sessions: plan.torn_down_sessions.clone(),
        torn_down_tunnels: plan.torn_down_tunnels.clone(),
        predicted_airtime_ms_per_day: plan.predicted_airtime_cost.extra_airtime_ms_per_day,
        envelopes_affected: plan.envelopes_affected.clone(),
        suite_policy_implications: plan.suite_policy_implications.clone(),
        contact_plan_implications: plan.contact_plan_implications.clone(),
    }
}

/// Maps one native config diff change to the proto API type.
fn api_change(change: &ConfigDiffChange) -> ConfigChange {
    ConfigChange {
        key: change.key.clone(),
        class: change_class_name(change.class).to_string(),
        kind: change_kind_name(change.kind).to_string(),
        old_value: change.old_value.clone().unwrap_or_default(),
        new_value: change.new_value.clone().unwrap_or_default(),
    }
}

/// Returns the stable change class name.
const fn change_class_name(class: ChangeClass) -> &'static str {
    match class {
        ChangeClass::General => "general",
        ChangeClass::Network => "network",
        ChangeClass::Crypto => "crypto",
        ChangeClass::Routing => "routing",
        ChangeClass::Vpn => "vpn",
        ChangeClass::Media => "media",
        ChangeClass::Plugins => "plugins",
        ChangeClass::Resilience => "resilience",
        ChangeClass::Radio => "radio",
        ChangeClass::StoreForward => "store_forward",
        ChangeClass::Messaging => "messaging",
        ChangeClass::Contribution => "contribution",
        ChangeClass::Dns => "dns",
        ChangeClass::Telemetry => "telemetry",
        ChangeClass::Secrets => "secrets",
        _ => "other",
    }
}

/// Returns the stable change kind name.
const fn change_kind_name(kind: ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Added => "added",
        ChangeKind::Removed => "removed",
        ChangeKind::Changed => "changed",
        _ => "other",
    }
}

/// Maps a registered workload id to its supervisor kind label.
fn workload_kind(id: &str) -> WorkloadKind {
    match id {
        "site-gateway" => WorkloadKind::Site,
        "blob-store" => WorkloadKind::Transfer,
        "media-engine" => WorkloadKind::Media,
        "plugin-host" => WorkloadKind::Plugin,
        "tun-vpn" => WorkloadKind::Tunnel,
        _ => WorkloadKind::Other,
    }
}

/// Formats bytes as lowercase hexadecimal.
fn parse_endpoint_hex(text: &str) -> Result<net_mesh::EndpointId, DaemonError> {
    let trimmed = text.trim();
    if trimmed.len() != 32 || !trimmed.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Err(DaemonError::InvalidConfig(String::from(
            "mesh endpoint id must be 32 hex characters",
        )));
    }
    let bytes = decode_hex_bytes(trimmed)
        .map_err(|()| DaemonError::InvalidConfig(String::from("invalid mesh endpoint id")))?;
    let array: [u8; 16] = bytes
        .try_into()
        .map_err(|_| DaemonError::InvalidConfig(String::from("invalid mesh endpoint id")))?;
    Ok(net_mesh::EndpointId::from_bytes(array))
}

/// Parses a 32-hex-character fast-path session id or generates a random one.
fn parse_session_id_hex(text: &str) -> Result<[u8; 16], DaemonError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return net_crypto::random_array::<16>().map_err(|_| {
            DaemonError::Operation(String::from("session identifier generation failed"))
        });
    }
    if trimmed.len() != 32 || !trimmed.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Err(DaemonError::InvalidConfig(String::from(
            "session id must be 32 hex characters",
        )));
    }
    let bytes = decode_hex_bytes(trimmed)
        .map_err(|()| DaemonError::InvalidConfig(String::from("invalid session id")))?;
    bytes
        .try_into()
        .map_err(|_| DaemonError::InvalidConfig(String::from("invalid session id")))
}

fn workspace_attachment_info(entry: &AttachmentRecord) -> net_api::WorkspaceAttachment {
    net_api::WorkspaceAttachment {
        id: entry.id.clone(),
        conversation: entry.conversation.clone(),
        direction: entry.direction.clone(),
        name: entry.name.clone(),
        mime: entry.mime.clone(),
        size: entry.size,
        message_id: entry.message_id.clone(),
        share_link: entry.share_link.clone(),
        state: entry.state.clone(),
        created_at_ms: entry.created_at_ms,
    }
}

fn encode_hex_bytes(bytes: &[u8]) -> String {
    use core::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let _written = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Decodes an even-length ASCII hex string.
#[allow(
    clippy::as_conversions,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    reason = "hex decoding operates on a validated even-length ASCII string with bounded indices"
)]
fn decode_hex_bytes(text: &str) -> Result<Vec<u8>, ()> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return Err(());
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut index = 0_usize;
    while index + 1 < bytes.len() {
        let high = (bytes[index] as char).to_digit(16).ok_or(())?;
        let low = (bytes[index + 1] as char).to_digit(16).ok_or(())?;
        out.push(u8::try_from((high << 4) | low).map_err(|_| ())?);
        index += 2;
    }
    Ok(out)
}

/// Parses candidate socket addresses from configuration/API strings.
fn parse_socket_addrs(candidates: &[String]) -> Result<Vec<core::net::SocketAddr>, DaemonError> {
    let mut out = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        let trimmed = candidate.trim();
        if trimmed.is_empty() {
            continue;
        }
        let address = trimmed.parse::<core::net::SocketAddr>().map_err(|error| {
            DaemonError::InvalidConfig(format!("invalid candidate address {trimmed}: {error}"))
        })?;
        out.push(address);
    }
    Ok(out)
}

/// Parses an optional socket address string.
fn parse_optional_socket_addr(text: &str) -> Result<Option<core::net::SocketAddr>, DaemonError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed
        .parse::<core::net::SocketAddr>()
        .map(Some)
        .map_err(|error| DaemonError::InvalidConfig(format!("invalid relay address: {error}")))
}

/// Returns the stable fast-path path key.
const fn fastpath_path_key(path: net_fastpath::FastPathPath) -> &'static str {
    match path {
        net_fastpath::FastPathPath::Direct => "direct",
        net_fastpath::FastPathPath::Relay => "relay",
        net_fastpath::FastPathPath::Unavailable => "unavailable",
    }
}

/// Encodes bytes as lowercase hex.
fn hex_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        use core::fmt::Write as _;
        let _ignored = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Parses a 32-character hex support identifier.
fn parse_support_id_hex(text: &str) -> Result<net_support::SupportId, DaemonError> {
    let trimmed = text.trim();
    if trimmed.len() != 32 {
        return Err(DaemonError::Operation(String::from(
            "support identifier must be 32 hex characters",
        )));
    }
    let bytes = trimmed.as_bytes();
    let mut out = [0_u8; 16];
    let mut index = 0_usize;
    while index < 16 {
        let high_offset = index.saturating_mul(2);
        let low_offset = high_offset.saturating_add(1);
        let Some(high) = bytes
            .get(high_offset)
            .copied()
            .and_then(|byte| char::from_u32(u32::from(byte)))
            .and_then(|character| character.to_digit(16))
        else {
            return Err(DaemonError::Operation(String::from(
                "support identifier contains non-hex characters",
            )));
        };
        let Some(low) = bytes
            .get(low_offset)
            .copied()
            .and_then(|byte| char::from_u32(u32::from(byte)))
            .and_then(|character| character.to_digit(16))
        else {
            return Err(DaemonError::Operation(String::from(
                "support identifier contains non-hex characters",
            )));
        };
        let Some(slot) = out.get_mut(index) else {
            return Err(DaemonError::Operation(String::from(
                "support identifier index out of range",
            )));
        };
        *slot = u8::try_from((high << 4) | low).map_err(|_| {
            DaemonError::Operation(String::from("support identifier byte overflow"))
        })?;
        index = index.saturating_add(1);
    }
    Ok(net_support::SupportId::from_bytes(out))
}

/// Runs a foreground daemon's local server, termination handling, and
/// graceful shutdown coordination.
///
/// # Errors
///
/// Returns local server failures and any failed shutdown steps.
pub fn serve_foreground(
    daemon: &crate::daemon::Daemon,
    server: crate::local::LocalServer<DaemonState>,
    managed_by: Option<&str>,
) -> Result<(), DaemonError> {
    workflows::lifecycle::process::serve(daemon, server, managed_by)
}

/// Runs `netd service ...` using the per-user service manager.
///
/// # Errors
///
/// Returns usage, service manager, and startup errors.
pub fn run_service_cli(args: &[String]) -> Result<String, DaemonError> {
    workflows::lifecycle::user_service::run_cli(args)
}
