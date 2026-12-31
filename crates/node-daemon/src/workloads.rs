// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Live Phase 27 workload services: role workload matrix, durable blob/site/
//! sync services, E0 DTN/custody/airtime loop, media codec/capture boundary,
//! and role-gated plugin lifecycle integration.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_errors_doc,
    clippy::too_many_lines,
    reason = "workload service integration coordinates bounded local stores and validates inputs at boundaries"
)]

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use core::net::SocketAddr;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use net_air::{
    AirNodeId, AirtimeLedger, AirtimeModel, EnergyModel, InterfaceId, LedgerConfig,
    LedgerPersistence, LedgerSnapshot, RegulatoryProfile, TransmitRequest,
};
use net_api::{
    IngestMessageFramesResponse, ListMessagesResponse, MarkMessagesReadResponse, MessageFrame,
    SendMessageResponse, TransmitMessagesResponse,
};
use net_auth::{Delegation, RevocationState, TimeConfidence};
use net_blobs::{BlobStore, QuotaConfig, StoredBlob};
use net_config::{RadioConfig, RadioParameters, StoreForwardConfig};
use net_constrained::{
    Handle, MessageId, Parcel, ParcelEnvelope, ParcelPriority, SneakernetBundle,
};
use net_crypto::{SignatureKeyPair, VerifyingKey};
use net_dtn::{
    Bundle, BundleId, BundlePriority, ContactPlan, DtnError, EnvelopeMessage, RouteDecision,
    TaiTime, fragment_message_for_e0, route_earliest,
};
use net_envelope::Envelope;
use net_media::{CodecEngine, PortableCodec, VoiceQualityEstimate, VoiceQualitySample};
use net_parcel::{DurableCustodyStore, ParcelStoreConfig};
use net_plugins::{
    BoundPluginToken, NoopHooks, PluginHealth, PluginSupervisor, PluginWorld, SignedPluginManifest,
};
use net_sync::{
    CompactionResult, DocumentSnapshot, DocumentType, E0LogBatch, PersistentSyncRoom, SignedEvent,
    SyncDocumentOp,
};
use net_web::{
    DiskSiteStore, Gateway, GatewayRequest, GatewayResponse, SignedSiteManifest, SiteId,
    SiteStoreConfig,
};

use crate::error::DaemonError;
use crate::messaging::MessagingRuntime;
use crate::radio::{RadioRuntime, RadioStatus};
use crate::role::{NodeRole, RoleProfile, Surface};

#[path = "workflows/controls/services.rs"]
pub(crate) mod gating;

/// Durable workload identifier for the control plane.
pub const WORKLOAD_CONTROL_PLANE: &str = "control-plane";
/// Durable workload identifier for the local HTTP/3 site gateway.
pub const WORKLOAD_SITE_GATEWAY: &str = "site-gateway";
/// Durable workload identifier for verified blob storage.
pub const WORKLOAD_BLOB_STORE: &str = "blob-store";
/// Durable workload identifier for CRDT sync persistence.
pub const WORKLOAD_SYNC_ROOM: &str = "sync-room";
/// Durable workload identifier for media engine services.
pub const WORKLOAD_MEDIA_ENGINE: &str = "media-engine";
/// Durable workload identifier for plugin lifecycle supervision.
pub const WORKLOAD_PLUGIN_HOST: &str = "plugin-host";
/// Durable workload identifier for E0 parcel/custody/radio loop.
pub const WORKLOAD_DTN_CUSTODY: &str = "dtn-custody";
/// Durable workload identifier for relay/DHT forwarding.
pub const WORKLOAD_RELAY_CORE: &str = "relay-core";
/// Durable workload identifier for TUN/VPN services.
pub const WORKLOAD_TUN_VPN: &str = "tun-vpn";

/// Writes a file atomically with owner-only permissions.
fn write_private_file(path: &Path, bytes: &[u8], mode: u32) -> Result<(), DaemonError> {
    debug_assert!(mode <= 0o777);
    let mut temp_name = path.as_os_str().to_os_string();
    temp_name.push(".tmp");
    let temp = PathBuf::from(temp_name);
    let mut options = fs::OpenOptions::new();
    let _flags = options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let _mode = options.mode(mode);
    }
    let mut file = options
        .open(&temp)
        .map_err(|_| DaemonError::Io(String::from("cannot store gateway state file")))?;
    file.write_all(bytes)
        .map_err(|_| DaemonError::Io(String::from("cannot write gateway state file")))?;
    file.sync_all()
        .map_err(|_| DaemonError::Io(String::from("cannot sync gateway state file")))?;
    drop(file);
    if fs::rename(&temp, path).is_err() {
        let _removed = fs::remove_file(path);
        fs::rename(&temp, path)
            .map_err(|_| DaemonError::Io(String::from("cannot replace gateway state file")))?;
    }
    Ok(())
}

/// Returns the role-gated workload ids in deterministic order.
#[must_use]
pub fn workload_ids_for_role(role: NodeRole) -> Vec<&'static str> {
    let profile = role.profile();
    let candidates: [(&'static str, Surface); 9] = [
        (WORKLOAD_CONTROL_PLANE, Surface::LocalApi),
        (WORKLOAD_SITE_GATEWAY, Surface::SiteBackend),
        (WORKLOAD_BLOB_STORE, Surface::SiteBackend),
        (WORKLOAD_SYNC_ROOM, Surface::SiteBackend),
        (WORKLOAD_MEDIA_ENGINE, Surface::Media),
        (WORKLOAD_PLUGIN_HOST, Surface::Plugins),
        (WORKLOAD_DTN_CUSTODY, Surface::ParcelE0),
        (WORKLOAD_RELAY_CORE, Surface::Relay),
        (WORKLOAD_TUN_VPN, Surface::TunVpn),
    ];
    candidates
        .into_iter()
        .filter(|(_, surface)| profile.supports(*surface))
        .map(|(id, _)| id)
        .collect()
}

/// Returns the surface required by a known workload id, if recognized.
#[must_use]
pub fn workload_surface(workload_id: &str) -> Option<Surface> {
    match workload_id {
        WORKLOAD_CONTROL_PLANE => Some(Surface::LocalApi),
        WORKLOAD_SITE_GATEWAY | WORKLOAD_BLOB_STORE | WORKLOAD_SYNC_ROOM => {
            Some(Surface::SiteBackend)
        }
        WORKLOAD_MEDIA_ENGINE => Some(Surface::Media),
        WORKLOAD_PLUGIN_HOST => Some(Surface::Plugins),
        WORKLOAD_DTN_CUSTODY => Some(Surface::ParcelE0),
        WORKLOAD_RELAY_CORE => Some(Surface::Relay),
        WORKLOAD_TUN_VPN => Some(Surface::TunVpn),
        _ => None,
    }
}

/// Fails closed when a workload is not allowed for the role.
///
/// # Errors
///
/// Returns [`DaemonError::RoleDenied`] or [`DaemonError::Operation`] for unknown ids.
pub fn ensure_workload_allowed(role: NodeRole, workload_id: &str) -> Result<(), DaemonError> {
    let surface = workload_surface(workload_id)
        .ok_or_else(|| DaemonError::Operation(format!("unknown workload {workload_id}")))?;
    role.profile().authorize_surface(surface)
}

/// Converts a daemon role to the plugin host role guard enum.
#[must_use]
pub const fn plugin_role(role: NodeRole) -> net_plugins::NodeRole {
    match role {
        NodeRole::Desktop => net_plugins::NodeRole::Desktop,
        NodeRole::HeadlessRelay => net_plugins::NodeRole::HeadlessRelay,
        NodeRole::FieldRelay => net_plugins::NodeRole::FieldRelay,
        NodeRole::Appliance => net_plugins::NodeRole::Appliance,
        NodeRole::Ci => net_plugins::NodeRole::Ci,
    }
}

/// Read-only snapshot of live workload service state for management surfaces.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorkloadServiceSnapshot {
    /// Durable state root, if configured.
    pub state_dir: Option<PathBuf>,
    /// Number of manifests in the site cache.
    pub site_manifests: usize,
    /// Number of local site aliases.
    pub site_aliases: usize,
    /// Number of stored blobs.
    pub blob_count: usize,
    /// Total blob store bytes.
    pub blob_bytes: u64,
    /// Number of CRDT documents in the persistent sync room.
    pub sync_documents: usize,
    /// Number of signed sync events persisted.
    pub sync_events: usize,
    /// Queued durable E0 custody entries.
    pub dtn_entries: usize,
    /// Stored sneakernet bundles.
    pub dtn_sneakernet_bundles: usize,
    /// Monotonic E0 airtime ledger sequence, when a ledger is active.
    pub dtn_ledger_sequence: Option<u64>,
    /// Bound loopback HTTP/3 gateway address, if running.
    pub gateway_addr: Option<SocketAddr>,
    /// Managed plugins loaded in the plugin supervisor.
    pub plugins: usize,
    /// Active external radio status, when configured.
    pub radio: Option<RadioStatus>,
    /// Resolved store-and-forward custody directory, when active.
    pub store_forward_location: Option<PathBuf>,
    /// Queued store-and-forward custody entries.
    pub store_forward_entries: usize,
    /// Bytes currently held in store-and-forward custody.
    pub store_forward_bytes: usize,
    /// Configured store-and-forward custody byte quota.
    pub store_forward_max_bytes: u64,
    /// Configured store-and-forward message entry quota.
    pub store_forward_max_entries: u32,
    /// Configured default message expiry in seconds.
    pub store_forward_message_expiry_secs: u64,
}

/// Result of one E0 radio transmit scheduling pass.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DtnTransmitReport {
    /// Active peer DID, if a contact window was open.
    pub active_peer: Option<String>,
    /// Whether no active non-guarded contact was available.
    pub blackout: bool,
    /// Number of parcels transmitted and acknowledged from custody.
    pub transmitted: usize,
    /// Ledger sequences of committed transmissions.
    pub ledger_sequences: Vec<u64>,
    /// Number of due parcels left for a later pass.
    pub remaining_due: usize,
}

/// File-backed ledger persistence hook using canonical `LedgerSnapshot` encoding.
#[derive(Debug)]
struct FileLedgerPersistence {
    /// Snapshot file path.
    path: PathBuf,
}

impl LedgerPersistence for FileLedgerPersistence {
    fn save(&mut self, snapshot: &LedgerSnapshot) -> Result<(), net_air::AirError> {
        let bytes = snapshot.encode()?;
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|_| {
                net_air::AirError::Persistence("cannot create ledger snapshot directory")
            })?;
        }
        let temp = self.path.with_extension("tmp");
        fs::write(&temp, &bytes)
            .map_err(|_| net_air::AirError::Persistence("cannot write ledger snapshot"))?;
        if fs::rename(&temp, &self.path).is_err() {
            let _ignored = fs::remove_file(&self.path);
            fs::rename(&temp, &self.path)
                .map_err(|_| net_air::AirError::Persistence("cannot replace ledger snapshot"))?;
        }
        Ok(())
    }

    fn load(&mut self) -> Result<Option<LedgerSnapshot>, net_air::AirError> {
        if !self.path.is_file() {
            return Ok(None);
        }
        let bytes = fs::read(&self.path)
            .map_err(|_| net_air::AirError::Persistence("cannot read ledger snapshot"))?;
        LedgerSnapshot::decode(&bytes).map(Some)
    }
}

/// Durable E0 custody queue, contact plan, airtime ledger, and sneakernet loop.
pub struct DtnRuntime {
    /// Durable custody queue storage.
    store: DurableCustodyStore,
    /// Resolved directory holding custody, contact-plan, and ledger state.
    store_dir: PathBuf,
    /// Default message expiry in milliseconds used when no explicit expiry is supplied.
    message_expiry_ms: u64,
    /// External radio modem runtime, when enabled.
    radio: Option<RadioRuntime>,
    /// Current signed contact plan, if loaded.
    contact_plan: Option<ContactPlan>,
    /// Contact plan persistence path.
    contact_path: PathBuf,
    /// Airtime ledger, present when a spectrum regulatory profile is configured.
    ledger: Option<AirtimeLedger>,
    /// Ledger snapshot persistence path.
    ledger_path: PathBuf,
    /// Regulatory profile used for ledger construction.
    regulatory: Option<RegulatoryProfile>,
    /// Resolved radio parameters for transmit requests, when a modem is attached.
    radio_parameters: Option<RadioParameters>,
    /// Next local E0 message sequence.
    next_sequence: u64,
}

impl core::fmt::Debug for DtnRuntime {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("DtnRuntime")
            .field("radio", &self.radio.as_ref().map(|_| "configured"))
            .field(
                "contact_plan",
                &self.contact_plan.as_ref().map(ContactPlan::plan_id),
            )
            .field("store_dir", &self.store_dir)
            .field("message_expiry_ms", &self.message_expiry_ms)
            .field(
                "ledger_sequence",
                &self.ledger.as_ref().map(AirtimeLedger::sequence),
            )
            .finish_non_exhaustive()
    }
}

impl DtnRuntime {
    /// Opens durable custody storage, restores contact plan and ledger snapshot.
    ///
    /// # Errors
    ///
    /// Returns storage, ledger, or encoding errors.
    pub fn open(dir: &Path, regulatory: Option<RegulatoryProfile>) -> Result<Self, DaemonError> {
        Self::open_with_store_forward(dir, regulatory, &StoreForwardConfig::default())
    }

