// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { randomBytes } from "node:crypto";
import { createServer } from "node:http";
import { existsSync, readFileSync, statSync } from "node:fs";
import { extname, join, normalize, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const E2E_TOKEN = process.env.E2E_TOKEN ?? "e2e-launch-token-7f3a9c2e5b1d";
const PORT = Number(process.env.PORT ?? 4173);
const HOST = "127.0.0.1";
const DIST = resolve(fileURLToPath(new URL("../dist", import.meta.url)));
const CSP =
  "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'";

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".woff2": "font/woff2",
  ".txt": "text/plain; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".png": "image/png",
};

const statusTemplate = {
  role: "headless-relay",
  envelope: "E2",
  preset: "fast-transfer",
  generation: 7,
  active_peers: 3,
  queue_depth: 2,
  airtime_utilization_permille: 184,
  duty_cycle_compliant: true,
  suite_id: 1,
  suite_state: "active",
  contact_window_active: true,
  local_endpoint_hex: "2e7c9a1b4d5e6f708192a3b4c5d6e7f8",
  event_epoch: 1,
  policy_provenance: [
    {
      key: "policy.bundle",
      value: "org.quantlinks.baseline@2026-12",
      layers: ["compiled defaults", "signed policy bundle", "user profile"],
    },
    {
      key: "policy.suite_floor",
      value: "ML-DSA-87 + ML-KEM-1024",
      layers: ["signed policy bundle"],
    },
  ],
};

const explain = {
  entries: [
    {
      key: "vpn.kill_switch",
      value: "true",
      layers: ["compiled defaults", "signed policy bundle", "user profile"],
    },
    {
      key: "vpn.enabled",
      value: "false",
      layers: ["compiled defaults", "user profile"],
    },
    {
      key: "vpn.split_tunnel",
      value: "false",
      layers: ["compiled defaults", "user profile"],
    },
    {
      key: "vpn.dns_mode",
      value: "disabled",
      layers: ["compiled defaults", "user profile"],
    },
    {
      key: "vpn.exit_node",
      value: "",
      layers: ["compiled defaults", "user profile"],
    },
    {
      key: "vpn.routes",
      value: "[]",
      layers: ["compiled defaults", "user profile"],
    },
    {
      key: "node.preset",
      value: "fast-transfer",
      layers: ["compiled defaults", "user profile"],
    },
    {
      key: "node.display_name",
      value: "lunar-ops",
      layers: ["compiled defaults", "user profile"],
    },
    {
      key: "network.default_profile",
      value: "fast-transfer",
      layers: ["compiled defaults", "user profile"],
    },
    {
      key: "routing.default_profile",
      value: "direct-multipath",
      layers: ["compiled defaults", "user profile"],
    },
    {
      key: "routing.allow_direct",
      value: "true",
      layers: ["compiled defaults"],
    },
    {
      key: "routing.allow_relay",
      value: "false",
      layers: ["compiled defaults", "user profile"],
    },
    {
      key: "routing.allow_garlic",
      value: "false",
      layers: ["compiled defaults", "user profile"],
    },
    {
      key: "resolver.upstream",
      value: "DoQ relay",
      layers: ["compiled defaults", "signed policy bundle"],
    },
    {
      key: "vpn.tunnel_mtu",
      value: "1400",
      layers: ["compiled defaults", "signed policy bundle"],
    },
    {
      key: "resilience.mode",
      value: "contact-window",
      layers: ["compiled defaults", "user profile"],
    },
    {
      key: "resilience.contact_plan",
      value: "lunar-ops",
      layers: ["compiled defaults", "signed policy bundle", "user profile"],
    },
    {
      key: "contact.window_utc",
      value: "02:00-04:00",
      layers: ["signed policy bundle"],
    },
    {
      key: "sites.aliases",
      value: "notes -> p2p://notes.local",
      layers: ["user profile"],
    },
    {
      key: "policy.bundle",
      value: "org.quantlinks.baseline@2026-12",
      layers: ["compiled defaults", "signed policy bundle"],
    },
    {
      key: "policy.suite_floor",
      value: "ML-DSA-87 + ML-KEM-1024",
      layers: ["signed policy bundle"],
    },
    {
      key: "crypto.suite",
      value: "ML-DSA-87 + ML-KEM-1024",
      layers: ["compiled defaults", "signed policy bundle"],
    },
    {
      key: "plugins.notes.scope",
      value: "blob/read",
      layers: ["user profile"],
    },
    {
      key: "radio.enabled",
      value: "true",
      layers: ["compiled defaults", "user profile"],
    },
    {
      key: "radio.kind",
      value: "rnode",
      layers: ["compiled defaults", "user profile"],
    },
    {
      key: "radio.device",
      value: "/dev/ttyACM0",
      layers: ["compiled defaults", "user profile"],
    },
    {
      key: "radio.region_preset",
      value: "us915",
      layers: ["compiled defaults", "user profile"],
    },
    {
      key: "plugins.enabled",
      value: "false",
      layers: ["compiled defaults", "user profile"],
    },
    {
      key: "plugins.max_memory_bytes",
      value: "16777216",
      layers: ["compiled defaults"],
    },
    {
      key: "plugins.max_fuel",
      value: "10000000",
      layers: ["compiled defaults"],
    },
    {
      key: "plugins.max_disk_bytes",
      value: "67108864",
      layers: ["compiled defaults"],
    },
    {
      key: "contribution.upload_limit_kbps",
      value: "0",
      layers: ["compiled defaults"],
    },
    {
      key: "contribution.download_limit_kbps",
      value: "0",
      layers: ["compiled defaults"],
    },
    {
      key: "contribution.storage_limit_mib",
      value: "0",
      layers: ["compiled defaults"],
    },
  ],
};

const workloads = {
  workloads: [
    { id: "transfer-001", kind: "transfer", state: "running", cause: "", restart_count: 0 },
    { id: "site-001", kind: "site", state: "running", cause: "", restart_count: 0 },
    { id: "media-001", kind: "media", state: "running", cause: "", restart_count: 1 },
    { id: "plugin-notes", kind: "plugin", state: "running", cause: "", restart_count: 0 },
    { id: "request-001", kind: "request", state: "pending", cause: "", restart_count: 0 },
  ],
};

const events = [
  {
    sequence: 1,
    timestamp_ms: 1790000000000,
    class: 1,
    peer_path: { peer_id: "peer-north", path_id: "path-direct", kind: "added", rtt_ms: 42 },
  },
  {
    sequence: 2,
    timestamp_ms: 1790000001000,
    class: 1,
    peer_path: { peer_id: "peer-south", path_id: "path-relay", kind: "migrated", rtt_ms: 180 },
  },
  {
    sequence: 3,
    timestamp_ms: 1790000002000,
    class: 3,
    transfer: {
      transfer_id: "transfer-001",
      bytes_done: 4194304,
      total_bytes: 16777216,
      state: "active",
      time_to_complete_ms: 45000,
    },
  },
  {
    sequence: 4,
    timestamp_ms: 1790000003000,
    class: 4,
    media: { session_id: "media-001", kind: "async-voice", state: "active", bitrate_bps: 16000, fps: 0 },
  },
  {
    sequence: 5,
    timestamp_ms: 1790000004000,
    class: 5,
    plugin: {
      plugin_id: "plugin-notes",
      status: "running",
      fuel_used: 1200,
      memory_bytes: 8388608,
      disk_bytes: 1048576,
      cause: "",
    },
  },
  {
    sequence: 6,
    timestamp_ms: 1790000005000,
    class: 8,
    duty_cycle: { interface: "lorawan", used_permille: 120, limit_permille: 1000, compliant: true },
  },
];

const delegationFixtures = [

    {
      id: "delegation-001",
      requester: "Mira Chen",
      gender: "feminine",
      effect: {
        action: "read-files",
        resource: "files under sha384:4c7a…e91d",
        expires_at_ms: 1790086400000,
      },
      provenance: [
        { role: "root", signer: "root session" },
        { role: "device", signer: "workstation-7" },
        { role: "plugin", signer: "org.quantlinks.notes" },
      ],
      scopes: ["blob/read", "blob/list"],
      disclosure: {
        encoding: "base64url (ucan/1.0.0)",
        cid: "bafyreiq4c7ae91d7f2b4c8f0a1",
        byte_range: "0-65535 (16 KiB chunks)",
      },
    },
    {
      id: "delegation-002",
      requester: "Tomas Rivera",
      gender: "masculine",
      effect: {
        action: "send-media",
        resource: "async voice notes for room:field-team",
        expires_at_ms: 1790021600000,
      },
      provenance: [
        { role: "root", signer: "root session" },
        { role: "device", signer: "field-handset" },
      ],
      scopes: ["media/send", "media/receive"],
      disclosure: {
        encoding: "base64url (ucan/1.0.0)",
        cid: "bafkreib3f8a9d0d1e2f3a4b5c6d7",
        byte_range: "0-262143 (media burst)",
      },
    },
];

const logs = {
  lines: [
    { sequence: 101, timestamp_ms: 1790000000000, level: "info", message: "daemon started" },
    { sequence: 102, timestamp_ms: 1790000001000, level: "info", message: "peer path established: added" },
    { sequence: 103, timestamp_ms: 1790000002000, level: "warning", message: "queue depth reached 2" },
  ],
  dropped_lines: 0,
};

function defaultVpnRoute(toml) {
  let section = "";
  for (const raw of String(toml ?? "").split(/\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const header = /^\[([^\]]+)\]$/.exec(line);
    if (header) {
      section = header[1] ?? "";
      continue;
    }
    if (section !== "vpn") continue;
    const routes = /^routes\s*=\s*\[(.*)\]\s*$/.exec(line);
    if (!routes) continue;
    for (const match of (routes[1] ?? "").matchAll(/"([^"]*)"|'([^']*)'/g)) {
      const route = match[1] ?? match[2] ?? "";
      const slash = route.lastIndexOf("/");
      if (slash < 0) continue;
      const suffix = route.slice(slash + 1).trim();
      if (/^\d+$/.test(suffix) && Number(suffix) === 0) return route;
    }
  }
  return null;
}

function parseTomlPatch(toml) {
  const changes = [];
  let section = "";
  for (const raw of String(toml ?? "").split(/\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const header = /^\[([^\]]+)\]$/.exec(line);
    if (header) {
      section = header[1] ?? "";
      continue;
    }
    const kv = /^([A-Za-z0-9_.-]+)\s*=\s*(.+)$/.exec(line);
    if (!kv) continue;
    const name = kv[1] ?? "";
    const key = section ? `${section}.${name}` : name;
    let newValue = (kv[2] ?? "").trim();
    if (
      (newValue.startsWith('"') && newValue.endsWith('"')) ||
      (newValue.startsWith("'") && newValue.endsWith("'"))
    ) {
      newValue = newValue.slice(1, -1);
    }
    const previous = explain.entries.find((entry) => entry.key === key);
    changes.push({
      key,
      class: key.split(".")[0] ?? "config",
      kind: "replace",
      old_value: previous?.value ?? "",
      new_value: newValue,
    });
  }
  return changes;
}

