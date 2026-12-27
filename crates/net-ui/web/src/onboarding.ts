// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
// First-run setup draft, persistence, and smart defaults. The wizard keeps
// user-visible preferences locally and turns them into the same validated TOML
// patch that the Network and Settings surfaces use; it never holds key
// material or bypasses plan/apply review.

export type SetupRoutingMode = "split" | "full";
export type SetupDnsMode = "disabled" | "local-split" | "remote";
export type SetupNetworkMode = "internet" | "lan" | "constrained";

export interface SetupDraft {
  step: number;
  displayName: string;
  stateDir: string;
  nodeKeyHandle: string;
  userKeyHandle: string;
  storageLocation: string;
  preset: string;
  natTraversal: boolean;
  peerDiscovery: boolean;
  vpnEnabled: boolean;
  routingMode: SetupRoutingMode;
  exitNode: string;
  dnsMode: SetupDnsMode;
  killSwitch: boolean;
  completed: boolean;
}

export interface SetupDefaults {
  displayName: string;
  stateDir: string;
  storageLocation: string;
  preset: string;
  vpnEnabled: boolean;
  routingMode: SetupRoutingMode;
  exitNode: string;
  dnsMode: SetupDnsMode;
  killSwitch: boolean;
  natTraversal?: boolean;
  peerDiscovery?: boolean;
}

export const SETUP_STORAGE_KEY = "quantlinks.ui.setup.wizard.v1";
export const SETUP_STEPS = 3;
export const DEFAULT_SMART_LINK_RATE_BPS = 10_000_000_000;

export function setupNetworkMode(draft: Pick<SetupDraft, "preset" | "natTraversal" | "peerDiscovery">): SetupNetworkMode {
  if (draft.preset === "field" || draft.preset === "deep-space") return "constrained";
  if (draft.preset === "lan-mesh" && !draft.natTraversal && !draft.peerDiscovery) return "lan";
  return "internet";
}

export function applySetupPreset(draft: SetupDraft, preset: string): void {
  draft.preset = preset;
  if (preset === "lan-mesh" || preset === "field" || preset === "deep-space") {
    draft.natTraversal = false;
    draft.peerDiscovery = false;
  } else {
    draft.natTraversal = true;
    draft.peerDiscovery = true;
  }
}

export function applySetupNetworkMode(draft: SetupDraft, mode: SetupNetworkMode): void {
  if (mode === "lan") {
    draft.preset = "lan-mesh";
    draft.natTraversal = false;
    draft.peerDiscovery = false;
    return;
  }
  if (mode === "constrained") {
    draft.preset = "field";
    draft.natTraversal = false;
    draft.peerDiscovery = false;
    return;
  }
  if (draft.preset === "field" || draft.preset === "deep-space" || draft.preset === "lan-mesh") {
    draft.preset = "fast-transfer";
  }
  draft.natTraversal = true;
  draft.peerDiscovery = true;
}

// Canonical keystore references created and unlocked by the daemon at startup
// (node-daemon identity custody key ids `node` and `user`). The wizard never
// generates key handles or touches key material in the renderer.
export const DEFAULT_NODE_KEY_HANDLE = "keystore:node";
export const DEFAULT_USER_KEY_HANDLE = "keystore:user";

function readStorage(key: string): string | null {
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
}

function writeStorage(key: string, value: string): void {
  try {
    window.localStorage.setItem(key, value);
  } catch {
    // Storage can be unavailable in hardened or private contexts.
  }
}

