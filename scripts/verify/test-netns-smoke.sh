#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Lightweight dry-run regression test for scripts/netns-smoke.sh using stub
# host tools so it can run without root/netns on pre-commit and CI hosts.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
tmp="$(mktemp -d)"
cleanup() {
  rm -rf -- "$tmp"
}
trap cleanup EXIT

mkdir -p "$tmp/bin"
cat > "$tmp/bin/id" <<'EOF'
#!/usr/bin/env bash
echo 0
EOF
for tool in ip tc cargo sleep; do
  cat > "$tmp/bin/$tool" <<'EOF'
#!/usr/bin/env bash
exit 0
EOF
done
chmod +x "$tmp/bin/"*

cd "$root"
PATH="$tmp/bin:$PATH" bash scripts/netns-smoke.sh >/dev/null
echo "netns-smoke: dry-run harness passed"
