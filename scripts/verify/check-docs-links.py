#!/usr/bin/env python3
"""Validate local Markdown links and generated GitHub Pages site targets."""

import json
import pathlib
import re
import sys


LINK_RE = re.compile(r"\[[^\]]+\]\(([^)]+)\)")
HREF_RE = re.compile(r'(?:href|src)="([^"]+)"')
PHASE_RE = re.compile(r"(?i)\bphases?\b")
INLINE_SCRIPT_RE = re.compile(r"<script(?![^>]*\bsrc=)[^>]*>", re.I)
SEARCH_HREF_RE = re.compile(r"^(?:index\.html|[a-z0-9-]+\.html|runbooks/[a-z0-9-]+\.html)$")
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
    if not target or target.startswith(("#", "http://", "https://", "mailto:", "data:", "tel:")):
        return None
    if target.startswith("/"):
        return None
    return target.split("#", 1)[0]


def main() -> int:
    root = pathlib.Path(__file__).resolve().parents[2]
    errors: list[str] = []
    markdown_files = [root / "README.md", root / "CONTRIBUTING.md", root / "SECURITY.md", root / "GOVERNANCE.md"]
    for path in sorted((root / "docs").rglob("*.md")):
        relative = path.relative_to(root)
        if "site" not in relative.parts:
            markdown_files.append(path)
    checked_md = 0
    for path in markdown_files:
        if not path.is_file():
            continue
        text = path.read_text(encoding="utf-8")
        for match in PHASE_RE.finditer(text):
            line = text.count("\n", 0, match.start()) + 1
            errors.append(f"{path.relative_to(root)}:{line}: remove build-phase reference {match.group(0)!r}")
        for match in LINK_RE.finditer(text):
            target = local_target(match.group(1))
            if target is None:
                continue
            checked_md += 1
            resolved = (path.parent / target).resolve()
            if not resolved.exists():
                errors.append(f"{path.relative_to(root)}: broken link {match.group(1)}")
    if (root / "docs/i18n/pseudo.json").exists():
        errors.append("docs/i18n/pseudo.json must not exist (docs pseudo locale removed)")
    site = root / "docs/site"
    if not site.is_dir():
        errors.append("missing generated docs/site")
    else:
        checked_site = 0
        if (site / "pseudo").exists():
            errors.append("docs/site/pseudo must not exist (docs pseudo locale removed)")
        for locale in ["en", "fr", "zh-CN", "ar", "es"]:
            for slug in ["index.html", "quickstart.html", "install.html", "user-guide.html",
                         "operator-guide.html", "cli-reference.html", "configuration-guide.html",
                         "troubleshooting.html", "roles.html", "policy.html", "release-process.html", "threat-model.html", "documentation-guide.html",
                         "features.html", "programs.html", "settings-reference.html", "networking-guide.html",
                         "content-guide.html", "plugins-guide.html", "constrained-guide.html", "identity-guide.html",
                         "observability-guide.html", "limits.html", "security.html", "verification.html"]:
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
                if not isinstance(href, str) or not SEARCH_HREF_RE.match(href):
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
        for path in sorted(site.rglob("*.html")):
            text = path.read_text(encoding="utf-8")
            if INLINE_SCRIPT_RE.search(text):
                errors.append(f"{path.relative_to(root)}: generated pages must not use inline scripts")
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
                if raw.endswith(".md"):
                    errors.append(f"{path.relative_to(root)}: generated site still links Markdown source {raw}")
        print(f"docs-links: checked {checked_md} Markdown links and {checked_site} site links")
    if errors:
        for error in errors:
            print(f"docs-links: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