    /// Opens durable custody storage at `dir` using the configured store quotas
    /// and default message expiry.
    ///
    /// # Errors
    ///
    /// Returns storage, ledger, configuration, or encoding errors.
    pub fn open_with_store_forward(
        dir: &Path,
        regulatory: Option<RegulatoryProfile>,
        store_forward: &StoreForwardConfig,
    ) -> Result<Self, DaemonError> {
        fs::create_dir_all(dir)
            .map_err(|_| DaemonError::Io(String::from("cannot create DTN dir")))?;
        let store_config = store_config_from_settings(store_forward)?;
        let store = DurableCustodyStore::open(&dir.join("custody.redb"), store_config)?;
        let message_expiry_ms = store_forward.message_expiry_secs.saturating_mul(1_000);
        let contact_path = dir.join("contact-plan.bin");
        let contact_plan = if contact_path.is_file() {
            let bytes = fs::read(&contact_path)
                .map_err(|_| DaemonError::Io(String::from("cannot read contact plan file")))?;
            Some(ContactPlan::decode(&bytes)?)
        } else {
            None
        };
        let ledger_path = dir.join("airtime-ledger.bin");
        let mut ledger = match &regulatory {
            Some(profile) => {
                let airtime = AirtimeModel::new(50_000)
                    .map_err(|error| DaemonError::RegulatoryRefused(error.to_string()))?;
                let energy = EnergyModel::new(5, 2)
                    .map_err(|error| DaemonError::RegulatoryRefused(error.to_string()))?;
                let config =
                    LedgerConfig::new(net_air::DEFAULT_DUTY_WINDOW_MS, Some(65_536), 8_192)
                        .map_err(|error| DaemonError::RegulatoryRefused(error.to_string()))?;
                Some(AirtimeLedger::new(profile.clone(), airtime, energy, config))
            }
            None => None,
        };
        if let Some(active) = &mut ledger {
            let mut persistence = FileLedgerPersistence {
                path: ledger_path.clone(),
            };
            let _restored = active
                .restore(&mut persistence)
                .map_err(|error| DaemonError::RegulatoryRefused(error.to_string()))?;
        }
        let sequence = store.load_sequence_vector()?;
        let next_sequence = sequence
            .window(&Handle::from_bytes([1; 8]))
            .and_then(net_constrained::SequenceWindow::highest)
            .map_or(0, |value| value.saturating_add(1));
        Ok(Self {
            store,
            store_dir: dir.to_path_buf(),
            message_expiry_ms,
            radio: None,
            contact_plan,
            contact_path,
            ledger,
            ledger_path,
            regulatory,
            radio_parameters: None,
            next_sequence,
        })
    }

    /// Returns the resolved store-and-forward custody directory.
    #[must_use]
    pub fn store_dir(&self) -> &Path {
        &self.store_dir
    }

    /// Returns the configured default message expiry in milliseconds.
    #[must_use]
    pub const fn message_expiry_ms(&self) -> u64 {
        self.message_expiry_ms
    }

    /// Returns current custody accounting and active quotas.
    ///
    /// # Errors
    ///
    /// Returns storage errors.
    pub fn accounting(&self) -> Result<net_parcel::Accounting, DaemonError> {
        Ok(self.store.accounting()?)
    }

    /// Reconfigures storage location, quotas, and default message expiry.
    ///
    /// When the location changes, existing custody records, sneakernet bundles,
    /// contact plans, and ledger state are migrated to the new directory before
    /// swapping. Invalid or over-quota migrations leave the old runtime intact.
    ///
    /// # Errors
    ///
    /// Returns I/O, storage, quota, or persistence errors.
    pub fn reconfigure_store_forward(
        &mut self,
        new_dir: &Path,
        store_forward: &StoreForwardConfig,
    ) -> Result<(), DaemonError> {
        let new_config = store_config_from_settings(store_forward)?;
        let new_expiry_ms = store_forward.message_expiry_secs.saturating_mul(1_000);
        if new_dir == self.store_dir {
            self.store.set_config(new_config)?;
            let _gc = self.store.gc(0)?;
        } else {
            fs::create_dir_all(new_dir)
                .map_err(|_| DaemonError::Io(String::from("cannot create DTN dir")))?;
            let mut new_store =
                DurableCustodyStore::open(&new_dir.join("custody.redb"), new_config)?;
            for record in self.store.list_records()? {
                if record.parcel.envelope.expiry_ms <= record.received_at_ms {
                    continue;
                }
                new_store.enqueue(record.parcel, record.received_at_ms)?;
            }
            let mut bundles = Vec::new();
            for (id, _bytes) in self.store.list_sneakernet_bundles()? {
                if let Some(bytes) = self.store.load_sneakernet_bundle(&id)? {
                    bundles.push((id, bytes));
                }
            }
            new_store.replace_sneakernet_bundles(&bundles)?;
            self.store = new_store;
            self.store_dir = new_dir.to_path_buf();
            self.contact_path = new_dir.join("contact-plan.bin");
            self.ledger_path = new_dir.join("airtime-ledger.bin");
            if let Some(plan) = &self.contact_plan {
                let bytes = plan.encode()?;
                fs::write(&self.contact_path, bytes)
                    .map_err(|_| DaemonError::Io(String::from("cannot write contact plan")))?;
            }
            if self.ledger.is_some() {
                self.persist_ledger()?;
            }
        }
        self.message_expiry_ms = new_expiry_ms;
        Ok(())
    }

