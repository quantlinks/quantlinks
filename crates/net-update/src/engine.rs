//! Update planning, verification, A/B slot activation, health rollback, and
//! anti-rollback counter persistence.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use net_crypto::SignatureKeyPair;
use serde::{Deserialize, Serialize};

use crate::counter::{CounterStore, issue_signed_counter, verify_signed_counter};
use crate::error::UpdateError;
use crate::manifest::{
    ReleaseManifest, ReleaseTrustRoot, SignedReleaseManifest, UpdateChannel, verify_signed_manifest,
};
use crate::slots::{HealthProbe, InstalledRelease, SlotId, SlotManager};

/// Update application mode (full artifact or delta payload).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateAction {
    /// Full release artifact.
    Full,
    /// Delta against the active full release.
    Delta,
}

/// One old/new change in an update plan diff.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateDiff {
    /// Changed field name.
    pub field: String,
    /// Previous value.
    pub previous: String,
    /// Proposed value.
    pub next: String,
}

/// Verified plan/diff produced before applying an update.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdatePlan {
    /// Proposed manifest release id.
    pub release_id: String,
    /// Proposed channel.
    pub channel: UpdateChannel,
    /// Proposed monotonic counter.
    pub proposed_counter: u64,
    /// Stored monotonic counter prior to this update.
    pub stored_counter: u64,
    /// Full or delta update action.
    pub action: UpdateAction,
    /// Currently active release when planning.
    pub current_release: Option<InstalledRelease>,
    /// Control-plane diff entries.
    pub diff: Vec<UpdateDiff>,
    /// Whether a post-activation health check is mandatory.
    pub health_check_required: bool,
}

/// Result of applying a verified update.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyOutcome {
    /// New slot activated and passed health checks.
    Activated {
        /// Newly active slot.
        slot: SlotId,
        /// Installed release metadata in that slot.
        release: InstalledRelease,
        /// Previous active release, if any.
        previous: Option<InstalledRelease>,
    },
    /// Health check failed; previous slot was restored without operator action.
    RolledBack {
        /// Slot that failed health checks.
        failed_slot: SlotId,
        /// Restored active release.
        restored: Option<InstalledRelease>,
        /// Failure cause.
        cause: String,
    },
}

/// Update engine owning trust root, slots, health probe, and signed counter store.
pub struct UpdateEngine {
    /// Pinned release verification keys.
    trust_root: ReleaseTrustRoot,
    /// Policy-allowed release channel.
    allowed_channel: UpdateChannel,
    /// A/B slot manager.
    slots: Box<dyn SlotManager>,
    /// Post-update health probe.
    health: Box<dyn HealthProbe>,
    /// Signed monotonic counter store outside the installation.
    counter_store: Box<dyn CounterStore>,
    /// Node/local key that signs persisted counter records.
    state_key: SignatureKeyPair,
}

impl core::fmt::Debug for UpdateEngine {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("UpdateEngine")
            .field("trust_root", &self.trust_root)
            .field("allowed_channel", &self.allowed_channel)
            .finish_non_exhaustive()
    }
}

impl UpdateEngine {
    /// Creates an update engine.
    #[must_use]
    pub fn new(
        trust_root: ReleaseTrustRoot,
        allowed_channel: UpdateChannel,
        slots: Box<dyn SlotManager>,
        health: Box<dyn HealthProbe>,
        counter_store: Box<dyn CounterStore>,
        state_key: SignatureKeyPair,
    ) -> Self {
        Self {
            trust_root,
            allowed_channel,
            slots,
            health,
            counter_store,
            state_key,
        }
    }

    /// Returns the pinned trust root.
    #[must_use]
    pub const fn trust_root(&self) -> &ReleaseTrustRoot {
        &self.trust_root
    }

    /// Returns the policy-allowed channel.
    #[must_use]
    pub const fn allowed_channel(&self) -> UpdateChannel {
        self.allowed_channel
    }

    /// Returns the active release metadata without modifying slots.
    ///
    /// # Errors
    ///
    /// Returns slot-state errors.
    pub fn active_release(&self) -> Result<Option<InstalledRelease>, UpdateError> {
        self.slots.active_release()
    }

    /// Loads and verifies the persisted monotonic counter (0 when absent).
    ///
    /// # Errors
    ///
    /// Returns counter-store or signature verification errors.
    pub fn stored_counter(&self) -> Result<u64, UpdateError> {
        let Some(record) = self.counter_store.load()? else {
            return Ok(0);
        };
        verify_signed_counter(self.state_key.public_key(), &record)?;
        Ok(record.counter)
    }

