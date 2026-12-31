// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Site publication, visibility, fetching, preview, and share link tests.
#![allow(
    clippy::pedantic,
    clippy::nursery,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::disallowed_methods,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::std_instead_of_core,
    clippy::std_instead_of_alloc,
    clippy::shadow_unrelated,
    clippy::shadow_reuse,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::panic_in_result_fn,
    clippy::arbitrary_source_item_ordering,
    clippy::integer_division_remainder_used,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "integration tests drive live daemons"
)]

mod workflow_support;

use std::fs;
use std::io::{Read as _, Write as _};
use std::net::TcpStream;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use workflow_support::{Net, Node, wait};

fn content_dir(net: &Net, name: &str) -> PathBuf {
    let dir = net[0].dir.parent().unwrap().join(name);
    fs::create_dir_all(dir.join("css")).unwrap();
    fs::write(
        dir.join("index.html"),
        "<link rel=stylesheet href=/css/a.css><h1>one</h1>",
    )
    .unwrap();
    fs::write(dir.join("css/a.css"), "h1{color:red}").unwrap();
    dir
}

fn path(dir: &Path) -> String {
    dir.display().to_string()
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn listed(node: &Node, peer: &str) -> Vec<String> {
    let mut ids: Vec<String> = node.call("sites.peer.refresh", json!({ "peer": peer }))["sites"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["title"].as_str().unwrap().to_owned())
        .collect();
    ids.sort();
    ids
}

fn code(node: &Node, link: &Value) -> String {
    let reply = node.call("links.open", json!({ "link": link }));
    assert_eq!(reply["ok"], false, "{reply}");
    reply["error"]["code"].as_str().unwrap().to_owned()
}

fn http(preview: &Value, host: Option<&str>, target: &str) -> Option<(String, Vec<u8>)> {
    let origin = preview["origin"].as_str().unwrap();
    let authority = origin.strip_prefix("http://").unwrap();
    let port: u16 = authority.rsplit(':').next().unwrap().parse().unwrap();
    let url = preview["url"].as_str().unwrap();
    let path = url.split_once("://").unwrap().1;
    let token = path
        .split_once('/')
        .and_then(|(_, rest)| rest.split('/').next())
        .unwrap_or("");
    let target = if token.is_empty() || target.starts_with(&format!("/{token}")) {
        target.to_owned()
    } else {
        format!("/{token}{target}")
    };
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    write!(
        stream,
        "GET {target} HTTP/1.1\r\nHost: {}\r\n\r\n",
        host.unwrap_or(authority)
    )
    .ok()?;
    let mut data = Vec::new();
    stream.read_to_end(&mut data).ok()?;
    let split = data.windows(4).position(|w| w == b"\r\n\r\n")?;
    Some((
        String::from_utf8(data[..split].to_vec()).unwrap(),
        data[split + 4..].to_vec(),
    ))
}

#[test]
fn visibility_fetch_rollback_and_revocation() {
    let mut net = Net::start_with("sites", 3, |_| {});
    let (a, b, c) = (net[0].id.clone(), net[1].id.clone(), net[2].id.clone());
    net[0]
        .state()
        .upsert_contact(&b, "friend", "", &b, 1_000)
        .unwrap();
    net[1]
        .state()
        .upsert_contact(&a, "host", "", &a, 1_000)
        .unwrap();

    let dir = content_dir(&net, "www");
    let big: Vec<u8> = (0..1_500_000_u32).map(|i| (i % 251) as u8).collect();
    fs::write(dir.join("big.bin"), &big).unwrap();

    let public = net[0].call(
        "sites.publish",
        json!({ "path": path(&dir), "title": "public", "visibility": "public" }),
    );
    let friends = net[0].call(
        "sites.publish",
        json!({ "path": path(&dir), "title": "friends" }),
    );
    let chosen = net[0].call(
        "sites.publish",
        json!({ "path": path(&dir), "title": "chosen", "visibility": "selected", "selected": [c] }),
    );
    assert_eq!(friends["visibility"], "contacts");
    assert_eq!(
        public["address"],
        format!("p2p://site/{}/", public["id"].as_str().unwrap())
    );

    // Only the public site enters the shared catalog.
    let catalog = net[0]
        .state()
        .local_service_catalog(1_000)
        .unwrap()
        .unwrap();
    let advertised: Vec<&str> = catalog
        .descriptors()
        .iter()
        .filter(|d| d.locator.starts_with("p2p://site/"))
        .map(|d| d.label.as_str())
        .collect();
    assert_eq!(advertised, ["public"]);

    assert_eq!(listed(&net[1], &a), ["friends", "public"]);
    assert_eq!(listed(&net[2], &a), ["chosen", "public"]);
    assert_eq!(code(&net[2], &friends["address"]), "not_found");
    assert_eq!(code(&net[1], &chosen["address"]), "not_found");

    // A non-contact fetches a multi-chunk asset and browses a preview.
    let (_, bytes) = net[2].call_bytes(
        "sites.fetch",
        json!({ "id": chosen["id"], "path": "/big.bin" }),
        &[],
    );
    assert_eq!(bytes, big);
    let opened = net[2].call(
        "links.open",
        json!({ "link": chosen["address"], "preview": true }),
    );
    assert_eq!(opened["ok"], true, "{opened}");
    let preview = opened["preview"].clone();
    let (head, body) = http(&preview, None, "/css/a.css").unwrap();
    assert!(head.starts_with("HTTP/1.1 200"));
    assert!(head.contains("Content-Security-Policy: sandbox allow-scripts; default-src 'none'"));
    assert_eq!(body, b"h1{color:red}");

    // Withdrawing access hides the site and closes the viewer's preview.
    net[0].call(
        "sites.set_visibility",
        json!({ "id": chosen["id"], "visibility": "selected", "selected": [b] }),
    );
    wait("pushed listing change", || {
        let list = net[2].call("sites.peer.list", json!({ "peer": a }));
        (list["sites"].as_array().unwrap().len() == 1).then_some(())
    });
    wait("preview closed", || {
        http(&preview, None, "/").is_none().then_some(())
    });
    assert_eq!(code(&net[2], &chosen["address"]), "not_found");
    net[0].call(
        "sites.set_visibility",
        json!({ "id": public["id"], "visibility": "contacts" }),
    );
    let catalog = net[0]
        .state()
        .local_service_catalog(1_000)
        .unwrap()
        .unwrap();
    assert!(
        !catalog
            .descriptors()
            .iter()
            .any(|d| d.locator.starts_with("p2p://site/"))
    );

    // Shares: fetch, recipient restriction, expiry, revocation.
    let (share, _) = net[0].call_bytes("shares.create", json!({ "name": "big.bin" }), &big);
    let (reply, bytes) = net[2].call_bytes("links.open", json!({ "link": share["link"] }), &[]);
    assert_eq!(reply["share"]["name"], "big.bin");
    assert_eq!(bytes, big);
    let (only, _) = net[0].call_bytes(
        "shares.create",
        json!({ "name": "n.txt", "recipients": [b] }),
        b"hi",
    );
    assert_eq!(code(&net[2], &only["link"]), "not_found");
    let (brief, _) = net[0].call_bytes(
        "shares.create",
        json!({ "name": "t.txt", "ttl_ms": 1 }),
        b"x",
    );
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert_eq!(code(&net[1], &brief["link"]), "expired");
    net[0].call("shares.revoke", json!({ "id": share["id"] }));
    assert_eq!(code(&net[2], &share["link"]), "revoked");

    // Rollback: restore the publisher's older state.
    let state = net[0].dir.join("workflows");
    let backup = net[0].dir.parent().unwrap().join("backup");
    copy(&state, &backup);
    fs::write(dir.join("index.html"), "<h1>two</h1>").unwrap();
    let second = net[0].call("sites.republish", json!({ "id": friends["id"] }));
    assert_eq!(second["id"], friends["id"]);
    assert_eq!(second["sequence"], 2);
    let (_, body) = net[1].call_bytes("links.open", json!({ "link": friends["address"] }), &[]);
    assert_eq!(body, b"<h1>two</h1>");

    net[0].stop();
    fs::remove_dir_all(&state).unwrap();
    copy(&backup, &state);
    net[1].restart();
    net[0].start();
    net.wait_online();
    assert_eq!(code(&net[1], &friends["address"]), "rollback");
    let list = net[1].call("sites.peer.refresh", json!({ "peer": a }));
    assert_eq!(list["rejected"], json!([friends["id"]]));

    net[0].call("sites.republish", json!({ "id": friends["id"] }));
    net[0].call("sites.unpublish", json!({ "id": friends["id"] }));
    assert_eq!(code(&net[1], &friends["address"]), "unpublished");
    assert_eq!(code(&net[2], &friends["address"]), "not_found");

    net[1].call("policy.block", json!({ "peer": a }));
    assert_eq!(code(&net[1], &public["address"]), "blocked");
    let list = net[1].call("sites.peer.list", json!({ "peer": a }));
    assert_eq!(list["sites"], json!([]));
}

#[test]
fn publish_accepts_home_relative_paths() {
    let net = Net::start("sites-home", 1);
    let missing = format!("~/__quantlinks_missing_site_{}__", std::process::id());
    let error = net[0]
        .try_call("sites.publish", json!({ "path": missing }))
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("cannot read the selected path"),
        "home-relative path was not expanded: {error}"
    );
}

