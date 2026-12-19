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
