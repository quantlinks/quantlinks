// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { CONFIG_SCHEMA } from "../.generated/content";

export type SettingKind = "boolean" | "select" | "number" | "string" | "list" | "readonly";

export interface SettingField {
  key: string;
  section: string;
  name: string;
  kind: SettingKind;
  description: string;
  defaultValue: string;
  options: string[];
  nullable: boolean;
  constraints: string[];
  minimum?: number | undefined;
  maximum?: number | undefined;
  minItems?: number | undefined;
  uniqueItems?: boolean | undefined;
}

interface SchemaNode {
  $ref?: string;
  type?: string | string[];
  description?: string;
  default?: unknown;
  oneOf?: SchemaNode[];
  anyOf?: SchemaNode[];
  const?: string | number | boolean;
  enum?: unknown[];
  minimum?: number;
  maximum?: number;
  minLength?: number;
  maxLength?: number;
  pattern?: string;
  minItems?: number;
  uniqueItems?: boolean;
  items?: SchemaNode;
  properties?: Record<string, SchemaNode>;
}

interface SchemaDocument extends SchemaNode {
  $defs?: Record<string, SchemaNode>;
}

const SETTING_ORDER = [
  "node",
  "network",
  "crypto",
  "routing",
  "vpn",
  "media",
  "plugins",
  "resilience",
  "radio",
  "messaging",
  "contribution",
  "store_forward",
  "secrets",
];

function isSchemaDocument(value: unknown): value is SchemaDocument {
  return typeof value === "object" && value !== null;
}

function schemaDocument(): SchemaDocument {
  if (!isSchemaDocument(CONFIG_SCHEMA)) {
    throw new Error("embedded config schema is invalid");
  }
  return CONFIG_SCHEMA;
}

function resolveNode(node: SchemaNode, root: SchemaDocument): SchemaNode {
  let current = node;
  for (let depth = 0; depth < 4; depth += 1) {
    const reference = current.$ref;
    if (!reference || !reference.startsWith("#/$defs/")) break;
    const name = reference.slice("#/$defs/".length);
    const target = root.$defs?.[name];
    if (!target) break;
    current = target;
  }
  return current;
}

function nodeTypes(node: SchemaNode): string[] {
  if (typeof node.type === "string") return [node.type];
  if (Array.isArray(node.type)) return node.type.filter((value): value is string => typeof value === "string");
  if (Array.isArray(node.anyOf)) {
    return node.anyOf.flatMap((variant) => nodeTypes(variant));
  }
  if (Array.isArray(node.oneOf)) {
    return node.oneOf.flatMap((variant) => nodeTypes(variant));
  }
  return [];
}

function stripNullBranch(node: SchemaNode, root: SchemaDocument): { node: SchemaNode; nullable: boolean } {
  const variants = node.anyOf ?? node.oneOf;
  if (Array.isArray(variants)) {
    const nonNull = variants.filter((variant) => {
      const types = nodeTypes(variant);
      return !(types.length === 1 && types[0] === "null");
    });
    if (nonNull.length >= 1 && nonNull[0]) {
      return { node: resolveNode(nonNull[0], root), nullable: true };
    }
  }
  return { node: resolveNode(node, root), nullable: false };
}

function enumOptions(node: SchemaNode, root: SchemaDocument): string[] {
  const resolved = resolveNode(node, root);
  for (const candidate of [node, resolved]) {
    if (Array.isArray(candidate.oneOf)) {
      const values = candidate.oneOf
        .map((item) => item.const)
        .filter((value): value is string | number => typeof value === "string" || typeof value === "number")
        .map((value) => String(value));
      if (values.length > 0) return values;
    }
    if (Array.isArray(candidate.enum)) {
      const values = candidate.enum
        .filter((value): value is string | number => typeof value === "string" || typeof value === "number")
        .map((value) => String(value));
      if (values.length > 0) return values;
    }
  }
  return [];
}

function defaultValueText(value: unknown): string {
  if (value === undefined) return "";
  if (value === null) return "null";
  if (typeof value === "string") return value;
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  return JSON.stringify(value);
}

