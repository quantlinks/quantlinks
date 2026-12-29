// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Identity lifecycle and offline administration through the CLI.
#![cfg(unix)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::assert_is_empty,
    clippy::cast_possible_truncation,
    clippy::clone_on_ref_ptr,
    clippy::disallowed_methods,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::items_after_statements,
    clippy::missing_docs_in_private_items,
    clippy::needless_pass_by_value,
    clippy::panic,
    clippy::redundant_clone,
    clippy::shadow_reuse,
    clippy::shadow_unrelated,
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::arbitrary_source_item_ordering,
    clippy::doc_markdown,
    clippy::single_match_else,
    clippy::map_unwrap_or,
    clippy::missing_panics_doc,
    clippy::match_same_arms,
    clippy::implicit_clone,
    clippy::redundant_closure,
    clippy::uninlined_format_args,
    clippy::cloned_instead_of_copied,
    clippy::match_wildcard_for_single_variants,
    clippy::needless_collect,
    clippy::if_not_else,
    clippy::str_to_string,
    clippy::shadow_same,
    clippy::significant_drop_tightening,
    clippy::significant_drop_in_scrutinee,
    clippy::missing_const_for_fn,
    clippy::let_underscore_must_use,
    clippy::used_underscore_binding,
    clippy::similar_names,
    clippy::manual_let_else,
    clippy::wildcard_imports,
    clippy::integer_division,
    clippy::large_futures,
    clippy::struct_field_names,
    clippy::option_if_let_else,
    clippy::too_many_arguments,
    clippy::let_underscore_untyped,
    clippy::float_cmp,
    clippy::unused_self,
    clippy::struct_excessive_bools,
    clippy::empty_line_after_doc_comments,
    clippy::needless_raw_string_hashes,
    clippy::redundant_closure_for_method_calls,
    unused_qualifications,
    reason = "integration tests use concise fixtures and assertions"
)]

use std::path::PathBuf;

use serde_json::Value;

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let id = net_access::key::hex_bytes_for_platform(&net_crypto::random_array::<6>().unwrap());
        let root = PathBuf::from(format!("/tmp/qlid-{id}"));
        std::fs::create_dir_all(root.join("node")).unwrap();
        std::fs::write(root.join("pass"), "correct horse battery staple\n").unwrap();
        std::fs::write(root.join("wrong"), "not the passphrase\n").unwrap();
        Self { root }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    /// Runs a command; `@name` arguments expand to paths in the fixture.
    fn cli(&self, line: &str) -> Result<String, String> {
        let args: Vec<String> = line
            .split_whitespace()
            .map(|arg| match arg.strip_prefix('@') {
                Some(name) => self.path(name).display().to_string(),
                None => arg.to_owned(),
            })
            .collect();
        net_accessctl::run(&args).map_err(|error| error.to_string())
    }

    fn json(&self, line: &str) -> Value {
        let text = self
            .cli(line)
            .unwrap_or_else(|error| panic!("{line}: {error}"));
        serde_json::from_str(&text).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.root));
    }
}

