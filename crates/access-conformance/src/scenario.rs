// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! The reference scenario, run against any `netd` executable.

use std::fs;
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use serde_json::{Value, json};

use crate::content::{Device, Header};
use crate::session::{Credentials, Pairing, Session, admin, now, refuses_version};
use crate::*;

struct Node {
    binary: PathBuf,
    dir: PathBuf,
    child: Option<Child>,
    owner: Signer,
    service: Vec<u8>,
}

fn rule(capability: &str, kind: &str, id: Option<&str>) -> Value {
    json!({"capability": capability, "resources": [{"kind": kind, "id": id}]})
}

impl Node {
    fn boot(&mut self) -> Outcome<()> {
        drop(fs::remove_file(self.control()));
        let log = fs::File::create(self.dir.join("netd.log"))?;
        self.child = Some(
            Command::new(&self.binary)
                .arg("--state-dir")
                .arg(&self.dir)
                .args(["--no-host-network", "--role", "desktop"])
                .stdin(Stdio::null())
                .stdout(log.try_clone()?)
                .stderr(log)
                .spawn()?,
        );
        for _ in 0..1200 {
            if let Some(child) = &mut self.child
                && let Some(status) = child.try_wait()?
            {
                let output = fs::read_to_string(self.dir.join("netd.log")).unwrap_or_default();
                return refuse(&format!("netd exited with {status}: {output}"));
            }
            if self.control().exists()
                && let Ok(info) = self.admin(json!({"method": "info"}))
            {
                self.service = field(&info, "service")?;
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        refuse("netd did not start")
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            drop(child.kill());
            drop(child.wait());
        }
    }

    fn control(&self) -> PathBuf {
        self.dir.join("access/control")
    }

    fn admin(&self, request: Value) -> Outcome<Value> {
        admin(&self.dir, &request)
    }

    fn pair(&self, app: &Signer, rules: &Value) -> Outcome<Credentials> {
        let pairing = Pairing::begin(&self.dir, app, self.owner.public(), "conformance")?;
        ensure(pairing.poll()?.is_none(), "paired without approval")?;
        let listed = self.admin(json!({"method": "list-pending"}))?;
        let id = at(pairing.pending(), "id");
        let seen = list(at(&listed, "pending"))?
            .iter()
            .find(|p| at(p, "id") == id)
            .ok_or_else(|| Refused("owner cannot see the request".into()))?;
        let ceremony = at(seen, "ceremony");
        let transcript = at(ceremony, "transcript");
        ensure(
            protocol::pairing_code(transcript)? == pairing.code(),
            "codes differ",
        )?;
        let body = json!({
            "nonce": net_crypto::random_array::<24>()?, "subject": at(transcript, "client"),
            "issuer": self.owner.public(), "rules": rules, "issued_at": now() - 5,
            "expires_at": now() + 3600, "server": self.service, "pairing_id": id,
        });
        let message = signed("integration.grant.v1", "GrantBody", &body)?;
        let grant = json!({"body": body, "signature": self.owner.sign(&message)?});
        let mut confirm = signed("integration.pairing.v1", "PairingTranscript", transcript)?;
        confirm.extend(hex(&digest(&message)?[..24]).bytes());
        let approval = json!({"transcript": transcript, "grant": grant, "confirmation": self.owner.sign(&confirm)?});
        self.admin(json!({"method": "submit-approval", "id": id, "approval": approval}))?;
        pairing
            .poll()?
            .ok_or_else(|| Refused("approval not delivered".into()))
    }

    fn enroll(&self, mailbox: &str) -> Outcome<Vec<u8>> {
        let device = Device::generate()?;
        let mut enrollment =
            json!({"mailbox": mailbox, "public_key": device.public(), "issued_at": now()});
        let parts = ["mailbox", "public_key", "issued_at"].map(|k| plain(&enrollment[k]));
        let message = signed_tuple("integration.service-enrollment.v1", &parts);
        enrollment["signature"] = json!(self.owner.sign(&message)?);
        self.admin(json!({"method": "enroll-service", "enrollment": enrollment, "private_key": device.export()?}))?;
        Ok(device.public().to_vec())
    }

    fn revoke(&self, epoch: u64, revoked: &[&str]) -> Outcome<()> {
        let issued = now();
        let parts = [json!(epoch), json!(revoked), json!(issued)].map(|v| plain(&v));
        let signature = self
            .owner
            .sign(&signed_tuple("integration.revocation.v1", &parts))?;
        self.admin(json!({"method": "submit-revocation", "record": {
            "epoch": epoch, "revoked": revoked, "issued_at": issued, "signature": signature,
        }}))
        .map(drop)
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        self.stop();
        drop(fs::remove_dir_all(&self.dir));
    }
}

fn is_revoked<T>(result: Outcome<T>) -> Outcome<()> {
    match result {
        Err(Refused(why)) if why == "revoked" => Ok(()),
        Err(other) => refuse(&format!("expected revocation, got {other}")),
        Ok(_) => refuse("revoked access succeeded"),
    }
}

/// Runs the reference scenario and returns the names of the steps passed.
pub fn run(netd: &Path) -> Outcome<Vec<&'static str>> {
    let mut steps = Vec::new();
    walk(netd, &mut steps)
        .map_err(|e| Refused(format!("after {}: {e}", steps.last().unwrap_or(&"start"))))?;
    Ok(steps)
}

