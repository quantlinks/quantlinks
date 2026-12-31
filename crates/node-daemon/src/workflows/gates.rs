// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Per-platform release gates for capabilities that need packaged evidence.

use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::util::*;
use super::{Ctx, DaemonState};

const MANIFEST: &str = include_str!("../../platform-gates.json");
const CAPABILITIES: [&str; 2] = ["vpn", "media"];

#[derive(Deserialize)]
struct Manifest {
    platforms: BTreeMap<String, BTreeMap<String, Entry>>,
}

#[derive(Deserialize)]
struct Entry {
    open: bool,
    reason: String,
    evidence: Option<Value>,
}

/// Effective state of one gated capability.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Gate {
    pub(crate) open: bool,
    pub(crate) platform: &'static str,
    pub(crate) reason: String,
    pub(crate) development: bool,
}

fn has_evidence(evidence: Option<&Value>) -> bool {
    evidence.is_some_and(|value| {
        ["reviewer", "date", "build", "record"].iter().all(|key| {
            value
                .get(key)
                .and_then(Value::as_str)
                .is_some_and(|text| !text.trim().is_empty())
        })
    })
}

fn evaluate(manifest: &str, platform: &'static str, capability: &str, dev: bool) -> Gate {
    if dev {
        return Gate {
            open: true,
            platform,
            reason: String::new(),
            development: true,
        };
    }
    let entry = serde_json::from_str::<Manifest>(manifest)
        .ok()
        .and_then(|mut m| m.platforms.remove(platform))
        .and_then(|mut caps| caps.remove(capability));
    let (open, reason) = match entry {
        Some(entry) if entry.open && has_evidence(entry.evidence.as_ref()) => (true, String::new()),
        Some(entry) if !entry.reason.is_empty() => (false, entry.reason),
        _ => (
            false,
            format!("{capability} is not available on this platform"),
        ),
    };
    Gate {
        open,
        platform,
        reason,
        development: false,
    }
}

impl Ctx {
    pub(crate) fn gate(&self, capability: &str) -> Gate {
        evaluate(
            MANIFEST,
            std::env::consts::OS,
            capability,
            self.dev_gates.load(Ordering::Relaxed),
        )
    }

    pub(crate) fn gates(&self) -> BTreeMap<&'static str, Gate> {
        CAPABILITIES
            .iter()
            .map(|name| (*name, self.gate(name)))
            .collect()
    }

    /// Refuses when the platform gate for `capability` is closed.
    pub(crate) fn require_gate(&self, capability: &str) -> WfResult<()> {
        let gate = self.gate(capability);
        if gate.open {
            Ok(())
        } else {
            Err(unavailable(gate.reason))
        }
    }

    /// Whether development gates are open, which permits virtual devices.
    pub(crate) fn development(&self) -> bool {
        self.dev_gates.load(Ordering::Relaxed)
    }
}

impl DaemonState {
    /// Opens platform gates for development and testing. Release builds
    /// refuse this unless built with the `dev-gates` feature.
    ///
    /// # Errors
    ///
    /// Returns an error in release builds.
    pub fn open_development_gates(&self) -> Result<(), crate::error::DaemonError> {
        if !cfg!(any(debug_assertions, feature = "dev-gates")) {
            return Err(denied("development gates are disabled in release builds"));
        }
        let ctx = self
            .workflow_ctx()
            .ok_or_else(|| unavailable("workflows are not running"))?;
        ctx.dev_gates.store(true, Ordering::Relaxed);
        ctx.changed();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gates_fail_closed() {
        assert!(!evaluate("{}", "linux", "vpn", false).open);
        assert!(!evaluate(MANIFEST, "plan9", "vpn", false).open);
        let bare = r#"{"platforms":{"linux":{"vpn":{"open":true,"reason":"","evidence":null}}}}"#;
        assert!(!evaluate(bare, "linux", "vpn", false).open);
        let proven = r#"{"platforms":{"linux":{"vpn":{"open":true,"reason":"","evidence":{"reviewer":"a","date":"b","build":"c","record":"d"}}}}}"#;
        assert!(evaluate(proven, "linux", "vpn", false).open);
        assert!(serde_json::from_str::<Manifest>(MANIFEST).is_ok());
    }
}
