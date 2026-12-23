import type { WorkspaceContactRecord, WorkspaceProfileRecord } from "./api";

export interface Contact {
  peer: string;
  petname: string;
  claimedName: string;
  note: string;
  verified: boolean;
  blocked: boolean;
  createdAtMs: number;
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
}

export const CONTACTS_STORAGE_KEY = "quantlinks.ui.contacts.v1";
export const PROFILES_STORAGE_KEY = "quantlinks.ui.profiles.v1";
export const ONBOARDING_STORAGE_KEY = "quantlinks.ui.setup.dismissed.v1";

export const MAX_CONTACTS = 4096;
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
    throw new Error("Contact identifier must be between 1 and 4096 characters.");
  }
  if (hasControlCharacters(peer) || /\s/.test(peer)) {
    throw new Error("Contact identifier must not contain control characters or whitespace.");
  }
  return peer;
}

export function validateContactName(raw: string, required: boolean): string {
  const name = raw.replace(/\s+/g, " ").trim();
  if (required && name.length === 0) {
    throw new Error("Contact name is required.");
  }
  if (name.length > 64 || hasControlCharacters(name)) {
    throw new Error("Contact name must be at most 64 printable characters.");
  }
  return name;
}

export function validateProfileName(raw: string): string {
  const name = raw.replace(/\s+/g, " ").trim();
  if (name.length < 1 || name.length > 48 || hasControlCharacters(name)) {
    throw new Error("Profile name must be between 1 and 48 printable characters.");
  }
  return name;
}

export function validateProfileDescription(raw: string): string {
  const description = raw.replace(/\s+/g, " ").trim();
  if (description.length > 160 || hasControlCharacters(description)) {
    throw new Error("Profile description must be at most 160 printable characters.");
  }
  return description;
}

export function validateProfileToml(raw: string): string {
  const toml = raw.trim();
  if (toml.length === 0) {
    throw new Error("Profile TOML must be non-empty.");
  }
  if (new TextEncoder().encode(toml).length > MAX_PROFILE_TOML_BYTES) {
    throw new Error("Profile TOML is too large.");
  }
  if (hasControlCharacters(toml.replace(/[\n\r\t]/g, ""))) {
    throw new Error("Profile TOML must not contain control characters.");
  }
  let section = "";
  for (const rawLine of toml.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (line.length === 0 || line.startsWith("#")) continue;
    const header = /^\[([^\]]+)\]$/.exec(line);
    if (header) {
      section = (header[1] ?? "").trim().toLowerCase();
      if (section === "secrets" || section.startsWith("secrets.")) {
        throw new Error("Profiles cannot contain secrets.");
      }
      continue;
    }
    const assignment = /^([A-Za-z0-9_.-]+)\s*=/.exec(line);
    if (!assignment) {
      throw new Error("Profile TOML contains an unsupported line.");
    }
    const key = (assignment[1] ?? "").toLowerCase();
    const fullKey = section.length > 0 ? `${section}.${key}` : key;
    if (
      fullKey === "secrets" ||
      fullKey.startsWith("secrets.") ||
      fullKey === "node.role" ||
      fullKey === "role"
    ) {
      throw new Error("Profiles cannot change the node role or contain secrets.");
    }
    if (rawLine.length > 1024) {
      throw new Error("Profile TOML line is too long.");
    }
  }
  return toml;
}

export function parseContactLink(input: string): ParsedContactLink {
  const trimmed = input.trim();
  if (trimmed.length === 0) {
    throw new Error("Paste a contact link or peer identifier.");
  }
  if (trimmed.toLowerCase().startsWith("p2p://")) {
    let url: URL;
    try {
      url = new URL(trimmed);
    } catch {
      throw new Error("Contact link is malformed.");
    }
    if (url.hostname.toLowerCase() !== "contact") {
      throw new Error("Link is not a p2p contact link.");
    }
    const peer = url.searchParams.get("peer") ?? url.searchParams.get("did") ?? "";
    const claimedName = url.searchParams.get("name") ?? "";
    return {
      peer: validatePeerIdentifier(peer),
      claimedName: validateContactName(claimedName, false),
    };
  }
  if (/^[a-z][a-z0-9+.-]*:\/\//i.test(trimmed)) {
    throw new Error("Link is not a p2p contact link.");
  }
  return { peer: validatePeerIdentifier(trimmed), claimedName: "" };
}

export function buildContactLink(peer: string, displayName: string): string | null {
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
  return `p2p://contact?${params.toString()}`;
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
export async function computeSafetyNumber(peerA: string, peerB: string): Promise<string> {
  const sorted = [peerA.trim(), peerB.trim()].sort();
  const a = sorted[0] ?? "";
  const b = sorted[1] ?? "";
  const material = new TextEncoder().encode(
    `quantlinks.contact.safety-number.v1\n${a.length}:${a}\n${b.length}:${b}\n`,
  );
  const digest = await globalThis.crypto.subtle.digest("SHA-512", material);
  const bytes = new Uint8Array(digest);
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

export function shortPeerIdentifier(peer: string): string {
  if (peer.length <= 28) return peer;
  return `${peer.slice(0, 14)}…${peer.slice(-10)}`;
}
