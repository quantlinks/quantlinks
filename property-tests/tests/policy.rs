// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Bolero property tests for restrict-only policy merge monotonicity.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "property harness checks restrict-only bundle merge over bounded numeric fields"
)]

use bolero::check;
use net_policy::{PolicyBundle, SpectrumPolicy};

fn bundle(id: &str, floor: u16, duty: u16, lbt: bool) -> PolicyBundle {
    PolicyBundle {
        bundle_id: String::from(id),
        suite_floor: Some(floor),
        spectrum: Some(SpectrumPolicy {
            max_duty_cycle_permille: Some(duty),
            lbt_required: Some(lbt),
            ..SpectrumPolicy::default()
        }),
        ..PolicyBundle::default()
    }
}

#[test]
fn restrictive_merge_is_idempotent_and_only_tightens_bounds() {
    check!()
        .with_type::<(u8, u8, u8, u8)>()
        .for_each(|(raw_pf, raw_cf, raw_pd, raw_cd)| {
            let parent_floor = u16::from(*raw_pf % 5) + 1;
            let child_floor = u16::from(*raw_cf % 5) + 1;
            let parent_duty = (u16::from(*raw_pd) % 1_000) + 1;
            let child_duty = (u16::from(*raw_cd) % 1_000) + 1;
            let parent = bundle("parent", parent_floor, parent_duty, true);
            let child = bundle("child", child_floor, child_duty, true);
            parent.validate().expect("parent spectrum is valid");
            child.validate().expect("child spectrum is valid");
            assert_eq!(
                PolicyBundle::merge_restrictive(&parent, &parent).unwrap(),
                parent
            );
            match PolicyBundle::merge_restrictive(&parent, &child) {
                Ok(merged) => {
                    assert!(child_floor >= parent_floor);
                    assert!(child_duty <= parent_duty);
                    assert_eq!(merged.suite_floor, Some(child_floor));
                    let spectrum = merged.spectrum.as_ref().expect("spectrum preserved");
                    assert_eq!(spectrum.max_duty_cycle_permille, Some(child_duty));
                    assert_eq!(spectrum.lbt_required, Some(true));
                    assert_eq!(
                        PolicyBundle::merge_restrictive(&merged, &merged).unwrap(),
                        merged
                    );
                }
                Err(error) => {
                    assert!(
                        child_floor < parent_floor || child_duty > parent_duty,
                        "unexpected merge error for non-loosening child: {error}"
                    );
                }
            }
        });
}
