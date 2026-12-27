// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Bolero property tests for pq-ucan attenuation monotonicity.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "property harness checks attenuation over arbitrary bounded ranges"
)]

use bolero::check;
use net_auth::Capability;

#[test]
fn blob_range_attenuation_matches_set_containment() {
    check!().with_type::<(u64, u64, u64, u64)>().for_each(
        |(parent_offset, parent_len, child_offset, child_len)| {
            let (parent_offset, parent_len, child_offset, child_len) =
                (*parent_offset, *parent_len, *child_offset, *child_len);
            if parent_len == 0 || child_len == 0 {
                return;
            }
            if parent_offset.checked_add(parent_len).is_none()
                || child_offset.checked_add(child_len).is_none()
            {
                return;
            }
            let parent = Capability::BlobRead {
                root_hash: [0x11; 48],
                offset: parent_offset,
                length: Some(parent_len),
            };
            let child = Capability::BlobRead {
                root_hash: [0x11; 48],
                offset: child_offset,
                length: Some(child_len),
            };
            let contained = child_offset >= parent_offset
                && child_offset + child_len <= parent_offset + parent_len;
            assert_eq!(child.check_attenuates(&parent).is_ok(), contained);
        },
    );
}

#[test]
fn capability_attenuation_is_reflexive_but_never_switches_ability_or_resource() {
    check!()
        .with_type::<(u8, u8)>()
        .for_each(|(room_a, room_b)| {
            let (room_a, room_b) = (*room_a, *room_b);
            let left = Capability::MsgSend {
                room: format!("room-{room_a}"),
            };
            let right = Capability::MsgSend {
                room: format!("room-{room_b}"),
            };
            let cross = Capability::MediaSend {
                room: format!("room-{room_a}"),
            };
            assert!(left.check_attenuates(&left).is_ok());
            assert_eq!(left.check_attenuates(&right).is_ok(), room_a == room_b);
            assert!(left.check_attenuates(&cross).is_err());
        });
}

#[test]
fn lease_containment_is_reflexive_and_rejects_expansion() {
    check!()
        .with_type::<(u64, u64, u64, u64)>()
        .for_each(|(p_start, p_end, c_start, c_end)| {
            if *p_end == 0 || *c_end == 0 {
                return;
            }
            let parent = net_auth::Lease::new(Some(*p_start), *p_end);
            let child = net_auth::Lease::new(Some(*c_start), *c_end);
            let (Ok(parent), Ok(child)) = (parent, child) else {
                return;
            };
            assert!(parent.contains(&parent));
            let expected = c_start >= p_start && c_end <= p_end;
            assert_eq!(parent.contains(&child), expected);
            if let Ok(time) =
                net_auth::TimeConfidence::new(*p_start, p_end.saturating_sub(*p_start))
            {
                let _ = parent.check_time(&time);
            }
        });
}
