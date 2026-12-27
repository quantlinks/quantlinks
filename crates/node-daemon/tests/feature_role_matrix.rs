// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Feature acceptance coverage for the node role and workload matrix.
#![allow(
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "integration test asserts every node role key and refused surface"
)]

use node_daemon::{NodeRole, ensure_workload_allowed, workload_ids_for_role};

const EXPECTED_ROLES: [&str; 5] = [
    "desktop",
    "headless-relay",
    "field-relay",
    "appliance",
    "ci",
];

#[test]
fn every_node_role_key_matches_workload_matrix_and_refused_surfaces() {
    let keys: Vec<&str> = NodeRole::all().iter().map(|role| role.key()).collect();
    assert_eq!(keys, EXPECTED_ROLES);
    for role in NodeRole::all() {
        assert!(
            !role.profile().surfaces().is_empty(),
            "role {} has no surfaces",
            role.key()
        );
        assert!(
            !workload_ids_for_role(role).is_empty(),
            "role {} has no workloads",
            role.key()
        );
    }
    assert_eq!(
        workload_ids_for_role(NodeRole::FieldRelay),
        vec!["control-plane", "dtn-custody"]
    );
    assert!(ensure_workload_allowed(NodeRole::FieldRelay, "plugin-host").is_err());
    assert!(ensure_workload_allowed(NodeRole::FieldRelay, "site-gateway").is_err());
    assert!(ensure_workload_allowed(NodeRole::FieldRelay, "media-engine").is_err());
    assert!(ensure_workload_allowed(NodeRole::Desktop, "plugin-host").is_ok());
}