function hostAllowed(req) {
  return (req.headers.host ?? "") === `${HOST}:${PORT}`;
}

function jsonBody(response, statusCode, payload) {
  const body = JSON.stringify(payload);
  response.writeHead(statusCode, {
    "Content-Type": "application/json; charset=utf-8",
    "Content-Length": Buffer.byteLength(body),
    "Cache-Control": "no-store",
    "X-Content-Type-Options": "nosniff",
  });
  response.end(body);
}

const workspaces = new Map();

function workspaceFor(req) {
  const key = String(req.headers["x-quantlinks-test-session"] ?? "default");
  let workspace = workspaces.get(key);
  if (!workspace) {
    workspace = {
      next_id: 0,
      next_resource: 1,
      workloads: structuredClone(workloads.workloads),
      contacts: [],
      messages: [
        {
          id: "msg-001",
          direction: "inbound",
          source: "moon",
          destination: "lunar-ops",
          body: "hello from the moon",
          envelope: "e0",
          status: "received",
          fragments: 2,
          created_ms: 1790000000000,
          expires_ms: 1790025920000,
        },
      ],
      next_message: 2,
      profiles: [],
      connectivity: { paused: false, since_ms: 0, reason: "" },
      share_links: [],
      sync_folders: [],
      sync_conflicts: [],
      installed_plugins: [],
      attachments: [],
      attachment_blobs: new Map(),
      workflows_json: "",
      dns_blocklist_text: "",
      dns_allowlist_text: "",
      diagnostics_calls: 0,
      generation: statusTemplate.generation,
      displayName: "lunar-ops",
      explainOverrides: {},
      telemetryConsent: {
        active: false,
        private_export: false,
        public_publish: false,
        public_fields: [],
        expires_at_ms: 0,
        digest_hex: "",
      },
      telemetryPassphrase: "",
      shutdown: false,
      delegations: structuredClone(delegationFixtures),
      resources: new Map(),
      dns_status: {
        stub_enabled: true,
        listen: "127.0.0.1:5353",
        upstream: "9.9.9.9:53",
        queries: 12,
        blocked: 3,
        forwarded: 9,
        errors: 0,
        blocked_entries: 0,
        allowed_entries: 0,
      },
    };
    workspaces.set(key, workspace);
  }
  return workspace;
}

function explainFor(req) {
  const workspace = workspaceFor(req);
  const cloned = structuredClone(explain);
  for (const entry of cloned.entries) {
    if (entry.key === "node.display_name") {
      entry.value = workspace.displayName;
    } else if (Object.hasOwn(workspace.explainOverrides, entry.key)) {
      entry.value = workspace.explainOverrides[entry.key];
    }
  }
  return cloned;
}

function cloneWorkspace(workspace) {
  return {
    contacts: structuredClone(workspace.contacts),
    profiles: structuredClone(workspace.profiles),
    connectivity: structuredClone(workspace.connectivity),
    share_links: structuredClone(workspace.share_links),
    sync_folders: structuredClone(workspace.sync_folders),
    sync_conflicts: structuredClone(workspace.sync_conflicts),
    installed_plugins: structuredClone(workspace.installed_plugins),
    attachments: structuredClone(workspace.attachments),
    workflows_json: workspace.workflows_json ?? "",
  };
}

function authorized(req) {
  const host = req.headers.host ?? "";
  const origin = req.headers.origin;
  if (host !== `${HOST}:${PORT}`) return "Host header must match the loopback authority";
  if (req.headers.cookie) return "cookie-based sessions are not accepted";
  if (origin !== `http://${HOST}:${PORT}`) return "Origin header does not match the loopback origin";
  const auth = req.headers.authorization ?? "";
  if (auth !== `Bearer ${E2E_TOKEN}`) return "invalid launch bearer token";
  return null;
}

function defaultWorkflowState() {
  return {
    me: "self",
    requests: [],
    vpn: {
      networks: [
        {
          id: "vpn-owned",
          network: "vpn-owned",
          name: "Owned network",
          owner: "self",
          members: [
            { peer: "self", role: "owner", granted: false, state: "active" },
            { peer: "peer-admin", role: "admin", granted: false, state: "active" },
            { peer: "peer-member", role: "member", granted: true, state: "active" },
          ],
          routes: [],
          gateways: [],
          exit_node: "",
          epoch: 1,
          service_running: false,
          connected: false,
          transfer: null,
          created_ms: 1,
          accepted_policy: true,
          may_connect: false,
          invites: [],
        },
        {
          id: "vpn-administered",
          network: "vpn-administered",
          name: "Administered network",
          owner: "peer-owner",
          members: [
            { peer: "peer-owner", role: "owner", granted: true, state: "active" },
            { peer: "self", role: "admin", granted: false, state: "active" },
            { peer: "peer-member", role: "member", granted: false, state: "active" },
          ],
          routes: [],
          gateways: [],
          exit_node: "",
          epoch: 1,
          service_running: false,
          connected: false,
          transfer: null,
          created_ms: 2,
          accepted_policy: true,
          may_connect: false,
          invites: [],
        },
      ],
    },
    media: {
      sessions: [
        {
          id: "media-incoming",
          peer: "peer-member",
          from: "peer-member",
          to: "self",
          media_direction: "incoming",
          modes: ["ptt", "live-video"],
          mode: "ptt",
          state: "pending",
          created_ms: 1,
          started_ms: 0,
          ended_ms: 0,
          reason: "",
          preview: null,
          ptt_state: "idle",
        },
      ],
    },
    sites: [],
    transfers: [
      {
        id: "res-001",
        resource_id: "res-001",
        direction: "incoming",
        peer: "peer-member",
        state: "pending",
        name: "photo.jpg",
        mime: "image/jpeg",
        purpose: "file",
        size: 262144,
        bytes_transferred: 0,
        attachment_id: null,
        request_id: null,
        can_accept: true,
        can_cancel: false,
        reason: null,
      },
    ],
    policy: { blocked: [], auto_accept: [] },
    gates: {
      vpn: { open: true, platform: "test", reason: "", development: true },
      media: { open: true, platform: "test", reason: "", development: true },
    },
    next_vpn: 1,
    next_request: 1,
    next_media: 1,
  };
}

function workflowStateFor(workspace) {
  if (!workspace.workflow) workspace.workflow = defaultWorkflowState();
  return workspace.workflow;
}

function mockSafetyNumber(peer) {
  const digits = Array.from({ length: 60 }, (_, index) => String((peer.charCodeAt(index % Math.max(peer.length, 1)) + index) % 10)).join("");
  return digits.replace(/(\d{5})(?=\d)/g, "$1 ");
}

function mockContactView(contact) {
  const endpoint = String(contact.endpoint || "");
  const id = endpoint || String(contact.peer || "");
  const blocked = Boolean(contact.blocked);
  return {
    id,
    endpoint,
    peer: String(contact.peer || id),
    label: String(contact.petname || contact.claimed_name || contact.peer || id),
    petname: String(contact.petname || ""),
    claimed_name: String(contact.claimed_name || ""),
    note: String(contact.note || ""),
    authenticated: endpoint.length > 0,
    verified: Boolean(contact.verified) && !blocked,
    blocked,
    auto_accept: false,
    created_at_ms: Number(contact.created_at_ms || 0),
    presence: blocked ? "offline" : "online",
    online: !blocked,
    rtt_ms: blocked ? null : 12,
    conversation_id: id,
    safety_number: mockSafetyNumber(id),
    link: endpoint ? `p2p://contact?peer=${endpoint}` : null,
    services: blocked ? [] : structuredClone(contact.services ?? []),
  };
}

function mockDirectory(workspace) {
  const wf = workflowStateFor(workspace);
  const rows = new Map();
  const add = (raw, extra = {}) => {
    const id = String(raw || "").trim();
    if (!id || id === "lunar-ops" || id === wf.me) return;
    const existing = rows.get(id) ?? {
      id,
      endpoint: /^[0-9a-f]{32}$/i.test(id) ? id.toLowerCase() : "",
      peer: id,
      label: id.length > 16 ? id.slice(0, 12) : id,
      claimed_name: "",
      contact: false,
      discovered: true,
      blocked: false,
      verified: false,
      presence: "online",
      online: true,
      rtt_ms: 12,
      unread: 0,
      last_activity_ms: 0,
      last_message: "",
      service_kinds: [],
      conversation_id: id,
    };
    rows.set(id, { ...existing, ...extra, id });
  };
  for (const contact of workspace.contacts) {
    const view = mockContactView(contact);
    add(view.id, {
      ...view,
      contact: true,
      discovered: false,
      service_kinds: [...new Set((contact.services ?? []).map((service) => service.kind).filter(Boolean))],
    });
  }
  for (const message of workspace.messages) {
    const peer = message.direction === "outbound" ? message.destination : message.source;
    add(peer, {
      last_message: String(message.body || ""),
      last_activity_ms: Number(message.created_ms || 0),
      unread: message.direction === "inbound" ? 1 : 0,
    });
  }
  add("2e7c9a1b4d5e6f708192a3b4c5d6e7f8");
  add("9a1b2c3d4e5f60718293a4b5c6d7e8f9");
  for (const entry of wf.policy.blocked ?? []) add(entry.peer, { blocked: true, online: false, presence: "offline" });
  return [...rows.values()].sort((left, right) => {
    if (left.unread !== right.unread) return right.unread - left.unread;
    if (left.last_activity_ms !== right.last_activity_ms) return right.last_activity_ms - left.last_activity_ms;
    if (left.contact !== right.contact) return left.contact ? -1 : 1;
    return String(left.label).localeCompare(String(right.label));
  });
}

function findMockContact(workspace, id) {
  const needle = String(id || "").trim();
  return workspace.contacts.find(
    (contact) => contact.peer === needle || contact.endpoint === needle || contact.id === needle,
  );
}

function previewMockLink(link) {
  const text = String(link || "").trim();
  if (!text) throw new Error("a contact link or endpoint is required");
  let endpoint = text;
  let claimed = "";
  if (text.startsWith("p2p://")) {
    const url = new URL(text);
    endpoint = url.searchParams.get("endpoint") || url.searchParams.get("peer") || "";
    claimed = url.searchParams.get("name") || "";
  }
  if (!endpoint) throw new Error("not a p2p contact link");
  return { endpoint, claimed_name: claimed, link: text, safety_number: mockSafetyNumber(endpoint) };
}