fn serve(fixture: &Fixture) -> (node_daemon::Daemon, node_daemon::AccessAdminServer) {
    let state = fixture.path("node");
    let daemon = node_daemon::Daemon::start(
        node_daemon::DaemonConfig::new(
            node_daemon::NodeRole::Desktop,
            Box::new(node_daemon::MockHostNetwork::new()),
            Box::new(node_daemon::FileJournal::new(state.join("journal.json"))),
        )
        .with_state_dir(state.clone()),
    )
    .unwrap();
    let admin =
        node_daemon::AccessAdminServer::bind(&state, daemon.access_runtime().unwrap().clone())
            .unwrap();
    (daemon, admin)
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

#[test]
fn owners_manage_an_identity_from_the_cli() {
    let f = Fixture::new();
    let me = "--home @laptop --passphrase-file @pass";
    f.cli("init --state-dir @node --passphrase-file @pass")
        .unwrap();
    let server = serve(&f);
    let delivery = f.json("delivery --state-dir @node");
    let endpoint = text(&delivery["endpoint"]);

    assert!(f.json("identity-show --home @laptop")["identity"].is_null());
    assert!(!f.path("laptop").exists());
    assert!(
        f.cli("identity-init laptop --home @node/keys --state-dir @node --passphrase-file @pass")
            .unwrap_err()
            .contains("outside")
    );
    let shown = f.json(&format!(
        "identity-init laptop {me} --mailbox ana --host {endpoint} --days 10"
    ));
    assert_eq!(shown["version"], 1);
    assert_eq!(shown["host"]["endpoint"], endpoint);
    let identity = text(&shown["identity"]).to_owned();
    assert_eq!(
        f.json("identity-show --home @laptop")["identity"],
        identity.as_str()
    );
    assert!(f.cli(&format!("identity-init again {me}")).is_err());
    assert!(
        f.cli("identity-init x --home @node/keys --passphrase-file @pass")
            .is_err()
    );

    let phone =
        f.json("device-request phone --home @phone --passphrase-file @pass --out @phone.req");
    let print = text(&phone["fingerprint"]);
    assert_eq!(f.json("device-inspect @phone.req")["fingerprint"], print);
    assert_eq!(
        f.json("identity-show --home @phone")["this_device"]["fingerprint"],
        print
    );

    assert!(f.cli(&format!("device-enroll @phone.req {me}")).is_err());
    assert!(
        f.cli(&format!(
            "device-enroll @phone.req --fingerprint 0000-1111 {me}"
        ))
        .unwrap_err()
        .contains("fingerprint")
    );
    let enrolled = f.json(&format!(
        "device-enroll @phone.req --fingerprint {print} {me}"
    ));
    assert_eq!(enrolled["version"], 2);
    assert_eq!(enrolled["devices"][1]["fingerprint"], print);
    assert_eq!(enrolled["devices"][0]["this_device"], true);

    let node = f
        .json("device-request cabin --node --home @cabin --passphrase-file @pass --out @cabin.req");
    let join = format!(
        "device-enroll @cabin.req --fingerprint {} {me}",
        text(&node["fingerprint"])
    );
    assert!(f.cli(&join).unwrap_err().contains("explicit consent"));
    assert_eq!(
        f.json(&format!("{join} --allow-node"))["devices"][2]["node"],
        true
    );

    assert!(
        f.cli("identity-publish --home @laptop --state-dir @node")
            .is_err()
    );
    let published = f.json("identity-publish --home @laptop --state-dir @node --owner-passphrase-file @pass --out @dir.json");
    assert!(text(&published["published"]).contains("version 3"));

    let phone_key = net_accessctl::device_key(&f.path("phone"), &f.path("pass")).unwrap();
    let directory: net_access::DeviceDirectory =
        serde_json::from_slice(&std::fs::read(f.path("dir.json")).unwrap()).unwrap();
    assert!(
        directory
            .recipient_keys()
            .unwrap()
            .iter()
            .any(|key| key.key_id == phone_key.key_id())
    );

    assert!(
        f.cli("device-remove phone --home @laptop --passphrase-file @wrong")
            .is_err()
    );
    let removed = f.json(&format!("device-remove phone {me}"));
    assert_eq!(removed["version"], 4);
    assert_eq!(removed["devices"].as_array().unwrap().len(), 2);
    assert!(text(&removed["notice"]).contains("can still read"));

    assert!(
        f.cli(&format!("device-recover {me}"))
            .unwrap_err()
            .contains("--acknowledge-prior-content")
    );
    let recovered = f.json(&format!(
        "device-recover --acknowledge-prior-content --after-version 7 {me}"
    ));
    assert_eq!(recovered["identity"], identity.as_str());
    assert_eq!(recovered["version"], 8);
    assert_eq!(recovered["devices"].as_array().unwrap().len(), 1);
    assert_ne!(
        recovered["devices"][0]["fingerprint"],
        shown["devices"][0]["fingerprint"]
    );
    f.cli("identity-publish --home @laptop --state-dir @node")
        .unwrap();

    drop(server);
    let _server = serve(&f);
    let listed = f.json("--state-dir @node directories");
    assert_eq!(listed[0]["version"], 8);
    assert_eq!(f.json("identity-show --home @laptop")["version"], 8);
    net_accessctl::device_key(&f.path("laptop"), &f.path("pass")).unwrap();
}

#[test]
fn headless_nodes_never_hold_the_owner_key() {
    let f = Fixture::new();
    f.cli("offline-init @owner.pub --owner-dir @owner --passphrase-file @pass")
        .unwrap();
    f.cli("trust-owner @owner.pub --state-dir @node").unwrap();
    let server = serve(&f);
    let delivery = f.json("delivery --state-dir @node");
    let endpoint = text(&delivery["endpoint"]);
    assert!(!f.path("node/access/owner-keystore").exists());
    std::fs::write(f.path("policy"), r#"{"mailboxes":["mail"]}"#).unwrap();
    f.cli("admin-export @export --state-dir @node").unwrap();
    let sign = "offline-sign --owner-dir @owner --export @export --bundle @bundle --";
    assert!(f.cli(&format!("{sign} status")).unwrap().contains("owner="));
    assert!(f.cli(&format!("{sign} remote-disable")).is_err());
    f.cli(&format!(
        "{sign} ingress-set @policy --passphrase-file @pass"
    ))
    .unwrap();
    assert_eq!(f.json("settings --state-dir @node")["sequence"], 0);
    f.cli("admin-submit @bundle --state-dir @node").unwrap();
    assert_eq!(f.json("settings --state-dir @node")["sequence"], 1);
    assert!(
        f.cli("admin-submit @bundle --state-dir @node").is_err(),
        "replayed"
    );

    f.cli(&format!(
        "identity-init laptop --home @me --passphrase-file @pass --mailbox me --host {endpoint}"
    ))
    .unwrap();
    f.cli(&format!(
        "{sign} identity-publish --home @me --owner-passphrase-file @pass"
    ))
    .unwrap();
    f.cli("admin-submit @bundle --state-dir @node").unwrap();
    drop(server);
    let _server = serve(&f);
    assert_eq!(f.json("directories --state-dir @node")[0]["mailbox"], "me");
}

#[test]
fn desktop_invocations_reach_the_identity_commands() {
    let f = Fixture::new();
    f.cli("init --state-dir @node --passphrase-file @pass")
        .unwrap();
    let _server = serve(&f);
    // The same argument shapes the desktop shell issues.
    let run = |line: &str| {
        f.json(&format!(
            "--state-dir @node {line} --home @me --passphrase-file @pass"
        ))
    };
    run("identity-init laptop");
    run("identity-publish --attach");
    run("identity-publish --attach");
    let listed = f.json("--state-dir @node directories");
    assert_eq!(listed[0]["version"], 2);
}