    /// Builds a parcel using the configured store-and-forward message expiry.
    ///
    /// # Errors
    ///
    /// Returns role, encoding, or configuration errors.
    #[allow(
        clippy::too_many_arguments,
        reason = "constructor mirrors parcel envelope fields and applies configured default expiry"
    )]
    pub fn build_parcel_with_default_expiry(
        &mut self,
        label: &str,
        source: Handle,
        destination: Handle,
        now_ms: u64,
        priority: ParcelPriority,
        custody: bool,
        payload: Vec<u8>,
    ) -> Result<Parcel, DaemonError> {
        let expiry_ms = now_ms.saturating_add(self.message_expiry_ms);
        self.build_parcel(
            label,
            source,
            destination,
            expiry_ms,
            priority,
            custody,
            payload,
        )
    }

    /// Expires due custody entries using the supplied clock.
    ///
    /// # Errors
    ///
    /// Returns storage errors.
    pub fn expire(&mut self, now_ms: u64) -> Result<usize, DaemonError> {
        Ok(self.store.expire(now_ms)?.len())
    }

    /// Builds and queues one unified cross-envelope message as E0 parcels using
    /// the configured default message expiry and durable custody quotas.
    ///
    /// # Errors
    ///
    /// Returns message, fragmentation, quota, sequence, or storage errors.
    #[allow(
        clippy::too_many_arguments,
        reason = "cross-envelope send mirrors source/destination identities, handles, body, priority, and clock"
    )]
    pub fn enqueue_cross_envelope(
        &mut self,
        source: String,
        destination: String,
        source_handle: Handle,
        destination_handle: Handle,
        body: Vec<u8>,
        creation: TaiTime,
        now_ms: u64,
        priority: BundlePriority,
    ) -> Result<usize, DaemonError> {
        let ttl_secs = self.message_expiry_ms.div_ceil(1_000).max(1);
        let expiry = creation
            .secs()
            .checked_add(ttl_secs)
            .map(TaiTime::new)
            .ok_or_else(|| DaemonError::InvalidConfig(String::from("message expiry overflow")))?;
        let message = EnvelopeMessage::new(source, destination, creation, expiry, priority, body)?;
        let (count, _bytes) =
            self.enqueue_message(&message, source_handle, destination_handle, now_ms)?;
        Ok(count)
    }

    /// Fragments and enqueues one unified message in durable E0 custody using
    /// the next per-source parcel sequence.
    ///
    /// # Errors
    ///
    /// Returns encoding, fragmentation, quota, sequence, or storage errors.
    pub fn enqueue_message(
        &mut self,
        message: &EnvelopeMessage,
        source_handle: Handle,
        destination_handle: Handle,
        now_ms: u64,
    ) -> Result<(usize, u64), DaemonError> {
        let parcels = fragment_message_for_e0(
            message,
            source_handle,
            destination_handle,
            self.next_sequence,
        )?;
        let count = parcels.len();
        let mut bytes = 0_u64;
        for parcel in parcels {
            let encoded_len = u64::try_from(parcel.encode()?.len()).unwrap_or(u64::MAX);
            bytes = bytes.saturating_add(encoded_len);
            self.store.enqueue(parcel, now_ms)?;
        }
        self.next_sequence = self
            .next_sequence
            .saturating_add(u64::try_from(count).unwrap_or(u64::MAX));
        Ok((count, bytes))
    }

    /// Installs and persists a verified signed contact plan.
    ///
    /// # Errors
    ///
    /// Returns signature, encoding, or I/O errors.
    pub fn install_contact_plan(&mut self, plan: ContactPlan) -> Result<(), DaemonError> {
        plan.verify()?;
        let bytes = plan.encode()?;
        let temp = self.contact_path.with_extension("tmp");
        fs::write(&temp, &bytes)
            .map_err(|_| DaemonError::Io(String::from("cannot write contact plan")))?;
        if fs::rename(&temp, &self.contact_path).is_err() {
            let _ignored = fs::remove_file(&self.contact_path);
            fs::rename(&temp, &self.contact_path)
                .map_err(|_| DaemonError::Io(String::from("cannot replace contact plan")))?;
        }
        self.contact_plan = Some(plan);
        Ok(())
    }

    /// Returns the active signed contact plan.
    #[must_use]
    pub const fn contact_plan(&self) -> Option<&ContactPlan> {
        self.contact_plan.as_ref()
    }

    /// Returns the regulatory profile when configured.
    #[must_use]
    pub const fn regulatory(&self) -> Option<&RegulatoryProfile> {
        self.regulatory.as_ref()
    }

    /// Attaches and validates an external RNode/KISS radio modem.
    ///
    /// # Errors
    ///
    /// Returns regulatory, role, config, or worker startup errors.
    pub fn attach_radio(&mut self, config: &RadioConfig) -> Result<(), DaemonError> {
        if !config.enabled {
            return Ok(());
        }
        let Some(profile) = self.regulatory.as_ref() else {
            return Err(DaemonError::RegulatoryRefused(String::from(
                "radio operation requires a signed spectrum policy bundle",
            )));
        };
        if profile.max_duty_cycle_permille() == 0 {
            return Err(DaemonError::RegulatoryRefused(String::from(
                "spectrum policy disables all transmit duty cycle",
            )));
        }
        let parameters = config.effective_parameters().ok_or_else(|| {
            DaemonError::InvalidConfig(String::from(
                "radio parameters require explicit values or region_preset",
            ))
        })?;
        if i16::from(parameters.tx_power_dbm) > profile.max_tx_power_dbm() {
            return Err(DaemonError::RegulatoryRefused(String::from(
                "radio.tx_power_dbm exceeds spectrum policy max_tx_power_dbm",
            )));
        }
        if u32::from(parameters.bandwidth_khz) > profile.max_channel_width_khz() {
            return Err(DaemonError::RegulatoryRefused(String::from(
                "radio.bandwidth_khz exceeds spectrum policy max_channel_width_khz",
            )));
        }
        let runtime = RadioRuntime::start_hardware(config)?;
        self.radio_parameters = Some(parameters);
        self.radio = Some(runtime);
        Ok(())
    }

    /// Attaches a pre-started radio runtime (custom drivers and tests).
    pub fn attach_radio_runtime(&mut self, runtime: RadioRuntime) {
        self.radio = Some(runtime);
    }

    /// Returns the current radio status, if a radio is configured.
    #[must_use]
    pub fn radio_status(&self) -> Option<RadioStatus> {
        self.radio.as_ref().map(RadioRuntime::status)
    }

    /// Returns whether a configured radio modem is currently attached.
    #[must_use]
    pub fn radio_attached(&self) -> bool {
        self.radio
            .as_ref()
            .is_some_and(|runtime| runtime.status().attached)
    }

    /// Drains raw wire frames received from the radio modem.
    #[must_use]
    pub fn take_radio_frames(&self, max: usize) -> Vec<Vec<u8>> {
        self.radio
            .as_ref()
            .map_or_else(Vec::new, |runtime| runtime.take_received(max))
    }

    /// Builds one bounded transmit request for the current spectrum policy.
    fn transmit_request(
        &self,
        profile: &RegulatoryProfile,
        band: String,
        frame_bytes: usize,
    ) -> Result<TransmitRequest, DaemonError> {
        if profile.lbt_required() {
            return Err(DaemonError::RegulatoryRefused(String::from(
                "spectrum policy requires listen-before-talk and no channel activity detection result is available",
            )));
        }
        let (channel_width_khz, tx_power_dbm) =
            self.radio_parameters
                .as_ref()
                .map_or((1_u32, 0_i16), |parameters| {
                    (
                        u32::from(parameters.bandwidth_khz),
                        i16::from(parameters.tx_power_dbm),
                    )
                });
        Ok(TransmitRequest {
            node: AirNodeId::from_u64(1),
            interface: InterfaceId::new(0),
            channel: 0,
            band,
            channel_width_khz,
            tx_power_dbm,
            frame_bytes,
            lbt_clear: false,
        })
    }

    /// Sends one wire frame through the configured radio modem after enforcing
    /// the signed spectrum policy, airtime duty-cycle/byte budgets, and
    /// persisted ledger accounting.
    ///
    /// # Errors
    ///
    /// Returns a regulatory refusal when no policy/ledger is configured, the
    /// policy requires unavailable listen-before-talk, or the transmission
    /// would exceed policy budgets; returns an operation error when the modem
    /// write fails.
    pub fn send_radio_frame_gated(&mut self, frame: &[u8], now_ms: u64) -> Result<(), DaemonError> {
        let Some(profile) = self.regulatory.clone() else {
            return Err(DaemonError::RegulatoryRefused(String::from(
                "radio transmit requires signed spectrum policy",
            )));
        };
        let band = profile
            .allowed_bands()
            .iter()
            .next()
            .cloned()
            .ok_or_else(|| {
                DaemonError::RegulatoryRefused(String::from("spectrum policy has no allowed band"))
            })?;
        let request = self.transmit_request(&profile, band, frame.len())?;
        let receipt = {
            let ledger = self.ledger.as_mut().ok_or_else(|| {
                DaemonError::RegulatoryRefused(String::from("airtime ledger unavailable"))
            })?;
            ledger
                .transmit(&request, now_ms)
                .map_err(|error| DaemonError::RegulatoryRefused(error.to_string()))?
        };
        let send_result = self
            .radio
            .as_ref()
            .ok_or_else(|| DaemonError::Operation(String::from("radio modem is not configured")))?
            .send_frame(frame);
        if let Err(error) = send_result {
            self.persist_ledger()?;
            return Err(DaemonError::Operation(error));
        }
        let ledger = self.ledger.as_mut().ok_or_else(|| {
            DaemonError::RegulatoryRefused(String::from("airtime ledger unavailable"))
        })?;
        ledger
            .record_delivery(frame.len(), receipt.plan.airtime_ms.max(1))
            .map_err(|error| DaemonError::RegulatoryRefused(error.to_string()))?;
        self.persist_ledger()
    }

    /// Stops the attached radio worker and closes the modem. Idempotent.
    pub fn stop_radio(&mut self) {
        if let Some(radio) = self.radio.as_mut() {
            radio.stop();
        }
    }

    /// Decodes inbound radio frames into custody and returns the enqueued count.
    ///
    /// # Errors
    ///
    /// Returns storage errors from custody enqueue.
    pub fn poll_radio(&mut self, now_ms: u64) -> Result<usize, DaemonError> {
        let Some(radio) = self.radio.as_ref() else {
            return Ok(0);
        };
        let frames = radio.take_received(16);
        let mut enqueued: usize = 0;
        for frame in frames {
            if let Ok(parcel) = Parcel::decode(&frame)
                && self.store.enqueue(parcel, now_ms).is_ok()
            {
                enqueued = enqueued.saturating_add(1);
            }
        }
        Ok(enqueued)
    }

    /// Returns the current ledger sequence, if a ledger is configured.
    #[must_use]
    pub fn ledger_sequence(&self) -> Option<u64> {
        self.ledger.as_ref().map(AirtimeLedger::sequence)
    }

    /// Returns custody queue entry count.
    ///
    /// # Errors
    ///
    /// Returns storage errors.
    pub fn queued_entries(&self) -> Result<usize, DaemonError> {
        Ok(self.store.accounting()?.entries)
    }

    /// Enqueues a received or locally authored parcel in durable custody.
    ///
    /// # Errors
    ///
    /// Returns expiry, dedupe, sequence, quota, or storage errors.
    pub fn enqueue(&mut self, parcel: Parcel, now_ms: u64) -> Result<(), DaemonError> {
        self.store.enqueue(parcel, now_ms)?;
        Ok(())
    }

    /// Builds a parcel envelope with a locally allocated sequence number.
    ///
    /// # Errors
    ///
    /// Returns encoding/crypto errors for the message id derivation.
    #[allow(
        clippy::too_many_arguments,
        reason = "constructor mirrors parcel envelope fields for deterministic loop tests"
    )]
    pub fn build_parcel(
        &mut self,
        label: &str,
        source: Handle,
        destination: Handle,
        expiry_ms: u64,
        priority: ParcelPriority,
        custody: bool,
        payload: Vec<u8>,
    ) -> Result<Parcel, DaemonError> {
        let message_id = MessageId::derive(label, &payload)?;
        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.saturating_add(1);
        Ok(Parcel {
            envelope: ParcelEnvelope {
                message_id,
                source,
                destination,
                expiry_ms,
                priority,
                custody,
                sequence,
            },
            payload,
        })
    }

    /// Dequeues the highest-priority due parcel for local delivery and updates
    /// ledger delivery accounting.
    ///
    /// # Errors
    ///
    /// Returns storage or ledger errors.
    pub fn deliver_next(&mut self, now_ms: u64) -> Result<Option<Parcel>, DaemonError> {
        let Some(record) = self.store.dequeue_next(now_ms)? else {
            return Ok(None);
        };
        let bytes = record.parcel.payload.len();
        if let Some(ledger) = &mut self.ledger {
            ledger
                .record_delivery(bytes.max(1), 1)
                .map_err(|error| DaemonError::RegulatoryRefused(error.to_string()))?;
            self.persist_ledger()?;
        }
        Ok(Some(record.parcel))
    }

    /// Runs one contact-scheduled transmit pass: routes due parcels through the
    /// signed contact plan, enforces regulatory/duty/byte budgets, commits
    /// ledger receipts, and removes acknowledged parcels from custody.
    ///
    /// # Errors
    ///
    /// Returns contact plan, routing, ledger budget, or storage errors.
    pub fn transmit_due(
        &mut self,
        now_tai_secs: u64,
        now_ms: u64,
        max_packets: usize,
    ) -> Result<DtnTransmitReport, DaemonError> {
        let plan = self
            .contact_plan
            .clone()
            .ok_or(DtnError::PolicyRejected("no signed contact plan installed"))?;
        plan.verify()?;
        let now = TaiTime::new(now_tai_secs);
        let active = plan
            .contacts()
            .iter()
            .find(|contact| contact.is_active_at(now))
            .cloned();
        let Some(contact) = active else {
            return Ok(DtnTransmitReport {
                active_peer: None,
                blackout: true,
                transmitted: 0,
                ledger_sequences: Vec::new(),
                remaining_due: usize::from(self.store.peek_due(now_ms)?.is_some()),
            });
        };
        let Some(profile) = self.regulatory.clone() else {
            return Err(DaemonError::RegulatoryRefused(String::from(
                "E0 transmit requires signed spectrum policy",
            )));
        };
        let band = profile
            .allowed_bands()
            .iter()
            .next()
            .cloned()
            .ok_or_else(|| {
                DaemonError::RegulatoryRefused(String::from("spectrum policy has no allowed band"))
            })?;
        let mut report = DtnTransmitReport {
            active_peer: Some(contact.peer.to_did_string()),
            blackout: false,
            transmitted: 0,
            ledger_sequences: Vec::new(),
            remaining_due: 0,
        };
        for _ in 0..max_packets {
            let Some(record) = self.store.peek_due(now_ms)? else {
                break;
            };
            let parcel = record.parcel;
            let expiry_secs = parcel
                .envelope
                .expiry_ms
                .div_ceil(1_000)
                .max(now_tai_secs.saturating_add(1));
            let bundle_id = BundleId::derive("e0-parcel", &parcel.payload)?;
            let bundle = Bundle::new(
                bundle_id,
                plan.issuer().clone(),
                contact.peer.clone(),
                now,
                TaiTime::new(expiry_secs),
                map_priority(parcel.envelope.priority),
                parcel.envelope.custody,
                parcel.envelope.sequence,
                parcel.payload.clone(),
            )?;
            let decision: RouteDecision = route_earliest(&plan, &bundle, now)?;
            if decision.next_hop != contact.peer {
                report.remaining_due = 1;
                break;
            }
            let frame = parcel.encode()?;
            let frame_bytes = frame.len();
            let request = self.transmit_request(&profile, band.clone(), frame_bytes)?;
            let ledger = self.ledger.as_mut().ok_or_else(|| {
                DaemonError::RegulatoryRefused(String::from("airtime ledger unavailable"))
            })?;
            let receipt = ledger
                .transmit(&request, now_ms)
                .map_err(|error| DaemonError::RegulatoryRefused(error.to_string()))?;
            if let Some(radio) = &self.radio
                && let Err(error) = radio.send_frame(&frame)
            {
                self.persist_ledger()?;
                return Err(DaemonError::Operation(format!(
                    "radio transmit failed: {error}"
                )));
            }
            ledger
                .record_delivery(frame_bytes, receipt.plan.airtime_ms.max(1))
                .map_err(|error| DaemonError::RegulatoryRefused(error.to_string()))?;
            let _removed = self.store.ack(&parcel.envelope.message_id)?;
            report.ledger_sequences.push(receipt.sequence);
            report.transmitted = report.transmitted.saturating_add(1);
            self.persist_ledger()?;
        }
        report.remaining_due = match self.store.peek_due(now_ms)? {
            Some(_) => report.remaining_due.saturating_add(1),
            None => report.remaining_due,
        };
        Ok(report)
    }

    /// Exports parcels into an encrypted, signed sneakernet bundle and stores it
    /// in the durable bundle table.
    ///
    /// # Errors
    ///
    /// Returns empty-list, crypto, encoding, quota, or storage errors.
    pub fn export_sneakernet(
        &mut self,
        bundle_id: [u8; 16],
        parcels: &[Parcel],
        key_bytes: &[u8],
        identity: &SignatureKeyPair,
        created_at_ms: u64,
        expires_at_ms: u64,
    ) -> Result<Vec<u8>, DaemonError> {
        let bytes = SneakernetBundle::export(
            bundle_id,
            parcels,
            key_bytes,
            identity,
            created_at_ms,
            expires_at_ms,
        )?;
        self.store.store_sneakernet_bundle(bundle_id, &bytes)?;
        self.persist_ledger()?;
        Ok(bytes)
    }

    /// Loads, verifies, decrypts, and imports a stored sneakernet bundle into
    /// durable custody, then removes the bundle file from storage.
    ///
    /// # Errors
    ///
    /// Returns storage, signature, expiry, crypto, dedupe, or quota errors.
    pub fn import_sneakernet(
        &mut self,
        bundle_id: &[u8; 16],
        exporter_key: &VerifyingKey,
        key_bytes: &[u8],
        now_ms: u64,
    ) -> Result<usize, DaemonError> {
        let bytes = self
            .store
            .load_sneakernet_bundle(bundle_id)?
            .ok_or_else(|| DaemonError::Operation(String::from("sneakernet bundle not found")))?;
        let parcels = SneakernetBundle::open(&bytes, exporter_key, key_bytes, now_ms)?;
        let mut imported = 0_usize;
        for parcel in parcels {
            self.store.enqueue(parcel, now_ms)?;
            imported = imported.saturating_add(1);
        }
        let _removed = self.store.remove_sneakernet_bundle(bundle_id)?;
        Ok(imported)
    }

    /// Returns stored sneakernet bundle count.
    ///
    /// # Errors
    ///
    /// Returns storage errors.
    pub fn sneakernet_bundles(&self) -> Result<usize, DaemonError> {
        Ok(self.store.accounting()?.sneakernet_bundles)
    }

    /// Persists the airtime ledger snapshot atomically.
    fn persist_ledger(&self) -> Result<(), DaemonError> {
        if let Some(ledger) = &self.ledger {
            let mut persistence = FileLedgerPersistence {
                path: self.ledger_path.clone(),
            };
            ledger
                .persist(&mut persistence)
                .map_err(|error| DaemonError::RegulatoryRefused(error.to_string()))?;
        }
        Ok(())
    }
}

/// Resolves the configured store-and-forward directory.
///
/// Explicit absolute paths are used as-is; relative paths resolve under the
/// daemon state directory; `None` uses `<state-dir>/workloads/dtn`.
fn resolve_store_forward_dir(
    state_dir: Option<&Path>,
    location_opt: Option<&str>,
) -> Option<PathBuf> {
    if let Some(location) = location_opt {
        let path = PathBuf::from(location);
        if path.is_absolute() {
            return Some(path);
        }
        return state_dir.map(|root| root.join(path));
    }
    state_dir.map(|root| root.join("workloads").join("dtn"))
}

/// Converts configured store-and-forward quotas into durable store limits.
fn store_config_from_settings(
    store_forward: &StoreForwardConfig,
) -> Result<ParcelStoreConfig, DaemonError> {
    let max_bytes = usize::try_from(store_forward.max_bytes).map_err(|_| {
        DaemonError::InvalidConfig(String::from("store_forward.max_bytes overflow"))
    })?;
    let max_entries = usize::try_from(store_forward.max_entries).map_err(|_| {
        DaemonError::InvalidConfig(String::from("store_forward.max_entries overflow"))
    })?;
    let max_sneakernet_bundles =
        usize::try_from(store_forward.max_sneakernet_bundles).map_err(|_| {
            DaemonError::InvalidConfig(String::from(
                "store_forward.max_sneakernet_bundles overflow",
            ))
        })?;
    let max_sneakernet_bytes =
        usize::try_from(store_forward.max_sneakernet_bytes).map_err(|_| {
            DaemonError::InvalidConfig(String::from("store_forward.max_sneakernet_bytes overflow"))
        })?;
    ParcelStoreConfig::new(
        max_entries,
        max_bytes,
        max_sneakernet_bundles,
        max_sneakernet_bytes,
    )
    .map_err(|error| DaemonError::InvalidConfig(error.to_string()))
}