function cleanText(value: unknown, maxLength: number): string {
  if (typeof value !== "string") return "";
  let out = "";
  for (const ch of value) {
    const code = ch.codePointAt(0) ?? 0;
    if (code >= 0x20 && code !== 0x7f) out += ch;
    if (out.length >= maxLength) break;
  }
  return out.trim();
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

export function defaultSetupDraft(defaults: SetupDefaults): SetupDraft {
  return {
    step: 1,
    displayName: cleanText(defaults.displayName, 64),
    stateDir: cleanText(defaults.stateDir, 4096),
    nodeKeyHandle: DEFAULT_NODE_KEY_HANDLE,
    userKeyHandle: DEFAULT_USER_KEY_HANDLE,
    storageLocation: defaults.storageLocation,
    preset: defaults.preset || "fast-transfer",
    natTraversal: defaults.natTraversal ?? true,
    peerDiscovery: defaults.peerDiscovery ?? true,
    vpnEnabled: defaults.vpnEnabled,
    routingMode: defaults.routingMode,
    exitNode: defaults.exitNode,
    dnsMode: defaults.vpnEnabled && defaults.dnsMode === "disabled" ? "remote" : defaults.dnsMode,
    killSwitch: defaults.killSwitch,
    completed: false,
  };
}

export function hasSavedSetupDraft(): boolean {
  return readStorage(SETUP_STORAGE_KEY) !== null;
}

export function loadSetupDraft(fallback: SetupDefaults): SetupDraft {
  const base = defaultSetupDraft(fallback);
  const raw = readStorage(SETUP_STORAGE_KEY);
  if (!raw) return base;
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!isRecord(parsed)) return base;
    const preset = cleanText(parsed["preset"], 32) || base.preset;
    const routingMode = parsed["routingMode"] === "full" ? "full" : "split";
    const vpnEnabled = parsed["vpnEnabled"] === true;
    const parsedDnsMode =
      parsed["dnsMode"] === "remote"
        ? "remote"
        : parsed["dnsMode"] === "local-split"
          ? "local-split"
          : "disabled";
    const dnsMode = vpnEnabled && parsedDnsMode === "disabled" ? "remote" : parsedDnsMode;
    const stepValue = typeof parsed["step"] === "number" ? parsed["step"] : 1;
    const step = Math.min(SETUP_STEPS, Math.max(1, Math.trunc(stepValue)));
    return {
      step,
      displayName: cleanText(parsed["displayName"], 64),
      stateDir: cleanText(parsed["stateDir"], 4096),
      nodeKeyHandle: cleanText(parsed["nodeKeyHandle"], 128) || base.nodeKeyHandle,
      userKeyHandle: cleanText(parsed["userKeyHandle"], 128) || base.userKeyHandle,
      storageLocation: cleanText(parsed["storageLocation"], 4096) || base.storageLocation,
      preset,
      natTraversal: parsed["natTraversal"] !== false,
      peerDiscovery: parsed["peerDiscovery"] !== false,
      vpnEnabled,
      routingMode,
      exitNode: cleanText(parsed["exitNode"], 4096),
      dnsMode,
      killSwitch: parsed["killSwitch"] !== false,
      completed: parsed["completed"] === true,
    };
  } catch {
    return base;
  }
}

export function saveSetupDraft(draft: SetupDraft): void {
  writeStorage(SETUP_STORAGE_KEY, JSON.stringify(draft));
}

export function resetSetupDraft(defaults: SetupDefaults): SetupDraft {
  const next = defaultSetupDraft(defaults);
  saveSetupDraft(next);
  return next;
}

function tomlString(value: string): string {
  let escaped = "";
  for (const ch of value) {
    const code = ch.codePointAt(0) ?? 0;
    if (ch === "\\") escaped += "\\\\";
    else if (ch === '"') escaped += '\\"';
    else if (ch === "\n") escaped += "\\n";
    else if (ch === "\r") escaped += "\\r";
    else if (ch === "\t") escaped += "\\t";
    else if (code >= 0x20 && code !== 0x7f) escaped += ch;
  }
  return `"${escaped}"`;
}

export function validateSetupDraft(draft: SetupDraft): string | null {
  if (draft.displayName.length < 1 || draft.displayName.length > 64) {
    return "setup-validation-name";
  }
  if (!/^keystore:[A-Za-z0-9._-]{1,119}$/.test(draft.nodeKeyHandle)) {
    return "setup-validation-node-key";
  }
  if (!/^keystore:[A-Za-z0-9._-]{1,119}$/.test(draft.userKeyHandle)) {
    return "setup-validation-user-key";
  }
  if (draft.storageLocation.length < 1 || draft.storageLocation.length > 4096) {
    return "setup-validation-storage";
  }
  for (const ch of draft.storageLocation) {
    const code = ch.codePointAt(0) ?? 0;
    if (code < 0x20 || code === 0x7f) return "setup-validation-storage";
  }
  return null;
}