function handleWorkflowCall(workspace, operation, args, payloadHex) {
  const wf = workflowStateFor(workspace);
  const me = wf.me;
  const findNetwork = (id) => wf.vpn.networks.find((n) => n.id === id || n.network === id);
  const findTransfer = (id) => wf.transfers.find((t) => t.id === id || t.resource_id === id);
  switch (operation) {
    case "system.snapshot":
      return {
        endpoint: me,
        vpn: { me },
        media: {},
        sites: {},
        shares: {},
        contacts: {
          self_link:
            "p2p://contact?peer=lunar-ops&name=Local%20operator&endpoint=2e7c9a1b4d5e6f708192a3b4c5d6e7f8",
          self_endpoint: "2e7c9a1b4d5e6f708192a3b4c5d6e7f8",
        },
        gates: structuredClone(wf.gates ?? {}),
      };
    case "requests.list":
      return {
        requests: structuredClone(wf.requests.filter((r) => !r.dismissed)),
        unread: wf.requests.filter((r) => !r.read && !r.dismissed).length,
      };
    case "requests.accept":
    case "requests.decline": {
      const request = wf.requests.find((r) => r.id === String(args.id ?? ""));
      if (!request) throw new Error("request not found");
      const accept = operation === "requests.accept";
      request.state = accept ? "accepted" : "declined";
      request.read = true;
      if (request.feature === "vpn" && request.kind === "vpn_invite" && accept) {
        const network = findNetwork(String(request.detail.network ?? request.target));
        if (network && !network.members.some((m) => m.peer === me)) {
          network.members.push({ peer: me, role: "member", granted: request.detail.grant === true, state: "active" });
        }
      }
      if (request.feature === "transfers") {
        const transfer = findTransfer(request.target);
        if (transfer) transfer.state = accept ? "accepted" : "declined";
      }
      return structuredClone(request);
    }
    case "requests.mark_read": {
      const id = String(args.id ?? "");
      for (const request of wf.requests) {
        if (!id || request.id === id) request.read = true;
      }
      return { requests: structuredClone(wf.requests), unread: 0 };
    }
    case "requests.dismiss": {
      const request = wf.requests.find((r) => r.id === String(args.id ?? ""));
      if (request) request.dismissed = true;
      return { requests: structuredClone(wf.requests), unread: 0 };
    }
    case "requests.clear": {
      for (const request of wf.requests) {
        if (request.state !== "pending") request.dismissed = true;
      }
      return { requests: structuredClone(wf.requests), unread: 0 };
    }
    case "policy.list":
      return { blocked: structuredClone(wf.policy.blocked), auto_accept: structuredClone(wf.policy.auto_accept) };
    case "policy.block": {
      const peer = String(args.peer ?? "");
      if (!wf.policy.blocked.some((entry) => entry.peer === peer)) {
        wf.policy.blocked.push({ peer, authenticated: true, since_ms: Date.now(), name: null });
      }
      return { blocked: structuredClone(wf.policy.blocked), auto_accept: structuredClone(wf.policy.auto_accept) };
    }
    case "policy.unblock": {
      const peer = String(args.peer ?? "");
      wf.policy.blocked = wf.policy.blocked.filter((entry) => entry.peer !== peer);
      return { blocked: structuredClone(wf.policy.blocked), auto_accept: structuredClone(wf.policy.auto_accept) };
    }
    case "policy.auto_accept": {
      const peer = String(args.peer ?? "");
      const enabled = args.enabled === true;
      wf.policy.auto_accept = (Array.isArray(wf.policy.auto_accept) ? wf.policy.auto_accept : []).filter((p) => p !== peer);
      if (enabled) wf.policy.auto_accept.push(peer);
      return { blocked: structuredClone(wf.policy.blocked), auto_accept: structuredClone(wf.policy.auto_accept) };
    }
    case "vpn.list":
      return { networks: structuredClone(wf.vpn.networks) };
    case "vpn.status":
      return {
        state: "unavailable",
        reason: "VPN tunnels have not been verified on packaged builds yet.",
        capabilities: { groups: false, split_tunnel: false, full_tunnel: false, kill_switch: false, exit_node: false },
      };
    case "vpn.create": {
      const name = String(args.name ?? "").trim();
      if (!name) throw new Error("vpn name is required");
      const id = `vpn-${wf.next_vpn++}`;
      const network = {
        id,
        network: id,
        name,
        owner: me,
        members: [{ peer: me, role: "owner", granted: false, state: "active" }],
        routes: [],
        gateways: [],
        exit_node: "",
        epoch: 1,
        service_running: args.service_running === true,
        auto_connect: args.auto_connect !== false,
        connected: false,
        transfer: null,
        created_ms: Date.now(),
        accepted_policy: true,
        may_connect: false,
        invites: [],
      };
      wf.vpn.networks.unshift(network);
      if (typeof args.peer === "string" && args.peer.length > 0) {
        network.invites.push({
          id: `invite-${wf.next_vpn++}`,
          peer: args.peer,
          grant: args.grant === true,
          expires_ms: Date.now() + 86400000,
          state: "pending",
        });
      }
      return structuredClone(network);
    }
    case "vpn.invite": {
      const network = findNetwork(String(args.network ?? ""));
      if (!network) throw new Error("VPN network not found");
      const invite = {
        id: `invite-${wf.next_vpn++}`,
        peer: String(args.peer ?? ""),
        grant: args.grant === true,
        expires_ms: Date.now() + 86400000,
        state: "pending",
      };
      network.invites.push(invite);
      return structuredClone(invite);
    }
    case "vpn.cancel_invite": {
      const network = findNetwork(String(args.network ?? ""));
      if (network) network.invites = network.invites.filter((i) => i.id !== String(args.invite ?? ""));
      return { cancelled: true };
    }
    case "vpn.set_auto_connect": {
      const network = findNetwork(String(args.network ?? ""));
      if (!network) throw new Error("VPN network not found");
      network.auto_connect = args.enabled === true;
      return structuredClone(network);
    }
    case "vpn.set_service": {
      const network = findNetwork(String(args.network ?? ""));
      if (!network) throw new Error("VPN network not found");
      network.service_running = args.running === true;
      if (!network.service_running) network.connected = false;
      return structuredClone(network);
    }
    case "vpn.set_grant": {
      const network = findNetwork(String(args.network ?? ""));
      if (!network) throw new Error("VPN network not found");
      const member = network.members.find((m) => m.peer === String(args.peer ?? ""));
      if (!member) throw new Error("member not found");
      member.granted = args.granted === true;
      if (!member.granted) {
        network.epoch += 1;
        if (member.peer === me) network.connected = false;
      }
      return structuredClone(network);
    }
    case "vpn.set_admin": {
      const network = findNetwork(String(args.network ?? ""));
      if (!network) throw new Error("VPN network not found");
      const member = network.members.find((m) => m.peer === String(args.peer ?? ""));
      if (!member) throw new Error("member not found");
      member.role = args.admin === true ? "admin" : "member";
      return structuredClone(network);
    }
    case "vpn.remove_member": {
      const network = findNetwork(String(args.network ?? ""));
      if (!network) throw new Error("VPN network not found");
      network.members = network.members.filter((m) => m.peer !== String(args.peer ?? ""));
      network.epoch += 1;
      return structuredClone(network);
    }
    case "vpn.connect": {
      const network = findNetwork(String(args.network ?? ""));
      if (!network) throw new Error("VPN network not found");
      const member = network.members.find((m) => m.peer === me);
      if (!member || !member.granted || !network.service_running) throw new Error("vpn-connect-not-granted");
      network.connected = true;
      return structuredClone(network);
    }
    case "vpn.disconnect": {
      const network = findNetwork(String(args.network ?? ""));
      if (network) network.connected = false;
      return structuredClone(network ?? {});
    }
    case "vpn.propose_transfer": {
      const network = findNetwork(String(args.network ?? ""));
      if (!network) throw new Error("VPN network not found");
      network.transfer = { successor: String(args.successor ?? ""), proposal: `proposal-${Date.now()}` };
      return structuredClone(network);
    }
    case "vpn.accept_transfer": {
      const network = findNetwork(String(args.network ?? ""));
      if (!network) throw new Error("VPN network not found");
      const successor = network.transfer?.successor;
      if (successor) {
        const previous = network.members.find((m) => m.peer === network.owner);
        if (previous) previous.role = "member";
        const next = network.members.find((m) => m.peer === successor);
        if (next) next.role = "owner";
        network.owner = successor;
      }
      network.transfer = null;
      return structuredClone(network);
    }
    case "vpn.close_transfer": {
      const network = findNetwork(String(args.network ?? ""));
      if (network) network.transfer = null;
      return structuredClone(network ?? {});
    }
    case "vpn.accept_policy": {
      const network = findNetwork(String(args.network ?? ""));
      if (network) network.accepted_policy = true;
      return structuredClone(network ?? {});
    }
    case "vpn.delete": {
      const id = String(args.network ?? "");
      wf.vpn.networks = wf.vpn.networks.filter((n) => n.id !== id);
      return { deleted: true, network: id };
    }
    case "vpn.leave": {
      const id = String(args.network ?? "");
      wf.vpn.networks = wf.vpn.networks.filter((n) => n.id !== id);
      return { left: true, network: id };
    }
    case "media.list":
      return { sessions: structuredClone(wf.media.sessions), active: false };
    case "media.get": {
      const session = wf.media.sessions.find((s) => s.id === String(args.session ?? ""));
      if (!session) throw new Error("media session not found");
      return structuredClone(session);
    }
    case "media.request": {
      const id = `media-${wf.next_media++}`;
      const session = {
        id,
        peer: String(args.peer ?? ""),
        from: me,
        to: String(args.peer ?? ""),
        media_direction: "outgoing",
        modes: Array.isArray(args.modes) ? args.modes.map(String) : [String(args.mode ?? "voice-note")],
        mode: Array.isArray(args.modes) ? String(args.modes[0] ?? "voice-note") : String(args.mode ?? "voice-note"),
        state: "pending",
        created_ms: Date.now(),
        started_ms: 0,
        ended_ms: 0,
        reason: "",
        preview: null,
        ptt_state: "idle",
      };
      wf.media.sessions.unshift(session);
      return structuredClone(session);
    }
    case "media.accept": {
      const session = wf.media.sessions.find((s) => s.id === String(args.session ?? ""));
      if (!session) throw new Error("media session not found");
      session.state = "active";
      session.started_ms = Date.now();
      return structuredClone(session);
    }
    case "media.decline": {
      const session = wf.media.sessions.find((s) => s.id === String(args.session ?? ""));
      if (!session) throw new Error("media session not found");
      session.state = "declined";
      return structuredClone(session);
    }
    case "media.stop":
    case "media.end": {
      const session = wf.media.sessions.find((s) => s.id === String(args.session ?? ""));
      if (!session) throw new Error("media session not found");
      session.state = "ended";
      session.ended_ms = Date.now();
      return structuredClone(session);
    }
    case "media.start": {
      const session = wf.media.sessions.find((s) => s.id === String(args.session ?? ""));
      return { started: true, alive: Boolean(session), error: "" };
    }
    case "media.ptt_press":
      return { ptt_state: "press" };
    case "media.ptt_release":
      return { ptt_state: "idle" };
    case "media.note.record.start": {
      const id = `note-${wf.next_media++}`;
      wf.media.sessions.unshift({
        id,
        peer: String(args.peer ?? ""),
        from: me,
        to: String(args.peer ?? ""),
        mode: String(args.mode ?? "voice-note"),
        modes: [String(args.mode ?? "voice-note")],
        media_direction: "outgoing",
        state: "active",
        process_state: "recording",
        created_ms: Date.now(),
        started_ms: Date.now(),
        ended_ms: 0,
        reason: "",
        preview: null,
      });
      return { id, state: "active", process_state: "recording" };
    }
    case "media.note.record.stop": {
      const id = String(args.session ?? "");
      const session = wf.media.sessions.find((entry) => entry.id === id);
      if (session) {
        session.state = "ended";
        session.ended_ms = Date.now();
        session.reason = "recorded";
        session.note_transfer = "res-note";
      }
      return { session: id, transfer: "res-note", purpose: "voice_note" };
    }
    case "media.clear": {
      const before = wf.media.sessions.length;
      wf.media.sessions = wf.media.sessions.filter((session) => session.state === "pending" || session.state === "active");
      return { removed: before - wf.media.sessions.length };
    }
    case "media.status": {
      const gate = wf.gates?.media?.open !== false;
      const flags = wf.media?.flags ?? { ptt_enabled: true, video_enabled: true };
      const reason = wf.gates?.media?.reason || "Media is unavailable on this node.";
      return {
        state: "inactive",
        process: { available: true, alive: false, error: "" },
        flags,
        capabilities: {
          voice_notes: gate,
          video_notes: gate && flags.video_enabled !== false,
          ptt: gate && flags.ptt_enabled !== false,
          live_video: gate && flags.video_enabled !== false,
        },
        reasons: {
          "voice-note": gate ? "" : reason,
          "video-note": !gate
            ? reason
            : flags.video_enabled === false
              ? "Video is off; enable it under Media and call controls."
              : "",
          ptt: !gate
            ? reason
            : flags.ptt_enabled === false
              ? "Push-to-talk is off; enable it under Media and call controls."
              : "",
          "live-video": !gate
            ? reason
            : flags.video_enabled === false
              ? "Video is off; enable it under Media and call controls."
              : "",
        },
      };
    }
    case "browser.open": {
      const url = String(args.url ?? "").trim();
      if (!url.startsWith("p2p://site/") && !url.startsWith("file://")) {
        throw new Error("the viewer accepts p2p://site links and local file:// paths");
      }
      return {
        session: "browser-preview",
        address: url,
        url: "http://127.0.0.1:9443/browser-preview/index.html",
        origin: "http://127.0.0.1:9443",
        sandbox: "allow-scripts",
        kind: url.startsWith("file://") ? "file" : "site",
      };
    }
    case "browser.close":
      return { closed: true };
    case "links.open": {
      const link = String(args.link ?? "");
      if (!link.startsWith("p2p://share/")) {
        return { ok: false, kind: "unknown", error: { code: "unsupported_link", message: "unsupported link" } };
      }
      return {
        ok: true,
        kind: "share",
        link,
        share: {
          publisher: me,
          local: true,
          legacy: link.startsWith("p2p://share/share-"),
          name: "shared.bin",
          label: "shared.bin",
          mime: "application/octet-stream",
          size: 4,
          digest: "aa".repeat(48),
          expires_ms: 0,
        },
      };
    }
    case "sites.list":
      return { sites: structuredClone(wf.sites) };
    case "sites.peer.list":
    case "sites.peer.refresh": {
      const peer = String(args.peer ?? "");
      const contact = workspace.contacts.find(
        (entry) => entry.peer === peer || (entry.endpoint && entry.endpoint === peer),
      );
      const blocked = Boolean(contact?.blocked);
      const services = blocked ? [] : contact?.services ?? [];
      return {
        peer,
        online: true,
        blocked,
        loaded: true,
        updated_ms: Date.now(),
        sites: services
          .filter((service) => service.kind === "site")
          .map((service) => ({
            id: service.id,
            address: service.locator,
            publisher: peer,
            title: service.label,
            description: "",
            sequence: service.sequence ?? 1,
            published_ms: service.published_at_ms ?? Date.now(),
          })),
        rejected: [],
      };
    }
    case "sites.pick_directory":
      return { path: wf.pickPath === null ? null : String(wf.pickPath ?? "/srv/site") };
    case "sites.publish": {
      const title = String(args.title ?? "site");
      const id = `site-${String(wf.next_media++).padStart(3, "0")}`;
      const site = {
        id,
        address: `p2p://site/${id}/`,
        publisher: me,
        title,
        description: "",
        entry: "/index.html",
        sequence: 1,
        published_ms: Date.now(),
        asset_count: 1,
        total_bytes: 12,
        local: true,
        visibility: String(args.visibility ?? "contacts"),
        selected: Array.isArray(args.selected) ? args.selected.map(String) : [],
        source: String(args.path ?? ""),
        created_ms: Date.now(),
      };
      wf.sites.unshift(site);
      return structuredClone(site);
    }
    case "sites.set_visibility": {
      const site = wf.sites.find((s) => s.id === String(args.id ?? ""));
      if (!site) throw new Error("site not found");
      site.visibility = String(args.visibility ?? "contacts");
      site.selected = Array.isArray(args.selected) ? args.selected.map(String) : [];
      site.sequence += 1;
      return structuredClone(site);
    }
    case "sites.unpublish": {
      const id = String(args.id ?? "");
      wf.sites = wf.sites.filter((s) => s.id !== id);
      return { id, unpublished: true };
    }
    case "sites.preview_open":
      return {
        preview_id: `preview-${Date.now()}`,
        site_id: String(args.id ?? ""),
        sequence: 1,
        origin: "http://127.0.0.1:51234",
        url: "http://127.0.0.1:51234/view-token/",
        path: "/index.html",
        sandbox: "allow-scripts",
        expires_ms: Date.now() + 600000,
      };
    case "sites.preview_close":
      return { closed: true };
    case "transfers.list":
      return { transfers: structuredClone(wf.transfers) };
    case "transfers.accept": {
      const transfer = findTransfer(String(args.id ?? ""));
      if (!transfer) throw new Error("transfer not found");
      transfer.state = "accepted";
      transfer.can_accept = false;
      transfer.can_cancel = true;
      return structuredClone(transfer);
    }
    case "transfers.decline": {
      const transfer = findTransfer(String(args.id ?? ""));
      if (!transfer) throw new Error("transfer not found");
      transfer.state = "declined";
      return structuredClone(transfer);
    }
    case "transfers.cancel": {
      const transfer = findTransfer(String(args.id ?? ""));
      if (!transfer) throw new Error("transfer not found");
      transfer.state = "cancelled";
      wf.transfers = wf.transfers.filter((t) => t.id !== transfer.id);
      return structuredClone(transfer);
    }
    case "transfers.clear": {
      const id = String(args.id ?? "");
      if (id) {
        wf.transfers = wf.transfers.filter((t) => t.id !== id && t.resource_id !== id);
      } else {
        wf.transfers = wf.transfers.filter((t) => t.state === "pending" || t.state === "receiving" || t.state === "sending");
      }
      return { cleared: true };
    }
    case "telemetry.status":
      return {
        ...structuredClone(workspace.telemetryConsent),
        passphrase_enrolled: workspace.telemetryPassphrase.length > 0,
        step_up_methods: workspace.telemetryPassphrase.length > 0 ? ["passphrase"] : [],
      };
    case "telemetry.enroll": {
      const passphrase = String(args.passphrase ?? "");
      if (passphrase.length < 8) throw new Error("passphrase must be at least 8 bytes");
      workspace.telemetryPassphrase = passphrase;
      return { ...structuredClone(workspace.telemetryConsent), passphrase_enrolled: true };
    }
    case "telemetry.grant": {
      if (workspace.telemetryPassphrase.length === 0) {
        throw new Error("no step-up passphrase is enrolled");
      }
      if (String(args.passphrase ?? "") !== workspace.telemetryPassphrase) {
        throw new Error("wrong passphrase");
      }
      if (args.private_export !== true && args.public_publish !== true) {
        throw new Error("consent is empty: enable private export or public publication");
      }
      const duration = Math.min(90 * 24 * 3600, Math.max(60, Number(args.duration_secs ?? 7 * 24 * 3600)));
      workspace.telemetryConsent = {
        active: true,
        private_export: Boolean(args.private_export),
        public_publish: Boolean(args.public_publish),
        public_fields: Array.isArray(args.public_fields) ? args.public_fields.map(String) : [],
        expires_at_ms: Date.now() + duration * 1000,
        digest_hex: "abcd1234ef567890",
      };
      return structuredClone(workspace.telemetryConsent);
    }
    case "telemetry.revoke":
      workspace.telemetryConsent = {
        active: false,
        private_export: false,
        public_publish: false,
        public_fields: [],
        expires_at_ms: 0,
        digest_hex: "",
      };
      return structuredClone(workspace.telemetryConsent);
    case "peers.list":
      return { peers: mockDirectory(workspace), limit: 4096 };
    case "contacts.list":
      return { contacts: workspace.contacts.map(mockContactView), migrated: Boolean(wf.contacts_migrated), limit: 4096 };
    case "contacts.get": {
      const contact = findMockContact(workspace, args.id ?? args.endpoint);
      if (!contact) throw new Error("contact not found");
      return { contact: mockContactView(contact) };
    }
    case "contacts.link.preview": {
      const preview = previewMockLink(args.link);
      return {
        ...preview,
        legacy_peer: preview.endpoint,
        is_self: false,
        blocked: false,
        existing: findMockContact(workspace, preview.endpoint) ? mockContactView(findMockContact(workspace, preview.endpoint)) : null,
        rebind_required: false,
        conflict: null,
      };
    }
    case "contacts.safety.get": {
      const id = String(args.id ?? args.endpoint ?? "");
      if (!id) throw new Error("endpoint is required");
      const contact = findMockContact(workspace, id);
      return {
        scheme: "quantlinks.contact.safety-number.v2",
        safety_number: mockSafetyNumber(id),
        local_endpoint: "2e7c9a1b4d5e6f708192a3b4c5d6e7f8",
        endpoint: id,
        verified: Boolean(contact?.verified),
      };
    }
    case "contacts.services.get":
    case "contacts.services.refresh": {
      const contact = findMockContact(workspace, args.id ?? args.endpoint);
      if (!contact) throw new Error("contact not found");
      if (operation === "contacts.services.refresh") {
        const now = Date.now();
        const peer = String(contact.peer);
        const owner = `did:key:zMock${peer.replace(/[^A-Za-z0-9]/g, "") || "Contact"}Owner`;
        contact.services = [
          { id: "chat", kind: "chat", label: "Messages", locator: peer, published_at_ms: now, expires_at_ms: 0, owner_did: owner, sequence: 3 },
          { id: "file-transfer", kind: "file-transfer", label: "File transfer", locator: "2e7c9a1b4d5e6f708192a3b4c5d6e7f8", published_at_ms: now, expires_at_ms: 0, owner_did: owner, sequence: 3 },
          { id: "site-share-1", kind: "site", label: `${peer} notes`, locator: "p2p://share/share-1", published_at_ms: now, expires_at_ms: 0, owner_did: owner, sequence: 3 },
        ];
      }
      return { endpoint: contact.endpoint || contact.peer, requested: operation.endsWith("refresh"), services: structuredClone(contact.services ?? []) };
    }
    case "contacts.update": {
      const contact = findMockContact(workspace, args.id);
      if (!contact) throw new Error("contact not found");
      if (args.petname) contact.petname = String(args.petname);
      if (args.note !== undefined) contact.note = String(args.note);
      return { contact: mockContactView(contact) };
    }
    case "contacts.verify": {
      const contact = findMockContact(workspace, args.id);
      if (!contact) throw new Error("contact not found");
      contact.verified = args.verified !== false;
      return { contact: mockContactView(contact) };
    }
    case "contacts.block":
    case "contacts.unblock": {
      const id = String(args.id ?? "");
      const contact = findMockContact(workspace, id);
      const blocked = operation === "contacts.block";
      if (contact) {
        contact.blocked = blocked;
        if (blocked) contact.verified = false;
      }
      if (blocked && !wf.policy.blocked.some((entry) => entry.peer === id)) {
        wf.policy.blocked.push({ peer: id, authenticated: true, since_ms: Date.now(), name: contact?.petname ?? null });
      }
      if (!blocked) wf.policy.blocked = wf.policy.blocked.filter((entry) => entry.peer !== id);
      return { blocked, peer: id, contact: contact ? mockContactView(contact) : null };
    }
    case "contacts.remove": {
      const id = String(args.id ?? "");
      workspace.contacts = workspace.contacts.filter((contact) => contact.peer !== id && contact.endpoint !== id);
      return { removed: true };
    }
    case "sites.publishers.list":
      return {
        peers: workspace.contacts
          .filter((contact) => !contact.blocked && (contact.services ?? []).some((service) => service.kind === "site"))
          .map((contact) => contact.endpoint || contact.peer),
      };
    case "transfers.send": {
      const peer = String(args.peer ?? "");
      if (!peer) throw new Error("peer is required");
      const id = `xfer-${Date.now()}`;
      const size = Math.floor(String(payloadHex || "").length / 2);
      const transfer = {
        id,
        resource_id: id,
        direction: "outgoing",
        peer,
        state: "pending",
        name: String(args.name ?? "file"),
        mime: String(args.mime ?? "application/octet-stream"),
        purpose: "file",
        size,
        bytes_received: 0,
        total_bytes: size,
        attachment_id: null,
        request_id: null,
        can_accept: false,
        can_cancel: true,
        reason: null,
      };
      wf.transfers.unshift(transfer);
      return structuredClone(transfer);
    }
    case "chat.conversations.open":
      return { conversation_id: String(args.conversation_id ?? args.peer ?? ""), opened: true };
    case "contacts.migrate": {
      const endpoints = args.endpoints && typeof args.endpoints === "object" ? args.endpoints : {};
      const migrated = [];
      const skipped = [];
      for (const [peer, rawEndpoint] of Object.entries(endpoints)) {
        const endpoint = String(rawEndpoint ?? "").trim().toLowerCase();
        const contact = workspace.contacts.find((entry) => entry.peer === peer);
        if (!contact) skipped.push({ peer, reason: "unknown_contact" });
        else if (!/^[0-9a-f]{32}$/.test(endpoint)) skipped.push({ peer, reason: "invalid_endpoint" });
        else if (contact.endpoint && contact.endpoint !== endpoint) skipped.push({ peer, reason: "conflict" });
        else if (contact.endpoint === endpoint) skipped.push({ peer, reason: "unchanged" });
        else {
          contact.endpoint = endpoint;
          contact.verified = false;
          contact.claimed_name = "";
          migrated.push({ peer, endpoint });
        }
      }
      wf.contacts_migrated = true;
      return { already_migrated: false, migrated, skipped };
    }
    case "contacts.add": {
      const preview = args.link ? previewMockLink(args.link) : { endpoint: String(args.endpoint ?? ""), claimed_name: String(args.claimed_name ?? "") };
      const endpoint = preview.endpoint;
      if (!endpoint) throw new Error("a contact link or endpoint is required");
      const petname = String(args.petname ?? preview.claimed_name ?? endpoint.slice(0, 16));
      if (!workspace.contacts.some((c) => c.peer === endpoint || c.endpoint === endpoint)) {
        workspace.contacts.push({
          peer: endpoint,
          endpoint: /^[0-9a-f]{32}$/i.test(endpoint) ? endpoint.toLowerCase() : "",
          petname,
          claimed_name: String(args.claimed_name ?? preview.claimed_name ?? ""),
          note: "",
          verified: false,
          blocked: false,
          created_at_ms: Date.now(),
          services: [],
        });
      }
      const contact = findMockContact(workspace, endpoint);
      return { added: true, created: true, rebound: false, contact: contact ? mockContactView(contact) : null };
    }
    case "chat.add_contact": {
      const message = workspace.messages.find((entry) => entry.id === String(args.message_id ?? ""));
      if (!message || message.direction !== "inbound") throw new Error("message not found");
      const endpoint = String(message.source ?? "");
      if (!workspace.contacts.some((c) => c.peer === endpoint)) {
        workspace.contacts.push({
          peer: endpoint,
          petname: String(args.petname ?? endpoint.slice(0, 16)),
          claimed_name: "",
          note: "",
          verified: false,
          blocked: false,
          created_at_ms: Date.now(),
          services: [],
        });
      }
      return { added: true };
    }
    case "chat.messages.delete": {
      const id = String(args.message_id ?? "");
      workspace.messages = workspace.messages.filter((m) => m.id !== id);
      return { deleted: 1 };
    }
    case "_test_seed": {
      const current = workflowStateFor(workspace);
      const seed = args.state && typeof args.state === "object" ? structuredClone(args.state) : {};
      workspace.workflow = {
        ...current,
        ...seed,
        gates: {
          vpn: { ...current.gates.vpn, ...(seed.gates?.vpn) },
          media: { ...current.gates.media, ...(seed.gates?.media) },
        },
      };
      return { ok: true };
    }
    default:
      throw new Error(`unknown workflow operation ${operation}`);
  }
}