/// Maps constrained parcel priority to DTN bundle priority.
const fn map_priority(priority: ParcelPriority) -> BundlePriority {
    match priority {
        ParcelPriority::Bulk => BundlePriority::Bulk,
        ParcelPriority::Low => BundlePriority::Low,
        ParcelPriority::High => BundlePriority::High,
        ParcelPriority::Emergency => BundlePriority::Emergency,
        _ => BundlePriority::Normal,
    }
}

/// Shared live workload services owned by the daemon state.
pub struct WorkloadServices {
    /// Role profile governing which services may exist and run.
    profile: RoleProfile,
    /// Durable state root, when configured.
    state_dir: Option<PathBuf>,
    /// Disk-backed site manifest/alias store.
    sites: Option<DiskSiteStore>,
    /// On-disk verified blob store.
    blobs: Option<BlobStore>,
    /// Persistent CRDT sync room.
    sync: Option<PersistentSyncRoom>,
    /// E0 DTN/custody/radio loop.
    dtn: Option<DtnRuntime>,
    /// Live cross-envelope messaging runtime.
    messaging: MessagingRuntime,
    /// Plugin lifecycle supervisor.
    plugins: Option<PluginSupervisor>,
    /// Bound loopback HTTP/3 gateway endpoint.
    gateway: Option<Arc<net_web::Http3Gateway>>,
    /// Tokio runtime driving the bound gateway and active connection tasks.
    gateway_runtime: Option<tokio::runtime::Runtime>,
    /// Stores parked while their workload is stopped.
    parked: gating::Parked,
}

impl core::fmt::Debug for WorkloadServices {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("WorkloadServices")
            .field("profile", &self.profile)
            .field("state_dir", &self.state_dir)
            .field("sites", &self.sites.is_some())
            .field("blobs", &self.blobs.is_some())
            .field("sync", &self.sync.is_some())
            .field("dtn", &self.dtn.is_some())
            .field("messaging", &self.messaging)
            .field("plugins", &self.plugins.as_ref().map(PluginSupervisor::len))
            .field(
                "gateway",
                &self.gateway.as_ref().map(|gateway| gateway.local_addr()),
            )
            .field("gateway_runtime", &self.gateway_runtime.is_some())
            .finish_non_exhaustive()
    }
}

impl WorkloadServices {
    /// Constructs services allowed for the role, opening durable stores under
    /// `state_dir` when configured.
    ///
    /// # Errors
    ///
    /// Returns storage, sync, custody, or regulatory persistence errors.
    pub fn open(
        profile: RoleProfile,
        state_dir: Option<&Path>,
        regulatory: Option<RegulatoryProfile>,
    ) -> Result<Self, DaemonError> {
        Self::open_with_store_forward(
            profile,
            state_dir,
            regulatory,
            &StoreForwardConfig::default(),
        )
    }

    /// Constructs services with an explicit store-and-forward location/quota
    /// and message-expiry configuration.
    ///
    /// # Errors
    ///
    /// Returns storage, sync, custody, configuration, or regulatory persistence errors.
    pub fn open_with_store_forward(
        profile: RoleProfile,
        state_dir: Option<&Path>,
        regulatory: Option<RegulatoryProfile>,
        store_forward: &StoreForwardConfig,
    ) -> Result<Self, DaemonError> {
        let work_dir = state_dir.map(|root| root.join("workloads"));
        let mut sites = None;
        let mut blobs = None;
        let mut sync = None;
        let mut dtn = None;
        let mut plugins = None;
        if let Some(base) = &work_dir
            && profile.supports(Surface::SiteBackend)
        {
            let sites_dir = base.join("sites");
            fs::create_dir_all(&sites_dir)
                .map_err(|_| DaemonError::Io(String::from("cannot create site store dir")))?;
            sites = Some(DiskSiteStore::open(&sites_dir, SiteStoreConfig::default())?);
            let mut per_workload = BTreeMap::new();
            let _gateway_previous = per_workload.insert(String::from("gateway"), 128 * 1024 * 1024);
            let _sync_previous = per_workload.insert(String::from("sync"), 128 * 1024 * 1024);
            blobs = Some(BlobStore::open(
                &base.join("blobs"),
                QuotaConfig::new(256 * 1024 * 1024, per_workload),
            )?);
            sync = Some(PersistentSyncRoom::open(
                &base.join("sync").join("room-default.bin"),
                "default",
                1,
            )?);
        }
        if profile.supports(Surface::ParcelE0)
            && let Some(dir) =
                resolve_store_forward_dir(state_dir, store_forward.location.as_deref())
        {
            dtn = Some(DtnRuntime::open_with_store_forward(
                &dir,
                regulatory,
                store_forward,
            )?);
        }
        if profile.supports(Surface::Plugins) {
            plugins = Some(PluginSupervisor::new(Box::new(NoopHooks)));
        }
        let persist_path = dtn
            .as_ref()
            .map(|runtime| runtime.store_dir().join("messages.json"))
            .or_else(|| state_dir.map(|root| root.join("workloads").join("messages.json")));
        let messaging = MessagingRuntime::open(profile.role.key(), persist_path, profile.e0_only)?;
        Ok(Self {
            profile,
            state_dir: state_dir.map(Path::to_path_buf),
            sites,
            blobs,
            sync,
            dtn,
            messaging,
            plugins,
            gateway: None,
            gateway_runtime: None,
            parked: gating::Parked::default(),
        })
    }

    /// Configures the live messaging identity and local access-envelope
    /// preference derived from the active configuration document.
    ///
    /// # Errors
    ///
    /// Returns role or persistence errors.
    pub fn configure_messaging(
        &mut self,
        local_id: impl Into<String>,
        auto_e0: bool,
        relay_enabled: bool,
    ) -> Result<(), DaemonError> {
        let local = local_id.into();
        let relay = self.remember_messaging(&local, auto_e0, relay_enabled);
        self.messaging.configure(local, auto_e0, relay)
    }

    /// Configures the identity-derived local mesh endpoint accepted by messaging.
    pub fn set_messaging_local_endpoint(&mut self, endpoint: Option<String>) {
        self.messaging.set_local_endpoint(endpoint);
    }

    /// Borrows the messaging runtime together with its custody store.
    pub(crate) fn messaging_parts(&mut self) -> (&mut MessagingRuntime, &mut Option<DtnRuntime>) {
        (&mut self.messaging, &mut self.dtn)
    }

    /// Ingests frames received over an authenticated link from `peer`.
    pub(crate) fn ingest_authenticated_frames(
        &mut self,
        peer: &str,
        frames: &[MessageFrame],
        now_ms: u64,
    ) -> Result<IngestMessageFramesResponse, DaemonError> {
        self.messaging
            .ingest_from(peer, frames, now_ms, &mut self.dtn)
    }

    /// Drains frames for the live transport, holding direct messages for
    /// peers in `waiting`.
    pub(crate) fn transmit_live_frames(
        &mut self,
        waiting: alloc::collections::BTreeSet<String>,
        now_ms: u64,
        max_frames: u32,
    ) -> Result<Vec<MessageFrame>, DaemonError> {
        self.messaging
            .transmit_live(waiting, now_ms, max_frames, &mut self.dtn)
    }

    /// Returns the active local messaging identity for LAN discovery.
    #[must_use]
    pub fn messaging_local_id(&self) -> String {
        self.messaging.local_id().to_string()
    }

    /// Sends one message through the live messaging runtime.
    ///
    /// # Errors
    ///
    /// Returns validation, role, store-and-forward, encoding, or persistence errors.
    pub fn send_message(
        &mut self,
        destination: &str,
        body: &str,
        expires_in_secs: u64,
        now_ms: u64,
    ) -> Result<SendMessageResponse, DaemonError> {
        self.messaging
            .send_message(destination, body, expires_in_secs, now_ms, &mut self.dtn)
    }

    /// Lists message history with store-and-forward status.
    ///
    /// # Errors
    ///
    /// Returns storage or lock errors.
    pub fn list_messages(&mut self, now_ms: u64) -> Result<ListMessagesResponse, DaemonError> {
        let accounting = self.dtn.as_ref().and_then(|dtn| dtn.accounting().ok());
        let location = self.dtn.as_ref().map_or_else(
            || PathBuf::from("<in-memory>"),
            |dtn| dtn.store_dir().to_path_buf(),
        );
        let entries = accounting.map_or(0, |report| {
            u32::try_from(report.entries).unwrap_or(u32::MAX)
        });
        let bytes = accounting.map_or(0, |report| {
            u64::try_from(report.total_bytes).unwrap_or(u64::MAX)
        });
        let max_bytes = accounting.map_or(0, |report| {
            u64::try_from(report.config.max_bytes).unwrap_or(u64::MAX)
        });
        let expiry_secs = self.dtn.as_ref().map_or(30 * 24 * 60 * 60, |dtn| {
            dtn.message_expiry_ms().div_ceil(1_000)
        });
        self.messaging.list_messages(
            now_ms,
            &mut self.dtn,
            entries,
            &location,
            bytes,
            max_bytes,
            expiry_secs,
        )
    }

    /// Marks inbound messages as read and queues read receipts.
    ///
    /// # Errors
    ///
    /// Returns storage or lock errors.
    pub fn mark_messages_read(
        &mut self,
        message_ids: &[String],
        now_ms: u64,
    ) -> Result<MarkMessagesReadResponse, DaemonError> {
        self.messaging
            .mark_messages_read(message_ids, now_ms, &mut self.dtn)
    }

    /// Deletes locally stored messages by id.
    ///
    /// # Errors
    ///
    /// Returns storage or persistence errors.
    pub fn delete_messages(&mut self, message_ids: &[String]) -> Result<u32, DaemonError> {
        self.messaging.delete_messages(message_ids)
    }

    /// Drains due outbound/relay messages into transport frames.
    ///
    /// # Errors
    ///
    /// Returns storage, encoding, or persistence errors.
    pub fn transmit_messages(
        &mut self,
        now_ms: u64,
        max_frames: u32,
    ) -> Result<TransmitMessagesResponse, DaemonError> {
        self.messaging
            .transmit_messages(now_ms, max_frames, &mut self.dtn)
    }

    /// Ingests inbound frames, reassembles E0 parcels, and forwards relays.
    ///
    /// # Errors
    ///
    /// Returns storage, encoding, or persistence errors.
    pub fn ingest_message_frames(
        &mut self,
        frames: &[MessageFrame],
        now_ms: u64,
    ) -> Result<IngestMessageFramesResponse, DaemonError> {
        self.messaging.ingest_frames(frames, now_ms, &mut self.dtn)
    }

    /// Returns the role profile governing services.
    #[must_use]
    pub const fn profile(&self) -> &RoleProfile {
        &self.profile
    }

