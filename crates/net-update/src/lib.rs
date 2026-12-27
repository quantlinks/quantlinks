// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-update`: signed release manifests with ML-DSA-87 and LMS/XMSS release
//! signatures, anti-rollback counters outside the installation, delta
//! verification, A/B slots with health-gated rollback, SBOM hooks, and an
//! offline/HSM signing interface.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::indexing_slicing,
    clippy::missing_errors_doc,
    clippy::missing_docs_in_private_items,
    reason = "items are grouped by update role; counters/digests use saturating arithmetic and public result APIs use typed UpdateError"
)]

extern crate alloc;

pub mod counter;
pub mod engine;
pub mod error;
pub mod manifest;
pub mod offline;
pub mod remote;
pub mod sbom;
pub mod signature;
pub mod slots;

pub use counter::{
    CounterStore, FileCounterStore, MemoryCounterStore, SignedCounter, issue_signed_counter,
    verify_signed_counter,
};
pub use engine::{ApplyOutcome, UpdateAction, UpdateDiff, UpdateEngine, UpdatePlan};
pub use error::UpdateError;
pub use manifest::{
    DIGEST_LEN, DeltaDescriptor, RELEASE_MANIFEST_VERSION, ReleaseManifest, ReleaseTrustRoot,
    SignedReleaseManifest, StatefulSignature, UpdateChannel, sign_manifest_ml_dsa,
    verify_signed_manifest,
};
pub use offline::{OfflineManifestSigner, sign_manifest_offline};
pub use remote::{MAX_REMOTE_HEADER_BYTES, fetch_http_url, fetch_release_files};
pub use sbom::{
    CYCLONEDX_SPEC_VERSION, SbomComponent, SbomDocument, SbomHook, SbomLicense, SbomMetadata,
    Sha384SbomHook, verify_sbom_attachment,
};
pub use signature::{
    StatefulScheme, verify_lms_signature, verify_stateful_signature, verify_xmss_signature,
};
pub use slots::{
    FileArtifactHealthProbe, FileSlotManager, HealthProbe, InstalledRelease, MockHealthProbe,
    MockSlotManager, SlotId, SlotManager,
};