#[test]
fn local_publication_preview_and_links() {
    let mut net = Net::start("sites-local", 1);
    let dir = content_dir(&net, "www");
    fs::write(dir.join(".env"), "secret").unwrap();
    let node = &net[0];

    let refused = |target: &Path| {
        node.try_call("sites.publish", json!({ "path": path(target) }))
            .unwrap_err()
            .to_string()
    };
    assert!(refused(&node.dir).contains("[denied]"));
    assert!(refused(node.dir.parent().unwrap()).contains("[denied]"));
    assert!(refused(Path::new("relative")).contains("[invalid_path]"));
    #[cfg(unix)]
    {
        let link = dir.join("leak");
        std::os::unix::fs::symlink("/etc/hosts", &link).unwrap();
        assert!(refused(&dir).contains("symbolic link"));
        fs::remove_file(link).unwrap();
    }

    let site = node.call("sites.publish", json!({ "path": path(&dir) }));
    assert_eq!(site["title"], "www");
    assert_eq!(site["asset_count"], 2);
    assert_eq!(site["skipped_hidden"], 1);

    let preview = node.call("sites.preview_open", json!({ "id": site["id"] }));
    assert!(preview["origin"].as_str().unwrap().contains("127.0.0.1:"));
    let (head, _) = http(&preview, None, "/").unwrap();
    assert!(head.contains("text/html"));
    assert!(head.contains("connect-src 'none'"));
    let (head, _) = http(&preview, Some("127.0.0.1"), "/").unwrap();
    assert!(head.starts_with("HTTP/1.1 421"));
    let (head, _) = http(&preview, None, "/.env").unwrap();
    assert!(head.starts_with("HTTP/1.1 404"));
    let (head, _) = http(&preview, None, "/css").unwrap();
    assert!(head.starts_with("HTTP/1.1 404"));
    node.call(
        "sites.preview_close",
        json!({ "preview_id": preview["preview_id"] }),
    );
    wait("preview closed", || {
        http(&preview, None, "/").is_none().then_some(())
    });

    let share = node.call(
        "shares.create",
        json!({ "path": path(&dir.join("css/a.css")) }),
    );
    let (_, body) = node.call_bytes("shares.fetch", json!({ "link": share["link"] }), &[]);
    assert_eq!(body, b"h1{color:red}");

    let daemon = node.daemon();
    let created = daemon
        .api()
        .mutate_workspace_extras(net_api::MutateWorkspaceExtrasRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            action: "share_create".into(),
            id: String::new(),
            kind: "file".into(),
            target: path(&dir.join("css/a.css")),
            label: "Old".into(),
            name: String::new(),
            conflict_policy: String::new(),
            expires_at_ms: 0,
            resolution: String::new(),
            idempotency_key: "legacy".into(),
        })
        .unwrap();
    let legacy = format!("p2p://share/{}", created.share_links[0].id);
    let (reply, body) = node.call_bytes("links.open", json!({ "link": legacy }), &[]);
    assert_eq!(reply["share"]["legacy"], true);
    assert_eq!(body, b"h1{color:red}");

    assert_eq!(
        code(node, &json!("p2p://share/share-999")),
        "legacy_not_found"
    );
    assert_eq!(code(node, &json!("nonsense")), "invalid_link");
    assert_eq!(code(node, &json!("p2p://other/x")), "unsupported_link");
    let offline = format!("p2p://site/{}/", "ab".repeat(32));
    assert_eq!(code(node, &json!(offline)), "peer_offline");
    let other = "cd".repeat(16);
    let contact = node.call(
        "links.open",
        json!({ "link": format!("p2p://contact?peer={other}&endpoint={other}") }),
    );
    assert_eq!(contact["kind"], "contact");
    assert_eq!(contact["ok"], true, "{contact}");
    let text = format!("é see ({}).", site["address"].as_str().unwrap());
    let found = node.call("links.list", json!({ "text": text }));
    assert_eq!(found["links"][0]["start"], 7);
    assert_eq!(found["links"][0]["link"], site["address"]);

    net[0].restart();
    let sites = net[0].call("sites.list", json!({}));
    assert_eq!(sites["sites"][0]["id"], site["id"]);
    net[0].call("sites.unpublish", json!({ "id": site["id"] }));
    let left = fs::read_dir(net[0].dir.join("workflows/sites"))
        .unwrap()
        .count();
    assert_eq!(left, 0);
}
