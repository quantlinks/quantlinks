// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Permission matrix, branch resolution, sync, and data-plane checks.
#![allow(
    clippy::pedantic,
    clippy::nursery,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::std_instead_of_core,
    clippy::std_instead_of_alloc,
    clippy::shadow_unrelated,
    clippy::shadow_reuse,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::panic_in_result_fn,
    clippy::wildcard_imports,
    reason = "tests assert deterministic group and tunnel behavior"
)]
use std::net::Ipv6Addr;
use std::sync::OnceLock;

use net_crypto::{SignatureKeyPair, identity_from_seed};
use net_vpn::group::*;

const OWNER: usize = 0;
const ADMIN: usize = 1;
const ADMIN2: usize = 2;
const USER: usize = 3;
const OTHER: usize = 4;
const OUTSIDER: usize = 5;

fn key(n: usize) -> &'static SignatureKeyPair {
    static KEYS: OnceLock<Vec<SignatureKeyPair>> = OnceLock::new();
    &KEYS.get_or_init(|| {
        (0..6_u8)
            .map(|n| identity_from_seed(&[n + 40; 32]).unwrap())
            .collect()
    })[n]
}

fn id(n: usize) -> Id {
    Id::of_key(key(n).public_key().as_bytes()).unwrap()
}

fn tag(n: u8) -> Id {
    Id::from_bytes([n; 16])
}

fn join(log: &mut GroupLog, by: usize, who: usize, grant: bool, n: u8) {
    let consent = log.offer(id(by), id(who), tag(n), grant, 10, 1000).unwrap();
    let signed = SignedConsent::sign(key(who), consent).unwrap();
    log.admit(key(by), 10, &signed).unwrap();
}

/// Owner, two admins, a connector, and a member without access.
fn fixture() -> GroupLog {
    static LOG: OnceLock<GroupLog> = OnceLock::new();
    LOG.get_or_init(|| {
        let mut log = GroupLog::create(key(OWNER), "team", tag(1), true, 10).unwrap();
        for n in [ADMIN, ADMIN2, USER, OTHER] {
            join(&mut log, OWNER, n, n != OTHER, n as u8 + 10);
        }
        for n in [ADMIN, ADMIN2] {
            log.author(
                key(OWNER),
                10,
                Action::SetAdmin {
                    member: id(n),
                    admin: true,
                },
            )
            .unwrap();
        }
        log
    })
    .clone()
}

fn act(log: &mut GroupLog, by: usize, action: Action) -> Result<Event, GroupError> {
    log.author(key(by), 20, action)
}

fn grant(n: usize, granted: bool) -> Action {
    Action::SetGrant {
        member: id(n),
        granted,
    }
}

fn admin(n: usize, admin: bool) -> Action {
    Action::SetAdmin {
        member: id(n),
        admin,
    }
}

fn policy(n: usize, route: &str, exit: bool) -> Policy {
    Policy {
        gateways: vec![Gateway {
            member: id(n),
            routes: vec![route.parse().unwrap()],
            exit,
        }],
    }
}

#[test]
fn permission_matrix() {
    let log = fixture();
    let state = log.state();
    let invite = |by: usize| Action::Join {
        consent: Consent {
            network: state.network,
            invite: tag(99),
            inviter: id(by),
            invitee: id(OUTSIDER),
            grant: false,
            policy: state.policy_revision,
            expires_ms: 500,
        },
    };
    // Columns: owner, admin, connector, outsider.
    let rows: Vec<(Action, [bool; 4])> = vec![
        (admin(OTHER, true), [true, false, false, false]),
        (admin(ADMIN2, false), [true, false, false, false]),
        (
            Action::ProposeTransfer {
                successor: id(OTHER),
            },
            [true, false, false, false],
        ),
        (Action::Delete, [true, false, false, false]),
        (
            Action::Remove { member: id(OTHER) },
            [true, true, false, false],
        ),
        (
            Action::Remove { member: id(ADMIN2) },
            [true, false, false, false],
        ),
        (Action::Remove { member: id(OWNER) }, [false; 4]),
        (grant(OTHER, true), [true, true, false, false]),
        (grant(ADMIN2, false), [true, true, false, false]),
        (
            Action::SetService { running: false },
            [true, true, false, false],
        ),
        (
            Action::Disconnect { member: id(ADMIN2) },
            [true, true, false, false],
        ),
        (
            Action::SetPolicy {
                policy: policy(ADMIN2, "2001:db8::/32", false),
            },
            [true, true, false, false],
        ),
        (Action::Leave, [false, true, true, false]),
    ];
    let actors = [OWNER, ADMIN, USER, OUTSIDER];
    for (action, expected) in rows {
        for (actor, allowed) in actors.iter().zip(expected) {
            let result = state.check(id(*actor), 20, &action);
            assert_eq!(result.is_ok(), allowed, "{actor} {action:?}: {result:?}");
        }
    }
    for (actor, allowed) in actors.iter().zip([true, true, false, false]) {
        assert_eq!(
            state.check(id(*actor), 20, &invite(*actor)).is_ok(),
            allowed
        );
    }
}

