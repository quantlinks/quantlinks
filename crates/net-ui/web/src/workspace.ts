// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import type { WorkspaceContactRecord, WorkspaceProfileRecord } from "./api";

export interface ContactServiceDescriptor {
  id: string;
  kind: string;
  label: string;
  locator: string;
  publishedAtMs: number;
  expiresAtMs: number;
  ownerDid: string;
  sequence: number;
}

export interface Contact {
  peer: string;
  petname: string;
  claimedName: string;
  note: string;
  verified: boolean;
  blocked: boolean;
  createdAtMs: number;
  services: ContactServiceDescriptor[];
  endpoint: string;
}

export interface SavedProfile {
  name: string;
  description: string;
  toml: string;
  updatedAtMs: number;
}

export interface ParsedContactLink {
  peer: string;
  claimedName: string;
  endpoint: string;
}

export const CONTACTS_STORAGE_KEY = "quantlinks.ui.contacts.v1";
export const PROFILES_STORAGE_KEY = "quantlinks.ui.profiles.v1";
export const ONBOARDING_STORAGE_KEY = "quantlinks.ui.setup.dismissed.v1";
export const SETUP_GUIDE_HIDDEN_KEY = "quantlinks.ui.setup.guide.hidden.v1";
export const CONTACT_ENDPOINTS_STORAGE_KEY = "quantlinks.ui.contact-endpoints.v1";
export const MESH_ENDPOINT_PATTERN = /^[0-9a-f]{32}$/;

export const MAX_CONTACTS = 4096;
export const MAX_CONTACT_SERVICES = 16;
const SERVICE_KINDS = new Set([
  "chat",
  "file-transfer",
  "site",
  "media",
  "vpn",
  "plugin",
  "gateway",
  "other",
]);
export const MAX_PROFILES = 32;
export const MAX_PROFILE_TOML_BYTES = 16_384;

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
    // Local storage can be unavailable in hardened or private contexts.
  }
}

function isControlCode(code: number): boolean {
  return code < 0x20 || code === 0x7f;
}

function hasControlCharacters(value: string): boolean {
  for (let index = 0; index < value.length; index += 1) {
    if (isControlCode(value.charCodeAt(index))) return true;
  }
  return false;
}