function constraintText(field: {
  options: string[];
  nullable: boolean;
  minimum?: number | undefined;
  maximum?: number | undefined;
  minLength?: number | undefined;
  maxLength?: number | undefined;
  pattern?: string | undefined;
  minItems?: number | undefined;
  uniqueItems?: boolean | undefined;
  itemTypes?: string[] | undefined;
}): string[] {
  const constraints: string[] = [];
  if (field.options.length > 0) constraints.push(`allowed: ${field.options.join(", ")}`);
  if (field.minimum !== undefined && field.maximum !== undefined) {
    constraints.push(`range ${field.minimum}-${field.maximum}`);
  } else if (field.minimum !== undefined) {
    constraints.push(`minimum ${field.minimum}`);
  } else if (field.maximum !== undefined) {
    constraints.push(`maximum ${field.maximum}`);
  }
  if (field.minLength !== undefined && field.maxLength !== undefined) {
    constraints.push(`length ${field.minLength}-${field.maxLength}`);
  } else if (field.minLength !== undefined) {
    constraints.push(`minimum length ${field.minLength}`);
  } else if (field.maxLength !== undefined) {
    constraints.push(`maximum length ${field.maxLength}`);
  }
  if (field.pattern) constraints.push(`pattern ${field.pattern}`);
  if (field.minItems !== undefined) constraints.push(`at least ${field.minItems} item(s)`);
  if (field.uniqueItems) constraints.push("unique items");
  if (field.itemTypes && field.itemTypes.length > 0) {
    constraints.push(`items: ${Array.from(new Set(field.itemTypes)).join(" or ")}`);
  }
  if (field.nullable) constraints.push("nullable");
  return constraints;
}

function fieldFromProperty(
  section: string,
  name: string,
  property: SchemaNode,
  root: SchemaDocument,
): SettingField {
  const stripped = stripNullBranch(property, root);
  const resolved = stripped.node;
  const types = nodeTypes(property);
  const resolvedTypes = nodeTypes(resolved);
  const allTypes = types.length > 0 ? types : resolvedTypes;
  const allTypesSet = new Set(allTypes);
  const nonNullTypeSet = new Set(allTypes.filter((value) => value !== "null"));
  const options = enumOptions(property, root).length > 0 ? enumOptions(property, root) : enumOptions(resolved, root);
  const constValue = property.const ?? resolved.const;
  const nullable =
    stripped.nullable ||
    allTypesSet.has("null") ||
    property.default === null ||
    (property.default === undefined && resolved.default === null);

  let kind: SettingKind = "string";
  if (constValue !== undefined && options.length === 0) {
    kind = "readonly";
  } else if (options.length > 0) {
    kind = "select";
  } else if (nonNullTypeSet.has("boolean")) {
    kind = "boolean";
  } else if (nonNullTypeSet.has("integer") || nonNullTypeSet.has("number")) {
    kind = "number";
  } else if (nonNullTypeSet.has("array")) {
    kind = "list";
  }

  const items = property.items ?? resolved.items;
  const itemResolved = items ? resolveNode(items, root) : undefined;
  const itemTypes = itemResolved ? nodeTypes(itemResolved).filter((value) => value !== "null") : [];
  const defaultValue = defaultValueText(
    constValue !== undefined
      ? constValue
      : property.default !== undefined
        ? property.default
        : resolved.default,
  );
  const description = property.description ?? resolved.description ?? "";
  const constraints = constraintText({
    options,
    nullable,
    minimum: constValue !== undefined ? undefined : resolved.minimum,
    maximum: constValue !== undefined ? undefined : resolved.maximum,
    minLength: resolved.minLength,
    maxLength: resolved.maxLength,
    pattern: resolved.pattern,
    minItems: resolved.minItems,
    uniqueItems: resolved.uniqueItems,
    itemTypes,
  });

  return {
    key: section ? `${section}.${name}` : name,
    section,
    name,
    kind,
    description,
    defaultValue,
    options,
    nullable,
    constraints,
    minimum: resolved.minimum,
    maximum: resolved.maximum,
    minItems: resolved.minItems,
    uniqueItems: resolved.uniqueItems,
  };
}

export function settingFieldsFromSchema(): SettingField[] {
  const root = schemaDocument();
  const properties = root.properties ?? {};
  const sections = Object.keys(properties)
    .filter((name) => name !== "version")
    .sort((left, right) => {
      const leftIndex = SETTING_ORDER.indexOf(left);
      const rightIndex = SETTING_ORDER.indexOf(right);
      const normalizedLeft = leftIndex < 0 ? SETTING_ORDER.length : leftIndex;
      const normalizedRight = rightIndex < 0 ? SETTING_ORDER.length : rightIndex;
      if (normalizedLeft !== normalizedRight) return normalizedLeft - normalizedRight;
      return left.localeCompare(right);
    });
  const fields: SettingField[] = [];
  for (const section of sections) {
    const property = properties[section];
    if (!property) continue;
    const resolved = resolveNode(property, root);
    const nested = resolved.properties;
    if (nested) {
      for (const name of Object.keys(nested).sort((left, right) => left.localeCompare(right))) {
        const child = nested[name];
        if (child) fields.push(fieldFromProperty(section, name, child, root));
      }
    } else {
      fields.push(fieldFromProperty("", section, property, root));
    }
  }
  const version = properties["version"];
  if (version) fields.push(fieldFromProperty("", "version", version, root));
  return fields;
}

