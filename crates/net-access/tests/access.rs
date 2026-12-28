// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Grant, pairing, session, and revocation tests.

#![allow(
    clippy::unwrap_used,
    clippy::assert_is_empty,
    reason = "tests use unwrap to report fixture failures"
)]

use net_access::{
    CapabilityRule, IntegrationCapability, KeyPair, PairingCeremony, PairingRequest, ResourceId,
    ResourceKind, ResourceSelector, SessionAuthority, authenticating_string,
};

fn rule(capability: IntegrationCapability, kind: ResourceKind, id: Option<&str>) -> CapabilityRule {
    let selector = id.map_or_else(
        || ResourceSelector::kind(kind),
        |value| ResourceSelector::one(kind, ResourceId::new(value).unwrap()),
    );
    CapabilityRule {
        capability,
        resources: vec![selector],
    }
}

#[test]
fn grant_authorizes_only_selected_resource_and_capability() {
    let owner = KeyPair::generate().unwrap();
    let app = KeyPair::generate().unwrap();
    let grant = net_access::Grant::issue(
        &owner,
        app.public_key(),
        vec![rule(
            IntegrationCapability::InterfaceConfigure,
            ResourceKind::Interface,
            Some("iface-1"),
        )],
        100,
        200,
    )
    .unwrap();
    let mut authority = SessionAuthority::new(owner.public_key());
    let id = authority.register_grant(grant, 110).unwrap();
    let binding = [7_u8; 48];
    let session = authority
        .open_session(&id, &app.public_key(), binding, 120, 30)
        .unwrap();
    let selected = ResourceId::new("iface-1").unwrap();
    let other = ResourceId::new("iface-2").unwrap();
    assert!(
        authority
            .authorize(
                &session.id,
                &binding,
                IntegrationCapability::InterfaceConfigure,
                ResourceKind::Interface,
                &selected,
                125,
            )
            .is_ok()
    );
    assert!(
        authority
            .authorize(
                &session.id,
                &binding,
                IntegrationCapability::InterfaceConfigure,
                ResourceKind::Interface,
                &other,
                125,
            )
            .is_err()
    );
    assert!(
        authority
            .authorize(
                &session.id,
                &binding,
                IntegrationCapability::InterfaceRead,
                ResourceKind::Interface,
                &selected,
                125,
            )
            .is_err()
    );
}

#[test]
fn sessions_are_bound_and_revocation_is_immediate() {
    let owner = KeyPair::generate().unwrap();
    let app = KeyPair::generate().unwrap();
    let grant = net_access::Grant::issue(
        &owner,
        app.public_key(),
        vec![rule(
            IntegrationCapability::NetworkObserve,
            ResourceKind::Node,
            Some("node"),
        )],
        100,
        500,
    )
    .unwrap();
    let mut authority = SessionAuthority::new(owner.public_key());
    let id = authority.register_grant(grant, 110).unwrap();
    let binding = [3_u8; 48];
    let session = authority
        .open_session(&id, &app.public_key(), binding, 120, 100)
        .unwrap();
    let node = ResourceId::new("node").unwrap();
    assert!(
        authority
            .authorize(
                &session.id,
                &[4_u8; 48],
                IntegrationCapability::NetworkObserve,
                ResourceKind::Node,
                &node,
                130,
            )
            .is_err()
    );
    authority.revoke_grant(&id).unwrap();
    assert!(
        authority
            .authorize(
                &session.id,
                &binding,
                IntegrationCapability::NetworkObserve,
                ResourceKind::Node,
                &node,
                130,
            )
            .is_err()
    );
}

#[test]
fn pairing_requires_the_same_authenticating_string_and_owner_key() {
    let owner = KeyPair::generate().unwrap();
    let app = KeyPair::generate().unwrap();
    let request = PairingRequest::new("mesh-client", app.public_key()).unwrap();
    let ceremony = PairingCeremony::begin(owner.public_key(), &request, [9_u8; 24]).unwrap();
    assert_eq!(
        ceremony.authenticating_string,
        authenticating_string(&ceremony.transcript).unwrap()
    );
    assert_eq!(ceremony.authenticating_string.len(), 6);
    let approval = ceremony
        .approve(
            &owner,
            vec![rule(
                IntegrationCapability::NetworkObserve,
                ResourceKind::Node,
                None,
            )],
            100,
            500,
        )
        .unwrap();
    assert!(approval.verify(&owner.public_key(), 150).is_ok());
    let other = KeyPair::generate().unwrap();
    assert!(approval.verify(&other.public_key(), 150).is_err());
    let mut altered = approval;
    altered.transcript.client_nonce[0] ^= 1;
    assert!(altered.verify(&owner.public_key(), 150).is_err());
}