function stripControlCharacters(value: string): string {
  let out = "";
  for (let index = 0; index < value.length; index += 1) {
    const code = value.charCodeAt(index);
    if (!isControlCode(code)) out += value.charAt(index);
  }
  return out;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

export function validatePeerIdentifier(raw: string): string {
  const peer = raw.trim();
  if (peer.length < 1 || peer.length > 4096) {
    throw new Error("validation-peer-length");
  }
  if (hasControlCharacters(peer) || /\s/.test(peer)) {
    throw new Error("validation-peer-chars");
  }
  return peer;
}

export function validateContactName(raw: string, required: boolean): string {
  const name = raw.replace(/\s+/g, " ").trim();
  if (required && name.length === 0) {
    throw new Error("validation-contact-name-required");
  }
  if (name.length > 64 || hasControlCharacters(name)) {
    throw new Error("validation-contact-name-length");
  }
  return name;
}

export function validateProfileName(raw: string): string {
  const name = raw.replace(/\s+/g, " ").trim();
  if (name.length < 1 || name.length > 48 || hasControlCharacters(name)) {
    throw new Error("validation-profile-name");
  }
  return name;
}

export function validateProfileDescription(raw: string): string {
  const description = raw.replace(/\s+/g, " ").trim();
  if (description.length > 160 || hasControlCharacters(description)) {
    throw new Error("validation-profile-description");
  }
  return description;
}

function decodeTomlUnicodeEscape(raw: string, start: number, digits: number): { value: string; next: number } | null {
  const hex = raw.slice(start, start + digits);
  if (hex.length !== digits || !/^[0-9a-fA-F]+$/.test(hex)) return null;
  const codePoint = Number.parseInt(hex, 16);
  if (!Number.isFinite(codePoint) || codePoint > 0x10ffff || (codePoint >= 0xd800 && codePoint <= 0xdfff)) {
    return null;
  }
  return { value: String.fromCodePoint(codePoint), next: start + digits };
}

function normalizeTomlKey(raw: string): string | null {
  const parts: string[] = [];
  let current = "";
  let quote: string | null = null;
  for (let index = 0; index < raw.length; index += 1) {
    const ch = raw.charAt(index);
    if (quote !== null) {
      if (ch === quote) {
        quote = null;
      } else if (ch === "\\" && quote === '"') {
        index += 1;
        if (index >= raw.length) return null;
        const escape = raw.charAt(index);
        let decoded = "";
        if (escape === "b") decoded = "\b";
        else if (escape === "t") decoded = "\t";
        else if (escape === "n") decoded = "\n";
        else if (escape === "f") decoded = "\f";
        else if (escape === "r") decoded = "\r";
        else if (escape === '"') decoded = '"';
        else if (escape === "\\") decoded = "\\";
        else if (escape === "u" || escape === "U") {
          const parsed = decodeTomlUnicodeEscape(raw, index + 1, escape === "u" ? 4 : 8);
          if (parsed === null) return null;
          decoded = parsed.value;
          index = parsed.next - 1;
        } else {
          return null;
        }
        if (hasControlCharacters(decoded)) return null;
        current += decoded;
      } else {
        if (hasControlCharacters(ch)) return null;
        current += ch;
      }
      continue;
    }
    if (ch === '"' || ch === "'") {
      quote = ch;
    } else if (ch === ".") {
      if (current.length === 0) return null;
      parts.push(current);
      current = "";
    } else if (/\s/.test(ch)) {
      continue;
    } else if (hasControlCharacters(ch)) {
      return null;
    } else {
      current += ch;
    }
  }
  if (quote !== null || current.length === 0) return null;
  parts.push(current);
  return parts.join(".").toLowerCase();
}

export function validateProfileToml(raw: string): string {
  const toml = raw.trim();
  if (toml.length === 0) {
    throw new Error("validation-profile-toml-empty");
  }
  if (new TextEncoder().encode(toml).length > MAX_PROFILE_TOML_BYTES) {
    throw new Error("validation-profile-toml-size");
  }
  if (hasControlCharacters(toml.replace(/[\n\r\t]/g, ""))) {
    throw new Error("validation-profile-toml-control");
  }
  let section = "";
  for (const rawLine of toml.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (line.length === 0 || line.startsWith("#")) continue;
    const header = /^\[([^\]]+)\]$/.exec(line);
    if (header) {
      const inner = (header[1] ?? "").replace(/^\[(.*)\]$/, "$1");
      const normalized = normalizeTomlKey(inner);
      if (normalized === null) {
        throw new Error("validation-profile-toml-section");
      }
      section = normalized;
      if (section === "secrets" || section.startsWith("secrets.")) {
        throw new Error("validation-profile-toml-secrets");
      }
      continue;
    }
    const equals = line.indexOf("=");
    if (equals < 0) {
      throw new Error("validation-profile-toml-unsupported");
    }
    const key = normalizeTomlKey(line.slice(0, equals).trim());
    if (key === null) {
      throw new Error("validation-profile-toml-key");
    }
    const fullKey = section.length > 0 ? `${section}.${key}` : key;
    if (
      fullKey === "secrets" ||
      fullKey.startsWith("secrets.") ||
      fullKey === "node.role" ||
      fullKey === "role"
    ) {
      throw new Error("validation-profile-toml-role");
    }
    if (rawLine.length > 1024) {
      throw new Error("validation-profile-toml-line");
    }
  }
  return toml;
}

export function parseContactLink(input: string): ParsedContactLink {
  const trimmed = input.trim();
  if (trimmed.length === 0) {
    throw new Error("validation-contact-link-empty");
  }
  if (trimmed.toLowerCase().startsWith("p2p://")) {
    let url: URL;
    try {
      url = new URL(trimmed);
    } catch {
      throw new Error("validation-contact-link-malformed");
    }
    if (url.hostname.toLowerCase() !== "contact") {
      throw new Error("validation-contact-link");
    }
    const peer = url.searchParams.get("peer") ?? url.searchParams.get("did") ?? "";
    const claimedName = url.searchParams.get("name") ?? "";
    const rawEndpoint = (url.searchParams.get("endpoint") ?? "").trim().toLowerCase();
    if (rawEndpoint.length > 0 && !MESH_ENDPOINT_PATTERN.test(rawEndpoint)) {
      throw new Error("validation-contact-endpoint");
    }
    return {
      peer: validatePeerIdentifier(peer),
      claimedName: validateContactName(claimedName, false),
      endpoint: rawEndpoint,
    };
  }
  if (/^[a-z][a-z0-9+.-]*:\/\//i.test(trimmed)) {
    throw new Error("validation-contact-link");
  }
  return { peer: validatePeerIdentifier(trimmed), claimedName: "", endpoint: "" };
}