#[test]
fn roles_carry_no_implicit_access_but_allow_self_grant() {
    let mut log = fixture();
    assert!(log.state().may_connect(id(OWNER)).is_err());
    assert!(Tunnel::new(log.state(), id(OWNER), Forwarding::default()).is_err());
    act(&mut log, OWNER, admin(OTHER, true)).unwrap();
    assert!(log.state().may_connect(id(OTHER)).is_err());
    act(&mut log, OTHER, grant(OTHER, true)).unwrap();
    act(&mut log, OWNER, grant(OWNER, true)).unwrap();
    assert!(log.state().may_connect(id(OTHER)).is_ok());
    assert!(log.state().may_connect(id(OWNER)).is_ok());
}

#[test]
fn joining_needs_the_invitees_consent_once() {
    let mut log = fixture();
    let consent = log
        .offer(id(ADMIN), id(OUTSIDER), tag(50), false, 10, 100)
        .unwrap();
    assert!(SignedConsent::sign(key(ADMIN), consent.clone()).is_err());
    assert!(
        act(
            &mut log,
            ADMIN,
            Action::Join {
                consent: consent.clone()
            }
        )
        .is_err()
    );
    let signed = SignedConsent::sign(key(OUTSIDER), consent).unwrap();
    let signed = SignedConsent::from_bytes(&signed.to_bytes().unwrap()).unwrap();
    assert!(
        log.admit(key(ADMIN2), 20, &signed).is_err(),
        "other inviter"
    );
    assert!(log.admit(key(ADMIN), 200, &signed).is_err(), "expired");
    let mut widened = signed.clone();
    widened.consent.grant = true;
    assert_eq!(
        log.admit(key(ADMIN), 20, &widened),
        Err(GroupError::BadSignature)
    );
    log.admit(key(ADMIN), 20, &signed).unwrap();
    let address = log.state().member(id(OUTSIDER)).unwrap().address;
    act(
        &mut log,
        ADMIN,
        Action::Remove {
            member: id(OUTSIDER),
        },
    )
    .unwrap();
    assert!(log.admit(key(ADMIN), 20, &signed).is_err(), "replay");
    join(&mut log, ADMIN, OUTSIDER, false, 51);
    assert_eq!(log.state().member(id(OUTSIDER)).unwrap().address, address);
}

#[test]
fn sole_owner_transfer_needs_acceptance() {
    let mut log = fixture();
    assert!(act(&mut log, OWNER, Action::Leave).is_err());
    let proposal = act(
        &mut log,
        OWNER,
        Action::ProposeTransfer {
            successor: id(USER),
        },
    )
    .unwrap()
    .id();
    assert_eq!(log.state().owner, id(OWNER));
    assert!(act(&mut log, OWNER, Action::Leave).is_err());
    assert!(act(&mut log, ADMIN, Action::AcceptTransfer { proposal }).is_err());
    assert!(act(&mut log, ADMIN, Action::CloseTransfer { proposal }).is_err());
    act(&mut log, USER, Action::CloseTransfer { proposal }).unwrap();
    assert!(act(&mut log, USER, Action::AcceptTransfer { proposal }).is_err());

    let proposal = act(
        &mut log,
        OWNER,
        Action::ProposeTransfer {
            successor: id(USER),
        },
    )
    .unwrap()
    .id();
    act(&mut log, USER, Action::AcceptTransfer { proposal }).unwrap();
    assert_eq!(log.state().owner, id(USER));
    assert_eq!(log.state().role(id(OWNER)), Some(Role::Member));
    assert!(act(&mut log, OWNER, Action::Delete).is_err());
    act(&mut log, OWNER, Action::Leave).unwrap();
}

