// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Regression guard for desktop build hook paths and Playwright live-test
//! isolation (Windows Tauri cwd and default UI test suite failures).
#![allow(
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert repository packaging command and test-isolation invariants"
)]

use std::path::{Component, Path, PathBuf};

fn normalize(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                normalized.pop();
            }
            Component::CurDir => {}
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

#[test]
fn tauri_build_hooks_resolve_from_app_dir() {
    let root = repo_root();
    let config_text =
        std::fs::read_to_string(root.join("crates/net-ui/src-tauri/tauri.conf.json")).unwrap();
    let config: serde_json::Value = serde_json::from_str(&config_text).unwrap();
    let tauri_dir = root.join("crates/net-ui/src-tauri");
    let app_dir = root.join("crates/net-ui");
    let frontend_dist = config
        .get("build")
        .and_then(|build| build.get("frontendDist"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    assert!(
        normalize(&tauri_dir.join(frontend_dist)) == normalize(&app_dir.join("web/dist")),
        "frontendDist must resolve from src-tauri to crates/net-ui/web/dist: {frontend_dist}"
    );
    for hook in ["beforeBuildCommand", "beforeDevCommand"] {
        let command = config
            .get("build")
            .and_then(|build| build.get(hook))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        assert!(
            !command.contains("cd .."),
            "{hook} must not depend on src-tauri cwd: {command}"
        );
        assert!(
            !command.contains("crates/net-ui/web"),
            "{hook} must not use a repo-root path from the crates/net-ui cwd: {command}"
        );
        assert!(
            command.contains("cd web"),
            "{hook} must cd into web relative to the crates/net-ui app dir: {command}"
        );
        assert!(
            app_dir.join("web/package.json").is_file(),
            "referenced frontend package.json must exist"
        );
        assert!(
            app_dir.join("web/build.mjs").is_file(),
            "referenced frontend build script must exist"
        );
    }
}

#[test]
fn live_playwright_lane_is_isolated_from_default_suite() {
    let root = repo_root();
    let default_config =
        std::fs::read_to_string(root.join("crates/net-ui/web/playwright.config.ts")).unwrap();
    assert!(
        default_config.contains("testIgnore") && default_config.contains("live-e2e.spec.ts"),
        "default Playwright suite must ignore live-e2e.spec.ts"
    );
    let live_config =
        std::fs::read_to_string(root.join("crates/net-ui/web/playwright.live.config.ts")).unwrap();
    assert!(
        live_config.contains("testMatch") && live_config.contains("live-e2e.spec.ts"),
        "live Playwright config must select live-e2e.spec.ts"
    );
    let live_spec =
        std::fs::read_to_string(root.join("crates/net-ui/web/tests/live-e2e.spec.ts")).unwrap();
    assert!(live_spec.contains("QUANTLINKS_LIVE_URL"));
    assert!(live_spec.contains("test.skip"));
}

#[test]
fn tauri_bundle_icons_include_valid_windows_ico() {
    let root = repo_root();
    let config_text =
        std::fs::read_to_string(root.join("crates/net-ui/src-tauri/tauri.conf.json")).unwrap();
    let config: serde_json::Value = serde_json::from_str(&config_text).unwrap();
    let icons = config
        .get("bundle")
        .and_then(|bundle| bundle.get("icon"))
        .and_then(serde_json::Value::as_array)
        .unwrap();
    let icon_names: Vec<&str> = icons.iter().filter_map(serde_json::Value::as_str).collect();
    assert!(icon_names.contains(&"icons/icon.png"));
    assert!(
        icon_names.contains(&"icons/icon.ico"),
        "tauri-build requires icons/icon.ico for the Windows resource file"
    );
    let png = std::fs::read(root.join("crates/net-ui/src-tauri/icons/icon.png")).unwrap();
    assert_eq!(png.get(..8), Some(&b"\x89PNG\r\n\x1a\n"[..]));
    let ico = std::fs::read(root.join("crates/net-ui/src-tauri/icons/icon.ico")).unwrap();
    assert_eq!(ico.get(..4), Some(&[0, 0, 1, 0][..]));
    let image_count = ico
        .get(4..6)
        .and_then(|bytes| <[u8; 2]>::try_from(bytes).ok())
        .map_or(0, u16::from_le_bytes);
    assert!(
        image_count >= 1,
        "ICO resource must contain at least one image"
    );
}