export function buildContactLink(peer: string, displayName: string, endpoint = ""): string | null {
  let validatedPeer: string;
  try {
    validatedPeer = validatePeerIdentifier(peer);
  } catch {
    return null;
  }
  const params = new URLSearchParams();
  params.set("peer", validatedPeer);
  const name = displayName.replace(/\s+/g, " ").trim();
  if (name.length > 0 && name.length <= 64 && !hasControlCharacters(name)) {
    params.set("name", name);
  }
  const normalizedEndpoint = endpoint.trim().toLowerCase();
  if (MESH_ENDPOINT_PATTERN.test(normalizedEndpoint)) {
    params.set("endpoint", normalizedEndpoint);
  }
  return `p2p://contact?${params.toString()}`;
}

export function loadContactEndpoints(): Record<string, string> {
  const raw = readStorage(CONTACT_ENDPOINTS_STORAGE_KEY);
  if (!raw) return {};
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!isRecord(parsed)) return {};
    const out: Record<string, string> = {};
    let count = 0;
    for (const [peer, endpoint] of Object.entries(parsed)) {
      if (count >= 4096) break;
      if (typeof endpoint !== "string") continue;
      const normalized = endpoint.trim().toLowerCase();
      if (!MESH_ENDPOINT_PATTERN.test(normalized)) continue;
      let validPeer: string;
      try {
        validPeer = validatePeerIdentifier(peer);
      } catch {
        continue;
      }
      out[validPeer] = normalized;
      count += 1;
    }
    return out;
  } catch {
    return {};
  }
}

export function saveContactEndpoint(peer: string, endpoint: string, existing: Record<string, string>): Record<string, string> {
  const normalized = endpoint.trim().toLowerCase();
  if (!MESH_ENDPOINT_PATTERN.test(normalized)) return existing;
  const next = { ...existing, [peer]: normalized };
  try {
    window.localStorage.setItem(CONTACT_ENDPOINTS_STORAGE_KEY, JSON.stringify(next));
  } catch {
    // Storage can be unavailable; the endpoint remains usable for this session.
  }
  return next;
}

export function removeContactEndpoint(peer: string, existing: Record<string, string>): Record<string, string> {
  if (!(peer in existing)) return existing;
  const next = { ...existing };
  delete next[peer];
  try {
    window.localStorage.setItem(CONTACT_ENDPOINTS_STORAGE_KEY, JSON.stringify(next));
  } catch {
    // Storage can be unavailable; the removal still applies this session.
  }
  return next;
}

function cleanServiceText(value: unknown, maxBytes: number): string {
  if (typeof value !== "string") return "";
  const cleaned = stripControlCharacters(value).trim();
  if (cleaned.length === 0 || new TextEncoder().encode(cleaned).length > maxBytes) return "";
  return cleaned;
}

function serviceFromRecord(value: unknown): ContactServiceDescriptor | null {
  if (!isRecord(value)) return null;
  const id = cleanServiceText(value["id"], 64);
  const kindRaw = cleanServiceText(value["kind"], 32);
  const label = cleanServiceText(value["label"], 64);
  const locator = cleanServiceText(value["locator"], 256);
  const ownerDid = cleanServiceText(value["owner_did"], 4096);
  if (id.length === 0 || label.length === 0 || locator.length === 0 || ownerDid.length === 0) {
    return null;
  }
  const kind = SERVICE_KINDS.has(kindRaw) ? kindRaw : "other";
  const published =
    typeof value["published_at_ms"] === "number" && Number.isFinite(value["published_at_ms"])
      ? value["published_at_ms"]
      : 0;
  const expires =
    typeof value["expires_at_ms"] === "number" && Number.isFinite(value["expires_at_ms"])
      ? value["expires_at_ms"]
      : 0;
  const sequence =
    typeof value["sequence"] === "number" && Number.isFinite(value["sequence"])
      ? value["sequence"]
      : 0;
  return {
    id,
    kind,
    label,
    locator,
    publishedAtMs: published,
    expiresAtMs: expires,
    ownerDid,
    sequence,
  };
}

function servicesFromValue(value: unknown): ContactServiceDescriptor[] {
  if (!Array.isArray(value)) return [];
  const services: ContactServiceDescriptor[] = [];
  for (const item of value.slice(0, MAX_CONTACT_SERVICES)) {
    const service = serviceFromRecord(item);
    if (!service) continue;
    if (services.some((entry) => entry.id === service.id)) continue;
    services.push(service);
  }
  return services;
}

