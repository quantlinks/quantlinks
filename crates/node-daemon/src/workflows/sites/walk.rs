// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Reads local files chosen for publication without following symlinks or
//! exposing daemon state.

use std::fs::{self, Metadata};
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};

use net_web::publication::{
    MAX_PUBLISHED_ASSET_BYTES, MAX_PUBLISHED_ASSETS, MAX_PUBLISHED_DEPTH, MAX_PUBLISHED_SITE_BYTES,
    validate_published_path,
};

use super::super::Ctx;
use super::rpc::{Res, fail};

const MAX_ENTRIES: usize = 4_096;

/// File names that identify a daemon state directory, including copies and
/// the state of other nodes.
const STATE_MARKERS: &[&str] = &[
    "netd-session.json",
    "network-journal.json",
    "workspace-extras.json",
    "service-descriptors.json",
    "telemetry-credential.json",
    "resource-transfers.json",
    "control-audit.json",
    "revocation-bundle.bin",
    "pending-delegations.json",
    "support-owners.json",
];

pub(crate) struct Walked {
    pub(crate) files: Vec<(String, Vec<u8>)>,
    pub(crate) skipped_hidden: usize,
}

fn bad(message: impl Into<String>) -> super::rpc::Fail {
    fail("invalid_path", message)
}

fn io(error: std::io::Error) -> super::rpc::Fail {
    bad(format!("cannot read the selected path: {error}"))
}

fn protected(ctx: &Ctx) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = ctx.daemon.state_dir.iter().cloned().collect();
    if let Ok(config) = ctx.config() {
        paths.extend(config.store_forward.location.map(PathBuf::from));
        paths.extend(config.telemetry.ingest_admin_token_file.map(PathBuf::from));
    }
    paths
        .into_iter()
        .map(|path| {
            fs::canonicalize(&path)
                .or_else(|_| std::path::absolute(&path))
                .unwrap_or(path)
        })
        .collect()
}

fn is_marker(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    STATE_MARKERS.contains(&lower.as_str())
}

fn looks_like_state(dir: &Path) -> bool {
    STATE_MARKERS
        .iter()
        .any(|name| fs::symlink_metadata(dir.join(name)).is_ok())
}

/// Expands a leading `~` or `~/` against the user's home directory.
fn expand_home(text: &str, home: Option<&Path>) -> Option<PathBuf> {
    if text == "~" {
        return home.map(Path::to_path_buf);
    }
    #[cfg(windows)]
    let rest = text.strip_prefix("~/").or_else(|| text.strip_prefix("~\\"));
    #[cfg(not(windows))]
    let rest = text.strip_prefix("~/");
    if let Some(rest) = rest {
        return home.map(|home| home.join(rest));
    }
    Some(PathBuf::from(text))
}

/// Resolves a user-chosen absolute or home-relative path.
fn resolve(ctx: &Ctx, text: &str) -> Res<(PathBuf, Metadata)> {
    if text.is_empty() || text.len() > 4_096 {
        return Err(bad("an absolute path is required"));
    }
    let path = expand_home(text, std::env::home_dir().as_deref())
        .ok_or_else(|| bad("the user's home directory is unknown"))?;
    if !path.is_absolute() {
        return Err(bad("an absolute path is required"));
    }
    if path.components().any(|part| part == Component::ParentDir) {
        return Err(bad("the path must not contain .."));
    }
    // Drop a trailing separator, which would make lstat follow a symlink.
    let path: PathBuf = path.components().collect();
    let meta = fs::symlink_metadata(&path).map_err(io)?;
    if meta.file_type().is_symlink() {
        return Err(bad("symbolic links cannot be published"));
    }
    let real = fs::canonicalize(&path).map_err(io)?;
    if real.parent().is_none() {
        return Err(bad("a filesystem root cannot be published"));
    }
    for state in protected(ctx) {
        if real.starts_with(&state) || state.starts_with(&real) {
            return Err(fail(
                "denied",
                "this path contains or is inside daemon state",
            ));
        }
    }
    if real.ancestors().any(looks_like_state) {
        return Err(fail("denied", "this path is inside daemon state"));
    }
    Ok((real, meta))
}

fn same_file(a: &Metadata, b: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        a.dev() == b.dev() && a.ino() == b.ino()
    }
    #[cfg(not(unix))]
    {
        a.len() == b.len() && a.modified().ok() == b.modified().ok()
    }
}

