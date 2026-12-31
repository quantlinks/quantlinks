// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Rejection of forged and out-of-bounds peer messages.

use net_sync::folder::Clock;
use serde_json::{Value, json};

use super::*;
use crate::{Daemon, DaemonConfig, MemoryJournal, MockHostNetwork, NodeRole};

const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const C: &str = "cccccccccccccccccccccccccccccccc";

struct Fixture {
    daemon: Daemon,
    ctx: Arc<Ctx>,
    feature: SyncFolders,
    folder: String,
}

impl Fixture {
    fn new() -> Self {
        let daemon = Daemon::start(
            DaemonConfig::new(
                NodeRole::Desktop,
                Box::new(MockHostNetwork::new()),
                Box::new(MemoryJournal::new()),
            )
            .with_signing_seed([7; 32]),
        )
        .unwrap();
        let ctx = daemon.state().workflow_ctx().unwrap();
        let feature = SyncFolders {
            state: Mutex::new(State {
                saved: Saved::default(),
                maintained: None,
            }),
        };
        let made = feature
            .run(&ctx, "create", json!({ "name": "Shared" }), &[])
            .unwrap();
        let folder = made.value["shared_id"].as_str().unwrap().to_owned();
        Self {
            daemon,
            ctx,
            feature,
            folder,
        }
    }

    fn send(&self, from: &str, op: &str, mut body: Value, payload: &[u8]) -> WfResult<()> {
        body["folder"] = json!(self.folder);
        self.feature.receive(
            &self.ctx,
            Inbound {
                from: from.into(),
                op: op.into(),
                body,
                payload: payload.to_vec(),
            },
        )
    }

    fn invite(&self, extra: Value) -> Value {
        let mut args = extra;
        args["folder"] = json!(self.folder);
        self.feature
            .run(&self.ctx, "invite", args, &[])
            .unwrap()
            .value
    }

    fn token(&self) -> String {
        parse_link(self.invite(json!({}))["link"].as_str().unwrap())
            .unwrap()
            .token
    }

    fn redeem(&self, from: &str, token: &str) -> Option<String> {
        let join = random_id().unwrap();
        self.send(from, "redeem", json!({ "token": token, "join": join }), &[])
            .unwrap();
        let st = locked(&self.feature.state);
        st.get(&self.folder)
            .unwrap()
            .members
            .get(from)
            .map(|m| m.membership.clone())
    }

    fn docs(&self, from: &str, membership: &str, rev: &Revision, body: &[u8]) -> WfResult<()> {
        self.send(
            from,
            "docs",
            json!({ "membership": membership, "batch": random_id().unwrap(), "docs": [rev] }),
            body,
        )
    }

    fn count(&self) -> usize {
        locked(&self.feature.state)
            .get(&self.folder)
            .unwrap()
            .live_count()
    }
}

fn rev(path: &str, author: &str, body: &[u8]) -> Revision {
    Revision::new(
        path,
        Clock::default().next(author).unwrap(),
        author,
        Some(body),
        1,
    )
    .unwrap()
}

