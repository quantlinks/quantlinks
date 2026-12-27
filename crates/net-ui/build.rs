// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Build-time locale catalog validation, documentation anchor validation, and
//! embedded frontend bundle generation.

#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::disallowed_methods,
    clippy::format_push_string,
    clippy::missing_docs_in_private_items,
    clippy::only_used_in_recursion,
    clippy::panic,
    clippy::redundant_clone,
    clippy::std_instead_of_alloc,
    clippy::unwrap_used,
    reason = "build scripts read Cargo manifest environment, validate checked-in assets, and abort compilation on missing locale catalogs or bundles"
)]

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[allow(
    dead_code,
    unreachable_pub,
    reason = "shared catalog validator module is compiled into both build.rs and the library"
)]
#[path = "src/locale_check.rs"]
mod locale_check;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let web_dir = manifest_dir.join("web");
    let locales_dir = web_dir.join("locales");
    let dist_dir = web_dir.join("dist");
    let docs_path = web_dir.join("docs").join("ui-guide.md");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", docs_path.display());
    println!("cargo:rerun-if-changed={}", locales_dir.display());

    validate_locales(&locales_dir);
    validate_docs(&docs_path);
    generate_assets(&dist_dir);
}

fn validate_locales(locales_dir: &Path) {
    let mut catalogs = BTreeMap::new();
    for locale in locale_check::ALL_LOCALES {
        let path = locales_dir.join(format!("{locale}.ftl"));
        println!("cargo:rerun-if-changed={}", path.display());
        let source = fs::read_to_string(&path).unwrap_or_else(|error| {
            panic!(
                "net-ui locale catalog {} is missing: {error}",
                path.display()
            )
        });
        let _inserted = catalogs.insert(String::from(locale), source);
    }
    if let Err(errors) = locale_check::validate_catalogs(&catalogs) {
        let details = errors.join("\n  - ");
        panic!("net-ui locale catalog validation failed:\n  - {details}");
    }
}

fn validate_docs(docs_path: &Path) {
    let source = fs::read_to_string(docs_path)
        .unwrap_or_else(|error| panic!("net-ui docs {} are missing: {error}", docs_path.display()));
    let anchors = doc_anchors(&source);
    for required in locale_check::REQUIRED_DOC_ANCHORS {
        assert!(
            anchors.iter().any(|anchor| anchor == required),
            "net-ui docs are missing required pinned anchor #{required}"
        );
    }
    let mut unique = anchors.clone();
    unique.sort_unstable();
    let before = unique.len();
    unique.dedup();
    assert!(
        unique.len() == before,
        "net-ui docs contain duplicate pinned anchors"
    );
}

fn doc_anchors(markdown: &str) -> Vec<String> {
    let mut anchors = Vec::new();
    for line in markdown.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("## ") else {
            continue;
        };
        let Some(start) = rest.rfind("{#") else {
            continue;
        };
        let Some(end) = rest[start.saturating_add(2)..].find('}') else {
            continue;
        };
        let anchor = &rest[start.saturating_add(2)..start.saturating_add(2).saturating_add(end)];
        if !anchor.is_empty() {
            anchors.push(String::from(anchor));
        }
    }
    anchors
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            println!("cargo:rerun-if-changed={}", path.display());
            collect_files(root, &path, out);
        } else if path.is_file() {
            println!("cargo:rerun-if-changed={}", path.display());
            out.push(path);
        }
    }
}

fn mime_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
    {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "md" => "text/markdown; charset=utf-8",
        "txt" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        _ => "application/octet-stream",
    }
}

fn generate_assets(dist_dir: &Path) {
    assert!(
        dist_dir.is_dir(),
        "net-ui frontend bundle {} is missing; run `pnpm install --frozen-lockfile && pnpm run build` in crates/net-ui/web",
        dist_dir.display()
    );
    println!("cargo:rerun-if-changed={}", dist_dir.display());
    let mut files = Vec::new();
    collect_files(dist_dir, dist_dir, &mut files);
    files.sort();
    assert!(
        !files.is_empty(),
        "net-ui frontend bundle {} is empty",
        dist_dir.display()
    );
    let mut generated = String::from(
        "// Generated by build.rs from crates/net-ui/web/dist.\n\
         const EMBEDDED_ASSETS: &[EmbeddedAsset] = &[\n",
    );
    for path in &files {
        let Ok(relative) = path.strip_prefix(dist_dir) else {
            continue;
        };
        let relative_text = relative
            .components()
            .map(|component| component.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        let mime = mime_for(path);
        generated.push_str(&format!(
            "    EmbeddedAsset {{ path: \"{relative_text}\", bytes: include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/web/dist/{relative_text}\")), content_type: \"{mime}\" }},\n"
        ));
    }
    generated.push_str("];\n");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap_or_default());
    let output = out_dir.join("assets.rs");
    fs::write(&output, generated).unwrap_or_else(|error| {
        panic!("failed to write {}: {error}", output.display());
    });
}
