#!/usr/bin/env python3
"""Validate local Markdown links and generated GitHub Pages site targets."""

import pathlib
import re
import sys


LINK_RE = re.compile(r"\[[^\]]+\]\(([^)]+)\)")
HREF_RE = re.compile(r'(?:href|src)="([^"]+)"')
PHASE_RE = re.compile(r"(?i)\bphases?\b")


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
        if "site" not in path.parts:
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
    site = root / "docs/site"
    if not site.is_dir():
        errors.append("missing generated docs/site")
    else:
        checked_site = 0
        for locale in ["en", "fr", "zh-CN", "ar", "es", "pseudo"]:
            for slug in ["index.html", "quickstart.html", "install.html", "user-guide.html",
                         "operator-guide.html", "cli-reference.html", "configuration-guide.html",
                         "troubleshooting.html", "roles.html", "policy.html", "threat-model.html"]:
                if not (site / locale / slug).is_file():
                    errors.append(f"docs/site/{locale}/{slug} missing")
        for required in ["site.css", "site.js", ".nojekyll", "assets/logo.svg"]:
            if not (site / required).is_file():
                errors.append(f"docs/site/{required} missing")
        for locale in ["en", "fr", "zh-CN", "ar", "es", "pseudo"]:
            if not (site / locale / "search-index.js").is_file():
                errors.append(f"docs/site/{locale}/search-index.js missing")
        for path in sorted(site.rglob("*.html")):
            text = path.read_text(encoding="utf-8")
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