#[test]
fn only_members_may_send_documents() {
    let f = Fixture::new();
    let doc = rev("a.txt", B, b"hello");
    assert!(f.docs(B, &random_id().unwrap(), &doc, b"hello").is_err());
    assert!(f.redeem(B, &random_id().unwrap()).is_none());

    let token = f.token();
    let membership = f.redeem(B, &token).unwrap();
    assert!(f.redeem(C, &token).is_none(), "invites are single use");
    assert!(
        f.docs(C, &membership, &rev("c.txt", C, b"x"), b"x")
            .is_err()
    );
    assert!(
        f.docs(B, &membership, &rev("c.txt", C, b"x"), b"x")
            .is_err()
    );
    assert!(f.docs(B, &membership, &doc, b"HELLO").is_err());
    assert!(f.docs(B, &membership, &doc, b"hello!").is_err());
    let mut escape = doc.clone();
    escape.path = "../a.txt".into();
    assert!(f.docs(B, &membership, &escape, b"hello").is_err());
    let mut huge = doc.clone();
    huge.size = MAX_DOCUMENT_BYTES + 1;
    assert!(f.docs(B, &membership, &huge, b"hello").is_err());
    assert_eq!(f.count(), 0);

    f.docs(B, &membership, &doc, b"hello").unwrap();
    f.docs(B, &membership, &doc, b"hello").unwrap();
    assert_eq!(f.count(), 1);

    f.feature
        .run(
            &f.ctx,
            "remove_member",
            json!({ "folder": f.folder, "peer": B }),
            &[],
        )
        .unwrap();
    assert!(
        f.docs(B, &membership, &rev("b.txt", B, b"x"), b"x")
            .is_err()
    );
    let again = f.redeem(B, &f.token()).unwrap();
    assert_ne!(again, membership);
    assert!(
        f.docs(B, &membership, &rev("b.txt", B, b"x"), b"x")
            .is_err()
    );
    assert_eq!(f.count(), 1);
    drop(f.daemon.state().shutdown_all());
}

#[test]
fn invites_expire_and_bind_to_their_peer() {
    let f = Fixture::new();
    let token = f.token();
    {
        let mut st = locked(&f.feature.state);
        st.get_mut(&f.folder).unwrap().invites[0].expires_ms = 0;
    }
    assert!(f.redeem(B, &token).is_none());

    f.invite(json!({ "peer": B }));
    let bound = random_id().unwrap();
    {
        let mut st = locked(&f.feature.state);
        let folder = st.get_mut(&f.folder).unwrap();
        folder.invites.last_mut().unwrap().digest = token_digest(&f.folder, &bound).unwrap();
    }
    assert!(f.redeem(C, &bound).is_none());
    assert!(f.redeem(B, &bound).is_some());

    let revoked = f.invite(json!({}));
    let link = parse_link(revoked["link"].as_str().unwrap()).unwrap();
    f.feature
        .run(
            &f.ctx,
            "revoke_invite",
            json!({ "folder": f.folder, "invite": revoked["id"] }),
            &[],
        )
        .unwrap();
    assert!(f.redeem(C, &link.token).is_none());
    for bad in [
        "p2p://sync?folder=sync-1&invite=abc",
        "p2p://sync/a/b/c?expires=1",
        "https://x",
    ] {
        assert!(parse_link(bad).is_err());
    }
}

#[test]
fn unsolicited_welcomes_and_conflicts_are_bounded() {
    let f = Fixture::new();
    let me = f.ctx.me();
    let other = random_id().unwrap();
    f.feature
        .receive(
            &f.ctx,
            Inbound {
                from: B.into(),
                op: "welcome".into(),
                body: json!({
                    "folder": other, "membership": random_id().unwrap(),
                    "join": random_id().unwrap(), "name": "x", "policy": "prompt",
                    "epoch": 2, "members": { me.clone(): 1 },
                }),
                payload: Vec::new(),
            },
        )
        .unwrap();
    assert!(locked(&f.feature.state).get(&other).is_err());

    let membership = f.redeem(B, &f.token()).unwrap();
    f.feature
        .run(
            &f.ctx,
            "document.write",
            json!({ "folder": f.folder, "path": "n", "text": "mine" }),
            &[],
        )
        .unwrap();
    f.docs(B, &membership, &rev("n", B, b"theirs"), b"theirs")
        .unwrap();
    let list = f
        .feature
        .run(&f.ctx, "conflict.list", json!({}), &[])
        .unwrap()
        .value;
    let conflict = list["conflicts"][0]["id"].clone();
    f.feature
        .run(
            &f.ctx,
            "conflict.resolve",
            json!({ "conflict": conflict, "resolution": "both" }),
            &[],
        )
        .unwrap();
    assert_eq!(f.count(), 2);
}