/// Reads a regular file that must still be the one inspected at `path`.
fn read_checked(path: &Path, seen: &Metadata, max: u64) -> Res<Vec<u8>> {
    if !seen.is_file() {
        return Err(bad("only regular files can be published"));
    }
    if seen.len() > max {
        return Err(fail(
            "too_large",
            format!("{} exceeds the {max} byte limit", path.display()),
        ));
    }
    let file = fs::File::open(path).map_err(io)?;
    let opened = file.metadata().map_err(io)?;
    let again = fs::symlink_metadata(path).map_err(io)?;
    if !opened.is_file()
        || again.file_type().is_symlink()
        || !same_file(seen, &opened)
        || fs::canonicalize(path).map_err(io)? != path
    {
        return Err(bad("the selected files changed while being read"));
    }
    let mut bytes = Vec::new();
    file.take(max + 1).read_to_end(&mut bytes).map_err(io)?;
    if bytes.len() as u64 > max {
        return Err(fail("too_large", "a file exceeds the size limit"));
    }
    Ok(bytes)
}

/// Reads one file for sharing.
pub(crate) fn read_one(ctx: &Ctx, text: &str, max: u64) -> Res<(String, Vec<u8>)> {
    let (real, meta) = resolve(ctx, text)?;
    let name = real
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| bad("the file name is not valid UTF-8"))?
        .to_owned();
    if is_marker(&name) {
        return Err(fail("denied", "daemon state cannot be shared"));
    }
    let bytes = read_checked(&real, &meta, max)?;
    Ok((name, bytes))
}

/// Reads every publishable file below a directory.
pub(crate) fn walk(ctx: &Ctx, text: &str) -> Res<Walked> {
    let (root, meta) = resolve(ctx, text)?;
    if !meta.is_dir() {
        return Err(bad("the selected path is not a directory"));
    }
    let mut out = Walked {
        files: Vec::new(),
        skipped_hidden: 0,
    };
    let mut total = 0_u64;
    let mut entries = 0_usize;
    let mut stack = vec![(root, String::new(), 0_usize)];
    while let Some((dir, prefix, depth)) = stack.pop() {
        if depth >= MAX_PUBLISHED_DEPTH {
            return Err(bad("the directory is nested too deeply"));
        }
        let mut children = Vec::new();
        for child in fs::read_dir(&dir).map_err(io)? {
            entries += 1;
            if entries > MAX_ENTRIES {
                return Err(fail("too_large", "the directory has too many entries"));
            }
            children.push(child.map_err(io)?);
        }
        children.sort_by_key(fs::DirEntry::file_name);
        for child in children {
            let name = child
                .file_name()
                .into_string()
                .map_err(|_| bad("a file name is not valid UTF-8"))?;
            if is_marker(&name) {
                return Err(fail("denied", "this directory contains daemon state"));
            }
            let path = child.path();
            let meta = fs::symlink_metadata(&path).map_err(io)?;
            let site_path = format!("{prefix}/{name}");
            if name.starts_with('.') {
                out.skipped_hidden += 1;
                continue;
            }
            if meta.file_type().is_symlink() {
                return Err(bad(format!(
                    "{site_path} is a symbolic link; remove it before publishing"
                )));
            }
            validate_published_path(&site_path)
                .map_err(|error| bad(format!("{site_path}: {error}")))?;
            if meta.is_dir() {
                stack.push((path, site_path, depth + 1));
                continue;
            }
            if out.files.len() >= MAX_PUBLISHED_ASSETS {
                return Err(fail(
                    "too_large",
                    format!("a site holds at most {MAX_PUBLISHED_ASSETS} files"),
                ));
            }
            let bytes = read_checked(&path, &meta, MAX_PUBLISHED_ASSET_BYTES)?;
            total += bytes.len() as u64;
            if total > MAX_PUBLISHED_SITE_BYTES {
                return Err(fail("too_large", "the site exceeds the 64 MiB limit"));
            }
            out.files.push((site_path, bytes));
        }
    }
    if out.files.is_empty() {
        return Err(bad("the directory has no files to publish"));
    }
    out.files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// Content type for a file name.
pub(crate) fn mime(path: &str) -> &'static str {
    let name = path.rsplit('/').next().unwrap_or(path);
    let extension = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "txt" | "log" => "text/plain; charset=utf-8",
        "md" | "markdown" => "text/markdown; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "json" | "map" => "application/json",
        "xml" => "application/xml",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "svg" => "image/svg+xml",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp3" => "audio/mpeg",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "flac" => "audio/flac",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_home_relative_paths() {
        let home = Path::new("/home/tester");
        assert_eq!(
            expand_home("~/site", Some(home)),
            Some(PathBuf::from("/home/tester/site"))
        );
        assert_eq!(
            expand_home("~", Some(home)),
            Some(PathBuf::from("/home/tester"))
        );
        assert_eq!(
            expand_home("/srv/site", Some(home)),
            Some(PathBuf::from("/srv/site"))
        );
        assert_eq!(
            expand_home("notes", Some(home)),
            Some(PathBuf::from("notes"))
        );
        assert_eq!(expand_home("~/site", None), None);
    }
}
