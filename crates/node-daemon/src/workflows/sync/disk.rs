// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Confined access to a directory bound to a sync folder.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read as _, Write as _};
use std::path::{Component, Path, PathBuf};

use net_sync::folder::{MAX_DOCUMENT_BYTES, MAX_ENTRIES, MAX_PATH_DEPTH, validate_path};

use super::super::util::*;

const MAX_VISITED: usize = 8192;

/// Result of walking a bound directory.
#[derive(Default)]
pub(super) struct Walk {
    pub(super) files: BTreeMap<String, Stamp>,
    /// Paths whose state is unknown, so absence must not mean deletion.
    pub(super) unknown: BTreeSet<String>,
    pub(super) skipped: Vec<(String, &'static str)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Stamp {
    pub(super) len: u64,
    pub(super) modified: u128,
}

impl Walk {
    pub(super) fn is_unknown(&self, path: &str) -> bool {
        self.unknown.iter().any(|u| {
            path == u
                || path
                    .strip_prefix(u.as_str())
                    .is_some_and(|r| r.starts_with('/'))
        })
    }

    fn skip(&mut self, path: String, reason: &'static str, unknown: bool) {
        if unknown {
            self.unknown.insert(path.clone());
        }
        if self.skipped.len() < 32 {
            self.skipped.push((path, reason));
        }
    }
}

fn stamp(meta: &fs::Metadata) -> Stamp {
    Stamp {
        len: meta.len(),
        modified: meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos()),
    }
}

fn io(what: &str, error: std::io::Error) -> crate::error::DaemonError {
    unavailable(format!("{what}: {error}"))
}

/// Validates and canonicalizes a directory the user wants to share.
pub(super) fn bind(raw: &str, protected: &[PathBuf]) -> WfResult<PathBuf> {
    let path = Path::new(raw.trim());
    if raw.len() > 4096 || !path.is_absolute() {
        return Err(invalid("local_path must be an absolute directory path"));
    }
    let root =
        fs::canonicalize(path).map_err(|e| invalid(format!("cannot open local_path: {e}")))?;
    let meta = fs::metadata(&root).map_err(|e| invalid(format!("cannot open local_path: {e}")))?;
    if !meta.is_dir() {
        return Err(invalid("local_path must be a directory"));
    }
    if root.to_str().is_none() {
        return Err(invalid("local_path must be valid UTF-8"));
    }
    let parts: Vec<String> = root
        .components()
        .filter_map(|c| match c {
            Component::Normal(p) => Some(p.to_string_lossy().to_lowercase()),
            _ => None,
        })
        .collect();
    let refuse = || Err(denied("this directory cannot be used as a sync folder"));
    if parts.len() < 2 || parts.iter().any(|p| p.starts_with('.')) {
        return refuse();
    }
    let first = parts[0].as_str();
    let second = parts[1].as_str();
    let windows_user_temp = cfg!(windows)
        && parts.len() >= 5
        && first == "users"
        && !second.is_empty()
        && parts.get(2).is_some_and(|p| p == "appdata")
        && parts.get(3).is_some_and(|p| p == "local")
        && parts.get(4).is_some_and(|p| p == "temp");
    let system = if cfg!(windows) {
        matches!(
            first,
            "windows" | "program files" | "program files (x86)" | "programdata" | "$recycle.bin"
        ) || (parts.iter().any(|p| p == "appdata") && !windows_user_temp)
    } else {
        matches!(
            first,
            "etc"
                | "bin"
                | "sbin"
                | "usr"
                | "boot"
                | "dev"
                | "proc"
                | "sys"
                | "lib"
                | "lib64"
                | "run"
                | "root"
                | "system"
                | "library"
                | "applications"
                | "cores"
        ) || (first == "private" && matches!(second, "etc" | "var") && !user_temp(&parts))
            || (first == "var" && !matches!(second, "tmp" | "home" | "folders"))
            || (first == "users" && parts.get(3).is_some_and(|p| p == "library"))
    };
    if system {
        return refuse();
    }
    if matches!(first, "home" | "users") && parts.len() == 2 {
        return refuse();
    }
    if let Some(home) = std::env::home_dir().and_then(|h| fs::canonicalize(h).ok())
        && home.starts_with(&root)
    {
        return refuse();
    }
    for other in protected {
        let other = fs::canonicalize(other).unwrap_or_else(|_| other.clone());
        if root.starts_with(&other) || other.starts_with(&root) {
            return Err(denied(
                "this directory overlaps daemon state or another sync folder",
            ));
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        let uid = net_local_ipc::PeerValidator::current_user()
            .ok()
            .and_then(|v| v.expected_uid());
        if uid != Some(meta.uid()) {
            return Err(denied(
                "the directory must be owned by the user running this node",
            ));
        }
    }
    Ok(root)
}

fn user_temp(parts: &[String]) -> bool {
    parts.get(1).is_some_and(|p| p == "var") && parts.get(2).is_some_and(|p| p == "folders")
}

/// Confirms the bound directory is still the same real directory.
pub(super) fn check_root(root: &Path) -> WfResult<()> {
    let meta = fs::symlink_metadata(root).map_err(|e| io("sync directory is unavailable", e))?;
    if !meta.is_dir() || fs::canonicalize(root).ok().as_deref() != Some(root) {
        return Err(unavailable("sync directory was moved or replaced"));
    }
    Ok(())
}

pub(super) fn walk(root: &Path) -> WfResult<Walk> {
    check_root(root)?;
    let mut out = Walk::default();
    let mut visited = 0;
    let mut stack = vec![(root.to_path_buf(), String::new(), 1_usize)];
    while let Some((dir, prefix, depth)) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if prefix.is_empty() => return Err(io("cannot read sync directory", e)),
            Err(_) => {
                out.skip(prefix, "unreadable", true);
                continue;
            }
        };
        for entry in entries {
            visited += 1;
            if visited > MAX_VISITED || out.files.len() > MAX_ENTRIES {
                return Err(unavailable("sync directory has too many entries"));
            }
            let entry = entry.map_err(|e| io("cannot read sync directory", e))?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                out.skip(
                    name.to_string_lossy().into_owned(),
                    "unsupported name",
                    false,
                );
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let rel = if prefix.is_empty() {
                name.to_owned()
            } else {
                format!("{prefix}/{name}")
            };
            let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                out.skip(rel, "unreadable", true);
                continue;
            };
            if meta.file_type().is_symlink() {
                out.skip(rel, "symbolic link", true);
            } else if meta.is_dir() {
                if depth >= MAX_PATH_DEPTH || validate_path(&format!("{rel}/x")).is_err() {
                    out.skip(rel, "unsupported name", true);
                } else {
                    stack.push((entry.path(), rel, depth + 1));
                }
            } else if !meta.is_file() {
                out.skip(rel, "not a regular file", true);
            } else if validate_path(&rel).is_err() {
                out.skip(rel, "unsupported name", false);
            } else if meta.len() > MAX_DOCUMENT_BYTES {
                out.skip(rel, "larger than 1 MiB", true);
            } else {
                out.files.insert(rel, stamp(&meta));
            }
        }
    }
    Ok(out)
}