    /// Verifies a manifest and produces a control-plane plan/diff without
    /// modifying slots or the counter.
    ///
    /// # Errors
    ///
    /// Returns signature, channel, rollback/replay, delta, counter-store, or
    /// slot errors.
    pub fn plan(&self, signed: &SignedReleaseManifest) -> Result<UpdatePlan, UpdateError> {
        verify_signed_manifest(signed, &self.trust_root)?;
        let manifest = &signed.manifest;
        if manifest.channel != self.allowed_channel {
            return Err(UpdateError::ChannelRejected(
                manifest.channel.as_str().to_string(),
            ));
        }
        let stored_counter = self.stored_counter()?;
        if manifest.counter <= stored_counter {
            return Err(UpdateError::RollbackRejected {
                proposed: manifest.counter,
                stored: stored_counter,
            });
        }
        let current_release = self.slots.active_release()?;
        let action = if let Some(delta) = &manifest.delta {
            let Some(active) = &current_release else {
                return Err(UpdateError::DeltaMismatch(String::from(
                    "delta update requires an active full release",
                )));
            };
            if active.full_release_hash != delta.base_full_release_hash {
                return Err(UpdateError::DeltaMismatch(String::from(
                    "delta base hash does not match active release",
                )));
            }
            if delta.target_full_release_hash != manifest.full_release_hash {
                return Err(UpdateError::DeltaMismatch(String::from(
                    "delta target hash does not match manifest full-release hash",
                )));
            }
            UpdateAction::Delta
        } else {
            UpdateAction::Full
        };
        let mut diff = Vec::new();
        if let Some(active) = &current_release {
            if active.release_id != manifest.release_id {
                diff.push(UpdateDiff {
                    field: String::from("release_id"),
                    previous: active.release_id.clone(),
                    next: manifest.release_id.clone(),
                });
            }
            if active.counter != manifest.counter {
                diff.push(UpdateDiff {
                    field: String::from("counter"),
                    previous: active.counter.to_string(),
                    next: manifest.counter.to_string(),
                });
            }
            let previous_hash = hex_encode(&active.full_release_hash);
            let next_hash = hex_encode(&manifest.full_release_hash);
            if previous_hash != next_hash {
                diff.push(UpdateDiff {
                    field: String::from("full_release_hash"),
                    previous: previous_hash,
                    next: next_hash,
                });
            }
        } else {
            diff.push(UpdateDiff {
                field: String::from("release_id"),
                previous: String::from("<none>"),
                next: manifest.release_id.clone(),
            });
            diff.push(UpdateDiff {
                field: String::from("counter"),
                previous: String::from("0"),
                next: manifest.counter.to_string(),
            });
        }
        Ok(UpdatePlan {
            release_id: manifest.release_id.clone(),
            channel: manifest.channel,
            proposed_counter: manifest.counter,
            stored_counter,
            action,
            current_release,
            diff,
            health_check_required: true,
        })
    }

    /// Verifies and applies an update to the inactive slot; switches active
    /// only after health checks, reverts on failure, and advances the signed
    /// counter only after a healthy activation.
    ///
    /// # Errors
    ///
    /// Returns verification, artifact/delta mismatch, slot, counter-store, or
    /// counter-signing errors.
    pub fn apply(
        &mut self,
        signed: &SignedReleaseManifest,
        artifact: &[u8],
    ) -> Result<ApplyOutcome, UpdateError> {
        let plan = self.plan(signed)?;
        let manifest = &signed.manifest;
        verify_artifact(manifest, artifact)?;
        let new_slot = self.slots.write_inactive(manifest, artifact)?;
        if plan
            .current_release
            .as_ref()
            .is_some_and(|active| active.slot == new_slot)
        {
            return Err(UpdateError::Slot(String::from(
                "inactive slot write targeted the active slot",
            )));
        }
        self.slots.activate(new_slot, manifest)?;
        let health_result = self.health.check(new_slot, manifest);
        match health_result {
            Ok(true) => {}
            Ok(false) => {
                self.slots.rollback()?;
                return Ok(ApplyOutcome::RolledBack {
                    failed_slot: new_slot,
                    restored: self.slots.active_release()?,
                    cause: String::from("post-update health probe returned unhealthy"),
                });
            }
            Err(error) => {
                self.slots.rollback()?;
                return Ok(ApplyOutcome::RolledBack {
                    failed_slot: new_slot,
                    restored: self.slots.active_release()?,
                    cause: error.to_string(),
                });
            }
        }
        let signed_counter = issue_signed_counter(&self.state_key, manifest.counter)?;
        if let Err(error) = self.counter_store.store(&signed_counter) {
            let _rollback = self.slots.rollback();
            return Err(error);
        }
        let release = self.slots.active_release()?.ok_or_else(|| {
            UpdateError::Slot(String::from("active slot missing after activation"))
        })?;
        Ok(ApplyOutcome::Activated {
            slot: new_slot,
            release,
            previous: plan.current_release,
        })
    }
}

/// Verifies artifact bytes against full or delta digests.
fn verify_artifact(manifest: &ReleaseManifest, artifact: &[u8]) -> Result<(), UpdateError> {
    let digest = net_crypto::hash::sha384(artifact)
        .map_err(|_error| UpdateError::ArtifactMismatch(String::from("artifact digest failed")))?;
    if let Some(delta) = &manifest.delta {
        if digest.as_slice() != delta.delta_sha384.as_slice() {
            return Err(UpdateError::ArtifactMismatch(String::from(
                "delta payload digest does not match manifest delta_sha384",
            )));
        }
        if manifest.artifact_sha384 != delta.delta_sha384 {
            return Err(UpdateError::DeltaMismatch(String::from(
                "manifest artifact digest must match delta digest for delta updates",
            )));
        }
        Ok(())
    } else if digest.as_slice() != manifest.artifact_sha384.as_slice() {
        Err(UpdateError::ArtifactMismatch(String::from(
            "artifact digest does not match manifest artifact_sha384",
        )))
    } else {
        Ok(())
    }
}

/// Encodes bytes as lowercase hex.
fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let high = usize::from(*byte >> 4);
        let low = usize::from(*byte & 0x0f);
        if let (Some(h), Some(l)) = (HEX.get(high), HEX.get(low)) {
            out.push(char::from(*h));
            out.push(char::from(*l));
        }
    }
    out
}
