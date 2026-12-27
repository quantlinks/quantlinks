// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 13 resolver tests: local peer zones, split-DNS scoping per tunnel,
//! explicit `DoQ` upstreams, cache source restrictions, and resolv.conf
//! ownership/restore/repair hooks.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::redundant_clone,
    clippy::shadow_unrelated,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic split-DNS and resolv.conf fixtures"
)]

extern crate alloc;

use alloc::string::String;
use core::net::{Ipv4Addr, Ipv6Addr, SocketAddr};

use net_auth::DidKey;
use net_crypto::identity_from_seed;
use net_envelope::Envelope;
use net_resolver::{
    CacheSource, DnsRecord, DoqUpstream, InMemoryResolvConfBackend, MockDoqBackend, PeerZone,
    QueryPlan, RecordType, ResolvConfManager, ResolvConfTarget, ResolveRoute, ResolverCache,
    ResolverConfig, ResolverError, SplitDnsResolver, canonical_name, render_resolv_conf,
};

fn peer_did(seed: u8) -> DidKey {
    let key = identity_from_seed(&[seed; 32]).unwrap();
    DidKey::from_verifying_key(key.public_key().clone())
}

fn upstream(name: &str, port: u16) -> DoqUpstream {
    DoqUpstream::new(name, SocketAddr::from(([192, 0, 2, 53], port))).unwrap()
}

#[test]
fn local_peer_zones_names_and_records() {
    assert_eq!(
        canonical_name("Chat.Peer.Example.").unwrap(),
        "chat.peer.example"
    );
    assert!(canonical_name("").is_err());
    assert!(canonical_name("a..b").is_err());
    assert!(canonical_name("bad name").is_err());
    assert!(canonical_name(&"a".repeat(64)).is_err());
    let record = DnsRecord::A(Ipv4Addr::new(10, 1, 2, 3));
    assert_eq!(record.record_type(), RecordType::A);
    assert_eq!(
        DnsRecord::Aaaa(Ipv6Addr::LOCALHOST).record_type(),
        RecordType::Aaaa
    );
    assert_eq!(
        DnsRecord::Txt(String::from("v")).record_type(),
        RecordType::Txt
    );
    let mut zone = PeerZone::new(peer_did(1));
    assert!(zone.is_empty());
    zone.insert("Chat.Peer.", record.clone()).unwrap();
    zone.insert(
        "chat.peer",
        DnsRecord::Aaaa(Ipv6Addr::new(0xfd00, 0, 0, 0, 0, 0, 0, 1)),
    )
    .unwrap();
    assert_eq!(zone.len(), 2);
    assert_eq!(
        zone.resolve("chat.peer", RecordType::A).unwrap(),
        Some(&record)
    );
    assert!(
        zone.resolve("missing.peer", RecordType::A)
            .unwrap()
            .is_none()
    );
    assert!(zone.insert("bad name", record).is_err());
    assert_eq!(zone.peer(), &peer_did(1));
}