#[test]
fn redirecting_policy_needs_each_connector() {
    let mut log = fixture();
    let before = log.state().epoch;
    let wide = policy(ADMIN2, "2001:db8::/32", true);
    act(&mut log, ADMIN, Action::SetPolicy { policy: wide }).unwrap();
    assert_eq!(log.state().epoch, before + 1);
    assert!(log.state().may_connect(id(ADMIN)).is_ok());
    assert!(log.state().may_connect(id(USER)).is_err());
    let revision = log.state().policy_revision;
    act(&mut log, USER, Action::AcceptPolicy { revision }).unwrap();
    assert!(log.state().may_connect(id(USER)).is_ok());
    // Narrowing the policy redirects nothing.
    let narrow = policy(ADMIN2, "2001:db8::/32", false);
    act(&mut log, ADMIN, Action::SetPolicy { policy: narrow }).unwrap();
    assert_eq!(log.state().policy_revision, revision);
    assert!(log.state().may_connect(id(USER)).is_ok());
}

fn pair(log: &GroupLog, a: usize, b: usize, fa: Forwarding, fb: Forwarding) -> (Tunnel, Tunnel) {
    let mut left = Tunnel::new(log.state(), id(a), fa).unwrap();
    let mut right = Tunnel::new(log.state(), id(b), fb).unwrap();
    link(&mut left, a, &mut right, b);
    (left, right)
}

fn link(left: &mut Tunnel, a: usize, right: &mut Tunnel, b: usize) {
    // Simultaneous opening converges.
    let one = left.tick(0, &[id(b)], || Some(tag(1))).hellos[0].1;
    let two = right.tick(0, &[id(a)], || Some(tag(2))).hellos[0].1;
    let three = right.on_hello(id(a), &one, tag(3), 0).unwrap().unwrap();
    let four = left.on_hello(id(b), &two, tag(4), 0).unwrap().unwrap();
    assert_eq!(left.on_hello(id(b), &three, tag(5), 0).unwrap(), None);
    assert_eq!(right.on_hello(id(a), &four, tag(6), 0).unwrap(), None);
    assert!(left.is_live(id(b)) && right.is_live(id(a)));
    assert_eq!(left.links()[0].session, right.links()[0].session);
}

fn packet(from: Ipv6Addr, to: Ipv6Addr, len: usize) -> Vec<u8> {
    udp_packet(from, to, 4000, 5000, &vec![7; len]).unwrap()
}

fn deliver(from: &mut Tunnel, a: usize, to: &mut Tunnel, bytes: &[u8]) -> Option<Vec<u8>> {
    let (_, frames) = from.outbound(bytes, 1).ok()?;
    let mut out = None;
    for frame in frames {
        assert!(frame.len() <= MAX_DATAGRAM);
        out = to.inbound(id(a), &frame, 1).ok().flatten().or(out);
    }
    out
}

#[test]
fn stale_epochs_and_revoked_sessions_are_refused() {
    let mut log = fixture();
    let (mut a, mut b) = pair(
        &log,
        ADMIN,
        USER,
        Forwarding::default(),
        Forwarding::default(),
    );
    let (mut c, _) = pair(
        &log,
        ADMIN2,
        USER,
        Forwarding::default(),
        Forwarding::default(),
    );
    let bytes = packet(a.address(), b.address(), 1232);
    assert_eq!(bytes.len(), TUNNEL_MTU);
    assert_eq!(deliver(&mut a, ADMIN, &mut b, &bytes), Some(bytes.clone()));

    let (_, in_flight) = a.outbound(&bytes, 1).unwrap();
    let epoch = log.state().epoch;
    act(&mut log, ADMIN, grant(ADMIN2, false)).unwrap();
    assert_eq!(log.state().epoch, epoch + 1);
    assert!(c.update(log.state()).is_err(), "revoked member is cut off");
    assert_eq!(a.update(log.state()).unwrap(), vec![id(USER)]);
    assert_eq!(b.update(log.state()).unwrap(), vec![id(ADMIN)]);
    assert_eq!(
        b.inbound(id(ADMIN), &in_flight[0], 2),
        Err(GroupError::StaleEpoch)
    );
    assert!(a.outbound(&bytes, 2).is_err());

    let stale = Hello {
        network: log.network(),
        epoch,
        epoch_id: log.state().epoch_id,
        fresh: tag(9),
        echo: None,
    };
    assert_eq!(
        b.on_hello(id(ADMIN), &stale, tag(8), 2),
        Err(GroupError::StaleEpoch)
    );
    let current = Hello {
        epoch: epoch + 1,
        ..stale
    };
    assert!(matches!(
        b.on_hello(id(ADMIN2), &current, tag(8), 2),
        Err(GroupError::Denied(_))
    ));
    let forged = fragment(tag(1), epoch + 1, 0, &bytes).unwrap();
    assert!(b.inbound(id(ADMIN2), &forged[0], 2).is_err());
    assert!(b.inbound(id(OUTSIDER), &forged[0], 2).is_err());

    link(&mut a, ADMIN, &mut b, USER);
    assert_eq!(deliver(&mut a, ADMIN, &mut b, &bytes), Some(bytes));
}

