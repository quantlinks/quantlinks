// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Byte-driven invariant checks shared by fuzzing and property tests.

use core::net::Ipv6Addr;

use super::codec::{EventId, Id};
use super::event::{Event, SignedConsent, decode_sync_batch};
use super::packet::{Route, parse_packet, udp_packet};
use super::state::{Action, Consent, Gateway, GroupState, Policy, Role};
use super::tunnel::{Forwarding, Frame, Mode, Reassembler, Tunnel, fragment};

fn who(n: u8) -> Id {
    Id::from_bytes([n % 6 + 1; 16])
}

fn mark(n: usize) -> EventId {
    let mut raw = [0; 32];
    raw[..8].copy_from_slice(&(n as u64 + 1).to_be_bytes());
    EventId::from_bytes(raw)
}

fn action(state: &GroupState, op: u8, target: u8, step: usize) -> Action {
    let member = who(target);
    let proposal = state.transfer.map_or(EventId::default(), |t| t.proposal);
    match op % 16 {
        0..=2 => Action::Join {
            consent: Consent {
                network: state.network,
                invite: Id::from_bytes([(step % 200) as u8 + 10; 16]),
                inviter: state.owner,
                invitee: member,
                grant: op.is_multiple_of(2),
                policy: state.policy_revision,
                expires_ms: state.updated_ms + 1000,
            },
        },
        3 => Action::Remove { member },
        4 => Action::Leave,
        5 => Action::SetAdmin {
            member,
            admin: true,
        },
        6 => Action::SetAdmin {
            member,
            admin: false,
        },
        7 => Action::SetGrant {
            member,
            granted: true,
        },
        8 => Action::SetGrant {
            member,
            granted: false,
        },
        9 => Action::SetService {
            running: !state.service_running,
        },
        10 => Action::Disconnect { member },
        11 => Action::ProposeTransfer { successor: member },
        12 => Action::AcceptTransfer { proposal },
        13 => Action::CloseTransfer { proposal },
        14 => {
            let routes = Route::new(
                Ipv6Addr::new(0x2001, 0xdb8, u16::from(target), 0, 0, 0, 0, 0),
                48,
            )
            .into_iter()
            .collect();
            Action::SetPolicy {
                policy: Policy {
                    gateways: vec![Gateway {
                        member,
                        routes,
                        exit: target.is_multiple_of(2),
                    }],
                },
            }
        }
        _ if target == 255 => Action::Delete,
        _ => Action::AcceptPolicy {
            revision: state.policy_revision,
        },
    }
}

fn invariants(before: &GroupState, after: &GroupState, author: Id, action: &Action) {
    let owners: Vec<Id> = after
        .members
        .iter()
        .filter(|(_, m)| m.role == Role::Owner)
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(owners, vec![after.owner], "exactly one owner");
    assert!(after.epoch >= before.epoch, "epoch never decreases");
    assert_eq!(
        after.epoch == before.epoch,
        after.epoch_id == before.epoch_id
    );
    let role = before.role(author);
    assert!(role.is_some(), "non-members cannot act");
    if matches!(
        action,
        Action::SetAdmin { .. } | Action::ProposeTransfer { .. } | Action::Delete
    ) {
        assert_eq!(role, Some(Role::Owner));
    }
    if matches!(
        action,
        Action::Join { .. }
            | Action::Remove { .. }
            | Action::SetGrant { .. }
            | Action::SetService { .. }
            | Action::Disconnect { .. }
            | Action::SetPolicy { .. }
    ) {
        assert!(role.is_some_and(Role::administers));
    }
    for (id, old) in &before.members {
        let new = after.members.get(id);
        if new.is_none() || (old.granted && new.is_some_and(|m| !m.granted)) {
            assert!(after.epoch > before.epoch, "revocation advances the epoch");
        }
        if let Some(new) = new {
            assert_eq!(old.address, new.address, "addresses are stable");
        }
    }
    if before.owner != after.owner {
        assert!(matches!(action, Action::AcceptTransfer { .. }));
        assert_eq!(before.transfer.map(|t| t.successor), Some(after.owner));
    }
    for gateway in &after.policy.gateways {
        assert!(after.members.contains_key(&gateway.member));
    }
}