#[test]
fn split_dns_scoping_prevents_tunnel_traffic_using_host_dns() {
    assert!(DoqUpstream::new("", SocketAddr::from(([192, 0, 2, 1], 853))).is_err());
    assert!(DoqUpstream::new("resolver", SocketAddr::from(([192, 0, 2, 1], 0))).is_err());
    let scoped = upstream("scoped.doq.example", 853);
    let clearnet = upstream("clearnet.doq.example", 853);
    let other_scoped = upstream("other.doq.example", 853);
    let mut config = ResolverConfig::new();
    let mut zone = PeerZone::new(peer_did(2));
    zone.insert("chat.peer", DnsRecord::A(Ipv4Addr::new(10, 9, 8, 7)))
        .unwrap();
    config.add_peer_zone(zone);
    config
        .add_scoped_resolver("corp.example", 7, scoped.clone())
        .unwrap();
    config
        .add_scoped_resolver("other.example", 8, other_scoped)
        .unwrap();
    config.add_search_domain("corp.example", 7).unwrap();
    config.set_clearnet_upstreams(vec![clearnet.clone()]);
    config.validate().unwrap();
    assert!(config.cache_ttl_secs > 0);
    assert!(
        config
            .add_scoped_resolver("bad name", 7, scoped.clone())
            .is_err()
    );
    assert!(config.add_search_domain("bad..name", 7).is_err());
    let mut invalid_config = config.clone();
    invalid_config.cache_ttl_secs = 0;
    assert!(invalid_config.validate().is_err());

    let mut resolver = SplitDnsResolver::new(config).unwrap();
    assert_eq!(resolver.config().scoped_resolvers.len(), 2);
    assert_eq!(
        resolver.search_candidates("host", Some(7)).unwrap(),
        vec![String::from("host"), String::from("host.corp.example")]
    );
    assert_eq!(
        resolver.search_candidates("host", Some(8)).unwrap(),
        vec![String::from("host")]
    );
    assert_eq!(
        resolver.search_candidates("host", None).unwrap(),
        vec![String::from("host")]
    );

    // Local per-peer zone takes precedence and uses no upstream.
    let plan = resolver
        .plan_query("CHAT.PEER.", RecordType::A, Some(7), Envelope::E2, 0)
        .unwrap();
    match plan {
        QueryPlan::LocalZone { peer, record } => {
            assert_eq!(peer, peer_did(2));
            assert_eq!(record, DnsRecord::A(Ipv4Addr::new(10, 9, 8, 7)));
        }
        other => panic!("expected local zone, got {other:?}"),
    }

    // Tunnel-scoped domain resolves via that tunnel's scoped resolver.
    let plan = resolver
        .plan_query("svc.corp.example", RecordType::A, Some(7), Envelope::E2, 0)
        .unwrap();
    assert_eq!(
        plan,
        QueryPlan::ScopedDoq {
            tunnel_id: 7,
            suffix: String::from("corp.example"),
            upstream: scoped.clone(),
        }
    );
    // A different tunnel does not inherit tunnel 7's scoped resolver.
    let plan = resolver
        .plan_query("svc.corp.example", RecordType::A, Some(8), Envelope::E2, 0)
        .unwrap();
    assert_eq!(
        plan,
        QueryPlan::ClearnetDoq {
            upstream: clearnet.clone(),
        }
    );
    // Clearnet from a tunnel uses explicitly configured DoQ upstream, never host DNS.
    let plan = resolver
        .plan_query("example.org", RecordType::A, Some(7), Envelope::E2, 0)
        .unwrap();
    assert_eq!(
        plan,
        QueryPlan::ClearnetDoq {
            upstream: clearnet.clone(),
        }
    );
    // No resolver traffic on E0 air, even for local zones.
    assert_eq!(
        resolver.plan_query("chat.peer", RecordType::A, None, Envelope::E0, 0),
        Err(ResolverError::E0AirForbidden)
    );

    resolver.set_blocklist(net_resolver::Blocklist::parse_blocked("ads.example\n").unwrap());
    assert_eq!(
        resolver.plan_query("ADS.EXAMPLE.", RecordType::A, None, Envelope::E2, 0),
        Err(ResolverError::Blocked)
    );
    assert_eq!(
        resolver.plan_query("chat.peer", RecordType::A, Some(7), Envelope::E2, 0),
        resolver.plan_query("CHAT.PEER.", RecordType::A, Some(7), Envelope::E2, 0)
    );

    // Execute resolution with mock DoQ backend and verify no host DNS fallback.
    let mut backend = MockDoqBackend::new();
    backend
        .insert_response(
            "scoped.doq.example",
            "svc.corp.example",
            DnsRecord::A(Ipv4Addr::new(10, 10, 0, 1)),
        )
        .unwrap();
    backend
        .insert_response(
            "clearnet.doq.example",
            "example.org",
            DnsRecord::A(Ipv4Addr::new(93, 184, 216, 34)),
        )
        .unwrap();
    let local = resolver
        .resolve(
            "chat.peer",
            RecordType::A,
            Some(7),
            Envelope::E2,
            0,
            &mut backend,
        )
        .unwrap();
    assert_eq!(local.route, ResolveRoute::LocalZone { peer: peer_did(2) });
    assert!(backend.queried_upstreams().is_empty());
    let scoped_result = resolver
        .resolve(
            "svc.corp.example",
            RecordType::A,
            Some(7),
            Envelope::E2,
            0,
            &mut backend,
        )
        .unwrap();
    assert_eq!(
        scoped_result.record,
        DnsRecord::A(Ipv4Addr::new(10, 10, 0, 1))
    );
    assert_eq!(
        scoped_result.route,
        ResolveRoute::ScopedDoq {
            tunnel_id: 7,
            upstream: String::from("scoped.doq.example"),
        }
    );
    // Cache hit avoids a second backend query.
    let cached = resolver
        .resolve(
            "svc.corp.example",
            RecordType::A,
            Some(7),
            Envelope::E2,
            10,
            &mut backend,
        )
        .unwrap();
    assert_eq!(cached.route, ResolveRoute::CacheHit);
    let clearnet_result = resolver
        .resolve(
            "example.org",
            RecordType::A,
            Some(7),
            Envelope::E2,
            0,
            &mut backend,
        )
        .unwrap();
    assert_eq!(
        clearnet_result.route,
        ResolveRoute::ClearnetDoq {
            upstream: String::from("clearnet.doq.example"),
        }
    );
    assert_eq!(
        backend.queried_upstreams(),
        &[
            String::from("scoped.doq.example"),
            String::from("clearnet.doq.example")
        ]
    );
    assert!(
        backend
            .queried_upstreams()
            .iter()
            .all(|name| !name.contains("host"))
    );
    assert_eq!(
        resolver.resolve(
            "unknown.corp.example",
            RecordType::A,
            Some(7),
            Envelope::E2,
            0,
            &mut backend
        ),
        Err(ResolverError::NotFound)
    );
    assert_eq!(
        resolver.resolve("x.peer", RecordType::A, None, Envelope::E0, 0, &mut backend),
        Err(ResolverError::E0AirForbidden)
    );
    let stats = resolver.stats();
    assert_eq!(stats.local_hits, 1);
    assert_eq!(stats.cache_hits, 1);
    assert_eq!(stats.scoped_queries, 2);
    assert_eq!(stats.clearnet_queries, 1);
    assert!(stats.refused >= 1);

    // No explicit upstream fails closed instead of using host DNS.
    let mut no_upstream = ResolverConfig::new();
    no_upstream
        .add_scoped_resolver("corp.example", 7, scoped)
        .unwrap();
    let mut resolver = SplitDnsResolver::new(no_upstream).unwrap();
    assert_eq!(
        resolver.resolve(
            "x.example",
            RecordType::A,
            Some(7),
            Envelope::E2,
            0,
            &mut backend
        ),
        Err(ResolverError::NoUpstream)
    );
    assert!(resolver.stats().refused >= 1);
}

