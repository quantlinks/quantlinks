#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Validate local Markdown links and generated GitHub Pages site targets."""

import json
import pathlib
import re
import sys


LINK_RE = re.compile(r"\[[^\]]+\]\(([^)]+)\)")
IMAGE_RE = re.compile(r"!\[[^\]]*\]\(([^)]+)\)")
HREF_RE = re.compile(r'(?:href|src)="([^"]+)"')
PHASE_RE = re.compile(r"(?i)\bphases?\b")
STATUS_RE = re.compile(
    r"(?i)(\*\*status:\*\*|\*\*implementation status:\*\*|status and exposure|implemented feature|not implemented|currently reports|are implemented and covered)"
)
STATUS_EXEMPT = {"docs/decisions", "docs/verification.md", "docs/threat-model.md", "docs/release-engineering.md", "docs/README.md"}
PROJECT_NOTICE_RE = re.compile(
    r"(?i)(\*\*prototype notice:\*\*|\*\*alpha notice:\*\*|\bprototype notice\b|\balpha notice\b|\bearly-alpha\b|\balpha software\b|\bin alpha testing\b|\bnot production-hardened\b|\bsecurity-audited\b)"
)
PROJECT_NOTICE_EXEMPT = {"docs/decisions"}
INLINE_SCRIPT_RE = re.compile(r"<script(?![^>]*\bsrc=)[^>]*>", re.I)
CSP_META_RE = re.compile(
    r'<meta\s+http-equiv="Content-Security-Policy"\s+content="([^"]+)"', re.I
)
REFERRER_META_RE = re.compile(r'<meta\s+name="referrer"\s+content="([^"]+)"', re.I)
DOC_PAGE_SLUG_RE = re.compile(r'slug:\s*"([^"]+)"')
UNSAFE_DOM_SINKS = [
    "innerHTML",
    "outerHTML",
    "insertAdjacentHTML",
    "document.write",
    "srcdoc",
    "eval(",
    "new Function",
]


def local_target(raw: str) -> str | None:
    target = raw.strip().strip("<>")
    if not target:
        return None
    # Markdown links and images may carry an optional quoted title after the URL.
    if " " in target or "\t" in target:
        target = target.split(None, 1)[0]
    if target.startswith(("#", "http://", "https://", "mailto:", "data:", "tel:")):
        return None
    if target.startswith("/"):
        return None
    return target.split("#", 1)[0]


def markdown_source_link(raw: str) -> bool:
    target = local_target(raw)
    return target is not None and target.endswith(".md")


def required_site_slugs(root: pathlib.Path) -> list[str]:
    source = (root / "crates/net-release/src/docsgen.rs").read_text(encoding="utf-8")
    start = source.find("pub const DOC_PAGES")
    if start < 0:
        raise SystemExit("docs-links: DOC_PAGES not found in crates/net-release/src/docsgen.rs")
    end = source.find("];", start)
    slugs = DOC_PAGE_SLUG_RE.findall(source[start:end])
    if not slugs:
        raise SystemExit("docs-links: DOC_PAGES slugs not found")
    return ["index.html" if slug == "home" else f"{slug}.html" for slug in slugs]