export interface RoutingCapabilities {
  allowedProfiles: string[];
  defaultProfile: string;
  allowRelay: boolean;
  allowGarlic: boolean;
}

export function routingCapabilitiesForPreset(
  preset: string,
  allowRelayRequested: boolean,
): RoutingCapabilities {
  if (preset === "field" || preset === "deep-space") {
    return {
      allowedProfiles: ["constrained-parcel"],
      defaultProfile: "constrained-parcel",
      allowRelay: false,
      allowGarlic: false,
    };
  }
  const allowRelay = allowRelayRequested || preset === "anonymous";
  const allowedProfiles = ["direct-multipath", "compact-spanning-mesh"];
  if (allowRelay) allowedProfiles.push("garlic-mixnet");
  const requestedDefault =
    preset === "lan-mesh"
      ? "compact-spanning-mesh"
      : preset === "anonymous"
        ? "garlic-mixnet"
        : "direct-multipath";
  const defaultProfile = allowedProfiles.includes(requestedDefault)
    ? requestedDefault
    : "direct-multipath";
  return {
    allowedProfiles,
    defaultProfile,
    allowRelay,
    allowGarlic: allowRelay && allowedProfiles.includes("garlic-mixnet"),
  };
}

export function presetCapabilityToml(preset: string): string {
  const allowRelayRequested =
    preset !== "field" && preset !== "deep-space" && preset !== "lan-mesh";
  const routing = routingCapabilitiesForPreset(preset, allowRelayRequested);
  return [
    "[node]",
    `preset = ${tomlString(preset)}`,
    "",
    "[network]",
    `allowed_routing_profiles = [${routing.allowedProfiles.map(tomlString).join(", ")}]`,
    "",
    "[routing]",
    `default_profile = ${tomlString(routing.defaultProfile)}`,
    `allow_relay = ${routing.allowRelay}`,
    `allow_garlic = ${routing.allowGarlic}`,
    "",
  ].join("\n");
}

export function buildSetupToml(draft: SetupDraft): string {
  const routing = routingCapabilitiesForPreset(draft.preset, draft.natTraversal);
  const lines: string[] = [
    "[node]",
    `display_name = ${tomlString(draft.displayName)}`,
    `preset = ${tomlString(draft.preset)}`,
  ];
  if (
    draft.preset === "fast-transfer" ||
    draft.preset === "private-browse" ||
    draft.preset === "lan-mesh"
  ) {
    lines.push(`link_rate_bps = ${DEFAULT_SMART_LINK_RATE_BPS}`);
  }
  lines.push(
    "",
    "[network]",
    `enable_dht = ${draft.peerDiscovery ? "true" : "false"}`,
    "max_peers = 64",
    `allowed_routing_profiles = [${routing.allowedProfiles.map(tomlString).join(", ")}]`,
  );
  lines.push(
    "",
    "[routing]",
    `default_profile = ${tomlString(routing.defaultProfile)}`,
    `allow_relay = ${routing.allowRelay}`,
    `allow_garlic = ${routing.allowGarlic}`,
    "",
    "[vpn]",
    `enabled = ${draft.vpnEnabled ? "true" : "false"}`,
    `split_tunnel = ${draft.routingMode === "split" ? "true" : "false"}`,
    `dns_mode = ${tomlString(draft.dnsMode)}`,
    `kill_switch = ${draft.killSwitch ? "true" : "false"}`,
  );
  if (draft.vpnEnabled && draft.exitNode.length > 0 && /^[0-9a-f]{32}$/.test(draft.exitNode)) {
    lines.push(`exit_node = ${tomlString(draft.exitNode)}`);
  }
  lines.push(
    "",
    "[secrets]",
    `node_key_handle = ${tomlString(draft.nodeKeyHandle)}`,
    `user_identity_handle = ${tomlString(draft.userKeyHandle)}`,
    "",
    "[store_forward]",
    `location = ${tomlString(draft.storageLocation)}`,
  );
  return `${lines.join("\n")}\n`;
}

export function profileTomlFromSetup(draft: SetupDraft): string {
  // Saved profiles intentionally omit [secrets]; applying them later still
  // goes through the normal plan/apply review flow.
  const toml = buildSetupToml(draft);
  return toml.replace(/\n\[secrets\][\s\S]*?(?=\n\[|$)/, "").trim();
}