#[test]
fn tampered_grants_fail_signature_verification() {
    let owner = KeyPair::generate().unwrap();
    let app = KeyPair::generate().unwrap();
    let mut grant = net_access::Grant::issue(
        &owner,
        app.public_key(),
        vec![rule(
            IntegrationCapability::NetworkObserve,
            ResourceKind::Node,
            None,
        )],
        100,
        500,
    )
    .unwrap();
    grant.body.expires_at = 501;
    assert!(grant.verify(&owner.public_key(), 150).is_err());
}

#[test]
fn pairing_registry_limits_pending_requests_and_approves_atomically() {
    let owner = KeyPair::generate().unwrap();
    let app = KeyPair::generate().unwrap();
    let request = PairingRequest::new("mesh-client", app.public_key()).unwrap();
    let mut registry = net_access::PairingRegistry::default();
    let pending = registry
        .submit(&owner.public_key(), &request, 100, 60)
        .unwrap();
    assert_eq!(registry.list(110).len(), 1);
    assert!(
        registry
            .submit(&owner.public_key(), &request, 110, 60)
            .is_err()
    );
    let other = KeyPair::generate().unwrap();
    assert!(
        registry
            .approve(
                &pending.id,
                &other,
                vec![rule(
                    IntegrationCapability::NetworkObserve,
                    ResourceKind::Node,
                    None,
                )],
                110,
                500,
            )
            .is_err()
    );
    assert_eq!(registry.list(110).len(), 1);
    let approval = registry
        .approve(
            &pending.id,
            &owner,
            vec![rule(
                IntegrationCapability::NetworkObserve,
                ResourceKind::Node,
                None,
            )],
            110,
            500,
        )
        .unwrap();
    assert!(approval.verify(&owner.public_key(), 120).is_ok());
    assert!(registry.list(110).is_empty());
    assert!(
        registry
            .approve(
                &pending.id,
                &owner,
                vec![rule(
                    IntegrationCapability::NetworkObserve,
                    ResourceKind::Node,
                    None,
                )],
                120,
                500,
            )
            .is_err()
    );
}

#[test]
fn expired_pairing_requests_never_issue_grants_and_denial_is_terminal() {
    let owner = KeyPair::generate().unwrap();
    let app = KeyPair::generate().unwrap();
    let request = PairingRequest::new("mesh-client", app.public_key()).unwrap();
    let mut registry = net_access::PairingRegistry::default();
    let pending = registry
        .submit(&owner.public_key(), &request, 100, 30)
        .unwrap();
    assert!(
        registry
            .approve(
                &pending.id,
                &owner,
                vec![rule(
                    IntegrationCapability::NetworkObserve,
                    ResourceKind::Node,
                    None,
                )],
                130,
                500,
            )
            .is_err()
    );
    let second = registry
        .submit(&owner.public_key(), &request, 130, 30)
        .unwrap();
    registry.deny(&second.id, 140).unwrap();
    assert!(registry.list(140).is_empty());
    assert!(registry.deny(&second.id, 140).is_err());
}

#[test]
fn remote_invitations_are_owner_signed_expiring_and_single_use() {
    let owner = KeyPair::generate().unwrap();
    let invitation =
        net_access::PairingInvitation::issue(&owner, "quic://node.example:7443", 100, 60).unwrap();
    invitation.verify(&owner.public_key(), 110).unwrap();
    let mut admissions = net_access::InvitationAdmissions::default();
    admissions
        .accept(&invitation, &owner.public_key(), 110)
        .unwrap();
    assert!(
        admissions
            .accept(&invitation, &owner.public_key(), 111)
            .is_err()
    );
    assert!(invitation.verify(&owner.public_key(), 160).is_err());
    let mut altered = invitation;
    altered.endpoint.push_str("/evil");
    assert!(altered.verify(&owner.public_key(), 120).is_err());
}