    /// Attaches an external radio modem if enabled in configuration.
    ///
    /// # Errors
    ///
    /// Returns role, regulatory, or radio startup errors.
    pub fn configure_radio(&mut self, config: &RadioConfig) -> Result<(), DaemonError> {
        if !config.enabled {
            return Ok(());
        }
        self.require_surface(Surface::ParcelE0)?;
        let dtn = self
            .dtn
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("DTN runtime is not configured")))?;
        dtn.attach_radio(config)
    }

    /// Returns active radio status, if configured.
    #[must_use]
    pub fn radio_status(&self) -> Option<RadioStatus> {
        self.dtn.as_ref().and_then(DtnRuntime::radio_status)
    }

    /// Returns whether a configured radio modem is currently attached.
    #[must_use]
    pub fn transport_radio_attached(&self) -> bool {
        self.dtn.as_ref().is_some_and(DtnRuntime::radio_attached)
    }

    /// Drains raw radio wire frames for automatic messaging bridge ingestion.
    #[must_use]
    pub fn transport_take_radio_frames(&self, max: usize) -> Vec<Vec<u8>> {
        self.dtn
            .as_ref()
            .map_or_else(Vec::new, |dtn| dtn.take_radio_frames(max))
    }

    /// Sends one wire frame through the configured radio modem after airtime
    /// policy and ledger gating.
    ///
    /// # Errors
    ///
    /// Returns role, regulatory, or radio transmit errors.
    pub fn transport_send_radio_frame(
        &mut self,
        frame: &[u8],
        now_ms: u64,
    ) -> Result<(), DaemonError> {
        let dtn = self
            .dtn
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("DTN runtime is not configured")))?;
        dtn.send_radio_frame_gated(frame, now_ms)
    }

    /// Polls inbound radio frames into custody.
    ///
    /// # Errors
    ///
    /// Returns role, storage, or radio errors.
    pub fn dtn_poll_radio(&mut self, now_ms: u64) -> Result<usize, DaemonError> {
        self.require_surface(Surface::ParcelE0)?;
        let dtn = self
            .dtn
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("DTN runtime is not configured")))?;
        dtn.poll_radio(now_ms)
    }

    /// Returns a live service snapshot for management/status streams.
    #[must_use]
    pub fn snapshot(&self) -> WorkloadServiceSnapshot {
        let sites = self.sites.as_ref().or(self.parked.sites.as_ref());
        let blobs = self.blobs.as_ref().or(self.parked.blobs.as_ref());
        let sync = self.sync.as_ref().or(self.parked.sync.as_ref());
        let dtn = self.dtn.as_ref().or(self.parked.dtn.as_ref());
        let plugins = self.plugins.as_ref().or(self.parked.plugins.as_ref());
        let site_manifests = sites.map_or(0, DiskSiteStore::len);
        let site_aliases = sites.map_or(0, |store| store.aliases().len());
        let (blob_count, blob_bytes) = blobs.map_or((0, 0), |store| {
            let bytes = store.total_accounting().map_or(0, |acc| acc.total_bytes);
            (store.len(), bytes)
        });
        let (sync_documents, sync_events) = sync.map_or((0, 0), |room| {
            (
                room.room().document_ids().len(),
                room.room().log().events().len(),
            )
        });
        let accounting = dtn.and_then(|dtn| dtn.accounting().ok());
        let dtn_entries = accounting.map_or(0, |report| report.entries);
        let dtn_sneakernet_bundles = accounting.map_or(0, |report| report.sneakernet_bundles);
        let dtn_ledger_sequence = dtn.and_then(DtnRuntime::ledger_sequence);
        WorkloadServiceSnapshot {
            state_dir: self.state_dir.clone(),
            site_manifests,
            site_aliases,
            blob_count,
            blob_bytes,
            sync_documents,
            sync_events,
            dtn_entries,
            dtn_sneakernet_bundles,
            dtn_ledger_sequence,
            gateway_addr: self.gateway.as_ref().map(|gateway| gateway.local_addr()),
            plugins: plugins.map_or(0, PluginSupervisor::len),
            radio: dtn.and_then(DtnRuntime::radio_status),
            store_forward_location: dtn.map(|dtn| dtn.store_dir().to_path_buf()),
            store_forward_entries: accounting.map_or(dtn_entries, |report| report.entries),
            store_forward_bytes: accounting.map_or(0, |report| report.total_bytes),
            store_forward_max_bytes: accounting.map_or(0, |report| {
                u64::try_from(report.config.max_bytes).unwrap_or(u64::MAX)
            }),
            store_forward_max_entries: accounting.map_or(0, |report| {
                u32::try_from(report.config.max_entries).unwrap_or(u32::MAX)
            }),
            store_forward_message_expiry_secs: dtn
                .map_or(0, |dtn| dtn.message_expiry_ms().div_ceil(1_000)),
        }
    }

    /// Applies store-and-forward location, quota, and message-expiry changes
    /// to the live DTN runtime, migrating durable custody when the location
    /// changes.
    ///
    /// # Errors
    ///
    /// Returns role, storage, migration, I/O, or configuration errors.
    pub fn configure_store_forward(
        &mut self,
        store_forward: &StoreForwardConfig,
    ) -> Result<(), DaemonError> {
        if self.workload_stopped(WORKLOAD_DTN_CUSTODY) {
            return self.with_parked_dtn(|services| services.apply_store_forward(store_forward));
        }
        self.apply_store_forward(store_forward)
    }

    fn apply_store_forward(
        &mut self,
        store_forward: &StoreForwardConfig,
    ) -> Result<(), DaemonError> {
        if !self.profile.supports(Surface::ParcelE0) {
            return Ok(());
        }
        let Some(dir) =
            resolve_store_forward_dir(self.state_dir.as_deref(), store_forward.location.as_deref())
        else {
            return Ok(());
        };
        if let Some(dtn) = self.dtn.as_mut() {
            dtn.reconfigure_store_forward(&dir, store_forward)?;
        } else {
            self.dtn = Some(DtnRuntime::open_with_store_forward(
                &dir,
                None,
                store_forward,
            )?);
        }
        if let Some(dtn) = &self.dtn {
            self.messaging
                .set_persist_path(Some(dtn.store_dir().join("messages.json")))?;
        }
        Ok(())
    }

    /// Ensures the service's role authorizes a surface before mutating state.
    fn require_surface(&self, surface: Surface) -> Result<(), DaemonError> {
        self.profile.authorize_surface(surface)?;
        let gated = match surface {
            Surface::Media => WORKLOAD_MEDIA_ENGINE,
            Surface::ParcelE0 => WORKLOAD_DTN_CUSTODY,
            Surface::Plugins => WORKLOAD_PLUGIN_HOST,
            _ => return Ok(()),
        };
        if self.workload_stopped(gated) {
            return Err(gating::stopped_error(gated));
        }
        Ok(())
    }

    /// Stores a verified signed site manifest in the durable cache.
    ///
    /// # Errors
    ///
    /// Returns role, store, verification, quota, or I/O errors.
    pub fn store_site_manifest(
        &mut self,
        manifest: SignedSiteManifest,
    ) -> Result<[u8; 48], DaemonError> {
        self.require_surface(Surface::SiteBackend)?;
        let sites = self
            .sites
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("site store is not configured")))?;
        Ok(sites.store_manifest(manifest)?)
    }

    /// Installs a local alias for a cached site.
    ///
    /// # Errors
    ///
    /// Returns role, validation, quota, or I/O errors.
    pub fn set_site_alias(&mut self, name: &str, site: SiteId) -> Result<(), DaemonError> {
        self.require_surface(Surface::SiteBackend)?;
        let sites = self
            .sites
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("site store is not configured")))?;
        Ok(sites.set_alias(name, site)?)
    }

    /// Resolves a local site alias.
    ///
    /// # Errors
    ///
    /// Returns role, validation, or lookup errors.
    pub fn resolve_site_alias(&self, name: &str) -> Result<net_web::ResolvedSite, DaemonError> {
        self.require_surface(Surface::SiteBackend)?;
        let sites = self
            .sites
            .as_ref()
            .ok_or_else(|| DaemonError::Operation(String::from("site store is not configured")))?;
        Ok(sites.resolve_alias(name)?)
    }

    /// Reads the root asset for a locally aliased site share target.
    ///
    /// # Errors
    ///
    /// Returns role, lookup, verification, gateway, size, or storage errors.
    pub fn read_site_root_asset(
        &mut self,
        alias: &str,
        max_bytes: usize,
    ) -> Result<Vec<u8>, DaemonError> {
        let resolved = self.resolve_site_alias(alias)?;
        let url = net_web::P2pUrl::new(resolved.requested_site, "/")
            .map_err(|error| DaemonError::Operation(error.to_string()))?;
        let response = self.serve_site_request(&GatewayRequest::get(url))?;
        if response.body.len() > max_bytes {
            return Err(DaemonError::Operation(String::from(
                "shared site asset exceeds read limit",
            )));
        }
        Ok(response.body)
    }

    /// Serves a verified gateway request from the disk site cache and blob store.
    ///
    /// # Errors
    ///
    /// Returns role, resolution, verification, range, or blob errors.
    pub fn serve_site_request(
        &mut self,
        request: &GatewayRequest,
    ) -> Result<GatewayResponse, DaemonError> {
        self.require_surface(Surface::SiteBackend)?;
        let Some(sites) = self.sites.as_ref() else {
            return Err(DaemonError::Operation(String::from(
                "site store is not configured",
            )));
        };
        let blobs = self
            .blobs
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("blob store is not configured")))?;
        let resolved = sites.resolve_url(&request.url)?;
        let asset = resolved
            .asset
            .clone()
            .ok_or(net_web::WebError::AssetNotFound)?;
        let gateway = Gateway::default();
        Ok(gateway.serve_resolved(&resolved, &asset, request, blobs)?)
    }

    /// Garbage-collects the site cache and blob store.
    ///
    /// # Errors
    ///
    /// Returns role or storage errors.
    pub fn gc_storage(&mut self) -> Result<net_web::SiteGcReport, DaemonError> {
        self.require_surface(Surface::SiteBackend)?;
        let sites = self
            .sites
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("site store is not configured")))?;
        let report = sites.gc()?;
        if let Some(blobs) = &mut self.blobs {
            let _blob_report = blobs.gc()?;
        }
        Ok(report)
    }

    /// Stores plaintext bytes in the durable blob store under a workload owner.
    ///
    /// # Errors
    ///
    /// Returns role, quota, hash, or I/O errors.
    pub fn store_blob(&mut self, data: &[u8], workload: &str) -> Result<StoredBlob, DaemonError> {
        self.require_surface(Surface::SiteBackend)?;
        let blobs = self
            .blobs
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("blob store is not configured")))?;
        Ok(blobs.put(data, workload)?)
    }

    /// Reads and verifies a stored blob.
    ///
    /// # Errors
    ///
    /// Returns role, missing, hash, or I/O errors.
    pub fn read_blob(&mut self, root_hash: &[u8; 48]) -> Result<Vec<u8>, DaemonError> {
        self.require_surface(Surface::SiteBackend)?;
        let blobs = self
            .blobs
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("blob store is not configured")))?;
        Ok(blobs.read(root_hash)?)
    }

    /// Pins or unpins a blob for a workload owner.
    ///
    /// # Errors
    ///
    /// Returns role, missing, or configuration errors.
    pub fn pin_blob(&mut self, root_hash: &[u8; 48], owner: &str) -> Result<(), DaemonError> {
        self.require_surface(Surface::SiteBackend)?;
        let blobs = self
            .blobs
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("blob store is not configured")))?;
        Ok(blobs.pin(root_hash, owner)?)
    }

    /// Adds a CRDT document to the persistent sync room.
    ///
    /// # Errors
    ///
    /// Returns role, duplicate, or persistence errors.
    pub fn sync_add_document(
        &mut self,
        document_id: &str,
        document_type: DocumentType,
    ) -> Result<(), DaemonError> {
        self.require_surface(Surface::SiteBackend)?;
        let sync = self
            .sync
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("sync room is not configured")))?;
        Ok(sync.add_document(document_id, document_type)?)
    }

    /// Applies a local CRDT operation and persists its signed log event.
    ///
    /// # Errors
    ///
    /// Returns role, CRDT, signing, or persistence errors.
    pub fn sync_apply_local(
        &mut self,
        document_id: &str,
        op: SyncDocumentOp,
        key: &SignatureKeyPair,
    ) -> Result<SignedEvent, DaemonError> {
        self.require_surface(Surface::SiteBackend)?;
        let sync = self
            .sync
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("sync room is not configured")))?;
        Ok(sync.apply_local_op(document_id, op, key)?)
    }

    /// Applies a remote signed event to the persistent sync room.
    ///
    /// # Errors
    ///
    /// Returns role, signature, chain, or persistence errors.
    pub fn sync_apply_remote(&mut self, event: SignedEvent) -> Result<(), DaemonError> {
        self.require_surface(Surface::SiteBackend)?;
        let sync = self
            .sync
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("sync room is not configured")))?;
        Ok(sync.apply_remote_event(event)?)
    }

    /// Applies a binary delta message to the persistent sync room.
    ///
    /// # Errors
    ///
    /// Returns role, decoding, backend, or persistence errors.
    pub fn sync_apply_delta(&mut self, bytes: &[u8]) -> Result<(), DaemonError> {
        self.require_surface(Surface::SiteBackend)?;
        let sync = self
            .sync
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("sync room is not configured")))?;
        Ok(sync.apply_delta_message(bytes)?)
    }

    /// Builds a delta message for a peer state vector.
    ///
    /// # Errors
    ///
    /// Returns role, document, backend, or encoding errors.
    pub fn sync_delta_message(
        &mut self,
        document_id: &str,
        peer_state_vector: &[u8],
    ) -> Result<Vec<u8>, DaemonError> {
        self.require_surface(Surface::SiteBackend)?;
        let sync = self
            .sync
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("sync room is not configured")))?;
        Ok(sync.delta_message(document_id, peer_state_vector)?)
    }

    /// Creates and persists a signed sync checkpoint.
    ///
    /// # Errors
    ///
    /// Returns role, snapshot, signing, or persistence errors.
    pub fn sync_checkpoint(
        &mut self,
        key: &SignatureKeyPair,
    ) -> Result<(Vec<DocumentSnapshot>, net_sync::SignedCheckpoint), DaemonError> {
        self.require_surface(Surface::SiteBackend)?;
        let sync = self
            .sync
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("sync room is not configured")))?;
        Ok(sync.checkpoint(key)?)
    }

    /// Runs compaction when requested by the supplied policy.
    ///
    /// # Errors
    ///
    /// Returns role, snapshot, signing, or persistence errors.
    pub fn sync_compact<P: net_sync::CompactionPolicy>(
        &mut self,
        policy: &P,
        key: &SignatureKeyPair,
    ) -> Result<Option<CompactionResult>, DaemonError> {
        self.require_surface(Surface::SiteBackend)?;
        let sync = self
            .sync
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("sync room is not configured")))?;
        Ok(sync.maybe_compact(policy, key)?)
    }

    /// Builds an E0 log batch from the persistent sync room.
    ///
    /// # Errors
    ///
    /// Returns role, chain, checkpoint, or signing errors.
    pub fn sync_e0_batch(&mut self, key: &SignatureKeyPair) -> Result<E0LogBatch, DaemonError> {
        self.require_surface(Surface::SiteBackend)?;
        let sync = self
            .sync
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("sync room is not configured")))?;
        Ok(sync.e0_batch(key)?)
    }

    /// Returns a sync document state vector for delta generation.
    ///
    /// # Errors
    ///
    /// Returns role, document, backend, or persistence errors.
    pub fn sync_state_vector(&mut self, document_id: &str) -> Result<Vec<u8>, DaemonError> {
        self.require_surface(Surface::SiteBackend)?;
        let sync = self
            .sync
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("sync room is not configured")))?;
        Ok(sync.document_state_vector(document_id)?)
    }

    /// Returns current converged text for a sync document.
    ///
    /// # Errors
    ///
    /// Returns role, document, or CRDT errors.
    pub fn sync_document_text(&self, document_id: &str) -> Result<String, DaemonError> {
        self.require_surface(Surface::SiteBackend)?;
        let sync = self
            .sync
            .as_ref()
            .ok_or_else(|| DaemonError::Operation(String::from("sync room is not configured")))?;
        Ok(sync.room().document_text(document_id)?)
    }

    /// Installs a signed E0 contact plan into the DTN loop.
    ///
    /// # Errors
    ///
    /// Returns role, contact plan, or persistence errors.
    pub fn dtn_install_contact_plan(&mut self, plan: ContactPlan) -> Result<(), DaemonError> {
        self.require_surface(Surface::ParcelE0)?;
        let dtn = self
            .dtn
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("DTN runtime is not configured")))?;
        dtn.install_contact_plan(plan)
    }

    /// Returns the active contact plan, if any.
    ///
    /// # Errors
    ///
    /// Returns role or configuration errors.
    pub fn dtn_contact_plan(&self) -> Result<Option<&ContactPlan>, DaemonError> {
        self.require_surface(Surface::ParcelE0)?;
        let dtn = self
            .dtn
            .as_ref()
            .ok_or_else(|| DaemonError::Operation(String::from("DTN runtime is not configured")))?;
        Ok(dtn.contact_plan())
    }

    /// Enqueues a parcel into durable E0 custody.
    ///
    /// # Errors
    ///
    /// Returns role, expiry, dedupe, sequence, quota, or storage errors.
    pub fn dtn_enqueue(&mut self, parcel: Parcel, now_ms: u64) -> Result<(), DaemonError> {
        self.require_surface(Surface::ParcelE0)?;
        let dtn = self
            .dtn
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("DTN runtime is not configured")))?;
        dtn.enqueue(parcel, now_ms)
    }

    /// Builds a local E0 parcel envelope and payload.
    ///
    /// # Errors
    ///
    /// Returns role, encoding, or configuration errors.
    #[allow(
        clippy::too_many_arguments,
        reason = "management API mirrors parcel envelope fields for deterministic tests"
    )]
    pub fn dtn_build_parcel(
        &mut self,
        label: &str,
        source: Handle,
        destination: Handle,
        expiry_ms: u64,
        priority: ParcelPriority,
        custody: bool,
        payload: Vec<u8>,
    ) -> Result<Parcel, DaemonError> {
        self.require_surface(Surface::ParcelE0)?;
        let dtn = self
            .dtn
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("DTN runtime is not configured")))?;
        dtn.build_parcel(
            label,
            source,
            destination,
            expiry_ms,
            priority,
            custody,
            payload,
        )
    }

    /// Builds a local E0 parcel using the configured default message expiry.
    ///
    /// # Errors
    ///
    /// Returns role, encoding, or configuration errors.
    #[allow(
        clippy::too_many_arguments,
        reason = "management API mirrors parcel envelope fields while applying configured expiry"
    )]
    pub fn dtn_build_parcel_with_default_expiry(
        &mut self,
        label: &str,
        source: Handle,
        destination: Handle,
        now_ms: u64,
        priority: ParcelPriority,
        custody: bool,
        payload: Vec<u8>,
    ) -> Result<Parcel, DaemonError> {
        self.require_surface(Surface::ParcelE0)?;
        let dtn = self
            .dtn
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("DTN runtime is not configured")))?;
        dtn.build_parcel_with_default_expiry(
            label,
            source,
            destination,
            now_ms,
            priority,
            custody,
            payload,
        )
    }

    /// Expires due store-and-forward entries at `now_ms`.
    ///
    /// # Errors
    ///
    /// Returns role or storage errors.
    pub fn dtn_expire(&mut self, now_ms: u64) -> Result<usize, DaemonError> {
        self.require_surface(Surface::ParcelE0)?;
        let dtn = self
            .dtn
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("DTN runtime is not configured")))?;
        dtn.expire(now_ms)
    }

    /// Queues one unified cross-envelope message as E0 parcels using the
    /// configured default message expiry and custody quotas.
    ///
    /// # Errors
    ///
    /// Returns role, message, fragmentation, quota, or storage errors.
    #[allow(
        clippy::too_many_arguments,
        reason = "management API mirrors source/destination identities, handles, body, priority, and clock"
    )]
    pub fn dtn_enqueue_cross_envelope(
        &mut self,
        source: String,
        destination: String,
        source_handle: Handle,
        destination_handle: Handle,
        body: Vec<u8>,
        creation: TaiTime,
        now_ms: u64,
        priority: BundlePriority,
    ) -> Result<usize, DaemonError> {
        self.require_surface(Surface::ParcelE0)?;
        let dtn = self
            .dtn
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("DTN runtime is not configured")))?;
        dtn.enqueue_cross_envelope(
            source,
            destination,
            source_handle,
            destination_handle,
            body,
            creation,
            now_ms,
            priority,
        )
    }

    /// Receives/dequeues one due parcel for local delivery.
    ///
    /// # Errors
    ///
    /// Returns role, storage, or ledger errors.
    pub fn dtn_receive_next(&mut self, now_ms: u64) -> Result<Option<Parcel>, DaemonError> {
        self.require_surface(Surface::ParcelE0)?;
        let dtn = self
            .dtn
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("DTN runtime is not configured")))?;
        dtn.deliver_next(now_ms)
    }

    /// Runs one E0 contact-scheduled transmit pass.
    ///
    /// # Errors
    ///
    /// Returns role, contact, routing, ledger, or storage errors.
    pub fn dtn_transmit_due(
        &mut self,
        now_tai_secs: u64,
        now_ms: u64,
        max_packets: usize,
    ) -> Result<DtnTransmitReport, DaemonError> {
        self.require_surface(Surface::ParcelE0)?;
        let dtn = self
            .dtn
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("DTN runtime is not configured")))?;
        dtn.transmit_due(now_tai_secs, now_ms, max_packets)
    }

    /// Exports parcels as an encrypted/signed sneakernet bundle.
    ///
    /// # Errors
    ///
    /// Returns role, crypto, quota, or storage errors.
    pub fn dtn_export_sneakernet(
        &mut self,
        bundle_id: [u8; 16],
        parcels: &[Parcel],
        key_bytes: &[u8],
        identity: &SignatureKeyPair,
        created_at_ms: u64,
        expires_at_ms: u64,
    ) -> Result<Vec<u8>, DaemonError> {
        self.require_surface(Surface::ParcelE0)?;
        let dtn = self
            .dtn
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("DTN runtime is not configured")))?;
        dtn.export_sneakernet(
            bundle_id,
            parcels,
            key_bytes,
            identity,
            created_at_ms,
            expires_at_ms,
        )
    }

    /// Imports a stored sneakernet bundle into durable custody.
    ///
    /// # Errors
    ///
    /// Returns role, signature, expiry, crypto, dedupe, or quota errors.
    pub fn dtn_import_sneakernet(
        &mut self,
        bundle_id: &[u8; 16],
        exporter_key: &VerifyingKey,
        key_bytes: &[u8],
        now_ms: u64,
    ) -> Result<usize, DaemonError> {
        self.require_surface(Surface::ParcelE0)?;
        let dtn = self
            .dtn
            .as_mut()
            .ok_or_else(|| DaemonError::Operation(String::from("DTN runtime is not configured")))?;
        dtn.import_sneakernet(bundle_id, exporter_key, key_bytes, now_ms)
    }

    /// Decodes one hex-encoded token chain item with bounded validation.
    fn decode_hex(value: &str) -> Result<Vec<u8>, DaemonError> {
        let raw = value.trim();
        if !raw.len().is_multiple_of(2) || raw.is_empty() {
            return Err(DaemonError::Operation(String::from(
                "plugin token chain hex must be non-empty even-length hex",
            )));
        }
        let mut out = Vec::with_capacity(raw.len() / 2);
        let bytes = raw.as_bytes();
        for chunk in bytes.as_chunks::<2>().0 {
            let pair = core::str::from_utf8(chunk)
                .map_err(|_| DaemonError::Operation(String::from("invalid plugin token hex")))?;
            let byte = u8::from_str_radix(pair, 16)
                .map_err(|_| DaemonError::Operation(String::from("invalid plugin token hex")))?;
            out.push(byte);
        }
        Ok(out)
    }

    /// Decodes encoded delegation items into a validated chain.
    fn decode_token_chain(hex_chain: &[String]) -> Result<Vec<Delegation>, DaemonError> {
        let mut chain = Vec::with_capacity(hex_chain.len());
        for item in hex_chain {
            let bytes = Self::decode_hex(item)?;
            let delegation = Delegation::decode(&bytes).map_err(|error| {
                DaemonError::Operation(format!("invalid plugin delegation: {error}"))
            })?;
            chain.push(delegation);
        }
        Ok(chain)
    }

    /// Reads a persisted binary plugin token chain file.
    fn read_token_chain_file(path: &Path) -> Result<Vec<Delegation>, DaemonError> {
        let bytes = fs::read(path)
            .map_err(|_| DaemonError::Io(String::from("cannot read plugin token file")))?;
        if bytes.len() < 4 {
            return Err(DaemonError::Operation(String::from(
                "plugin token file is truncated",
            )));
        }
        let count = usize::try_from(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
            .unwrap_or(usize::MAX);
        let mut offset = 4_usize;
        let mut chain = Vec::with_capacity(count);
        for _ in 0..count {
            let end = offset.checked_add(4).ok_or_else(|| {
                DaemonError::Operation(String::from("plugin token offset overflow"))
            })?;
            let raw_len = bytes.get(offset..end).ok_or_else(|| {
                DaemonError::Operation(String::from("plugin token file truncated"))
            })?;
            let len = usize::try_from(u32::from_be_bytes([
                raw_len[0], raw_len[1], raw_len[2], raw_len[3],
            ]))
            .unwrap_or(usize::MAX);
            offset = end;
            let payload_end = offset.checked_add(len).ok_or_else(|| {
                DaemonError::Operation(String::from("plugin token length overflow"))
            })?;
            let encoded = bytes.get(offset..payload_end).ok_or_else(|| {
                DaemonError::Operation(String::from("plugin token file truncated"))
            })?;
            offset = payload_end;
            chain.push(Delegation::decode(encoded).map_err(|error| {
                DaemonError::Operation(format!("invalid plugin delegation: {error}"))
            })?);
        }
        if offset != bytes.len() {
            return Err(DaemonError::Operation(String::from(
                "plugin token file has trailing bytes",
            )));
        }
        Ok(chain)
    }

    /// Writes a binary plugin token chain file atomically.
    fn write_token_chain_file(path: &Path, chain: &[Delegation]) -> Result<(), DaemonError> {
        let count = u32::try_from(chain.len())
            .map_err(|_| DaemonError::Operation(String::from("plugin token chain too long")))?;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&count.to_be_bytes());
        for delegation in chain {
            let encoded = delegation.encode().map_err(|error| {
                DaemonError::Operation(format!("cannot encode plugin delegation: {error}"))
            })?;
            let len = u32::try_from(encoded.len())
                .map_err(|_| DaemonError::Operation(String::from("plugin delegation too large")))?;
            bytes.extend_from_slice(&len.to_be_bytes());
            bytes.extend_from_slice(&encoded);
        }
        write_private_file(path, &bytes, 0o600)
    }

    /// Installs signed plugin files under the state directory and starts the
    /// plugin after manifest, token-chain, role, and envelope verification.
    ///
    /// # Errors
    ///
    /// Returns validation, file, signature, token, lifecycle, or I/O errors.
    #[allow(
        clippy::too_many_arguments,
        reason = "plugin installation binds manifest, component, token chain, role, envelope, and authorization context"
    )]
    pub fn install_plugin_files(
        &mut self,
        manifest_path: &Path,
        wasm_path: &Path,
        token_chain_hex: &[String],
        role: NodeRole,
        envelope: Envelope,
        time: &TimeConfidence,
        revocations: &RevocationState,
    ) -> Result<String, DaemonError> {
        self.require_surface(Surface::Plugins)?;
        let manifest = SignedPluginManifest::load_file(manifest_path)
            .map_err(|error| DaemonError::Operation(error.to_string()))?;
        let delegations = Self::decode_token_chain(token_chain_hex)?;
        let token = BoundPluginToken::bind(&manifest, delegations)
            .map_err(|error| DaemonError::Operation(error.to_string()))?;
        let _verified = token
            .authorize_start(&manifest, time, revocations)
            .map_err(|error| DaemonError::Operation(error.to_string()))?;
        let plugin_id = manifest.manifest.plugin_id;
        let state_root = self.state_dir.clone();
        let (stored_manifest, stored_wasm) = if let Some(root) = &state_root {
            if plugin_id.is_empty()
                || plugin_id.len() > 128
                || plugin_id
                    .chars()
                    .any(|ch| !(ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.')))
            {
                return Err(DaemonError::Operation(String::from(
                    "plugin id cannot be used as a state directory name",
                )));
            }
            let base = root.join("plugins").join(&plugin_id);
            fs::create_dir_all(&base).map_err(|_| {
                DaemonError::Io(String::from("cannot create plugin state directory"))
            })?;
            let manifest_bytes = fs::read(manifest_path)
                .map_err(|_| DaemonError::Io(String::from("cannot read plugin manifest")))?;
            let wasm_bytes = fs::read(wasm_path)
                .map_err(|_| DaemonError::Io(String::from("cannot read plugin component")))?;
            let dest_manifest = base.join("manifest.json");
            let dest_wasm = base.join("Component.wasm");
            write_private_file(&dest_manifest, &manifest_bytes, 0o600)?;
            write_private_file(&dest_wasm, &wasm_bytes, 0o600)?;
            Self::write_token_chain_file(&base.join("token.bin"), token.chain())?;
            (dest_manifest, dest_wasm)
        } else {
            (manifest_path.to_path_buf(), wasm_path.to_path_buf())
        };
        let loaded =
            match self.load_plugin_files(&stored_manifest, &stored_wasm, token, role, envelope) {
                Ok(id) => id,
                Err(error) => {
                    if let Some(root) = &state_root {
                        let _removed = fs::remove_dir_all(root.join("plugins").join(&plugin_id));
                    }
                    return Err(error);
                }
            };
        if let Err(error) = self.start_plugin(&loaded, role, envelope, time, revocations) {
            if let Some(root) = &state_root {
                let _removed = fs::remove_dir_all(root.join("plugins").join(&plugin_id));
            }
            return Err(DaemonError::Operation(error.to_string()));
        }
        Ok(loaded)
    }

    /// Reloads and starts every persisted installed plugin under the state dir.
    ///
    /// # Errors
    ///
    /// Returns role or state-directory errors. Invalid individual installs are
    /// skipped and reported in the returned plugin ids.
    pub fn load_installed_plugins(
        &mut self,
        role: NodeRole,
        envelope: Envelope,
        time: &TimeConfidence,
        revocations: &RevocationState,
    ) -> Result<(usize, Vec<String>), DaemonError> {
        self.require_surface(Surface::Plugins)?;
        let Some(root) = self.state_dir.clone() else {
            return Ok((0, Vec::new()));
        };
        let plugins_root = root.join("plugins");
        let Ok(entries) = fs::read_dir(&plugins_root) else {
            return Ok((0, Vec::new()));
        };
        let mut dirs: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        dirs.sort();
        let mut loaded = 0_usize;
        let mut skipped = Vec::new();
        for dir in dirs {
            let plugin_label = dir.file_name().map_or_else(
                || String::from("unknown"),
                |name| name.to_string_lossy().into_owned(),
            );
            let manifest_path = dir.join("manifest.json");
            let wasm_path = dir.join("Component.wasm");
            let token_path = dir.join("token.bin");
            let Ok(manifest) = SignedPluginManifest::load_file(&manifest_path) else {
                skipped.push(plugin_label);
                continue;
            };
            let Ok(delegations) = Self::read_token_chain_file(&token_path) else {
                skipped.push(plugin_label);
                continue;
            };
            let Ok(token) = BoundPluginToken::bind(&manifest, delegations) else {
                skipped.push(plugin_label);
                continue;
            };
            let Ok(plugin_id) =
                self.load_plugin_files(&manifest_path, &wasm_path, token, role, envelope)
            else {
                skipped.push(plugin_label);
                continue;
            };
            if self
                .start_plugin(&plugin_id, role, envelope, time, revocations)
                .is_ok()
            {
                loaded = loaded.saturating_add(1);
            } else {
                skipped.push(plugin_id);
            }
        }
        Ok((loaded, skipped))
    }

    /// Returns health/status rows for all loaded plugins.
    ///
    /// # Errors
    ///
    /// Returns role errors when the plugin surface is unavailable.
    pub fn installed_plugin_health(&self) -> Result<Vec<PluginHealth>, DaemonError> {
        self.profile.authorize_surface(Surface::Plugins)?;
        Ok(self.plugin_views())
    }

    /// Loads a signed plugin manifest and wasm component from files.
    ///
    /// # Errors
    ///
    /// Returns role, envelope, file, signature, token, or lifecycle errors.
    pub fn load_plugin_files(
        &mut self,
        manifest_path: &Path,
        wasm_path: &Path,
        token: BoundPluginToken,
        role: NodeRole,
        envelope: Envelope,
    ) -> Result<String, DaemonError> {
        self.require_surface(Surface::Plugins)?;
        let plugins = self.plugins.as_mut().ok_or_else(|| {
            DaemonError::Operation(String::from("plugin supervisor is not configured"))
        })?;
        Ok(plugins.load_files(manifest_path, wasm_path, token, plugin_role(role), envelope)?)
    }

    /// Starts a loaded plugin under role/envelope/token policy.
    ///
    /// # Errors
    ///
    /// Returns role, token, wasm, or lifecycle errors.
    pub fn start_plugin(
        &mut self,
        plugin_id: &str,
        role: NodeRole,
        envelope: Envelope,
        time: &TimeConfidence,
        revocations: &RevocationState,
    ) -> Result<(), DaemonError> {
        self.require_surface(Surface::Plugins)?;
        let plugins = self.plugins.as_mut().ok_or_else(|| {
            DaemonError::Operation(String::from("plugin supervisor is not configured"))
        })?;
        Ok(plugins.start(plugin_id, plugin_role(role), envelope, time, revocations)?)
    }

    /// Calls a running plugin's typed manifest world entry.
    ///
    /// # Errors
    ///
    /// Returns role, lifecycle, fuel, or guest errors.
    pub fn call_plugin_entry(
        &mut self,
        plugin_id: &str,
        request: &str,
        time: &TimeConfidence,
        revocations: &RevocationState,
    ) -> Result<Result<String, String>, DaemonError> {
        self.require_surface(Surface::Plugins)?;
        let plugins = self.plugins.as_mut().ok_or_else(|| {
            DaemonError::Operation(String::from("plugin supervisor is not configured"))
        })?;
        Ok(plugins.call_entry(plugin_id, request, time, revocations)?)
    }

    /// Returns health for a managed plugin.
    ///
    /// # Errors
    ///
    /// Returns role errors.
    pub fn plugin_health(&self, plugin_id: &str) -> Result<Option<PluginHealth>, DaemonError> {
        self.require_surface(Surface::Plugins)?;
        Ok(self
            .plugins
            .as_ref()
            .and_then(|plugins| plugins.health(plugin_id)))
    }

    /// Returns the descriptor/world list for built-in plugins (none hardcoded).
    #[must_use]
    pub const fn plugin_worlds() -> [PluginWorld; 4] {
        [
            PluginWorld::HttpService,
            PluginWorld::HttpMiddleware,
            PluginWorld::Chat,
            PluginWorld::Blobs,
        ]
    }

    /// Encodes a frame with the selected portable codec and enforces size limits.
    ///
    /// # Errors
    ///
    /// Returns role, codec, or frame-size errors.
    pub fn media_encode(
        &self,
        codec_id: &str,
        plaintext: &[u8],
        max_output: usize,
    ) -> Result<Vec<u8>, DaemonError> {
        self.require_surface(Surface::Media)?;
        let mut codec = PortableCodec::from_id(codec_id)?;
        Ok(codec.encode(plaintext, max_output)?)
    }

    /// Decodes and authenticates a portable codec frame.
    ///
    /// # Errors
    ///
    /// Returns role, codec, tamper, or size errors.
    pub fn media_decode(
        &self,
        codec_id: &str,
        payload: &[u8],
        max_output: usize,
    ) -> Result<Vec<u8>, DaemonError> {
        self.require_surface(Surface::Media)?;
        let mut codec = PortableCodec::from_id(codec_id)?;
        Ok(codec.decode(payload, max_output)?)
    }

    /// Computes a MOS/quality estimate from a voice quality sample.
    ///
    /// # Errors
    ///
    /// Returns role errors.
    pub fn media_quality_estimate(
        &self,
        sample: VoiceQualitySample,
    ) -> Result<VoiceQualityEstimate, DaemonError> {
        self.require_surface(Surface::Media)?;
        Ok(sample.estimate_mos())
    }

    /// Binds a loopback HTTP/3 gateway endpoint with a freshly generated
    /// self-signed TLS certificate, storing DER material under `state_dir`.
    ///
    /// # Errors
    ///
    /// Returns role, TLS, state-dir, port, or bind errors.
    pub fn bind_gateway(&mut self, port: u16) -> Result<SocketAddr, DaemonError> {
        self.require_surface(Surface::SiteBackend)?;
        if self.workload_stopped(WORKLOAD_SITE_GATEWAY) {
            return Err(gating::stopped_error(WORKLOAD_SITE_GATEWAY));
        }
        if self.gateway.is_some() {
            return Err(DaemonError::Operation(String::from(
                "gateway already bound",
            )));
        }
        let config = net_web::GatewayConfig::local_loopback(port)?;
        let certified = rcgen::generate_simple_self_signed(vec![String::from("localhost")])
            .map_err(|_| {
                DaemonError::Operation(String::from("gateway certificate generation failed"))
            })?;
        let cert_der = certified.cert.der().to_vec();
        let key_der = certified.signing_key.serialize_der();
        if let Some(dir) = &self.state_dir {
            let gw_dir = dir.join("workloads").join("gateway");
            fs::create_dir_all(&gw_dir)
                .map_err(|_| DaemonError::Io(String::from("cannot create gateway state dir")))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&gw_dir, fs::Permissions::from_mode(0o700)).map_err(|_| {
                    DaemonError::Io(String::from("cannot secure gateway state dir"))
                })?;
            }
            write_private_file(&gw_dir.join("cert.der"), &cert_der, 0o600)?;
            write_private_file(&gw_dir.join("key.der"), &key_der, 0o600)?;
        }
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_io()
            .enable_time()
            .build()
            .map_err(|_| DaemonError::Io(String::from("cannot create gateway runtime")))?;
        let gateway = {
            let _guard = runtime.enter();
            net_web::Http3Gateway::bind(config, vec![cert_der], key_der)?
        };
        let addr = gateway.local_addr();
        self.gateway = Some(Arc::new(gateway));
        self.gateway_runtime = Some(runtime);
        Ok(addr)
    }

    /// Spawns the gateway accept/serve loop and HTTP/3 service handler on the
    /// gateway runtime. Call after [`Self::bind_gateway`].
    ///
    /// # Errors
    ///
    /// Returns configuration errors if no gateway/runtime is bound.
    pub fn serve_gateway(
        &mut self,
        shared: &Arc<std::sync::Mutex<Self>>,
    ) -> Result<(), DaemonError> {
        let gateway = Arc::clone(
            self.gateway
                .as_ref()
                .ok_or_else(|| DaemonError::Operation(String::from("gateway is not bound")))?,
        );
        let runtime = self
            .gateway_runtime
            .as_ref()
            .ok_or_else(|| DaemonError::Operation(String::from("gateway runtime unavailable")))?;
        let handler = Arc::new(ServiceGatewayHandler::new(shared));
        let _task = runtime.spawn(async move {
            let _result = gateway.serve_forever(handler).await;
        });
        Ok(())
    }

    /// Returns the bound gateway address, if any.
    #[must_use]
    pub fn gateway_addr(&self) -> Option<SocketAddr> {
        self.gateway.as_ref().map(|gateway| gateway.local_addr())
    }

    /// Returns a reference to the bound gateway endpoint.
    #[must_use]
    pub fn gateway(&self) -> Option<&net_web::Http3Gateway> {
        self.gateway.as_deref()
    }

    /// Stops the bound gateway and clears volatile service state while
    /// preserving durable identity, ledger, custody, and sync files.
    pub fn emergency_stop(&mut self) {
        self.remember_gateway();
        if let Some(gateway) = self.gateway.take() {
            gateway.close(0, b"emergency-stop");
        }
        self.gateway_runtime = None;
        if let Some(dtn) = self.dtn.as_mut().or(self.parked.dtn.as_mut()) {
            dtn.stop_radio();
        }
    }

    /// Registers a known blob size on the plugin host authorization state (tests).
    ///
    /// # Errors
    ///
    /// Returns role errors.
    pub fn plugin_authorization_manifest(&self) -> Result<Option<&PluginSupervisor>, DaemonError> {
        self.require_surface(Surface::Plugins)?;
        Ok(self.plugins.as_ref())
    }

    /// Returns the configured blob store for direct management inspection.
    #[must_use]
    pub const fn blob_store(&self) -> Option<&BlobStore> {
        self.blobs.as_ref()
    }

    /// Returns the configured sync room for direct management inspection.
    #[must_use]
    pub const fn sync_room(&self) -> Option<&PersistentSyncRoom> {
        self.sync.as_ref()
    }

    /// Returns the configured site store for direct management inspection.
    #[must_use]
    pub const fn site_store(&self) -> Option<&DiskSiteStore> {
        self.sites.as_ref()
    }

    /// Returns the DTN runtime for direct management inspection.
    #[must_use]
    pub const fn dtn_runtime(&self) -> Option<&DtnRuntime> {
        self.dtn.as_ref()
    }

    /// Wraps this service collection for shared HTTP/3 handler use.
    #[must_use]
    pub fn shared(self) -> Arc<std::sync::Mutex<Self>> {
        Arc::new(std::sync::Mutex::new(self))
    }
}

