#!/usr/bin/env bash
# Identity/recovery one-shot tooling wrapper for self-hosted deployments.
set -euo pipefail
exec /usr/bin/quantlinks-identity "$@"
