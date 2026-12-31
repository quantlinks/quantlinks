// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! In-process execution of owner commands and owner-signed telemetry
//! approvals. Passphrases, input, and output stay in memory.

use std::cell::RefCell;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use net_access::consent::{ApprovalPurpose, SignedTelemetryApproval, TelemetryApproval};
use net_keystore::SecretBytes;
use zeroize::Zeroizing;

use super::args::{Args, io, replace};
use super::{CliError, passphrase_from_str, unlock_owner};

pub(super) const USAGE: &str = "Telemetry consent\n  telemetry-approve <challenge> [--private-export] [--public-publish --fields a,b] [--seconds N] [--out FILE] --passphrase-file FILE\n  telemetry-approve <challenge> --enroll [--out FILE] --passphrase-file FILE\n";

const PASSPHRASE: &str = "quantlinks-memory:passphrase";
const OWNER_PASSPHRASE: &str = "quantlinks-memory:owner-passphrase";
const DEFAULT_CONSENT_SECS: u64 = 7 * 24 * 3600;

/// Secrets and input for one in-process command.
#[derive(Default)]
pub struct Embedded<'a> {
    /// Stands in for `--passphrase-file`.
    pub passphrase: Option<&'a str>,
    /// Stands in for `--owner-passphrase-file`.
    pub owner_passphrase: Option<&'a str>,
    /// Stands in for standard input where a command reads `-`.
    pub input: Option<&'a str>,
}

impl core::fmt::Debug for Embedded<'_> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.debug_struct("Embedded").finish_non_exhaustive()
    }
}

struct Session {
    passphrase: Option<Zeroizing<String>>,
    owner_passphrase: Option<Zeroizing<String>>,
    input: Vec<u8>,
    output: String,
}

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

struct Guard;

impl Drop for Guard {
    fn drop(&mut self) {
        SESSION.set(None);
    }
}

/// Resolves an in-memory passphrase while an embedded command runs.
pub(super) fn secret(path: &Path) -> Option<Result<SecretBytes, CliError>> {
    SESSION.with_borrow(|session| {
        let session = session.as_ref()?;
        let held = if path == Path::new(PASSPHRASE) {
            &session.passphrase
        } else if path == Path::new(OWNER_PASSPHRASE) {
            &session.owner_passphrase
        } else {
            return Some(Err("passphrase files are not accepted here".into()));
        };
        Some(held.as_ref().map_or_else(
            || Err("a passphrase is required".into()),
            |text| passphrase_from_str(text.trim_end_matches(['\r', '\n'])),
        ))
    })
}

pub(super) fn input() -> Option<Vec<u8>> {
    SESSION.with_borrow(|session| session.as_ref().map(|s| s.input.clone()))
}

/// Captures output while an embedded command runs.
pub(super) fn capture(text: &str) -> bool {
    SESSION.with_borrow_mut(|session| {
        session.as_mut().is_some_and(|session| {
            session.output.push_str(text);
            session.output.push('\n');
            true
        })
    })
}

/// Runs one owner command in this process and returns what the CLI would
/// print. `args` starts with the command name.
pub fn run_embedded(
    state_dir: &Path,
    args: &[String],
    embedded: &Embedded<'_>,
) -> Result<String, CliError> {
    if args.iter().any(|arg| {
        matches!(
            arg.as_str(),
            "--state-dir" | "--passphrase-file" | "--owner-passphrase-file"
        )
    }) {
        return Err("this option cannot be passed to an embedded command".into());
    }
    let mut full = args.to_vec();
    full.extend(["--state-dir".to_owned(), state_dir.display().to_string()]);
    if embedded.passphrase.is_some() {
        full.extend(["--passphrase-file".to_owned(), PASSPHRASE.to_owned()]);
    }
    if embedded.owner_passphrase.is_some() {
        full.extend([
            "--owner-passphrase-file".to_owned(),
            OWNER_PASSPHRASE.to_owned(),
        ]);
    }
    let hold = |text: Option<&str>| text.map(|text| Zeroizing::new(text.to_owned()));
    SESSION.set(Some(Session {
        passphrase: hold(embedded.passphrase),
        owner_passphrase: hold(embedded.owner_passphrase),
        input: embedded.input.unwrap_or_default().as_bytes().to_vec(),
        output: String::new(),
    }));
    let _guard = Guard;
    let returned = super::run(&full)?;
    let mut output = SESSION.with_borrow_mut(|session| {
        session
            .as_mut()
            .map_or_default(|session| core::mem::take(&mut session.output))
    });
    output.push_str(&returned);
    Ok(output.trim().to_owned())
}

fn reserve(dir: &Path, kind: &str) -> Result<PathBuf, CliError> {
    fs::create_dir_all(dir).map_err(io)?;
    let stamp = net_access::key::hex_bytes_for_platform(
        &net_crypto::random_array::<8>().map_err(net_access::AccessError::from)?,
    );
    let path = dir.join(format!("quantlinks-{kind}-{stamp}.json"));
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options
        .open(&path)
        .map_err(|error| CliError(format!("cannot save {}: {error}", path.display())))?;
    if let Err(error) = file.write_all(b"") {
        drop(file);
        drop(fs::remove_file(&path));
        return Err(io(error));
    }
    Ok(path)
}

/// Runs `invite` or `enroll-service` and saves the document it produces in
/// `dir`. The destination is secured before the daemon commits anything.
pub fn run_saving(
    state_dir: &Path,
    args: &[String],
    embedded: &Embedded<'_>,
    dir: &Path,
) -> Result<PathBuf, CliError> {
    let kind = match args.first().map(String::as_str) {
        Some("invite") => "invitation",
        Some("enroll-service") => "service",
        _ => return Err("this command produces no document".into()),
    };
    let path = reserve(dir, kind)?;
    let mut full = args.to_vec();
    full.extend(["--out".to_owned(), path.display().to_string()]);
    match run_embedded(state_dir, &full, embedded) {
        Ok(_) => Ok(path),
        Err(error) => {
            drop(fs::remove_file(&path));
            Err(error)
        }
    }
}

pub(super) fn run(command: &str, raw: &[String]) -> Option<Result<String, CliError>> {
    (command == "telemetry-approve").then(|| approve(raw))
}

fn approve(raw: &[String]) -> Result<String, CliError> {
    let args = Args::parse(
        raw,
        1,
        &["state-dir", "passphrase-file", "fields", "seconds", "out"],
        &["private-export", "public-publish", "enroll"],
    )?;
    let enroll = args.flag("enroll");
    let approval = TelemetryApproval {
        challenge: args.arg().to_owned(),
        purpose: if enroll {
            ApprovalPurpose::Enroll
        } else {
            ApprovalPurpose::Grant
        },
        private_export: args.flag("private-export"),
        public_publish: args.flag("public-publish"),
        public_fields: args
            .opt("fields")
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|field| !field.is_empty())
            .map(str::to_owned)
            .collect(),
        duration_secs: args.number("seconds", if enroll { 0 } else { DEFAULT_CONSENT_SECS })?,
    };
    approval.validate()?;
    let (owner, _) = unlock_owner(args.path("state-dir")?, args.path("passphrase-file")?)?;
    let signed = serde_json::to_string(&SignedTelemetryApproval::create(&owner, &approval)?)?;
    if let Some(out) = args.opt("out") {
        replace(Path::new(out), signed.as_bytes())?;
        return Ok(format!("wrote {out}"));
    }
    Ok(signed)
}