#[test]
fn addresses_are_checked_on_every_packet() {
    let log = fixture();
    let (mut a, mut b) = pair(
        &log,
        ADMIN,
        USER,
        Forwarding::default(),
        Forwarding::default(),
    );
    let third = log.state().member(id(ADMIN2)).unwrap().address;
    assert!(a.outbound(&packet(third, b.address(), 8), 1).is_err());
    assert!(
        a.outbound(&packet(a.address(), "2001:db8::1".parse().unwrap(), 8), 1)
            .is_err()
    );
    let session = a.links()[0].session.unwrap();
    let epoch = a.epoch();
    let forge = |counter, bytes: &[u8]| fragment(session, epoch, counter, bytes).unwrap().remove(0);
    assert!(
        b.inbound(id(ADMIN), &forge(0, &packet(third, b.address(), 8)), 1)
            .is_err()
    );
    assert!(
        b.inbound(id(ADMIN), &forge(1, &packet(a.address(), third, 8)), 1)
            .is_err()
    );
    let good = forge(2, &packet(a.address(), b.address(), 8));
    assert!(
        b.inbound(id(ADMIN2), &good, 1).is_err(),
        "bound to the sender"
    );
    assert!(b.inbound(id(ADMIN), &good, 1).unwrap().is_some());
    assert!(b.inbound(id(ADMIN), &good, 1).is_err(), "replay");

    let mut routed = packet(a.address(), b.address(), 8);
    routed[6] = 43;
    assert!(parse_packet(&routed).is_err());
}

#[test]
fn silent_sessions_expire_and_restarts_recover() {
    let log = fixture();
    let (mut a, mut b) = pair(
        &log,
        ADMIN,
        USER,
        Forwarding::default(),
        Forwarding::default(),
    );
    let due = a.tick(ALIVE_MS, &[id(USER)], || Some(tag(20)));
    assert_eq!(
        b.inbound(id(ADMIN), &due.datagrams[0].1, ALIVE_MS),
        Ok(None)
    );
    assert_eq!(
        a.tick(DEAD_MS, &[id(USER)], || Some(tag(21))).expired,
        vec![id(USER)]
    );

    // The peer lost its state while this side still holds a session.
    let (mut a, _) = pair(
        &log,
        ADMIN,
        USER,
        Forwarding::default(),
        Forwarding::default(),
    );
    let mut b = Tunnel::new(log.state(), id(USER), Forwarding::default()).unwrap();
    let mut n = 30;
    let mut next = || {
        n += 1;
        tag(n)
    };
    let mut message = Some(b.tick(0, &[id(ADMIN)], || Some(tag(29))).hellos[0].1);
    let mut to_a = true;
    for _ in 0..8 {
        let Some(hello) = message else { break };
        message = if to_a {
            a.on_hello(id(USER), &hello, next(), 1).unwrap()
        } else {
            b.on_hello(id(ADMIN), &hello, next(), 1).unwrap()
        };
        to_a = !to_a;
    }
    assert!(a.is_live(id(USER)) && b.is_live(id(ADMIN)));

    // A retry that echoes an abandoned attempt also converges.
    let mut c = Tunnel::new(log.state(), id(USER), Forwarding::default()).unwrap();
    let hello = c.tick(0, &[id(ADMIN)], || Some(tag(60))).hellos[0].1;
    a.on_hello(id(USER), &hello, next(), 1).unwrap();
    let mut d = Tunnel::new(log.state(), id(USER), Forwarding::default()).unwrap();
    let mut message = Some(a.tick(RETRY_MS + 1, &[id(USER)], || Some(tag(61))).hellos[0].1);
    let mut to_a = false;
    for _ in 0..8 {
        let Some(hello) = message else { break };
        message = if to_a {
            a.on_hello(id(USER), &hello, next(), 1).unwrap()
        } else {
            d.on_hello(id(ADMIN), &hello, next(), 1).unwrap()
        };
        to_a = !to_a;
    }
    assert!(a.is_live(id(USER)) && d.is_live(id(ADMIN)));
}