/// HTTP/3 handler backed by shared live workload services.
#[derive(Clone)]
pub struct ServiceGatewayHandler {
    /// Weak handle to shared workload services to avoid shutdown cycles.
    services: Weak<std::sync::Mutex<WorkloadServices>>,
}

impl core::fmt::Debug for ServiceGatewayHandler {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ServiceGatewayHandler")
            .finish_non_exhaustive()
    }
}

impl ServiceGatewayHandler {
    /// Creates a handler over shared workload services.
    #[must_use]
    pub fn new(services: &Arc<std::sync::Mutex<WorkloadServices>>) -> Self {
        Self {
            services: Arc::downgrade(services),
        }
    }
}

impl net_web::HttpGatewayHandler for ServiceGatewayHandler {
    fn handle(&self, request: &GatewayRequest) -> Result<GatewayResponse, net_web::WebError> {
        let services = self
            .services
            .upgrade()
            .ok_or(net_web::WebError::Io("workload services shutting down"))?;
        let mut guard = services
            .lock()
            .map_err(|_| net_web::WebError::Io("workload service lock poisoned"))?;
        guard.serve_site_request(request).map_err(|error| {
            net_web::WebError::Io(match error {
                DaemonError::Operation(_) => "gateway service rejection",
                _ => "gateway service unavailable",
            })
        })
    }
}

