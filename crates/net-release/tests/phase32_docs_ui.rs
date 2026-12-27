// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Docs-site client-script safety and presentation regression checks.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "docs UI test inspects generated static site assets and encoded search indexes"
)]

use std::path::PathBuf;

use net_release::build_docs_site;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

#[test]
fn docs_site_scripts_validate_search_targets_and_avoid_dom_html_sinks() {
    let root = repo_root();
    let files = build_docs_site(&root).unwrap();
    let site_js = String::from_utf8(files.get("site.js").unwrap().clone()).unwrap();
    for forbidden in [
        "innerHTML",
        "outerHTML",
        "insertAdjacentHTML",
        "document.write",
        "srcdoc",
        "eval(",
        "new Function",
        "getAttribute(\"data-locale-base\")",
    ] {
        assert!(
            !site_js.contains(forbidden),
            "site.js must not contain {forbidden}"
        );
    }
    assert!(site_js.contains("safeSearchHref("));
    assert!(site_js.contains("currentLocaleBase("));
    assert!(site_js.contains("link.href = localeBase + safeSearchHref(entry.href);"));

    for locale in ["en", "fr", "zh-CN", "ar", "es"] {
        let index_path = format!("{locale}/search-index.js");
        let index = String::from_utf8(files.get(&index_path).unwrap().clone()).unwrap();
        let prefix = "window.__QL_SEARCH_INDEX__ = ";
        let stripped = index.trim();
        assert!(stripped.starts_with(prefix));
        assert!(stripped.ends_with(';'));
        let entries_json: serde_json::Value =
            serde_json::from_str(&stripped[prefix.len()..stripped.len() - 1]).unwrap();
        let entries = entries_json.as_array().unwrap();
        assert!(
            !entries.is_empty(),
            "search index must contain page entries"
        );
        for entry in entries {
            let object = entry.as_object().unwrap();
            let href = object
                .get("href")
                .and_then(serde_json::Value::as_str)
                .unwrap();
            assert!(
                href == "index.html"
                    || href.strip_suffix(".html").is_some()
                        && (href.chars().all(|ch| ch.is_ascii_lowercase()
                            || ch.is_ascii_digit()
                            || matches!(ch, '-' | '.' | '/'))
                            && !href.starts_with('/')
                            && !href.contains("..")),
                "unsafe generated search href {href}"
            );
            assert!(
                object
                    .get("title")
                    .and_then(serde_json::Value::as_str)
                    .is_some()
            );
            assert!(
                object
                    .get("text")
                    .and_then(serde_json::Value::as_str)
                    .is_some()
            );
            assert!(
                object
                    .get("headings")
                    .and_then(serde_json::Value::as_array)
                    .is_some()
            );
        }
        let page =
            String::from_utf8(files.get(&format!("{locale}/index.html")).unwrap().clone()).unwrap();
        assert!(page.contains("class=\"hero\""));
        assert!(!page.contains("data-locale-base"));
        assert!(!page.contains("<script>"));
        assert!(page.contains("site.js"));
        assert!(page.contains("search-index.js"));
    }
}
