// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Size-bounded rotating log files.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::super::util::*;

pub(crate) const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;
pub(crate) const KEPT_LOGS: u32 = 5;

pub(crate) struct RotatingLog {
    path: PathBuf,
    max: u64,
    keep: u32,
}

fn io(error: std::io::Error) -> crate::error::DaemonError {
    storage(format!("cannot write log: {error}"))
}

fn numbered(path: &Path, index: u32) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{index}"));
    PathBuf::from(name)
}

fn size(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |meta| meta.len())
}

fn shift(path: &Path, keep: u32) -> WfResult<()> {
    drop(fs::remove_file(numbered(path, keep)));
    for index in (1..keep).rev() {
        let from = numbered(path, index);
        if from.exists() {
            fs::rename(&from, numbered(path, index + 1)).map_err(io)?;
        }
    }
    Ok(())
}

/// Rotates a file another process holds open for appending, such as captured
/// standard error, by copying it aside and truncating in place.
pub(crate) fn rotate_captured(path: &Path, max: u64, keep: u32) -> WfResult<bool> {
    if size(path) <= max {
        return Ok(false);
    }
    shift(path, keep)?;
    fs::copy(path, numbered(path, 1)).map_err(io)?;
    fs::OpenOptions::new()
        .write(true)
        .open(path)
        .and_then(|file| file.set_len(0))
        .map_err(io)?;
    Ok(true)
}

impl RotatingLog {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            path,
            max: MAX_LOG_BYTES,
            keep: KEPT_LOGS,
        }
    }

    pub(crate) fn append(&mut self, bytes: &[u8]) -> WfResult<()> {
        if bytes.is_empty() {
            return Ok(());
        }
        let current = size(&self.path);
        if current > 0 && current + bytes.len() as u64 > self.max {
            self.rotate()?;
        }
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(io)?;
        }
        let mut options = fs::OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        options
            .open(&self.path)
            .and_then(|mut file| file.write_all(bytes))
            .map_err(io)
    }

    pub(crate) fn rotate(&mut self) -> WfResult<()> {
        if !self.path.exists() {
            return Ok(());
        }
        shift(&self.path, self.keep)?;
        fs::rename(&self.path, numbered(&self.path, 1)).map_err(io)
    }

    pub(crate) fn describe(&self) -> Value {
        let files: Vec<Value> = std::iter::once(self.path.clone())
            .chain((1..=self.keep).map(|i| numbered(&self.path, i)))
            .filter(|path| path.exists())
            .map(|path| {
                json!({
                    "name": path.file_name().map(|n| n.to_string_lossy().into_owned()),
                    "bytes": size(&path),
                })
            })
            .collect();
        json!({ "files": files, "max_bytes": self.max, "keep": self.keep })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_bounds_files() {
        let dir = std::env::temp_dir().join(format!("ql-logs-{}", std::process::id()));
        drop(fs::remove_dir_all(&dir));
        let path = dir.join("a.log");
        let mut log = RotatingLog {
            path: path.clone(),
            max: 10,
            keep: 2,
        };
        for _ in 0..6 {
            log.append(b"12345678").unwrap();
        }
        assert_eq!(size(&path), 8);
        assert!(numbered(&path, 2).exists());
        assert!(!numbered(&path, 3).exists());
        fs::write(&path, [b'x'; 20]).unwrap();
        assert!(rotate_captured(&path, 10, 2).unwrap());
        assert_eq!(size(&path), 0);
        assert_eq!(size(&numbered(&path, 1)), 20);
        drop(fs::remove_dir_all(&dir));
    }
}
