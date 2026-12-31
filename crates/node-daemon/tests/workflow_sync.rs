// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Sync folder invites, exchange, conflicts, and membership across daemons.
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

use std::path::PathBuf;

use net_api::{GetWorkspaceRequest, MutateWorkspaceExtrasRequest, SyncFolderExchangeRequest};
use serde_json::{Value, json};
use workflow_support::{Net, Node, wait};

fn write(node: &Node, folder: &Value, path: &str, text: &str) -> Value {
    node.call(
        "sync.document.write",
        json!({ "folder": folder, "path": path, "text": text }),
    )
}

fn read(node: &Node, folder: &Value, path: &str) -> Option<String> {
    node.state()
        .workflow(
            "sync.document.read",
            json!({ "folder": folder, "path": path }),
            &[],
        )
        .ok()
        .map(|(_, bytes)| String::from_utf8_lossy(&bytes).into_owned())
}

#[track_caller]
fn expect(net: &Net, index: usize, folder: &Value, path: &str, text: &str) {
    let node = &net[index];
    let peer = usize::from(index == 0);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(40);
    loop {
        if read(node, folder, path).as_deref() == Some(text) {
            return;
        }
        if std::time::Instant::now() >= deadline {
            panic!(
                "timed out waiting for {path} = {text} on node {index}; status={}; folder={}; peer_folder={}; peer_status={}",
                node.call("system.status", json!({})),
                folder_state(node, folder),
                folder_state(&net[peer], folder),
                net[peer].call("system.status", json!({})),
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

fn folder_state(node: &Node, folder: &Value) -> Value {
    node.call("sync.get", json!({ "folder": folder }))
}

fn joined(node: &Node, folder: &Value) {
    wait("joined", || {
        node.try_call("sync.get", json!({ "folder": folder }))
            .ok()
            .filter(|f| f["state"] == "active")
    });
}

fn join(owner: &Node, guest: &Node, folder: &Value) {
    let invite = owner.call("sync.invite", json!({ "folder": folder }));
    guest.call("sync.join", json!({ "link": invite["link"] }));
    joined(guest, folder);
}

#[track_caller]
fn conflict(net: &Net, index: usize) -> Value {
    let node = &net[index];
    let peer = usize::from(index == 0);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(40);
    loop {
        if let Some(first) = node.call("sync.conflict.list", json!({}))["conflicts"]
            .as_array()
            .unwrap()
            .first()
            .cloned()
        {
            return first;
        }
        if std::time::Instant::now() >= deadline {
            panic!(
                "timed out waiting for conflict on node {index}; status={}; folder={}; peer_folder={}; peer_status={}; peer_conflicts={}",
                node.call("system.status", json!({})),
                node.call("sync.list", json!({})),
                net[peer].call("sync.list", json!({})),
                net[peer].call("system.status", json!({})),
                net[peer].call("sync.conflict.list", json!({})),
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

fn offline(node: &Node) {
    node.state().pause_connectivity("test", 1).unwrap();
}

fn online(node: &Node) {
    node.state().resume_connectivity().unwrap();
}

fn extras(
    node: &Node,
    action: &str,
    id: &str,
    target: &str,
    resolution: &str,
) -> net_api::MutateWorkspaceExtrasResponse {
    let daemon = node.daemon();
    daemon
        .api()
        .mutate_workspace_extras(MutateWorkspaceExtrasRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            action: action.into(),
            id: id.into(),
            kind: String::new(),
            target: target.into(),
            label: String::new(),
            name: "Legacy".into(),
            conflict_policy: "prompt".into(),
            expires_at_ms: 0,
            resolution: resolution.into(),
            idempotency_key: format!("{action}-{id}-{target}-{resolution}"),
        })
        .unwrap()
}

fn legacy(node: &Node, folder: &str, action: &str, text: &str, key: &str) -> String {
    let daemon = node.daemon();
    daemon
        .api()
        .sync_folder_exchange(SyncFolderExchangeRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            folder_id: folder.into(),
            action: action.into(),
            document_id: "notes".into(),
            index: 0,
            text: text.into(),
            state_vector_hex: String::new(),
            delta_hex: String::new(),
            idempotency_key: key.into(),
        })
        .unwrap()
        .text
}

#[test]
fn members_join_exchange_catch_up_and_leave() {
    let mut net = Net::start("sync-members", 3);
    let (b, c) = (net[1].id.clone(), net[2].id.clone());
    let made = net[0].call("sync.create", json!({ "name": "Team" }));
    let f = made["shared_id"].clone();
    write(&net[0], &f, "plan/a.txt", "one");

    // Bearer invite, single use.
    let invite = net[0].call("sync.invite", json!({ "folder": made["id"] }));
    let preview = net[1].call("sync.invite.preview", json!({ "link": invite["link"] }));
    assert_eq!(preview["owner"], net[0].id.as_str());
    net[1].call("sync.join", json!({ "link": invite["link"] }));
    joined(&net[1], &f);
    expect(&net, 1, &f, "plan/a.txt", "one");
    net[2].call("sync.join", json!({ "link": invite["link"] }));
    wait("reuse refused", || {
        (net[2].call("sync.list", json!({}))["joins"][0]["state"] == "refused").then_some(())
    });

    // Directed invite through the request inbox.
    net[0].call("sync.invite", json!({ "folder": f, "peer": c }));
    net[2].decline("sync_invite");
    wait("declined", || {
        folder_state(&net[0], &f)["invites"]
            .as_array()
            .unwrap()
            .is_empty()
            .then_some(())
    });
    net[0].call("sync.invite", json!({ "folder": f, "peer": c }));
    net[2].accept("sync_invite");
    joined(&net[2], &f);
    assert!(
        net[1]
            .try_call("sync.invite", json!({ "folder": f }))
            .is_err()
    );

    // Member to member, including a large binary document.
    let big = vec![0xab_u8; 600_000];
    net[1].call_bytes(
        "sync.document.write",
        json!({ "folder": f, "path": "big.bin" }),
        &big,
    );
    let got = wait("big", || {
        net[2]
            .state()
            .workflow(
                "sync.document.read",
                json!({ "folder": f, "path": "big.bin" }),
                &[],
            )
            .ok()
    });
    assert_eq!(got.1, big);

    // Edits made while a member is down arrive after it returns.
    net[2].stop();
    write(&net[1], &f, "plan/a.txt", "two");
    net[0].call(
        "sync.document.delete",
        json!({ "folder": f, "path": "big.bin" }),
    );
    expect(&net, 0, &f, "plan/a.txt", "two");
    net[0].restart();
    net[2].start();
    expect(&net, 2, &f, "plan/a.txt", "two");
    wait("deleted", || {
        read(&net[2], &f, "big.bin").is_none().then_some(())
    });

    // A member removed while away cannot push its edits.
    offline(&net[2]);
    write(&net[2], &f, "late.txt", "late");
    net[0].call("sync.remove_member", json!({ "folder": f, "peer": c }));
    online(&net[2]);
    wait("removed", || {
        (folder_state(&net[2], &f)["state"] == "removed").then_some(())
    });
    assert!(
        net[2]
            .try_call(
                "sync.document.write",
                json!({ "folder": f, "path": "x", "text": "x" })
            )
            .is_err()
    );
    assert!(read(&net[0], &f, "late.txt").is_none());

    net[1].call("sync.leave", json!({ "folder": f }));
    wait("left", || {
        (folder_state(&net[0], &f)["member_count"] == 1).then_some(())
    });

    join(&net[0], &net[1], &f);
    net[0].call("policy.block", json!({ "peer": b }));
    assert_eq!(folder_state(&net[0], &f)["member_count"], 1);
    net[0].call("policy.unblock", json!({ "peer": b }));
    wait("removed after unblock", || {
        (folder_state(&net[1], &f)["state"] == "removed").then_some(())
    });
}

#[test]
fn conflict_policies_converge() {
    let net = Net::start("sync-conflicts", 2);
    let f = net[0].call(
        "sync.create",
        json!({ "name": "Docs", "conflict_policy": "prefer-local" }),
    )["shared_id"]
        .clone();
    write(&net[0], &f, "d.txt", "base");
    join(&net[0], &net[1], &f);
    expect(&net, 1, &f, "d.txt", "base");

    let diverge = |owner: &str, member: &str| {
        offline(&net[1]);
        write(&net[0], &f, "d.txt", owner);
        write(&net[1], &f, "d.txt", member);
        online(&net[1]);
    };
    diverge("owner-1", "member-1");
    expect(&net, 1, &f, "d.txt", "owner-1");

    net[0].call(
        "sync.set_policy",
        json!({ "folder": f, "conflict_policy": "prefer-remote" }),
    );
    diverge("owner-2", "member-2");
    expect(&net, 0, &f, "d.txt", "member-2");
    let history = net[0].call("sync.conflict.list", json!({ "folder": f }));
    assert_eq!(history["history"].as_array().unwrap().len(), 2);

    net[0].call(
        "sync.set_policy",
        json!({ "folder": f, "conflict_policy": "prompt" }),
    );
    wait("policy", || {
        (folder_state(&net[1], &f)["conflict_policy"] == "prompt").then_some(())
    });
    diverge("owner-3", "member-3");
    let held = conflict(&net, 0);
    let (_, remote) = net[0].call_bytes(
        "sync.conflict.read",
        json!({ "conflict": held["id"], "side": "remote" }),
        &[],
    );
    assert_eq!(remote, b"member-3");
    let theirs = conflict(&net, 1);
    net[1].call(
        "sync.conflict.resolve",
        json!({ "conflict": theirs["id"], "resolution": "local" }),
    );
    expect(&net, 0, &f, "d.txt", "member-3");
    wait("settled", || {
        (folder_state(&net[1], &f)["conflict_count"] == 0).then_some(())
    });

    // The workspace API settles the same conflicts.
    diverge("owner-4", "member-4");
    conflict(&net, 0);
    let daemon = net[0].daemon();
    let workspace = daemon
        .api()
        .get_workspace(GetWorkspaceRequest {
            session_chain: daemon.credentials().read_only_chain.clone(),
        })
        .unwrap();
    let record = workspace
        .sync_conflicts
        .iter()
        .find(|c| !c.resolved)
        .unwrap();
    extras(
        &net[0],
        "sync_conflict_resolve",
        &record.id,
        "",
        "prefer-remote",
    );
    expect(&net, 0, &f, "d.txt", "member-4");
    expect(&net, 1, &f, "d.txt", "member-4");

    // Blocking the owner detaches the member.
    net[1].call("policy.block", json!({ "peer": net[0].id }));
    assert_eq!(folder_state(&net[1], &f)["state"], "blocked");
}

#[test]
fn directories_and_legacy_documents_sync() {
    let net = Net::start("sync-dirs", 2);
    let dir = |i: usize| -> PathBuf {
        let path = net[i].dir.parent().unwrap().join(format!("share{i}"));
        std::fs::create_dir_all(path.join("sub")).unwrap();
        path
    };
    let (left, right) = (dir(0), dir(1));
    std::fs::write(left.join("sub/file.txt"), "from disk").unwrap();
    std::fs::write(left.join(".hidden"), "secret").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("/etc/hosts", left.join("link")).unwrap();

    for bad in [
        net[0].dir.display().to_string(),
        "relative".into(),
        "/".into(),
    ] {
        assert!(
            net[0]
                .try_call("sync.create", json!({ "name": "Bad", "local_path": bad }))
                .is_err()
        );
    }
    let f = net[0].call("sync.create", json!({ "name": "Disk", "local_path": left }))["shared_id"]
        .clone();
    assert_eq!(folder_state(&net[0], &f)["document_count"], 1);
    assert!(
        net[0]
            .try_call(
                "sync.create",
                json!({ "name": "Again", "local_path": left.join("sub") })
            )
            .is_err()
    );
    for bad in ["../escape", "/abs", ".git/config"] {
        assert!(
            net[0]
                .try_call(
                    "sync.document.write",
                    json!({ "folder": f, "path": bad, "text": "x" })
                )
                .is_err()
        );
    }
    assert!(
        net[0]
            .state()
            .workflow(
                "sync.document.write",
                json!({ "folder": f, "path": "huge" }),
                &vec![1; 1024 * 1024 + 1]
            )
            .is_err()
    );

    let invite = net[0].call("sync.invite", json!({ "folder": f }));
    net[1].call(
        "sync.join",
        json!({ "link": invite["link"], "local_path": right }),
    );
    wait("on disk", || {
        (std::fs::read_to_string(right.join("sub/file.txt")).ok()? == "from disk").then_some(())
    });
    std::fs::write(right.join("reply.txt"), "reply").unwrap();
    std::fs::remove_file(right.join("sub/file.txt")).unwrap();
    wait("reply on disk", || {
        left.join("reply.txt").exists().then_some(())
    });
    wait("removal on disk", || {
        (!left.join("sub/file.txt").exists()).then_some(())
    });

    // Expiry is enforced before and at redemption.
    let short = net[0].call("sync.invite", json!({ "folder": f, "ttl_ms": 1000 }));
    wait("expired", || {
        (net[1].call("sync.invite.preview", json!({ "link": short["link"] }))["expired"] == true)
            .then_some(())
    });
    assert!(
        net[1]
            .try_call("sync.join", json!({ "link": short["link"] }))
            .is_err()
    );

    // Folders and documents from the workspace API take part.
    let created = extras(&net[0], "sync_add", "", "/home/user/Notes", "");
    let local = created
        .sync_folders
        .iter()
        .find(|r| r.name == "Legacy")
        .unwrap()
        .id
        .clone();
    legacy(&net[0], &local, "create_document", "", "k1");
    legacy(&net[0], &local, "append_text", "hello", "k2");
    let view = folder_state(&net[0], &json!(local));
    assert_eq!(view["storage"], "managed");
    let g = view["shared_id"].clone();
    join(&net[0], &net[1], &g);
    expect(&net, 1, &g, "notes", "hello");
    write(&net[1], &g, "notes", "world");
    expect(&net, 0, &g, "notes", "world");
    assert_eq!(legacy(&net[0], &local, "append_text", ">", "k3"), ">world");
    expect(&net, 1, &g, "notes", ">world");
    extras(&net[0], "sync_delete", &local, "", "");
    wait("closed", || {
        (folder_state(&net[1], &g)["state"] == "closed").then_some(())
    });
}
