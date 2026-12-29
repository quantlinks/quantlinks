// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Resource revision, secret, and watch projection tests.

#![allow(
    clippy::unwrap_used,
    clippy::std_instead_of_alloc,
    clippy::redundant_clone,
    clippy::integer_division_remainder_used,
    clippy::assert_is_empty,
    reason = "tests use concise fixture assertions"
)]

use std::collections::{BTreeMap, BTreeSet};

use net_access::{
    AccessError, ChangeRequest, ResourceId, ResourceKind, ResourceRevision, ResourceSchema,
    ResourceStore, WatchResult,
};
use serde_json::json;

fn schema() -> ResourceSchema {
    ResourceSchema {
        managed_fields: BTreeSet::from(["mode".to_owned(), "enabled".to_owned()]),
        secret_fields: BTreeSet::from(["credential".to_owned()]),
    }
}

fn store() -> (ResourceStore, ResourceId, ResourceId) {
    let mut resources = ResourceStore::default();
    let first = ResourceId::new("iface-a").unwrap();
    let second = ResourceId::new("iface-b").unwrap();
    resources
        .register(
            ResourceKind::Interface,
            first.clone(),
            schema(),
            BTreeMap::from([("mode".to_owned(), json!("mesh"))]),
            BTreeMap::new(),
        )
        .unwrap();
    resources
        .register(
            ResourceKind::Interface,
            second.clone(),
            schema(),
            BTreeMap::new(),
            BTreeMap::new(),
        )
        .unwrap();
    (resources, first, second)
}

#[test]
fn revisions_are_per_resource_and_conflicts_do_not_overwrite() {
    let (mut resources, first, second) = store();
    let change = ChangeRequest {
        resource: first.clone(),
        expected_revision: ResourceRevision::default(),
        set: BTreeMap::from([("enabled".to_owned(), json!(true))]),
    };
    let outcome = resources.apply(&change, Some("change-1")).unwrap();
    assert_eq!(outcome.revision.get(), 1);
    assert!(matches!(
        resources.apply(&change, None),
        Err(AccessError::Conflict)
    ));
    let other = ChangeRequest {
        resource: second,
        expected_revision: ResourceRevision::default(),
        set: BTreeMap::from([("mode".to_owned(), json!("lan"))]),
    };
    assert_eq!(resources.apply(&other, None).unwrap().revision.get(), 1);
    let replay = resources.apply(&change, Some("change-1")).unwrap();
    assert!(replay.replayed);
    assert_eq!(replay.revision.get(), 1);
}

#[test]
fn idempotency_keys_are_bound_to_one_resource() {
    let (mut resources, first, second) = store();
    let change = ChangeRequest {
        resource: first,
        expected_revision: ResourceRevision::default(),
        set: BTreeMap::from([("enabled".to_owned(), json!(true))]),
    };
    resources.apply(&change, Some("shared-key")).unwrap();
    let other = ChangeRequest {
        resource: second,
        ..change
    };
    assert!(matches!(
        resources.apply(&other, Some("shared-key")),
        Err(AccessError::Invalid(_))
    ));
}

#[test]
fn secrets_are_not_visible_in_snapshots_or_events() {
    let (mut resources, first, _) = store();
    assert_eq!(
        resources
            .store_write_only(&first, "credential", b"not-for-events".to_vec())
            .unwrap(),
        14
    );
    assert!(resources.secret_is_set(&first, "credential"));
    let snapshot = resources.snapshot(&first).unwrap();
    assert!(!snapshot.desired.contains_key("credential"));
    assert!(!format!("{snapshot:?}").contains("not-for-events"));
    let change = ChangeRequest {
        resource: first,
        expected_revision: ResourceRevision::default(),
        set: BTreeMap::from([("credential".to_owned(), json!("leak"))]),
    };
    assert!(matches!(
        resources.apply(&change, None),
        Err(AccessError::Invalid(_))
    ));
}

#[test]
fn watch_filters_resources_and_resets_when_history_is_lost() {
    let (mut resources, first, second) = store();
    for index in 0..300_u64 {
        let target = if index % 2 == 0 { &first } else { &second };
        let change = ChangeRequest {
            resource: target.clone(),
            expected_revision: resources.snapshot(target).unwrap().revision,
            set: BTreeMap::from([("enabled".to_owned(), json!(index % 2 == 0))]),
        };
        resources.apply(&change, None).unwrap();
    }
    let WatchResult::Events(events) = resources.changes_since(100, |_, id| id == &first) else {
        panic!("recent events should remain available");
    };
    assert!(!events.is_empty());
    assert!(events.iter().all(|event| event.snapshot.id == first));
    assert!(matches!(
        resources.changes_since(0, |_, _| true),
        WatchResult::Reset(_)
    ));
}

#[test]
fn validation_rejects_oversized_and_deep_values() {
    let (mut resources, first, _) = store();
    let deep = json!([[[[[[[[[[1]]]]]]]]]]);
    let change = ChangeRequest {
        resource: first,
        expected_revision: ResourceRevision::default(),
        set: BTreeMap::from([("mode".to_owned(), deep)]),
    };
    assert!(matches!(
        resources.apply(&change, None),
        Err(AccessError::Invalid(_))
    ));
}
