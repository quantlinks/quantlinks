// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import type { I18n } from "./i18n";

// Maps low-level browser/daemon failures to short, actionable messages while
// preserving specific validation errors that are already human-readable.
export function friendlyErrorMessage(raw: string, i18n: I18n): string {
  const message = raw.replace(/^Error:\s*/i, "").trim();
  const lower = message.toLowerCase();
  let key: string | null = null;
  if (
    lower.includes("failed to fetch") ||
    lower.includes("networkerror") ||
    lower.includes("load failed") ||
    lower.includes("connection refused") ||
    lower.includes("econnrefused")
  ) {
    key = "error-daemon-unreachable";
  } else if (lower.includes("launch token") || lower.includes("http 403") || lower.includes("unauthorized")) {
    key = "error-session-rejected";
  } else if (lower.includes("http 404") || lower.includes("unknown local api method")) {
    key = "error-api-mismatch";
  } else if (lower.includes("timeout") || lower.includes("timed out") || lower.includes("aborted")) {
    key = "error-timeout";
  } else if (lower.includes("invalid json") || lower.includes("invalid payload")) {
    key = "error-bad-response";
  } else if (lower.includes("permission denied") || lower.includes("permissionerror")) {
    key = "error-permission";
  } else if (/^\s*at\s|\bat\s+\S+:\d+:\d+/.test(message) || message.includes("stack trace")) {
    key = "error-generic";
  }
  if (key === null) return message;
  return i18n.t(key);
}
