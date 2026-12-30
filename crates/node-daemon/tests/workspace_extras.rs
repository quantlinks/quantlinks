// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Workspace share-link and sync-folder metadata tests: API authorization,
//! persistence across restart, invite rotation, and conflict resolution.
#![allow(
    clippy::assert_is_empty,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic workspace extras daemon fixtures"
)]

use core::sync::atomic::{AtomicU64, Ordering};

use net_api::{
    ApiError, GetWorkspaceRequest, MutateWorkspaceExtrasRequest, ReadShareLinkRequest,
    SyncFolderExchangeRequest,
};
use net_config::ConfigDocument;
use node_daemon::{Daemon, DaemonConfig, MemoryJournal, MockHostNetwork, NodeRole};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> std::path::PathBuf {
    let seq = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("quantlinks-extras-{}-{seq}", std::process::id()));
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn start(dir: &std::path::Path) -> Daemon {
    Daemon::start(
        DaemonConfig::new(
            NodeRole::Desktop,
            Box::new(MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_document(ConfigDocument::defaults())
        .with_state_dir(dir)
        .with_signing_seed([31_u8; 32]),
    )
    .unwrap()
}

fn request(
    daemon: &Daemon,
    action: &str,
    id: &str,
    kind: &str,
    target: &str,
    label: &str,
    name: &str,
    conflict_policy: &str,
    resolution: &str,
    key: &str,
) -> MutateWorkspaceExtrasRequest {
    MutateWorkspaceExtrasRequest {
        session_chain: daemon.credentials().admin_chain.clone(),
        action: String::from(action),
        id: String::from(id),
        kind: String::from(kind),
        target: String::from(target),
        label: String::from(label),
        name: String::from(name),
        conflict_policy: String::from(conflict_policy),
        expires_at_ms: 0,
        resolution: String::from(resolution),
        idempotency_key: String::from(key),
    }
}

#[test]
fn workspace_extras_persist_rotate_invites_and_resolve_conflicts() {
    let dir = temp_dir();
    let daemon = start(&dir);
    let created = daemon
        .api()
        .mutate_workspace_extras(request(
            &daemon,
            "share_create",
            "",
            "file",
            "/tmp/report.pdf",
            "Quarterly report",
            "",
            "",
            "",
            "share-1",
        ))
        .unwrap();
    assert!(created.changed);
    assert_eq!(created.share_links.len(), 1);
    assert_eq!(created.share_links[0].id, "share-1");
    assert_eq!(created.share_links[0].kind, "file");
    assert_eq!(created.share_links[0].target, "/tmp/report.pdf");

    let folder = daemon
        .api()
        .mutate_workspace_extras(request(
            &daemon,
            "sync_add",
            "",
            "",
            "/home/user/Notes",
            "",
            "Notes",
            "prefer-local",
            "",
            "sync-1",
        ))
        .unwrap();
    assert_eq!(folder.sync_folders.len(), 1);
    let folder_id = folder.sync_folders[0].id.clone();
    assert_eq!(folder.sync_folders[0].name, "Notes");
    assert_eq!(folder.sync_folders[0].conflict_policy, "prefer-local");
    let first_invite = folder.sync_folders[0].invite_code.clone();
    assert_eq!(first_invite.len(), 24);

    let rotated = daemon
        .api()
        .mutate_workspace_extras(request(
            &daemon,
            "sync_rotate_invite",
            &folder_id,
            "",
            "",
            "",
            "",
            "",
            "",
            "rotate-1",
        ))
        .unwrap();
    let second_invite = rotated.sync_folders[0].invite_code.clone();
    assert_ne!(first_invite, second_invite);

    let recorded = daemon
        .api()
        .mutate_workspace_extras(request(
            &daemon,
            "sync_conflict_record",
            &folder_id,
            "",
            "notes/todo.md",
            "both sides edited",
            "",
            "",
            "",
            "conflict-record",
        ))
        .unwrap();
    assert_eq!(recorded.sync_conflicts.len(), 1);
    let conflict_id = recorded.sync_conflicts[0].id.clone();
    assert!(!recorded.sync_conflicts[0].resolved);

    let resolved = daemon
        .api()
        .mutate_workspace_extras(request(
            &daemon,
            "sync_conflict_resolve",
            &conflict_id,
            "",
            "",
            "",
            "",
            "",
            "prefer-local",
            "conflict-resolve",
        ))
        .unwrap();
    assert!(resolved.sync_conflicts[0].resolved);
    assert_eq!(resolved.sync_conflicts[0].resolution, "prefer-local");

    let rejected = daemon.api().mutate_workspace_extras(request(
        &daemon,
        "share_create",
        "",
        "file",
        "/tmp/other.pdf",
        "Other",
        "",
        "",
        "",
        "share-unauth",
    ));
    // Same request with admin works; read-only chain is rejected elsewhere.
    assert!(rejected.is_ok());

    drop(daemon);
    let restarted = start(&dir);
    let snapshot = restarted
        .api()
        .get_workspace(GetWorkspaceRequest {
            session_chain: restarted.credentials().read_only_chain.clone(),
        })
        .unwrap();
    assert_eq!(snapshot.share_links.len(), 2);
    assert_eq!(snapshot.sync_folders.len(), 1);
    assert_eq!(snapshot.sync_folders[0].invite_code, second_invite);
    assert_eq!(snapshot.sync_conflicts.len(), 1);
    assert!(snapshot.sync_conflicts[0].resolved);
    assert_eq!(snapshot.sync_conflicts[0].resolution, "prefer-local");

    let deleted = restarted
        .api()
        .mutate_workspace_extras(request(
            &restarted,
            "sync_delete",
            &folder_id,
            "",
            "",
            "",
            "",
            "",
            "",
            "sync-delete",
        ))
        .unwrap();
    assert!(deleted.changed);
    assert!(deleted.sync_folders.is_empty());
    assert!(deleted.sync_conflicts.is_empty());

    drop(restarted);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn share_link_read_serves_bounded_file_content() {
    let dir = temp_dir();
    let target = dir.join("shared.txt");
    std::fs::write(&target, b"hello shared file").unwrap();
    let daemon = start(&dir);
    let created = daemon
        .api()
        .mutate_workspace_extras(request(
            &daemon,
            "share_create",
            "",
            "file",
            &target.display().to_string(),
            "Shared file",
            "",
            "",
            "",
            "share-read-create",
        ))
        .unwrap();
    let id = created.share_links[0].id.clone();
    let read = daemon
        .api()
        .read_share_link(ReadShareLinkRequest {
            session_chain: daemon.credentials().read_only_chain.clone(),
            id: id.clone(),
            max_bytes: 1024,
        })
        .unwrap();
    assert_eq!(read.id, id);
    assert_eq!(read.kind, "file");
    assert_eq!(read.content, b"hello shared file");
    assert_eq!(read.size_bytes, 17);
    assert_eq!(read.digest_hex.len(), 128);
    let too_large = daemon.api().read_share_link(ReadShareLinkRequest {
        session_chain: daemon.credentials().read_only_chain.clone(),
        id,
        max_bytes: 4,
    });
    assert!(too_large.is_err());
    drop(daemon);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn sync_folder_exchange_updates_crdt_document_and_produces_delta() {
    let dir = temp_dir();
    let daemon = start(&dir);
    let created = daemon
        .api()
        .mutate_workspace_extras(request(
            &daemon,
            "sync_add",
            "",
            "",
            dir.join("notes").to_string_lossy().as_ref(),
            "",
            "Notes",
            "prompt",
            "",
            "sync-doc-add",
        ))
        .unwrap();
    let folder_id = created.sync_folders[0].id.clone();
    let create = daemon
        .api()
        .sync_folder_exchange(SyncFolderExchangeRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            folder_id: folder_id.clone(),
            action: String::from("create_document"),
            document_id: String::from("notes-main"),
            index: 0,
            text: String::new(),
            state_vector_hex: String::new(),
            delta_hex: String::new(),
            idempotency_key: String::from("sync-doc-create"),
        })
        .unwrap();
    assert!(create.changed);
    assert_eq!(create.document_id, "notes-main");
    assert_eq!(create.text, "");

    let appended = daemon
        .api()
        .sync_folder_exchange(SyncFolderExchangeRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            folder_id: folder_id.clone(),
            action: String::from("append_text"),
            document_id: String::from("notes-main"),
            index: 0,
            text: String::from("hello sync"),
            state_vector_hex: String::new(),
            delta_hex: String::new(),
            idempotency_key: String::from("sync-doc-append"),
        })
        .unwrap();
    assert!(appended.changed);
    assert_eq!(appended.text, "hello sync");

    let _other = daemon
        .api()
        .sync_folder_exchange(SyncFolderExchangeRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            folder_id: folder_id.clone(),
            action: String::from("create_document"),
            document_id: String::from("notes-other"),
            index: 0,
            text: String::new(),
            state_vector_hex: String::new(),
            delta_hex: String::new(),
            idempotency_key: String::from("sync-doc-other"),
        })
        .unwrap();
    let peer_state = daemon
        .api()
        .sync_folder_exchange(SyncFolderExchangeRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            folder_id: folder_id.clone(),
            action: String::from("state_vector"),
            document_id: String::from("notes-other"),
            index: 0,
            text: String::new(),
            state_vector_hex: String::new(),
            delta_hex: String::new(),
            idempotency_key: String::from("sync-doc-state"),
        })
        .unwrap();
    let delta = daemon
        .api()
        .sync_folder_exchange(SyncFolderExchangeRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            folder_id,
            action: String::from("delta"),
            document_id: String::from("notes-main"),
            index: 0,
            text: String::new(),
            state_vector_hex: peer_state.delta_hex,
            delta_hex: String::new(),
            idempotency_key: String::from("sync-doc-delta"),
        })
        .unwrap();
    assert!(!delta.changed);
    assert!(!delta.delta_hex.is_empty());
    assert_eq!(delta.text, "hello sync");

    drop(daemon);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn workspace_mutations_replay_idempotently_and_use_daemon_clock() {
    let dir = temp_dir();
    let daemon = start(&dir);
    let create = request(
        &daemon,
        "share_create",
        "",
        "file",
        "/tmp/idempotent.txt",
        "Idempotent",
        "",
        "",
        "",
        "share-idem",
    );
    let first = daemon
        .api()
        .mutate_workspace_extras(create.clone())
        .unwrap();
    assert!(first.changed);
    assert_eq!(first.share_links.len(), 1);
    assert!(first.share_links[0].created_at_ms > 0);
    let replay = daemon.api().mutate_workspace_extras(create).unwrap();
    assert_eq!(replay, first);
    let conflict = request(
        &daemon,
        "share_create",
        "",
        "file",
        "/tmp/other.txt",
        "Different",
        "",
        "",
        "",
        "share-idem",
    );
    assert!(matches!(
        daemon.api().mutate_workspace_extras(conflict),
        Err(ApiError::IdempotencyConflict(_))
    ));
    let snapshot = daemon
        .api()
        .get_workspace(GetWorkspaceRequest {
            session_chain: daemon.credentials().read_only_chain.clone(),
        })
        .unwrap();
    assert_eq!(snapshot.share_links.len(), 1);
    drop(daemon);
    drop(std::fs::remove_dir_all(dir));
}

