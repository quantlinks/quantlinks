//! Phase 31 docs-site link integrity and locale review ledger checks.
#![allow(
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "docs integrity test runs repo link checker and validates locale review metadata"
)]

use std::path::PathBuf;
use std::process::Command;

#[test]
fn docs_links_and_locale_review_ledger_are_valid() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let output = Command::new("python3")
        .arg(root.join("scripts/verify/check-docs-links.py"))
        .current_dir(&root)
        .output()
        .expect("run docs link checker");
    assert!(
        output.status.success(),
        "docs link checker failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let review: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("docs/i18n/review-status.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        review.get("schema").and_then(serde_json::Value::as_str),
        Some("quantlinks-locale-review-v1")
    );
    for locale in ["en", "fr", "zh-CN", "ar", "es"] {
        assert!(
            review
                .get("locales")
                .and_then(|locales| locales.get(locale))
                .is_some(),
            "missing locale review entry for {locale}"
        );
    }
    assert!(
        review
            .get("locales")
            .and_then(|locales| locales.get("pseudo"))
            .is_none(),
        "docs pseudo locale must not remain in the review ledger"
    );
    assert!(
        !root.join("docs/i18n/pseudo.json").exists(),
        "docs pseudo locale catalog must not exist"
    );
    assert!(
        !root.join("docs/site/pseudo").exists(),
        "docs pseudo locale output must not exist"
    );
    let page = std::fs::read_to_string(root.join("docs/site/en/quickstart.html")).unwrap();
    assert!(
        page.contains("href=\"install.html\""),
        "docs site should rewrite .md cross-links"
    );
    assert!(!page.contains("href=\"install.md\""));
    assert!(page.contains("class=\"site-header\""));
    assert!(page.contains("class=\"sidebar\""));
    assert!(page.contains("class=\"toc\""));
    assert!(page.contains("data-copy-button"));
    assert!(page.contains("../en/search-index.js"));
    assert!(page.contains("../site.js"));
    let home = std::fs::read_to_string(root.join("docs/site/en/index.html")).unwrap();
    assert!(home.contains("class=\"hero\""));
    assert!(home.contains("class=\"hero-mark\""));
    assert!(!home.contains("class=\"alpha-pill\""));
    let root_index = std::fs::read_to_string(root.join("docs/site/index.html")).unwrap();
    assert!(root_index.contains("class=\"locale-grid\""));
    assert!(!root_index.contains("alpha-pill"));
    let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
    assert!(readme.contains("## Get the app"));
    assert!(!readme.contains("alpha testing"));
}