def main() -> int:
    root = pathlib.Path(__file__).resolve().parents[2]
    errors: list[str] = []
    markdown_files = [
        root / "AGENTS.md",
        root / "README.md",
        root / "CONTRIBUTING.md",
        root / "SECURITY.md",
        root / "GOVERNANCE.md",
        root / "SUPPORT.md",
        root / "MAINTAINERS.md",
        root / "ROADMAP.md",
    ]
    markdown_files.extend(sorted((root / "crates").glob("*/README.md")))
    for path in sorted((root / "docs").rglob("*.md")):
        relative = path.relative_to(root)
        if "site" not in relative.parts:
            markdown_files.append(path)
    adr_dir = root / "docs/decisions"
    adr_numbers: dict[str, str] = {}
    adr_index = (adr_dir / "README.md").read_text(encoding="utf-8") if (adr_dir / "README.md").is_file() else ""
    for adr_path in sorted(adr_dir.glob("*.md")):
        if adr_path.name in {"README.md", "template.md"}:
            continue
        number_match = re.match(r"^(\d{4})-", adr_path.name)
        if number_match is None:
            errors.append(f"docs/decisions/{adr_path.name}: ADR filename must start with a four-digit number")
        else:
            number = number_match.group(1)
            if number in adr_numbers:
                errors.append(
                    f"docs/decisions/{adr_path.name}: duplicate ADR number {number} (also {adr_numbers[number]})"
                )
            else:
                adr_numbers[number] = adr_path.name
        if f"({adr_path.name})" not in adr_index:
            errors.append(f"docs/decisions/{adr_path.name}: ADR is not listed in docs/decisions/README.md")
    checked_md = 0
    for path in markdown_files:
        if not path.is_file():
            continue
        text = path.read_text(encoding="utf-8")
        for match in PHASE_RE.finditer(text):
            line = text.count("\n", 0, match.start()) + 1
            errors.append(f"{path.relative_to(root)}:{line}: remove build-phase reference {match.group(0)!r}")
        relative_text = path.relative_to(root).as_posix()
        if not any(relative_text == exempt or relative_text.startswith(exempt + "/") for exempt in STATUS_EXEMPT):
            for match in STATUS_RE.finditer(text):
                line = text.count("\n", 0, match.start()) + 1
                errors.append(f"{relative_text}:{line}: remove implementation-status phrasing {match.group(0)!r}")
        if not any(relative_text == exempt or relative_text.startswith(exempt + "/") for exempt in PROJECT_NOTICE_EXEMPT):
            for match in PROJECT_NOTICE_RE.finditer(text):
                line = text.count("\n", 0, match.start()) + 1
                errors.append(f"{relative_text}:{line}: remove project-status notice {match.group(0)!r}")
        for match in LINK_RE.finditer(text):
            target = local_target(match.group(1))
            if target is None:
                continue
            checked_md += 1
            resolved = (path.parent / target).resolve()
            if not resolved.exists():
                errors.append(f"{path.relative_to(root)}: broken link {match.group(1)}")
        for match in IMAGE_RE.finditer(text):
            target = local_target(match.group(1))
            if target is None:
                continue
            resolved = (path.parent / target).resolve()
            if not resolved.is_file():
                errors.append(f"{path.relative_to(root)}: broken image {match.group(1)}")
    if (root / "docs/i18n/pseudo.json").exists():
        errors.append("docs/i18n/pseudo.json must not exist (docs pseudo locale removed)")
    site = root / "docs/site"
    if not site.is_dir():
        errors.append("missing generated docs/site")
    else:
        checked_site = 0
        if (site / "pseudo").exists():
            errors.append("docs/site/pseudo must not exist (docs pseudo locale removed)")
        required_slugs = required_site_slugs(root)
        allowed_search_hrefs = set(required_slugs)
        for locale in ["en", "fr", "zh-CN", "ar", "es"]:
            for slug in required_slugs:
                if not (site / locale / slug).is_file():
                    errors.append(f"docs/site/{locale}/{slug} missing")
        for required in ["site.css", "site.js", ".nojekyll", "assets/logo.svg"]:
            if not (site / required).is_file():
                errors.append(f"docs/site/{required} missing")
        for locale in ["en", "fr", "zh-CN", "ar", "es"]:
            index_path = site / locale / "search-index.js"
            if not index_path.is_file():
                errors.append(f"docs/site/{locale}/search-index.js missing")
                continue
            index_text = index_path.read_text(encoding="utf-8")
            prefix = "window.__QL_SEARCH_INDEX__ = "
            stripped = index_text.strip()
            if not stripped.startswith(prefix) or not stripped.endswith(";"):
                errors.append(f"docs/site/{locale}/search-index.js has unexpected framing")
                continue
            try:
                entries = json.loads(stripped[len(prefix):-1])
            except json.JSONDecodeError as error:
                errors.append(f"docs/site/{locale}/search-index.js invalid JSON: {error}")
                continue
            if not isinstance(entries, list) or not entries:
                errors.append(f"docs/site/{locale}/search-index.js must contain page entries")
                continue
            for entry in entries:
                if not isinstance(entry, dict):
                    errors.append(f"docs/site/{locale}/search-index.js entry is not an object")
                    continue
                href = entry.get("href")
                if not isinstance(href, str) or href not in allowed_search_hrefs:
                    errors.append(f"docs/site/{locale}/search-index.js unsafe href {href!r}")
                if not isinstance(entry.get("title"), str) or not isinstance(entry.get("text"), str):
                    errors.append(f"docs/site/{locale}/search-index.js entry missing title/text strings")
                if not isinstance(entry.get("headings"), list):
                    errors.append(f"docs/site/{locale}/search-index.js entry missing headings list")
        js_paths = [root / "crates/net-release/assets/docs/site.js", site / "site.js"]
        for js_path in js_paths:
            if not js_path.is_file():
                errors.append(f"{js_path.relative_to(root)} missing")
                continue
            js_text = js_path.read_text(encoding="utf-8")
            for sink in UNSAFE_DOM_SINKS:
                if sink in js_text:
                    errors.append(f"{js_path.relative_to(root)} contains unsafe DOM sink {sink!r}")
            if "safeSearchHref(" not in js_text or "currentLocaleBase(" not in js_text:
                errors.append(f"{js_path.relative_to(root)} must validate search targets and derive locale base from location")
            if 'getAttribute("data-locale-base")' in js_text:
                errors.append(f"{js_path.relative_to(root)} must not build URLs from DOM attributes")
        html_ids: dict[pathlib.Path, set[str]] = {}
        for path in sorted(site.rglob("*.html")):
            text = path.read_text(encoding="utf-8")
            html_ids[path.resolve()] = set(re.findall(r'id="([^"]+)"', text)) | set(
                re.findall(r"id='([^']+)'", text)
            )
            if INLINE_SCRIPT_RE.search(text):
                errors.append(f"{path.relative_to(root)}: generated pages must not use inline scripts")
            csp_match = CSP_META_RE.search(text)
            if not csp_match:
                errors.append(f"{path.relative_to(root)}: generated page missing Content-Security-Policy meta")
            else:
                csp = csp_match.group(1)
                for required in ("default-src 'self'", "script-src 'self'", "style-src 'self'", "object-src 'none'"):
                    if required not in csp:
                        errors.append(f"{path.relative_to(root)}: CSP missing {required!r}")
                for forbidden in ("unsafe-inline", "unsafe-eval"):
                    if forbidden in csp:
                        errors.append(f"{path.relative_to(root)}: CSP must not allow {forbidden}")
            referrer_match = REFERRER_META_RE.search(text)
            if not referrer_match or referrer_match.group(1) not in ("no-referrer", "same-origin", "strict-origin-when-cross-origin"):
                errors.append(f"{path.relative_to(root)}: generated page missing restrictive referrer policy meta")
            if "alpha-pill" in text or re.search(r"(?i)prototype notice|alpha notice|early-alpha|alpha software", text):
                errors.append(f"{path.relative_to(root)}: generated page contains removed project-status notice")
            for match in HREF_RE.finditer(text):
                raw = match.group(1)
                target = local_target(raw)
                if target is None:
                    if raw.startswith("#") or raw.startswith(("http://", "https://", "mailto:", "data:", "tel:")):
                        continue
                    errors.append(f"{path.relative_to(root)}: unsafe absolute link {raw}")
                    continue
                checked_site += 1
                resolved = (path.parent / target).resolve()
                try:
                    resolved.relative_to(site.resolve())
                except ValueError:
                    errors.append(f"{path.relative_to(root)}: link escapes docs/site: {raw}")
                    continue
                if not resolved.is_file():
                    errors.append(f"{path.relative_to(root)}: broken site link {raw}")
                elif resolved.suffix == ".html" and "#" in raw:
                    fragment = raw.split("#", 1)[1]
                    target_ids = html_ids.get(resolved.resolve())
                    if target_ids is None:
                        target_ids = set(re.findall(r'id="([^"]+)"', resolved.read_text(encoding="utf-8")))
                        html_ids[resolved.resolve()] = target_ids
                    if fragment and fragment not in target_ids:
                        errors.append(
                            f"{path.relative_to(root)}: broken site anchor {raw}"
                        )
                if markdown_source_link(raw):
                    errors.append(f"{path.relative_to(root)}: generated site still links Markdown source {raw}")
        print(f"docs-links: checked {checked_md} Markdown links and {checked_site} site links")
    if errors:
        for error in errors:
            print(f"docs-links: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