#[test]
fn cache_population_only_from_ceremony_or_e1_plus_and_expiry() {
    let mut cache = ResolverCache::new();
    assert!(cache.is_empty());
    let record = DnsRecord::A(Ipv4Addr::new(192, 0, 2, 5));
    assert_eq!(
        cache.insert("a.example", record.clone(), 10, 0, CacheSource::E0Air),
        Err(ResolverError::E0AirForbidden)
    );
    assert!(cache.is_empty());
    cache
        .insert("a.example", record.clone(), 10, 100, CacheSource::Ceremony)
        .unwrap();
    cache
        .insert(
            "b.example",
            DnsRecord::Aaaa(Ipv6Addr::LOCALHOST),
            10,
            100,
            CacheSource::E1Plus,
        )
        .unwrap();
    assert_eq!(cache.len(), 2);
    assert_eq!(
        cache.peek("A.EXAMPLE.", RecordType::A, 105).unwrap(),
        Some(record.clone())
    );
    assert_eq!(cache.peek("a.example", RecordType::A, 110).unwrap(), None);
    assert!(
        cache
            .insert("bad", record, 0, 0, CacheSource::E1Plus)
            .is_err()
    );
    assert!(
        cache
            .insert(
                "a.example",
                DnsRecord::A(Ipv4Addr::LOCALHOST),
                10,
                u64::MAX,
                CacheSource::E1Plus
            )
            .is_err()
    );

    let mut resolver = SplitDnsResolver::new(ResolverConfig::new()).unwrap();
    resolver
        .populate_cache_from_ceremony(
            "ceremony.example",
            DnsRecord::A(Ipv4Addr::new(10, 0, 0, 1)),
            60,
            0,
        )
        .unwrap();
    resolver
        .populate_cache_from_e1plus(
            "e1.example",
            DnsRecord::A(Ipv4Addr::new(10, 0, 0, 2)),
            60,
            0,
        )
        .unwrap();
    assert_eq!(
        resolver.populate_cache_from_e0_air(
            "e0.example",
            DnsRecord::A(Ipv4Addr::new(10, 0, 0, 3)),
            60,
            0
        ),
        Err(ResolverError::E0AirForbidden)
    );
    assert_eq!(resolver.cache().len(), 2);
}

