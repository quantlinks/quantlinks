// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
// Parsing helpers for the dashboard's VPN route list. Full tunnel is selected
// with split_tunnel = false; vpn.routes only carries overlay/split prefixes and
// must never contain a default route (prefix length 0).

export interface ParsedVpnRoutes {
  routes: string[];
  defaultRoute: string | null;
}

function isDefaultRoute(route: string): boolean {
  const slash = route.lastIndexOf("/");
  if (slash < 0) return false;
  const suffix = route.slice(slash + 1).trim();
  return /^\d+$/.test(suffix) && Number(suffix) === 0;
}

export function parseVpnRoutes(text: string): ParsedVpnRoutes {
  let source = text.trim();
  if (source.startsWith("[")) {
    try {
      const parsed: unknown = JSON.parse(source);
      if (Array.isArray(parsed)) {
        const routes = parsed
          .filter((item): item is string => typeof item === "string")
          .map((route) => route.trim())
          .filter((route) => route.length > 0);
        return {
          routes,
          defaultRoute: routes.find(isDefaultRoute) ?? null,
        };
      }
    } catch {
      // Fall through to plain comma/newline parsing for user-entered drafts.
    }
  }
  if (
    (source.startsWith('"') && source.endsWith('"')) ||
    (source.startsWith("'") && source.endsWith("'"))
  ) {
    source = source.slice(1, -1);
  }
  const routes = source
    .split(/[\n,]+/)
    .map((route) => route.trim())
    .filter((route) => route.length > 0);
  return {
    routes,
    defaultRoute: routes.find(isDefaultRoute) ?? null,
  };
}

export function vpnRoutesDisplayText(text: string): string {
  return parseVpnRoutes(text).routes.join(", ");
}