#[test]
fn gateways_carry_split_and_full_traffic() {
    let mut log = fixture();
    act(
        &mut log,
        ADMIN,
        Action::SetPolicy {
            policy: policy(ADMIN, "2001:db8:1::/48", true),
        },
    )
    .unwrap();
    let revision = log.state().policy_revision;
    act(&mut log, USER, Action::AcceptPolicy { revision }).unwrap();
    let inside: Ipv6Addr = "2001:db8:1::5".parse().unwrap();
    let outside: Ipv6Addr = "2606:4700::1".parse().unwrap();
    let serve = Forwarding {
        serve: true,
        ..Forwarding::default()
    };
    let split = Forwarding {
        mode: Mode::Split,
        ..Forwarding::default()
    };
    let (mut user, mut gw) = pair(&log, USER, ADMIN, split, serve);
    assert!(user.gateways_live());
    assert_eq!(user.routes().len(), 1);
    let out = packet(user.address(), inside, 10);
    assert_eq!(deliver(&mut user, USER, &mut gw, &out), Some(out.clone()));
    let back = packet(inside, user.address(), 10);
    assert_eq!(deliver(&mut gw, ADMIN, &mut user, &back), Some(back));
    assert!(
        user.outbound(&packet(user.address(), outside, 10), 1)
            .is_err()
    );

    let full = Forwarding {
        mode: Mode::Full,
        exit: Some(id(ADMIN)),
        serve: false,
    };
    user.set_forwarding(full);
    let far = packet(user.address(), outside, 10);
    assert_eq!(deliver(&mut user, USER, &mut gw, &far), Some(far));
    assert!(
        user.outbound(&packet(user.address(), "fd00::1".parse().unwrap(), 10), 1)
            .is_err()
    );

    gw.set_forwarding(Forwarding::default());
    assert_eq!(
        deliver(&mut user, USER, &mut gw, &out),
        None,
        "gateway must opt in"
    );
    user.close(id(ADMIN));
    assert!(!user.gateways_live());
}

fn sync(from: &GroupLog, to: &mut GroupLog, peer: usize) -> Vec<Event> {
    let mut displaced = Vec::new();
    loop {
        let batch = from.missing_for(id(peer), &to.announce());
        assert!(batch.bytes.len() <= BATCH_BYTES);
        for event in decode_sync_batch(&batch.bytes).unwrap() {
            if let Inserted::Replaced(lost) = to.insert(event).unwrap() {
                displaced.extend(lost);
            }
        }
        if !batch.more {
            return displaced;
        }
    }
}

#[test]
fn forks_resolve_deterministically_and_losers_repropose() {
    let base = fixture();
    let mut left = base.clone();
    let mut right = base.clone();
    act(&mut left, ADMIN, grant(OTHER, true)).unwrap();
    act(&mut right, OWNER, admin(USER, true)).unwrap();
    let lost = sync(&right, &mut left, ADMIN);
    assert_eq!(lost.len(), 1, "owner events win");
    sync(&left, &mut right, OWNER);
    assert_eq!(left.head(), right.head());
    assert_eq!(left.repropose(key(ADMIN), 30, &lost).unwrap().len(), 1);
    sync(&left, &mut right, OWNER);
    assert_eq!(left.state(), right.state());
    assert!(right.state().member(id(OTHER)).unwrap().granted);

    let mut left = base.clone();
    let mut right = base.clone();
    act(&mut left, ADMIN, grant(OTHER, true)).unwrap();
    act(&mut right, ADMIN2, grant(USER, false)).unwrap();
    sync(&left, &mut right, ADMIN2);
    sync(&right, &mut left, ADMIN);
    assert_eq!(left.head(), right.head());
    assert!(
        !left.state().member(id(USER)).unwrap().granted,
        "revocations win"
    );

    let mut left = base.clone();
    let mut right = base.clone();
    let one = act(&mut left, ADMIN, grant(OTHER, true)).unwrap().id();
    let two = act(&mut right, ADMIN2, grant(OWNER, true)).unwrap().id();
    let mut third = base;
    third.insert(right.event(two).unwrap().clone()).unwrap();
    third.insert(left.event(one).unwrap().clone()).unwrap();
    sync(&right, &mut left, ADMIN);
    assert_eq!(left.head(), one.min(two));
    assert_eq!(third.head(), left.head());
    let restored = GroupLog::from_bytes(&third.to_bytes()).unwrap();
    assert_eq!(restored.state(), third.state());
}

