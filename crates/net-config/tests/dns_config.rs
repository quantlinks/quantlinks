//! DNS stub configuration tests: defaults, bounds, patch planning, and
//! restart-required classification.
#![allow(
    clippy::field_reassign_with_default,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic DNS config fixtures"
)]

use net_config::{
    ChangeClass, ConfigDocument, ConfigPatch, ConfigPlanner, ConfigResolver, DnsPatch,
};

#[test]
fn dns_defaults_roundtrip_validation_and_patch_plan() {
    let defaults = ConfigDocument::defaults();
    defaults.validate().unwrap();
    assert!(!defaults.dns.stub_enabled);
    assert_eq!(defaults.dns.stub_listen, "127.0.0.1:5353");
    assert_eq!(defaults.dns.upstream, None);

    let parsed = ConfigDocument::from_toml(
        "[dns]\nstub_enabled = true\nstub_listen = \"127.0.0.1:5354\"\nupstream = \"9.9.9.9:53\"\n",
    )
    .unwrap();
    assert!(parsed.dns.stub_enabled);
    assert_eq!(parsed.dns.stub_listen, "127.0.0.1:5354");
    assert_eq!(parsed.dns.upstream.as_deref(), Some("9.9.9.9:53"));
    assert_eq!(
        ConfigDocument::from_toml(&parsed.to_toml().unwrap()).unwrap(),
        parsed
    );
    for bad in [
        "[dns]\nstub_listen = \"\"\n",
        "[dns]\nupstream = \"\"\n",
        "[dns]\nunknown_key = 1\n",
    ] {
        assert!(ConfigDocument::from_toml(bad).is_err(), "{bad:?}");
    }

    let current = ConfigResolver::new(ConfigDocument::defaults())
        .unwrap()
        .resolve()
        .unwrap();
    let mut patch = ConfigPatch::default();
    patch.dns = Some(DnsPatch {
        stub_enabled: Some(true),
        stub_listen: Some(String::from("127.0.0.1:5355")),
        upstream: Some(String::from("1.1.1.1:53")),
    });
    let desired = ConfigResolver::new(ConfigDocument::defaults())
        .unwrap()
        .with_user_patch(patch)
        .resolve()
        .unwrap();
    let plan = ConfigPlanner::plan(&current, &desired, 1, 1).unwrap();
    assert!(plan.blast_radius.dns_changed);
    assert!(plan.blast_radius.restart_required);
    assert!(
        plan.changes
            .iter()
            .any(|change| change.class == ChangeClass::Dns && change.key == "dns.stub_enabled")
    );
}