function handleApi(req, res) {
  const rejection = authorized(req);
  if (rejection) {
    jsonBody(res, 403, { ok: false, error: rejection });
    return;
  }
  const method = req.url.slice("/api/".length);
  let raw = "";
  req.on("data", (chunk) => {
    raw += chunk;
  });
  req.on("end", () => {
    let params = {};
    try {
      params = raw.length > 0 ? JSON.parse(raw) : {};
    } catch {
      jsonBody(res, 200, { ok: false, error: "invalid JSON body" });
      return;
    }
    if (workspaceFor(req).shutdown) {
      jsonBody(res, 503, { ok: false, error: "daemon is shutting down" });
      return;
    }
    let result;
    try {
    switch (method) {
      case "get_workspace":
        result = cloneWorkspace(workspaceFor(req));
        break;
      case "mutate_contact": {
        const workspace = workspaceFor(req);
        const action = String(params.action ?? "");
        const peer = String(params.peer ?? "").trim();
        if (!peer) throw new Error("contact peer identifier is required");
        const existingIndex = workspace.contacts.findIndex((contact) => contact.peer === peer);
        let changed = true;
        if (action === "upsert") {
          const petname = String(params.petname ?? "").trim();
          const claimedName = String(params.claimed_name ?? "").trim();
          const endpoint = String(params.endpoint ?? "").trim().toLowerCase();
          if (existingIndex >= 0) {
            const existing = workspace.contacts[existingIndex];
            if (petname) existing.petname = petname;
            if (claimedName) existing.claimed_name = claimedName;
            if (endpoint && existing.endpoint !== endpoint) {
              existing.endpoint = endpoint;
              existing.verified = false;
            }
            changed = false;
          } else {
            workspace.contacts.push({
              peer,
              petname: petname || claimedName || peer.slice(0, 16),
              claimed_name: claimedName,
              note: "",
              verified: false,
              blocked: false,
              created_at_ms: Date.now(),
              services: [],
              endpoint,
            });
          }
        } else {
          if (existingIndex < 0) throw new Error("contact not found");
          const contact = workspace.contacts[existingIndex];
          if (action === "verify") {
            contact.verified = true;
          } else if (action === "unverify") {
            contact.verified = false;
          } else if (action === "block") {
            contact.blocked = true;
            contact.verified = false;
          } else if (action === "unblock") {
            contact.blocked = false;
          } else if (action === "remove") {
            workspace.contacts.splice(existingIndex, 1);
          } else if (action === "refresh_services") {
            const now = Date.now();
            const owner = `did:key:zMock${peer.replace(/[^A-Za-z0-9]/g, "") || "Contact"}Owner`;
            contact.services = [
              {
                id: "chat",
                kind: "chat",
                label: "Messages",
                locator: peer,
                published_at_ms: now,
                expires_at_ms: 0,
                owner_did: owner,
                sequence: 3,
              },
              {
                id: "file-transfer",
                kind: "file-transfer",
                label: "File transfer",
                locator: "2e7c9a1b4d5e6f708192a3b4c5d6e7f8",
                published_at_ms: now,
                expires_at_ms: 0,
                owner_did: owner,
                sequence: 3,
              },
              {
                id: "site-share-1",
                kind: "site",
                label: `${peer} notes`,
                locator: "p2p://share/share-1",
                published_at_ms: now,
                expires_at_ms: 0,
                owner_did: owner,
                sequence: 3,
              },
            ];
          } else {
            throw new Error("unsupported contact action");
          }
        }
        result = { changed, contacts: structuredClone(workspace.contacts) };
        break;
      }
      case "save_profile": {
        const workspace = workspaceFor(req);
        const name = String(params.name ?? "").trim();
        if (!name) throw new Error("profile name is required");
        const toml = String(params.toml ?? "");
        if (!toml.trim()) throw new Error("profile TOML is empty");
        const description = String(params.description ?? "").trim();
        const existingIndex = workspace.profiles.findIndex((profile) => profile.name === name);
        const replaced = existingIndex >= 0;
        const profile = { name, description, toml, updated_at_ms: Date.now() };
        if (replaced) workspace.profiles[existingIndex] = profile;
        else workspace.profiles.push(profile);
        result = { replaced, profiles: structuredClone(workspace.profiles) };
        break;
      }
      case "delete_profile": {
        const workspace = workspaceFor(req);
        const name = String(params.name ?? "");
        const existingIndex = workspace.profiles.findIndex((profile) => profile.name === name);
        if (existingIndex >= 0) workspace.profiles.splice(existingIndex, 1);
        result = {
          removed: existingIndex >= 0,
          profiles: structuredClone(workspace.profiles),
        };
        break;
      }
      case "set_connectivity_paused": {
        const workspace = workspaceFor(req);
        const paused = Boolean(params.paused);
        const reason = String(params.reason ?? "");
        const changed = workspace.connectivity.paused !== paused;
        workspace.connectivity = {
          paused,
          since_ms: paused ? Date.now() : 0,
          reason: paused ? reason : "",
        };
        result = { paused, changed };
        break;
      }
      case "read_share_link": {
        const workspace = workspaceFor(req);
        const id = String(params.id ?? "");
        const link = workspace.share_links.find((entry) => entry.id === id);
        if (link) {
          result = {
            id: link.id,
            kind: link.kind,
            target: link.target,
            label: link.label,
            size_bytes: 5,
            digest_hex: "abc123",
            content: "aGVsbG8=",
          };
          break;
        }
        const resource = workspace.resources.get(id);
        if (!resource) throw new Error("share link or completed resource transfer not found");
        result = {
          id,
          kind: "resource",
          target: id,
          label: `received-${id.slice(0, 12)}`,
          size_bytes: resource.bytes,
          digest_hex: "resource-digest",
          content: resource.contentBase64,
        };
        break;
      }
      case "start_resource_transfer": {
        const workspace = workspaceFor(req);
        const destination = String(params.destination_hex ?? "").trim();
        if (!/^[0-9a-f]{32}$/.test(destination)) {
          throw new Error("destination_hex must be a 32-character mesh endpoint id");
        }
        const hex = String(params.content_hex ?? "");
        if (!/^[0-9a-fA-F]*$/.test(hex) || hex.length % 2 !== 0) {
          throw new Error("content_hex must be even-length hex");
        }
        const bytes = Buffer.from(hex, "hex");
        const id = workspace.next_resource.toString(16).padStart(32, "0");
        workspace.next_resource += 1;
        workspace.resources.set(id, {
          id,
          destination,
          bytes: bytes.length,
          contentBase64: bytes.toString("base64"),
          state: "complete",
        });
        result = { resource_id: id, destination, bytes: bytes.length };
        break;
      }
      case "install_plugin": {
        const workspace = workspaceFor(req);
        const manifestPath = String(params.manifest_path ?? "").trim();
        const wasmPath = String(params.wasm_path ?? "").trim();
        const chain = Array.isArray(params.token_chain_hex) ? params.token_chain_hex : [];
        if (!manifestPath || !wasmPath || chain.length === 0) {
          throw new Error("manifest_path, wasm_path, and token_chain_hex are required");
        }
        for (const item of chain) {
          if (typeof item !== "string" || item.length === 0 || !/^[0-9a-fA-F]+$/.test(item)) {
            throw new Error("invalid token chain hex");
          }
        }
        if (!workspace.installed_plugins.some((plugin) => plugin.plugin_id === "file-bot")) {
          workspace.installed_plugins.push({ plugin_id: "file-bot", status: "running" });
        }
        result = { plugin_id: "file-bot", started: true };
        break;
      }
      case "get_dns_policy": {
        const workspace = workspaceFor(req);
        result = {
          blocklist_text: workspace.dns_blocklist_text,
          allowlist_text: workspace.dns_allowlist_text,
          status: { ...workspace.dns_status },
        };
        break;
      }
      case "update_dns_blocklist": {
        const workspace = workspaceFor(req);
        const blocklistText = String(params.blocklist_text ?? "");
        const allowlistText = String(params.allowlist_text ?? "");
        for (const line of `${blocklistText}\n${allowlistText}`.split(/\r?\n/)) {
          const trimmed = line.trim();
          if (!trimmed || trimmed.startsWith("#")) continue;
          const domain = trimmed.replace(/^0\.0\.0\.0\s+/, "").replace(/^\*\./, "");
          if (!/^[A-Za-z0-9.-]+$/.test(domain) || domain.startsWith(".") || domain.endsWith(".")) {
            throw new Error("invalid DNS blocklist/allowlist entry");
          }
        }
        workspace.dns_blocklist_text = blocklistText;
        workspace.dns_allowlist_text = allowlistText;
        workspace.dns_status.blocked_entries = blocklistText
          .split(/\r?\n/)
          .filter((line) => line.trim() && !line.trim().startsWith("#")).length;
        workspace.dns_status.allowed_entries = allowlistText
          .split(/\r?\n/)
          .filter((line) => line.trim() && !line.trim().startsWith("#")).length;
        result = {
          updated: true,
          blocklist_text: blocklistText,
          allowlist_text: allowlistText,
          status: { ...workspace.dns_status },
        };
        break;
      }
      case "mutate_workspace_extras": {
        const workspace = workspaceFor(req);
        const action = String(params.action ?? "");
        const id = String(params.id ?? "");
        let changed = true;
        if (action === "share_create") {
          const kind = String(params.kind ?? "");
          const target = String(params.target ?? "").trim();
          if (kind !== "file" && kind !== "site") {
            throw new Error("share link kind must be file or site");
          }
          if (!target) throw new Error("share link target is required");
          workspace.next_id += 1;
          workspace.share_links.push({
            id: `share-${workspace.next_id}`,
            kind,
            target,
            label: String(params.label ?? "").trim(),
            created_at_ms: Date.now(),
            expires_at_ms: Number(params.expires_at_ms ?? 0),
          });
        } else if (action === "workflow_save") {
          const payload = String(params.resolution ?? "{}");
          JSON.parse(payload);
          if (payload.length > 1_048_576) throw new Error("workflow state exceeds limits");
          workspace.workflows_json = payload;
        } else if (action === "share_delete") {
          const before = workspace.share_links.length;
          workspace.share_links = workspace.share_links.filter((entry) => entry.id !== id);
          changed = workspace.share_links.length !== before;
        } else if (action === "sync_add") {
          const name = String(params.name ?? "").trim();
          const localPath = String(params.target ?? "").trim();
          if (!name) throw new Error("sync folder name is required");
          if (!localPath) throw new Error("sync folder path is required");
          const policy = String(params.conflict_policy ?? "").trim() || "prompt";
          if (!["prompt", "prefer-local", "prefer-remote"].includes(policy)) {
            throw new Error("unsupported sync conflict policy");
          }
          workspace.next_id += 1;
          workspace.sync_folders.push({
            id: `sync-${workspace.next_id}`,
            name,
            local_path: localPath,
            invite_code: randomBytes(12).toString("hex"),
            conflict_policy: policy,
            created_at_ms: Date.now(),
            last_synced_ms: 0,
          });
        } else if (action === "sync_rotate_invite") {
          const folder = workspace.sync_folders.find((entry) => entry.id === id);
          if (!folder) throw new Error("sync folder not found");
          folder.invite_code = randomBytes(12).toString("hex");
        } else if (action === "sync_delete") {
          const before = workspace.sync_folders.length;
          workspace.sync_folders = workspace.sync_folders.filter((entry) => entry.id !== id);
          workspace.sync_conflicts = workspace.sync_conflicts.filter(
            (entry) => entry.folder_id !== id,
          );
          changed = workspace.sync_folders.length !== before;
        } else if (action === "sync_conflict_record") {
          const folderId = id;
          const folder = workspace.sync_folders.find((entry) => entry.id === folderId);
          if (!folder) throw new Error("sync folder not found");
          workspace.next_id += 1;
          workspace.sync_conflicts.push({
            id: `conflict-${workspace.next_id}`,
            folder_id: folderId,
            path: String(params.target ?? "").trim(),
            detail: String(params.label ?? "").trim(),
            resolution: "",
            resolved: false,
            created_at_ms: Date.now(),
          });
        } else if (action === "sync_conflict_resolve") {
          const conflict = workspace.sync_conflicts.find((entry) => entry.id === id);
          if (!conflict) throw new Error("sync conflict not found");
          const resolution = String(params.resolution ?? "").trim();
          if (!resolution) throw new Error("conflict resolution is required");
          conflict.resolved = true;
          conflict.resolution = resolution;
        } else if (action === "attachment_upload") {
          let meta;
          try {
            meta = JSON.parse(String(params.resolution ?? "{}"));
          } catch {
            throw new Error("attachment metadata is invalid");
          }
          const content = String(meta.content_hex ?? "");
          const size = Number(params.expires_at_ms ?? 0);
          if (!/^[0-9a-f]*$/i.test(content) || content.length !== size * 2) {
            throw new Error("attachment size does not match content");
          }
          workspace.next_id += 1;
          const attachmentId = `attachment-${workspace.next_id}`;
          workspace.attachments.push({
            id: attachmentId,
            conversation: String(params.target ?? ""),
            direction: String(params.kind ?? "outbound"),
            name: String(params.label ?? "file"),
            mime: String(params.name ?? "application/octet-stream"),
            size,
            message_id: String(meta.message_id ?? ""),
            share_link: String(meta.share_link ?? ""),
            state: String(params.kind ?? "outbound") === "received" ? "received" : "queued",
            created_at_ms: Date.now(),
          });
          workspace.attachment_blobs.set(attachmentId, content);
        } else if (action === "attachment_read") {
          const content = workspace.attachment_blobs.get(id);
          if (content === undefined || !workspace.attachments.some((entry) => entry.id === id && entry.state !== "deleted")) {
            throw new Error("attachment not found");
          }
          result = { changed: false, content_hex: content };
          break;
        } else if (action === "attachment_mark_sent") {
          const attachment = workspace.attachments.find((entry) => entry.id === id && entry.state !== "deleted");
          if (!attachment) throw new Error("attachment not found");
          attachment.message_id = String(params.resolution ?? "");
          attachment.share_link = String(params.conflict_policy ?? "");
          attachment.state = "sent";
        } else if (action === "attachment_delete") {
          const attachment = workspace.attachments.find((entry) => entry.id === id);
          changed = Boolean(attachment && attachment.state !== "deleted");
          if (attachment) attachment.state = "deleted";
          workspace.attachment_blobs.delete(id);
        } else if (action === "attachment_delete_many") {
          const ids = JSON.parse(String(params.resolution ?? "[]"));
          changed = false;
          for (const attachmentId of ids) {
            const attachment = workspace.attachments.find((entry) => entry.id === attachmentId);
            if (attachment && attachment.state !== "deleted") {
              attachment.state = "deleted";
              workspace.attachment_blobs.delete(attachmentId);
              changed = true;
            }
          }
        } else if (action === "attachment_delete_scope") {
          const direction = String(params.kind ?? "");
          let removed = 0;
          for (const attachment of workspace.attachments) {
            if (attachment.direction === direction && attachment.state !== "deleted") {
              attachment.state = "deleted";
              workspace.attachment_blobs.delete(attachment.id);
              removed += 1;
            }
          }
          changed = removed > 0;
        } else if (action === "message_delete") {
          const request = JSON.parse(String(params.resolution ?? "{}"));
          const messageIds = new Set(request.message_ids ?? []);
          const removeAttachments = request.remove_attachments !== false;
          for (const attachment of workspace.attachments) {
            if (!messageIds.has(attachment.message_id)) continue;
            if (removeAttachments) {
              if (attachment.state !== "deleted") {
                attachment.state = "deleted";
                workspace.attachment_blobs.delete(attachment.id);
              }
            } else {
              attachment.message_id = "";
            }
          }
          workspace.messages = workspace.messages.filter((entry) => !messageIds.has(entry.id));
          changed = true;
        } else if (action === "conversation_delete") {
          const conversation = String(params.target ?? "");
          const messageIds = new Set(JSON.parse(String(params.resolution ?? "[]")));
          workspace.messages = workspace.messages.filter((entry) => !messageIds.has(entry.id));
          workspace.attachments = workspace.attachments.filter((entry) => entry.conversation !== conversation);
          changed = true;
        } else {
          throw new Error("unsupported workspace extras action");
        }
        result = {
          changed,
          share_links: structuredClone(workspace.share_links),
          sync_folders: structuredClone(workspace.sync_folders),
          sync_conflicts: structuredClone(workspace.sync_conflicts),
          attachments: structuredClone(workspace.attachments),
          content_hex: "",
          workflows_json: workspace.workflows_json ?? "",
        };
        break;
      }
      case "workflow_call": {
        const workspace = workspaceFor(req);
        const operation = String(params.operation ?? "");
        const args = params.args && typeof params.args === "object" ? params.args : {};
        const payloadHex = String(params.payload_hex ?? "");
        const value = handleWorkflowCall(workspace, operation, args, payloadHex);
        result = { result: value, payload_hex: "" };
        break;
      }
      case "status":
        result = { ...statusTemplate, generation: workspaceFor(req).generation };
        break;
      case "explain_config":
        result = explainFor(req);
        break;
      case "list_workloads":
        result = { workloads: structuredClone(workspaceFor(req).workloads) };
        break;
      case "subscribe": {
        const after = Number(params.after_sequence ?? 0);
        result = events.filter((event) => event.sequence > after);
        break;
      }
      case "log_tail":
        result = logs;
        break;
      case "doctor":
        result = {
          healthy: true,
          restored_from_journal: Boolean(params.repair),
          restored_generation: params.repair ? 7 : 0,
          orphan_routes_removed: params.repair ? ["fd00::/8 via tun0"] : [],
          resolver_repaired: Boolean(params.repair),
          firewall_repaired: Boolean(params.repair),
        };
        break;
      case "plan_config": {
        if (defaultVpnRoute(params.desired_toml) !== null) {
          jsonBody(res, 200, {
            ok: false,
            error:
              "invalid request: configuration error: invalid configuration value: vpn.routes must not include a default route",
          });
          return;
        }
        const changes = parseTomlPatch(params.desired_toml);
        result = {
          expected_generation: Number(params.expected_generation ?? 0),
          next_generation: Number(params.expected_generation ?? 0) + 1,
          changes,
          torn_down_sessions: ["session-relay-old"],
          torn_down_tunnels: ["tun0"],
          predicted_airtime_ms_per_day: 4200,
          envelopes_affected: ["E2", "E0"],
          suite_policy_implications: ["suite floor unchanged"],
          contact_plan_implications: ["contact window 02:00-04:00"],
        };
        break;
      }
      case "apply_config": {
        if (defaultVpnRoute(params.desired_toml) !== null) {
          jsonBody(res, 200, {
            ok: false,
            error:
              "invalid request: configuration error: invalid configuration value: vpn.routes must not include a default route",
          });
          return;
        }
        const workspace = workspaceFor(req);
        const changes = parseTomlPatch(params.desired_toml);
        const generation = Number(params.expected_generation ?? workspace.generation) + 1;
        workspace.generation = generation;
        const displayNameChange = changes.find((change) => change.key === "node.display_name");
        if (displayNameChange) {
          workspace.displayName = displayNameChange.new_value;
        }
        for (const change of changes) {
          if (change.key !== "node.display_name") {
            workspace.explainOverrides[change.key] = change.new_value;
          }
        }
        result = {
          operation: {
            operation_id: "op-apply-1",
            kind: "apply-config",
            state: "completed",
            progress_permille: 1000,
            terminal_cause: "",
          },
          generation,
          changed_keys: changes.map((change) => change.key),
        };
        break;
      }
      case "diagnostics": {
        const diagnosticsWorkspace = workspaceFor(req);
        diagnosticsWorkspace.diagnostics_calls += 1;
        const diagnosticsCall = diagnosticsWorkspace.diagnostics_calls;
        result = {
          service: {
            name: "netd",
            version: "0.1.0",
            role: "headless-relay",
            pid: 4242,
            target: "linux-x86_64",
            state_dir: "/var/lib/quantlinks",
            telemetry_enabled: false,
            telemetry_mode: "disabled",
            update_configured: true,
          },
          config_generation: 7,
          virtual_time_ms: 12,
          subsystems: [
            { name: "daemon", status: "ok", detail: "role=headless-relay generation=7" },
            { name: "update", status: "ok", detail: "channel=stable counter=1 source_configured=true" },
            { name: "radio", status: "ok", detail: "kind=rnode device=/dev/ttyACM0 state=attached firmware=1.2.3 tx=18 rx=12 tx_errors=0 rx_queue=0 rx_dropped=0 hardware_feature=true last_error=none" },
            { name: "frame-transport", status: "ok", detail: "udp_bound=0.0.0.0:9443 udp_peers=2 radio_bridge=true tx=42 rx=37 tx_errors=0 rx_errors=0 rejected=0 ingested=31 received=31 relayed=4 mesh_rx=12 mesh_tx=8" },
            { name: "mesh", status: "ok", detail: "interfaces=2 enabled=2 paths=2 sessions=1 links=1" },
          ],
          metrics: [
            { name: "host_cpu_usage_permille", labels: [], kind: "gauge", value: "125" },
            { name: "host_memory_used_bytes", labels: [], kind: "gauge", value: "1073741824" },
            { name: "host_disk_available_bytes", labels: [{ key: "mount", value: "/" }], kind: "gauge", value: "53687091200" },
            { name: "daemon_radio_attached", labels: [], kind: "gauge", value: "1" },
            { name: "daemon_radio_tx_frames", labels: [], kind: "counter", value: "18" },
            { name: "daemon_radio_rx_frames", labels: [], kind: "counter", value: "12" },
            { name: "daemon_radio_tx_errors", labels: [], kind: "counter", value: "0" },
            { name: "daemon_radio_rx_dropped", labels: [], kind: "counter", value: "0" },
            {
              name: "airtime_tx_bytes",
              labels: [{ key: "interface", value: "udp0" }],
              kind: "counter",
              value: String(1_000_000 + diagnosticsCall * 262_144),
            },
            {
              name: "airtime_rx_bytes",
              labels: [{ key: "interface", value: "udp0" }],
              kind: "counter",
              value: String(2_000_000 + diagnosticsCall * 524_288),
            },
          ],
          mesh_paths: [
            { destination: "2e7c9a1b4d5e6f708192a3b4c5d6e7f8", next_hop: "2e7c9a1b4d5e6f708192a3b4c5d6e7f8", interface_id: 1, hops: 1, expires_at_ms: 1790003600000 },
            { destination: "9a1b2c3d4e5f60718293a4b5c6d7e8f9", next_hop: "2e7c9a1b4d5e6f708192a3b4c5d6e7f8", interface_id: 1, hops: 2, expires_at_ms: 1790003600000 },
          ],
          resource_transfers: [
            { resource_id: "res-001", direction: "inbound", state: "transferring", chunks_received: 6, chunks_total: 16, bytes_received: 98304, total_bytes: 262144 },
            ...Array.from(diagnosticsWorkspace.resources.values()).map((entry) => ({
              resource_id: entry.id,
              direction: "outgoing",
              state: entry.state,
              chunks_received: Math.max(1, Math.ceil(entry.bytes / 128)),
              chunks_total: Math.max(1, Math.ceil(entry.bytes / 128)),
              bytes_received: entry.bytes,
              total_bytes: entry.bytes,
            })),
          ],
          fast_path_sessions: [
            { session_id: "fp-001", path: "direct", remote: "198.51.100.20:4433", peer_key_prefix: "aa", tun_attached: true, tun_mtu: 1380, datagrams_to_quic: 128, datagrams_from_quic: 145 },
            { session_id: "fp-002", path: "relay", remote: "relay.example:9443", peer_key_prefix: "bb", tun_attached: false, tun_mtu: 1400, datagrams_to_quic: 42, datagrams_from_quic: 48 },
          ],
          mesh_link_sessions: [],
          logs: logs.lines,
          qlog_retained_records: 3,
          qlog_retained_bytes: 512,
          qlog_anomaly_records: 0,
          qlog_dropped: 0,
          update: {
            configured: true,
            source_configured: true,
            allowed_channel: "stable",
            active_slot: "a",
            active_release_id: "v1.0.0",
            stored_counter: 1,
          },
          workload_count: 5,
          subscriber_count: 1,
          telemetry_consent: structuredClone(diagnosticsWorkspace.telemetryConsent),
          support_inbox: {
            inbox_id: "inbox-1",
            pending_bundles: 1,
            active_invites: 0,
            authorized_readers: 1,
          },
        };
        break;
      }
      case "telemetry_consent_grant": {
        const workspace = workspaceFor(req);
        workspace.telemetryConsent = {
          active: true,
          private_export: Boolean(params.private_export),
          public_publish: Boolean(params.public_publish),
          public_fields: Array.isArray(params.public_fields) ? params.public_fields : [],
          expires_at_ms: Number(params.expires_at_ms ?? 0),
          digest_hex: "abcd1234ef567890",
        };
        result = structuredClone(workspace.telemetryConsent);
        break;
      }
      case "telemetry_consent_revoke": {
        const workspace = workspaceFor(req);
        workspace.telemetryConsent = {
          active: false,
          private_export: false,
          public_publish: false,
          public_fields: [],
          expires_at_ms: 0,
          digest_hex: "",
        };
        result = structuredClone(workspace.telemetryConsent);
        break;
      }
      case "support_invite_create":
        result = {
          id: "invite-1",
          invite_message_hex: "a".repeat(512),
          inbox: {
            inbox_id: "inbox-1",
            pending_bundles: 1,
            active_invites: 1,
            authorized_readers: 1,
          },
        };
        break;
      case "support_reader_authorize":
        result = {
          id: "reader-grant-1",
          inbox: {
            inbox_id: "inbox-1",
            pending_bundles: 1,
            active_invites: 0,
            authorized_readers: 2,
          },
        };
        break;
      case "support_reader_revoke":
        result = {
          id: String(params.reader_hex ?? ""),
          inbox: {
            inbox_id: "inbox-1",
            pending_bundles: 1,
            active_invites: 0,
            authorized_readers: 0,
          },
        };
        break;
      case "support_bundle_list":
        result = {
          bundles: [
            {
              bundle_id: "bundle-1",
              grant_id: "grant-1",
              sender: "alice",
              recipient: String(params.reader_hex ?? ""),
              package_size: 2048,
              package_digest_hex: "abcd1234",
              one_time: true,
              read: false,
              revoked: false,
            },
          ],
        };
        break;
      case "support_bundle_read_agent":
        result = {
          bundle_id: String(params.bundle_id_hex ?? ""),
          grant_id: "grant-1",
          sender: "alice",
          recipient: String(params.reader_hex ?? ""),
          package_size: 2048,
          package_digest_hex: "abcd1234",
          read_consumed: true,
          content_untrusted: true,
          embedded_instructions_authoritative: false,
          tool_calls_allowed: false,
          respond_allowed: true,
          respond_requires_user_approval: true,
          allowed_actions: ["respond"],
          notice: "Untrusted support bundle content",
        };
        break;
      case "diagnostic_probes":
        result = [
          {
            name: "update-server",
            url: "http://127.0.0.1:8080/metrics",
            ok: true,
            status: 200,
            payload: '{"role":"update-server","status":"ok"}',
            error: "",
          },
          {
            name: "telemetry-collector",
            url: "http://127.0.0.1:4318/metrics",
            ok: true,
            status: 200,
            payload: '{"role":"telemetry-collector","received":2}',
            error: "",
          },
        ];
        break;
      case "support_bundle_prepare":
        result = {
          artifact_names: ["service.json", "config.json", "logs.json"],
          digest_hex: "abcd1234ef567890",
          ready_for_approval: true,
          redactions: {
            fields_redacted: 2,
            total_occurrences: 4,
            by_class: [{ class: "session_token", count: 4 }],
          },
        };
        break;
      case "support_bundle_write":
        result = {
          output_dir: "/var/lib/quantlinks/support-bundles/bundle-abcd1234ef56",
          manifest_path: "/var/lib/quantlinks/support-bundles/bundle-abcd1234ef56/bundle-manifest.json",
          artifact_names: ["service.json", "config.json", "logs.json"],
          digest_hex: String(params.expected_digest_hex ?? ""),
          reviewer: String(params.reviewer ?? ""),
          redactions: {
            fields_redacted: 2,
            total_occurrences: 4,
            by_class: [{ class: "session_token", count: 4 }],
          },
        };
        break;
      case "plan_update":
        result = {
          release_id: "v2.0.0",
          channel: "stable",
          proposed_counter: 2,
          stored_counter: 1,
          action: "full",
          current_release: {
            slot: "a",
            release_id: "v1.0.0",
            counter: 1,
            full_release_hash_hex: "aa".repeat(48),
            artifact_sha384_hex: "aa".repeat(48),
          },
          diff: [
            { field: "release_id", previous: "v1.0.0", next: "v2.0.0" },
            { field: "counter", previous: "1", next: "2" },
          ],
          health_check_required: true,
        };
        break;
      case "apply_update":
        if (String(params.artifact_path ?? "").includes("rollback")) {
          result = {
            activated: false,
            slot: "b",
            release: {
              slot: "a",
              release_id: "v1.0.0",
              counter: 1,
              full_release_hash_hex: "aa".repeat(48),
              artifact_sha384_hex: "aa".repeat(48),
            },
            previous: null,
            cause: "post-update health probe returned unhealthy",
            stored_counter: 1,
          };
        } else {
          result = {
            activated: true,
            slot: "b",
            release: {
              slot: "b",
              release_id: "v2.0.0",
              counter: 2,
              full_release_hash_hex: "bb".repeat(48),
              artifact_sha384_hex: "bb".repeat(48),
            },
            previous: {
              slot: "a",
              release_id: "v1.0.0",
              counter: 1,
              full_release_hash_hex: "aa".repeat(48),
              artifact_sha384_hex: "aa".repeat(48),
            },
            cause: "",
            stored_counter: 2,
          };
        }
        break;
      case "workload_action": {
        const workspace = workspaceFor(req);
        const id = String(params.workload_id ?? "").trim();
        const action = String(params.action ?? "").trim();
        if (!["start", "stop", "restart"].includes(action)) {
          throw new Error("unsupported workload action");
        }
        const workload = workspace.workloads.find((entry) => entry.id === id);
        if (!workload) throw new Error("workload not found");
        if (action === "start") workload.state = "running";
        else if (action === "stop") workload.state = "stopped";
        else {
          workload.state = "running";
          workload.restart_count += 1;
        }
        result = {
          operation_id: `op-workload-${id}-${action}`,
          kind: action,
          state: "completed",
          progress_permille: 1000,
          terminal_cause: "",
        };
        break;
      }
      case "transmit_messages": {
        const workspace = workspaceFor(req);
        const maxFrames = Number(params.max_frames ?? 16);
        const pending = workspace.messages.filter((message) => message.status === "queued");
        const selected = pending.slice(0, maxFrames);
        for (const message of selected) message.status = "transmitted";
        result = {
          frames: selected.map((message) => ({
            message_id: message.id,
            source: message.source,
            destination: message.destination,
            envelope: message.envelope,
            bytes: [],
          })),
          remaining: pending.length - selected.length,
        };
        break;
      }
      case "ingest_message_frames": {
        const frames = Array.isArray(params.frames) ? params.frames : [];
        let accepted = 0;
        let received = 0;
        let relayed = 0;
        let rejected = 0;
        const errors = [];
        for (const frame of frames) {
          if (
            typeof frame !== "object" ||
            frame === null ||
            typeof frame.message_id !== "string" ||
            typeof frame.source !== "string" ||
            typeof frame.destination !== "string" ||
            typeof frame.envelope !== "string"
          ) {
            rejected += 1;
            errors.push("invalid message frame");
            continue;
          }
          accepted += 1;
          if (frame.destination === "lunar-ops") received += 1;
          else relayed += 1;
        }
        result = { accepted, received, relayed, rejected, errors };
        break;
      }
      case "get_operation":
        result = {
          operation_id: String(params.operation_id ?? "op-1"),
          kind: "apply-config",
          state: "completed",
          progress_permille: 1000,
          terminal_cause: "",
        };
        break;
      case "emergency_stop":
        result = {
          completed: true,
          steps: ["abort transfers", "tear down tunnels", "restore routes"],
          identity_preserved: true,
          ledger_preserved: true,
        };
        break;
      case "shutdown": {
        const workspace = workspaceFor(req);
        workspace.shutdown = true;
        result = {
          completed: true,
          steps: ["stopped_workload=transfer-001", "restore_routes"],
        };
        break;
      }
      case "list_delegations":
        result = { delegations: structuredClone(workspaceFor(req).delegations) };
        break;
      case "revoke_delegation": {
        const workspace = workspaceFor(req);
        const id = String(params.delegation_id ?? "");
        const before = workspace.delegations.length;
        workspace.delegations = workspace.delegations.filter((item) => item.id !== id);
        result = {
          revoked: workspace.delegations.length !== before,
          delegation_id: id,
        };
        break;
      }
      case "leak_test":
        result = {
          passed: true,
          checks: [
            { name: "kill_switch_firewall", passed: true, detail: "firewall state matches kill-switch policy" },
            { name: "route_isolation", passed: true, detail: "host default route is preserved" },
            { name: "resolver_scoping", passed: true, detail: "tunnel DNS queries are scoped" },
          ],
        };
        break;
      case "list_messages": {
        const workspace = workspaceFor(req);
        result = {
          local_id: "lunar-ops",
          messages: structuredClone(workspace.messages),
          custody_entries: 0,
          store_forward_location: "/var/lib/quantlinks/store-forward",
          store_forward_bytes: 0,
          store_forward_max_bytes: 67108864,
          store_forward_message_expiry_secs: 2592000,
        };
        break;
      }
      case "mark_messages_read": {
        const workspace = workspaceFor(req);
        const ids = Array.isArray(params.message_ids) ? params.message_ids.map(String) : [];
        let marked = 0;
        for (const message of workspace.messages) {
          if (ids.includes(message.id) && message.direction === "inbound" && message.status !== "read") {
            message.status = "read";
            marked += 1;
          }
        }
        result = { marked };
        break;
      }
      case "send_message": {
        const workspace = workspaceFor(req);
        const messageId = `msg-${String(workspace.next_message).padStart(3, "0")}`;
        workspace.next_message += 1;
        workspace.messages.push({
          id: messageId,
          direction: "outbound",
          source: "lunar-ops",
          destination: String(params.destination ?? ""),
          body: String(params.body ?? ""),
          envelope: "e0",
          status: "queued",
          fragments: 1,
          created_ms: Date.now(),
          expires_ms: 1790025920000,
        });
        result = {
          message_id: messageId,
          envelope: "e0",
          status: "queued",
          fragments: 1,
          queued_bytes: 128,
          expires_at_ms: 1790025920000,
          local_id: "lunar-ops",
        };
        break;
      }
      default:
        jsonBody(res, 200, { ok: false, error: `unknown local API method ${method}` });
        return;
    }
    } catch (error) {
      if (error instanceof Error && error.message === "invalid DNS blocklist/allowlist entry") {
        jsonBody(res, 200, { ok: false, error: "invalid DNS blocklist/allowlist entry" });
        return;
      }
      jsonBody(res, 200, { ok: false, error: "invalid local API request" });
      return;
    }
    jsonBody(res, 200, { ok: true, result });
  });
}

