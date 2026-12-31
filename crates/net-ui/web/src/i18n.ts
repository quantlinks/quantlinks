// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { FluentBundle, FluentResource } from "@fluent/bundle";
import { CATALOGS, SUPPORTED_LOCALES, type LocaleMetadata } from "../.generated/content";

export interface TranslateArgs {
  [key: string]: string | number;
}

export class I18n {
  private bundle: FluentBundle;
  private readonly fallbackBundle: FluentBundle;
  private current: LocaleMetadata;
  private readonly numberFormats = new Map<string, Intl.NumberFormat>();
  private readonly dateFormats = new Map<string, Intl.DateTimeFormat>();
  private readonly relativeFormats = new Map<string, Intl.RelativeTimeFormat>();
  private readonly translations = new Map<string, string>();

  constructor(localeId: string) {
    this.current = lookupLocale(localeId);
    this.bundle = buildBundle(this.current.id);
    this.fallbackBundle = buildBundle("en");
  }

  get locale(): LocaleMetadata {
    return this.current;
  }

  setLocale(localeId: string): void {
    this.current = lookupLocale(localeId);
    this.bundle = buildBundle(this.current.id);
    this.numberFormats.clear();
    this.dateFormats.clear();
    this.relativeFormats.clear();
    this.translations.clear();
    document.documentElement.lang = this.current.id;
    document.documentElement.dir = this.current.dir;
    document.documentElement.dataset["cjk"] = this.current.id === "zh-CN" ? "true" : "false";
  }

  t(id: string, args: TranslateArgs = {}): string {
    const argKeys = Object.keys(args);
    const cacheKey = argKeys.length === 0 ? id : `${id}|${JSON.stringify(args)}`;
    const cached = this.translations.get(cacheKey);
    if (cached !== undefined) return cached;
    const message = this.bundle.getMessage(id) ?? this.fallbackBundle.getMessage(id);
    if (!message) return id;
    const errors: Error[] = [];
    const value = this.bundle.formatPattern(message.value ?? "", args, errors);
    if (this.translations.size < 4096) this.translations.set(cacheKey, value);
    return value;
  }

  private numberFormat(key: string, options?: Intl.NumberFormatOptions): Intl.NumberFormat {
    const cached = this.numberFormats.get(key);
    if (cached) return cached;
    const formatter = new Intl.NumberFormat(this.intlLocale(), options);
    this.numberFormats.set(key, formatter);
    return formatter;
  }

  richNumber(value: number, options?: Intl.NumberFormatOptions): string {
    const key = options ? `rich:${JSON.stringify(options)}` : "rich";
    return this.numberFormat(key, options).format(value);
  }

  dateTime(epochMs: number): string {
    const key = "datetime";
    let formatter = this.dateFormats.get(key);
    if (!formatter) {
      formatter = new Intl.DateTimeFormat(this.intlLocale(), {
        dateStyle: "medium",
        timeStyle: "short",
      });
      this.dateFormats.set(key, formatter);
    }
    return formatter.format(new Date(epochMs));
  }

  dateOnly(epochMs: number): string {
    const key = "dateonly";
    let formatter = this.dateFormats.get(key);
    if (!formatter) {
      formatter = new Intl.DateTimeFormat(this.intlLocale(), {
        dateStyle: "medium",
      });
      this.dateFormats.set(key, formatter);
    }
    return formatter.format(new Date(epochMs));
  }

  relativeTime(epochMs: number, nowMs: number): string {
    const deltaSeconds = Math.round((epochMs - nowMs) / 1000);
    const abs = Math.abs(deltaSeconds);
    const key = "relative";
    let formatter = this.relativeFormats.get(key);
    if (!formatter) {
      formatter = new Intl.RelativeTimeFormat(this.intlLocale(), { numeric: "auto" });
      this.relativeFormats.set(key, formatter);
    }
    if (abs < 60) return formatter.format(deltaSeconds, "second");
    if (abs < 3600) return formatter.format(Math.round(deltaSeconds / 60), "minute");
    if (abs < 86400) return formatter.format(Math.round(deltaSeconds / 3600), "hour");
    return formatter.format(Math.round(deltaSeconds / 86400), "day");
  }

  bytes(size: number): string {
    const units = ["byte", "kilobyte", "megabyte", "gigabyte", "terabyte"] as const;
    let value = size;
    let unitIndex = 0;
    while (value >= 1024 && unitIndex < units.length - 1) {
      value /= 1024;
      unitIndex += 1;
    }
    const digits = value >= 10 ? 0 : 1;
    return this.numberFormat(`bytes:${unitIndex}:${digits}`, {
      style: "unit",
      unit: units[unitIndex],
      unitDisplay: "short",
      maximumFractionDigits: digits,
    }).format(value);
  }

  rtt(milliseconds: number): string {
    return this.numberFormat("rtt", {
      style: "unit",
      unit: "millisecond",
      unitDisplay: "short",
      maximumFractionDigits: 0,
    }).format(milliseconds);
  }

  throughput(megabitsPerSecond: number): string {
    return this.numberFormat("throughput", {
      style: "unit",
      unit: "megabit-per-second",
      unitDisplay: "short",
      maximumFractionDigits: 1,
    }).format(megabitsPerSecond);
  }

  percent(permille: number): string {
    return this.numberFormat("percent", {
      style: "percent",
      maximumFractionDigits: 1,
    }).format(permille / 1000);
  }

  intlLocale(): string {
    return this.current.intlLocale;
  }
}

export function lookupLocale(id: string): LocaleMetadata {
  const found = SUPPORTED_LOCALES.find((locale) => locale.id === id);
  return found ?? SUPPORTED_LOCALES[0] ?? {
    id: "en",
    labelKey: "locale-en",
    dir: "ltr",
    intlLocale: "en",
  };
}

export function isSupportedLocale(id: string): boolean {
  return SUPPORTED_LOCALES.some((locale) => locale.id === id);
}

function buildBundle(localeId: string): FluentBundle {
  const bundle = new FluentBundle(localeId === "pseudo" ? "en" : localeId, {
    useIsolating: true,
    functions: {},
  });
  const source = CATALOGS[localeId] ?? CATALOGS["en"] ?? "";
  const resource = new FluentResource(source);
  const errors = bundle.addResource(resource);
  if (errors.length > 0) {
    console.error("Fluent catalog errors", localeId, errors);
  }
  return bundle;
}