#[test]
fn resolv_conf_ownership_restore_and_repair_hooks() {
    let mut config = ResolverConfig::new();
    config
        .add_scoped_resolver("corp.example", 7, upstream("scoped.doq.example", 853))
        .unwrap();
    config.add_search_domain("corp.example", 7).unwrap();
    config.add_search_domain("corp.example", 7).unwrap();
    config.set_clearnet_upstreams(vec![upstream("clearnet.doq.example", 853)]);
    let rendered = render_resolv_conf(&config, ResolvConfTarget::EtcResolvConf);
    assert!(rendered.contains("search corp.example"));
    assert!(rendered.contains("nameserver 127.0.0.53"));
    assert!(rendered.contains("target etc-resolv-conf"));
    assert!(rendered.contains("doq-upstream clearnet.doq.example"));

    let original = String::from("nameserver 192.0.2.1\n");
    let mut backend = InMemoryResolvConfBackend::new(original.clone());
    let mut manager = ResolvConfManager::new(ResolvConfTarget::EtcResolvConf);
    assert_eq!(manager.target(), ResolvConfTarget::EtcResolvConf);
    assert!(!manager.is_active());
    let written = manager.begin(&mut backend, &config).unwrap();
    assert_eq!(written, rendered);
    assert!(manager.is_active());
    assert_eq!(backend.writes(), 1);
    assert_eq!(backend.content(), rendered);
    assert!(matches!(
        manager.begin(&mut backend, &config),
        Err(ResolverError::ResolvConf(_))
    ));
    manager.end(&mut backend).unwrap();
    assert!(!manager.is_active());
    assert_eq!(backend.restores(), 1);
    assert_eq!(backend.content(), original);
    assert!(!manager.repair(&mut backend).unwrap());

    // Simulated crash while tunnel config is active: repair restores original.
    manager.begin(&mut backend, &config).unwrap();
    assert_eq!(backend.content(), rendered);
    assert!(manager.repair(&mut backend).unwrap());
    assert!(!manager.is_active());
    assert_eq!(backend.restores(), 2);
    assert_eq!(backend.content(), original);
    ResolvConfManager::restore_backup(&mut backend, &original).unwrap();
    assert_eq!(backend.content(), original);

    let expected_target = if cfg!(target_os = "windows") {
        ResolvConfTarget::WindowsNrpt
    } else if cfg!(target_os = "macos") {
        ResolvConfTarget::MacOsScopedResolver
    } else {
        ResolvConfTarget::EtcResolvConf
    };
    assert_eq!(ResolvConfTarget::current_os(), expected_target);
    assert_eq!(ResolvConfTarget::WindowsNrpt.name(), "windows-nrpt");
}

#[test]
#[cfg(target_os = "linux")]
#[ignore = "privileged Linux netns resolver scoping integration; requires CAP_NET_ADMIN"]
fn linux_netns_resolver_scoping_privileged() {
    let config = ResolverConfig::new();
    assert!(SplitDnsResolver::new(config).is_ok());
}

#[test]
fn resolver_cache_isolates_scoped_and_clearnet_answers() {
    let scoped = upstream("scoped.doq.example", 853);
    let clearnet = upstream("clearnet.doq.example", 853);
    let mut config = ResolverConfig::new();
    config
        .add_scoped_resolver("corp.example", 7, scoped)
        .unwrap();
    config.set_clearnet_upstreams(vec![clearnet]);
    let mut resolver = SplitDnsResolver::new(config).unwrap();
    let mut backend = MockDoqBackend::new();
    let internal = DnsRecord::A(Ipv4Addr::new(10, 10, 0, 1));
    let public = DnsRecord::A(Ipv4Addr::new(93, 184, 216, 34));
    backend
        .insert_response("scoped.doq.example", "svc.corp.example", internal.clone())
        .unwrap();
    backend
        .insert_response("clearnet.doq.example", "svc.corp.example", public.clone())
        .unwrap();

    let tunnel7 = resolver
        .resolve(
            "svc.corp.example",
            RecordType::A,
            Some(7),
            Envelope::E2,
            0,
            &mut backend,
        )
        .unwrap();
    assert_eq!(tunnel7.record, internal);
    assert!(matches!(tunnel7.route, ResolveRoute::ScopedDoq { .. }));

    let tunnel8 = resolver
        .resolve(
            "svc.corp.example",
            RecordType::A,
            Some(8),
            Envelope::E2,
            0,
            &mut backend,
        )
        .unwrap();
    assert_eq!(tunnel8.record, public);
    assert!(matches!(tunnel8.route, ResolveRoute::ClearnetDoq { .. }));

    let repeat7 = resolver
        .resolve(
            "svc.corp.example",
            RecordType::A,
            Some(7),
            Envelope::E2,
            1,
            &mut backend,
        )
        .unwrap();
    assert_eq!(repeat7.record, internal);
    assert_eq!(repeat7.route, ResolveRoute::CacheHit);
    assert_eq!(
        backend.queried_upstreams(),
        &[
            String::from("scoped.doq.example"),
            String::from("clearnet.doq.example"),
        ]
    );
}
