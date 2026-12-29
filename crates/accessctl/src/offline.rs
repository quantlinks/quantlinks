// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Administration of a headless node from a separate owner device.

use std::cell::RefCell;
use std::fs;
use std::path::Path;

use net_access::offline::{AdminBundle, AdminExport, exported};
use net_access::{AccessError, AdminRequest, AdminResponse, PublicKey};

use super::args::{Args, io, outside, private_dir, read_json, replace};
use super::{CliError, accepted, admin_call, commands};

pub(super) const USAGE: &str = "Headless administration\n  offline-init <owner.pub> --owner-dir DIR --passphrase-file FILE   (owner device)\n  trust-owner <owner.pub> --state-dir DIR                         (node)\n  admin-export <export> --state-dir DIR                           (node)\n  offline-sign --owner-dir DIR --export FILE --bundle FILE -- <command> [args]\n  admin-submit <bundle> --state-dir DIR                           (node)\n";

struct Session {
    export: AdminExport,
    bundle: AdminBundle,
}

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

/// Answers from the export or queues the request while signing offline.
pub(super) fn intercept(request: &AdminRequest) -> Option<Result<AdminResponse, CliError>> {
    SESSION.with_borrow_mut(|session| {
        let session = session.as_mut()?;
        if exported().contains(request) {
            return Some(
                session
                    .export
                    .answer(request)
                    .cloned()
                    .ok_or_else(|| "the export does not contain this information".into()),
            );
        }
        Some(
            session
                .bundle
                .push(request.clone())
                .map(|()| AdminResponse::Accepted {
                    detail: "signed for offline submission".into(),
                })
                .map_err(CliError::from),
        )
    })
}

pub(super) fn run(command: &str, raw: &[String]) -> Option<Result<String, CliError>> {
    Some(match command {
        "offline-init" => init(raw),
        "trust-owner" => trust(raw),
        "admin-export" => export(raw),
        "offline-sign" => sign(raw),
        "admin-submit" => submit(raw),
        "directories" => Args::parse(raw, 0, &["state-dir"], &[]).and_then(|args| {
            commands::report(args.path("state-dir")?, &AdminRequest::ListDirectories)
        }),
        _ => return None,
    })
}

fn owner_file(dir: &Path) -> std::path::PathBuf {
    dir.join("access").join("owner.pub")
}

fn read_owner(dir: &Path) -> Result<PublicKey, CliError> {
    Ok(serde_json::from_slice(
        &fs::read(owner_file(dir)).map_err(io)?,
    )?)
}

fn init(raw: &[String]) -> Result<String, CliError> {
    let args = Args::parse(raw, 1, &["owner-dir", "passphrase-file"], &[])?;
    let dir = args.path("owner-dir")?;
    outside(dir, None)?;
    private_dir(dir)?;
    let text = super::init(dir, args.path("passphrase-file")?)?;
    replace(
        Path::new(args.arg()),
        &serde_json::to_vec(&read_owner(dir)?)?,
    )?;
    Ok(text)
}

fn trust(raw: &[String]) -> Result<String, CliError> {
    let args = Args::parse(raw, 1, &["state-dir"], &[])?;
    let owner: PublicKey = read_json!(args.arg())?;
    let owner = PublicKey::new(owner.as_bytes().to_vec())?;
    let dir = args.path("state-dir")?;
    let path = owner_file(dir);
    if path.exists() {
        if read_owner(dir)? != owner {
            return Err("state directory already belongs to another owner key".into());
        }
    } else {
        private_dir(&dir.join("access"))?;
        replace(&path, &serde_json::to_vec(&owner)?)?;
    }
    super::overview::await_access(dir);
    Ok(format!("trusted owner {}", owner.identifier()))
}

fn export(raw: &[String]) -> Result<String, CliError> {
    let args = Args::parse(raw, 1, &["state-dir"], &[])?;
    let dir = args.path("state-dir")?;
    let export = AdminExport::capture(|request| admin_call(dir, request))?;
    replace(Path::new(args.arg()), &serde_json::to_vec(&export)?)?;
    Ok(format!("wrote {}", args.arg()))
}

fn sign(raw: &[String]) -> Result<String, CliError> {
    let split = raw
        .iter()
        .position(|arg| arg == "--")
        .ok_or("put the command to sign after --")?;
    let args = Args::parse(&raw[..split], 0, &["owner-dir", "export", "bundle"], &[])?;
    let dir = args.need("owner-dir")?;
    let out = args.path("bundle")?;
    let export: AdminExport = read_json!(args.need("export")?)?;
    export
        .check(&read_owner(Path::new(dir))?)
        .map_err(|error| match error {
            AccessError::Authentication => CliError::from("the export names a different owner"),
            other => other.into(),
        })?;
    let mut inner = raw[split + 1..].to_vec();
    match inner.first().map(String::as_str) {
        None => return Err("missing command after --".into()),
        Some("init" | "offline-init" | "offline-sign" | "trust-owner" | "admin-export") => {
            return Err("this command cannot be signed offline".into());
        }
        _ if inner.iter().any(|arg| arg == "--state-dir") => {
            return Err("omit --state-dir when signing offline".into());
        }
        _ => {}
    }
    inner.extend(["--state-dir".to_owned(), dir.to_owned()]);
    let bundle = export.bundle()?;
    SESSION.set(Some(Session { export, bundle }));
    let result = super::run(&inner);
    let session = SESSION.take();
    let output = result?;
    match session {
        Some(Session { bundle, .. }) if !bundle.is_empty() => {
            replace(out, &serde_json::to_vec(&bundle)?)?;
            let note = format!("wrote bundle {}", out.display());
            Ok(if output.is_empty() {
                note
            } else {
                format!("{output}\n{note}")
            })
        }
        _ => Ok(output),
    }
}

fn submit(raw: &[String]) -> Result<String, CliError> {
    let args = Args::parse(raw, 1, &["state-dir"], &[])?;
    let dir = args.path("state-dir")?;
    let bundle: AdminBundle = read_json!(args.arg())?;
    let mut lines = Vec::new();
    for request in bundle.open(&commands::service(dir)?)? {
        lines.push(accepted(admin_call(dir, &request)?)?);
    }
    Ok(lines.join("\n"))
}
