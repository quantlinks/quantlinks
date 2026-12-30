// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Option parsing and file helpers for the newer commands.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

use super::CliError;

const MAX_INPUT: u64 = 64 * 1024 * 1024;

pub(super) fn io(error: std::io::Error) -> CliError {
    CliError(error.to_string())
}

#[derive(Clone)]
pub(super) struct Args {
    positional: Vec<String>,
    options: BTreeMap<String, String>,
    flags: BTreeSet<String>,
}

impl Args {
    pub(super) fn parse(
        args: &[String],
        positional: usize,
        options: &[&str],
        flags: &[&str],
    ) -> Result<Self, CliError> {
        let mut parsed = Self {
            positional: Vec::new(),
            options: BTreeMap::new(),
            flags: BTreeSet::new(),
        };
        let mut rest = args.iter();
        while let Some(arg) = rest.next() {
            let Some(name) = arg.strip_prefix("--") else {
                parsed.positional.push(arg.clone());
                continue;
            };
            if flags.contains(&name) {
                parsed.flags.insert(name.to_owned());
            } else if options.contains(&name) {
                let value = rest
                    .next()
                    .ok_or_else(|| CliError(format!("--{name} needs a value")))?;
                parsed.options.insert(name.to_owned(), value.clone());
            } else {
                return Err(CliError(format!("unknown option --{name}")));
            }
        }
        if parsed.positional.len() != positional {
            return Err(CliError(format!(
                "expected {positional} argument(s); see --help"
            )));
        }
        Ok(parsed)
    }

    pub(super) fn arg(&self) -> &str {
        self.positional.first().map_or("", String::as_str)
    }

    pub(super) fn with(&self, name: &str, value: &str) -> Self {
        let mut copy = self.clone();
        copy.options.insert(name.to_owned(), value.to_owned());
        copy
    }

    pub(super) fn opt(&self, name: &str) -> Option<&str> {
        self.options.get(name).map(String::as_str)
    }

    pub(super) fn need(&self, name: &str) -> Result<&str, CliError> {
        self.opt(name)
            .ok_or_else(|| CliError(format!("--{name} is required")))
    }

    pub(super) fn path(&self, name: &str) -> Result<&Path, CliError> {
        self.need(name).map(Path::new)
    }

    pub(super) fn number(&self, name: &str, default: u64) -> Result<u64, CliError> {
        self.opt(name).map_or(Ok(default), |text| {
            text.parse()
                .map_err(|_| CliError(format!("--{name} must be an integer")))
        })
    }

    pub(super) fn flag(&self, name: &str) -> bool {
        self.flags.contains(name)
    }
}

macro_rules! read_json {
    ($source:expr) => {{
        let source = $source;
        super::args::read_input(source).and_then(|bytes| {
            serde_json::from_slice(&bytes)
                .map_err(|error| super::CliError(format!("{source}: {error}")))
        })
    }};
}
pub(super) use read_json;

/// Reads a file, or standard input for `-`.
pub(super) fn read_input(source: &str) -> Result<Vec<u8>, CliError> {
    let mut bytes = Vec::new();
    let read = if source == "-"
        && let Some(held) = super::embedded::input()
    {
        bytes = held;
        Ok(bytes.len())
    } else if source == "-" {
        std::io::stdin()
            .lock()
            .take(MAX_INPUT + 1)
            .read_to_end(&mut bytes)
    } else {
        fs::File::open(source).and_then(|file| file.take(MAX_INPUT + 1).read_to_end(&mut bytes))
    };
    read.map_err(|error| CliError(format!("{source}: {error}")))?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_INPUT {
        return Err(CliError(format!("{source}: file is too large")));
    }
    Ok(bytes)
}

pub(super) fn private_dir(path: &Path) -> Result<PathBuf, CliError> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    builder.create(path).map_err(io)?;
    fs::canonicalize(path).map_err(io)
}

/// Atomically replaces a file readable only by this user.
pub(super) fn replace(path: &Path, bytes: &[u8]) -> Result<(), CliError> {
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let suffix = net_access::wire::encode_base64(
        &net_crypto::random_array::<8>().map_err(net_access::AccessError::from)?,
    );
    let temporary = parent.join(format!(".quantlinks-{suffix}.tmp"));
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary).map_err(io)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(error) = written.and_then(|()| fs::rename(&temporary, path)) {
        drop(fs::remove_file(&temporary));
        return Err(io(error));
    }
    Ok(net_access::state::sync_directory(parent)?)
}

/// Refuses to keep owner-device secrets inside a daemon state directory.
pub(super) fn outside(home: &Path, state_dir: Option<&str>) -> Result<(), CliError> {
    let resolves = |path: &Path| {
        let mut tail = Vec::new();
        let mut current = path.to_path_buf();
        loop {
            if let Ok(mut base) = fs::canonicalize(if current.as_os_str().is_empty() {
                Path::new(".")
            } else {
                &current
            }) {
                base.extend(tail.iter().rev());
                return Some(base);
            }
            tail.push(current.file_name()?.to_owned());
            if !current.pop() {
                current = PathBuf::from(".");
            }
        }
    };
    let home = resolves(home).ok_or("cannot resolve the key directory")?;
    let inside = state_dir
        .and_then(|dir| resolves(Path::new(dir)))
        .is_some_and(|state| home.starts_with(state));
    if inside
        || home
            .ancestors()
            .any(|dir| dir.join("access").join("server.key").exists())
    {
        return Err("keys must live outside the daemon state directory".into());
    }
    Ok(())
}