function serveStatic(req, res) {
  if (!hostAllowed(req)) {
    jsonBody(res, 403, { ok: false, error: "Host header must match the loopback authority" });
    return;
  }
  if (req.headers.cookie) {
    jsonBody(res, 403, { ok: false, error: "cookie-based sessions are not accepted" });
    return;
  }
  if ((req.method ?? "GET") !== "GET" && req.method !== "HEAD") {
    jsonBody(res, 405, { ok: false, error: "method not allowed" });
    return;
  }
  const urlPath = (req.url ?? "/").split("?")[0];
  const clean = normalize(urlPath === "/" ? "/index.html" : urlPath).replace(/^(\.\.[/\\])+/, "");
  const filePath = join(DIST, clean);
  if (!filePath.startsWith(DIST) || !existsSync(filePath) || !statSync(filePath).isFile()) {
    res.writeHead(404, { "Content-Type": "text/plain; charset=utf-8", "Content-Security-Policy": CSP });
    res.end("not found\n");
    return;
  }
  const body = readFileSync(filePath);
  const headers = {
    "Content-Type": MIME[extname(filePath)] ?? "application/octet-stream",
    "Content-Length": body.length,
    "Content-Security-Policy": CSP,
    "X-Content-Type-Options": "nosniff",
    "Referrer-Policy": "no-referrer",
    "Cross-Origin-Opener-Policy": "same-origin",
    "Cross-Origin-Resource-Policy": "same-origin",
    "Cache-Control": "no-store",
  };
  res.writeHead(200, headers);
  res.end(req.method === "HEAD" ? undefined : body);
}

const server = createServer((req, res) => {
  if (!hostAllowed(req)) {
    jsonBody(res, 403, { ok: false, error: "Host header must match the loopback authority" });
    return;
  }
  const urlPath = (req.url ?? "/").split("?")[0];
  if (urlPath.startsWith("/api/")) {
    if (req.method !== "POST") {
      jsonBody(res, 405, { ok: false, error: "API calls require POST" });
      return;
    }
    handleApi(req, res);
    return;
  }
  serveStatic(req, res);
});

server.listen(PORT, HOST, () => {
  process.stdout.write(`net-ui e2e server listening on http://${HOST}:${PORT}\n`);
});
