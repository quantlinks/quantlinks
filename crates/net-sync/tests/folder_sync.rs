// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Folder replication tests: paths, causality, and conflict policies.
#![allow(
    clippy::shadow_unrelated,
    clippy::shadow_reuse,
    clippy::unwrap_used,
    clippy::missing_docs_in_private_items,
    clippy::many_single_char_names,
    reason = "integration tests assert fixed replication fixtures"
)]

use net_sync::folder::{
    Clock, ConflictPolicy, Decision, MAX_COUNTER, MAX_DOCUMENT_BYTES, Order, Revision,
    conflict_copy_path, decide, paths_collide, validate_path,
};

const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn rev(clock: Clock, author: &str, body: &[u8]) -> Revision {
    Revision::new("notes/a.txt", clock, author, Some(body), 1).unwrap()
}

#[test]
fn paths_stay_inside_the_folder() {
    for good in ["a", "notes/todo.md", "Ünïcode file.txt", "a/b/c/d/e/f/g/h"] {
        validate_path(good).unwrap();
    }
    let long = "x".repeat(300);
    for bad in [
        "",
        "/etc/passwd",
        "../x",
        "a/../b",
        "a//b",
        "a/",
        "./a",
        ".git/config",
        "a\\b",
        "C:/x",
        "a:stream",
        "con",
        "NUL.txt",
        "com1.log",
        "trail.",
        "trail ",
        "a\0b",
        "x\u{202e}txt",
        "run.desktop",
        "s.lnk",
        "a/b/c/d/e/f/g/h/i",
        long.as_str(),
    ] {
        assert!(validate_path(bad).is_err(), "{bad:?}");
    }
    assert!(paths_collide("A.txt", "a.txt"));
    assert!(paths_collide("a", "a/b"));
    assert!(!paths_collide("a", "ab"));
    assert_eq!(
        conflict_copy_path("d/n.md", "0123456789").unwrap(),
        "d/n (conflict 01234567).md"
    );
}

#[test]
fn policies_settle_only_at_the_arbiter() {
    let base = rev(Clock::default().next(A).unwrap(), A, b"base");
    let left = rev(base.clock.next(A).unwrap(), A, b"left");
    let right = rev(base.clock.next(B).unwrap(), B, b"right");
    assert_eq!(left.clock.compare(&right.clock), Order::Concurrent);
    assert_eq!(
        decide(None, &base, ConflictPolicy::Prompt, false),
        Decision::Adopt
    );
    assert_eq!(
        decide(Some(&base), &left, ConflictPolicy::Prompt, false),
        Decision::Adopt
    );
    assert_eq!(
        decide(Some(&left), &base, ConflictPolicy::Prompt, true),
        Decision::Ignore
    );
    assert_eq!(
        decide(Some(&left), &left, ConflictPolicy::Prompt, true),
        Decision::Ignore
    );
    for (policy, expected) in [
        (ConflictPolicy::Prompt, Decision::Hold),
        (ConflictPolicy::PreferLocal, Decision::KeepHeld),
        (ConflictPolicy::PreferRemote, Decision::TakeIncoming),
    ] {
        assert_eq!(ConflictPolicy::parse(policy.name()).unwrap(), policy);
        assert_eq!(decide(Some(&left), &right, policy, true), expected);
        assert_eq!(decide(Some(&left), &right, policy, false), Decision::Hold);
    }
    let same = rev(right.clock.clone(), B, b"left");
    assert_eq!(
        decide(Some(&left), &same, ConflictPolicy::Prompt, true),
        Decision::Merge
    );
    let settled = right.settle(&left, A, 2).unwrap();
    assert_eq!(settled.clock.compare(&left.clock), Order::Newer);
    assert_eq!(settled.clock.compare(&right.clock), Order::Newer);
    assert_ne!(settled.id().unwrap(), right.id().unwrap());
}

#[test]
fn revisions_are_bounded_and_verified() {
    let good = rev(Clock::default().next(A).unwrap(), A, b"");
    good.verify(b"").unwrap();
    assert!(good.verify(b"x").is_err());
    let big = vec![0_u8; usize::try_from(MAX_DOCUMENT_BYTES).unwrap() + 1];
    assert!(Revision::new("a", good.clock.clone(), A, Some(&big), 1).is_err());
    let mut forged = good.clone();
    forged.clock.0.insert(String::from(A), MAX_COUNTER + 1);
    assert!(forged.validate().is_err());
    let mut forged = good.clone();
    forged.author = String::from(B);
    assert!(forged.validate().is_err());
    let mut forged = good;
    forged.deleted = true;
    assert!(forged.validate().is_err());
}