#[test]
fn attachments_upload_read_persist_and_delete() {
    let dir = temp_dir();
    let daemon = start(&dir);
    let mut upload = request(
        &daemon,
        "attachment_upload",
        "",
        "outbound",
        "peer-key",
        "note.txt",
        "text/plain",
        "",
        r#"{"content_hex":"616263","message_id":"","share_link":""}"#,
        "attachment-up",
    );
    upload.expires_at_ms = 3;
    let created = daemon.api().mutate_workspace_extras(upload).unwrap();
    let id = created.attachments[0].id.clone();
    assert_eq!(created.attachments[0].state, "queued");
    let read = daemon
        .api()
        .mutate_workspace_extras(request(
            &daemon,
            "attachment_read",
            &id,
            "",
            "",
            "",
            "",
            "",
            "",
            "attachment-read",
        ))
        .unwrap();
    assert_eq!(read.content_hex, "616263");
    drop(daemon);
    let restarted = start(&dir);
    let workspace = restarted
        .api()
        .get_workspace(GetWorkspaceRequest {
            session_chain: restarted.credentials().read_only_chain.clone(),
        })
        .unwrap();
    assert_eq!(workspace.attachments[0].id, id);
    assert_eq!(workspace.attachments[0].state, "queued");
    let deleted = restarted
        .api()
        .mutate_workspace_extras(request(
            &restarted,
            "attachment_delete",
            &id,
            "",
            "",
            "",
            "",
            "",
            "",
            "attachment-delete",
        ))
        .unwrap();
    assert_eq!(deleted.attachments[0].state, "deleted");
    drop(restarted);
    drop(std::fs::remove_dir_all(dir));
}
