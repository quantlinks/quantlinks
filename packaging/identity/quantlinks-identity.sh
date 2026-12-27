#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Identity/recovery one-shot tooling wrapper for self-hosted deployments.
set -euo pipefail
exec /usr/bin/quantlinks-identity "$@"