#[test]
fn sync_is_batched_and_former_members_see_only_their_removal() {
    let mut log = fixture();
    act(&mut log, ADMIN, Action::Remove { member: id(USER) }).unwrap();
    let removal = log.head();
    for n in 0..120 {
        act(&mut log, ADMIN, grant(OTHER, n % 2 == 0)).unwrap();
    }
    let mut fresh = GroupLog::from_genesis(log.genesis().clone()).unwrap();
    assert!(log.missing_for(id(OTHER), &fresh.announce()).more);
    sync(&log, &mut fresh, OTHER);
    assert_eq!(fresh.head(), log.head());

    let mut former = fixture();
    sync(&log, &mut former, USER);
    assert_eq!(former.head(), removal);
    assert_eq!(log.missing_for(id(OUTSIDER), &former.announce()).count, 0);
}

#[test]
fn tampering_is_rejected() {
    let mut log = fixture();
    let mut other = log.clone();
    let event = act(&mut other, ADMIN, grant(OTHER, true)).unwrap();
    let mut raw = event.as_bytes().to_vec();
    let last = raw.len() - 1;
    raw[last] ^= 1;
    assert_eq!(
        log.insert(Event::decode(&raw).unwrap()),
        Err(GroupError::BadSignature)
    );
    let child = act(&mut other, ADMIN, grant(OTHER, false)).unwrap();
    assert_eq!(log.insert(child), Err(GroupError::UnknownParent));
    let foreign = GroupLog::create(key(OWNER), "team", tag(2), true, 10).unwrap();
    assert_ne!(foreign.network(), log.network());
    assert!(GroupLog::from_genesis(event).is_err());
}

#[test]
fn routes_are_bounded() {
    for bad in [
        "::/0",
        "2000::/3",
        "::1/128",
        "fe80::/64",
        "ff00::/8",
        "2001:db8::1/32",
        "10.0.0.0/8",
        "fd00::/8",
    ] {
        assert!(bad.parse::<Route>().is_err(), "{bad}");
    }
    assert!("fd12:3456::/32".parse::<Route>().is_ok());
}

#[test]
fn random_histories_keep_invariants() {
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    for round in 0..200 {
        let len = 3 * (round % 120) + if round % 10 == 0 { 1100 } else { 0 };
        let bytes: Vec<u8> = (0..len)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                (seed >> 24) as u8
            })
            .collect();
        exercise(&bytes);
    }
}

#[test]
fn replicas_converge_under_any_delivery_order() {
    let base = fixture();
    let mut events = Vec::new();
    for (n, actor) in [ADMIN, ADMIN2, OWNER, USER].into_iter().enumerate() {
        let mut branch = base.clone();
        let first = if actor == USER {
            Action::Leave
        } else {
            grant(OTHER, true)
        };
        events.push(act(&mut branch, actor, first).unwrap());
        if actor != USER {
            let second = Action::Disconnect {
                member: id(if n == 0 { ADMIN2 } else { ADMIN }),
            };
            events.push(act(&mut branch, actor, second).unwrap());
        }
    }
    let mut heads = Vec::new();
    for rotation in 0..events.len() {
        let mut pending = events.clone();
        pending.rotate_left(rotation);
        let mut log = base.clone();
        while !pending.is_empty() {
            pending.retain(|event| log.insert(event.clone()) == Err(GroupError::UnknownParent));
        }
        heads.push(log.head());
    }
    assert!(heads.windows(2).all(|w| w[0] == w[1]));
}