#[cfg(test)]
mod radio_tests {
    #![allow(
        clippy::disallowed_methods,
        clippy::expect_used,
        clippy::field_reassign_with_default,
        clippy::missing_docs_in_private_items,
        clippy::panic,
        clippy::shadow_unrelated,
        clippy::type_complexity,
        clippy::unwrap_used,
        reason = "radio workload tests validate policy refusal and inbound parcel polling with fakes"
    )]

    use super::*;
    use core::sync::atomic::{AtomicU64, Ordering};
    use core::time::Duration;
    use net_air::RegulatoryProfile;
    use net_auth::DidKey;
    use net_crypto::identity_from_seed;
    use net_dtn::{Contact, ContactPlan, PlanProvenance, TaiTime};
    use net_policy::{PolicyBundle, SignedPolicyBundle, SpectrumPolicy};
    use std::sync::Mutex;
    use std::time::Instant;

    use crate::radio::{RadioDriver, RadioModemSettings, RadioRuntime, RadioStatus};
    use net_air_iface::DriverStatus;

    static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let seq = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "quantlinks-radio-unit-{}-{seq}-{tag}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn regulatory(max_power: i16) -> RegulatoryProfile {
        let mut bundle = PolicyBundle::default();
        bundle.bundle_id = String::from("radio-unit-spectrum");
        bundle.constraint_class = Some(String::from("constrained-field"));
        bundle.suite_floor = Some(1);
        bundle.spectrum = Some(SpectrumPolicy {
            allowed_bands: Some(vec![String::from("field-e0")]),
            max_duty_cycle_permille: Some(1_000),
            max_dwell_time_ms: Some(4_000_000),
            max_tx_power_dbm: Some(max_power),
            lbt_required: Some(false),
            max_channel_width_khz: Some(125),
        });
        let key = identity_from_seed(&[90; 32]).unwrap();
        let signed = SignedPolicyBundle::sign(bundle, &key).unwrap();
        RegulatoryProfile::from_policy(signed.bundle()).unwrap()
    }

    fn radio_config(power: i8) -> RadioConfig {
        RadioConfig {
            enabled: true,
            kind: net_config::RadioKind::Rnode,
            region_preset: None,
            device: Some(String::from("/nonexistent/quantlinks-radio")),
            baud: 115_200,
            mtu: 255,
            frequency_hz: Some(915_000_000),
            bandwidth_khz: Some(125),
            spreading_factor: Some(9),
            coding_rate: Some(5),
            tx_power_dbm: Some(power),
        }
    }

    struct FakeDriver {
        inbox: Arc<Mutex<Vec<Vec<u8>>>>,
        sent: Arc<Mutex<Vec<Vec<u8>>>>,
        fail_send: bool,
    }

    impl RadioDriver for FakeDriver {
        fn open(&mut self) -> Result<(), String> {
            Ok(())
        }

        fn configure(&mut self, _settings: &RadioModemSettings) -> Result<Option<Vec<u8>>, String> {
            Ok(Some(vec![9]))
        }

        fn send_frame(&mut self, frame: &[u8]) -> Result<(), String> {
            if self.fail_send {
                return Err(String::from("fake radio write failure"));
            }
            self.sent.lock().unwrap().push(frame.to_vec());
            Ok(())
        }

        fn recv_frame(&mut self) -> Result<Option<Vec<u8>>, String> {
            let mut guard = self.inbox.lock().unwrap();
            if guard.is_empty() {
                Ok(None)
            } else {
                Ok(Some(guard.remove(0)))
            }
        }

        fn close(&mut self) {}

        fn status(&self) -> DriverStatus {
            DriverStatus::Attached
        }
    }

    fn wait_attached(status: impl Fn() -> Option<RadioStatus>) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if status().is_some_and(|snapshot| snapshot.attached) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("fake radio did not attach");
    }

    #[test]
    fn radio_attach_enforces_spectrum_policy_and_polls_inbound_parcels() {
        let config = radio_config(14);
        let mut no_policy = DtnRuntime::open(&temp_dir("no-policy"), None).unwrap();
        assert!(matches!(
            no_policy.attach_radio(&config),
            Err(DaemonError::RegulatoryRefused(_))
        ));
        drop(no_policy);
        let mut denied = DtnRuntime::open(&temp_dir("denied"), Some(regulatory(10))).unwrap();
        assert!(matches!(
            denied.attach_radio(&config),
            Err(DaemonError::RegulatoryRefused(_))
        ));
        drop(denied);
        let mut allowed = DtnRuntime::open(&temp_dir("allowed"), Some(regulatory(20))).unwrap();
        allowed.attach_radio(&radio_config(10)).unwrap();
        assert!(allowed.radio_status().is_some());
        drop(allowed);

        let inbox = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
        let sent = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
        let inbox_clone = Arc::clone(&inbox);
        let sent_clone = Arc::clone(&sent);
        let settings = RadioModemSettings::from_config(&radio_config(10)).unwrap();
        let runtime = RadioRuntime::start_with_factory(settings, move |_settings| {
            Box::new(FakeDriver {
                inbox: inbox_clone,
                sent: sent_clone,
                fail_send: false,
            })
        })
        .unwrap();
        let mut dtn = DtnRuntime::open(&temp_dir("rx"), None).unwrap();
        let parcel = dtn
            .build_parcel(
                "radio-inbound",
                Handle::from_bytes([1; 8]),
                Handle::from_bytes([2; 8]),
                10_000_000,
                ParcelPriority::Normal,
                false,
                vec![0x5A; 64],
            )
            .unwrap();
        let encoded = parcel.encode().unwrap();
        dtn.attach_radio_runtime(runtime);
        wait_attached(|| dtn.radio_status());
        inbox.lock().unwrap().push(encoded);
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut enqueued = 0;
        while Instant::now() < deadline && enqueued == 0 {
            enqueued = dtn.poll_radio(1_000).unwrap();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(enqueued, 1);
        assert_eq!(dtn.queued_entries().unwrap(), 1);
    }
    fn test_plan() -> ContactPlan {
        let peer_key = identity_from_seed(&[60; 32]).unwrap();
        let peer = DidKey::from_verifying_key(peer_key.public_key().clone());
        let issuer = identity_from_seed(&[61; 32]).unwrap();
        ContactPlan::sign(
            &issuer,
            "radio-unit-plan",
            PlanProvenance::new("test-source", "test-authority", TaiTime::new(1)).unwrap(),
            vec![
                Contact::new(
                    peer,
                    TaiTime::new(1_000),
                    TaiTime::new(2_000),
                    1_000_000,
                    1_000_000,
                    0,
                    10,
                    1,
                    1_000,
                    0,
                )
                .unwrap(),
            ],
        )
        .unwrap()
    }

    fn fake_runtime(
        fail_send: bool,
    ) -> (
        RadioRuntime,
        Arc<Mutex<Vec<Vec<u8>>>>,
        Arc<Mutex<Vec<Vec<u8>>>>,
    ) {
        let inbox = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
        let sent = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
        let inbox_clone = Arc::clone(&inbox);
        let sent_clone = Arc::clone(&sent);
        let settings = RadioModemSettings::from_config(&radio_config(10)).unwrap();
        let runtime = RadioRuntime::start_with_factory(settings, move |_settings| {
            Box::new(FakeDriver {
                inbox: inbox_clone,
                sent: sent_clone,
                fail_send,
            })
        })
        .unwrap();
        (runtime, inbox, sent)
    }

    #[test]
    fn gated_radio_send_enforces_ledger_and_stop_coordination() {
        let mut dtn = DtnRuntime::open(&temp_dir("gated"), Some(regulatory(20))).unwrap();
        let (runtime, _inbox, sent) = fake_runtime(false);
        dtn.attach_radio_runtime(runtime);
        wait_attached(|| dtn.radio_status());
        dtn.send_radio_frame_gated(b"hello", 1_000).unwrap();
        assert_eq!(dtn.ledger_sequence(), Some(1));
        assert_eq!(sent.lock().unwrap().len(), 1);
        assert!(matches!(
            dtn.send_radio_frame_gated(&vec![0_u8; 9_000], 1_100),
            Err(DaemonError::RegulatoryRefused(_))
        ));
        dtn.stop_radio();
        assert!(dtn.radio_status().is_some_and(|status| !status.attached));
        assert!(dtn.send_radio_frame_gated(b"after-stop", 1_200).is_err());
    }

    #[test]
    fn radio_transmit_writes_frames_and_failed_write_keeps_custody() {
        let mut dtn = DtnRuntime::open(&temp_dir("tx"), Some(regulatory(20))).unwrap();
        dtn.install_contact_plan(test_plan()).unwrap();
        let (runtime, _inbox, sent) = fake_runtime(false);
        dtn.attach_radio_runtime(runtime);
        wait_attached(|| dtn.radio_status());
        let parcel = dtn
            .build_parcel(
                "radio-outbound",
                Handle::from_bytes([1; 8]),
                Handle::from_bytes([2; 8]),
                10_000_000,
                ParcelPriority::High,
                true,
                vec![0x33; 64],
            )
            .unwrap();
        let encoded = parcel.encode().unwrap();
        dtn.enqueue(parcel, 1_000).unwrap();
        let report = dtn.transmit_due(1_500, 1_100, 4).unwrap();
        assert_eq!(report.transmitted, 1);
        assert_eq!(dtn.queued_entries().unwrap(), 0);
        assert_eq!(sent.lock().unwrap().as_slice(), &[encoded]);

        let mut failing = DtnRuntime::open(&temp_dir("tx-fail"), Some(regulatory(20))).unwrap();
        failing.install_contact_plan(test_plan()).unwrap();
        let (runtime, _inbox, sent) = fake_runtime(true);
        failing.attach_radio_runtime(runtime);
        wait_attached(|| failing.radio_status());
        let parcel = failing
            .build_parcel(
                "radio-outbound-fail",
                Handle::from_bytes([1; 8]),
                Handle::from_bytes([2; 8]),
                10_000_000,
                ParcelPriority::High,
                true,
                vec![0x44; 64],
            )
            .unwrap();
        failing.enqueue(parcel, 1_000).unwrap();
        let outcome = failing.transmit_due(1_500, 1_100, 4);
        assert!(matches!(outcome, Err(DaemonError::Operation(_))));
        assert_eq!(failing.queued_entries().unwrap(), 1);
        assert!(sent.lock().unwrap().is_empty());
    }
    #[test]
    fn gated_radio_refuses_when_lbt_is_required() {
        let mut bundle = PolicyBundle::default();
        bundle.bundle_id = String::from("radio-unit-lbt");
        bundle.constraint_class = Some(String::from("constrained-field"));
        bundle.suite_floor = Some(1);
        bundle.spectrum = Some(SpectrumPolicy {
            allowed_bands: Some(vec![String::from("field-e0")]),
            max_duty_cycle_permille: Some(1_000),
            max_dwell_time_ms: Some(4_000_000),
            max_tx_power_dbm: Some(20),
            lbt_required: Some(true),
            max_channel_width_khz: Some(125),
        });
        let key = identity_from_seed(&[91; 32]).unwrap();
        let signed = SignedPolicyBundle::sign(bundle, &key).unwrap();
        let profile = RegulatoryProfile::from_policy(signed.bundle()).unwrap();
        let mut dtn = DtnRuntime::open(&temp_dir("lbt"), Some(profile)).unwrap();
        let (runtime, _inbox, sent) = fake_runtime(false);
        dtn.attach_radio_runtime(runtime);
        wait_attached(|| dtn.radio_status());
        let error = dtn.send_radio_frame_gated(b"hello", 1_000).unwrap_err();
        assert!(matches!(error, DaemonError::RegulatoryRefused(_)));
        assert!(sent.lock().unwrap().is_empty());
    }
}