export function contactFromRecord(record: WorkspaceContactRecord): Contact | null {
  let peer: string;
  try {
    peer = validatePeerIdentifier(record.peer);
  } catch {
    return null;
  }
  let petname = "";
  try {
    petname = validateContactName(record.petname, false);
  } catch {
    petname = "";
  }
  let claimedName = "";
  try {
    claimedName = validateContactName(record.claimed_name, false);
  } catch {
    claimedName = "";
  }
  const note =
    typeof record.note === "string" && record.note.length <= 256
      ? stripControlCharacters(record.note)
      : "";
  return {
    peer,
    petname: petname || claimedName || peer.slice(0, 16),
    claimedName,
    note,
    verified: record.verified,
    blocked: record.blocked,
    createdAtMs:
      typeof record.created_at_ms === "number" && Number.isFinite(record.created_at_ms)
        ? record.created_at_ms
        : Date.now(),
    services: servicesFromValue(record.services),
    endpoint:
      typeof record.endpoint === "string" && /^[0-9a-f]{32}$/i.test(record.endpoint.trim())
        ? record.endpoint.trim().toLowerCase()
        : "",
  };
}

export function contactsFromRecords(records: WorkspaceContactRecord[]): Contact[] {
  const contacts: Contact[] = [];
  for (const record of records.slice(0, MAX_CONTACTS)) {
    const contact = contactFromRecord(record);
    if (!contact) continue;
    if (contacts.some((entry) => entry.peer === contact.peer)) continue;
    contacts.push(contact);
  }
  return contacts;
}

export function profileFromRecord(record: WorkspaceProfileRecord): SavedProfile | null {
  let name: string;
  let description: string;
  let toml: string;
  try {
    name = validateProfileName(record.name);
    description = validateProfileDescription(record.description);
    toml = validateProfileToml(record.toml);
  } catch {
    return null;
  }
  return {
    name,
    description,
    toml,
    updatedAtMs:
      typeof record.updated_at_ms === "number" && Number.isFinite(record.updated_at_ms)
        ? record.updated_at_ms
        : Date.now(),
  };
}

export function profilesFromRecords(records: WorkspaceProfileRecord[]): SavedProfile[] {
  const profiles: SavedProfile[] = [];
  for (const record of records.slice(0, MAX_PROFILES)) {
    const profile = profileFromRecord(record);
    if (!profile) continue;
    if (profiles.some((entry) => entry.name === profile.name)) continue;
    profiles.push(profile);
  }
  return profiles;
}

export function workspaceIdempotencyKey(prefix: string): string {
  const random =
    typeof globalThis.crypto.randomUUID === "function"
      ? globalThis.crypto.randomUUID()
      : `${Date.now()}-${Math.floor(Math.random() * 1_000_000)}`;
  return `ui-${prefix}-${random}`;
}

export function loadContacts(): Contact[] {
  const raw = readStorage(CONTACTS_STORAGE_KEY);
  if (!raw) return [];
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const contacts: Contact[] = [];
    for (const item of parsed.slice(0, MAX_CONTACTS)) {
      if (!isRecord(item)) continue;
      const record = item;
      if (typeof record["peer"] !== "string") continue;
      let peer: string;
      try {
        peer = validatePeerIdentifier(record["peer"]);
      } catch {
        continue;
      }
      let petname = "";
      try {
        petname = validateContactName(
          typeof record["petname"] === "string" ? record["petname"] : "",
          false,
        );
      } catch {
        petname = "";
      }
      let claimedName = "";
      try {
        claimedName = validateContactName(
          typeof record["claimedName"] === "string" ? record["claimedName"] : "",
          false,
        );
      } catch {
        claimedName = "";
      }
      const note =
        typeof record["note"] === "string" && record["note"].length <= 256
          ? stripControlCharacters(record["note"])
          : "";
      if (contacts.some((contact) => contact.peer === peer)) continue;
      contacts.push({
        peer,
        petname: petname || claimedName || peer.slice(0, 16),
        claimedName,
        note,
        verified: record["verified"] === true,
        blocked: record["blocked"] === true,
        createdAtMs:
          typeof record["createdAtMs"] === "number" && Number.isFinite(record["createdAtMs"])
            ? record["createdAtMs"]
            : Date.now(),
        services: servicesFromValue(record["services"]),
        endpoint:
          typeof record["endpoint"] === "string" && /^[0-9a-f]{32}$/i.test(record["endpoint"].trim())
            ? record["endpoint"].trim().toLowerCase()
            : "",
      });
    }
    return contacts;
  } catch {
    return [];
  }
}