fn walk(netd: &Path, steps: &mut Vec<&'static str>) -> Outcome<()> {
    let mut step = |name: &'static str| steps.push(name);
    let dir = PathBuf::from(format!(
        "/tmp/qlc-{}",
        hex(&net_crypto::random_array::<6>()?)
    ));
    let private = || {
        let mut builder = fs::DirBuilder::new();
        builder.mode(0o700);
        builder
    };
    private().create(&dir)?;
    let mut node = Node {
        binary: fs::canonicalize(netd)?,
        dir,
        child: None,
        owner: Signer::generate()?,
        service: Vec::new(),
    };
    private().create(node.dir.join("access"))?;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(node.dir.join("access/owner.pub"))?
        .write_all(&serde_json::to_vec(node.owner.public())?)?;
    node.boot()?;
    let control = node.control();

    let listing = rule("object-list", "mailbox", Some("inbox"));
    let rules = json!([
        listing,
        rule("object-send", "mailbox", Some("inbox")),
        rule("object-transfer", "mailbox", Some("inbox")),
        rule("service-register", "service", None),
        rule("service-read", "service", None),
    ]);
    let (app, bystander) = (Signer::generate()?, Signer::generate()?);
    let mut credentials = node.pair(&app, &rules)?;
    let mut witness = node.pair(&bystander, &json!([listing]))?;
    step("pairing");

    ensure(
        refuses_version(&control, &credentials, 99)?,
        "unknown version accepted",
    )?;
    let mut session = Session::connect(&control, &app, &mut credentials)?;
    ensure(
        !session.capabilities().contains(&"conformance-unknown"),
        "unknown capability agreed",
    )?;
    let lie = session.send_unchecked(br#"{"method":"conformance-unknown"}"#);
    ensure(
        lie.is_err() || lie.is_ok_and(|r| at(&r, "kind") == "error"),
        "unknown method accepted",
    )?;
    drop(session);
    let mut session = Session::connect(&control, &app, &mut credentials)?;
    let objects = json!({"method": "list-objects", "mailbox": "inbox"});
    ensure(
        session.refused(&json!({"method": "list-objects", "mailbox": "other"}))? == "denied",
        "scope",
    )?;
    step("negotiation");

    let payload: Vec<u8> = (0..900_000_u32).map(|n| (n % 251) as u8).collect();
    let device = Device::generate()?;
    let sealed = content::seal_object(&app, false, "inbox", device.public(), &payload, now())?;
    session.upload(&sealed, "inbox")?;
    let listed = session.call(&objects, "objects")?;
    let id = field(&listed["objects"][0], "id")?;
    let header = Header::object(&sealed, now())?;
    ensure(id == header.id(), "wrong object listed")?;
    let fetch = |session: &mut Session<'_>, id: &[u8], offset, length| {
        let reserved = session.reserve_read(id, "inbox", offset, length)?;
        session.read(reserved)
    };
    let (offset, length) = header.span(2)?;
    let part = fetch(&mut session, &id, offset, length)?;
    header.check(2, &part)?;
    let mut whole = fetch(&mut session, &id, 0, offset)?;
    whole.extend(fetch(&mut session, &id, offset, 0)?);
    ensure(device.open(&whole, now())? == payload, "content differs")?;
    step("personal object");

    let service_key = node.enroll("inbox")?;
    let sealed = content::seal_object(&app, true, "inbox", &service_key, &payload, now())?;
    let stored = session.upload(&sealed, "inbox")?;
    let delivered = field(&stored, "id")?;
    let container = fetch(&mut session, &delivered, 0, 0)?;
    let (header, opened) = content::open_delivery(&container, node.service.as_slice())?;
    ensure(
        header.id() == delivered && opened == payload,
        "delivery differs",
    )?;
    step("service object");

    session.call(
        &json!({"method": "register-service", "service_id": "probe", "mode": "echo"}),
        "service-registered",
    )?;
    ensure(session.echo("probe", b"ping")? == b"ping", "echo differs")?;
    step("stream");

    let wider = json!({"method": "attenuate", "rules": [rule("object-list", "mailbox", None)]});
    ensure(session.refused(&wider)? == "denied", "widening accepted")?;
    session.call(
        &json!({"method": "attenuate", "rules": [listing]}),
        "attenuated",
    )?;
    ensure(
        session.refused(&json!({"method": "open-service", "service_id": "probe"}))? == "denied",
        "scope not narrowed",
    )?;
    session.close()?;
    step("attenuation");

    node.stop();
    node.boot()?;
    ensure(
        Credentials::service(&credentials) == node.service.as_slice(),
        "service key changed",
    )?;
    let mut session = Session::connect(&control, &app, &mut credentials)?;
    ensure(
        fetch(&mut session, &id, 0, 0)?.len() == whole.len(),
        "object lost",
    )?;
    step("restart");

    let reserved = session.reserve_read(&id, "inbox", 0, 0)?;
    node.revoke(1, &[credentials.grant_id()])?;
    is_revoked(session.read(reserved))?;
    ensure(
        session.call(&objects, "objects").is_err(),
        "revoked session still works",
    )?;
    ensure(session.credentials().epoch() == 1, "epoch not learned")?;
    drop(session);
    is_revoked(Session::connect(&control, &app, &mut credentials))?;
    node.stop();
    node.boot()?;
    is_revoked(Session::connect(&control, &app, &mut credentials))?;
    let mut other = Session::connect(&control, &bystander, &mut witness)?;
    other.call(
        &json!({"method": "watch-epoch", "after": 0, "wait_millis": 0}),
        "epoch-notice",
    )?;
    ensure(other.credentials().epoch() == 1, "epoch lost")?;
    other.call(&objects, "objects")?;
    step("revocation");
    Ok(())
}