export const SETTING_FIELDS: SettingField[] = settingFieldsFromSchema();

export const ROUTING_PROFILES = [
  "direct-multipath",
  "compact-spanning-mesh",
  "garlic-mixnet",
  "constrained-parcel",
] as const;

export function settingDisplayValue(field: SettingField, value: string | undefined): string {
  const selected = value ?? field.defaultValue;
  if (field.nullable && selected === "null") return "";
  return selected;
}

export function renderSettingsPatch(
  staged: Record<string, string>,
  fields: SettingField[] = SETTING_FIELDS,
): string {
  const sections = new Map<string, string[]>();
  for (const field of fields) {
    if (!(field.key in staged)) continue;
    const raw = staged[field.key];
    if (raw === undefined || field.kind === "readonly") continue;
    if (field.nullable && raw.trim() === "") continue;
    let rendered: string;
    switch (field.kind) {
      case "boolean":
        if (raw !== "true" && raw !== "false") throw new Error(field.key);
        rendered = raw;
        break;
      case "number": {
        const trimmed = raw.trim();
        if (!/^-?\d+$/.test(trimmed)) throw new Error(field.key);
        const number = Number(trimmed);
        if (field.minimum !== undefined && number < field.minimum) throw new Error(field.key);
        if (field.maximum !== undefined && number > field.maximum) throw new Error(field.key);
        rendered = trimmed;
        break;
      }
      case "list": {
        let parsed: unknown;
        try {
          parsed = JSON.parse(raw);
        } catch {
          throw new Error(field.key);
        }
        if (!Array.isArray(parsed) || !parsed.every((item) => typeof item === "string")) {
          throw new Error(field.key);
        }
        if (field.minItems !== undefined && parsed.length < field.minItems) throw new Error(field.key);
        if (field.uniqueItems && new Set(parsed).size !== parsed.length) throw new Error(field.key);
        rendered = `[${parsed.map((item) => JSON.stringify(item)).join(", ")}]`;
        break;
      }
      case "select":
        if (field.options.length > 0 && !field.options.includes(raw)) throw new Error(field.key);
        rendered = JSON.stringify(raw);
        break;
      case "string":
        rendered = JSON.stringify(raw);
        break;
    }
    const lines = sections.get(field.section) ?? [];
    lines.push(`${field.name} = ${rendered}`);
    sections.set(field.section, lines);
  }
  const blocks: string[] = [];
  for (const [section, lines] of sections) {
    blocks.push(section ? `[${section}]\n${lines.join("\n")}` : lines.join("\n"));
  }
  if (blocks.length === 0) throw new Error("empty");
  return `${blocks.join("\n\n")}\n`;
}

export function setTomlKillSwitch(draft: string, enabled: boolean): string {
  const line = `kill_switch = ${enabled ? "true" : "false"}`;
  const existing = /^kill_switch\s*=\s*(?:true|false)\s*$/m;
  if (existing.test(draft)) return draft.replace(existing, line);
  const header = /^\[vpn\]\s*$/m;
  if (header.test(draft)) return draft.replace(header, `[vpn]\n${line}`);
  const trimmed = draft.trimEnd();
  return `${trimmed.length > 0 ? `${trimmed}\n\n` : ""}[vpn]\n${line}\n`;
}

export function setTomlValue(
  draft: string,
  section: string,
  key: string,
  renderedValue: string,
): string {
  const rendered = `${key} = ${renderedValue}`;
  const lines = draft.split("\n");
  const headerIndex = lines.findIndex((line) => line.trim() === `[${section}]`);
  if (headerIndex >= 0) {
    for (let index = headerIndex + 1; index < lines.length; index += 1) {
      const line = lines[index] ?? "";
      if (/^\s*\[/.test(line)) break;
      if (new RegExp(`^\\s*${key.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\s*=`).test(line)) {
        lines[index] = rendered;
        return lines.join("\n");
      }
    }
    lines.splice(headerIndex + 1, 0, rendered);
    return lines.join("\n");
  }
  const trimmed = draft.trimEnd();
  return `${trimmed.length > 0 ? `${trimmed}\n\n` : ""}[${section}]\n${rendered}\n`;
}

export function setTomlMessagingUdpBind(draft: string, bind: string): string {
  return setTomlValue(draft, "messaging", "udp_bind", JSON.stringify(bind));
}