/// Resolves `rel` below `root`, refusing links in every component.
fn resolve(root: &Path, rel: &str, create: bool) -> WfResult<Option<PathBuf>> {
    validate_path(rel)?;
    check_root(root)?;
    let mut path = root.to_path_buf();
    let parts: Vec<&str> = rel.split('/').collect();
    for (index, part) in parts.iter().enumerate() {
        path.push(part);
        let last = index + 1 == parts.len();
        match fs::symlink_metadata(&path) {
            Ok(meta) => {
                let kind = meta.file_type();
                if kind.is_symlink() || (last && !kind.is_file()) || (!last && !kind.is_dir()) {
                    return Err(denied(format!("{rel} is blocked by another entry")));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if last {
                    return Ok(Some(path));
                }
                if !create {
                    return Ok(None);
                }
                fs::create_dir(&path).map_err(|e| io("cannot create directory", e))?;
            }
            Err(e) => return Err(io("cannot inspect path", e)),
        }
    }
    Ok(Some(path))
}

/// Reads a regular file, or `None` when it does not exist.
pub(super) fn read(root: &Path, rel: &str) -> WfResult<Option<Vec<u8>>> {
    let Some(path) = resolve(root, rel, false)? else {
        return Ok(None);
    };
    let before = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io("cannot inspect file", e)),
    };
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(all(unix, any(target_os = "linux", target_os = "macos")))]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(NOFOLLOW);
    }
    let file = options.open(&path).map_err(|e| io("cannot open file", e))?;
    let after = file.metadata().map_err(|e| io("cannot inspect file", e))?;
    if !after.is_file() || !same_file(&before, &after) {
        return Err(denied("file changed while opening"));
    }
    let mut bytes = Vec::new();
    file.take(MAX_DOCUMENT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| io("cannot read file", e))?;
    if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
        return Err(invalid("file is larger than 1 MiB"));
    }
    Ok(Some(bytes))
}

// O_NOFOLLOW, plus O_NONBLOCK on Linux.
#[cfg(target_os = "macos")]
const NOFOLLOW: i32 = 0x0100;
#[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "arm")))]
const NOFOLLOW: i32 = 0o100000 | 0o4000;
#[cfg(all(
    target_os = "linux",
    not(any(target_arch = "aarch64", target_arch = "arm"))
))]
const NOFOLLOW: i32 = 0o400000 | 0o4000;

#[cfg(unix)]
fn same_file(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    a.dev() == b.dev() && a.ino() == b.ino()
}

#[cfg(not(unix))]
fn same_file(_a: &fs::Metadata, _b: &fs::Metadata) -> bool {
    true
}

/// Whether the directory lists `rel` under exactly this spelling. A file
/// that opens but is not listed is an alias of another document.
pub(super) fn exact(root: &Path, rel: &str) -> bool {
    let mut dir = root.to_path_buf();
    for part in rel.split('/') {
        let Ok(entries) = fs::read_dir(&dir) else {
            return false;
        };
        if !entries
            .flatten()
            .any(|entry| entry.file_name().to_str() == Some(part))
        {
            return false;
        }
        dir.push(part);
    }
    true
}

/// Atomically replaces a file with private, non-executable content.
pub(super) fn write(root: &Path, rel: &str, bytes: &[u8]) -> WfResult<()> {
    let path = resolve(root, rel, true)?.ok_or_else(|| unavailable("cannot create path"))?;
    let dir = path.parent().ok_or_else(|| invalid("invalid path"))?;
    let temp = dir.join(format!(".qlsync-{}.tmp", hex(&random::<8>()?)));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let result = options.open(&temp).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, &path)
    });
    if result.is_err() {
        drop(fs::remove_file(&temp));
    }
    result.map_err(|e| io("cannot write file", e))
}

pub(super) fn remove(root: &Path, rel: &str) -> WfResult<()> {
    let Some(path) = resolve(root, rel, false)? else {
        return Ok(());
    };
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io("cannot remove file", e)),
    }
}