export function saveContacts(contacts: Contact[]): void {
  writeStorage(CONTACTS_STORAGE_KEY, JSON.stringify(contacts.slice(0, MAX_CONTACTS)));
}

export function loadProfiles(): SavedProfile[] {
  const raw = readStorage(PROFILES_STORAGE_KEY);
  if (!raw) return [];
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const profiles: SavedProfile[] = [];
    for (const item of parsed.slice(0, MAX_PROFILES)) {
      if (!isRecord(item)) continue;
      const record = item;
      let name: string;
      let description: string;
      let toml: string;
      try {
        name = validateProfileName(typeof record["name"] === "string" ? record["name"] : "");
        description = validateProfileDescription(
          typeof record["description"] === "string" ? record["description"] : "",
        );
        toml = validateProfileToml(typeof record["toml"] === "string" ? record["toml"] : "");
      } catch {
        continue;
      }
      if (profiles.some((profile) => profile.name === name)) continue;
      profiles.push({
        name,
        description,
        toml,
        updatedAtMs:
          typeof record["updatedAtMs"] === "number" && Number.isFinite(record["updatedAtMs"])
            ? record["updatedAtMs"]
            : Date.now(),
      });
    }
    return profiles;
  } catch {
    return [];
  }
}

export function saveProfiles(profiles: SavedProfile[]): void {
  writeStorage(PROFILES_STORAGE_KEY, JSON.stringify(profiles.slice(0, MAX_PROFILES)));
}

export function loadSetupDismissed(): boolean {
  return readStorage(ONBOARDING_STORAGE_KEY) === "true";
}

export function saveSetupDismissed(dismissed: boolean): void {
  writeStorage(ONBOARDING_STORAGE_KEY, dismissed ? "true" : "false");
}

export function loadSetupGuideHidden(): boolean {
  return readStorage(SETUP_GUIDE_HIDDEN_KEY) === "true";
}

export function saveSetupGuideHidden(hidden: boolean): void {
  writeStorage(SETUP_GUIDE_HIDDEN_KEY, hidden ? "true" : "false");
}

export function contactLabel(contacts: Contact[], peer: string): string {
  const contact = contacts.find((entry) => entry.peer === peer);
  if (!contact) return peer;
  return contact.petname || contact.claimedName || peer.slice(0, 16);
}

/**
 * Derives a human-comparable safety number from two peer identifiers.
 *
 * Identifiers are canonicalized by sorting so both peers see the same value.
 * The number is a local verification aid only; marking a contact verified does
 * not alter cryptographic trust or capability authorization.
 */
function formatSafetyNumber(bytes: Uint8Array): string {
  const groups: string[] = [];
  for (let index = 0; index < 12; index += 1) {
    const offset = index * 4;
    const value =
      ((bytes[offset] ?? 0) * 0x1000000 +
        ((bytes[offset + 1] ?? 0) << 16) +
        ((bytes[offset + 2] ?? 0) << 8) +
        (bytes[offset + 3] ?? 0)) %
      100000;
    groups.push(String(value).padStart(5, "0"));
  }
  return groups.join(" ");
}

export async function computeSafetyNumber(peerA: string, peerB: string): Promise<string> {
  const sorted = [peerA.trim(), peerB.trim()].sort();
  const a = sorted[0] ?? "";
  const b = sorted[1] ?? "";
  const material = new TextEncoder().encode(
    `quantlinks.contact.safety-number.v1\n${a.length}:${a}\n${b.length}:${b}\n`,
  );
  const digest = await globalThis.crypto.subtle.digest("SHA-512", material);
  return formatSafetyNumber(new Uint8Array(digest));
}

/**
 * Derives a per-identity safety number so each side can view and compare their
 * own number with the number shown on the other side's contact card.
 *
 * Prefer the identity-derived mesh endpoint when known so display-name
 * collisions cannot produce the same safety number for different nodes.
 */
export async function computeIdentitySafetyNumber(identifier: string): Promise<string> {
  const normalized = identifier.trim();
  const material = new TextEncoder().encode(
    `quantlinks.identity.safety-number.v1\n${normalized.length}:${normalized}\n`,
  );
  const digest = await globalThis.crypto.subtle.digest("SHA-512", material);
  return formatSafetyNumber(new Uint8Array(digest));
}

export function shortPeerIdentifier(peer: string): string {
  if (peer.length <= 28) return peer;
  return `${peer.slice(0, 14)}…${peer.slice(-10)}`;
}
