// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Bolero property tests for access session attenuation.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    reason = "property harness maps bytes onto a small fixed table"
)]

use bolero::check;
use net_access::IntegrationCapability as C;
use net_access::ResourceKind as K;
use net_access::capability::narrow;
use net_access::{CapabilityRule, ResourceId, ResourceSelector};

const PAIRS: [(C, K); 4] = [
    (C::ObjectList, K::Mailbox),
    (C::ObjectSend, K::Mailbox),
    (C::ObjectSend, K::Object),
    (C::InterfaceRead, K::Interface),
];

fn id(n: u8) -> ResourceId {
    ResourceId::new(format!("r{n}")).unwrap()
}

fn rules(raw: &[(u8, u8, u8)]) -> Vec<CapabilityRule> {
    raw.iter()
        .take(8)
        .map(|&(pair, a, b)| {
            let (capability, kind) = PAIRS[usize::from(pair % 4)];
            let pick = |n: u8| ResourceSelector {
                kind,
                id: (!n.is_multiple_of(4)).then(|| id(n % 4)),
            };
            CapabilityRule {
                capability,
                resources: vec![pick(a), pick(b)],
            }
        })
        .collect()
}

fn covers(set: &[CapabilityRule], (c, k): (C, K), n: u8) -> bool {
    set.iter().any(|rule| rule.allows(c, k, &id(n)))
}

#[test]
fn attenuation_never_adds_authority() {
    check!()
        .with_type::<(Vec<(u8, u8, u8)>, Vec<(u8, u8, u8)>)>()
        .for_each(|(held, wanted)| {
            let (held, wanted) = (rules(held), rules(wanted));
            let widens = PAIRS
                .iter()
                .any(|&p| (1..=4).any(|n| covers(&wanted, p, n) && !covers(&held, p, n)));
            match narrow(&held, &wanted) {
                Ok(kept) => {
                    assert!(!widens);
                    assert_eq!(kept, wanted);
                }
                Err(_) => assert!(widens),
            }
            assert_eq!(narrow(&held, &held).unwrap(), held);
        });
}
