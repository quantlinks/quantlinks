// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 32 resolver cache retention/expiry soak and E0-air fail-closed checks.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "bounded soak asserts resolver cache expiry, replacement, and source rejection"
)]

use core::net::Ipv4Addr;

use net_resolver::{CacheSource, DnsRecord, RecordType, ResolverCache, ResolverError};

#[test]
fn resolver_cache_burst_expires_and_replaces_without_unbounded_growth() {
    let mut cache = ResolverCache::new();
    for index in 0..1_000_u32 {
        let name = format!("host-{index}.example");
        let address = Ipv4Addr::new(
            10,
            u8::try_from((index >> 8) & 0xff).unwrap(),
            u8::try_from(index & 0xff).unwrap(),
            1,
        );
        cache
            .insert(
                &name,
                DnsRecord::A(address),
                60 + u64::from(index % 60),
                100,
                CacheSource::Ceremony,
            )
            .unwrap();
        // Replacing the same canonical name/type does not increase cardinality.
        cache
            .insert(&name, DnsRecord::A(address), 60, 100, CacheSource::E1Plus)
            .unwrap();
    }
    assert_eq!(cache.len(), 1_000);
    assert_eq!(
        cache.peek("HOST-0.EXAMPLE.", RecordType::A, 120).unwrap(),
        Some(DnsRecord::A(Ipv4Addr::new(10, 0, 0, 1)))
    );
    assert!(
        cache
            .peek("host-0.example", RecordType::A, 161)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        cache.insert(
            "air.example",
            DnsRecord::A(Ipv4Addr::LOCALHOST),
            30,
            0,
            CacheSource::E0Air
        ),
        Err(ResolverError::E0AirForbidden)
    );
    assert!(matches!(
        cache.insert(
            "overflow.example",
            DnsRecord::A(Ipv4Addr::LOCALHOST),
            u64::MAX,
            1,
            CacheSource::Ceremony
        ),
        Err(ResolverError::InvalidConfig(_))
    ));
    assert!(matches!(
        cache.insert(
            "zero.example",
            DnsRecord::A(Ipv4Addr::LOCALHOST),
            0,
            1,
            CacheSource::Ceremony
        ),
        Err(ResolverError::InvalidConfig(_))
    ));
}
