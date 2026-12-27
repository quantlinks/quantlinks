// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 10 rendezvous plumbing for Profile D constrained parcel routing.
#![allow(
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    reason = "integration test asserts Profile D rendezvous policy plumbing"
)]

use net_envelope::{Envelope, RoutingProfile};
use net_overlay::{AnnounceMode, OverlayError, plan_rendezvous};

#[test]
fn profile_d_uses_constrained_discovery_without_dht_or_flooding() {
    for envelope in [Envelope::E0, Envelope::E1] {
        let plan = plan_rendezvous(envelope, RoutingProfile::ConstrainedParcel, true).unwrap();
        assert!(!plan.dht_enabled);
        assert!(!plan.dht_persistence);
        assert!(!plan.targeted_dht);
        assert!(!plan.lan_multicast);
        assert!(!plan.lan_ibss);
        assert!(!plan.relay_fallback);
        assert!(matches!(
            plan.authorize_announce(AnnounceMode::TargetedDht),
            Err(OverlayError::DhtCutoff(_))
        ));
        assert!(matches!(
            plan.authorize_announce(AnnounceMode::FlatGlobalFlood),
            Err(OverlayError::PolicyRejected(_))
        ));
        assert!(matches!(
            plan.authorize_announce(AnnounceMode::LanMulticast),
            Err(OverlayError::PolicyRejected(_))
        ));
    }
    for envelope in [Envelope::E2, Envelope::E3] {
        assert!(matches!(
            plan_rendezvous(envelope, RoutingProfile::ConstrainedParcel, false),
            Err(OverlayError::PolicyRejected(_))
        ));
    }
}