fn drive_tunnel(state: &GroupState, data: &[u8]) {
    let mut state = state.clone();
    state.deleted = false;
    state.service_running = true;
    for member in state.members.values_mut() {
        member.granted = true;
        member.accepted_policy = true;
    }
    let ids: Vec<Id> = state.members.keys().copied().take(2).collect();
    let [a, b] = ids[..] else { return };
    let mode = match data.first().copied().unwrap_or(0) % 3 {
        0 => Mode::Overlay,
        1 => Mode::Split,
        _ => Mode::Full,
    };
    let forwarding = Forwarding {
        mode,
        exit: Some(b),
        serve: true,
    };
    let (Ok(mut left), Ok(mut right)) = (
        Tunnel::new(&state, a, forwarding),
        Tunnel::new(&state, b, forwarding),
    ) else {
        return;
    };
    let Some((_, hello)) = left.tick(0, &[b], || Some(who(1))).hellos.pop() else {
        return;
    };
    if let Ok(Some(reply)) = right.on_hello(a, &hello, who(2), 0)
        && let Ok(Some(last)) = left.on_hello(b, &reply, who(3), 0)
    {
        assert!(right.on_hello(a, &last, who(4), 0).is_ok());
    }
    assert!(left.is_live(b) && right.is_live(a));
    let payload = &data[..data.len().min(1232)];
    let Ok(packet) = udp_packet(left.address(), right.address(), 1, 2, payload) else {
        return;
    };
    let Ok((peer, frames)) = left.outbound(&packet, 1) else {
        return;
    };
    assert_eq!(peer, b);
    let mut got = None;
    for frame in frames.iter().rev() {
        got = right.inbound(a, frame, 2).ok().flatten().or(got);
    }
    assert_eq!(got.as_deref(), Some(packet.as_slice()));
    for frame in &frames {
        assert!(right.inbound(a, frame, 3).is_err(), "replay refused");
    }
    drop(left.outbound(data, 4));
    drop(right.inbound(a, data, 4));
}

/// Feeds arbitrary bytes to every decoder and drives the state machine,
/// asserting its invariants. Intended for fuzzing and property tests.
pub fn exercise(data: &[u8]) {
    drop(Event::decode(data));
    drop(decode_sync_batch(data));
    drop(SignedConsent::from_bytes(data));
    drop(parse_packet(data));
    if let Ok(text) = core::str::from_utf8(data) {
        drop(text.parse::<Route>());
        drop(text.parse::<Id>());
    }
    let mut reassembler = Reassembler::default();
    if let Ok(frame) = Frame::parse(data) {
        assert_eq!(frame.encode(), data, "datagram encoding is canonical");
        drop(reassembler.push(&frame, 0));
    }
    if let Ok(frames) = fragment(who(0), 1, 0, data) {
        let mut whole = None;
        for bytes in &frames {
            if let Ok(frame) = Frame::parse(bytes) {
                whole = reassembler.push(&frame, 0).ok().flatten().or(whole);
            }
        }
        assert_eq!(whole.as_deref(), Some(data));
    }

    let genesis = Action::Genesis {
        name: "fuzz".into(),
        entropy: who(0),
        service_running: true,
    };
    let Ok(mut state) = GroupState::genesis(who(0), mark(0), who(0), 0, &genesis) else {
        return;
    };
    for (step, chunk) in data.as_chunks::<3>().0.iter().take(128).enumerate() {
        let author = if chunk[0] % 2 == 0 {
            state.owner
        } else {
            who(chunk[0] / 2)
        };
        let mut change = action(&state, chunk[1], chunk[2], step);
        if let Action::Join { consent } = &mut change {
            consent.inviter = author;
        }
        let mut next = state.clone();
        let time = state.updated_ms + 1;
        if next.apply(mark(step + 1), author, time, &change).is_ok() {
            invariants(&state, &next, author, &change);
            state = next;
        }
    }
    drive_tunnel(&state, data);
}
