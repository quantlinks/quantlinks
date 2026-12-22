// src/api.ts
var launchToken = null;
function consumeLaunchToken() {
  const hash = window.location.hash;
  if (!hash.startsWith("#token=")) return;
  const params = new URLSearchParams(hash.slice(1));
  launchToken = params.get("token");
  const next = params.get("route") ?? "/overview";
  window.history.replaceState(null, "", `${window.location.pathname}${window.location.search}#/${next.replace(/^\/+/, "")}`);
}
function createClient() {
  if (window.__TAURI_INTERNALS__) {
    return clientFromCall(tauriCall(window.__TAURI_INTERNALS__));
  }
  return clientFromCall(httpCall(launchToken));
}
function clientFromCall(call) {
  return {
    getNodeStatus: () => call("status"),
    explainConfig: () => call("explain_config"),
    planConfig: (expectedGeneration, desiredToml) => call("plan_config", {
      expected_generation: expectedGeneration,
      desired_toml: desiredToml
    }),
    applyConfig: (expectedGeneration, desiredToml, idempotencyKey) => call("apply_config", {
      expected_generation: expectedGeneration,
      desired_toml: desiredToml,
      idempotency_key: idempotencyKey
    }),
    listWorkloads: () => call("list_workloads"),
    workloadAction: (workloadId, action, idempotencyKey) => call("workload_action", {
      workload_id: workloadId,
      action,
      idempotency_key: idempotencyKey
    }),
    getOperation: (operationId) => call("get_operation", { operation_id: operationId }),
    emergencyStop: (reason, idempotencyKey) => call("emergency_stop", {
      reason,
      idempotency_key: idempotencyKey
    }),
    logTail: (maxLines) => call("log_tail", { max_lines: maxLines }),
    subscribe: (afterSequence) => call("subscribe", { after_sequence: afterSequence }),
    doctor: (repair) => call("doctor", { repair }),
    planUpdate: (signedManifestJson, manifestUrl = "") => call("plan_update", {
      signed_manifest_json: signedManifestJson,
      manifest_url: manifestUrl
    }),
    applyUpdate: (signedManifestJson, artifactPath, idempotencyKey, manifestUrl = "", artifactUrl = "") => call("apply_update", {
      signed_manifest_json: signedManifestJson,
      manifest_url: manifestUrl,
      artifact_path: artifactPath,
      artifact_url: artifactUrl,
      idempotency_key: idempotencyKey
    }),
    listDelegations: () => call("list_delegations"),
    revokeDelegation: (delegationId, idempotencyKey) => call("revoke_delegation", {
      delegation_id: delegationId,
      idempotency_key: idempotencyKey
    }),
    leakTest: () => call("leak_test"),
    sendMessage: (destination, body, expiresInSecs = 0) => call("send_message", {
      destination,
      body,
      expires_in_secs: expiresInSecs
    }),
    listMessages: () => call("list_messages"),
    diagnostics: () => call("diagnostics"),
    grantTelemetryConsent: (privateExport, publicPublish, publicFields, expiresAtMs, ownerStepUp, authorizationExpiresAtMs) => call("telemetry_consent_grant", {
      private_export: privateExport,
      public_publish: publicPublish,
      public_fields: publicFields,
      expires_at_ms: expiresAtMs,
      owner_step_up: ownerStepUp,
      authorization_expires_at_ms: authorizationExpiresAtMs
    }),
    revokeTelemetryConsent: () => call("telemetry_consent_revoke"),
    prepareSupportBundle: () => call("support_bundle_prepare"),
    writeSupportBundle: (reviewer, expectedDigestHex, idempotencyKey) => call("support_bundle_write", {
      reviewer,
      expected_digest_hex: expectedDigestHex,
      idempotency_key: idempotencyKey
    }),
    createSupportInvite: (recipientHex, verificationCode, ttlSeconds) => call("support_invite_create", {
      recipient_hex: recipientHex,
      verification_code: verificationCode,
      ttl_seconds: ttlSeconds
    }),
    authorizeSupportReader: (readerHex, scopes, ttlSeconds) => call("support_reader_authorize", {
      reader_hex: readerHex,
      scopes,
      ttl_seconds: ttlSeconds
    }),
    revokeSupportReader: (readerHex) => call("support_reader_revoke", { reader_hex: readerHex }),
    listSupportBundles: (readerHex) => call("support_bundle_list", { reader_hex: readerHex }),
    readSupportBundleAsAgent: (readerHex, bundleIdHex) => call("support_bundle_read_agent", {
      reader_hex: readerHex,
      bundle_id_hex: bundleIdHex
    }),
    diagnosticProbes: () => call("diagnostic_probes"),
    shellDiagnostics: async () => {
      if (!window.__TAURI_INTERNALS__) {
        return null;
      }
      const result = await window.__TAURI_INTERNALS__.invoke("shell_diagnostics");
      if (typeof result === "string") {
        return JSON.parse(result);
      }
      return result;
    }
  };
}
function httpCall(token) {
  return async (method, params = {}) => {
    if (!token) {
      throw new Error("launch token is missing from this session");
    }
    const response = await fetch(`/api/${method}`, {
      method: "POST",
      credentials: "omit",
      cache: "no-store",
      headers: {
        Authorization: `Bearer ${token}`,
        "Content-Type": "application/json"
      },
      body: JSON.stringify(params)
    });
    let envelope = null;
    try {
      envelope = await response.json();
    } catch {
      envelope = null;
    }
    if (!response.ok) {
      throw new Error(envelope?.error ?? `local API returned HTTP ${response.status}`);
    }
    if (!envelope) {
      throw new Error("local API returned an invalid JSON envelope");
    }
    if (!envelope.ok) {
      throw new Error(envelope.error ?? "local API call failed");
    }
    return envelope.result;
  };
}
function tauriCall(internals) {
  return async (method, params = {}) => {
    const result = await internals.invoke("net_api_call", { method, params });
    if (typeof result === "string") {
      return JSON.parse(result);
    }
    return result;
  };
}

// src/dom.ts
function el(tag, options = {}, children = []) {
  const node = document.createElement(tag);
  if (options.id) node.id = options.id;
  if (options.for && "htmlFor" in node) {
    node.htmlFor = options.for;
  }
  if (options.class) node.className = options.class;
  if (options.title) node.title = options.title;
  if (options.href && "href" in node) {
    node.href = options.href;
  }
  if (options.type && "type" in node) {
    node.type = options.type;
  }
  if (options.name && "name" in node) {
    node.name = options.name;
  }
  if (options.value !== void 0 && "value" in node) {
    node.value = options.value;
  }
  if (options.disabled && "disabled" in node) {
    node.disabled = true;
  }
  if (options.hidden) node.hidden = true;
  if (options.role) node.setAttribute("role", options.role);
  if (options.ariaLabel) node.setAttribute("aria-label", options.ariaLabel);
  if (options.ariaLabelledBy) node.setAttribute("aria-labelledby", options.ariaLabelledBy);
  if (options.ariaHidden !== void 0) node.setAttribute("aria-hidden", String(options.ariaHidden));
  if (options.ariaLive) node.setAttribute("aria-live", options.ariaLive);
  if (options.tabIndex !== void 0) node.tabIndex = options.tabIndex;
  if (options.ariaCurrent) node.setAttribute("aria-current", options.ariaCurrent);
  if (options.ariaExpanded !== void 0) {
    node.setAttribute("aria-expanded", String(options.ariaExpanded));
  }
  if (options.ariaControls) node.setAttribute("aria-controls", options.ariaControls);
  if (options.ariaRequired !== void 0) {
    node.setAttribute("aria-required", String(options.ariaRequired));
  }
  if (options.ariaInvalid !== void 0) {
    node.setAttribute("aria-invalid", String(options.ariaInvalid));
  }
  if (options.dir) node.dir = options.dir;
  if (options.lang) node.lang = options.lang;
  if (options.data) {
    for (const [key, value] of Object.entries(options.data)) {
      node.dataset[key] = value;
    }
  }
  for (const child of children) {
    if (child === null || child === void 0) continue;
    node.append(typeof child === "string" ? document.createTextNode(child) : child);
  }
  return node;
}
function clear(node) {
  while (node.firstChild) node.removeChild(node.firstChild);
}

// ../../../../../../../../../repos/quantlinks/crates/net-ui/web/node_modules/@fluent/bundle/esm/types.js
var FluentType = class {
  /**
   * Create a `FluentType` instance.
   *
   * @param value The JavaScript value to wrap.
   */
  constructor(value) {
    this.value = value;
  }
  /**
   * Unwrap the raw value stored by this `FluentType`.
   */
  valueOf() {
    return this.value;
  }
};
var FluentNone = class extends FluentType {
  /**
   * Create an instance of `FluentNone` with an optional fallback value.
   * @param value The fallback value of this `FluentNone`.
   */
  constructor(value = "???") {
    super(value);
  }
  /**
   * Format this `FluentNone` to the fallback string.
   */
  toString(scope) {
    return `{${this.value}}`;
  }
};
var FluentNumber = class extends FluentType {
  /**
   * Create an instance of `FluentNumber` with options to the
   * `Intl.NumberFormat` constructor.
   *
   * @param value The number value of this `FluentNumber`.
   * @param opts Options which will be passed to `Intl.NumberFormat`.
   */
  constructor(value, opts = {}) {
    super(value);
    this.opts = opts;
  }
  /**
   * Format this `FluentNumber` to a string.
   */
  toString(scope) {
    if (scope) {
      try {
        const nf = scope.memoizeIntlObject(Intl.NumberFormat, this.opts);
        return nf.format(this.value);
      } catch (err) {
        scope.reportError(err);
      }
    }
    return this.value.toString(10);
  }
};
var FluentDateTime = class _FluentDateTime extends FluentType {
  static supportsValue(value) {
    if (typeof value === "number")
      return true;
    if (value instanceof Date)
      return true;
    if (value instanceof FluentType)
      return _FluentDateTime.supportsValue(value.valueOf());
    if ("Temporal" in globalThis) {
      const _Temporal = globalThis.Temporal;
      if (value instanceof _Temporal.Instant || value instanceof _Temporal.PlainDateTime || value instanceof _Temporal.PlainDate || value instanceof _Temporal.PlainMonthDay || value instanceof _Temporal.PlainTime || value instanceof _Temporal.PlainYearMonth) {
        return true;
      }
    }
    return false;
  }
  /**
   * Create an instance of `FluentDateTime` with options to the
   * `Intl.DateTimeFormat` constructor.
   *
   * @param value The number value of this `FluentDateTime`, in milliseconds.
   * @param opts Options which will be passed to `Intl.DateTimeFormat`.
   */
  constructor(value, opts = {}) {
    if (value instanceof _FluentDateTime) {
      opts = { ...value.opts, ...opts };
      value = value.value;
    } else if (value instanceof FluentType) {
      value = value.valueOf();
    }
    if (typeof value === "object" && "calendarId" in value && opts.calendar === void 0) {
      opts = { ...opts, calendar: value.calendarId };
    }
    super(value);
    this.opts = opts;
  }
  [Symbol.toPrimitive](hint) {
    return hint === "string" ? this.toString() : this.toNumber();
  }
  /**
   * Convert this `FluentDateTime` to a number.
   * Note that this isn't always possible due to the nature of Temporal objects.
   * In such cases, a TypeError will be thrown.
   */
  toNumber() {
    const value = this.value;
    if (typeof value === "number")
      return value;
    if (value instanceof Date)
      return value.getTime();
    if ("epochMilliseconds" in value) {
      return value.epochMilliseconds;
    }
    if ("toZonedDateTime" in value) {
      return value.toZonedDateTime("UTC").epochMilliseconds;
    }
    throw new TypeError("Unwrapping a non-number value as a number");
  }
  /**
   * Format this `FluentDateTime` to a string.
   */
  toString(scope) {
    if (scope) {
      try {
        const dtf = scope.memoizeIntlObject(Intl.DateTimeFormat, this.opts);
        return dtf.format(this.value);
      } catch (err) {
        scope.reportError(err);
      }
    }
    if (typeof this.value === "number" || this.value instanceof Date) {
      return new Date(this.value).toISOString();
    }
    return this.value.toString();
  }
};

// ../../../../../../../../../repos/quantlinks/crates/net-ui/web/node_modules/@fluent/bundle/esm/resolver.js
var MAX_PLACEABLES = 100;
var FSI = "\u2068";
var PDI = "\u2069";
function match(scope, selector, key) {
  if (key === selector) {
    return true;
  }
  if (key instanceof FluentNumber && selector instanceof FluentNumber && key.value === selector.value) {
    return true;
  }
  if (selector instanceof FluentNumber && typeof key === "string") {
    let category = scope.memoizeIntlObject(Intl.PluralRules, selector.opts).select(selector.value);
    if (key === category) {
      return true;
    }
  }
  return false;
}
function getDefault(scope, variants, star) {
  if (variants[star]) {
    return resolvePattern(scope, variants[star].value);
  }
  scope.reportError(new RangeError("No default"));
  return new FluentNone();
}
function getArguments(scope, args) {
  const positional = [];
  const named = /* @__PURE__ */ Object.create(null);
  for (const arg of args) {
    if (arg.type === "narg") {
      named[arg.name] = resolveExpression(scope, arg.value);
    } else {
      positional.push(resolveExpression(scope, arg));
    }
  }
  return { positional, named };
}
function resolveExpression(scope, expr) {
  switch (expr.type) {
    case "str":
      return expr.value;
    case "num":
      return new FluentNumber(expr.value, {
        minimumFractionDigits: expr.precision
      });
    case "var":
      return resolveVariableReference(scope, expr);
    case "mesg":
      return resolveMessageReference(scope, expr);
    case "term":
      return resolveTermReference(scope, expr);
    case "func":
      return resolveFunctionReference(scope, expr);
    case "select":
      return resolveSelectExpression(scope, expr);
    default:
      return new FluentNone();
  }
}
function resolveVariableReference(scope, { name }) {
  let arg;
  if (scope.params) {
    if (Object.prototype.hasOwnProperty.call(scope.params, name)) {
      arg = scope.params[name];
    } else {
      return new FluentNone(`$${name}`);
    }
  } else if (scope.args && Object.prototype.hasOwnProperty.call(scope.args, name)) {
    arg = scope.args[name];
  } else {
    scope.reportError(new ReferenceError(`Unknown variable: $${name}`));
    return new FluentNone(`$${name}`);
  }
  if (arg instanceof FluentType) {
    return arg;
  }
  switch (typeof arg) {
    case "string":
      return arg;
    case "number":
      return new FluentNumber(arg);
    case "object":
      if (FluentDateTime.supportsValue(arg)) {
        return new FluentDateTime(arg);
      }
    // eslint-disable-next-line no-fallthrough
    default:
      scope.reportError(new TypeError(`Variable type not supported: $${name}, ${typeof arg}`));
      return new FluentNone(`$${name}`);
  }
}
function resolveMessageReference(scope, { name, attr }) {
  const message = scope.bundle._messages.get(name);
  if (!message) {
    scope.reportError(new ReferenceError(`Unknown message: ${name}`));
    return new FluentNone(name);
  }
  if (attr) {
    const attribute = message.attributes[attr];
    if (attribute) {
      return resolvePattern(scope, attribute);
    }
    scope.reportError(new ReferenceError(`Unknown attribute: ${attr}`));
    return new FluentNone(`${name}.${attr}`);
  }
  if (message.value) {
    return resolvePattern(scope, message.value);
  }
  scope.reportError(new ReferenceError(`No value: ${name}`));
  return new FluentNone(name);
}
function resolveTermReference(scope, { name, attr, args }) {
  const id = `-${name}`;
  const term = scope.bundle._terms.get(id);
  if (!term) {
    scope.reportError(new ReferenceError(`Unknown term: ${id}`));
    return new FluentNone(id);
  }
  if (attr) {
    const attribute = term.attributes[attr];
    if (attribute) {
      scope.params = getArguments(scope, args).named;
      const resolved2 = resolvePattern(scope, attribute);
      scope.params = null;
      return resolved2;
    }
    scope.reportError(new ReferenceError(`Unknown attribute: ${attr}`));
    return new FluentNone(`${id}.${attr}`);
  }
  scope.params = getArguments(scope, args).named;
  const resolved = resolvePattern(scope, term.value);
  scope.params = null;
  return resolved;
}
function resolveFunctionReference(scope, { name, args }) {
  let func = scope.bundle._functions[name];
  if (!func) {
    scope.reportError(new ReferenceError(`Unknown function: ${name}()`));
    return new FluentNone(`${name}()`);
  }
  if (typeof func !== "function") {
    scope.reportError(new TypeError(`Function ${name}() is not callable`));
    return new FluentNone(`${name}()`);
  }
  try {
    let resolved = getArguments(scope, args);
    return func(resolved.positional, resolved.named);
  } catch (err) {
    scope.reportError(err);
    return new FluentNone(`${name}()`);
  }
}
function resolveSelectExpression(scope, { selector, variants, star }) {
  let sel = resolveExpression(scope, selector);
  if (sel instanceof FluentNone) {
    return getDefault(scope, variants, star);
  }
  for (const variant of variants) {
    const key = resolveExpression(scope, variant.key);
    if (match(scope, sel, key)) {
      return resolvePattern(scope, variant.value);
    }
  }
  return getDefault(scope, variants, star);
}
function resolveComplexPattern(scope, ptn) {
  if (scope.dirty.has(ptn)) {
    scope.reportError(new RangeError("Cyclic reference"));
    return new FluentNone();
  }
  scope.dirty.add(ptn);
  const result = [];
  const useIsolating = scope.bundle._useIsolating && ptn.length > 1;
  for (const elem of ptn) {
    if (typeof elem === "string") {
      result.push(scope.bundle._transform(elem));
      continue;
    }
    scope.placeables++;
    if (scope.placeables > MAX_PLACEABLES) {
      scope.dirty.delete(ptn);
      throw new RangeError(`Too many placeables expanded: ${scope.placeables}, max allowed is ${MAX_PLACEABLES}`);
    }
    if (useIsolating) {
      result.push(FSI);
    }
    result.push(resolveExpression(scope, elem).toString(scope));
    if (useIsolating) {
      result.push(PDI);
    }
  }
  scope.dirty.delete(ptn);
  return result.join("");
}
function resolvePattern(scope, value) {
  if (typeof value === "string") {
    return scope.bundle._transform(value);
  }
  return resolveComplexPattern(scope, value);
}

// ../../../../../../../../../repos/quantlinks/crates/net-ui/web/node_modules/@fluent/bundle/esm/scope.js
var Scope = class {
  constructor(bundle, errors, args) {
    this.dirty = /* @__PURE__ */ new WeakSet();
    this.params = null;
    this.placeables = 0;
    this.bundle = bundle;
    this.errors = errors;
    this.args = args;
  }
  reportError(error) {
    if (!this.errors || !(error instanceof Error)) {
      throw error;
    }
    this.errors.push(error);
  }
  memoizeIntlObject(ctor, opts) {
    let cache2 = this.bundle._intls.get(ctor);
    if (!cache2) {
      cache2 = {};
      this.bundle._intls.set(ctor, cache2);
    }
    let id = JSON.stringify(opts);
    if (!cache2[id]) {
      cache2[id] = new ctor(this.bundle.locales, opts);
    }
    return cache2[id];
  }
};

// ../../../../../../../../../repos/quantlinks/crates/net-ui/web/node_modules/@fluent/bundle/esm/builtins.js
function values(opts, allowed) {
  const unwrapped = /* @__PURE__ */ Object.create(null);
  for (const [name, opt] of Object.entries(opts)) {
    if (allowed.includes(name)) {
      unwrapped[name] = opt.valueOf();
    }
  }
  return unwrapped;
}
var NUMBER_ALLOWED = [
  "unitDisplay",
  "currencyDisplay",
  "useGrouping",
  "minimumIntegerDigits",
  "minimumFractionDigits",
  "maximumFractionDigits",
  "minimumSignificantDigits",
  "maximumSignificantDigits"
];
function NUMBER(args, opts) {
  let arg = args[0];
  if (arg instanceof FluentNone) {
    return new FluentNone(`NUMBER(${arg.valueOf()})`);
  }
  if (arg instanceof FluentNumber) {
    return new FluentNumber(arg.valueOf(), {
      ...arg.opts,
      ...values(opts, NUMBER_ALLOWED)
    });
  }
  if (arg instanceof FluentDateTime) {
    return new FluentNumber(arg.toNumber(), {
      ...values(opts, NUMBER_ALLOWED)
    });
  }
  throw new TypeError("Invalid argument to NUMBER");
}
var DATETIME_ALLOWED = [
  "dateStyle",
  "timeStyle",
  "fractionalSecondDigits",
  "dayPeriod",
  "hour12",
  "weekday",
  "era",
  "year",
  "month",
  "day",
  "hour",
  "minute",
  "second",
  "timeZoneName"
];
function DATETIME(args, opts) {
  let arg = args[0];
  if (arg instanceof FluentNone) {
    return new FluentNone(`DATETIME(${arg.valueOf()})`);
  }
  if (arg instanceof FluentDateTime || arg instanceof FluentNumber) {
    return new FluentDateTime(arg, values(opts, DATETIME_ALLOWED));
  }
  throw new TypeError("Invalid argument to DATETIME");
}

// ../../../../../../../../../repos/quantlinks/crates/net-ui/web/node_modules/@fluent/bundle/esm/memoizer.js
var cache = /* @__PURE__ */ new Map();
function getMemoizerForLocale(locales) {
  const stringLocale = Array.isArray(locales) ? locales.join(" ") : locales;
  let memoizer = cache.get(stringLocale);
  if (memoizer === void 0) {
    memoizer = /* @__PURE__ */ new Map();
    cache.set(stringLocale, memoizer);
  }
  return memoizer;
}

// ../../../../../../../../../repos/quantlinks/crates/net-ui/web/node_modules/@fluent/bundle/esm/bundle.js
var FluentBundle = class {
  /**
   * Create an instance of `FluentBundle`.
   *
   * @example
   * ```js
   * let bundle = new FluentBundle(["en-US", "en"]);
   *
   * let bundle = new FluentBundle(locales, {useIsolating: false});
   *
   * let bundle = new FluentBundle(locales, {
   *   useIsolating: true,
   *   functions: {
   *     NODE_ENV: () => process.env.NODE_ENV
   *   }
   * });
   * ```
   *
   * @param locales - Used to instantiate `Intl` formatters used by translations.
   * @param options - Optional configuration for the bundle.
   */
  constructor(locales, { functions, useIsolating = true, transform = (v) => v } = {}) {
    this._terms = /* @__PURE__ */ new Map();
    this._messages = /* @__PURE__ */ new Map();
    this.locales = Array.isArray(locales) ? locales : [locales];
    this._functions = {
      NUMBER,
      DATETIME,
      ...functions
    };
    this._useIsolating = useIsolating;
    this._transform = transform;
    this._intls = getMemoizerForLocale(locales);
  }
  /**
   * Check if a message is present in the bundle.
   *
   * @param id - The identifier of the message to check.
   */
  hasMessage(id) {
    return this._messages.has(id);
  }
  /**
   * Return a raw unformatted message object from the bundle.
   *
   * Raw messages are `{value, attributes}` shapes containing translation units
   * called `Patterns`. `Patterns` are implementation-specific; they should be
   * treated as black boxes and formatted with `FluentBundle.formatPattern`.
   *
   * @param id - The identifier of the message to check.
   */
  getMessage(id) {
    return this._messages.get(id);
  }
  /**
   * Add a translation resource to the bundle.
   *
   * @example
   * ```js
   * let res = new FluentResource("foo = Foo");
   * bundle.addResource(res);
   * bundle.getMessage("foo");
   * // → {value: .., attributes: {..}}
   * ```
   *
   * @param res
   * @param options
   */
  addResource(res, { allowOverrides = false } = {}) {
    const errors = [];
    for (let i = 0; i < res.body.length; i++) {
      let entry = res.body[i];
      if (entry.id.startsWith("-")) {
        if (allowOverrides === false && this._terms.has(entry.id)) {
          errors.push(new Error(`Attempt to override an existing term: "${entry.id}"`));
          continue;
        }
        this._terms.set(entry.id, entry);
      } else {
        if (allowOverrides === false && this._messages.has(entry.id)) {
          errors.push(new Error(`Attempt to override an existing message: "${entry.id}"`));
          continue;
        }
        this._messages.set(entry.id, entry);
      }
    }
    return errors;
  }
  /**
   * Format a `Pattern` to a string.
   *
   * Format a raw `Pattern` into a string. `args` will be used to resolve
   * references to variables passed as arguments to the translation.
   *
   * In case of errors `formatPattern` will try to salvage as much of the
   * translation as possible and will still return a string. For performance
   * reasons, the encountered errors are not returned but instead are appended
   * to the `errors` array passed as the third argument.
   *
   * If `errors` is omitted, the first encountered error will be thrown.
   *
   * @example
   * ```js
   * let errors = [];
   * bundle.addResource(
   *     new FluentResource("hello = Hello, {$name}!"));
   *
   * let hello = bundle.getMessage("hello");
   * if (hello.value) {
   *     bundle.formatPattern(hello.value, {name: "Jane"}, errors);
   *     // Returns "Hello, Jane!" and `errors` is empty.
   *
   *     bundle.formatPattern(hello.value, undefined, errors);
   *     // Returns "Hello, {$name}!" and `errors` is now:
   *     // [<ReferenceError: Unknown variable: name>]
   * }
   * ```
   */
  formatPattern(pattern, args = null, errors = null) {
    if (typeof pattern === "string") {
      return this._transform(pattern);
    }
    let scope = new Scope(this, errors, args);
    try {
      let value = resolveComplexPattern(scope, pattern);
      return value.toString(scope);
    } catch (err) {
      if (scope.errors && err instanceof Error) {
        scope.errors.push(err);
        return new FluentNone().toString(scope);
      }
      throw err;
    }
  }
};

// ../../../../../../../../../repos/quantlinks/crates/net-ui/web/node_modules/@fluent/bundle/esm/resource.js
var RE_MESSAGE_START = /^(-?[a-zA-Z][\w-]*) *= */gm;
var RE_ATTRIBUTE_START = /\.([a-zA-Z][\w-]*) *= */y;
var RE_VARIANT_START = /\*?\[/y;
var RE_NUMBER_LITERAL = /(-?[0-9]+(?:\.([0-9]+))?)/y;
var RE_IDENTIFIER = /([a-zA-Z][\w-]*)/y;
var RE_REFERENCE = /([$-])?([a-zA-Z][\w-]*)(?:\.([a-zA-Z][\w-]*))?/y;
var RE_FUNCTION_NAME = /^[A-Z][A-Z0-9_-]*$/;
var RE_TEXT_RUN = /([^{}\n\r]+)/y;
var RE_STRING_RUN = /([^\\"\n\r]*)/y;
var RE_STRING_ESCAPE = /\\([\\"])/y;
var RE_UNICODE_ESCAPE = /\\u([a-fA-F0-9]{4})|\\U([a-fA-F0-9]{6})/y;
var RE_LEADING_NEWLINES = /^\n+/;
var RE_TRAILING_SPACES = / +$/;
var RE_BLANK_LINES = / *\r?\n/g;
var RE_INDENT = /( *)$/;
var TOKEN_BRACE_OPEN = /{\s*/y;
var TOKEN_BRACE_CLOSE = /\s*}/y;
var TOKEN_BRACKET_OPEN = /\[\s*/y;
var TOKEN_BRACKET_CLOSE = /\s*] */y;
var TOKEN_PAREN_OPEN = /\s*\(\s*/y;
var TOKEN_ARROW = /\s*->\s*/y;
var TOKEN_COLON = /\s*:\s*/y;
var TOKEN_COMMA = /\s*,?\s*/y;
var TOKEN_BLANK = /\s+/y;
var FluentResource = class {
  constructor(source) {
    this.body = [];
    RE_MESSAGE_START.lastIndex = 0;
    let cursor = 0;
    while (true) {
      let next = RE_MESSAGE_START.exec(source);
      if (next === null) {
        break;
      }
      cursor = RE_MESSAGE_START.lastIndex;
      try {
        this.body.push(parseMessage(next[1]));
      } catch (err) {
        if (err instanceof SyntaxError) {
          continue;
        }
        throw err;
      }
    }
    function test(re) {
      re.lastIndex = cursor;
      return re.test(source);
    }
    function consumeChar(char, errorClass) {
      if (source[cursor] === char) {
        cursor++;
        return true;
      }
      if (errorClass) {
        throw new errorClass(`Expected ${char}`);
      }
      return false;
    }
    function consumeToken(re, errorClass) {
      if (test(re)) {
        cursor = re.lastIndex;
        return true;
      }
      if (errorClass) {
        throw new errorClass(`Expected ${re.toString()}`);
      }
      return false;
    }
    function match2(re) {
      re.lastIndex = cursor;
      let result = re.exec(source);
      if (result === null) {
        throw new SyntaxError(`Expected ${re.toString()}`);
      }
      cursor = re.lastIndex;
      return result;
    }
    function match1(re) {
      return match2(re)[1];
    }
    function parseMessage(id) {
      let value = parsePattern();
      let attributes = parseAttributes();
      if (value === null && Object.keys(attributes).length === 0) {
        throw new SyntaxError("Expected message value or attributes");
      }
      return { id, value, attributes };
    }
    function parseAttributes() {
      let attrs = /* @__PURE__ */ Object.create(null);
      while (test(RE_ATTRIBUTE_START)) {
        let name = match1(RE_ATTRIBUTE_START);
        let value = parsePattern();
        if (value === null) {
          throw new SyntaxError("Expected attribute value");
        }
        attrs[name] = value;
      }
      return attrs;
    }
    function parsePattern() {
      let first;
      if (test(RE_TEXT_RUN)) {
        first = match1(RE_TEXT_RUN);
      }
      if (source[cursor] === "{" || source[cursor] === "}") {
        return parsePatternElements(first ? [first] : [], Infinity);
      }
      let indent = parseIndent();
      if (indent) {
        if (first) {
          return parsePatternElements([first, indent], indent.length);
        }
        indent.value = trim(indent.value, RE_LEADING_NEWLINES);
        return parsePatternElements([indent], indent.length);
      }
      if (first) {
        return trim(first, RE_TRAILING_SPACES);
      }
      return null;
    }
    function parsePatternElements(elements = [], commonIndent) {
      while (true) {
        if (test(RE_TEXT_RUN)) {
          elements.push(match1(RE_TEXT_RUN));
          continue;
        }
        if (source[cursor] === "{") {
          elements.push(parsePlaceable());
          continue;
        }
        if (source[cursor] === "}") {
          throw new SyntaxError("Unbalanced closing brace");
        }
        let indent = parseIndent();
        if (indent) {
          elements.push(indent);
          commonIndent = Math.min(commonIndent, indent.length);
          continue;
        }
        break;
      }
      let lastIndex = elements.length - 1;
      let lastElement = elements[lastIndex];
      if (typeof lastElement === "string") {
        elements[lastIndex] = trim(lastElement, RE_TRAILING_SPACES);
      }
      let baked = [];
      for (let element of elements) {
        if (element instanceof Indent) {
          element = element.value.slice(0, element.value.length - commonIndent);
        }
        if (element) {
          baked.push(element);
        }
      }
      return baked;
    }
    function parsePlaceable() {
      consumeToken(TOKEN_BRACE_OPEN, SyntaxError);
      let selector = parseInlineExpression();
      if (consumeToken(TOKEN_BRACE_CLOSE)) {
        return selector;
      }
      if (consumeToken(TOKEN_ARROW)) {
        let variants = parseVariants();
        consumeToken(TOKEN_BRACE_CLOSE, SyntaxError);
        return {
          type: "select",
          selector,
          ...variants
        };
      }
      throw new SyntaxError("Unclosed placeable");
    }
    function parseInlineExpression() {
      if (source[cursor] === "{") {
        return parsePlaceable();
      }
      if (test(RE_REFERENCE)) {
        let [, sigil, name, attr = null] = match2(RE_REFERENCE);
        if (sigil === "$") {
          return { type: "var", name };
        }
        if (consumeToken(TOKEN_PAREN_OPEN)) {
          let args = parseArguments();
          if (sigil === "-") {
            return { type: "term", name, attr, args };
          }
          if (RE_FUNCTION_NAME.test(name)) {
            return { type: "func", name, args };
          }
          throw new SyntaxError("Function names must be all upper-case");
        }
        if (sigil === "-") {
          return {
            type: "term",
            name,
            attr,
            args: []
          };
        }
        return { type: "mesg", name, attr };
      }
      return parseLiteral();
    }
    function parseArguments() {
      let args = [];
      while (true) {
        switch (source[cursor]) {
          case ")":
            cursor++;
            return args;
          case void 0:
            throw new SyntaxError("Unclosed argument list");
        }
        args.push(parseArgument());
        consumeToken(TOKEN_COMMA);
      }
    }
    function parseArgument() {
      let expr = parseInlineExpression();
      if (expr.type !== "mesg") {
        return expr;
      }
      if (consumeToken(TOKEN_COLON)) {
        return {
          type: "narg",
          name: expr.name,
          value: parseLiteral()
        };
      }
      return expr;
    }
    function parseVariants() {
      let variants = [];
      let count = 0;
      let star;
      while (test(RE_VARIANT_START)) {
        if (consumeChar("*")) {
          star = count;
        }
        let key = parseVariantKey();
        let value = parsePattern();
        if (value === null) {
          throw new SyntaxError("Expected variant value");
        }
        variants[count++] = { key, value };
      }
      if (count === 0) {
        return null;
      }
      if (star === void 0) {
        throw new SyntaxError("Expected default variant");
      }
      return { variants, star };
    }
    function parseVariantKey() {
      consumeToken(TOKEN_BRACKET_OPEN, SyntaxError);
      let key;
      if (test(RE_NUMBER_LITERAL)) {
        key = parseNumberLiteral();
      } else {
        key = {
          type: "str",
          value: match1(RE_IDENTIFIER)
        };
      }
      consumeToken(TOKEN_BRACKET_CLOSE, SyntaxError);
      return key;
    }
    function parseLiteral() {
      if (test(RE_NUMBER_LITERAL)) {
        return parseNumberLiteral();
      }
      if (source[cursor] === '"') {
        return parseStringLiteral();
      }
      throw new SyntaxError("Invalid expression");
    }
    function parseNumberLiteral() {
      let [, value, fraction = ""] = match2(RE_NUMBER_LITERAL);
      let precision = fraction.length;
      return {
        type: "num",
        value: parseFloat(value),
        precision
      };
    }
    function parseStringLiteral() {
      consumeChar('"', SyntaxError);
      let value = "";
      while (true) {
        value += match1(RE_STRING_RUN);
        if (source[cursor] === "\\") {
          value += parseEscapeSequence();
          continue;
        }
        if (consumeChar('"')) {
          return { type: "str", value };
        }
        throw new SyntaxError("Unclosed string literal");
      }
    }
    function parseEscapeSequence() {
      if (test(RE_STRING_ESCAPE)) {
        return match1(RE_STRING_ESCAPE);
      }
      if (test(RE_UNICODE_ESCAPE)) {
        let [, codepoint4, codepoint6] = match2(RE_UNICODE_ESCAPE);
        let codepoint = parseInt(codepoint4 || codepoint6, 16);
        return codepoint <= 55295 || 57344 <= codepoint ? (
          // It's a Unicode scalar value.
          String.fromCodePoint(codepoint)
        ) : (
          // Lonely surrogates can cause trouble when the parsing result is
          // saved using UTF-8. Use U+FFFD REPLACEMENT CHARACTER instead.
          "\uFFFD"
        );
      }
      throw new SyntaxError("Unknown escape sequence");
    }
    function parseIndent() {
      let start = cursor;
      consumeToken(TOKEN_BLANK);
      switch (source[cursor]) {
        case ".":
        case "[":
        case "*":
        case "}":
        case void 0:
          return false;
        case "{":
          return makeIndent(source.slice(start, cursor));
      }
      if (source[cursor - 1] === " ") {
        return makeIndent(source.slice(start, cursor));
      }
      return false;
    }
    function trim(text, re) {
      return text.replace(re, "");
    }
    function makeIndent(blank) {
      let value = blank.replace(RE_BLANK_LINES, "\n");
      let length = RE_INDENT.exec(blank)[1].length;
      return new Indent(value, length);
    }
  }
};
var Indent = class {
  constructor(value, length) {
    this.value = value;
    this.length = length;
  }
};

// .generated/content.ts
var BUILD_VERSION = "1.1.2";
var DOCS_VERSION = BUILD_VERSION;
var CATALOGS = {
  "en": "# quantlinks control plane UI catalog (en)\napp-title = quantlinks control plane\nskip-content = Skip to main content\nnav-label = Primary navigation\nnav-overview = Overview\nnav-connect = Connect\nnav-peers-requests = Peers & Requests\nnav-transfers = Transfers\nnav-sites = Sites\nnav-media = Media\nnav-plugins = Plugins\nnav-network = Network\nnav-policy = Policy\nnav-resilience = Resilience\nnav-diagnostics = Diagnostics\nnav-settings = Settings\nnav-docs = Docs\nlocale-label = Language\nlocale-en = English\nlocale-fr = Fran\xE7ais\nlocale-zh-CN = \u7B80\u4F53\u4E2D\u6587\nlocale-ar = \u0627\u0644\u0639\u0631\u0628\u064A\u0629\nlocale-es = Espa\xF1ol\nlocale-pseudo = Pseudo-locale\nlocale-changed = Language changed.\nhelp-link-aria = Open help for { $control }\nloading = Loading control-plane data\u2026\nrefresh = Refresh\nrefreshed = Status refreshed.\nconfirm-required = Confirmation is required before this action.\nyes = Yes\nno = No\ncompliant = compliant\nnon-compliant = non-compliant\ncontact-window-active = active\ncontact-window-closed = closed\nfooter-renderer-boundary = The renderer is an unprivileged client: no keys are held here and all calls use the local net-api boundary.\nfooter-build = Build { $version } \xB7 versioned in-app documentation\nconnection-status-aria = Connection state: { $state }\nconnection-direct = Direct\nconnection-relay = Relay\nconnection-degraded = Degraded\nconnection-blocked = Blocked\noverview-title = Overview\noverview-intro = Node role, active preset, suite state, and live path telemetry from the local management API.\noverview-status-card = Node status\noverview-role = Role\noverview-preset = Active preset\noverview-generation = Config generation\noverview-envelope = Envelope\noverview-connection = Connection\noverview-peers = Peers\nactive-peers = { $count ->\n    [one] { $count } active peer\n   *[other] { $count } active peers\n}\noverview-queue = Queue depth\noverview-airtime = Airtime utilization\noverview-suite = Suite\noverview-contact-window = Contact window\noverview-duty-cycle = Duty-cycle status: { $state }.\noverview-paths = Per-path throughput and RTT\noverview-paths-caption = Active peer paths\noverview-no-paths = No peer path events have been observed yet.\noverview-peer = Peer\noverview-path = Path\noverview-kind = Kind\noverview-rtt = RTT\noverview-throughput = Throughput\nconnect-title = Connect\nconnect-description = Choose an intent preset. Each preset explains what it protects and what it exposes before any configuration is planned.\nconnect-preset-label = Preset\nconnect-presets-card = Intent presets\nconnect-preset-fast-transfer = Fast transfer\nconnect-preset-private-browse = Private browse\nconnect-preset-anonymous = Anonymous\nconnect-preset-lan-mesh = LAN mesh\nconnect-preset-field = Field\nconnect-preset-deep-space = Deep space\nconnect-protection-fast-transfer = Maximizes throughput with direct and multipath QUIC while revealing peer addresses to direct peers.\nconnect-protection-private-browse = Keeps overlay traffic isolated from clearnet DNS and routes through trusted peers.\nconnect-protection-anonymous = Routes through overlay guards to reduce observer correlation; throughput is intentionally lower.\nconnect-protection-lan-mesh = Keeps traffic on the local mesh segment for nearby devices without public discovery.\nconnect-protection-field = Selects the E0 parcel plane and constrained relay behavior; live media and TUN VPN are unavailable.\nconnect-protection-deep-space = Selects asynchronous contact windows and deep-space delivery; full-duplex media is not offered.\nconnect-select-preset = Select preset { $preset }\nconnect-preset-changed = Preset preview set to { $preset }.\nconnect-preset-applied = Preset applied: { $preset }.\npeers-title = Peers & Requests\npeers-intro = Pending capability delegations appear as effect previews with provenance and scoped revocation.\npeers-summary-card = Peer summary\nrequests-title = Pending delegation inbox\nrequests-intro = Review the effect, provenance chain, and scope before granting authority. Reviewing a request never reveals a raw token.\nrequests-empty = No pending delegation requests.\ndelegation-count = { $count ->\n    [one] { $count } pending delegation\n   *[other] { $count } pending delegations\n}\ndelegation-card-label = Delegation request from { $requester }\ngranted-by = { $name } { $gender ->\n    [masculine] (he/him)\n    [feminine] (she/her)\n   *[other] (they/them)\n}\ndelegation-effect-preview = Effect preview\ndelegation-effect-read-files = May read { $resource } until { $expires }.\ndelegation-effect-send-media = May send and receive { $resource } until { $expires }.\ndelegation-effect-write-site = May publish updates to { $resource } until { $expires }.\nexpires-relative = Expires { $relative }.\ndelegation-provenance = Provenance chain\nprovenance-root = Root session: { $signer }\nprovenance-device = Device delegation: { $signer }\nprovenance-plugin = Plugin request: { $signer }\ndelegation-scopes = Scoped capabilities\ndelegation-no-raw = Raw tokens and key material are never displayed here.\nrequest-developer-disclosure = Developer disclosure (encodings and CIDs)\nrequest-encoding = Encoding\nrequest-cid = CID\nrequest-byte-range = Byte range\ndelegation-revoke = Revoke this delegation\ndelegation-revoked-status = Delegation revoked; future use is blocked immediately.\ndelegation-revoke-failed = The daemon did not revoke this delegation.\ndelegation-revoked-count = { $count ->\n    [one] { $count } delegation revoked in this session.\n   *[other] { $count } delegations revoked in this session.\n}\ntransfers-title = Transfers\nworkloads-caption = Supervised workloads\nworkloads-empty = No workloads of this kind.\nworkload-id = Identifier\nworkload-kind = Kind\nworkload-state = State\nworkload-cause = Terminal cause\nworkload-restarts = Restarts\nsites-title = Sites\nsites-config-card = Site configuration provenance\nmedia-title = Media\nmedia-sessions-card = Media sessions\nmedia-sessions-caption = Observed media sessions\nmedia-session = Session\nmedia-kind = Kind\nmedia-state = State\nmedia-bitrate = Bitrate (bps)\nplugins-title = Plugins\nplugins-accounting-card = Plugin token scope and resource accounting\nplugins-accounting-intro = Each plugin runs with a scoped token and explicit fuel, memory, and disk accounting.\nplugins-accounting-caption = Plugin accounting\nplugin-token-scope = Token scope\nplugin-memory = Memory\nplugin-disk = Disk\nplugin-fuel = { $fuel } fuel\nplugin-scope-read = read-only\nplugin-accounting-unavailable = Plugin accounting is unavailable.\nnetwork-title = Network\nnetwork-config-card = Effective network, routing, resolver, and VPN keys\nnetwork-config-caption = Network configuration with provenance\nnetwork-kill-switch-card = Kill switch\nnetwork-kill-switch = Kill switch\nnetwork-kill-switch-explainer = The kill switch is bound to tunnel liveness and repairs firewall state on reconnect.\nnetwork-kill-switch-on = Kill switch enabled in this proposal.\nnetwork-kill-switch-off = Kill switch disabled in this proposal.\nnetwork-emergency-card = Emergency stop\nnetwork-emergency-stop = Emergency stop\nnetwork-emergency-confirm = I confirm emergency stop may tear down tunnels and restore host networking.\nnetwork-emergency-complete = Emergency stop completed.\nnetwork-emergency-incomplete = Emergency stop finished with incomplete steps.\nnetwork-plan-card = Plan and apply configuration\nnetwork-plan-diff = Desired TOML patch\nnetwork-plan-button = Plan configuration\nnetwork-plan-ready = Configuration plan ready for review.\nnetwork-plan-missing = Plan a configuration change before applying it.\nnetwork-plan-generations = Generation\nnetwork-plan-airtime = Predicted airtime\nnetwork-airtime-ms = { $value } ms\nnetwork-plan-torn-sessions = Torn-down sessions\nnetwork-plan-torn-tunnels = Torn-down tunnels\nnetwork-plan-envelopes = Affected envelopes\nnetwork-plan-suite = Suite implications\nnetwork-plan-contact = Contact-plan implications\nnetwork-plan-changes = Typed config changes\nnetwork-plan-class = Class\nnetwork-plan-kind = Kind\nnetwork-plan-old = Previous value\nnetwork-plan-new = New value\nnetwork-confirm-apply = I reviewed the plan and confirm applying it.\nnetwork-apply-button = Apply configuration\nnetwork-applied = Configuration applied at generation { $generation }.\noperation-latest-card = Latest operation\noperation-id = Operation\noperation-kind = Kind\noperation-state = State\noperation-progress = Progress\npolicy-title = Policy\npolicy-intro = Effective policy bundle provenance and cryptographic suite status.\npolicy-suite-card = Suite status\ncrypto-suite-id = Suite ID\ncrypto-suite-state = Suite state\npolicy-provenance = Policy provenance\npolicy-config-card = Policy configuration entries\npolicy-config-caption = Policy keys with provenance\nresilience-title = Resilience\nresilience-intro = Delivery mode, contact plan, and bounded-link delivery estimates.\nresilience-config-card = Resilience and contact-plan configuration\nresilience-config-caption = Resilience keys with provenance\nresilience-estimates-card = Delivery estimates\nresilience-delivery-caption = Transfer delivery estimates\nresilience-eta = Expected delivery\nresilience-no-estimates = No transfer estimates are available.\nresilience-contact-card = Contact plan state\nresilience-contact-window = Contact window\ndiagnostics-title = Diagnostics\ndiagnostics-intro = Inspect qlog events, verify the link budget, run the leak test, review a redacted support bundle, and use doctor repair.\ndiagnostics-qlog = qlog viewer\ndiagnostics-qlog-caption = Bounded log tail\ndiagnostics-sequence = Sequence\ndiagnostics-time = Time\ndiagnostics-level = Level\ndiagnostics-message = Message\ndiagnostics-link-budget = Link budget\ndiagnostics-link-budget-caption = Link budget and resilience keys\ndiagnostics-airtime = Airtime\ndiagnostics-duty-cycle = Duty cycle\ndiagnostics-leak-test = Resolver leak test\ndiagnostics-run-leak-test = Run leak test\ndiagnostics-leak-not-run = Leak test has not been run in this session.\ndiagnostics-leak-clean = Leak test passed: resolver traffic is contained.\ndiagnostics-leak-leaking = Leak test failed: one or more containment checks did not pass.\ndiagnostics-support-bundle = Support bundle review\ndiagnostics-redacted = Redacted by default: key material, tokens, plaintext payloads, and peer addresses.\ndiagnostics-review-bundle = I reviewed the redacted support bundle before export.\ndiagnostics-export-bundle = Export support bundle\ndiagnostics-bundle-exported = Support bundle exported to { $path }.\ndiagnostics-bundle-export-blocked = Review the redacted support bundle before export.\ndiagnostics-doctor = Doctor\ndiagnostics-doctor-inspect = Inspect network state\ndiagnostics-doctor-repair = Repair network state\ndiagnostics-confirm-repair = I confirm doctor repair may modify host network state.\ndiagnostics-doctor-ready = Doctor result updated.\ndiagnostics-doctor-not-run = Doctor has not been run in this session.\ndiagnostics-healthy = Healthy\ndiagnostics-restored = Restored from journal\ndiagnostics-restored-generation = Restored generation\ndiagnostics-orphan-routes = Orphan routes removed\nsettings-title = Settings\nsettings-intro = Schema-driven settings with the complete provenance chain from compiled defaults to session overrides.\nsettings-schema-form = Schema-driven settings form\nsettings-save-preview = Stage settings preview\nsettings-saved-preview = Settings preview staged; use Network plan/apply to apply changes.\nsettings-save = Save settings\nsettings-saved = Settings saved.\nsettings-provenance = Provenance chain\nsettings-provenance-caption = Value provenance\nsettings-value = Effective value\nsettings-key = Key\nsettings-all-provenance = All effective key provenance\nsettings-all-caption = Complete configuration explanation\nsettings-no-provenance = No effective value is available for this key.\ndocs-title = Docs\ndocs-version = Pinned documentation for build { $version }.\ndocs-toc-label = Documentation sections\ndocs-intro = Versioned in-app documentation at build-pinned anchors.\ndocs-pinned-anchor = Showing pinned anchor: { $anchor }\ndiagnostics-update = Signed release update\ndiagnostics-update-intro = Verify a signed release manifest and apply its artifact through the daemon A/B slots. Plan checks signatures, channel, anti-rollback counter, and digests before any slot changes.\ndiagnostics-update-manifest = Signed manifest JSON\ndiagnostics-update-manifest-required = Enter the signed release manifest JSON before planning.\ndiagnostics-update-artifact = Artifact path on daemon host\ndiagnostics-update-artifact-required = Enter the local artifact path on the daemon host before applying.\ndiagnostics-update-plan-button = Plan update\ndiagnostics-update-plan-missing = Plan a signed release update before applying it.\ndiagnostics-update-plan-stale = The manifest changed after planning; plan the update again.\ndiagnostics-update-plan-ready = Update plan ready for { $release }.\ndiagnostics-update-plan-result = Verified update plan\ndiagnostics-update-result = Update result\ndiagnostics-update-release = Release\ndiagnostics-update-channel = Channel\ndiagnostics-update-action = Action\ndiagnostics-update-stored-counter = Stored counter\ndiagnostics-update-proposed-counter = Proposed counter\ndiagnostics-update-health-check = Health check required\ndiagnostics-update-current-release = Current release\ndiagnostics-update-none = None\ndiagnostics-update-diff = Plan diff\ndiagnostics-update-field = Field\ndiagnostics-update-previous = Previous\ndiagnostics-update-next = Proposed\ndiagnostics-update-confirm = I reviewed the plan and confirm slot activation or rollback.\ndiagnostics-update-apply-button = Apply update\ndiagnostics-update-applied = Update activated in slot { $slot } as { $release } counter { $counter }.\ndiagnostics-update-rolled-back = Update rolled back; slot { $slot } failed health checks. Cause: { $cause }.\ndiagnostics-update-activated = Activated\ndiagnostics-update-slot = Slot\ndiagnostics-update-release-id = Release ID\ndiagnostics-update-counter = Counter\ndiagnostics-update-previous-release = Previous release\ndiagnostics-update-cause = Cause\ndiagnostics-update-unknown-cause = unknown cause\ndiagnostics-system = Service diagnostics\ndiagnostics-service = Active service\ndiagnostics-process = Process\ndiagnostics-state-dir = State directory\ndiagnostics-session-file = Session file\ndiagnostics-workloads-count = Workloads\ndiagnostics-subscribers = Event subscribers\ndiagnostics-telemetry = Telemetry mode\ndiagnostics-qlog-counters = qlog retention\ndiagnostics-subsystems = Subsystems\ndiagnostics-subsystem = Subsystem\ndiagnostics-status = Status\ndiagnostics-detail = Detail\ndiagnostics-metrics = Metrics\ndiagnostics-metrics-caption = Collected service, runtime, update, and OS metrics\ndiagnostics-metric = Metric\ndiagnostics-labels = Labels\ndiagnostics-sources = Applications and sources\ndiagnostics-sources-intro = Aggregate view of the desktop shell, daemon, role services, and optional configured service probes.\ndiagnostics-shell = Desktop shell\ndiagnostics-probes = Service probes\ndiagnostics-probes-count = Configured probes\ndiagnostics-no-probes = No external service probes are configured.\ndiagnostics-probe = Service\ndiagnostics-update-source = Update source configured\ndiagnostics-update-manifest-url = Signed manifest URL\ndiagnostics-update-artifact-url = Artifact URL on daemon host\ndiagnostics-update-source-exclusive = Use either signed manifest JSON or a manifest URL, not both.\ndiagnostics-update-artifact-exclusive = Use either an artifact path or an artifact URL, not both.\ndiagnostics-support-prepare = Prepare redacted bundle\ndiagnostics-support-preview = Redacted bundle preview\ndiagnostics-support-digest = Digest (SHA-384)\ndiagnostics-support-artifacts = Artifacts\ndiagnostics-support-redactions = Redactions\ndiagnostics-support-ready = Ready for approval\ndiagnostics-support-reviewer = Reviewer\ndiagnostics-support-reviewer-required = Enter the reviewer identifier before writing the bundle.\ndiagnostics-support-write = Write approved bundle\ndiagnostics-support-written = Approved bundle written\ndiagnostics-support-output = Output directory\ndiagnostics-support-manifest = Manifest path\ndiagnostics-support-preview-ready = Support bundle preview prepared for review.\ndiagnostics-support-preview-required = Prepare a redacted support bundle before writing it.\ndiagnostics-support-written-ready = Approved support bundle written to the state directory.\nsettings-kind = Kind\nsettings-default = Default\nsettings-no-changes = Change at least one setting before staging.\nsettings-invalid-value = Invalid value for { $key }.\nsettings-staged = Staged value: { $value }\ntransfer-id = Transfer ID\ntransfer-state = State\ntransfer-progress = Progress\ndiagnostics-none = No entries available.\nplugin-fuel-header = Fuel\nplan-stale = Inputs changed while planning; plan again.\nradio-card = External radio modem\nradio-card-caption = Radio subsystem and configuration\n\nmessages-card = Messages\nmessages-intro = Send across envelopes automatically. Constrained E0 links queue store-and-forward parcels, broadband links use direct streams, and relays convert between them.\nmessages-local-id = Local identity\nmessages-store-location = Store-and-forward location\nmessages-store-usage = Store-and-forward usage\nmessages-destination-label = Destination\nmessages-body-label = Message\nmessages-expiry = Store-and-forward expiry\nmessages-expiry-label = Expiry override (seconds, 0 = default)\nmessages-send = Send message\nmessages-required = Enter a destination and message body before sending.\nmessages-sent = Message { $id } queued over { $envelope }.\nmessages-empty = No messages yet.\nmessages-caption = Inbound, outbound, and relayed messages\nmessages-direction = Direction\nmessages-source = Source\nmessages-destination = Destination\nmessages-envelope = Envelope\nmessages-status = Status\nmessages-body = Body\n\ndiagnostics-fastpath-sessions = Fast-path tunnels\ndiagnostics-fastpath-caption = Authenticated QUIC sessions\ndiagnostics-fastpath-session = Session\ndiagnostics-fastpath-path = Path\ndiagnostics-fastpath-remote = Remote\ndiagnostics-fastpath-tun = TUN\ndiagnostics-fastpath-datagrams = Datagrams to/from QUIC\n\ndiagnostics-mesh-paths = Mesh paths\ndiagnostics-mesh-paths-caption = Learned next-hop routes\ndiagnostics-mesh-destination = Destination\ndiagnostics-mesh-next-hop = Next hop\ndiagnostics-mesh-interface = Interface\ndiagnostics-mesh-hops = Hops\ndiagnostics-mesh-expires = Expires (ms)\n\ndiagnostics-resource-transfers = Resource transfers\ndiagnostics-resource-transfers-caption = Constrained resource progress\ndiagnostics-resource-id = Resource\ndiagnostics-resource-direction = Direction\ndiagnostics-resource-state = State\ndiagnostics-resource-progress = Chunks\ndiagnostics-resource-bytes = Bytes\n\ndiagnostics-telemetry-consent = Telemetry consent\ndiagnostics-telemetry-active = Active\ndiagnostics-telemetry-private = Private export\ndiagnostics-telemetry-public = Public publication\ndiagnostics-telemetry-fields = Public fields\ndiagnostics-telemetry-expires = Expires (ms)\ndiagnostics-telemetry-digest = Scope digest\ndiagnostics-telemetry-enable-private = Enable private export\ndiagnostics-telemetry-enable-public = Enable public publication\ndiagnostics-telemetry-fields-input = Public fields (comma-separated)\ndiagnostics-telemetry-expires-at = Consent expires (ms)\ndiagnostics-telemetry-authorization-expires = Authorization expires (ms)\ndiagnostics-telemetry-step-up = Owner step-up confirmed\ndiagnostics-telemetry-grant = Grant consent\ndiagnostics-telemetry-revoke = Revoke consent\ndiagnostics-telemetry-granted = Telemetry consent granted\ndiagnostics-telemetry-revoked = Telemetry consent revoked\ndiagnostics-telemetry-step-up-required = Owner step-up confirmation is required\n\ndiagnostics-support-inbox = Support inbox\ndiagnostics-support-inbox-id = Inbox ID\ndiagnostics-support-pending = Pending bundles\ndiagnostics-support-invites = Active invites\ndiagnostics-support-readers = Authorized readers\n\ndiagnostics-support-recipient = Recipient reader ID\ndiagnostics-support-code = Verification code\ndiagnostics-support-ttl-hours = Lifetime (hours)\ndiagnostics-support-invite-create = Create invite\ndiagnostics-support-invite-created = Invite created\ndiagnostics-support-reader-id = Reader ID\ndiagnostics-support-reader-scopes = Scopes (comma-separated)\ndiagnostics-support-reader-authorize = Authorize reader\ndiagnostics-support-reader-authorized = Reader authorized\ndiagnostics-support-reader-revoke = Revoke reader\ndiagnostics-support-reader-revoked = Reader revoked\ndiagnostics-telemetry-ingest = Telemetry ingest\ndiagnostics-telemetry-ingest-running = Running\ndiagnostics-telemetry-ingest-listen = Listen\ndiagnostics-telemetry-ingest-window = Window (ms)\ndiagnostics-telemetry-ingest-threshold = Threshold\ndiagnostics-telemetry-ingest-requests = Requests\ndiagnostics-telemetry-ingest-accepted = Accepted\ndiagnostics-telemetry-ingest-rejected = Rejected\n\ndiagnostics-support-bundle-id = Bundle ID\ndiagnostics-support-bundle-list = List bundles\ndiagnostics-support-bundle-read = Read bundle\ndiagnostics-support-bundle-read-state = Read\ndiagnostics-support-bundle-sender = Sender\ndiagnostics-support-bundle-size = Size\ndiagnostics-support-bundle-envelope = Agent bundle envelope\ndiagnostics-support-bundle-digest = Digest\ndiagnostics-support-bundle-untrusted = Untrusted content\ndiagnostics-support-bundle-tools = Tool calls allowed\ndiagnostics-support-bundle-respond = Reply allowed\ndiagnostics-support-bundle-notice = Notice\n",
  "fr": "# Machine-generated translation; pending human review.\n# quantlinks control plane UI catalog (fr)\napp-title = plan de contr\xF4le quantlinks\nskip-content = Aller au contenu principal\nnav-label = Navigation principale\nnav-overview = Vue d\u2019ensemble\nnav-connect = Connexion\nnav-peers-requests = Pairs et demandes\nnav-transfers = Transferts\nnav-sites = Sites\nnav-media = M\xE9dias\nnav-plugins = Greffons\nnav-network = R\xE9seau\nnav-policy = Politique\nnav-resilience = R\xE9silience\nnav-diagnostics = Diagnostics\nnav-settings = Param\xE8tres\nnav-docs = Documentation\nlocale-label = Langue\nlocale-en = English\nlocale-fr = Fran\xE7ais\nlocale-zh-CN = \u7B80\u4F53\u4E2D\u6587\nlocale-ar = \u0627\u0644\u0639\u0631\u0628\u064A\u0629\nlocale-es = Espa\xF1ol\nlocale-pseudo = Pseudo-locale\nlocale-changed = Langue modifi\xE9e.\nhelp-link-aria = Ouvrir l\u2019aide pour { $control }\nloading = Chargement des donn\xE9es du plan de contr\xF4le\u2026\nrefresh = Actualiser\nrefreshed = \xC9tat actualis\xE9.\nconfirm-required = Une confirmation est requise avant cette action.\nyes = Oui\nno = Non\ncompliant = conforme\nnon-compliant = non conforme\ncontact-window-active = active\ncontact-window-closed = ferm\xE9e\nfooter-renderer-boundary = Le moteur de rendu est un client sans privil\xE8ges : aucune cl\xE9 n\u2019est d\xE9tenue ici et tous les appels passent par l\u2019interface locale net-api.\nfooter-build = Build { $version } \xB7 documentation int\xE9gr\xE9e versionn\xE9e\nconnection-status-aria = \xC9tat de connexion : { $state }\nconnection-direct = Directe\nconnection-relay = Relais\nconnection-degraded = D\xE9grad\xE9e\nconnection-blocked = Bloqu\xE9e\noverview-title = Vue d\u2019ensemble\noverview-intro = R\xF4le du n\u0153ud, pr\xE9r\xE9glage actif, \xE9tat de la suite et t\xE9l\xE9m\xE9trie des chemins en direct depuis l\u2019API de gestion locale.\noverview-status-card = \xC9tat du n\u0153ud\noverview-role = R\xF4le\noverview-preset = Pr\xE9r\xE9glage actif\noverview-generation = G\xE9n\xE9ration de configuration\noverview-envelope = Enveloppe\noverview-connection = Connexion\noverview-peers = Pairs\nactive-peers = { $count ->\n    [one] { $count } pair actif\n   *[other] { $count } pairs actifs\n}\noverview-queue = Profondeur de file\noverview-airtime = Utilisation du temps d\u2019antenne\noverview-suite = Suite\noverview-contact-window = Fen\xEAtre de contact\noverview-duty-cycle = \xC9tat du cycle de service : { $state }.\noverview-paths = D\xE9bit et RTT par chemin\noverview-paths-caption = Chemins de pairs actifs\noverview-no-paths = Aucun \xE9v\xE9nement de chemin de pair observ\xE9.\noverview-peer = Pair\noverview-path = Chemin\noverview-kind = Type\noverview-rtt = RTT\noverview-throughput = D\xE9bit\nconnect-title = Connexion\nconnect-description = Choisissez un pr\xE9r\xE9glage d\u2019intention. Chaque pr\xE9r\xE9glage explique ce qu\u2019il prot\xE8ge et ce qu\u2019il expose avant toute planification.\nconnect-preset-label = Pr\xE9r\xE9glage\nconnect-presets-card = Pr\xE9r\xE9glages d\u2019intention\nconnect-preset-fast-transfer = Transfert rapide\nconnect-preset-private-browse = Navigation priv\xE9e\nconnect-preset-anonymous = Anonyme\nconnect-preset-lan-mesh = Maillage local\nconnect-preset-field = Terrain\nconnect-preset-deep-space = Espace lointain\nconnect-protection-fast-transfer = Maximise le d\xE9bit avec QUIC direct et multichemin tout en r\xE9v\xE9lant les adresses des pairs directs.\nconnect-protection-private-browse = Isole le trafic superpos\xE9 du DNS public et l\u2019achemine via des pairs de confiance.\nconnect-protection-anonymous = Achemine par des gardes superpos\xE9s pour r\xE9duire la corr\xE9lation par observation ; le d\xE9bit est volontairement r\xE9duit.\nconnect-protection-lan-mesh = Garde le trafic sur le segment de maillage local sans d\xE9couverte publique.\nconnect-protection-field = S\xE9lectionne le plan de parcelles E0 et le comportement de relais contraint ; les m\xE9dias en direct et le VPN TUN sont indisponibles.\nconnect-protection-deep-space = S\xE9lectionne des fen\xEAtres de contact asynchrones et une livraison espace lointain ; les m\xE9dias bidirectionnels ne sont pas propos\xE9s.\nconnect-select-preset = S\xE9lectionner le pr\xE9r\xE9glage { $preset }\nconnect-preset-changed = Aper\xE7u du pr\xE9r\xE9glage d\xE9fini sur { $preset }.\nconnect-preset-applied = Pr\xE9r\xE9glage appliqu\xE9 : { $preset }.\npeers-title = Pairs et demandes\npeers-intro = Les d\xE9l\xE9gations de capacit\xE9s en attente s\u2019affichent sous forme d\u2019aper\xE7us d\u2019effet avec provenance et r\xE9vocation limit\xE9e.\npeers-summary-card = R\xE9sum\xE9 des pairs\nrequests-title = Bo\xEEte de r\xE9ception des d\xE9l\xE9gations\nrequests-intro = Examinez l\u2019effet, la cha\xEEne de provenance et la port\xE9e avant d\u2019accorder l\u2019autorit\xE9. L\u2019examen d\u2019une demande ne r\xE9v\xE8le jamais de jeton brut.\nrequests-empty = Aucune demande de d\xE9l\xE9gation en attente.\ndelegation-count = { $count ->\n    [one] { $count } d\xE9l\xE9gation en attente\n   *[other] { $count } d\xE9l\xE9gations en attente\n}\ndelegation-card-label = Demande de d\xE9l\xE9gation de { $requester }\ngranted-by = { $name } { $gender ->\n    [masculine] (il/lui)\n    [feminine] (elle/elle)\n   *[other] (iel)\n}\ndelegation-effect-preview = Aper\xE7u de l\u2019effet\ndelegation-effect-read-files = Peut lire { $resource } jusqu\u2019\xE0 { $expires }.\ndelegation-effect-send-media = Peut envoyer et recevoir { $resource } jusqu\u2019\xE0 { $expires }.\ndelegation-effect-write-site = Peut publier des mises \xE0 jour vers { $resource } jusqu\u2019\xE0 { $expires }.\nexpires-relative = Expire { $relative }.\ndelegation-provenance = Cha\xEEne de provenance\nprovenance-root = Session racine : { $signer }\nprovenance-device = D\xE9l\xE9gation d\u2019appareil : { $signer }\nprovenance-plugin = Demande de greffon : { $signer }\ndelegation-scopes = Capacit\xE9s limit\xE9es\ndelegation-no-raw = Les jetons bruts et le mat\xE9riel de cl\xE9 ne sont jamais affich\xE9s ici.\nrequest-developer-disclosure = Divulgation d\xE9veloppeur (encodages et CID)\nrequest-encoding = Encodage\nrequest-cid = CID\nrequest-byte-range = Plage d\u2019octets\ndelegation-revoke = R\xE9voquer cette d\xE9l\xE9gation\ndelegation-revoked-status = D\xE9l\xE9gation r\xE9voqu\xE9e ; toute utilisation future est imm\xE9diatement bloqu\xE9e.\ndelegation-revoke-failed = Le d\xE9mon n\u2019a pas r\xE9voqu\xE9 cette d\xE9l\xE9gation.\ndelegation-revoked-count = { $count ->\n    [one] { $count } d\xE9l\xE9gation r\xE9voqu\xE9e dans cette session.\n   *[other] { $count } d\xE9l\xE9gations r\xE9voqu\xE9es dans cette session.\n}\ntransfers-title = Transferts\nworkloads-caption = Charges de travail supervis\xE9es\nworkloads-empty = Aucune charge de travail de ce type.\nworkload-id = Identifiant\nworkload-kind = Type\nworkload-state = \xC9tat\nworkload-cause = Cause terminale\nworkload-restarts = Red\xE9marrages\nsites-title = Sites\nsites-config-card = Provenance de la configuration des sites\nmedia-title = M\xE9dias\nmedia-sessions-card = Sessions multim\xE9dias\nmedia-sessions-caption = Sessions multim\xE9dias observ\xE9es\nmedia-session = Session\nmedia-kind = Type\nmedia-state = \xC9tat\nmedia-bitrate = D\xE9bit (bit/s)\nplugins-title = Greffons\nplugins-accounting-card = Port\xE9e du jeton et comptabilit\xE9 des ressources des greffons\nplugins-accounting-intro = Chaque greffon s\u2019ex\xE9cute avec un jeton limit\xE9 et une comptabilit\xE9 explicite du carburant, de la m\xE9moire et du disque.\nplugins-accounting-caption = Comptabilit\xE9 des greffons\nplugin-token-scope = Port\xE9e du jeton\nplugin-memory = M\xE9moire\nplugin-disk = Disque\nplugin-fuel = { $fuel } carburant\nplugin-scope-read = lecture seule\nplugin-accounting-unavailable = La comptabilit\xE9 du greffon est indisponible.\nnetwork-title = R\xE9seau\nnetwork-config-card = Cl\xE9s r\xE9seau, routage, r\xE9solveur et VPN effectives\nnetwork-config-caption = Configuration r\xE9seau avec provenance\nnetwork-kill-switch-card = Interrupteur de s\xE9curit\xE9\nnetwork-kill-switch = Interrupteur de s\xE9curit\xE9\nnetwork-kill-switch-explainer = L\u2019interrupteur est li\xE9 \xE0 la vivacit\xE9 du tunnel et r\xE9pare l\u2019\xE9tat du pare-feu \xE0 la reconnexion.\nnetwork-kill-switch-on = Interrupteur activ\xE9 dans cette proposition.\nnetwork-kill-switch-off = Interrupteur d\xE9sactiv\xE9 dans cette proposition.\nnetwork-emergency-card = Arr\xEAt d\u2019urgence\nnetwork-emergency-stop = Arr\xEAt d\u2019urgence\nnetwork-emergency-confirm = Je confirme que l\u2019arr\xEAt d\u2019urgence peut d\xE9monter les tunnels et restaurer le r\xE9seau h\xF4te.\nnetwork-emergency-complete = Arr\xEAt d\u2019urgence termin\xE9.\nnetwork-emergency-incomplete = Arr\xEAt d\u2019urgence termin\xE9 avec des \xE9tapes incompl\xE8tes.\nnetwork-plan-card = Planifier et appliquer la configuration\nnetwork-plan-diff = Correctif TOML souhait\xE9\nnetwork-plan-button = Planifier la configuration\nnetwork-plan-ready = Plan de configuration pr\xEAt \xE0 \xEAtre examin\xE9.\nnetwork-plan-missing = Planifiez une modification de configuration avant de l\u2019appliquer.\nnetwork-plan-generations = G\xE9n\xE9ration\nnetwork-plan-airtime = Temps d\u2019antenne pr\xE9vu\nnetwork-airtime-ms = { $value } ms\nnetwork-plan-torn-sessions = Sessions ferm\xE9es\nnetwork-plan-torn-tunnels = Tunnels ferm\xE9s\nnetwork-plan-envelopes = Enveloppes concern\xE9es\nnetwork-plan-suite = Implications de suite\nnetwork-plan-contact = Implications du plan de contact\nnetwork-plan-changes = Modifications de configuration typ\xE9es\nnetwork-plan-class = Classe\nnetwork-plan-kind = Type\nnetwork-plan-old = Valeur pr\xE9c\xE9dente\nnetwork-plan-new = Nouvelle valeur\nnetwork-confirm-apply = Je confirme avoir examin\xE9 le plan et j\u2019autorise son application.\nnetwork-apply-button = Appliquer la configuration\nnetwork-applied = Configuration appliqu\xE9e \xE0 la g\xE9n\xE9ration { $generation }.\noperation-latest-card = Derni\xE8re op\xE9ration\noperation-id = Op\xE9ration\noperation-kind = Type\noperation-state = \xC9tat\noperation-progress = Progression\npolicy-title = Politique\npolicy-intro = Provenance du paquet de politique effectif et \xE9tat de la suite cryptographique.\npolicy-suite-card = \xC9tat de la suite\ncrypto-suite-id = ID de suite\ncrypto-suite-state = \xC9tat de la suite\npolicy-provenance = Provenance de la politique\npolicy-config-card = Entr\xE9es de configuration de politique\npolicy-config-caption = Cl\xE9s de politique avec provenance\nresilience-title = R\xE9silience\nresilience-intro = Mode de livraison, plan de contact et estimations de livraison sur lien contraint.\nresilience-config-card = Configuration de r\xE9silience et de plan de contact\nresilience-config-caption = Cl\xE9s de r\xE9silience avec provenance\nresilience-estimates-card = Estimations de livraison\nresilience-delivery-caption = Estimations de livraison des transferts\nresilience-eta = Livraison pr\xE9vue\nresilience-no-estimates = Aucune estimation de transfert disponible.\nresilience-contact-card = \xC9tat du plan de contact\nresilience-contact-window = Fen\xEAtre de contact\ndiagnostics-title = Diagnostics\ndiagnostics-intro = Consultez les \xE9v\xE9nements qlog, v\xE9rifiez le budget de liaison, ex\xE9cutez le test de fuite, examinez un paquet d\u2019assistance caviard\xE9 et utilisez la r\xE9paration doctor.\ndiagnostics-qlog = Visionneuse qlog\ndiagnostics-qlog-caption = Fin de journal born\xE9e\ndiagnostics-sequence = S\xE9quence\ndiagnostics-time = Heure\ndiagnostics-level = Niveau\ndiagnostics-message = Message\ndiagnostics-link-budget = Budget de liaison\ndiagnostics-link-budget-caption = Budget de liaison et cl\xE9s de r\xE9silience\ndiagnostics-airtime = Temps d\u2019antenne\ndiagnostics-duty-cycle = Cycle de service\ndiagnostics-leak-test = Test de fuite du r\xE9solveur\ndiagnostics-run-leak-test = Ex\xE9cuter le test de fuite\ndiagnostics-leak-not-run = Le test de fuite n\u2019a pas \xE9t\xE9 ex\xE9cut\xE9 dans cette session.\ndiagnostics-leak-clean = Test de fuite r\xE9ussi : le trafic du r\xE9solveur est contenu.\ndiagnostics-leak-leaking = \xC9chec du test de fuite : un ou plusieurs contr\xF4les de confinement ont \xE9chou\xE9.\ndiagnostics-support-bundle = Examen du paquet d\u2019assistance\ndiagnostics-redacted = Caviard\xE9 par d\xE9faut : mat\xE9riel de cl\xE9, jetons, charges utiles en clair et adresses des pairs.\ndiagnostics-review-bundle = J\u2019ai examin\xE9 le paquet d\u2019assistance caviard\xE9 avant l\u2019export.\ndiagnostics-export-bundle = Exporter le paquet d\u2019assistance\ndiagnostics-bundle-exported = Paquet d\u2019assistance export\xE9 vers { $path }.\ndiagnostics-bundle-export-blocked = Examinez le paquet d\u2019assistance caviard\xE9 avant l\u2019export.\ndiagnostics-doctor = Doctor\ndiagnostics-doctor-inspect = Inspecter l\u2019\xE9tat r\xE9seau\ndiagnostics-doctor-repair = R\xE9parer l\u2019\xE9tat r\xE9seau\ndiagnostics-confirm-repair = Je confirme que la r\xE9paration doctor peut modifier l\u2019\xE9tat r\xE9seau de l\u2019h\xF4te.\ndiagnostics-doctor-ready = R\xE9sultat doctor mis \xE0 jour.\ndiagnostics-doctor-not-run = Doctor n\u2019a pas \xE9t\xE9 ex\xE9cut\xE9 dans cette session.\ndiagnostics-healthy = Sain\ndiagnostics-restored = Restaur\xE9 depuis le journal\ndiagnostics-restored-generation = G\xE9n\xE9ration restaur\xE9e\ndiagnostics-orphan-routes = Routes orphelines supprim\xE9es\nsettings-title = Param\xE8tres\nsettings-intro = Param\xE8tres g\xE9n\xE9r\xE9s par sch\xE9ma avec la cha\xEEne de provenance compl\xE8te, des valeurs par d\xE9faut compil\xE9es aux substitutions de session.\nsettings-schema-form = Formulaire de param\xE8tres g\xE9n\xE9r\xE9 par sch\xE9ma\nsettings-save-preview = Pr\xE9parer l\u2019aper\xE7u des param\xE8tres\nsettings-saved-preview = Aper\xE7u des param\xE8tres pr\xE9par\xE9 ; utilisez Plan/Appliquer dans R\xE9seau pour appliquer les modifications.\nsettings-save = Enregistrer les param\xE8tres\nsettings-saved = Param\xE8tres enregistr\xE9s.\nsettings-provenance = Cha\xEEne de provenance\nsettings-provenance-caption = Provenance de la valeur\nsettings-value = Valeur effective\nsettings-key = Cl\xE9\nsettings-all-provenance = Provenance de toutes les cl\xE9s effectives\nsettings-all-caption = Explication compl\xE8te de la configuration\nsettings-no-provenance = Aucune valeur effective n\u2019est disponible pour cette cl\xE9.\ndocs-title = Documentation\ndocs-version = Documentation \xE9pingl\xE9e pour la build { $version }.\ndocs-toc-label = Sections de documentation\ndocs-intro = Documentation int\xE9gr\xE9e et versionn\xE9e \xE0 des ancres \xE9pingl\xE9es sur la build.\ndocs-pinned-anchor = Affichage de l\u2019ancre \xE9pingl\xE9e : { $anchor }\ndiagnostics-update = Mise \xE0 jour sign\xE9e\ndiagnostics-update-intro = V\xE9rifiez un manifeste de version sign\xE9 et appliquez son artefact via les emplacements A/B du daemon. La planification v\xE9rifie les signatures, le canal, le compteur anti-retour et les empreintes avant toute modification d\u2019emplacement.\ndiagnostics-update-manifest = JSON du manifeste sign\xE9\ndiagnostics-update-manifest-required = Saisissez le JSON du manifeste de version sign\xE9 avant de planifier.\ndiagnostics-update-artifact = Chemin de l\u2019artefact sur l\u2019h\xF4te du daemon\ndiagnostics-update-artifact-required = Saisissez le chemin local de l\u2019artefact sur l\u2019h\xF4te du daemon avant d\u2019appliquer.\ndiagnostics-update-plan-button = Planifier la mise \xE0 jour\ndiagnostics-update-plan-missing = Planifiez une mise \xE0 jour de version sign\xE9e avant de l\u2019appliquer.\ndiagnostics-update-plan-stale = Le manifeste a chang\xE9 apr\xE8s la planification ; replanifiez la mise \xE0 jour.\ndiagnostics-update-plan-ready = Plan de mise \xE0 jour pr\xEAt pour { $release }.\ndiagnostics-update-plan-result = Plan de mise \xE0 jour v\xE9rifi\xE9\ndiagnostics-update-result = R\xE9sultat de la mise \xE0 jour\ndiagnostics-update-release = Version\ndiagnostics-update-channel = Canal\ndiagnostics-update-action = Action\ndiagnostics-update-stored-counter = Compteur enregistr\xE9\ndiagnostics-update-proposed-counter = Compteur propos\xE9\ndiagnostics-update-health-check = V\xE9rification de sant\xE9 requise\ndiagnostics-update-current-release = Version active\ndiagnostics-update-none = Aucun\ndiagnostics-update-diff = Diff\xE9rences du plan\ndiagnostics-update-field = Champ\ndiagnostics-update-previous = Pr\xE9c\xE9dent\ndiagnostics-update-next = Propos\xE9\ndiagnostics-update-confirm = J\u2019ai examin\xE9 le plan et je confirme l\u2019activation ou le retour arri\xE8re de l\u2019emplacement.\ndiagnostics-update-apply-button = Appliquer la mise \xE0 jour\ndiagnostics-update-applied = Mise \xE0 jour activ\xE9e dans l\u2019emplacement { $slot } en tant que { $release }, compteur { $counter }.\ndiagnostics-update-rolled-back = Mise \xE0 jour restaur\xE9e ; l\u2019emplacement { $slot } a \xE9chou\xE9 aux contr\xF4les de sant\xE9. Cause : { $cause }.\ndiagnostics-update-activated = Activ\xE9\ndiagnostics-update-slot = Emplacement\ndiagnostics-update-release-id = ID de version\ndiagnostics-update-counter = Compteur\ndiagnostics-update-previous-release = Version pr\xE9c\xE9dente\ndiagnostics-update-cause = Cause\ndiagnostics-update-unknown-cause = cause inconnue\ndiagnostics-system = Diagnostics du service\ndiagnostics-service = Service actif\ndiagnostics-process = Processus\ndiagnostics-state-dir = R\xE9pertoire d\u2019\xE9tat\ndiagnostics-session-file = Fichier de session\ndiagnostics-workloads-count = Charges de travail\ndiagnostics-subscribers = Abonn\xE9s aux \xE9v\xE9nements\ndiagnostics-telemetry = Mode de t\xE9l\xE9m\xE9trie\ndiagnostics-qlog-counters = R\xE9tention qlog\ndiagnostics-subsystems = Sous-syst\xE8mes\ndiagnostics-subsystem = Sous-syst\xE8me\ndiagnostics-status = \xC9tat\ndiagnostics-detail = D\xE9tail\ndiagnostics-metrics = M\xE9triques\ndiagnostics-metrics-caption = M\xE9triques collect\xE9es du service, du runtime, des mises \xE0 jour et du syst\xE8me\ndiagnostics-metric = M\xE9trique\ndiagnostics-labels = \xC9tiquettes\ndiagnostics-sources = Applications et sources\ndiagnostics-sources-intro = Vue agr\xE9g\xE9e du shell de bureau, du daemon, des services de r\xF4le et des sondes optionnelles.\ndiagnostics-shell = Shell de bureau\ndiagnostics-probes = Sondes de service\ndiagnostics-probes-count = Sondes configur\xE9es\ndiagnostics-no-probes = Aucune sonde de service externe n\u2019est configur\xE9e.\ndiagnostics-probe = Service\ndiagnostics-update-source = Source de mise \xE0 jour configur\xE9e\ndiagnostics-update-manifest-url = URL du manifeste sign\xE9\ndiagnostics-update-artifact-url = URL de l\u2019artefact sur l\u2019h\xF4te du daemon\ndiagnostics-update-source-exclusive = Utilisez soit le JSON du manifeste sign\xE9, soit une URL de manifeste, pas les deux.\ndiagnostics-update-artifact-exclusive = Utilisez soit un chemin d\u2019artefact, soit une URL d\u2019artefact, pas les deux.\ndiagnostics-support-prepare = Pr\xE9parer le paquet caviard\xE9\ndiagnostics-support-preview = Aper\xE7u du paquet caviard\xE9\ndiagnostics-support-digest = Empreinte (SHA-384)\ndiagnostics-support-artifacts = Artefacts\ndiagnostics-support-redactions = Caviardages\ndiagnostics-support-ready = Pr\xEAt pour approbation\ndiagnostics-support-reviewer = R\xE9viseur\ndiagnostics-support-reviewer-required = Saisissez l\u2019identifiant du r\xE9viseur avant d\u2019\xE9crire le paquet.\ndiagnostics-support-write = \xC9crire le paquet approuv\xE9\ndiagnostics-support-written = Paquet approuv\xE9 \xE9crit\ndiagnostics-support-output = R\xE9pertoire de sortie\ndiagnostics-support-manifest = Chemin du manifeste\ndiagnostics-support-preview-ready = Aper\xE7u du paquet d\u2019assistance pr\xEAt pour examen.\ndiagnostics-support-preview-required = Pr\xE9parez un paquet d\u2019assistance caviard\xE9 avant de l\u2019\xE9crire.\ndiagnostics-support-written-ready = Paquet d\u2019assistance approuv\xE9 \xE9crit dans le r\xE9pertoire d\u2019\xE9tat.\nsettings-kind = Type\nsettings-default = Valeur par d\xE9faut\nsettings-no-changes = Modifiez au moins un param\xE8tre avant de le pr\xE9parer.\nsettings-invalid-value = Valeur non valide pour { $key }.\nsettings-staged = Valeur pr\xE9par\xE9e : { $value }\ntransfer-id = ID de transfert\ntransfer-state = \xC9tat\ntransfer-progress = Progression\ndiagnostics-none = Aucune entr\xE9e disponible.\nplugin-fuel-header = Carburant\nplan-stale = Les entr\xE9es ont chang\xE9 pendant la planification ; planifiez \xE0 nouveau.\nradio-card = Modem radio externe\nradio-card-caption = Sous-syst\xE8me et configuration radio\n\nmessages-card = Messages\nmessages-intro = Envoyez automatiquement selon les enveloppes. Les liens E0 contraints mettent en file les colis de stockage-retransmission, les liens large bande utilisent des flux directs et les relais effectuent la conversion entre eux.\nmessages-local-id = Identit\xE9 locale\nmessages-store-location = Emplacement de stockage-retransmission\nmessages-store-usage = Utilisation du stockage-retransmission\nmessages-destination-label = Destination\nmessages-body-label = Message\nmessages-expiry = Expiration du stockage-retransmission\nmessages-expiry-label = D\xE9rogation d\u2019expiration (secondes, 0 = valeur par d\xE9faut)\nmessages-send = Envoyer le message\nmessages-required = Saisissez une destination et le corps du message avant l\u2019envoi.\nmessages-sent = Message { $id } mis en file via { $envelope }.\nmessages-empty = Aucun message pour le moment.\nmessages-caption = Messages entrants, sortants et relay\xE9s\nmessages-direction = Direction\nmessages-source = Source\nmessages-destination = Destination\nmessages-envelope = Enveloppe\nmessages-status = Statut\nmessages-body = Corps\n\ndiagnostics-fastpath-sessions = Tunnels rapides\ndiagnostics-fastpath-caption = Sessions QUIC authentifi\xE9es\ndiagnostics-fastpath-session = Session\ndiagnostics-fastpath-path = Chemin\ndiagnostics-fastpath-remote = Distant\ndiagnostics-fastpath-tun = TUN\ndiagnostics-fastpath-datagrams = Datagrammes vers/depuis QUIC\n\ndiagnostics-mesh-paths = Chemins du maillage\ndiagnostics-mesh-paths-caption = Routes de saut suivant apprises\ndiagnostics-mesh-destination = Destination\ndiagnostics-mesh-next-hop = Saut suivant\ndiagnostics-mesh-interface = Interface\ndiagnostics-mesh-hops = Sauts\ndiagnostics-mesh-expires = Expiration (ms)\n\ndiagnostics-resource-transfers = Transferts de ressources\ndiagnostics-resource-transfers-caption = Progression des ressources contraintes\ndiagnostics-resource-id = Ressource\ndiagnostics-resource-direction = Sens\ndiagnostics-resource-state = \xC9tat\ndiagnostics-resource-progress = Blocs\ndiagnostics-resource-bytes = Octets\n\ndiagnostics-telemetry-consent = Consentement t\xE9l\xE9m\xE9trie\ndiagnostics-telemetry-active = Actif\ndiagnostics-telemetry-private = Export priv\xE9\ndiagnostics-telemetry-public = Publication publique\ndiagnostics-telemetry-fields = Champs publics\ndiagnostics-telemetry-expires = Expiration (ms)\ndiagnostics-telemetry-digest = Empreinte de port\xE9e\ndiagnostics-telemetry-enable-private = Activer l'export priv\xE9\ndiagnostics-telemetry-enable-public = Activer la publication publique\ndiagnostics-telemetry-fields-input = Champs publics (s\xE9par\xE9s par des virgules)\ndiagnostics-telemetry-expires-at = Expiration du consentement (ms)\ndiagnostics-telemetry-authorization-expires = Expiration de l'autorisation (ms)\ndiagnostics-telemetry-step-up = Authentification renforc\xE9e du propri\xE9taire confirm\xE9e\ndiagnostics-telemetry-grant = Accorder le consentement\ndiagnostics-telemetry-revoke = R\xE9voquer le consentement\ndiagnostics-telemetry-granted = Consentement t\xE9l\xE9m\xE9trie accord\xE9\ndiagnostics-telemetry-revoked = Consentement t\xE9l\xE9m\xE9trie r\xE9voqu\xE9\ndiagnostics-telemetry-step-up-required = La confirmation d'authentification renforc\xE9e du propri\xE9taire est requise\n\ndiagnostics-support-inbox = Bo\xEEte de support\ndiagnostics-support-inbox-id = ID de bo\xEEte\ndiagnostics-support-pending = Colis en attente\ndiagnostics-support-invites = Invitations actives\ndiagnostics-support-readers = Lecteurs autoris\xE9s\n\ndiagnostics-support-recipient = ID du lecteur destinataire\ndiagnostics-support-code = Code de v\xE9rification\ndiagnostics-support-ttl-hours = Dur\xE9e de vie (heures)\ndiagnostics-support-invite-create = Cr\xE9er une invitation\ndiagnostics-support-invite-created = Invitation cr\xE9\xE9e\ndiagnostics-support-reader-id = ID du lecteur\ndiagnostics-support-reader-scopes = Port\xE9es (s\xE9par\xE9es par des virgules)\ndiagnostics-support-reader-authorize = Autoriser le lecteur\ndiagnostics-support-reader-authorized = Lecteur autoris\xE9\ndiagnostics-support-reader-revoke = R\xE9voquer le lecteur\ndiagnostics-support-reader-revoked = Lecteur r\xE9voqu\xE9\ndiagnostics-telemetry-ingest = Ingestion de t\xE9l\xE9m\xE9trie\ndiagnostics-telemetry-ingest-running = En cours\ndiagnostics-telemetry-ingest-listen = \xC9coute\ndiagnostics-telemetry-ingest-window = Fen\xEAtre (ms)\ndiagnostics-telemetry-ingest-threshold = Seuil\ndiagnostics-telemetry-ingest-requests = Requ\xEAtes\ndiagnostics-telemetry-ingest-accepted = Accept\xE9es\ndiagnostics-telemetry-ingest-rejected = Rejet\xE9es\n\ndiagnostics-support-bundle-id = ID du lot\ndiagnostics-support-bundle-list = Lister les lots\ndiagnostics-support-bundle-read = Lire le lot\ndiagnostics-support-bundle-read-state = Lu\ndiagnostics-support-bundle-sender = Exp\xE9diteur\ndiagnostics-support-bundle-size = Taille\ndiagnostics-support-bundle-envelope = Enveloppe agent\ndiagnostics-support-bundle-digest = Empreinte\ndiagnostics-support-bundle-untrusted = Contenu non fiable\ndiagnostics-support-bundle-tools = Appels d'outils autoris\xE9s\ndiagnostics-support-bundle-respond = R\xE9ponse autoris\xE9e\ndiagnostics-support-bundle-notice = Avis\n",
  "zh-CN": "# Machine-generated translation; pending human review.\n# quantlinks control plane UI catalog (zh-CN)\napp-title = quantlinks \u63A7\u5236\u5E73\u9762\nskip-content = \u8DF3\u5230\u4E3B\u8981\u5185\u5BB9\nnav-label = \u4E3B\u5BFC\u822A\nnav-overview = \u6982\u89C8\nnav-connect = \u8FDE\u63A5\nnav-peers-requests = \u5BF9\u7B49\u8282\u70B9\u4E0E\u8BF7\u6C42\nnav-transfers = \u4F20\u8F93\nnav-sites = \u7AD9\u70B9\nnav-media = \u5A92\u4F53\nnav-plugins = \u63D2\u4EF6\nnav-network = \u7F51\u7EDC\nnav-policy = \u7B56\u7565\nnav-resilience = \u97E7\u6027\nnav-diagnostics = \u8BCA\u65AD\nnav-settings = \u8BBE\u7F6E\nnav-docs = \u6587\u6863\nlocale-label = \u8BED\u8A00\nlocale-en = English\nlocale-fr = Fran\xE7ais\nlocale-zh-CN = \u7B80\u4F53\u4E2D\u6587\nlocale-ar = \u0627\u0644\u0639\u0631\u0628\u064A\u0629\nlocale-es = Espa\xF1ol\nlocale-pseudo = \u4F2A\u8BED\u8A00\u73AF\u5883\nlocale-changed = \u8BED\u8A00\u5DF2\u66F4\u6539\u3002\nhelp-link-aria = \u6253\u5F00 { $control } \u7684\u5E2E\u52A9\nloading = \u6B63\u5728\u52A0\u8F7D\u63A7\u5236\u5E73\u9762\u6570\u636E\u2026\nrefresh = \u5237\u65B0\nrefreshed = \u72B6\u6001\u5DF2\u5237\u65B0\u3002\nconfirm-required = \u6B64\u64CD\u4F5C\u524D\u9700\u8981\u786E\u8BA4\u3002\nyes = \u662F\nno = \u5426\ncompliant = \u5408\u89C4\nnon-compliant = \u4E0D\u5408\u89C4\ncontact-window-active = \u6D3B\u52A8\ncontact-window-closed = \u5173\u95ED\nfooter-renderer-boundary = \u6E32\u67D3\u5668\u662F\u65E0\u7279\u6743\u5BA2\u6237\u7AEF\uFF1A\u6B64\u5904\u4E0D\u6301\u6709\u5BC6\u94A5\uFF0C\u6240\u6709\u8C03\u7528\u90FD\u901A\u8FC7\u672C\u5730 net-api \u8FB9\u754C\u8FDB\u884C\u3002\nfooter-build = \u6784\u5EFA { $version } \xB7 \u7248\u672C\u5316\u5185\u7F6E\u6587\u6863\nconnection-status-aria = \u8FDE\u63A5\u72B6\u6001\uFF1A{ $state }\nconnection-direct = \u76F4\u8FDE\nconnection-relay = \u4E2D\u7EE7\nconnection-degraded = \u964D\u7EA7\nconnection-blocked = \u963B\u585E\noverview-title = \u6982\u89C8\noverview-intro = \u8282\u70B9\u89D2\u8272\u3001\u6D3B\u52A8\u9884\u8BBE\u3001\u5957\u4EF6\u72B6\u6001\u4EE5\u53CA\u6765\u81EA\u672C\u5730\u7BA1\u7406 API \u7684\u5B9E\u65F6\u8DEF\u5F84\u9065\u6D4B\u3002\noverview-status-card = \u8282\u70B9\u72B6\u6001\noverview-role = \u89D2\u8272\noverview-preset = \u6D3B\u52A8\u9884\u8BBE\noverview-generation = \u914D\u7F6E\u4EE3\u6B21\noverview-envelope = \u7F51\u7EDC\u8303\u56F4\noverview-connection = \u8FDE\u63A5\noverview-peers = \u5BF9\u7B49\u8282\u70B9\nactive-peers = { $count ->\n   *[other] { $count } \u4E2A\u6D3B\u52A8\u5BF9\u7B49\u8282\u70B9\n}\noverview-queue = \u961F\u5217\u6DF1\u5EA6\noverview-airtime = \u7A7A\u53E3\u65F6\u95F4\u5229\u7528\u7387\noverview-suite = \u5957\u4EF6\noverview-contact-window = \u8054\u7EDC\u7A97\u53E3\noverview-duty-cycle = \u5360\u7A7A\u6BD4\u72B6\u6001\uFF1A{ $state }\u3002\noverview-paths = \u6BCF\u6761\u8DEF\u5F84\u7684\u541E\u5410\u91CF\u4E0E\u5F80\u8FD4\u65F6\u95F4\noverview-paths-caption = \u6D3B\u52A8\u5BF9\u7B49\u8282\u70B9\u8DEF\u5F84\noverview-no-paths = \u5C1A\u672A\u89C2\u6D4B\u5230\u5BF9\u7B49\u8282\u70B9\u8DEF\u5F84\u4E8B\u4EF6\u3002\noverview-peer = \u5BF9\u7B49\u8282\u70B9\noverview-path = \u8DEF\u5F84\noverview-kind = \u7C7B\u578B\noverview-rtt = \u5F80\u8FD4\u65F6\u95F4\noverview-throughput = \u541E\u5410\u91CF\nconnect-title = \u8FDE\u63A5\nconnect-description = \u9009\u62E9\u610F\u56FE\u9884\u8BBE\u3002\u6BCF\u4E2A\u9884\u8BBE\u90FD\u4F1A\u5728\u89C4\u5212\u914D\u7F6E\u524D\u8BF4\u660E\u5176\u4FDD\u62A4\u5185\u5BB9\u548C\u66B4\u9732\u5185\u5BB9\u3002\nconnect-preset-label = \u9884\u8BBE\nconnect-presets-card = \u610F\u56FE\u9884\u8BBE\nconnect-preset-fast-transfer = \u5FEB\u901F\u4F20\u8F93\nconnect-preset-private-browse = \u79C1\u5BC6\u6D4F\u89C8\nconnect-preset-anonymous = \u533F\u540D\nconnect-preset-lan-mesh = \u5C40\u57DF\u7F51\u7F51\u683C\nconnect-preset-field = \u73B0\u573A\nconnect-preset-deep-space = \u6DF1\u7A7A\nconnect-protection-fast-transfer = \u4F7F\u7528\u76F4\u63A5\u4E0E\u591A\u8DEF\u5F84 QUIC \u6700\u5927\u5316\u541E\u5410\u91CF\uFF0C\u540C\u65F6\u5411\u76F4\u8FDE\u5BF9\u7B49\u8282\u70B9\u66B4\u9732\u5730\u5740\u3002\nconnect-protection-private-browse = \u5C06\u8986\u76D6\u7F51\u7EDC\u6D41\u91CF\u4E0E\u516C\u7F51 DNS \u9694\u79BB\uFF0C\u5E76\u901A\u8FC7\u53D7\u4FE1\u4EFB\u5BF9\u7B49\u8282\u70B9\u8DEF\u7531\u3002\nconnect-protection-anonymous = \u901A\u8FC7\u8986\u76D6\u7F51\u7EDC\u5B88\u536B\u8DEF\u7531\u4EE5\u51CF\u5C11\u89C2\u5BDF\u8005\u5173\u8054\uFF1B\u541E\u5410\u91CF\u6709\u610F\u964D\u4F4E\u3002\nconnect-protection-lan-mesh = \u5C06\u6D41\u91CF\u4FDD\u7559\u5728\u672C\u5730\u7F51\u683C\u7F51\u6BB5\u5185\uFF0C\u4E0D\u8FDB\u884C\u516C\u5171\u53D1\u73B0\u3002\nconnect-protection-field = \u9009\u62E9 E0 \u5305\u88F9\u5E73\u9762\u548C\u53D7\u9650\u4E2D\u7EE7\u884C\u4E3A\uFF1B\u4E0D\u53EF\u7528\u5B9E\u65F6\u5A92\u4F53\u548C TUN VPN\u3002\nconnect-protection-deep-space = \u9009\u62E9\u5F02\u6B65\u8054\u7EDC\u7A97\u53E3\u548C\u6DF1\u7A7A\u6295\u9012\uFF1B\u4E0D\u63D0\u4F9B\u5168\u53CC\u5DE5\u5A92\u4F53\u3002\nconnect-select-preset = \u9009\u62E9\u9884\u8BBE { $preset }\nconnect-preset-changed = \u9884\u8BBE\u9884\u89C8\u5DF2\u8BBE\u4E3A { $preset }\u3002\nconnect-preset-applied = \u5DF2\u5E94\u7528\u9884\u8BBE\uFF1A{ $preset }\u3002\npeers-title = \u5BF9\u7B49\u8282\u70B9\u4E0E\u8BF7\u6C42\npeers-intro = \u5F85\u5904\u7406\u7684\u80FD\u529B\u59D4\u6D3E\u4F1A\u663E\u793A\u4E3A\u5F71\u54CD\u9884\u89C8\uFF0C\u5E76\u9644\u5E26\u6765\u6E90\u94FE\u548C\u9650\u5B9A\u8303\u56F4\u64A4\u9500\u3002\npeers-summary-card = \u5BF9\u7B49\u8282\u70B9\u6458\u8981\nrequests-title = \u5F85\u5904\u7406\u59D4\u6D3E\u6536\u4EF6\u7BB1\nrequests-intro = \u5728\u6388\u4E88\u6743\u9650\u4E4B\u524D\u5BA1\u67E5\u5F71\u54CD\u3001\u6765\u6E90\u94FE\u548C\u8303\u56F4\u3002\u5BA1\u67E5\u8BF7\u6C42\u7EDD\u4E0D\u4F1A\u663E\u793A\u539F\u59CB\u4EE4\u724C\u3002\nrequests-empty = \u6CA1\u6709\u5F85\u5904\u7406\u7684\u59D4\u6D3E\u8BF7\u6C42\u3002\ndelegation-count = { $count ->\n   *[other] { $count } \u4E2A\u5F85\u5904\u7406\u59D4\u6D3E\n}\ndelegation-card-label = \u6765\u81EA { $requester } \u7684\u59D4\u6D3E\u8BF7\u6C42\ngranted-by = { $name } { $gender ->\n   *[other] \uFF08TA\uFF09\n}\ndelegation-effect-preview = \u5F71\u54CD\u9884\u89C8\ndelegation-effect-read-files = \u53EF\u5728 { $expires } \u524D\u8BFB\u53D6 { $resource }\u3002\ndelegation-effect-send-media = \u53EF\u5728 { $expires } \u524D\u53D1\u9001\u548C\u63A5\u6536 { $resource }\u3002\ndelegation-effect-write-site = \u53EF\u5728 { $expires } \u524D\u5411 { $resource } \u53D1\u5E03\u66F4\u65B0\u3002\nexpires-relative = { $relative }\u5230\u671F\u3002\ndelegation-provenance = \u6765\u6E90\u94FE\nprovenance-root = \u6839\u4F1A\u8BDD\uFF1A{ $signer }\nprovenance-device = \u8BBE\u5907\u59D4\u6D3E\uFF1A{ $signer }\nprovenance-plugin = \u63D2\u4EF6\u8BF7\u6C42\uFF1A{ $signer }\ndelegation-scopes = \u9650\u5B9A\u80FD\u529B\ndelegation-no-raw = \u6B64\u5904\u7EDD\u4E0D\u663E\u793A\u539F\u59CB\u4EE4\u724C\u548C\u5BC6\u94A5\u6750\u6599\u3002\nrequest-developer-disclosure = \u5F00\u53D1\u8005\u62AB\u9732\uFF08\u7F16\u7801\u4E0E CID\uFF09\nrequest-encoding = \u7F16\u7801\nrequest-cid = CID\nrequest-byte-range = \u5B57\u8282\u8303\u56F4\ndelegation-revoke = \u64A4\u9500\u6B64\u59D4\u6D3E\ndelegation-revoked-status = \u59D4\u6D3E\u5DF2\u64A4\u9500\uFF1B\u540E\u7EED\u4F7F\u7528\u5C06\u7ACB\u5373\u88AB\u963B\u6B62\u3002\ndelegation-revoke-failed = \u5B88\u62A4\u8FDB\u7A0B\u672A\u80FD\u64A4\u9500\u6B64\u59D4\u6D3E\u3002\ndelegation-revoked-count = { $count ->\n   *[other] \u672C\u6B21\u4F1A\u8BDD\u5DF2\u64A4\u9500 { $count } \u4E2A\u59D4\u6D3E\u3002\n}\ntransfers-title = \u4F20\u8F93\nworkloads-caption = \u53D7\u76D1\u7763\u5DE5\u4F5C\u8D1F\u8F7D\nworkloads-empty = \u6CA1\u6709\u6B64\u7C7B\u578B\u7684\u5DE5\u4F5C\u8D1F\u8F7D\u3002\nworkload-id = \u6807\u8BC6\u7B26\nworkload-kind = \u7C7B\u578B\nworkload-state = \u72B6\u6001\nworkload-cause = \u7EC8\u6B62\u539F\u56E0\nworkload-restarts = \u91CD\u542F\u6B21\u6570\nsites-title = \u7AD9\u70B9\nsites-config-card = \u7AD9\u70B9\u914D\u7F6E\u6765\u6E90\nmedia-title = \u5A92\u4F53\nmedia-sessions-card = \u5A92\u4F53\u4F1A\u8BDD\nmedia-sessions-caption = \u5DF2\u89C2\u6D4B\u5A92\u4F53\u4F1A\u8BDD\nmedia-session = \u4F1A\u8BDD\nmedia-kind = \u7C7B\u578B\nmedia-state = \u72B6\u6001\nmedia-bitrate = \u6BD4\u7279\u7387\uFF08bps\uFF09\nplugins-title = \u63D2\u4EF6\nplugins-accounting-card = \u63D2\u4EF6\u4EE4\u724C\u8303\u56F4\u4E0E\u8D44\u6E90\u6838\u7B97\nplugins-accounting-intro = \u6BCF\u4E2A\u63D2\u4EF6\u90FD\u4EE5\u9650\u5B9A\u4EE4\u724C\u8FD0\u884C\uFF0C\u5E76\u660E\u786E\u6838\u7B97\u71C3\u6599\u3001\u5185\u5B58\u548C\u78C1\u76D8\u3002\nplugins-accounting-caption = \u63D2\u4EF6\u6838\u7B97\nplugin-token-scope = \u4EE4\u724C\u8303\u56F4\nplugin-memory = \u5185\u5B58\nplugin-disk = \u78C1\u76D8\nplugin-fuel = { $fuel } \u71C3\u6599\nplugin-scope-read = \u53EA\u8BFB\nplugin-accounting-unavailable = \u63D2\u4EF6\u8BA1\u8D39\u6570\u636E\u4E0D\u53EF\u7528\u3002\nnetwork-title = \u7F51\u7EDC\nnetwork-config-card = \u751F\u6548\u7684\u7F51\u7EDC\u3001\u8DEF\u7531\u3001\u89E3\u6790\u5668\u548C VPN \u952E\nnetwork-config-caption = \u5E26\u6765\u6E90\u7684\u7F51\u7EDC\u914D\u7F6E\nnetwork-kill-switch-card = \u65AD\u7F51\u5F00\u5173\nnetwork-kill-switch = \u65AD\u7F51\u5F00\u5173\nnetwork-kill-switch-explainer = \u65AD\u7F51\u5F00\u5173\u7ED1\u5B9A\u96A7\u9053\u5B58\u6D3B\u72B6\u6001\uFF0C\u5E76\u5728\u91CD\u8FDE\u65F6\u4FEE\u590D\u9632\u706B\u5899\u72B6\u6001\u3002\nnetwork-kill-switch-on = \u6B64\u63D0\u6848\u4E2D\u5DF2\u542F\u7528\u65AD\u7F51\u5F00\u5173\u3002\nnetwork-kill-switch-off = \u6B64\u63D0\u6848\u4E2D\u5DF2\u7981\u7528\u65AD\u7F51\u5F00\u5173\u3002\nnetwork-emergency-card = \u7D27\u6025\u505C\u6B62\nnetwork-emergency-stop = \u7D27\u6025\u505C\u6B62\nnetwork-emergency-confirm = \u6211\u786E\u8BA4\u7D27\u6025\u505C\u6B62\u53EF\u80FD\u4F1A\u62C6\u9664\u96A7\u9053\u5E76\u6062\u590D\u4E3B\u673A\u7F51\u7EDC\u3002\nnetwork-emergency-complete = \u7D27\u6025\u505C\u6B62\u5DF2\u5B8C\u6210\u3002\nnetwork-emergency-incomplete = \u7D27\u6025\u505C\u6B62\u5DF2\u7ED3\u675F\uFF0C\u4F46\u4ECD\u6709\u672A\u5B8C\u6210\u6B65\u9AA4\u3002\nnetwork-plan-card = \u89C4\u5212\u5E76\u5E94\u7528\u914D\u7F6E\nnetwork-plan-diff = \u671F\u671B\u7684 TOML \u8865\u4E01\nnetwork-plan-button = \u89C4\u5212\u914D\u7F6E\nnetwork-plan-ready = \u914D\u7F6E\u8BA1\u5212\u5DF2\u51C6\u5907\u597D\u5BA1\u67E5\u3002\nnetwork-plan-missing = \u8BF7\u5148\u89C4\u5212\u914D\u7F6E\u66F4\u6539\u518D\u5E94\u7528\u3002\nnetwork-plan-generations = \u4EE3\u6B21\nnetwork-plan-airtime = \u9884\u8BA1\u7A7A\u53E3\u65F6\u95F4\nnetwork-airtime-ms = { $value } \u6BEB\u79D2\nnetwork-plan-torn-sessions = \u62C6\u9664\u7684\u4F1A\u8BDD\nnetwork-plan-torn-tunnels = \u62C6\u9664\u7684\u96A7\u9053\nnetwork-plan-envelopes = \u53D7\u5F71\u54CD\u7684\u7F51\u7EDC\u8303\u56F4\nnetwork-plan-suite = \u5957\u4EF6\u5F71\u54CD\nnetwork-plan-contact = \u8054\u7EDC\u8BA1\u5212\u5F71\u54CD\nnetwork-plan-changes = \u7C7B\u578B\u5316\u914D\u7F6E\u53D8\u66F4\nnetwork-plan-class = \u7C7B\u522B\nnetwork-plan-kind = \u7C7B\u578B\nnetwork-plan-old = \u539F\u503C\nnetwork-plan-new = \u65B0\u503C\nnetwork-confirm-apply = \u6211\u5DF2\u5BA1\u67E5\u8BA1\u5212\u5E76\u786E\u8BA4\u5E94\u7528\u3002\nnetwork-apply-button = \u5E94\u7528\u914D\u7F6E\nnetwork-applied = \u914D\u7F6E\u5DF2\u5E94\u7528\u4E8E\u4EE3\u6B21 { $generation }\u3002\noperation-latest-card = \u6700\u65B0\u64CD\u4F5C\noperation-id = \u64CD\u4F5C\noperation-kind = \u7C7B\u578B\noperation-state = \u72B6\u6001\noperation-progress = \u8FDB\u5EA6\npolicy-title = \u7B56\u7565\npolicy-intro = \u751F\u6548\u7B56\u7565\u5305\u6765\u6E90\u4E0E\u5BC6\u7801\u5957\u4EF6\u72B6\u6001\u3002\npolicy-suite-card = \u5957\u4EF6\u72B6\u6001\ncrypto-suite-id = \u5957\u4EF6 ID\ncrypto-suite-state = \u5957\u4EF6\u72B6\u6001\npolicy-provenance = \u7B56\u7565\u6765\u6E90\npolicy-config-card = \u7B56\u7565\u914D\u7F6E\u9879\npolicy-config-caption = \u5E26\u6765\u6E90\u7684\u7B56\u7565\u952E\nresilience-title = \u97E7\u6027\nresilience-intro = \u6295\u9012\u6A21\u5F0F\u3001\u8054\u7EDC\u8BA1\u5212\u548C\u53D7\u9650\u94FE\u8DEF\u6295\u9012\u4F30\u7B97\u3002\nresilience-config-card = \u97E7\u6027\u4E0E\u8054\u7EDC\u8BA1\u5212\u914D\u7F6E\nresilience-config-caption = \u5E26\u6765\u6E90\u7684\u97E7\u6027\u952E\nresilience-estimates-card = \u6295\u9012\u4F30\u7B97\nresilience-delivery-caption = \u4F20\u8F93\u6295\u9012\u4F30\u7B97\nresilience-eta = \u9884\u8BA1\u6295\u9012\nresilience-no-estimates = \u6CA1\u6709\u53EF\u7528\u7684\u4F20\u8F93\u4F30\u7B97\u3002\nresilience-contact-card = \u8054\u7EDC\u8BA1\u5212\u72B6\u6001\nresilience-contact-window = \u8054\u7EDC\u7A97\u53E3\ndiagnostics-title = \u8BCA\u65AD\ndiagnostics-intro = \u68C0\u67E5 qlog \u4E8B\u4EF6\u3001\u9A8C\u8BC1\u94FE\u8DEF\u9884\u7B97\u3001\u8FD0\u884C\u6CC4\u6F0F\u6D4B\u8BD5\u3001\u5BA1\u67E5\u8131\u654F\u652F\u6301\u5305\u5E76\u4F7F\u7528 doctor \u4FEE\u590D\u3002\ndiagnostics-qlog = qlog \u67E5\u770B\u5668\ndiagnostics-qlog-caption = \u6709\u754C\u65E5\u5FD7\u5C3E\u90E8\ndiagnostics-sequence = \u5E8F\u53F7\ndiagnostics-time = \u65F6\u95F4\ndiagnostics-level = \u7EA7\u522B\ndiagnostics-message = \u6D88\u606F\ndiagnostics-link-budget = \u94FE\u8DEF\u9884\u7B97\ndiagnostics-link-budget-caption = \u94FE\u8DEF\u9884\u7B97\u4E0E\u97E7\u6027\u952E\ndiagnostics-airtime = \u7A7A\u53E3\u65F6\u95F4\ndiagnostics-duty-cycle = \u5360\u7A7A\u6BD4\ndiagnostics-leak-test = \u89E3\u6790\u5668\u6CC4\u6F0F\u6D4B\u8BD5\ndiagnostics-run-leak-test = \u8FD0\u884C\u6CC4\u6F0F\u6D4B\u8BD5\ndiagnostics-leak-not-run = \u672C\u6B21\u4F1A\u8BDD\u5C1A\u672A\u8FD0\u884C\u6CC4\u6F0F\u6D4B\u8BD5\u3002\ndiagnostics-leak-clean = \u6CC4\u6F0F\u6D4B\u8BD5\u901A\u8FC7\uFF1A\u89E3\u6790\u5668\u6D41\u91CF\u5DF2\u88AB\u9694\u79BB\u3002\ndiagnostics-leak-leaking = \u6CC4\u6F0F\u6D4B\u8BD5\u5931\u8D25\uFF1A\u4E00\u9879\u6216\u591A\u9879\u9694\u79BB\u68C0\u67E5\u672A\u901A\u8FC7\u3002\ndiagnostics-support-bundle = \u652F\u6301\u5305\u5BA1\u67E5\ndiagnostics-redacted = \u9ED8\u8BA4\u8131\u654F\uFF1A\u5BC6\u94A5\u6750\u6599\u3001\u4EE4\u724C\u3001\u660E\u6587\u8F7D\u8377\u548C\u5BF9\u7B49\u8282\u70B9\u5730\u5740\u3002\ndiagnostics-review-bundle = \u6211\u5728\u5BFC\u51FA\u524D\u5DF2\u5BA1\u67E5\u8131\u654F\u652F\u6301\u5305\u3002\ndiagnostics-export-bundle = \u5BFC\u51FA\u652F\u6301\u5305\ndiagnostics-bundle-exported = \u652F\u6301\u5305\u5DF2\u5BFC\u51FA\u5230 { $path }\u3002\ndiagnostics-bundle-export-blocked = \u5BFC\u51FA\u524D\u8BF7\u5148\u5BA1\u67E5\u8131\u654F\u652F\u6301\u5305\u3002\ndiagnostics-doctor = Doctor\ndiagnostics-doctor-inspect = \u68C0\u67E5\u7F51\u7EDC\u72B6\u6001\ndiagnostics-doctor-repair = \u4FEE\u590D\u7F51\u7EDC\u72B6\u6001\ndiagnostics-confirm-repair = \u6211\u786E\u8BA4 doctor \u4FEE\u590D\u53EF\u80FD\u4FEE\u6539\u4E3B\u673A\u7F51\u7EDC\u72B6\u6001\u3002\ndiagnostics-doctor-ready = Doctor \u7ED3\u679C\u5DF2\u66F4\u65B0\u3002\ndiagnostics-doctor-not-run = \u672C\u6B21\u4F1A\u8BDD\u5C1A\u672A\u8FD0\u884C doctor\u3002\ndiagnostics-healthy = \u5065\u5EB7\ndiagnostics-restored = \u5DF2\u4ECE\u65E5\u5FD7\u6062\u590D\ndiagnostics-restored-generation = \u6062\u590D\u7684\u4EE3\u6B21\ndiagnostics-orphan-routes = \u5DF2\u79FB\u9664\u7684\u5B64\u7ACB\u8DEF\u7531\nsettings-title = \u8BBE\u7F6E\nsettings-intro = \u7531\u6A21\u5F0F\u9A71\u52A8\u7684\u8BBE\u7F6E\uFF0C\u9644\u5E26\u4ECE\u7F16\u8BD1\u9ED8\u8BA4\u503C\u5230\u4F1A\u8BDD\u8986\u76D6\u7684\u5B8C\u6574\u6765\u6E90\u94FE\u3002\nsettings-schema-form = \u6A21\u5F0F\u9A71\u52A8\u7684\u8BBE\u7F6E\u8868\u5355\nsettings-save-preview = \u6682\u5B58\u8BBE\u7F6E\u9884\u89C8\nsettings-saved-preview = \u8BBE\u7F6E\u9884\u89C8\u5DF2\u6682\u5B58\uFF1B\u8BF7\u4F7F\u7528\u7F51\u7EDC\u4E2D\u7684\u89C4\u5212/\u5E94\u7528\u6765\u5E94\u7528\u66F4\u6539\u3002\nsettings-save = \u4FDD\u5B58\u8BBE\u7F6E\nsettings-saved = \u8BBE\u7F6E\u5DF2\u4FDD\u5B58\u3002\nsettings-provenance = \u6765\u6E90\u94FE\nsettings-provenance-caption = \u503C\u6765\u6E90\nsettings-value = \u751F\u6548\u503C\nsettings-key = \u952E\nsettings-all-provenance = \u6240\u6709\u751F\u6548\u952E\u7684\u6765\u6E90\nsettings-all-caption = \u5B8C\u6574\u914D\u7F6E\u8BF4\u660E\nsettings-no-provenance = \u6B64\u952E\u6CA1\u6709\u53EF\u7528\u7684\u751F\u6548\u503C\u3002\ndocs-title = \u6587\u6863\ndocs-version = \u6784\u5EFA { $version } \u7684\u56FA\u5B9A\u6587\u6863\u3002\ndocs-toc-label = \u6587\u6863\u7AE0\u8282\ndocs-intro = \u4F4D\u4E8E\u6784\u5EFA\u56FA\u5B9A\u951A\u70B9\u7684\u7248\u672C\u5316\u5185\u7F6E\u6587\u6863\u3002\ndocs-pinned-anchor = \u6B63\u5728\u663E\u793A\u56FA\u5B9A\u951A\u70B9\uFF1A{ $anchor }\ndiagnostics-update = \u5DF2\u7B7E\u540D\u7248\u672C\u66F4\u65B0\ndiagnostics-update-intro = \u9A8C\u8BC1\u5DF2\u7B7E\u540D\u7248\u672C\u6E05\u5355\u5E76\u901A\u8FC7\u5B88\u62A4\u8FDB\u7A0B A/B \u69FD\u4F4D\u5E94\u7528\u5176\u4EA7\u7269\u3002\u8BA1\u5212\u9636\u6BB5\u4F1A\u5728\u4EFB\u4F55\u69FD\u4F4D\u53D8\u66F4\u524D\u68C0\u67E5\u7B7E\u540D\u3001\u901A\u9053\u3001\u9632\u56DE\u6EDA\u8BA1\u6570\u5668\u548C\u6458\u8981\u3002\ndiagnostics-update-manifest = \u5DF2\u7B7E\u540D\u6E05\u5355 JSON\ndiagnostics-update-manifest-required = \u89C4\u5212\u524D\u8BF7\u8F93\u5165\u5DF2\u7B7E\u540D\u7248\u672C\u6E05\u5355 JSON\u3002\ndiagnostics-update-artifact = \u5B88\u62A4\u8FDB\u7A0B\u4E3B\u673A\u4E0A\u7684\u4EA7\u7269\u8DEF\u5F84\ndiagnostics-update-artifact-required = \u5E94\u7528\u524D\u8BF7\u8F93\u5165\u5B88\u62A4\u8FDB\u7A0B\u4E3B\u673A\u4E0A\u7684\u672C\u5730\u4EA7\u7269\u8DEF\u5F84\u3002\ndiagnostics-update-plan-button = \u89C4\u5212\u66F4\u65B0\ndiagnostics-update-plan-missing = \u5E94\u7528\u524D\u8BF7\u5148\u89C4\u5212\u5DF2\u7B7E\u540D\u7248\u672C\u66F4\u65B0\u3002\ndiagnostics-update-plan-stale = \u89C4\u5212\u540E\u6E05\u5355\u5DF2\u66F4\u6539\uFF1B\u8BF7\u91CD\u65B0\u89C4\u5212\u66F4\u65B0\u3002\ndiagnostics-update-plan-ready = { $release } \u7684\u66F4\u65B0\u8BA1\u5212\u5DF2\u5C31\u7EEA\u3002\ndiagnostics-update-plan-result = \u5DF2\u9A8C\u8BC1\u66F4\u65B0\u8BA1\u5212\ndiagnostics-update-result = \u66F4\u65B0\u7ED3\u679C\ndiagnostics-update-release = \u7248\u672C\ndiagnostics-update-channel = \u901A\u9053\ndiagnostics-update-action = \u64CD\u4F5C\ndiagnostics-update-stored-counter = \u5DF2\u5B58\u50A8\u8BA1\u6570\u5668\ndiagnostics-update-proposed-counter = \u5EFA\u8BAE\u8BA1\u6570\u5668\ndiagnostics-update-health-check = \u9700\u8981\u5065\u5EB7\u68C0\u67E5\ndiagnostics-update-current-release = \u5F53\u524D\u7248\u672C\ndiagnostics-update-none = \u65E0\ndiagnostics-update-diff = \u8BA1\u5212\u5DEE\u5F02\ndiagnostics-update-field = \u5B57\u6BB5\ndiagnostics-update-previous = \u4E4B\u524D\ndiagnostics-update-next = \u5EFA\u8BAE\ndiagnostics-update-confirm = \u6211\u5DF2\u5BA1\u67E5\u8BA1\u5212\uFF0C\u5E76\u786E\u8BA4\u6FC0\u6D3B\u6216\u56DE\u6EDA\u69FD\u4F4D\u3002\ndiagnostics-update-apply-button = \u5E94\u7528\u66F4\u65B0\ndiagnostics-update-applied = \u66F4\u65B0\u5DF2\u5728\u69FD\u4F4D { $slot } \u6FC0\u6D3B\u4E3A { $release }\uFF0C\u8BA1\u6570\u5668 { $counter }\u3002\ndiagnostics-update-rolled-back = \u66F4\u65B0\u5DF2\u56DE\u6EDA\uFF1B\u69FD\u4F4D { $slot } \u672A\u901A\u8FC7\u5065\u5EB7\u68C0\u67E5\u3002\u539F\u56E0\uFF1A{ $cause }\u3002\ndiagnostics-update-activated = \u5DF2\u6FC0\u6D3B\ndiagnostics-update-slot = \u69FD\u4F4D\ndiagnostics-update-release-id = \u7248\u672C ID\ndiagnostics-update-counter = \u8BA1\u6570\u5668\ndiagnostics-update-previous-release = \u4E0A\u4E00\u7248\u672C\ndiagnostics-update-cause = \u539F\u56E0\ndiagnostics-update-unknown-cause = \u672A\u77E5\u539F\u56E0\ndiagnostics-system = \u670D\u52A1\u8BCA\u65AD\ndiagnostics-service = \u6D3B\u52A8\u670D\u52A1\ndiagnostics-process = \u8FDB\u7A0B\ndiagnostics-state-dir = \u72B6\u6001\u76EE\u5F55\ndiagnostics-session-file = \u4F1A\u8BDD\u6587\u4EF6\ndiagnostics-workloads-count = \u5DE5\u4F5C\u8D1F\u8F7D\ndiagnostics-subscribers = \u4E8B\u4EF6\u8BA2\u9605\u8005\ndiagnostics-telemetry = \u9065\u6D4B\u6A21\u5F0F\ndiagnostics-qlog-counters = qlog \u4FDD\u7559\ndiagnostics-subsystems = \u5B50\u7CFB\u7EDF\ndiagnostics-subsystem = \u5B50\u7CFB\u7EDF\ndiagnostics-status = \u72B6\u6001\ndiagnostics-detail = \u8BE6\u60C5\ndiagnostics-metrics = \u6307\u6807\ndiagnostics-metrics-caption = \u6536\u96C6\u7684\u670D\u52A1\u3001\u8FD0\u884C\u65F6\u3001\u66F4\u65B0\u548C\u64CD\u4F5C\u7CFB\u7EDF\u6307\u6807\ndiagnostics-metric = \u6307\u6807\ndiagnostics-labels = \u6807\u7B7E\ndiagnostics-sources = \u5E94\u7528\u7A0B\u5E8F\u4E0E\u6765\u6E90\ndiagnostics-sources-intro = \u684C\u9762\u5916\u58F3\u3001\u5B88\u62A4\u8FDB\u7A0B\u3001\u89D2\u8272\u670D\u52A1\u548C\u53EF\u9009\u670D\u52A1\u63A2\u6D4B\u7684\u805A\u5408\u89C6\u56FE\u3002\ndiagnostics-shell = \u684C\u9762\u5916\u58F3\ndiagnostics-probes = \u670D\u52A1\u63A2\u6D4B\ndiagnostics-probes-count = \u5DF2\u914D\u7F6E\u63A2\u6D4B\ndiagnostics-no-probes = \u672A\u914D\u7F6E\u5916\u90E8\u670D\u52A1\u63A2\u6D4B\u3002\ndiagnostics-probe = \u670D\u52A1\ndiagnostics-update-source = \u5DF2\u914D\u7F6E\u66F4\u65B0\u6E90\ndiagnostics-update-manifest-url = \u5DF2\u7B7E\u540D\u6E05\u5355 URL\ndiagnostics-update-artifact-url = \u5B88\u62A4\u8FDB\u7A0B\u4E3B\u673A\u4E0A\u7684\u4EA7\u7269 URL\ndiagnostics-update-source-exclusive = \u53EA\u80FD\u4F7F\u7528\u5DF2\u7B7E\u540D\u6E05\u5355 JSON \u6216\u6E05\u5355 URL \u4E4B\u4E00\u3002\ndiagnostics-update-artifact-exclusive = \u53EA\u80FD\u4F7F\u7528\u4EA7\u7269\u8DEF\u5F84\u6216\u4EA7\u7269 URL \u4E4B\u4E00\u3002\ndiagnostics-support-prepare = \u51C6\u5907\u8131\u654F\u5305\ndiagnostics-support-preview = \u8131\u654F\u5305\u9884\u89C8\ndiagnostics-support-digest = \u6458\u8981 (SHA-384)\ndiagnostics-support-artifacts = \u4EA7\u7269\ndiagnostics-support-redactions = \u8131\u654F\ndiagnostics-support-ready = \u53EF\u6279\u51C6\ndiagnostics-support-reviewer = \u5BA1\u6838\u4EBA\ndiagnostics-support-reviewer-required = \u5199\u5165\u524D\u8BF7\u8F93\u5165\u5BA1\u6838\u4EBA\u6807\u8BC6\u3002\ndiagnostics-support-write = \u5199\u5165\u5DF2\u6279\u51C6\u5305\ndiagnostics-support-written = \u5DF2\u5199\u5165\u6279\u51C6\u5305\ndiagnostics-support-output = \u8F93\u51FA\u76EE\u5F55\ndiagnostics-support-manifest = \u6E05\u5355\u8DEF\u5F84\ndiagnostics-support-preview-ready = \u652F\u6301\u5305\u9884\u89C8\u5DF2\u51C6\u5907\u4F9B\u5BA1\u6838\u3002\ndiagnostics-support-preview-required = \u5199\u5165\u524D\u8BF7\u5148\u51C6\u5907\u8131\u654F\u652F\u6301\u5305\u3002\ndiagnostics-support-written-ready = \u5DF2\u6279\u51C6\u652F\u6301\u5305\u5DF2\u5199\u5165\u72B6\u6001\u76EE\u5F55\u3002\nsettings-kind = \u7C7B\u578B\nsettings-default = \u9ED8\u8BA4\u503C\nsettings-no-changes = \u8BF7\u81F3\u5C11\u4FEE\u6539\u4E00\u9879\u8BBE\u7F6E\u540E\u518D\u6682\u5B58\u3002\nsettings-invalid-value = { $key } \u7684\u503C\u65E0\u6548\u3002\nsettings-staged = \u6682\u5B58\u503C\uFF1A{ $value }\ntransfer-id = \u4F20\u8F93 ID\ntransfer-state = \u72B6\u6001\ntransfer-progress = \u8FDB\u5EA6\ndiagnostics-none = \u6CA1\u6709\u53EF\u7528\u6761\u76EE\u3002\nplugin-fuel-header = \u71C3\u6599\nplan-stale = \u89C4\u5212\u671F\u95F4\u8F93\u5165\u5DF2\u66F4\u6539\uFF1B\u8BF7\u91CD\u65B0\u89C4\u5212\u3002\nradio-card = \u5916\u90E8\u65E0\u7EBF\u7535\u8C03\u5236\u89E3\u8C03\u5668\nradio-card-caption = \u65E0\u7EBF\u7535\u5B50\u7CFB\u7EDF\u4E0E\u914D\u7F6E\n\nmessages-card = \u6D88\u606F\nmessages-intro = \u6309\u4FE1\u5C01\u81EA\u52A8\u53D1\u9001\u3002\u53D7\u9650 E0 \u94FE\u8DEF\u4F1A\u961F\u5217\u5B58\u50A8\u8F6C\u53D1\u5305\u88F9\uFF0C\u5BBD\u5E26\u94FE\u8DEF\u4F7F\u7528\u76F4\u63A5\u6D41\uFF0C\u4E2D\u7EE7\u4F1A\u5728\u4E24\u8005\u4E4B\u95F4\u8F6C\u6362\u3002\nmessages-local-id = \u672C\u5730\u8EAB\u4EFD\nmessages-store-location = \u5B58\u50A8\u8F6C\u53D1\u4F4D\u7F6E\nmessages-store-usage = \u5B58\u50A8\u8F6C\u53D1\u7528\u91CF\nmessages-destination-label = \u76EE\u6807\nmessages-body-label = \u6D88\u606F\nmessages-expiry = \u5B58\u50A8\u8F6C\u53D1\u5230\u671F\u65F6\u95F4\nmessages-expiry-label = \u5230\u671F\u65F6\u95F4\u8986\u76D6\uFF08\u79D2\uFF0C0 = \u9ED8\u8BA4\uFF09\nmessages-send = \u53D1\u9001\u6D88\u606F\nmessages-required = \u53D1\u9001\u524D\u8BF7\u8F93\u5165\u76EE\u6807\u548C\u6D88\u606F\u6B63\u6587\u3002\nmessages-sent = \u6D88\u606F { $id } \u5DF2\u901A\u8FC7 { $envelope } \u6392\u961F\u3002\nmessages-empty = \u6682\u65E0\u6D88\u606F\u3002\nmessages-caption = \u5165\u7AD9\u3001\u51FA\u7AD9\u548C\u4E2D\u7EE7\u6D88\u606F\nmessages-direction = \u65B9\u5411\nmessages-source = \u6765\u6E90\nmessages-destination = \u76EE\u6807\nmessages-envelope = \u4FE1\u5C01\nmessages-status = \u72B6\u6001\nmessages-body = \u6B63\u6587\n\ndiagnostics-fastpath-sessions = \u5FEB\u901F\u8DEF\u5F84\u96A7\u9053\ndiagnostics-fastpath-caption = \u5DF2\u8BA4\u8BC1\u7684 QUIC \u4F1A\u8BDD\ndiagnostics-fastpath-session = \u4F1A\u8BDD\ndiagnostics-fastpath-path = \u8DEF\u5F84\ndiagnostics-fastpath-remote = \u8FDC\u7AEF\ndiagnostics-fastpath-tun = TUN\ndiagnostics-fastpath-datagrams = \u53D1\u5F80/\u6765\u81EA QUIC \u7684\u6570\u636E\u62A5\n\ndiagnostics-mesh-paths = \u7F51\u72B6\u8DEF\u5F84\ndiagnostics-mesh-paths-caption = \u5DF2\u5B66\u4E60\u7684\u4E0B\u4E00\u8DF3\u8DEF\u7531\ndiagnostics-mesh-destination = \u76EE\u6807\ndiagnostics-mesh-next-hop = \u4E0B\u4E00\u8DF3\ndiagnostics-mesh-interface = \u63A5\u53E3\ndiagnostics-mesh-hops = \u8DF3\u6570\ndiagnostics-mesh-expires = \u8FC7\u671F\u65F6\u95F4\uFF08\u6BEB\u79D2\uFF09\n\ndiagnostics-resource-transfers = \u8D44\u6E90\u4F20\u8F93\ndiagnostics-resource-transfers-caption = \u53D7\u9650\u8D44\u6E90\u8FDB\u5EA6\ndiagnostics-resource-id = \u8D44\u6E90\ndiagnostics-resource-direction = \u65B9\u5411\ndiagnostics-resource-state = \u72B6\u6001\ndiagnostics-resource-progress = \u5206\u5757\ndiagnostics-resource-bytes = \u5B57\u8282\n\ndiagnostics-telemetry-consent = \u9065\u6D4B\u540C\u610F\ndiagnostics-telemetry-active = \u5DF2\u542F\u7528\ndiagnostics-telemetry-private = \u79C1\u6709\u5BFC\u51FA\ndiagnostics-telemetry-public = \u516C\u5F00\u53D1\u5E03\ndiagnostics-telemetry-fields = \u516C\u5F00\u5B57\u6BB5\ndiagnostics-telemetry-expires = \u8FC7\u671F\u65F6\u95F4\uFF08\u6BEB\u79D2\uFF09\ndiagnostics-telemetry-digest = \u8303\u56F4\u6458\u8981\ndiagnostics-telemetry-enable-private = \u542F\u7528\u79C1\u6709\u5BFC\u51FA\ndiagnostics-telemetry-enable-public = \u542F\u7528\u516C\u5F00\u53D1\u5E03\ndiagnostics-telemetry-fields-input = \u516C\u5F00\u5B57\u6BB5\uFF08\u9017\u53F7\u5206\u9694\uFF09\ndiagnostics-telemetry-expires-at = \u540C\u610F\u5230\u671F\u65F6\u95F4\uFF08\u6BEB\u79D2\uFF09\ndiagnostics-telemetry-authorization-expires = \u6388\u6743\u5230\u671F\u65F6\u95F4\uFF08\u6BEB\u79D2\uFF09\ndiagnostics-telemetry-step-up = \u5DF2\u786E\u8BA4\u6240\u6709\u8005\u5F3A\u8BA4\u8BC1\ndiagnostics-telemetry-grant = \u6388\u4E88\u540C\u610F\ndiagnostics-telemetry-revoke = \u64A4\u9500\u540C\u610F\ndiagnostics-telemetry-granted = \u5DF2\u6388\u4E88\u9065\u6D4B\u540C\u610F\ndiagnostics-telemetry-revoked = \u5DF2\u64A4\u9500\u9065\u6D4B\u540C\u610F\ndiagnostics-telemetry-step-up-required = \u9700\u8981\u6240\u6709\u8005\u5F3A\u8BA4\u8BC1\u786E\u8BA4\n\ndiagnostics-support-inbox = \u652F\u6301\u6536\u4EF6\u7BB1\ndiagnostics-support-inbox-id = \u6536\u4EF6\u7BB1 ID\ndiagnostics-support-pending = \u5F85\u5904\u7406\u5305\ndiagnostics-support-invites = \u6709\u6548\u9080\u8BF7\ndiagnostics-support-readers = \u5DF2\u6388\u6743\u8BFB\u53D6\u8005\n\ndiagnostics-support-recipient = \u63A5\u6536\u65B9\u8BFB\u53D6\u8005 ID\ndiagnostics-support-code = \u9A8C\u8BC1\u7801\ndiagnostics-support-ttl-hours = \u6709\u6548\u671F\uFF08\u5C0F\u65F6\uFF09\ndiagnostics-support-invite-create = \u521B\u5EFA\u9080\u8BF7\ndiagnostics-support-invite-created = \u9080\u8BF7\u5DF2\u521B\u5EFA\ndiagnostics-support-reader-id = \u8BFB\u53D6\u8005 ID\ndiagnostics-support-reader-scopes = \u8303\u56F4\uFF08\u9017\u53F7\u5206\u9694\uFF09\ndiagnostics-support-reader-authorize = \u6388\u6743\u8BFB\u53D6\u8005\ndiagnostics-support-reader-authorized = \u8BFB\u53D6\u8005\u5DF2\u6388\u6743\ndiagnostics-support-reader-revoke = \u64A4\u9500\u8BFB\u53D6\u8005\ndiagnostics-support-reader-revoked = \u8BFB\u53D6\u8005\u5DF2\u64A4\u9500\ndiagnostics-telemetry-ingest = \u9065\u6D4B\u63A5\u5165\ndiagnostics-telemetry-ingest-running = \u8FD0\u884C\u4E2D\ndiagnostics-telemetry-ingest-listen = \u76D1\u542C\ndiagnostics-telemetry-ingest-window = \u7A97\u53E3\uFF08\u6BEB\u79D2\uFF09\ndiagnostics-telemetry-ingest-threshold = \u9608\u503C\ndiagnostics-telemetry-ingest-requests = \u8BF7\u6C42\ndiagnostics-telemetry-ingest-accepted = \u5DF2\u63A5\u53D7\ndiagnostics-telemetry-ingest-rejected = \u5DF2\u62D2\u7EDD\n\ndiagnostics-support-bundle-id = \u5305 ID\ndiagnostics-support-bundle-list = \u5217\u51FA\u5305\ndiagnostics-support-bundle-read = \u8BFB\u53D6\u5305\ndiagnostics-support-bundle-read-state = \u5DF2\u8BFB\ndiagnostics-support-bundle-sender = \u53D1\u9001\u8005\ndiagnostics-support-bundle-size = \u5927\u5C0F\ndiagnostics-support-bundle-envelope = \u4EE3\u7406\u4FE1\u5C01\ndiagnostics-support-bundle-digest = \u6458\u8981\ndiagnostics-support-bundle-untrusted = \u4E0D\u53D7\u4FE1\u4EFB\u5185\u5BB9\ndiagnostics-support-bundle-tools = \u5141\u8BB8\u5DE5\u5177\u8C03\u7528\ndiagnostics-support-bundle-respond = \u5141\u8BB8\u56DE\u590D\ndiagnostics-support-bundle-notice = \u63D0\u793A\n",
  "ar": "# Machine-generated translation; pending human review.\n# quantlinks control plane UI catalog (ar)\napp-title = \u0644\u0648\u062D\u0629 \u062A\u062D\u0643\u0645 quantlinks\nskip-content = \u0627\u0646\u062A\u0642\u0644 \u0625\u0644\u0649 \u0627\u0644\u0645\u062D\u062A\u0648\u0649 \u0627\u0644\u0631\u0626\u064A\u0633\u064A\nnav-label = \u0627\u0644\u062A\u0646\u0642\u0644 \u0627\u0644\u0631\u0626\u064A\u0633\u064A\nnav-overview = \u0646\u0638\u0631\u0629 \u0639\u0627\u0645\u0629\nnav-connect = \u0627\u0644\u0627\u062A\u0635\u0627\u0644\nnav-peers-requests = \u0627\u0644\u0623\u0642\u0631\u0627\u0646 \u0648\u0627\u0644\u0637\u0644\u0628\u0627\u062A\nnav-transfers = \u0627\u0644\u0646\u0642\u0644\nnav-sites = \u0627\u0644\u0645\u0648\u0627\u0642\u0639\nnav-media = \u0627\u0644\u0648\u0633\u0627\u0626\u0637\nnav-plugins = \u0627\u0644\u0625\u0636\u0627\u0641\u0627\u062A\nnav-network = \u0627\u0644\u0634\u0628\u0643\u0629\nnav-policy = \u0627\u0644\u0633\u064A\u0627\u0633\u0629\nnav-resilience = \u0627\u0644\u0645\u0631\u0648\u0646\u0629\nnav-diagnostics = \u0627\u0644\u062A\u0634\u062E\u064A\u0635\nnav-settings = \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A\nnav-docs = \u0627\u0644\u0648\u062B\u0627\u0626\u0642\nlocale-label = \u0627\u0644\u0644\u063A\u0629\nlocale-en = English\nlocale-fr = Fran\xE7ais\nlocale-zh-CN = \u7B80\u4F53\u4E2D\u6587\nlocale-ar = \u0627\u0644\u0639\u0631\u0628\u064A\u0629\nlocale-es = Espa\xF1ol\nlocale-pseudo = \u0644\u063A\u0629 \u0632\u0627\u0626\u0641\u0629\nlocale-changed = \u062A\u0645 \u062A\u063A\u064A\u064A\u0631 \u0627\u0644\u0644\u063A\u0629.\nhelp-link-aria = \u0627\u0641\u062A\u062D \u0627\u0644\u0645\u0633\u0627\u0639\u062F\u0629 \u0644\u0640 { $control }\nloading = \u062C\u0627\u0631\u064D \u062A\u062D\u0645\u064A\u0644 \u0628\u064A\u0627\u0646\u0627\u062A \u0644\u0648\u062D\u0629 \u0627\u0644\u062A\u062D\u0643\u0645\u2026\nrefresh = \u062A\u062D\u062F\u064A\u062B\nrefreshed = \u062A\u0645 \u062A\u062D\u062F\u064A\u062B \u0627\u0644\u062D\u0627\u0644\u0629.\nconfirm-required = \u064A\u0644\u0632\u0645 \u062A\u0623\u0643\u064A\u062F \u0642\u0628\u0644 \u0647\u0630\u0627 \u0627\u0644\u0625\u062C\u0631\u0627\u0621.\nyes = \u0646\u0639\u0645\nno = \u0644\u0627\ncompliant = \u0645\u0645\u062A\u062B\u0644\nnon-compliant = \u063A\u064A\u0631 \u0645\u0645\u062A\u062B\u0644\ncontact-window-active = \u0646\u0634\u0637\u0629\ncontact-window-closed = \u0645\u063A\u0644\u0642\u0629\nfooter-renderer-boundary = \u0627\u0644\u0639\u0627\u0631\u0636 \u0639\u0645\u064A\u0644 \u0628\u0644\u0627 \u0635\u0644\u0627\u062D\u064A\u0627\u062A: \u0644\u0627 \u064A\u062D\u062A\u0641\u0638 \u0628\u0645\u0641\u0627\u062A\u064A\u062D\u060C \u0648\u062A\u062C\u0631\u064A \u0643\u0644 \u0627\u0644\u0627\u0633\u062A\u062F\u0639\u0627\u0621\u0627\u062A \u0639\u0628\u0631 \u0648\u0627\u062C\u0647\u0629 net-api \u0627\u0644\u0645\u062D\u0644\u064A\u0629.\nfooter-build = \u0627\u0644\u0625\u0635\u062F\u0627\u0631 { $version } \xB7 \u0648\u062B\u0627\u0626\u0642 \u0645\u062F\u0645\u062C\u0629 \u0648\u0645\u0624\u0631\u062E\u0629\nconnection-status-aria = \u062D\u0627\u0644\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644: { $state }\nconnection-direct = \u0645\u0628\u0627\u0634\u0631\nconnection-relay = \u0639\u0628\u0631 \u0645\u0631\u062D\u0651\u0644\nconnection-degraded = \u0645\u062A\u062F\u0647\u0648\u0631\nconnection-blocked = \u0645\u062D\u062C\u0648\u0628\noverview-title = \u0646\u0638\u0631\u0629 \u0639\u0627\u0645\u0629\noverview-intro = \u062F\u0648\u0631 \u0627\u0644\u0639\u0642\u062F\u0629 \u0648\u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0633\u0628\u0642 \u0627\u0644\u0646\u0634\u0637 \u0648\u062D\u0627\u0644\u0629 \u0627\u0644\u062D\u0632\u0645\u0629 \u0648\u0642\u064A\u0627\u0633\u0627\u062A \u0627\u0644\u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u0645\u0628\u0627\u0634\u0631\u0629 \u0645\u0646 \u0648\u0627\u062C\u0647\u0629 \u0627\u0644\u0625\u062F\u0627\u0631\u0629 \u0627\u0644\u0645\u062D\u0644\u064A\u0629.\noverview-status-card = \u062D\u0627\u0644\u0629 \u0627\u0644\u0639\u0642\u062F\u0629\noverview-role = \u0627\u0644\u062F\u0648\u0631\noverview-preset = \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0633\u0628\u0642 \u0627\u0644\u0646\u0634\u0637\noverview-generation = \u062C\u064A\u0644 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A\noverview-envelope = \u0627\u0644\u0646\u0637\u0627\u0642\noverview-connection = \u0627\u0644\u0627\u062A\u0635\u0627\u0644\noverview-peers = \u0627\u0644\u0623\u0642\u0631\u0627\u0646\nactive-peers = { $count ->\n    [zero] \u0644\u0627 \u0623\u0642\u0631\u0627\u0646 \u0646\u0634\u0637\u0648\u0646\n    [one] { $count } \u0642\u0631\u064A\u0646 \u0646\u0634\u0637\n    [two] { $count } \u0642\u0631\u064A\u0646\u0627\u0646 \u0646\u0634\u0637\u0627\u0646\n    [few] { $count } \u0623\u0642\u0631\u0627\u0646 \u0646\u0634\u0637\u0648\u0646\n    [many] { $count } \u0642\u0631\u064A\u0646\u064B\u0627 \u0646\u0634\u0637\u064B\u0627\n   *[other] { $count } \u0642\u0631\u064A\u0646 \u0646\u0634\u0637\n}\noverview-queue = \u0639\u0645\u0642 \u0627\u0644\u0637\u0627\u0628\u0648\u0631\noverview-airtime = \u0627\u0633\u062A\u062E\u062F\u0627\u0645 \u0632\u0645\u0646 \u0627\u0644\u0628\u062B\noverview-suite = \u0627\u0644\u062D\u0632\u0645\u0629\noverview-contact-window = \u0646\u0627\u0641\u0630\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644\noverview-duty-cycle = \u062D\u0627\u0644\u0629 \u062F\u0648\u0631\u0629 \u0627\u0644\u0639\u0645\u0644: { $state }.\noverview-paths = \u0645\u0639\u062F\u0644 \u0627\u0644\u0646\u0642\u0644 \u0648\u0632\u0645\u0646 \u0627\u0644\u0630\u0647\u0627\u0628 \u0648\u0627\u0644\u0625\u064A\u0627\u0628 \u0644\u0643\u0644 \u0645\u0633\u0627\u0631\noverview-paths-caption = \u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u0623\u0642\u0631\u0627\u0646 \u0627\u0644\u0646\u0634\u0637\u0629\noverview-no-paths = \u0644\u0645 \u062A\u064F\u0644\u0627\u062D\u0638 \u0623\u062D\u062F\u0627\u062B \u0645\u0633\u0627\u0631 \u0644\u0644\u0623\u0642\u0631\u0627\u0646 \u0628\u0639\u062F.\noverview-peer = \u0627\u0644\u0642\u0631\u064A\u0646\noverview-path = \u0627\u0644\u0645\u0633\u0627\u0631\noverview-kind = \u0627\u0644\u0646\u0648\u0639\noverview-rtt = \u0632\u0645\u0646 \u0627\u0644\u0630\u0647\u0627\u0628 \u0648\u0627\u0644\u0625\u064A\u0627\u0628\noverview-throughput = \u0645\u0639\u062F\u0644 \u0627\u0644\u0646\u0642\u0644\nconnect-title = \u0627\u0644\u0627\u062A\u0635\u0627\u0644\nconnect-description = \u0627\u062E\u062A\u0631 \u0625\u0639\u062F\u0627\u062F\u064B\u0627 \u0645\u0633\u0628\u0642\u064B\u0627 \u0644\u0644\u0646\u064A\u0629. \u064A\u0648\u0636\u062D \u0643\u0644 \u0625\u0639\u062F\u0627\u062F \u0645\u0627 \u064A\u062D\u0645\u064A\u0647 \u0648\u0645\u0627 \u064A\u0643\u0634\u0641\u0647 \u0642\u0628\u0644 \u062A\u062E\u0637\u064A\u0637 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A.\nconnect-preset-label = \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0633\u0628\u0642\nconnect-presets-card = \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0646\u064A\u0629 \u0627\u0644\u0645\u0633\u0628\u0642\u0629\nconnect-preset-fast-transfer = \u0646\u0642\u0644 \u0633\u0631\u064A\u0639\nconnect-preset-private-browse = \u062A\u0635\u0641\u062D \u062E\u0627\u0635\nconnect-preset-anonymous = \u0645\u062C\u0647\u0648\u0644\nconnect-preset-lan-mesh = \u0634\u0628\u0643\u0629 \u0645\u062D\u0644\u064A\u0629\nconnect-preset-field = \u0645\u064A\u062F\u0627\u0646\u064A\nconnect-preset-deep-space = \u0641\u0636\u0627\u0621 \u0639\u0645\u064A\u0642\nconnect-protection-fast-transfer = \u064A\u0639\u0638\u0645 \u0645\u0639\u062F\u0644 \u0627\u0644\u0646\u0642\u0644 \u0639\u0628\u0631 QUIC \u0627\u0644\u0645\u0628\u0627\u0634\u0631 \u0648\u0645\u062A\u0639\u062F\u062F \u0627\u0644\u0645\u0633\u0627\u0631\u0627\u062A \u0645\u0639 \u0643\u0634\u0641 \u0639\u0646\u0627\u0648\u064A\u0646 \u0627\u0644\u0623\u0642\u0631\u0627\u0646 \u0627\u0644\u0645\u0628\u0627\u0634\u0631\u064A\u0646.\nconnect-protection-private-browse = \u064A\u0639\u0632\u0644 \u062D\u0631\u0643\u0629 \u0627\u0644\u0634\u0628\u0643\u0629 \u0627\u0644\u0645\u062A\u0631\u0627\u0643\u0628\u0629 \u0639\u0646 DNS \u0627\u0644\u0639\u0627\u0645 \u0648\u064A\u0645\u0631\u0631\u0647\u0627 \u0639\u0628\u0631 \u0623\u0642\u0631\u0627\u0646 \u0645\u0648\u062B\u0648\u0642\u064A\u0646.\nconnect-protection-anonymous = \u064A\u0645\u0631\u0631 \u0627\u0644\u062D\u0631\u0643\u0629 \u0639\u0628\u0631 \u062D\u0631\u0627\u0633 \u0645\u062A\u0631\u0627\u0643\u0628\u064A\u0646 \u0644\u062A\u0642\u0644\u064A\u0644 \u0627\u0644\u0627\u0631\u062A\u0628\u0627\u0637 \u0628\u0648\u0627\u0633\u0637\u0629 \u0627\u0644\u0645\u0631\u0627\u0642\u0628\u064A\u0646\u061B \u0645\u0639\u062F\u0644 \u0627\u0644\u0646\u0642\u0644 \u0623\u0642\u0644 \u0639\u0645\u062F\u064B\u0627.\nconnect-protection-lan-mesh = \u064A\u0628\u0642\u064A \u0627\u0644\u062D\u0631\u0643\u0629 \u062F\u0627\u062E\u0644 \u0634\u0628\u0643\u0629 \u0627\u0644\u0648\u0635\u0644\u0629 \u0627\u0644\u0645\u062D\u0644\u064A\u0629 \u0644\u0644\u0623\u062C\u0647\u0632\u0629 \u0627\u0644\u0642\u0631\u064A\u0628\u0629 \u062F\u0648\u0646 \u0627\u0643\u062A\u0634\u0627\u0641 \u0639\u0627\u0645.\nconnect-protection-field = \u064A\u062E\u062A\u0627\u0631 \u0645\u0633\u062A\u0648\u0649 \u062D\u0632\u0645 E0 \u0648\u0633\u0644\u0648\u0643 \u0627\u0644\u0645\u0631\u062D\u0651\u0644 \u0627\u0644\u0645\u0642\u064A\u0651\u062F\u061B \u0627\u0644\u0648\u0633\u0627\u0626\u0637 \u0627\u0644\u062D\u064A\u0629 \u0648VPN \u0639\u0628\u0631 TUN \u063A\u064A\u0631 \u0645\u062A\u0627\u062D\u0629.\nconnect-protection-deep-space = \u064A\u062E\u062A\u0627\u0631 \u0646\u0648\u0627\u0641\u0630 \u0627\u062A\u0635\u0627\u0644 \u063A\u064A\u0631 \u0645\u062A\u0632\u0627\u0645\u0646\u0629 \u0648\u062A\u0633\u0644\u064A\u0645 \u0627\u0644\u0641\u0636\u0627\u0621 \u0627\u0644\u0639\u0645\u064A\u0642\u061B \u0644\u0627 \u062A\u062A\u0648\u0641\u0631 \u0648\u0633\u0627\u0626\u0637 \u062B\u0646\u0627\u0626\u064A\u0629 \u0627\u0644\u0627\u062A\u062C\u0627\u0647.\nconnect-select-preset = \u0627\u062E\u062A\u0631 \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0633\u0628\u0642 { $preset }\nconnect-preset-changed = \u062A\u0645 \u0636\u0628\u0637 \u0645\u0639\u0627\u064A\u0646\u0629 \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0633\u0628\u0642 \u0639\u0644\u0649 { $preset }.\nconnect-preset-applied = \u062A\u0645 \u062A\u0637\u0628\u064A\u0642 \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0633\u0628\u0642: { $preset }.\npeers-title = \u0627\u0644\u0623\u0642\u0631\u0627\u0646 \u0648\u0627\u0644\u0637\u0644\u0628\u0627\u062A\npeers-intro = \u062A\u0638\u0647\u0631 \u062A\u0641\u0648\u064A\u0636\u0627\u062A \u0627\u0644\u0642\u062F\u0631\u0627\u062A \u0627\u0644\u0645\u0639\u0644\u0642\u0629 \u0643\u0645\u0639\u0627\u064A\u0646\u0627\u062A \u062A\u0623\u062B\u064A\u0631 \u0645\u0639 \u0633\u0644\u0633\u0644\u0629 \u0627\u0644\u0645\u0635\u062F\u0631 \u0648\u0625\u0644\u063A\u0627\u0621 \u0645\u062D\u062F\u0648\u062F \u0627\u0644\u0646\u0637\u0627\u0642.\npeers-summary-card = \u0645\u0644\u062E\u0635 \u0627\u0644\u0623\u0642\u0631\u0627\u0646\nrequests-title = \u0627\u0644\u0648\u0627\u0631\u062F\u0627\u062A \u0627\u0644\u0645\u0639\u0644\u0642\u0629 \u0644\u0644\u062A\u0641\u0648\u064A\u0636\nrequests-intro = \u0631\u0627\u062C\u0639 \u0627\u0644\u062A\u0623\u062B\u064A\u0631 \u0648\u0633\u0644\u0633\u0644\u0629 \u0627\u0644\u0645\u0635\u062F\u0631 \u0648\u0627\u0644\u0646\u0637\u0627\u0642 \u0642\u0628\u0644 \u0645\u0646\u062D \u0627\u0644\u0635\u0644\u0627\u062D\u064A\u0629. \u0644\u0627 \u062A\u0643\u0634\u0641 \u0645\u0631\u0627\u062C\u0639\u0629 \u0627\u0644\u0637\u0644\u0628 \u0623\u064A \u0631\u0645\u0632 \u0623\u0648\u0644\u064A.\nrequests-empty = \u0644\u0627 \u062A\u0648\u062C\u062F \u0637\u0644\u0628\u0627\u062A \u062A\u0641\u0648\u064A\u0636 \u0645\u0639\u0644\u0642\u0629.\ndelegation-count = { $count ->\n    [zero] \u0644\u0627 \u062A\u0641\u0648\u064A\u0636\u0627\u062A \u0645\u0639\u0644\u0642\u0629\n    [one] \u062A\u0641\u0648\u064A\u0636 \u0648\u0627\u062D\u062F \u0645\u0639\u0644\u0642\n    [two] \u062A\u0641\u0648\u064A\u0636\u0627\u0646 \u0645\u0639\u0644\u0642\u0627\u0646\n    [few] { $count } \u062A\u0641\u0648\u064A\u0636\u0627\u062A \u0645\u0639\u0644\u0642\u0629\n    [many] { $count } \u062A\u0641\u0648\u064A\u0636\u064B\u0627 \u0645\u0639\u0644\u0642\u064B\u0627\n   *[other] { $count } \u062A\u0641\u0648\u064A\u0636 \u0645\u0639\u0644\u0642\n}\ndelegation-card-label = \u0637\u0644\u0628 \u062A\u0641\u0648\u064A\u0636 \u0645\u0646 { $requester }\ngranted-by = { $name } { $gender ->\n    [masculine] (\u0647\u0648)\n    [feminine] (\u0647\u064A)\n   *[other] (\u0647\u0645)\n}\ndelegation-effect-preview = \u0645\u0639\u0627\u064A\u0646\u0629 \u0627\u0644\u062A\u0623\u062B\u064A\u0631\ndelegation-effect-read-files = \u064A\u0645\u0643\u0646\u0647 \u0642\u0631\u0627\u0621\u0629 { $resource } \u062D\u062A\u0649 { $expires }.\ndelegation-effect-send-media = \u064A\u0645\u0643\u0646\u0647 \u0625\u0631\u0633\u0627\u0644 \u0648\u0627\u0633\u062A\u0642\u0628\u0627\u0644 { $resource } \u062D\u062A\u0649 { $expires }.\ndelegation-effect-write-site = \u064A\u0645\u0643\u0646\u0647 \u0646\u0634\u0631 \u062A\u062D\u062F\u064A\u062B\u0627\u062A \u0639\u0644\u0649 { $resource } \u062D\u062A\u0649 { $expires }.\nexpires-relative = \u064A\u0646\u062A\u0647\u064A { $relative }.\ndelegation-provenance = \u0633\u0644\u0633\u0644\u0629 \u0627\u0644\u0645\u0635\u062F\u0631\nprovenance-root = \u062C\u0644\u0633\u0629 \u0627\u0644\u062C\u0630\u0631: { $signer }\nprovenance-device = \u062A\u0641\u0648\u064A\u0636 \u0627\u0644\u062C\u0647\u0627\u0632: { $signer }\nprovenance-plugin = \u0637\u0644\u0628 \u0627\u0644\u0625\u0636\u0627\u0641\u0629: { $signer }\ndelegation-scopes = \u0642\u062F\u0631\u0627\u062A \u0645\u062D\u062F\u0648\u062F\u0629 \u0627\u0644\u0646\u0637\u0627\u0642\ndelegation-no-raw = \u0644\u0627 \u062A\u0638\u0647\u0631 \u0627\u0644\u0631\u0645\u0648\u0632 \u0627\u0644\u0623\u0648\u0644\u064A\u0629 \u0648\u0644\u0627 \u0645\u0648\u0627\u062F \u0627\u0644\u0645\u0641\u0627\u062A\u064A\u062D \u0647\u0646\u0627 \u0623\u0628\u062F\u064B\u0627.\nrequest-developer-disclosure = \u0625\u0641\u0635\u0627\u062D \u0644\u0644\u0645\u0637\u0648\u0631\u064A\u0646 (\u0627\u0644\u062A\u0631\u0645\u064A\u0632\u0627\u062A \u0648CID)\nrequest-encoding = \u0627\u0644\u062A\u0631\u0645\u064A\u0632\nrequest-cid = CID\nrequest-byte-range = \u0646\u0637\u0627\u0642 \u0627\u0644\u0628\u0627\u064A\u062A\u0627\u062A\ndelegation-revoke = \u0625\u0644\u063A\u0627\u0621 \u0647\u0630\u0627 \u0627\u0644\u062A\u0641\u0648\u064A\u0636\ndelegation-revoked-status = \u0623\u064F\u0644\u063A\u064A \u0627\u0644\u062A\u0641\u0648\u064A\u0636\u061B \u064A\u064F\u062D\u0638\u0631 \u0623\u064A \u0627\u0633\u062A\u062E\u062F\u0627\u0645 \u0645\u0633\u062A\u0642\u0628\u0644\u064A \u0641\u0648\u0631\u064B\u0627.\ndelegation-revoke-failed = \u0644\u0645 \u064A\u064F\u0644\u063A\u0650 \u0627\u0644\u0628\u0631\u0646\u0627\u0645\u062C \u0627\u0644\u062E\u0641\u064A \u0647\u0630\u0627 \u0627\u0644\u062A\u0641\u0648\u064A\u0636.\ndelegation-revoked-count = { $count ->\n    [zero] \u0644\u0645 \u064A\u064F\u0644\u063A\u064E \u0623\u064A \u062A\u0641\u0648\u064A\u0636 \u0641\u064A \u0647\u0630\u0647 \u0627\u0644\u062C\u0644\u0633\u0629.\n    [one] \u0623\u064F\u0644\u063A\u064A \u062A\u0641\u0648\u064A\u0636 \u0648\u0627\u062D\u062F \u0641\u064A \u0647\u0630\u0647 \u0627\u0644\u062C\u0644\u0633\u0629.\n    [two] \u0623\u064F\u0644\u063A\u064A \u062A\u0641\u0648\u064A\u0636\u0627\u0646 \u0641\u064A \u0647\u0630\u0647 \u0627\u0644\u062C\u0644\u0633\u0629.\n    [few] \u0623\u064F\u0644\u063A\u064A { $count } \u062A\u0641\u0648\u064A\u0636\u0627\u062A \u0641\u064A \u0647\u0630\u0647 \u0627\u0644\u062C\u0644\u0633\u0629.\n    [many] \u0623\u064F\u0644\u063A\u064A { $count } \u062A\u0641\u0648\u064A\u0636\u064B\u0627 \u0641\u064A \u0647\u0630\u0647 \u0627\u0644\u062C\u0644\u0633\u0629.\n   *[other] \u0623\u064F\u0644\u063A\u064A { $count } \u062A\u0641\u0648\u064A\u0636 \u0641\u064A \u0647\u0630\u0647 \u0627\u0644\u062C\u0644\u0633\u0629.\n}\ntransfers-title = \u0627\u0644\u0646\u0642\u0644\nworkloads-caption = \u0623\u0639\u0628\u0627\u0621 \u0627\u0644\u0639\u0645\u0644 \u0627\u0644\u062E\u0627\u0636\u0639\u0629 \u0644\u0644\u0625\u0634\u0631\u0627\u0641\nworkloads-empty = \u0644\u0627 \u062A\u0648\u062C\u062F \u0623\u0639\u0628\u0627\u0621 \u0639\u0645\u0644 \u0645\u0646 \u0647\u0630\u0627 \u0627\u0644\u0646\u0648\u0639.\nworkload-id = \u0627\u0644\u0645\u0639\u0631\u0641\nworkload-kind = \u0627\u0644\u0646\u0648\u0639\nworkload-state = \u0627\u0644\u062D\u0627\u0644\u0629\nworkload-cause = \u0627\u0644\u0633\u0628\u0628 \u0627\u0644\u0646\u0647\u0627\u0626\u064A\nworkload-restarts = \u0645\u0631\u0627\u062A \u0625\u0639\u0627\u062F\u0629 \u0627\u0644\u062A\u0634\u063A\u064A\u0644\nsites-title = \u0627\u0644\u0645\u0648\u0627\u0642\u0639\nsites-config-card = \u0645\u0635\u062F\u0631 \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0645\u0648\u0627\u0642\u0639\nmedia-title = \u0627\u0644\u0648\u0633\u0627\u0626\u0637\nmedia-sessions-card = \u062C\u0644\u0633\u0627\u062A \u0627\u0644\u0648\u0633\u0627\u0626\u0637\nmedia-sessions-caption = \u062C\u0644\u0633\u0627\u062A \u0627\u0644\u0648\u0633\u0627\u0626\u0637 \u0627\u0644\u0645\u0644\u0627\u062D\u0638\u0629\nmedia-session = \u0627\u0644\u062C\u0644\u0633\u0629\nmedia-kind = \u0627\u0644\u0646\u0648\u0639\nmedia-state = \u0627\u0644\u062D\u0627\u0644\u0629\nmedia-bitrate = \u0645\u0639\u062F\u0644 \u0627\u0644\u0628\u062A\u0627\u062A (bps)\nplugins-title = \u0627\u0644\u0625\u0636\u0627\u0641\u0627\u062A\nplugins-accounting-card = \u0646\u0637\u0627\u0642 \u0631\u0645\u0632 \u0627\u0644\u0625\u0636\u0627\u0641\u0629 \u0648\u0645\u062D\u0627\u0633\u0628\u0629 \u0627\u0644\u0645\u0648\u0627\u0631\u062F\nplugins-accounting-intro = \u062A\u0639\u0645\u0644 \u0643\u0644 \u0625\u0636\u0627\u0641\u0629 \u0628\u0631\u0645\u0632 \u0645\u062D\u062F\u0648\u062F \u0627\u0644\u0646\u0637\u0627\u0642 \u0645\u0639 \u0645\u062D\u0627\u0633\u0628\u0629 \u0635\u0631\u064A\u062D\u0629 \u0644\u0644\u0648\u0642\u0648\u062F \u0648\u0627\u0644\u0630\u0627\u0643\u0631\u0629 \u0648\u0627\u0644\u0642\u0631\u0635.\nplugins-accounting-caption = \u0645\u062D\u0627\u0633\u0628\u0629 \u0627\u0644\u0625\u0636\u0627\u0641\u0627\u062A\nplugin-token-scope = \u0646\u0637\u0627\u0642 \u0627\u0644\u0631\u0645\u0632\nplugin-memory = \u0627\u0644\u0630\u0627\u0643\u0631\u0629\nplugin-disk = \u0627\u0644\u0642\u0631\u0635\nplugin-fuel = { $fuel } \u0648\u0642\u0648\u062F\nplugin-scope-read = \u0644\u0644\u0642\u0631\u0627\u0621\u0629 \u0641\u0642\u0637\nplugin-accounting-unavailable = \u0645\u062D\u0627\u0633\u0628\u0629 \u0627\u0644\u0625\u0636\u0627\u0641\u0629 \u063A\u064A\u0631 \u0645\u062A\u0627\u062D\u0629.\nnetwork-title = \u0627\u0644\u0634\u0628\u0643\u0629\nnetwork-config-card = \u0645\u0641\u0627\u062A\u064A\u062D \u0627\u0644\u0634\u0628\u0643\u0629 \u0648\u0627\u0644\u062A\u0648\u062C\u064A\u0647 \u0648\u0627\u0644\u0645\u062D\u0644\u0644 \u0648VPN \u0627\u0644\u0641\u0639\u0627\u0644\u0629\nnetwork-config-caption = \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0634\u0628\u0643\u0629 \u0645\u0639 \u0627\u0644\u0645\u0635\u062F\u0631\nnetwork-kill-switch-card = \u0645\u0641\u062A\u0627\u062D \u0627\u0644\u0625\u064A\u0642\u0627\u0641\nnetwork-kill-switch = \u0645\u0641\u062A\u0627\u062D \u0627\u0644\u0625\u064A\u0642\u0627\u0641\nnetwork-kill-switch-explainer = \u064A\u0631\u062A\u0628\u0637 \u0645\u0641\u062A\u0627\u062D \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0628\u062D\u064A\u0648\u064A\u0629 \u0627\u0644\u0646\u0641\u0642 \u0648\u064A\u0635\u0644\u062D \u062D\u0627\u0644\u0629 \u0627\u0644\u062C\u062F\u0627\u0631 \u0627\u0644\u0646\u0627\u0631\u064A \u0639\u0646\u062F \u0625\u0639\u0627\u062F\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644.\nnetwork-kill-switch-on = \u062A\u0645 \u062A\u0645\u0643\u064A\u0646 \u0645\u0641\u062A\u0627\u062D \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0641\u064A \u0647\u0630\u0627 \u0627\u0644\u0645\u0642\u062A\u0631\u062D.\nnetwork-kill-switch-off = \u062A\u0645 \u062A\u0639\u0637\u064A\u0644 \u0645\u0641\u062A\u0627\u062D \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0641\u064A \u0647\u0630\u0627 \u0627\u0644\u0645\u0642\u062A\u0631\u062D.\nnetwork-emergency-card = \u0625\u064A\u0642\u0627\u0641 \u0637\u0627\u0631\u0626\nnetwork-emergency-stop = \u0625\u064A\u0642\u0627\u0641 \u0637\u0627\u0631\u0626\nnetwork-emergency-confirm = \u0623\u0624\u0643\u062F \u0623\u0646 \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0627\u0644\u0637\u0627\u0631\u0626 \u0642\u062F \u064A\u0641\u0643\u0643 \u0627\u0644\u0623\u0646\u0641\u0627\u0642 \u0648\u064A\u0633\u062A\u0639\u064A\u062F \u0634\u0628\u0643\u0629 \u0627\u0644\u0645\u0636\u064A\u0641.\nnetwork-emergency-complete = \u0627\u0643\u062A\u0645\u0644 \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0627\u0644\u0637\u0627\u0631\u0626.\nnetwork-emergency-incomplete = \u0627\u0646\u062A\u0647\u0649 \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0627\u0644\u0637\u0627\u0631\u0626 \u0645\u0639 \u062E\u0637\u0648\u0627\u062A \u063A\u064A\u0631 \u0645\u0643\u062A\u0645\u0644\u0629.\nnetwork-plan-card = \u062A\u062E\u0637\u064A\u0637 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0648\u062A\u0637\u0628\u064A\u0642\u0647\u0627\nnetwork-plan-diff = \u0631\u0642\u0639\u0629 TOML \u0627\u0644\u0645\u0637\u0644\u0648\u0628\u0629\nnetwork-plan-button = \u062A\u062E\u0637\u064A\u0637 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A\nnetwork-plan-ready = \u062E\u0637\u0629 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u062C\u0627\u0647\u0632\u0629 \u0644\u0644\u0645\u0631\u0627\u062C\u0639\u0629.\nnetwork-plan-missing = \u062E\u0637\u0637 \u0644\u062A\u063A\u064A\u064A\u0631 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0642\u0628\u0644 \u062A\u0637\u0628\u064A\u0642\u0647.\nnetwork-plan-generations = \u0627\u0644\u062C\u064A\u0644\nnetwork-plan-airtime = \u0632\u0645\u0646 \u0627\u0644\u0628\u062B \u0627\u0644\u0645\u062A\u0648\u0642\u0639\nnetwork-airtime-ms = { $value } \u0645\u0644\u0644\u064A \u062B\u0627\u0646\u064A\u0629\nnetwork-plan-torn-sessions = \u0627\u0644\u062C\u0644\u0633\u0627\u062A \u0627\u0644\u0645\u0632\u0627\u0644\u0629\nnetwork-plan-torn-tunnels = \u0627\u0644\u0623\u0646\u0641\u0627\u0642 \u0627\u0644\u0645\u0632\u0627\u0644\u0629\nnetwork-plan-envelopes = \u0627\u0644\u0646\u0637\u0627\u0642\u0627\u062A \u0627\u0644\u0645\u062A\u0623\u062B\u0631\u0629\nnetwork-plan-suite = \u0622\u062B\u0627\u0631 \u0627\u0644\u062D\u0632\u0645\u0629\nnetwork-plan-contact = \u0622\u062B\u0627\u0631 \u062E\u0637\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644\nnetwork-plan-changes = \u062A\u063A\u064A\u064A\u0631\u0627\u062A \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0645\u0635\u0646\u0641\u0629\nnetwork-plan-class = \u0627\u0644\u0641\u0626\u0629\nnetwork-plan-kind = \u0627\u0644\u0646\u0648\u0639\nnetwork-plan-old = \u0627\u0644\u0642\u064A\u0645\u0629 \u0627\u0644\u0633\u0627\u0628\u0642\u0629\nnetwork-plan-new = \u0627\u0644\u0642\u064A\u0645\u0629 \u0627\u0644\u062C\u062F\u064A\u062F\u0629\nnetwork-confirm-apply = \u0631\u0627\u062C\u0639\u062A \u0627\u0644\u062E\u0637\u0629 \u0648\u0623\u0624\u0643\u062F \u062A\u0637\u0628\u064A\u0642\u0647\u0627.\nnetwork-apply-button = \u062A\u0637\u0628\u064A\u0642 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A\nnetwork-applied = \u0637\u064F\u0628\u0642\u062A \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0639\u0646\u062F \u0627\u0644\u062C\u064A\u0644 { $generation }.\noperation-latest-card = \u0623\u062D\u062F\u062B \u0639\u0645\u0644\u064A\u0629\noperation-id = \u0627\u0644\u0639\u0645\u0644\u064A\u0629\noperation-kind = \u0627\u0644\u0646\u0648\u0639\noperation-state = \u0627\u0644\u062D\u0627\u0644\u0629\noperation-progress = \u0627\u0644\u062A\u0642\u062F\u0645\npolicy-title = \u0627\u0644\u0633\u064A\u0627\u0633\u0629\npolicy-intro = \u0645\u0635\u062F\u0631 \u062D\u0632\u0645\u0629 \u0627\u0644\u0633\u064A\u0627\u0633\u0629 \u0627\u0644\u0641\u0639\u0627\u0644\u0629 \u0648\u062D\u0627\u0644\u0629 \u0627\u0644\u062D\u0632\u0645\u0629 \u0627\u0644\u062A\u0634\u0641\u064A\u0631\u064A\u0629.\npolicy-suite-card = \u062D\u0627\u0644\u0629 \u0627\u0644\u062D\u0632\u0645\u0629\ncrypto-suite-id = \u0645\u0639\u0631\u0641 \u0627\u0644\u062D\u0632\u0645\u0629\ncrypto-suite-state = \u062D\u0627\u0644\u0629 \u0627\u0644\u062D\u0632\u0645\u0629\npolicy-provenance = \u0645\u0635\u062F\u0631 \u0627\u0644\u0633\u064A\u0627\u0633\u0629\npolicy-config-card = \u0625\u062F\u062E\u0627\u0644\u0627\u062A \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0633\u064A\u0627\u0633\u0629\npolicy-config-caption = \u0645\u0641\u0627\u062A\u064A\u062D \u0627\u0644\u0633\u064A\u0627\u0633\u0629 \u0645\u0639 \u0627\u0644\u0645\u0635\u062F\u0631\nresilience-title = \u0627\u0644\u0645\u0631\u0648\u0646\u0629\nresilience-intro = \u0648\u0636\u0639 \u0627\u0644\u062A\u0633\u0644\u064A\u0645 \u0648\u062E\u0637\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0648\u062A\u0642\u062F\u064A\u0631\u0627\u062A \u0627\u0644\u062A\u0633\u0644\u064A\u0645 \u0639\u0644\u0649 \u0627\u0644\u0631\u0648\u0627\u0628\u0637 \u0627\u0644\u0645\u0642\u064A\u0651\u062F\u0629.\nresilience-config-card = \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0645\u0631\u0648\u0646\u0629 \u0648\u062E\u0637\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644\nresilience-config-caption = \u0645\u0641\u0627\u062A\u064A\u062D \u0627\u0644\u0645\u0631\u0648\u0646\u0629 \u0645\u0639 \u0627\u0644\u0645\u0635\u062F\u0631\nresilience-estimates-card = \u062A\u0642\u062F\u064A\u0631\u0627\u062A \u0627\u0644\u062A\u0633\u0644\u064A\u0645\nresilience-delivery-caption = \u062A\u0642\u062F\u064A\u0631\u0627\u062A \u062A\u0633\u0644\u064A\u0645 \u0627\u0644\u0646\u0642\u0644\nresilience-eta = \u0627\u0644\u062A\u0633\u0644\u064A\u0645 \u0627\u0644\u0645\u062A\u0648\u0642\u0639\nresilience-no-estimates = \u0644\u0627 \u062A\u0648\u062C\u062F \u062A\u0642\u062F\u064A\u0631\u0627\u062A \u0646\u0642\u0644 \u0645\u062A\u0627\u062D\u0629.\nresilience-contact-card = \u062D\u0627\u0644\u0629 \u062E\u0637\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644\nresilience-contact-window = \u0646\u0627\u0641\u0630\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644\ndiagnostics-title = \u0627\u0644\u062A\u0634\u062E\u064A\u0635\ndiagnostics-intro = \u0627\u0641\u062D\u0635 \u0623\u062D\u062F\u0627\u062B qlog \u0648\u062A\u062D\u0642\u0642 \u0645\u0646 \u0645\u064A\u0632\u0627\u0646\u064A\u0629 \u0627\u0644\u0648\u0635\u0644\u0629 \u0648\u0634\u063A\u0651\u0644 \u0627\u062E\u062A\u0628\u0627\u0631 \u0627\u0644\u062A\u0633\u0631\u0628 \u0648\u0631\u0627\u062C\u0639 \u062D\u0632\u0645\u0629 \u062F\u0639\u0645 \u0645\u0646\u0642\u0651\u062D\u0629 \u0648\u0627\u0633\u062A\u062E\u062F\u0645 \u0625\u0635\u0644\u0627\u062D doctor.\ndiagnostics-qlog = \u0639\u0627\u0631\u0636 qlog\ndiagnostics-qlog-caption = \u0630\u064A\u0644 \u0633\u062C\u0644 \u0645\u062D\u062F\u0648\u062F\ndiagnostics-sequence = \u0627\u0644\u062A\u0633\u0644\u0633\u0644\ndiagnostics-time = \u0627\u0644\u0648\u0642\u062A\ndiagnostics-level = \u0627\u0644\u0645\u0633\u062A\u0648\u0649\ndiagnostics-message = \u0627\u0644\u0631\u0633\u0627\u0644\u0629\ndiagnostics-link-budget = \u0645\u064A\u0632\u0627\u0646\u064A\u0629 \u0627\u0644\u0648\u0635\u0644\u0629\ndiagnostics-link-budget-caption = \u0645\u064A\u0632\u0627\u0646\u064A\u0629 \u0627\u0644\u0648\u0635\u0644\u0629 \u0648\u0645\u0641\u0627\u062A\u064A\u062D \u0627\u0644\u0645\u0631\u0648\u0646\u0629\ndiagnostics-airtime = \u0632\u0645\u0646 \u0627\u0644\u0628\u062B\ndiagnostics-duty-cycle = \u062F\u0648\u0631\u0629 \u0627\u0644\u0639\u0645\u0644\ndiagnostics-leak-test = \u0627\u062E\u062A\u0628\u0627\u0631 \u062A\u0633\u0631\u0628 \u0627\u0644\u0645\u062D\u0644\u0644\ndiagnostics-run-leak-test = \u062A\u0634\u063A\u064A\u0644 \u0627\u062E\u062A\u0628\u0627\u0631 \u0627\u0644\u062A\u0633\u0631\u0628\ndiagnostics-leak-not-run = \u0644\u0645 \u064A\u064F\u0634\u063A\u0651\u0644 \u0627\u062E\u062A\u0628\u0627\u0631 \u0627\u0644\u062A\u0633\u0631\u0628 \u0641\u064A \u0647\u0630\u0647 \u0627\u0644\u062C\u0644\u0633\u0629.\ndiagnostics-leak-clean = \u0646\u062C\u062D \u0627\u062E\u062A\u0628\u0627\u0631 \u0627\u0644\u062A\u0633\u0631\u0628: \u062D\u0631\u0643\u0629 \u0627\u0644\u0645\u062D\u0644\u0644 \u0645\u062D\u062A\u0648\u0627\u0629.\ndiagnostics-leak-leaking = \u0641\u0634\u0644 \u0627\u062E\u062A\u0628\u0627\u0631 \u0627\u0644\u062A\u0633\u0631\u0628: \u0644\u0645 \u064A\u0646\u062C\u062D \u0641\u062D\u0635 \u0627\u062D\u062A\u0648\u0627\u0621 \u0648\u0627\u062D\u062F \u0623\u0648 \u0623\u0643\u062B\u0631.\ndiagnostics-support-bundle = \u0645\u0631\u0627\u062C\u0639\u0629 \u062D\u0632\u0645\u0629 \u0627\u0644\u062F\u0639\u0645\ndiagnostics-redacted = \u0645\u0646\u0642\u0651\u062D \u0627\u0641\u062A\u0631\u0627\u0636\u064A\u064B\u0627: \u0645\u0648\u0627\u062F \u0627\u0644\u0645\u0641\u0627\u062A\u064A\u062D \u0648\u0627\u0644\u0631\u0645\u0648\u0632 \u0648\u0627\u0644\u062D\u0645\u0648\u0644\u0627\u062A \u0627\u0644\u0646\u0635\u064A\u0629 \u0648\u0639\u0646\u0627\u0648\u064A\u0646 \u0627\u0644\u0623\u0642\u0631\u0627\u0646.\ndiagnostics-review-bundle = \u0631\u0627\u062C\u0639\u062A \u062D\u0632\u0645\u0629 \u0627\u0644\u062F\u0639\u0645 \u0627\u0644\u0645\u0646\u0642\u0651\u062D\u0629 \u0642\u0628\u0644 \u0627\u0644\u062A\u0635\u062F\u064A\u0631.\ndiagnostics-export-bundle = \u062A\u0635\u062F\u064A\u0631 \u062D\u0632\u0645\u0629 \u0627\u0644\u062F\u0639\u0645\ndiagnostics-bundle-exported = \u062A\u0645 \u062A\u0635\u062F\u064A\u0631 \u062D\u0632\u0645\u0629 \u0627\u0644\u062F\u0639\u0645 \u0625\u0644\u0649 { $path }.\ndiagnostics-bundle-export-blocked = \u0631\u0627\u062C\u0639 \u062D\u0632\u0645\u0629 \u0627\u0644\u062F\u0639\u0645 \u0627\u0644\u0645\u0646\u0642\u0651\u062D\u0629 \u0642\u0628\u0644 \u0627\u0644\u062A\u0635\u062F\u064A\u0631.\ndiagnostics-doctor = Doctor\ndiagnostics-doctor-inspect = \u0641\u062D\u0635 \u062D\u0627\u0644\u0629 \u0627\u0644\u0634\u0628\u0643\u0629\ndiagnostics-doctor-repair = \u0625\u0635\u0644\u0627\u062D \u062D\u0627\u0644\u0629 \u0627\u0644\u0634\u0628\u0643\u0629\ndiagnostics-confirm-repair = \u0623\u0624\u0643\u062F \u0623\u0646 \u0625\u0635\u0644\u0627\u062D doctor \u0642\u062F \u064A\u0639\u062F\u0651\u0644 \u062D\u0627\u0644\u0629 \u0634\u0628\u0643\u0629 \u0627\u0644\u0645\u0636\u064A\u0641.\ndiagnostics-doctor-ready = \u062A\u0645 \u062A\u062D\u062F\u064A\u062B \u0646\u062A\u064A\u062C\u0629 doctor.\ndiagnostics-doctor-not-run = \u0644\u0645 \u064A\u064F\u0634\u063A\u0651\u0644 doctor \u0641\u064A \u0647\u0630\u0647 \u0627\u0644\u062C\u0644\u0633\u0629.\ndiagnostics-healthy = \u0633\u0644\u064A\u0645\ndiagnostics-restored = \u0645\u0633\u062A\u0639\u0627\u062F \u0645\u0646 \u0627\u0644\u0633\u062C\u0644\ndiagnostics-restored-generation = \u0627\u0644\u062C\u064A\u0644 \u0627\u0644\u0645\u0633\u062A\u0639\u0627\u062F\ndiagnostics-orphan-routes = \u0627\u0644\u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u064A\u062A\u064A\u0645\u0629 \u0627\u0644\u0645\u0632\u0627\u0644\u0629\nsettings-title = \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A\nsettings-intro = \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0645\u0648\u0644\u062F\u0629 \u0645\u0646 \u0627\u0644\u0645\u062E\u0637\u0637 \u0645\u0639 \u0633\u0644\u0633\u0644\u0629 \u0627\u0644\u0645\u0635\u062F\u0631 \u0627\u0644\u0643\u0627\u0645\u0644\u0629 \u0645\u0646 \u0627\u0644\u0642\u064A\u0645 \u0627\u0644\u0645\u062A\u0631\u062C\u0645\u0629 \u0625\u0644\u0649 \u062A\u062C\u0627\u0648\u0632\u0627\u062A \u0627\u0644\u062C\u0644\u0633\u0629.\nsettings-schema-form = \u0646\u0645\u0648\u0630\u062C \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0645\u0648\u0644\u0651\u062F \u0645\u0646 \u0627\u0644\u0645\u062E\u0637\u0637\nsettings-save-preview = \u062A\u062C\u0647\u064A\u0632 \u0645\u0639\u0627\u064A\u0646\u0629 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A\nsettings-saved-preview = \u062A\u0645 \u062A\u062C\u0647\u064A\u0632 \u0645\u0639\u0627\u064A\u0646\u0629 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A\u061B \u0627\u0633\u062A\u062E\u062F\u0645 \u062A\u062E\u0637\u064A\u0637/\u062A\u0637\u0628\u064A\u0642 \u0641\u064A \u0627\u0644\u0634\u0628\u0643\u0629 \u0644\u062A\u0637\u0628\u064A\u0642 \u0627\u0644\u062A\u063A\u064A\u064A\u0631\u0627\u062A.\nsettings-save = \u062D\u0641\u0638 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A\nsettings-saved = \u062A\u0645 \u062D\u0641\u0638 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A.\nsettings-provenance = \u0633\u0644\u0633\u0644\u0629 \u0627\u0644\u0645\u0635\u062F\u0631\nsettings-provenance-caption = \u0645\u0635\u062F\u0631 \u0627\u0644\u0642\u064A\u0645\u0629\nsettings-value = \u0627\u0644\u0642\u064A\u0645\u0629 \u0627\u0644\u0641\u0639\u0627\u0644\u0629\nsettings-key = \u0627\u0644\u0645\u0641\u062A\u0627\u062D\nsettings-all-provenance = \u0645\u0635\u062F\u0631 \u062C\u0645\u064A\u0639 \u0627\u0644\u0645\u0641\u0627\u062A\u064A\u062D \u0627\u0644\u0641\u0639\u0627\u0644\u0629\nsettings-all-caption = \u0634\u0631\u062D \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0643\u0627\u0645\u0644\nsettings-no-provenance = \u0644\u0627 \u062A\u0648\u062C\u062F \u0642\u064A\u0645\u0629 \u0641\u0639\u0627\u0644\u0629 \u0645\u062A\u0627\u062D\u0629 \u0644\u0647\u0630\u0627 \u0627\u0644\u0645\u0641\u062A\u0627\u062D.\ndocs-title = \u0627\u0644\u0648\u062B\u0627\u0626\u0642\ndocs-version = \u0648\u062B\u0627\u0626\u0642 \u0645\u062B\u0628\u062A\u0629 \u0644\u0644\u0625\u0635\u062F\u0627\u0631 { $version }.\ndocs-toc-label = \u0623\u0642\u0633\u0627\u0645 \u0627\u0644\u0648\u062B\u0627\u0626\u0642\ndocs-intro = \u0648\u062B\u0627\u0626\u0642 \u0645\u062F\u0645\u062C\u0629 \u0648\u0645\u0624\u0631\u062E\u0629 \u0639\u0646\u062F \u0645\u0631\u0627\u0633\u064A \u0645\u062B\u0628\u062A\u0629 \u0644\u0644\u0625\u0635\u062F\u0627\u0631.\ndocs-pinned-anchor = \u0639\u0631\u0636 \u0627\u0644\u0645\u0631\u0633\u0627\u0629 \u0627\u0644\u0645\u062B\u0628\u062A\u0629: { $anchor }\ndiagnostics-update = \u062A\u062D\u062F\u064A\u062B \u0625\u0635\u062F\u0627\u0631 \u0645\u0648\u0642\u0651\u0639\ndiagnostics-update-intro = \u062A\u062D\u0642\u0642 \u0645\u0646 \u0628\u064A\u0627\u0646 \u0625\u0635\u062F\u0627\u0631 \u0645\u0648\u0642\u0651\u0639 \u0648\u0637\u0628\u0651\u0642 \u0645\u062E\u0631\u062C\u0647 \u0639\u0628\u0631 \u0641\u062A\u062D\u062A\u064A A/B \u0641\u064A \u0627\u0644\u062E\u0627\u062F\u0645. \u064A\u062A\u062D\u0642\u0642 \u0627\u0644\u062A\u062E\u0637\u064A\u0637 \u0645\u0646 \u0627\u0644\u062A\u0648\u0627\u0642\u064A\u0639 \u0648\u0627\u0644\u0642\u0646\u0627\u0629 \u0648\u0639\u062F\u0627\u062F \u0645\u0646\u0639 \u0627\u0644\u062A\u0631\u0627\u062C\u0639 \u0648\u0627\u0644\u0645\u0644\u062E\u0635\u0627\u062A \u0642\u0628\u0644 \u0623\u064A \u062A\u063A\u064A\u064A\u0631 \u0641\u064A \u0627\u0644\u0641\u062A\u062D\u0629.\ndiagnostics-update-manifest = JSON \u0644\u0628\u064A\u0627\u0646 \u0627\u0644\u062A\u0648\u0642\u064A\u0639\ndiagnostics-update-manifest-required = \u0623\u062F\u062E\u0644 JSON \u0644\u0628\u064A\u0627\u0646 \u0627\u0644\u0625\u0635\u062F\u0627\u0631 \u0627\u0644\u0645\u0648\u0642\u0651\u0639 \u0642\u0628\u0644 \u0627\u0644\u062A\u062E\u0637\u064A\u0637.\ndiagnostics-update-artifact = \u0645\u0633\u0627\u0631 \u0627\u0644\u0645\u062E\u0631\u062C \u0639\u0644\u0649 \u0645\u0636\u064A\u0641 \u0627\u0644\u062E\u0627\u062F\u0645\ndiagnostics-update-artifact-required = \u0623\u062F\u062E\u0644 \u0645\u0633\u0627\u0631 \u0627\u0644\u0645\u062E\u0631\u062C \u0627\u0644\u0645\u062D\u0644\u064A \u0639\u0644\u0649 \u0645\u0636\u064A\u0641 \u0627\u0644\u062E\u0627\u062F\u0645 \u0642\u0628\u0644 \u0627\u0644\u062A\u0637\u0628\u064A\u0642.\ndiagnostics-update-plan-button = \u062E\u0637\u0637 \u0627\u0644\u062A\u062D\u062F\u064A\u062B\ndiagnostics-update-plan-missing = \u062E\u0637\u0637 \u062A\u062D\u062F\u064A\u062B \u0625\u0635\u062F\u0627\u0631 \u0645\u0648\u0642\u0651\u0639 \u0642\u0628\u0644 \u062A\u0637\u0628\u064A\u0642\u0647.\ndiagnostics-update-plan-stale = \u062A\u063A\u064A\u0651\u0631 \u0627\u0644\u0628\u064A\u0627\u0646 \u0628\u0639\u062F \u0627\u0644\u062A\u062E\u0637\u064A\u0637\u061B \u0623\u0639\u062F \u062A\u062E\u0637\u064A\u0637 \u0627\u0644\u062A\u062D\u062F\u064A\u062B.\ndiagnostics-update-plan-ready = \u062E\u0637\u0629 \u0627\u0644\u062A\u062D\u062F\u064A\u062B \u062C\u0627\u0647\u0632\u0629 \u0644\u0640 { $release }.\ndiagnostics-update-plan-result = \u062E\u0637\u0629 \u062A\u062D\u062F\u064A\u062B \u0645\u0648\u062B\u0642\u0629\ndiagnostics-update-result = \u0646\u062A\u064A\u062C\u0629 \u0627\u0644\u062A\u062D\u062F\u064A\u062B\ndiagnostics-update-release = \u0627\u0644\u0625\u0635\u062F\u0627\u0631\ndiagnostics-update-channel = \u0627\u0644\u0642\u0646\u0627\u0629\ndiagnostics-update-action = \u0627\u0644\u0625\u062C\u0631\u0627\u0621\ndiagnostics-update-stored-counter = \u0627\u0644\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u062E\u0632\u0651\u0646\ndiagnostics-update-proposed-counter = \u0627\u0644\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0642\u062A\u0631\u062D\ndiagnostics-update-health-check = \u0641\u062D\u0635 \u0627\u0644\u0633\u0644\u0627\u0645\u0629 \u0645\u0637\u0644\u0648\u0628\ndiagnostics-update-current-release = \u0627\u0644\u0625\u0635\u062F\u0627\u0631 \u0627\u0644\u062D\u0627\u0644\u064A\ndiagnostics-update-none = \u0644\u0627 \u0634\u064A\u0621\ndiagnostics-update-diff = \u0641\u0631\u0642 \u0627\u0644\u062E\u0637\u0629\ndiagnostics-update-field = \u0627\u0644\u062D\u0642\u0644\ndiagnostics-update-previous = \u0627\u0644\u0633\u0627\u0628\u0642\ndiagnostics-update-next = \u0627\u0644\u0645\u0642\u062A\u0631\u062D\ndiagnostics-update-confirm = \u0631\u0627\u062C\u0639\u062A \u0627\u0644\u062E\u0637\u0629 \u0648\u0623\u0624\u0643\u062F \u062A\u0641\u0639\u064A\u0644 \u0627\u0644\u0641\u062A\u062D\u0629 \u0623\u0648 \u0627\u0644\u062A\u0631\u0627\u062C\u0639 \u0639\u0646\u0647\u0627.\ndiagnostics-update-apply-button = \u0637\u0628\u0651\u0642 \u0627\u0644\u062A\u062D\u062F\u064A\u062B\ndiagnostics-update-applied = \u062A\u0645 \u062A\u0641\u0639\u064A\u0644 \u0627\u0644\u062A\u062D\u062F\u064A\u062B \u0641\u064A \u0627\u0644\u0641\u062A\u062D\u0629 { $slot } \u0628\u0627\u0633\u0645 { $release } \u0628\u0627\u0644\u0639\u062F\u0627\u062F { $counter }.\ndiagnostics-update-rolled-back = \u062A\u0645 \u0627\u0644\u062A\u0631\u0627\u062C\u0639 \u0639\u0646 \u0627\u0644\u062A\u062D\u062F\u064A\u062B\u061B \u0641\u0634\u0644\u062A \u0627\u0644\u0641\u062A\u062D\u0629 { $slot } \u0641\u064A \u0641\u062D\u0648\u0635 \u0627\u0644\u0633\u0644\u0627\u0645\u0629. \u0627\u0644\u0633\u0628\u0628: { $cause }.\ndiagnostics-update-activated = \u0645\u0641\u0639\u0651\u0644\ndiagnostics-update-slot = \u0627\u0644\u0641\u062A\u062D\u0629\ndiagnostics-update-release-id = \u0645\u0639\u0631\u0651\u0641 \u0627\u0644\u0625\u0635\u062F\u0627\u0631\ndiagnostics-update-counter = \u0627\u0644\u0639\u062F\u0627\u062F\ndiagnostics-update-previous-release = \u0627\u0644\u0625\u0635\u062F\u0627\u0631 \u0627\u0644\u0633\u0627\u0628\u0642\ndiagnostics-update-cause = \u0627\u0644\u0633\u0628\u0628\ndiagnostics-update-unknown-cause = \u0633\u0628\u0628 \u063A\u064A\u0631 \u0645\u0639\u0631\u0648\u0641\ndiagnostics-system = \u062A\u0634\u062E\u064A\u0635 \u0627\u0644\u062E\u062F\u0645\u0629\ndiagnostics-service = \u0627\u0644\u062E\u062F\u0645\u0629 \u0627\u0644\u0646\u0634\u0637\u0629\ndiagnostics-process = \u0627\u0644\u0639\u0645\u0644\u064A\u0629\ndiagnostics-state-dir = \u062F\u0644\u064A\u0644 \u0627\u0644\u062D\u0627\u0644\u0629\ndiagnostics-session-file = \u0645\u0644\u0641 \u0627\u0644\u062C\u0644\u0633\u0629\ndiagnostics-workloads-count = \u0623\u062D\u0645\u0627\u0644 \u0627\u0644\u0639\u0645\u0644\ndiagnostics-subscribers = \u0645\u0634\u062A\u0631\u0643\u0648 \u0627\u0644\u0623\u062D\u062F\u0627\u062B\ndiagnostics-telemetry = \u0648\u0636\u0639 \u0627\u0644\u0642\u064A\u0627\u0633 \u0639\u0646 \u0628\u064F\u0639\u062F\ndiagnostics-qlog-counters = \u0627\u062D\u062A\u0641\u0627\u0638 qlog\ndiagnostics-subsystems = \u0627\u0644\u0623\u0646\u0638\u0645\u0629 \u0627\u0644\u0641\u0631\u0639\u064A\u0629\ndiagnostics-subsystem = \u0627\u0644\u0646\u0638\u0627\u0645 \u0627\u0644\u0641\u0631\u0639\u064A\ndiagnostics-status = \u0627\u0644\u062D\u0627\u0644\u0629\ndiagnostics-detail = \u0627\u0644\u062A\u0641\u0627\u0635\u064A\u0644\ndiagnostics-metrics = \u0627\u0644\u0645\u0642\u0627\u064A\u064A\u0633\ndiagnostics-metrics-caption = \u0645\u0642\u0627\u064A\u064A\u0633 \u0627\u0644\u062E\u062F\u0645\u0629 \u0648\u0627\u0644\u062A\u0634\u063A\u064A\u0644 \u0648\u0627\u0644\u062A\u062D\u062F\u064A\u062B \u0648\u0627\u0644\u0646\u0638\u0627\u0645 \u0627\u0644\u0645\u062C\u0645\u0639\u0629\ndiagnostics-metric = \u0627\u0644\u0645\u0642\u064A\u0627\u0633\ndiagnostics-labels = \u0627\u0644\u062A\u0633\u0645\u064A\u0627\u062A\ndiagnostics-sources = \u0627\u0644\u062A\u0637\u0628\u064A\u0642\u0627\u062A \u0648\u0627\u0644\u0645\u0635\u0627\u062F\u0631\ndiagnostics-sources-intro = \u0639\u0631\u0636 \u0645\u062C\u0645\u0651\u0639 \u0644\u0648\u0627\u062C\u0647\u0629 \u0633\u0637\u062D \u0627\u0644\u0645\u0643\u062A\u0628 \u0648\u0627\u0644\u062E\u0627\u062F\u0645 \u0648\u062E\u062F\u0645\u0627\u062A \u0627\u0644\u0623\u062F\u0648\u0627\u0631 \u0648\u0641\u062D\u0648\u0635 \u0627\u0644\u062E\u062F\u0645\u0627\u062A \u0627\u0644\u0627\u062E\u062A\u064A\u0627\u0631\u064A\u0629.\ndiagnostics-shell = \u0648\u0627\u062C\u0647\u0629 \u0633\u0637\u062D \u0627\u0644\u0645\u0643\u062A\u0628\ndiagnostics-probes = \u0641\u062D\u0648\u0635 \u0627\u0644\u062E\u062F\u0645\u0627\u062A\ndiagnostics-probes-count = \u0627\u0644\u0641\u062D\u0648\u0635 \u0627\u0644\u0645\u0647\u064A\u0623\u0629\ndiagnostics-no-probes = \u0644\u0627 \u062A\u0648\u062C\u062F \u0641\u062D\u0648\u0635 \u062E\u062F\u0645\u0627\u062A \u062E\u0627\u0631\u062C\u064A\u0629 \u0645\u0647\u064A\u0623\u0629.\ndiagnostics-probe = \u0627\u0644\u062E\u062F\u0645\u0629\ndiagnostics-update-source = \u0645\u0635\u062F\u0631 \u0627\u0644\u062A\u062D\u062F\u064A\u062B \u0645\u0647\u064A\u0623\ndiagnostics-update-manifest-url = \u0639\u0646\u0648\u0627\u0646 URL \u0644\u0628\u064A\u0627\u0646 \u0627\u0644\u062A\u0648\u0642\u064A\u0639\ndiagnostics-update-artifact-url = \u0639\u0646\u0648\u0627\u0646 URL \u0644\u0644\u0645\u062E\u0631\u062C \u0639\u0644\u0649 \u0645\u0636\u064A\u0641 \u0627\u0644\u062E\u0627\u062F\u0645\ndiagnostics-update-source-exclusive = \u0627\u0633\u062A\u062E\u062F\u0645 JSON \u0644\u0628\u064A\u0627\u0646 \u0627\u0644\u062A\u0648\u0642\u064A\u0639 \u0623\u0648 \u0639\u0646\u0648\u0627\u0646 URL \u0644\u0644\u0628\u064A\u0627\u0646\u060C \u0648\u0644\u064A\u0633 \u0643\u0644\u064A\u0647\u0645\u0627.\ndiagnostics-update-artifact-exclusive = \u0627\u0633\u062A\u062E\u062F\u0645 \u0645\u0633\u0627\u0631 \u0627\u0644\u0645\u062E\u0631\u062C \u0623\u0648 \u0639\u0646\u0648\u0627\u0646 URL \u0644\u0644\u0645\u062E\u0631\u062C\u060C \u0648\u0644\u064A\u0633 \u0643\u0644\u064A\u0647\u0645\u0627.\ndiagnostics-support-prepare = \u062A\u062D\u0636\u064A\u0631 \u062D\u0632\u0645\u0629 \u0645\u0646\u0642\u0651\u062D\u0629\ndiagnostics-support-preview = \u0645\u0639\u0627\u064A\u0646\u0629 \u0627\u0644\u062D\u0632\u0645\u0629 \u0627\u0644\u0645\u0646\u0642\u0651\u062D\u0629\ndiagnostics-support-digest = \u0627\u0644\u0628\u0635\u0645\u0629 (SHA-384)\ndiagnostics-support-artifacts = \u0627\u0644\u0645\u062E\u0631\u062C\u0627\u062A\ndiagnostics-support-redactions = \u0627\u0644\u062A\u0646\u0642\u064A\u062D\u0627\u062A\ndiagnostics-support-ready = \u062C\u0627\u0647\u0632 \u0644\u0644\u0645\u0648\u0627\u0641\u0642\u0629\ndiagnostics-support-reviewer = \u0627\u0644\u0645\u0631\u0627\u062C\u0639\ndiagnostics-support-reviewer-required = \u0623\u062F\u062E\u0644 \u0645\u0639\u0631\u0651\u0641 \u0627\u0644\u0645\u0631\u0627\u062C\u0639 \u0642\u0628\u0644 \u0643\u062A\u0627\u0628\u0629 \u0627\u0644\u062D\u0632\u0645\u0629.\ndiagnostics-support-write = \u0643\u062A\u0627\u0628\u0629 \u0627\u0644\u062D\u0632\u0645\u0629 \u0627\u0644\u0645\u0639\u062A\u0645\u062F\u0629\ndiagnostics-support-written = \u062A\u0645\u062A \u0643\u062A\u0627\u0628\u0629 \u0627\u0644\u062D\u0632\u0645\u0629 \u0627\u0644\u0645\u0639\u062A\u0645\u062F\u0629\ndiagnostics-support-output = \u062F\u0644\u064A\u0644 \u0627\u0644\u0625\u062E\u0631\u0627\u062C\ndiagnostics-support-manifest = \u0645\u0633\u0627\u0631 \u0627\u0644\u0628\u064A\u0627\u0646\ndiagnostics-support-preview-ready = \u062A\u0645 \u062A\u062D\u0636\u064A\u0631 \u0645\u0639\u0627\u064A\u0646\u0629 \u062D\u0632\u0645\u0629 \u0627\u0644\u062F\u0639\u0645 \u0644\u0644\u0645\u0631\u0627\u062C\u0639\u0629.\ndiagnostics-support-preview-required = \u062D\u0636\u0651\u0631 \u062D\u0632\u0645\u0629 \u062F\u0639\u0645 \u0645\u0646\u0642\u0651\u062D\u0629 \u0642\u0628\u0644 \u0643\u062A\u0627\u0628\u062A\u0647\u0627.\ndiagnostics-support-written-ready = \u062A\u0645\u062A \u0643\u062A\u0627\u0628\u0629 \u062D\u0632\u0645\u0629 \u0627\u0644\u062F\u0639\u0645 \u0627\u0644\u0645\u0639\u062A\u0645\u062F\u0629 \u0641\u064A \u062F\u0644\u064A\u0644 \u0627\u0644\u062D\u0627\u0644\u0629.\nsettings-kind = \u0627\u0644\u0646\u0648\u0639\nsettings-default = \u0627\u0644\u0627\u0641\u062A\u0631\u0627\u0636\u064A\nsettings-no-changes = \u063A\u064A\u0651\u0631 \u0625\u0639\u062F\u0627\u062F\u064B\u0627 \u0648\u0627\u062D\u062F\u064B\u0627 \u0639\u0644\u0649 \u0627\u0644\u0623\u0642\u0644 \u0642\u0628\u0644 \u0627\u0644\u062A\u062C\u0647\u064A\u0632.\nsettings-invalid-value = \u0642\u064A\u0645\u0629 \u063A\u064A\u0631 \u0635\u0627\u0644\u062D\u0629 \u0644\u0640 { $key }.\nsettings-staged = \u0627\u0644\u0642\u064A\u0645\u0629 \u0627\u0644\u0645\u062C\u0647\u0632\u0629: { $value }\ntransfer-id = \u0645\u0639\u0631\u0651\u0641 \u0627\u0644\u0646\u0642\u0644\ntransfer-state = \u0627\u0644\u062D\u0627\u0644\u0629\ntransfer-progress = \u0627\u0644\u062A\u0642\u062F\u0645\ndiagnostics-none = \u0644\u0627 \u062A\u0648\u062C\u062F \u0625\u062F\u062E\u0627\u0644\u0627\u062A \u0645\u062A\u0627\u062D\u0629.\nplugin-fuel-header = \u0627\u0644\u0648\u0642\u0648\u062F\nplan-stale = \u062A\u063A\u064A\u0631\u062A \u0627\u0644\u0645\u062F\u062E\u0644\u0627\u062A \u0623\u062B\u0646\u0627\u0621 \u0627\u0644\u062A\u062E\u0637\u064A\u0637\u061B \u0623\u0639\u062F \u0627\u0644\u062A\u062E\u0637\u064A\u0637.\nradio-card = \u0645\u0648\u062F\u0645 \u0644\u0627\u0633\u0644\u0643\u064A \u062E\u0627\u0631\u062C\u064A\nradio-card-caption = \u0627\u0644\u0646\u0638\u0627\u0645 \u0627\u0644\u0641\u0631\u0639\u064A \u0648\u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0644\u0627\u0633\u0644\u0643\u064A\u0629\n\nmessages-card = \u0627\u0644\u0631\u0633\u0627\u0626\u0644\nmessages-intro = \u0627\u0644\u0625\u0631\u0633\u0627\u0644 \u0639\u0628\u0631 \u0627\u0644\u0623\u063A\u0644\u0641\u0629 \u062A\u0644\u0642\u0627\u0626\u064A\u064B\u0627. \u0631\u0648\u0627\u0628\u0637 E0 \u0627\u0644\u0645\u0642\u064A\u0651\u062F\u0629 \u062A\u0635\u0637\u0641\u0651\u0641 \u0637\u0631\u0648\u062F \u0627\u0644\u062A\u062E\u0632\u064A\u0646 \u0648\u0625\u0639\u0627\u062F\u0629 \u0627\u0644\u062A\u0648\u062C\u064A\u0647\u060C \u0648\u0631\u0648\u0627\u0628\u0637 \u0627\u0644\u0646\u0637\u0627\u0642 \u0627\u0644\u0639\u0631\u064A\u0636 \u062A\u0633\u062A\u062E\u062F\u0645 \u062A\u062F\u0641\u0642\u0627\u062A \u0645\u0628\u0627\u0634\u0631\u0629\u060C \u0648\u0627\u0644\u0645\u0631\u062D\u0651\u0644\u0648\u0646 \u064A\u062D\u0648\u0651\u0644\u0648\u0646 \u0628\u064A\u0646\u0647\u0627.\nmessages-local-id = \u0627\u0644\u0647\u0648\u064A\u0629 \u0627\u0644\u0645\u062D\u0644\u064A\u0629\nmessages-store-location = \u0645\u0648\u0642\u0639 \u0627\u0644\u062A\u062E\u0632\u064A\u0646 \u0648\u0625\u0639\u0627\u062F\u0629 \u0627\u0644\u062A\u0648\u062C\u064A\u0647\nmessages-store-usage = \u0627\u0633\u062A\u062E\u062F\u0627\u0645 \u0627\u0644\u062A\u062E\u0632\u064A\u0646 \u0648\u0625\u0639\u0627\u062F\u0629 \u0627\u0644\u062A\u0648\u062C\u064A\u0647\nmessages-destination-label = \u0627\u0644\u0648\u062C\u0647\u0629\nmessages-body-label = \u0627\u0644\u0631\u0633\u0627\u0644\u0629\nmessages-expiry = \u0627\u0646\u062A\u0647\u0627\u0621 \u0635\u0644\u0627\u062D\u064A\u0629 \u0627\u0644\u062A\u062E\u0632\u064A\u0646 \u0648\u0625\u0639\u0627\u062F\u0629 \u0627\u0644\u062A\u0648\u062C\u064A\u0647\nmessages-expiry-label = \u062A\u062C\u0627\u0648\u0632 \u0645\u062F\u0629 \u0627\u0644\u0635\u0644\u0627\u062D\u064A\u0629 (\u0628\u0627\u0644\u062B\u0648\u0627\u0646\u064A\u060C 0 = \u0627\u0644\u0627\u0641\u062A\u0631\u0627\u0636\u064A)\nmessages-send = \u0625\u0631\u0633\u0627\u0644 \u0627\u0644\u0631\u0633\u0627\u0644\u0629\nmessages-required = \u0623\u062F\u062E\u0644 \u0648\u062C\u0647\u0629 \u0648\u0646\u0635 \u0627\u0644\u0631\u0633\u0627\u0644\u0629 \u0642\u0628\u0644 \u0627\u0644\u0625\u0631\u0633\u0627\u0644.\nmessages-sent = \u062A\u0645\u062A \u0625\u0636\u0627\u0641\u0629 \u0627\u0644\u0631\u0633\u0627\u0644\u0629 { $id } \u0625\u0644\u0649 \u0642\u0627\u0626\u0645\u0629 \u0627\u0644\u0627\u0646\u062A\u0638\u0627\u0631 \u0639\u0628\u0631 { $envelope }.\nmessages-empty = \u0644\u0627 \u062A\u0648\u062C\u062F \u0631\u0633\u0627\u0626\u0644 \u0628\u0639\u062F.\nmessages-caption = \u0627\u0644\u0631\u0633\u0627\u0626\u0644 \u0627\u0644\u0648\u0627\u0631\u062F\u0629 \u0648\u0627\u0644\u0635\u0627\u062F\u0631\u0629 \u0648\u0627\u0644\u0645\u0631\u062D\u0651\u0644\u0629\nmessages-direction = \u0627\u0644\u0627\u062A\u062C\u0627\u0647\nmessages-source = \u0627\u0644\u0645\u0635\u062F\u0631\nmessages-destination = \u0627\u0644\u0648\u062C\u0647\u0629\nmessages-envelope = \u0627\u0644\u063A\u0644\u0627\u0641\nmessages-status = \u0627\u0644\u062D\u0627\u0644\u0629\nmessages-body = \u0627\u0644\u0646\u0635\n\ndiagnostics-fastpath-sessions = \u0623\u0646\u0641\u0627\u0642 \u0633\u0631\u064A\u0639\u0629\ndiagnostics-fastpath-caption = \u062C\u0644\u0633\u0627\u062A QUIC \u0645\u0648\u062B\u0651\u0642\u0629\ndiagnostics-fastpath-session = \u0627\u0644\u062C\u0644\u0633\u0629\ndiagnostics-fastpath-path = \u0627\u0644\u0645\u0633\u0627\u0631\ndiagnostics-fastpath-remote = \u0627\u0644\u0628\u0639\u064A\u062F\ndiagnostics-fastpath-tun = TUN\ndiagnostics-fastpath-datagrams = \u062D\u0632\u0645 \u0646\u062D\u0648/\u0645\u0646 QUIC\n\ndiagnostics-mesh-paths = \u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u0634\u0628\u0643\u0629\ndiagnostics-mesh-paths-caption = \u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u0642\u0641\u0632\u0629 \u0627\u0644\u062A\u0627\u0644\u064A\u0629 \u0627\u0644\u0645\u0643\u062A\u0633\u0628\u0629\ndiagnostics-mesh-destination = \u0627\u0644\u0648\u062C\u0647\u0629\ndiagnostics-mesh-next-hop = \u0627\u0644\u0642\u0641\u0632\u0629 \u0627\u0644\u062A\u0627\u0644\u064A\u0629\ndiagnostics-mesh-interface = \u0627\u0644\u0648\u0627\u062C\u0647\u0629\ndiagnostics-mesh-hops = \u0627\u0644\u0642\u0641\u0632\u0627\u062A\ndiagnostics-mesh-expires = \u064A\u0646\u062A\u0647\u064A (\u0645\u0644\u0644\u064A \u062B\u0627\u0646\u064A\u0629)\n\ndiagnostics-resource-transfers = \u0646\u0642\u0644 \u0627\u0644\u0645\u0648\u0627\u0631\u062F\ndiagnostics-resource-transfers-caption = \u062A\u0642\u062F\u0645 \u0627\u0644\u0645\u0648\u0627\u0631\u062F \u0627\u0644\u0645\u0642\u064A\u0651\u062F\u0629\ndiagnostics-resource-id = \u0627\u0644\u0645\u0648\u0631\u062F\ndiagnostics-resource-direction = \u0627\u0644\u0627\u062A\u062C\u0627\u0647\ndiagnostics-resource-state = \u0627\u0644\u062D\u0627\u0644\u0629\ndiagnostics-resource-progress = \u0627\u0644\u0643\u062A\u0644\ndiagnostics-resource-bytes = \u0627\u0644\u0628\u0627\u064A\u062A\u0627\u062A\n\ndiagnostics-telemetry-consent = \u0645\u0648\u0627\u0641\u0642\u0629 \u0627\u0644\u0642\u064A\u0627\u0633 \u0639\u0646 \u0628\u064F\u0639\u062F\ndiagnostics-telemetry-active = \u0646\u0634\u0637\ndiagnostics-telemetry-private = \u062A\u0635\u062F\u064A\u0631 \u062E\u0627\u0635\ndiagnostics-telemetry-public = \u0646\u0634\u0631 \u0639\u0627\u0645\ndiagnostics-telemetry-fields = \u0627\u0644\u062D\u0642\u0648\u0644 \u0627\u0644\u0639\u0627\u0645\u0629\ndiagnostics-telemetry-expires = \u064A\u0646\u062A\u0647\u064A (\u0645\u0644\u0644\u064A \u062B\u0627\u0646\u064A\u0629)\ndiagnostics-telemetry-digest = \u0645\u0644\u062E\u0635 \u0627\u0644\u0646\u0637\u0627\u0642\ndiagnostics-telemetry-enable-private = \u062A\u0641\u0639\u064A\u0644 \u0627\u0644\u062A\u0635\u062F\u064A\u0631 \u0627\u0644\u062E\u0627\u0635\ndiagnostics-telemetry-enable-public = \u062A\u0641\u0639\u064A\u0644 \u0627\u0644\u0646\u0634\u0631 \u0627\u0644\u0639\u0627\u0645\ndiagnostics-telemetry-fields-input = \u0627\u0644\u062D\u0642\u0648\u0644 \u0627\u0644\u0639\u0627\u0645\u0629 (\u0645\u0641\u0635\u0648\u0644\u0629 \u0628\u0641\u0648\u0627\u0635\u0644)\ndiagnostics-telemetry-expires-at = \u0627\u0646\u062A\u0647\u0627\u0621 \u0627\u0644\u0645\u0648\u0627\u0641\u0642\u0629 (\u0645\u0644\u0644\u064A \u062B\u0627\u0646\u064A\u0629)\ndiagnostics-telemetry-authorization-expires = \u0627\u0646\u062A\u0647\u0627\u0621 \u0627\u0644\u062A\u0641\u0648\u064A\u0636 (\u0645\u0644\u0644\u064A \u062B\u0627\u0646\u064A\u0629)\ndiagnostics-telemetry-step-up = \u062A\u0645 \u062A\u0623\u0643\u064A\u062F \u0627\u0644\u062A\u062D\u0642\u0642 \u0627\u0644\u0625\u0636\u0627\u0641\u064A \u0644\u0644\u0645\u0627\u0644\u0643\ndiagnostics-telemetry-grant = \u0645\u0646\u062D \u0627\u0644\u0645\u0648\u0627\u0641\u0642\u0629\ndiagnostics-telemetry-revoke = \u0633\u062D\u0628 \u0627\u0644\u0645\u0648\u0627\u0641\u0642\u0629\ndiagnostics-telemetry-granted = \u062A\u0645 \u0645\u0646\u062D \u0645\u0648\u0627\u0641\u0642\u0629 \u0627\u0644\u0642\u064A\u0627\u0633 \u0639\u0646 \u0628\u064F\u0639\u062F\ndiagnostics-telemetry-revoked = \u062A\u0645 \u0633\u062D\u0628 \u0645\u0648\u0627\u0641\u0642\u0629 \u0627\u0644\u0642\u064A\u0627\u0633 \u0639\u0646 \u0628\u064F\u0639\u062F\ndiagnostics-telemetry-step-up-required = \u064A\u0644\u0632\u0645 \u062A\u0623\u0643\u064A\u062F \u0627\u0644\u062A\u062D\u0642\u0642 \u0627\u0644\u0625\u0636\u0627\u0641\u064A \u0644\u0644\u0645\u0627\u0644\u0643\n\ndiagnostics-support-inbox = \u0635\u0646\u062F\u0648\u0642 \u0627\u0644\u062F\u0639\u0645\ndiagnostics-support-inbox-id = \u0645\u0639\u0631\u0641 \u0627\u0644\u0635\u0646\u062F\u0648\u0642\ndiagnostics-support-pending = \u0627\u0644\u062D\u0632\u0645 \u0627\u0644\u0645\u0639\u0644\u0642\u0629\ndiagnostics-support-invites = \u0627\u0644\u062F\u0639\u0648\u0627\u062A \u0627\u0644\u0646\u0634\u0637\u0629\ndiagnostics-support-readers = \u0627\u0644\u0642\u0631\u0627\u0621 \u0627\u0644\u0645\u0635\u0631\u062D \u0644\u0647\u0645\n\ndiagnostics-support-recipient = \u0645\u0639\u0631\u0641 \u0627\u0644\u0642\u0627\u0631\u0626 \u0627\u0644\u0645\u0633\u062A\u0644\u0645\ndiagnostics-support-code = \u0631\u0645\u0632 \u0627\u0644\u062A\u062D\u0642\u0642\ndiagnostics-support-ttl-hours = \u0645\u062F\u0629 \u0627\u0644\u0635\u0644\u0627\u062D\u064A\u0629 (\u0633\u0627\u0639\u0627\u062A)\ndiagnostics-support-invite-create = \u0625\u0646\u0634\u0627\u0621 \u062F\u0639\u0648\u0629\ndiagnostics-support-invite-created = \u062A\u0645 \u0625\u0646\u0634\u0627\u0621 \u0627\u0644\u062F\u0639\u0648\u0629\ndiagnostics-support-reader-id = \u0645\u0639\u0631\u0641 \u0627\u0644\u0642\u0627\u0631\u0626\ndiagnostics-support-reader-scopes = \u0627\u0644\u0646\u0637\u0627\u0642\u0627\u062A (\u0645\u0641\u0635\u0648\u0644\u0629 \u0628\u0641\u0648\u0627\u0635\u0644)\ndiagnostics-support-reader-authorize = \u062A\u0641\u0648\u064A\u0636 \u0627\u0644\u0642\u0627\u0631\u0626\ndiagnostics-support-reader-authorized = \u062A\u0645 \u062A\u0641\u0648\u064A\u0636 \u0627\u0644\u0642\u0627\u0631\u0626\ndiagnostics-support-reader-revoke = \u0625\u0644\u063A\u0627\u0621 \u062A\u0641\u0648\u064A\u0636 \u0627\u0644\u0642\u0627\u0631\u0626\ndiagnostics-support-reader-revoked = \u062A\u0645 \u0625\u0644\u063A\u0627\u0621 \u062A\u0641\u0648\u064A\u0636 \u0627\u0644\u0642\u0627\u0631\u0626\ndiagnostics-telemetry-ingest = \u0625\u062F\u062E\u0627\u0644 \u0627\u0644\u0642\u064A\u0627\u0633\u0627\u062A\ndiagnostics-telemetry-ingest-running = \u0642\u064A\u062F \u0627\u0644\u062A\u0634\u063A\u064A\u0644\ndiagnostics-telemetry-ingest-listen = \u0627\u0644\u0627\u0633\u062A\u0645\u0627\u0639\ndiagnostics-telemetry-ingest-window = \u0627\u0644\u0646\u0627\u0641\u0630\u0629 (\u0645\u0644\u0644\u064A \u062B\u0627\u0646\u064A\u0629)\ndiagnostics-telemetry-ingest-threshold = \u0627\u0644\u062D\u062F \u0627\u0644\u0623\u062F\u0646\u0649\ndiagnostics-telemetry-ingest-requests = \u0627\u0644\u0637\u0644\u0628\u0627\u062A\ndiagnostics-telemetry-ingest-accepted = \u0627\u0644\u0645\u0642\u0628\u0648\u0644\u0629\ndiagnostics-telemetry-ingest-rejected = \u0627\u0644\u0645\u0631\u0641\u0648\u0636\u0629\n\ndiagnostics-support-bundle-id = \u0645\u0639\u0631\u0641 \u0627\u0644\u062D\u0632\u0645\u0629\ndiagnostics-support-bundle-list = \u0639\u0631\u0636 \u0627\u0644\u062D\u0632\u0645\ndiagnostics-support-bundle-read = \u0642\u0631\u0627\u0621\u0629 \u0627\u0644\u062D\u0632\u0645\u0629\ndiagnostics-support-bundle-read-state = \u0645\u0642\u0631\u0648\u0621\u0629\ndiagnostics-support-bundle-sender = \u0627\u0644\u0645\u0631\u0633\u0644\ndiagnostics-support-bundle-size = \u0627\u0644\u062D\u062C\u0645\ndiagnostics-support-bundle-envelope = \u063A\u0644\u0627\u0641 \u0627\u0644\u0648\u0643\u064A\u0644\ndiagnostics-support-bundle-digest = \u0627\u0644\u0628\u0635\u0645\u0629\ndiagnostics-support-bundle-untrusted = \u0645\u062D\u062A\u0648\u0649 \u063A\u064A\u0631 \u0645\u0648\u062B\u0648\u0642\ndiagnostics-support-bundle-tools = \u0627\u0633\u062A\u062F\u0639\u0627\u0621\u0627\u062A \u0627\u0644\u0623\u062F\u0648\u0627\u062A \u0645\u0633\u0645\u0648\u062D\u0629\ndiagnostics-support-bundle-respond = \u0627\u0644\u0631\u062F \u0645\u0633\u0645\u0648\u062D\ndiagnostics-support-bundle-notice = \u0625\u0634\u0639\u0627\u0631\n",
  "es": "# Machine-generated translation; pending human review.\n# quantlinks control plane UI catalog (es)\napp-title = plano de control quantlinks\nskip-content = Saltar al contenido principal\nnav-label = Navegaci\xF3n principal\nnav-overview = Resumen\nnav-connect = Conexi\xF3n\nnav-peers-requests = Pares y solicitudes\nnav-transfers = Transferencias\nnav-sites = Sitios\nnav-media = Medios\nnav-plugins = Complementos\nnav-network = Red\nnav-policy = Pol\xEDtica\nnav-resilience = Resiliencia\nnav-diagnostics = Diagn\xF3stico\nnav-settings = Ajustes\nnav-docs = Documentaci\xF3n\nlocale-label = Idioma\nlocale-en = English\nlocale-fr = Fran\xE7ais\nlocale-zh-CN = \u7B80\u4F53\u4E2D\u6587\nlocale-ar = \u0627\u0644\u0639\u0631\u0628\u064A\u0629\nlocale-es = Espa\xF1ol\nlocale-pseudo = Pseudolocale\nlocale-changed = Idioma cambiado.\nhelp-link-aria = Abrir ayuda para { $control }\nloading = Cargando datos del plano de control\u2026\nrefresh = Actualizar\nrefreshed = Estado actualizado.\nconfirm-required = Se requiere confirmaci\xF3n antes de esta acci\xF3n.\nyes = S\xED\nno = No\ncompliant = conforme\nnon-compliant = no conforme\ncontact-window-active = activa\ncontact-window-closed = cerrada\nfooter-renderer-boundary = El renderizador es un cliente sin privilegios: no guarda claves y todas las llamadas usan la interfaz local net-api.\nfooter-build = Compilaci\xF3n { $version } \xB7 documentaci\xF3n integrada versionada\nconnection-status-aria = Estado de conexi\xF3n: { $state }\nconnection-direct = Directa\nconnection-relay = Retransmisi\xF3n\nconnection-degraded = Degradada\nconnection-blocked = Bloqueada\noverview-title = Resumen\noverview-intro = Rol del nodo, preajuste activo, estado del conjunto y telemetr\xEDa de rutas en vivo desde la API de administraci\xF3n local.\noverview-status-card = Estado del nodo\noverview-role = Rol\noverview-preset = Preajuste activo\noverview-generation = Generaci\xF3n de configuraci\xF3n\noverview-envelope = Entorno\noverview-connection = Conexi\xF3n\noverview-peers = Pares\nactive-peers = { $count ->\n    [one] { $count } par activo\n   *[other] { $count } pares activos\n}\noverview-queue = Profundidad de cola\noverview-airtime = Uso de tiempo de aire\noverview-suite = Conjunto\noverview-contact-window = Ventana de contacto\noverview-duty-cycle = Estado del ciclo de trabajo: { $state }.\noverview-paths = Rendimiento y RTT por ruta\noverview-paths-caption = Rutas de pares activas\noverview-no-paths = A\xFAn no se han observado eventos de ruta de par.\noverview-peer = Par\noverview-path = Ruta\noverview-kind = Tipo\noverview-rtt = RTT\noverview-throughput = Rendimiento\nconnect-title = Conexi\xF3n\nconnect-description = Elige un preajuste de intenci\xF3n. Cada preajuste explica qu\xE9 protege y qu\xE9 expone antes de planificar la configuraci\xF3n.\nconnect-preset-label = Preajuste\nconnect-presets-card = Preajustes de intenci\xF3n\nconnect-preset-fast-transfer = Transferencia r\xE1pida\nconnect-preset-private-browse = Navegaci\xF3n privada\nconnect-preset-anonymous = An\xF3nimo\nconnect-preset-lan-mesh = Malla local\nconnect-preset-field = Campo\nconnect-preset-deep-space = Espacio profundo\nconnect-protection-fast-transfer = Maximiza el rendimiento con QUIC directo y multirruta mientras revela las direcciones de los pares directos.\nconnect-protection-private-browse = A\xEDsla el tr\xE1fico superpuesto del DNS p\xFAblico y lo enruta por pares de confianza.\nconnect-protection-anonymous = Enruta por guardas superpuestos para reducir la correlaci\xF3n por observadores; el rendimiento es intencionalmente menor.\nconnect-protection-lan-mesh = Mantiene el tr\xE1fico en el segmento de malla local para dispositivos cercanos sin descubrimiento p\xFAblico.\nconnect-protection-field = Selecciona el plano de parcelas E0 y el comportamiento de retransmisi\xF3n restringido; los medios en vivo y la VPN TUN no est\xE1n disponibles.\nconnect-protection-deep-space = Selecciona ventanas de contacto as\xEDncronas y entrega de espacio profundo; no se ofrece medios bidireccionales.\nconnect-select-preset = Seleccionar preajuste { $preset }\nconnect-preset-changed = Vista previa del preajuste establecida en { $preset }.\nconnect-preset-applied = Preajuste aplicado: { $preset }.\npeers-title = Pares y solicitudes\npeers-intro = Las delegaciones de capacidades pendientes aparecen como vistas previas del efecto con procedencia y revocaci\xF3n acotada.\npeers-summary-card = Resumen de pares\nrequests-title = Bandeja de delegaciones pendientes\nrequests-intro = Revisa el efecto, la cadena de procedencia y el alcance antes de conceder autoridad. Revisar una solicitud nunca revela un token sin procesar.\nrequests-empty = No hay solicitudes de delegaci\xF3n pendientes.\ndelegation-count = { $count ->\n    [one] { $count } delegaci\xF3n pendiente\n   *[other] { $count } delegaciones pendientes\n}\ndelegation-card-label = Solicitud de delegaci\xF3n de { $requester }\ngranted-by = { $name } { $gender ->\n    [masculine] (\xE9l)\n    [feminine] (ella)\n   *[other] (elle)\n}\ndelegation-effect-preview = Vista previa del efecto\ndelegation-effect-read-files = Puede leer { $resource } hasta { $expires }.\ndelegation-effect-send-media = Puede enviar y recibir { $resource } hasta { $expires }.\ndelegation-effect-write-site = Puede publicar actualizaciones en { $resource } hasta { $expires }.\nexpires-relative = Expira { $relative }.\ndelegation-provenance = Cadena de procedencia\nprovenance-root = Sesi\xF3n ra\xEDz: { $signer }\nprovenance-device = Delegaci\xF3n de dispositivo: { $signer }\nprovenance-plugin = Solicitud de complemento: { $signer }\ndelegation-scopes = Capacidades acotadas\ndelegation-no-raw = Los tokens sin procesar y el material de clave nunca se muestran aqu\xED.\nrequest-developer-disclosure = Divulgaci\xF3n para desarrolladores (codificaciones y CID)\nrequest-encoding = Codificaci\xF3n\nrequest-cid = CID\nrequest-byte-range = Rango de bytes\ndelegation-revoke = Revocar esta delegaci\xF3n\ndelegation-revoked-status = Delegaci\xF3n revocada; el uso futuro se bloquea de inmediato.\ndelegation-revoke-failed = El demonio no revoc\xF3 esta delegaci\xF3n.\ndelegation-revoked-count = { $count ->\n    [one] { $count } delegaci\xF3n revocada en esta sesi\xF3n.\n   *[other] { $count } delegaciones revocadas en esta sesi\xF3n.\n}\ntransfers-title = Transferencias\nworkloads-caption = Cargas de trabajo supervisadas\nworkloads-empty = No hay cargas de trabajo de este tipo.\nworkload-id = Identificador\nworkload-kind = Tipo\nworkload-state = Estado\nworkload-cause = Causa terminal\nworkload-restarts = Reinicios\nsites-title = Sitios\nsites-config-card = Procedencia de configuraci\xF3n de sitios\nmedia-title = Medios\nmedia-sessions-card = Sesiones de medios\nmedia-sessions-caption = Sesiones de medios observadas\nmedia-session = Sesi\xF3n\nmedia-kind = Tipo\nmedia-state = Estado\nmedia-bitrate = Tasa de bits (bps)\nplugins-title = Complementos\nplugins-accounting-card = Alcance del token y contabilidad de recursos de complementos\nplugins-accounting-intro = Cada complemento se ejecuta con un token acotado y contabilidad expl\xEDcita de combustible, memoria y disco.\nplugins-accounting-caption = Contabilidad de complementos\nplugin-token-scope = Alcance del token\nplugin-memory = Memoria\nplugin-disk = Disco\nplugin-fuel = { $fuel } combustible\nplugin-scope-read = solo lectura\nplugin-accounting-unavailable = La contabilidad del complemento no est\xE1 disponible.\nnetwork-title = Red\nnetwork-config-card = Claves efectivas de red, enrutamiento, resolutor y VPN\nnetwork-config-caption = Configuraci\xF3n de red con procedencia\nnetwork-kill-switch-card = Interruptor de seguridad\nnetwork-kill-switch = Interruptor de seguridad\nnetwork-kill-switch-explainer = El interruptor est\xE1 vinculado a la vitalidad del t\xFAnel y repara el estado del cortafuegos al reconectar.\nnetwork-kill-switch-on = Interruptor activado en esta propuesta.\nnetwork-kill-switch-off = Interruptor desactivado en esta propuesta.\nnetwork-emergency-card = Parada de emergencia\nnetwork-emergency-stop = Parada de emergencia\nnetwork-emergency-confirm = Confirmo que la parada de emergencia puede desmontar t\xFAneles y restaurar la red del host.\nnetwork-emergency-complete = Parada de emergencia completada.\nnetwork-emergency-incomplete = La parada de emergencia termin\xF3 con pasos incompletos.\nnetwork-plan-card = Planificar y aplicar configuraci\xF3n\nnetwork-plan-diff = Parche TOML deseado\nnetwork-plan-button = Planificar configuraci\xF3n\nnetwork-plan-ready = Plan de configuraci\xF3n listo para revisi\xF3n.\nnetwork-plan-missing = Planifica un cambio de configuraci\xF3n antes de aplicarlo.\nnetwork-plan-generations = Generaci\xF3n\nnetwork-plan-airtime = Tiempo de aire previsto\nnetwork-airtime-ms = { $value } ms\nnetwork-plan-torn-sessions = Sesiones cerradas\nnetwork-plan-torn-tunnels = T\xFAneles cerrados\nnetwork-plan-envelopes = Entornos afectados\nnetwork-plan-suite = Implicaciones del conjunto\nnetwork-plan-contact = Implicaciones del plan de contacto\nnetwork-plan-changes = Cambios tipados de configuraci\xF3n\nnetwork-plan-class = Clase\nnetwork-plan-kind = Tipo\nnetwork-plan-old = Valor anterior\nnetwork-plan-new = Valor nuevo\nnetwork-confirm-apply = Revis\xE9 el plan y confirmo su aplicaci\xF3n.\nnetwork-apply-button = Aplicar configuraci\xF3n\nnetwork-applied = Configuraci\xF3n aplicada en la generaci\xF3n { $generation }.\noperation-latest-card = \xDAltima operaci\xF3n\noperation-id = Operaci\xF3n\noperation-kind = Tipo\noperation-state = Estado\noperation-progress = Progreso\npolicy-title = Pol\xEDtica\npolicy-intro = Procedencia del paquete de pol\xEDtica efectivo y estado del conjunto criptogr\xE1fico.\npolicy-suite-card = Estado del conjunto\ncrypto-suite-id = ID del conjunto\ncrypto-suite-state = Estado del conjunto\npolicy-provenance = Procedencia de la pol\xEDtica\npolicy-config-card = Entradas de configuraci\xF3n de pol\xEDtica\npolicy-config-caption = Claves de pol\xEDtica con procedencia\nresilience-title = Resiliencia\nresilience-intro = Modo de entrega, plan de contacto y estimaciones de entrega en enlaces restringidos.\nresilience-config-card = Configuraci\xF3n de resiliencia y plan de contacto\nresilience-config-caption = Claves de resiliencia con procedencia\nresilience-estimates-card = Estimaciones de entrega\nresilience-delivery-caption = Estimaciones de entrega de transferencias\nresilience-eta = Entrega prevista\nresilience-no-estimates = No hay estimaciones de transferencia disponibles.\nresilience-contact-card = Estado del plan de contacto\nresilience-contact-window = Ventana de contacto\ndiagnostics-title = Diagn\xF3stico\ndiagnostics-intro = Inspecciona eventos qlog, verifica el presupuesto de enlace, ejecuta la prueba de fuga, revisa un paquete de soporte redactado y usa la reparaci\xF3n doctor.\ndiagnostics-qlog = Visor qlog\ndiagnostics-qlog-caption = Cola de registro acotada\ndiagnostics-sequence = Secuencia\ndiagnostics-time = Hora\ndiagnostics-level = Nivel\ndiagnostics-message = Mensaje\ndiagnostics-link-budget = Presupuesto de enlace\ndiagnostics-link-budget-caption = Presupuesto de enlace y claves de resiliencia\ndiagnostics-airtime = Tiempo de aire\ndiagnostics-duty-cycle = Ciclo de trabajo\ndiagnostics-leak-test = Prueba de fuga del resolutor\ndiagnostics-run-leak-test = Ejecutar prueba de fuga\ndiagnostics-leak-not-run = La prueba de fuga no se ha ejecutado en esta sesi\xF3n.\ndiagnostics-leak-clean = Prueba de fuga superada: el tr\xE1fico del resolutor est\xE1 contenido.\ndiagnostics-leak-leaking = La prueba de fuga fall\xF3: uno o m\xE1s controles de contenci\xF3n no se superaron.\ndiagnostics-support-bundle = Revisi\xF3n del paquete de soporte\ndiagnostics-redacted = Redactado de forma predeterminada: material de clave, tokens, cargas \xFAtiles en claro y direcciones de pares.\ndiagnostics-review-bundle = Revis\xE9 el paquete de soporte redactado antes de exportarlo.\ndiagnostics-export-bundle = Exportar paquete de soporte\ndiagnostics-bundle-exported = Paquete de soporte exportado a { $path }.\ndiagnostics-bundle-export-blocked = Revise el paquete de soporte redactado antes de exportarlo.\ndiagnostics-doctor = Doctor\ndiagnostics-doctor-inspect = Inspeccionar estado de red\ndiagnostics-doctor-repair = Reparar estado de red\ndiagnostics-confirm-repair = Confirmo que la reparaci\xF3n doctor puede modificar el estado de red del host.\ndiagnostics-doctor-ready = Resultado de doctor actualizado.\ndiagnostics-doctor-not-run = Doctor no se ha ejecutado en esta sesi\xF3n.\ndiagnostics-healthy = Saludable\ndiagnostics-restored = Restaurado desde el diario\ndiagnostics-restored-generation = Generaci\xF3n restaurada\ndiagnostics-orphan-routes = Rutas hu\xE9rfanas eliminadas\nsettings-title = Ajustes\nsettings-intro = Ajustes generados por esquema con la cadena de procedencia completa desde los valores compilados hasta las sustituciones de sesi\xF3n.\nsettings-schema-form = Formulario de ajustes generado por esquema\nsettings-save-preview = Preparar vista previa de ajustes\nsettings-saved-preview = Vista previa de ajustes preparada; usa Planificar/Aplicar en Red para aplicar cambios.\nsettings-save = Guardar ajustes\nsettings-saved = Ajustes guardados.\nsettings-provenance = Cadena de procedencia\nsettings-provenance-caption = Procedencia del valor\nsettings-value = Valor efectivo\nsettings-key = Clave\nsettings-all-provenance = Procedencia de todas las claves efectivas\nsettings-all-caption = Explicaci\xF3n completa de configuraci\xF3n\nsettings-no-provenance = No hay un valor efectivo disponible para esta clave.\ndocs-title = Documentaci\xF3n\ndocs-version = Documentaci\xF3n fijada para la compilaci\xF3n { $version }.\ndocs-toc-label = Secciones de documentaci\xF3n\ndocs-intro = Documentaci\xF3n integrada y versionada en anclas fijadas a la compilaci\xF3n.\ndocs-pinned-anchor = Mostrando ancla fijada: { $anchor }\ndiagnostics-update = Actualizaci\xF3n de versi\xF3n firmada\ndiagnostics-update-intro = Verifique un manifiesto de versi\xF3n firmado y aplique su artefacto mediante las ranuras A/B del daemon. La planificaci\xF3n comprueba firmas, canal, contador anti-retroceso y res\xFAmenes antes de modificar ninguna ranura.\ndiagnostics-update-manifest = JSON del manifiesto firmado\ndiagnostics-update-manifest-required = Introduzca el JSON del manifiesto de versi\xF3n firmado antes de planificar.\ndiagnostics-update-artifact = Ruta del artefacto en el host del daemon\ndiagnostics-update-artifact-required = Introduzca la ruta local del artefacto en el host del daemon antes de aplicar.\ndiagnostics-update-plan-button = Planificar actualizaci\xF3n\ndiagnostics-update-plan-missing = Planifique una actualizaci\xF3n de versi\xF3n firmada antes de aplicarla.\ndiagnostics-update-plan-stale = El manifiesto cambi\xF3 despu\xE9s de planificar; vuelva a planificar la actualizaci\xF3n.\ndiagnostics-update-plan-ready = Plan de actualizaci\xF3n listo para { $release }.\ndiagnostics-update-plan-result = Plan de actualizaci\xF3n verificado\ndiagnostics-update-result = Resultado de la actualizaci\xF3n\ndiagnostics-update-release = Versi\xF3n\ndiagnostics-update-channel = Canal\ndiagnostics-update-action = Acci\xF3n\ndiagnostics-update-stored-counter = Contador almacenado\ndiagnostics-update-proposed-counter = Contador propuesto\ndiagnostics-update-health-check = Se requiere comprobaci\xF3n de estado\ndiagnostics-update-current-release = Versi\xF3n actual\ndiagnostics-update-none = Ninguno\ndiagnostics-update-diff = Diferencias del plan\ndiagnostics-update-field = Campo\ndiagnostics-update-previous = Anterior\ndiagnostics-update-next = Propuesto\ndiagnostics-update-confirm = He revisado el plan y confirmo la activaci\xF3n o reversi\xF3n de la ranura.\ndiagnostics-update-apply-button = Aplicar actualizaci\xF3n\ndiagnostics-update-applied = Actualizaci\xF3n activada en la ranura { $slot } como { $release }, contador { $counter }.\ndiagnostics-update-rolled-back = Actualizaci\xF3n revertida; la ranura { $slot } fall\xF3 las comprobaciones de estado. Causa: { $cause }.\ndiagnostics-update-activated = Activado\ndiagnostics-update-slot = Ranura\ndiagnostics-update-release-id = ID de versi\xF3n\ndiagnostics-update-counter = Contador\ndiagnostics-update-previous-release = Versi\xF3n anterior\ndiagnostics-update-cause = Causa\ndiagnostics-update-unknown-cause = causa desconocida\ndiagnostics-system = Diagn\xF3stico del servicio\ndiagnostics-service = Servicio activo\ndiagnostics-process = Proceso\ndiagnostics-state-dir = Directorio de estado\ndiagnostics-session-file = Archivo de sesi\xF3n\ndiagnostics-workloads-count = Cargas de trabajo\ndiagnostics-subscribers = Suscriptores de eventos\ndiagnostics-telemetry = Modo de telemetr\xEDa\ndiagnostics-qlog-counters = Retenci\xF3n de qlog\ndiagnostics-subsystems = Subsistemas\ndiagnostics-subsystem = Subsistema\ndiagnostics-status = Estado\ndiagnostics-detail = Detalle\ndiagnostics-metrics = M\xE9tricas\ndiagnostics-metrics-caption = M\xE9tricas recopiladas del servicio, runtime, actualizaciones y sistema\ndiagnostics-metric = M\xE9trica\ndiagnostics-labels = Etiquetas\ndiagnostics-sources = Aplicaciones y fuentes\ndiagnostics-sources-intro = Vista agregada del shell de escritorio, daemon, servicios de rol y sondas opcionales.\ndiagnostics-shell = Shell de escritorio\ndiagnostics-probes = Sondas de servicio\ndiagnostics-probes-count = Sondas configuradas\ndiagnostics-no-probes = No hay sondas de servicio externas configuradas.\ndiagnostics-probe = Servicio\ndiagnostics-update-source = Fuente de actualizaci\xF3n configurada\ndiagnostics-update-manifest-url = URL del manifiesto firmado\ndiagnostics-update-artifact-url = URL del artefacto en el host del daemon\ndiagnostics-update-source-exclusive = Use el JSON del manifiesto firmado o una URL de manifiesto, no ambos.\ndiagnostics-update-artifact-exclusive = Use una ruta de artefacto o una URL de artefacto, no ambas.\ndiagnostics-support-prepare = Preparar paquete redactado\ndiagnostics-support-preview = Vista previa del paquete redactado\ndiagnostics-support-digest = Resumen (SHA-384)\ndiagnostics-support-artifacts = Artefactos\ndiagnostics-support-redactions = Redacciones\ndiagnostics-support-ready = Listo para aprobaci\xF3n\ndiagnostics-support-reviewer = Revisor\ndiagnostics-support-reviewer-required = Introduzca el identificador del revisor antes de escribir el paquete.\ndiagnostics-support-write = Escribir paquete aprobado\ndiagnostics-support-written = Paquete aprobado escrito\ndiagnostics-support-output = Directorio de salida\ndiagnostics-support-manifest = Ruta del manifiesto\ndiagnostics-support-preview-ready = Vista previa del paquete de soporte preparada para revisi\xF3n.\ndiagnostics-support-preview-required = Prepare un paquete de soporte redactado antes de escribirlo.\ndiagnostics-support-written-ready = Paquete de soporte aprobado escrito en el directorio de estado.\nsettings-kind = Tipo\nsettings-default = Predeterminado\nsettings-no-changes = Cambie al menos una configuraci\xF3n antes de prepararla.\nsettings-invalid-value = Valor no v\xE1lido para { $key }.\nsettings-staged = Valor preparado: { $value }\ntransfer-id = ID de transferencia\ntransfer-state = Estado\ntransfer-progress = Progreso\ndiagnostics-none = No hay entradas disponibles.\nplugin-fuel-header = Combustible\nplan-stale = Las entradas cambiaron durante la planificaci\xF3n; vuelva a planificar.\nradio-card = M\xF3dem de radio externo\nradio-card-caption = Subsistema y configuraci\xF3n de radio\n\nmessages-card = Mensajes\nmessages-intro = Env\xEDe autom\xE1ticamente seg\xFAn el sobre. Los enlaces E0 restringidos encolan paquetes de almacenamiento y reenv\xEDo, los enlaces de banda ancha usan flujos directos y los repetidores convierten entre ambos.\nmessages-local-id = Identidad local\nmessages-store-location = Ubicaci\xF3n de almacenamiento y reenv\xEDo\nmessages-store-usage = Uso de almacenamiento y reenv\xEDo\nmessages-destination-label = Destino\nmessages-body-label = Mensaje\nmessages-expiry = Vencimiento de almacenamiento y reenv\xEDo\nmessages-expiry-label = Anular vencimiento (segundos, 0 = predeterminado)\nmessages-send = Enviar mensaje\nmessages-required = Introduzca un destino y el cuerpo del mensaje antes de enviar.\nmessages-sent = Mensaje { $id } en cola mediante { $envelope }.\nmessages-empty = A\xFAn no hay mensajes.\nmessages-caption = Mensajes entrantes, salientes y retransmitidos\nmessages-direction = Direcci\xF3n\nmessages-source = Origen\nmessages-destination = Destino\nmessages-envelope = Sobre\nmessages-status = Estado\nmessages-body = Cuerpo\n\ndiagnostics-fastpath-sessions = T\xFAneles r\xE1pidos\ndiagnostics-fastpath-caption = Sesiones QUIC autenticadas\ndiagnostics-fastpath-session = Sesi\xF3n\ndiagnostics-fastpath-path = Ruta\ndiagnostics-fastpath-remote = Remoto\ndiagnostics-fastpath-tun = TUN\ndiagnostics-fastpath-datagrams = Datagramas hacia/desde QUIC\n\ndiagnostics-mesh-paths = Rutas de malla\ndiagnostics-mesh-paths-caption = Rutas de siguiente salto aprendidas\ndiagnostics-mesh-destination = Destino\ndiagnostics-mesh-next-hop = Siguiente salto\ndiagnostics-mesh-interface = Interfaz\ndiagnostics-mesh-hops = Saltos\ndiagnostics-mesh-expires = Caduca (ms)\n\ndiagnostics-resource-transfers = Transferencias de recursos\ndiagnostics-resource-transfers-caption = Progreso de recursos restringidos\ndiagnostics-resource-id = Recurso\ndiagnostics-resource-direction = Direcci\xF3n\ndiagnostics-resource-state = Estado\ndiagnostics-resource-progress = Bloques\ndiagnostics-resource-bytes = Bytes\n\ndiagnostics-telemetry-consent = Consentimiento de telemetr\xEDa\ndiagnostics-telemetry-active = Activo\ndiagnostics-telemetry-private = Exportaci\xF3n privada\ndiagnostics-telemetry-public = Publicaci\xF3n p\xFAblica\ndiagnostics-telemetry-fields = Campos p\xFAblicos\ndiagnostics-telemetry-expires = Caduca (ms)\ndiagnostics-telemetry-digest = Resumen del alcance\ndiagnostics-telemetry-enable-private = Activar exportaci\xF3n privada\ndiagnostics-telemetry-enable-public = Activar publicaci\xF3n p\xFAblica\ndiagnostics-telemetry-fields-input = Campos p\xFAblicos (separados por comas)\ndiagnostics-telemetry-expires-at = Caducidad del consentimiento (ms)\ndiagnostics-telemetry-authorization-expires = Caducidad de la autorizaci\xF3n (ms)\ndiagnostics-telemetry-step-up = Verificaci\xF3n reforzada del propietario confirmada\ndiagnostics-telemetry-grant = Conceder consentimiento\ndiagnostics-telemetry-revoke = Revocar consentimiento\ndiagnostics-telemetry-granted = Consentimiento de telemetr\xEDa concedido\ndiagnostics-telemetry-revoked = Consentimiento de telemetr\xEDa revocado\ndiagnostics-telemetry-step-up-required = Se requiere la verificaci\xF3n reforzada del propietario\n\ndiagnostics-support-inbox = Bandeja de soporte\ndiagnostics-support-inbox-id = ID de bandeja\ndiagnostics-support-pending = Paquetes pendientes\ndiagnostics-support-invites = Invitaciones activas\ndiagnostics-support-readers = Lectores autorizados\n\ndiagnostics-support-recipient = ID del lector destinatario\ndiagnostics-support-code = C\xF3digo de verificaci\xF3n\ndiagnostics-support-ttl-hours = Vida \xFAtil (horas)\ndiagnostics-support-invite-create = Crear invitaci\xF3n\ndiagnostics-support-invite-created = Invitaci\xF3n creada\ndiagnostics-support-reader-id = ID del lector\ndiagnostics-support-reader-scopes = \xC1mbitos (separados por comas)\ndiagnostics-support-reader-authorize = Autorizar lector\ndiagnostics-support-reader-authorized = Lector autorizado\ndiagnostics-support-reader-revoke = Revocar lector\ndiagnostics-support-reader-revoked = Lector revocado\ndiagnostics-telemetry-ingest = Ingesta de telemetr\xEDa\ndiagnostics-telemetry-ingest-running = En ejecuci\xF3n\ndiagnostics-telemetry-ingest-listen = Escucha\ndiagnostics-telemetry-ingest-window = Ventana (ms)\ndiagnostics-telemetry-ingest-threshold = Umbral\ndiagnostics-telemetry-ingest-requests = Solicitudes\ndiagnostics-telemetry-ingest-accepted = Aceptadas\ndiagnostics-telemetry-ingest-rejected = Rechazadas\n\ndiagnostics-support-bundle-id = ID del paquete\ndiagnostics-support-bundle-list = Listar paquetes\ndiagnostics-support-bundle-read = Leer paquete\ndiagnostics-support-bundle-read-state = Le\xEDdo\ndiagnostics-support-bundle-sender = Remitente\ndiagnostics-support-bundle-size = Tama\xF1o\ndiagnostics-support-bundle-envelope = Sobre del agente\ndiagnostics-support-bundle-digest = Resumen\ndiagnostics-support-bundle-untrusted = Contenido no confiable\ndiagnostics-support-bundle-tools = Llamadas a herramientas permitidas\ndiagnostics-support-bundle-respond = Respuesta permitida\ndiagnostics-support-bundle-notice = Aviso\n",
  "pseudo": "# Pseudo-locale generated from en.ftl for layout and expansion testing.\n# quantlinks control plane UI catalog (en)\napp-title = \u27E6\u024B\xFC\xE5\xF1\u0163\u013C\xEF\xF1\u0137\u015F \xE7\xF6\xF1\u0163\u0155\xF6\u013C \u1E55\u013C\xE5\xF1\xEB\u27E7\nskip-content = \u27E6\u015E\u0137\xEF\u1E55 \u0163\xF6 \u0271\xE5\xEF\xF1 \xE7\xF6\xF1\u0163\xEB\xF1\u0163\u27E7\nnav-label = \u27E6\u1E54\u0155\xEF\u0271\xE5\u0155\xFD \xF1\xE5\u1E7D\xEF\u011D\xE5\u0163\xEF\xF6\xF1\u27E7\nnav-overview = \u27E6\xD6\u1E7D\xEB\u0155\u1E7D\xEF\xEB\u0175\u27E7\nnav-connect = \u27E6\xC7\xF6\xF1\xF1\xEB\xE7\u0163\u27E7\nnav-peers-requests = \u27E6\u1E54\xEB\xEB\u0155\u015F & \u0154\xEB\u024B\xFC\xEB\u015F\u0163\u015F\u27E7\nnav-transfers = \u27E6\u0162\u0155\xE5\xF1\u015F\u0192\xEB\u0155\u015F\u27E7\nnav-sites = \u27E6\u015E\xEF\u0163\xEB\u015F\u27E7\nnav-media = \u27E6\u1E40\xEB\u0111\xEF\xE5\u27E7\nnav-plugins = \u27E6\u1E54\u013C\xFC\u011D\xEF\xF1\u015F\u27E7\nnav-network = \u27E6\xD1\xEB\u0163\u0175\xF6\u0155\u0137\u27E7\nnav-policy = \u27E6\u1E54\xF6\u013C\xEF\xE7\xFD\u27E7\nnav-resilience = \u27E6\u0154\xEB\u015F\xEF\u013C\xEF\xEB\xF1\xE7\xEB\u27E7\nnav-diagnostics = \u27E6\u0110\xEF\xE5\u011D\xF1\xF6\u015F\u0163\xEF\xE7\u015F\u27E7\nnav-settings = \u27E6\u015E\xEB\u0163\u0163\xEF\xF1\u011D\u015F\u27E7\nnav-docs = \u27E6\u0110\xF6\xE7\u015F\u27E7\nlocale-label = \u27E6\u013B\xE5\xF1\u011D\xFC\xE5\u011D\xEB\u27E7\nlocale-en = \u27E6\xCB\xF1\u011D\u013C\xEF\u015F\u0127\u27E7\nlocale-fr = \u27E6\u0191\u0155\xE5\xF1\xE7\xE5\xEF\u015F\u27E7\nlocale-zh-CN = \u27E6\u7B80\u4F53\u4E2D\u6587\u27E7\nlocale-ar = \u27E6\u0627\u0644\u0639\u0631\u0628\u064A\u0629\u27E7\nlocale-es = \u27E6\xCB\u015F\u1E55\xE5\xF1\xF6\u013C\u27E7\nlocale-pseudo = \u27E6\u1E54\u015F\xEB\xFC\u0111\xF6-\u013C\xF6\xE7\xE5\u013C\xEB\u27E7\nlocale-changed = \u27E6\u013B\xE5\xF1\u011D\xFC\xE5\u011D\xEB \xE7\u0127\xE5\xF1\u011D\xEB\u0111.\u27E7\nhelp-link-aria = \u27E6\xD6\u1E55\xEB\xF1 \u0127\xEB\u013C\u1E55 \u0192\xF6\u0155\u27E7 { $control }\nloading = \u27E6\u013B\xF6\xE5\u0111\xEF\xF1\u011D \xE7\xF6\xF1\u0163\u0155\xF6\u013C-\u1E55\u013C\xE5\xF1\xEB \u0111\xE5\u0163\xE5\u2026\u27E7\nrefresh = \u27E6\u0154\xEB\u0192\u0155\xEB\u015F\u0127\u27E7\nrefreshed = \u27E6\u015E\u0163\xE5\u0163\xFC\u015F \u0155\xEB\u0192\u0155\xEB\u015F\u0127\xEB\u0111.\u27E7\nconfirm-required = \u27E6\xC7\xF6\xF1\u0192\xEF\u0155\u0271\xE5\u0163\xEF\xF6\xF1 \xEF\u015F \u0155\xEB\u024B\xFC\xEF\u0155\xEB\u0111 \u0180\xEB\u0192\xF6\u0155\xEB \u0163\u0127\xEF\u015F \xE5\xE7\u0163\xEF\xF6\xF1.\u27E7\nyes = \u27E6\xDD\xEB\u015F\u27E7\nno = \u27E6\xD1\xF6\u27E7\ncompliant = \u27E6\xE7\xF6\u0271\u1E55\u013C\xEF\xE5\xF1\u0163\u27E7\nnon-compliant = \u27E6\xF1\xF6\xF1-\xE7\xF6\u0271\u1E55\u013C\xEF\xE5\xF1\u0163\u27E7\ncontact-window-active = \u27E6\xE5\xE7\u0163\xEF\u1E7D\xEB\u27E7\ncontact-window-closed = \u27E6\xE7\u013C\xF6\u015F\xEB\u0111\u27E7\nfooter-renderer-boundary = \u27E6\u0162\u0127\xEB \u0155\xEB\xF1\u0111\xEB\u0155\xEB\u0155 \xEF\u015F \xE5\xF1 \xFC\xF1\u1E55\u0155\xEF\u1E7D\xEF\u013C\xEB\u011D\xEB\u0111 \xE7\u013C\xEF\xEB\xF1\u0163: \xF1\xF6 \u0137\xEB\xFD\u015F \xE5\u0155\xEB \u0127\xEB\u013C\u0111 \u0127\xEB\u0155\xEB \xE5\xF1\u0111 \xE5\u013C\u013C \xE7\xE5\u013C\u013C\u015F \xFC\u015F\xEB \u0163\u0127\xEB \u013C\xF6\xE7\xE5\u013C \xF1\xEB\u0163-\xE5\u1E55\xEF \u0180\xF6\xFC\xF1\u0111\xE5\u0155\xFD.\u27E7\nfooter-build = \u27E6\u0181\xFC\xEF\u013C\u0111\u27E7 { $version } \u27E6\xB7 \u1E7D\xEB\u0155\u015F\xEF\xF6\xF1\xEB\u0111 \xEF\xF1-\xE5\u1E55\u1E55 \u0111\xF6\xE7\xFC\u0271\xEB\xF1\u0163\xE5\u0163\xEF\xF6\xF1\u27E7\nconnection-status-aria = \u27E6\xC7\xF6\xF1\xF1\xEB\xE7\u0163\xEF\xF6\xF1 \u015F\u0163\xE5\u0163\xEB:\u27E7 { $state }\nconnection-direct = \u27E6\u0110\xEF\u0155\xEB\xE7\u0163\u27E7\nconnection-relay = \u27E6\u0154\xEB\u013C\xE5\xFD\u27E7\nconnection-degraded = \u27E6\u0110\xEB\u011D\u0155\xE5\u0111\xEB\u0111\u27E7\nconnection-blocked = \u27E6\u0181\u013C\xF6\xE7\u0137\xEB\u0111\u27E7\noverview-title = \u27E6\xD6\u1E7D\xEB\u0155\u1E7D\xEF\xEB\u0175\u27E7\noverview-intro = \u27E6\xD1\xF6\u0111\xEB \u0155\xF6\u013C\xEB, \xE5\xE7\u0163\xEF\u1E7D\xEB \u1E55\u0155\xEB\u015F\xEB\u0163, \u015F\xFC\xEF\u0163\xEB \u015F\u0163\xE5\u0163\xEB, \xE5\xF1\u0111 \u013C\xEF\u1E7D\xEB \u1E55\xE5\u0163\u0127 \u0163\xEB\u013C\xEB\u0271\xEB\u0163\u0155\xFD \u0192\u0155\xF6\u0271 \u0163\u0127\xEB \u013C\xF6\xE7\xE5\u013C \u0271\xE5\xF1\xE5\u011D\xEB\u0271\xEB\xF1\u0163 \xC5\u1E54\xCF.\u27E7\noverview-status-card = \u27E6\xD1\xF6\u0111\xEB \u015F\u0163\xE5\u0163\xFC\u015F\u27E7\noverview-role = \u27E6\u0154\xF6\u013C\xEB\u27E7\noverview-preset = \u27E6\xC5\xE7\u0163\xEF\u1E7D\xEB \u1E55\u0155\xEB\u015F\xEB\u0163\u27E7\noverview-generation = \u27E6\xC7\xF6\xF1\u0192\xEF\u011D \u011D\xEB\xF1\xEB\u0155\xE5\u0163\xEF\xF6\xF1\u27E7\noverview-envelope = \u27E6\xCB\xF1\u1E7D\xEB\u013C\xF6\u1E55\xEB\u27E7\noverview-connection = \u27E6\xC7\xF6\xF1\xF1\xEB\xE7\u0163\xEF\xF6\xF1\u27E7\noverview-peers = \u27E6\u1E54\xEB\xEB\u0155\u015F\u27E7\nactive-peers = { $count ->\n    [one] { $count } \u27E6\xE5\xE7\u0163\xEF\u1E7D\xEB \u1E55\xEB\xEB\u0155\u27E7\n   *[other] { $count } \u27E6\xE5\xE7\u0163\xEF\u1E7D\xEB \u1E55\xEB\xEB\u0155\u015F\u27E7\n}\noverview-queue = \u27E6\u024A\xFC\xEB\xFC\xEB \u0111\xEB\u1E55\u0163\u0127\u27E7\noverview-airtime = \u27E6\xC5\xEF\u0155\u0163\xEF\u0271\xEB \xFC\u0163\xEF\u013C\xEF\u017E\xE5\u0163\xEF\xF6\xF1\u27E7\noverview-suite = \u27E6\u015E\xFC\xEF\u0163\xEB\u27E7\noverview-contact-window = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 \u0175\xEF\xF1\u0111\xF6\u0175\u27E7\noverview-duty-cycle = \u27E6\u0110\xFC\u0163\xFD-\xE7\xFD\xE7\u013C\xEB \u015F\u0163\xE5\u0163\xFC\u015F:\u27E7 { $state }\u27E6.\u27E7\noverview-paths = \u27E6\u1E54\xEB\u0155-\u1E55\xE5\u0163\u0127 \u0163\u0127\u0155\xF6\xFC\u011D\u0127\u1E55\xFC\u0163 \xE5\xF1\u0111 \u0154\u0162\u0162\u27E7\noverview-paths-caption = \u27E6\xC5\xE7\u0163\xEF\u1E7D\xEB \u1E55\xEB\xEB\u0155 \u1E55\xE5\u0163\u0127\u015F\u27E7\noverview-no-paths = \u27E6\xD1\xF6 \u1E55\xEB\xEB\u0155 \u1E55\xE5\u0163\u0127 \xEB\u1E7D\xEB\xF1\u0163\u015F \u0127\xE5\u1E7D\xEB \u0180\xEB\xEB\xF1 \xF6\u0180\u015F\xEB\u0155\u1E7D\xEB\u0111 \xFD\xEB\u0163.\u27E7\noverview-peer = \u27E6\u1E54\xEB\xEB\u0155\u27E7\noverview-path = \u27E6\u1E54\xE5\u0163\u0127\u27E7\noverview-kind = \u27E6\u0136\xEF\xF1\u0111\u27E7\noverview-rtt = \u27E6\u0154\u0162\u0162\u27E7\noverview-throughput = \u27E6\u0162\u0127\u0155\xF6\xFC\u011D\u0127\u1E55\xFC\u0163\u27E7\nconnect-title = \u27E6\xC7\xF6\xF1\xF1\xEB\xE7\u0163\u27E7\nconnect-description = \u27E6\xC7\u0127\xF6\xF6\u015F\xEB \xE5\xF1 \xEF\xF1\u0163\xEB\xF1\u0163 \u1E55\u0155\xEB\u015F\xEB\u0163. \xCB\xE5\xE7\u0127 \u1E55\u0155\xEB\u015F\xEB\u0163 \xEB\u1E8B\u1E55\u013C\xE5\xEF\xF1\u015F \u0175\u0127\xE5\u0163 \xEF\u0163 \u1E55\u0155\xF6\u0163\xEB\xE7\u0163\u015F \xE5\xF1\u0111 \u0175\u0127\xE5\u0163 \xEF\u0163 \xEB\u1E8B\u1E55\xF6\u015F\xEB\u015F \u0180\xEB\u0192\xF6\u0155\xEB \xE5\xF1\xFD \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1 \xEF\u015F \u1E55\u013C\xE5\xF1\xF1\xEB\u0111.\u27E7\nconnect-preset-label = \u27E6\u1E54\u0155\xEB\u015F\xEB\u0163\u27E7\nconnect-presets-card = \u27E6\xCF\xF1\u0163\xEB\xF1\u0163 \u1E55\u0155\xEB\u015F\xEB\u0163\u015F\u27E7\nconnect-preset-fast-transfer = \u27E6\u0191\xE5\u015F\u0163 \u0163\u0155\xE5\xF1\u015F\u0192\xEB\u0155\u27E7\nconnect-preset-private-browse = \u27E6\u1E54\u0155\xEF\u1E7D\xE5\u0163\xEB \u0180\u0155\xF6\u0175\u015F\xEB\u27E7\nconnect-preset-anonymous = \u27E6\xC5\xF1\xF6\xF1\xFD\u0271\xF6\xFC\u015F\u27E7\nconnect-preset-lan-mesh = \u27E6\u013B\xC5\xD1 \u0271\xEB\u015F\u0127\u27E7\nconnect-preset-field = \u27E6\u0191\xEF\xEB\u013C\u0111\u27E7\nconnect-preset-deep-space = \u27E6\u0110\xEB\xEB\u1E55 \u015F\u1E55\xE5\xE7\xEB\u27E7\nconnect-protection-fast-transfer = \u27E6\u1E40\xE5\u1E8B\xEF\u0271\xEF\u017E\xEB\u015F \u0163\u0127\u0155\xF6\xFC\u011D\u0127\u1E55\xFC\u0163 \u0175\xEF\u0163\u0127 \u0111\xEF\u0155\xEB\xE7\u0163 \xE5\xF1\u0111 \u0271\xFC\u013C\u0163\xEF\u1E55\xE5\u0163\u0127 \u024A\xDC\xCF\xC7 \u0175\u0127\xEF\u013C\xEB \u0155\xEB\u1E7D\xEB\xE5\u013C\xEF\xF1\u011D \u1E55\xEB\xEB\u0155 \xE5\u0111\u0111\u0155\xEB\u015F\u015F\xEB\u015F \u0163\xF6 \u0111\xEF\u0155\xEB\xE7\u0163 \u1E55\xEB\xEB\u0155\u015F.\u27E7\nconnect-protection-private-browse = \u27E6\u0136\xEB\xEB\u1E55\u015F \xF6\u1E7D\xEB\u0155\u013C\xE5\xFD \u0163\u0155\xE5\u0192\u0192\xEF\xE7 \xEF\u015F\xF6\u013C\xE5\u0163\xEB\u0111 \u0192\u0155\xF6\u0271 \xE7\u013C\xEB\xE5\u0155\xF1\xEB\u0163 \u0110\xD1\u015E \xE5\xF1\u0111 \u0155\xF6\xFC\u0163\xEB\u015F \u0163\u0127\u0155\xF6\xFC\u011D\u0127 \u0163\u0155\xFC\u015F\u0163\xEB\u0111 \u1E55\xEB\xEB\u0155\u015F.\u27E7\nconnect-protection-anonymous = \u27E6\u0154\xF6\xFC\u0163\xEB\u015F \u0163\u0127\u0155\xF6\xFC\u011D\u0127 \xF6\u1E7D\xEB\u0155\u013C\xE5\xFD \u011D\xFC\xE5\u0155\u0111\u015F \u0163\xF6 \u0155\xEB\u0111\xFC\xE7\xEB \xF6\u0180\u015F\xEB\u0155\u1E7D\xEB\u0155 \xE7\xF6\u0155\u0155\xEB\u013C\xE5\u0163\xEF\xF6\xF1; \u0163\u0127\u0155\xF6\xFC\u011D\u0127\u1E55\xFC\u0163 \xEF\u015F \xEF\xF1\u0163\xEB\xF1\u0163\xEF\xF6\xF1\xE5\u013C\u013C\xFD \u013C\xF6\u0175\xEB\u0155.\u27E7\nconnect-protection-lan-mesh = \u27E6\u0136\xEB\xEB\u1E55\u015F \u0163\u0155\xE5\u0192\u0192\xEF\xE7 \xF6\xF1 \u0163\u0127\xEB \u013C\xF6\xE7\xE5\u013C \u0271\xEB\u015F\u0127 \u015F\xEB\u011D\u0271\xEB\xF1\u0163 \u0192\xF6\u0155 \xF1\xEB\xE5\u0155\u0180\xFD \u0111\xEB\u1E7D\xEF\xE7\xEB\u015F \u0175\xEF\u0163\u0127\xF6\xFC\u0163 \u1E55\xFC\u0180\u013C\xEF\xE7 \u0111\xEF\u015F\xE7\xF6\u1E7D\xEB\u0155\xFD.\u27E7\nconnect-protection-field = \u27E6\u015E\xEB\u013C\xEB\xE7\u0163\u015F \u0163\u0127\xEB \xCB0 \u1E55\xE5\u0155\xE7\xEB\u013C \u1E55\u013C\xE5\xF1\xEB \xE5\xF1\u0111 \xE7\xF6\xF1\u015F\u0163\u0155\xE5\xEF\xF1\xEB\u0111 \u0155\xEB\u013C\xE5\xFD \u0180\xEB\u0127\xE5\u1E7D\xEF\xF6\u0155; \u013C\xEF\u1E7D\xEB \u0271\xEB\u0111\xEF\xE5 \xE5\xF1\u0111 \u0162\xDC\xD1 \u1E7C\u1E54\xD1 \xE5\u0155\xEB \xFC\xF1\xE5\u1E7D\xE5\xEF\u013C\xE5\u0180\u013C\xEB.\u27E7\nconnect-protection-deep-space = \u27E6\u015E\xEB\u013C\xEB\xE7\u0163\u015F \xE5\u015F\xFD\xF1\xE7\u0127\u0155\xF6\xF1\xF6\xFC\u015F \xE7\xF6\xF1\u0163\xE5\xE7\u0163 \u0175\xEF\xF1\u0111\xF6\u0175\u015F \xE5\xF1\u0111 \u0111\xEB\xEB\u1E55-\u015F\u1E55\xE5\xE7\xEB \u0111\xEB\u013C\xEF\u1E7D\xEB\u0155\xFD; \u0192\xFC\u013C\u013C-\u0111\xFC\u1E55\u013C\xEB\u1E8B \u0271\xEB\u0111\xEF\xE5 \xEF\u015F \xF1\xF6\u0163 \xF6\u0192\u0192\xEB\u0155\xEB\u0111.\u27E7\nconnect-select-preset = \u27E6\u015E\xEB\u013C\xEB\xE7\u0163 \u1E55\u0155\xEB\u015F\xEB\u0163\u27E7 { $preset }\nconnect-preset-changed = \u27E6\u1E54\u0155\xEB\u015F\xEB\u0163 \u1E55\u0155\xEB\u1E7D\xEF\xEB\u0175 \u015F\xEB\u0163 \u0163\xF6\u27E7 { $preset }\u27E6.\u27E7\nconnect-preset-applied = \u27E6\u1E54\u0155\xEB\u015F\xEB\u0163 \xE5\u1E55\u1E55\u013C\xEF\xEB\u0111:\u27E7 { $preset }\u27E6.\u27E7\npeers-title = \u27E6\u1E54\xEB\xEB\u0155\u015F & \u0154\xEB\u024B\xFC\xEB\u015F\u0163\u015F\u27E7\npeers-intro = \u27E6\u1E54\xEB\xF1\u0111\xEF\xF1\u011D \xE7\xE5\u1E55\xE5\u0180\xEF\u013C\xEF\u0163\xFD \u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1\u015F \xE5\u1E55\u1E55\xEB\xE5\u0155 \xE5\u015F \xEB\u0192\u0192\xEB\xE7\u0163 \u1E55\u0155\xEB\u1E7D\xEF\xEB\u0175\u015F \u0175\xEF\u0163\u0127 \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB \xE5\xF1\u0111 \u015F\xE7\xF6\u1E55\xEB\u0111 \u0155\xEB\u1E7D\xF6\xE7\xE5\u0163\xEF\xF6\xF1.\u27E7\npeers-summary-card = \u27E6\u1E54\xEB\xEB\u0155 \u015F\xFC\u0271\u0271\xE5\u0155\xFD\u27E7\nrequests-title = \u27E6\u1E54\xEB\xF1\u0111\xEF\xF1\u011D \u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1 \xEF\xF1\u0180\xF6\u1E8B\u27E7\nrequests-intro = \u27E6\u0154\xEB\u1E7D\xEF\xEB\u0175 \u0163\u0127\xEB \xEB\u0192\u0192\xEB\xE7\u0163, \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB \xE7\u0127\xE5\xEF\xF1, \xE5\xF1\u0111 \u015F\xE7\xF6\u1E55\xEB \u0180\xEB\u0192\xF6\u0155\xEB \u011D\u0155\xE5\xF1\u0163\xEF\xF1\u011D \xE5\xFC\u0163\u0127\xF6\u0155\xEF\u0163\xFD. \u0154\xEB\u1E7D\xEF\xEB\u0175\xEF\xF1\u011D \xE5 \u0155\xEB\u024B\xFC\xEB\u015F\u0163 \xF1\xEB\u1E7D\xEB\u0155 \u0155\xEB\u1E7D\xEB\xE5\u013C\u015F \xE5 \u0155\xE5\u0175 \u0163\xF6\u0137\xEB\xF1.\u27E7\nrequests-empty = \u27E6\xD1\xF6 \u1E55\xEB\xF1\u0111\xEF\xF1\u011D \u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1 \u0155\xEB\u024B\xFC\xEB\u015F\u0163\u015F.\u27E7\ndelegation-count = { $count ->\n    [one] { $count } \u27E6\u1E55\xEB\xF1\u0111\xEF\xF1\u011D \u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1\u27E7\n   *[other] { $count } \u27E6\u1E55\xEB\xF1\u0111\xEF\xF1\u011D \u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1\u015F\u27E7\n}\ndelegation-card-label = \u27E6\u0110\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1 \u0155\xEB\u024B\xFC\xEB\u015F\u0163 \u0192\u0155\xF6\u0271\u27E7 { $requester }\ngranted-by = { $name } { $gender ->\n    [masculine] \u27E6(\u0127\xEB/\u0127\xEF\u0271)\u27E7\n    [feminine] \u27E6(\u015F\u0127\xEB/\u0127\xEB\u0155)\u27E7\n   *[other] \u27E6(\u0163\u0127\xEB\xFD/\u0163\u0127\xEB\u0271)\u27E7\n}\ndelegation-effect-preview = \u27E6\xCB\u0192\u0192\xEB\xE7\u0163 \u1E55\u0155\xEB\u1E7D\xEF\xEB\u0175\u27E7\ndelegation-effect-read-files = \u27E6\u1E40\xE5\xFD \u0155\xEB\xE5\u0111\u27E7 { $resource } \u27E6\xFC\xF1\u0163\xEF\u013C\u27E7 { $expires }\u27E6.\u27E7\ndelegation-effect-send-media = \u27E6\u1E40\xE5\xFD \u015F\xEB\xF1\u0111 \xE5\xF1\u0111 \u0155\xEB\xE7\xEB\xEF\u1E7D\xEB\u27E7 { $resource } \u27E6\xFC\xF1\u0163\xEF\u013C\u27E7 { $expires }\u27E6.\u27E7\ndelegation-effect-write-site = \u27E6\u1E40\xE5\xFD \u1E55\xFC\u0180\u013C\xEF\u015F\u0127 \xFC\u1E55\u0111\xE5\u0163\xEB\u015F \u0163\xF6\u27E7 { $resource } \u27E6\xFC\xF1\u0163\xEF\u013C\u27E7 { $expires }\u27E6.\u27E7\nexpires-relative = \u27E6\xCB\u1E8B\u1E55\xEF\u0155\xEB\u015F\u27E7 { $relative }\u27E6.\u27E7\ndelegation-provenance = \u27E6\u1E54\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB \xE7\u0127\xE5\xEF\xF1\u27E7\nprovenance-root = \u27E6\u0154\xF6\xF6\u0163 \u015F\xEB\u015F\u015F\xEF\xF6\xF1:\u27E7 { $signer }\nprovenance-device = \u27E6\u0110\xEB\u1E7D\xEF\xE7\xEB \u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1:\u27E7 { $signer }\nprovenance-plugin = \u27E6\u1E54\u013C\xFC\u011D\xEF\xF1 \u0155\xEB\u024B\xFC\xEB\u015F\u0163:\u27E7 { $signer }\ndelegation-scopes = \u27E6\u015E\xE7\xF6\u1E55\xEB\u0111 \xE7\xE5\u1E55\xE5\u0180\xEF\u013C\xEF\u0163\xEF\xEB\u015F\u27E7\ndelegation-no-raw = \u27E6\u0154\xE5\u0175 \u0163\xF6\u0137\xEB\xF1\u015F \xE5\xF1\u0111 \u0137\xEB\xFD \u0271\xE5\u0163\xEB\u0155\xEF\xE5\u013C \xE5\u0155\xEB \xF1\xEB\u1E7D\xEB\u0155 \u0111\xEF\u015F\u1E55\u013C\xE5\xFD\xEB\u0111 \u0127\xEB\u0155\xEB.\u27E7\nrequest-developer-disclosure = \u27E6\u0110\xEB\u1E7D\xEB\u013C\xF6\u1E55\xEB\u0155 \u0111\xEF\u015F\xE7\u013C\xF6\u015F\xFC\u0155\xEB (\xEB\xF1\xE7\xF6\u0111\xEF\xF1\u011D\u015F \xE5\xF1\u0111 \xC7\xCF\u0110\u015F)\u27E7\nrequest-encoding = \u27E6\xCB\xF1\xE7\xF6\u0111\xEF\xF1\u011D\u27E7\nrequest-cid = \u27E6\xC7\xCF\u0110\u27E7\nrequest-byte-range = \u27E6\u0181\xFD\u0163\xEB \u0155\xE5\xF1\u011D\xEB\u27E7\ndelegation-revoke = \u27E6\u0154\xEB\u1E7D\xF6\u0137\xEB \u0163\u0127\xEF\u015F \u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1\u27E7\ndelegation-revoked-status = \u27E6\u0110\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1 \u0155\xEB\u1E7D\xF6\u0137\xEB\u0111; \u0192\xFC\u0163\xFC\u0155\xEB \xFC\u015F\xEB \xEF\u015F \u0180\u013C\xF6\xE7\u0137\xEB\u0111 \xEF\u0271\u0271\xEB\u0111\xEF\xE5\u0163\xEB\u013C\xFD.\u27E7\ndelegation-revoke-failed = \u27E6\u0162\u0127\xEB \u0111\xE5\xEB\u0271\xF6\xF1 \u0111\xEF\u0111 \xF1\xF6\u0163 \u0155\xEB\u1E7D\xF6\u0137\xEB \u0163\u0127\xEF\u015F \u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1.\u27E7\ndelegation-revoked-count = { $count ->\n    [one] { $count } \u27E6\u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1 \u0155\xEB\u1E7D\xF6\u0137\xEB\u0111 \xEF\xF1 \u0163\u0127\xEF\u015F \u015F\xEB\u015F\u015F\xEF\xF6\xF1.\u27E7\n   *[other] { $count } \u27E6\u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1\u015F \u0155\xEB\u1E7D\xF6\u0137\xEB\u0111 \xEF\xF1 \u0163\u0127\xEF\u015F \u015F\xEB\u015F\u015F\xEF\xF6\xF1.\u27E7\n}\ntransfers-title = \u27E6\u0162\u0155\xE5\xF1\u015F\u0192\xEB\u0155\u015F\u27E7\nworkloads-caption = \u27E6\u015E\xFC\u1E55\xEB\u0155\u1E7D\xEF\u015F\xEB\u0111 \u0175\xF6\u0155\u0137\u013C\xF6\xE5\u0111\u015F\u27E7\nworkloads-empty = \u27E6\xD1\xF6 \u0175\xF6\u0155\u0137\u013C\xF6\xE5\u0111\u015F \xF6\u0192 \u0163\u0127\xEF\u015F \u0137\xEF\xF1\u0111.\u27E7\nworkload-id = \u27E6\xCF\u0111\xEB\xF1\u0163\xEF\u0192\xEF\xEB\u0155\u27E7\nworkload-kind = \u27E6\u0136\xEF\xF1\u0111\u27E7\nworkload-state = \u27E6\u015E\u0163\xE5\u0163\xEB\u27E7\nworkload-cause = \u27E6\u0162\xEB\u0155\u0271\xEF\xF1\xE5\u013C \xE7\xE5\xFC\u015F\xEB\u27E7\nworkload-restarts = \u27E6\u0154\xEB\u015F\u0163\xE5\u0155\u0163\u015F\u27E7\nsites-title = \u27E6\u015E\xEF\u0163\xEB\u015F\u27E7\nsites-config-card = \u27E6\u015E\xEF\u0163\xEB \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1 \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB\u27E7\nmedia-title = \u27E6\u1E40\xEB\u0111\xEF\xE5\u27E7\nmedia-sessions-card = \u27E6\u1E40\xEB\u0111\xEF\xE5 \u015F\xEB\u015F\u015F\xEF\xF6\xF1\u015F\u27E7\nmedia-sessions-caption = \u27E6\xD6\u0180\u015F\xEB\u0155\u1E7D\xEB\u0111 \u0271\xEB\u0111\xEF\xE5 \u015F\xEB\u015F\u015F\xEF\xF6\xF1\u015F\u27E7\nmedia-session = \u27E6\u015E\xEB\u015F\u015F\xEF\xF6\xF1\u27E7\nmedia-kind = \u27E6\u0136\xEF\xF1\u0111\u27E7\nmedia-state = \u27E6\u015E\u0163\xE5\u0163\xEB\u27E7\nmedia-bitrate = \u27E6\u0181\xEF\u0163\u0155\xE5\u0163\xEB (\u0180\u1E55\u015F)\u27E7\nplugins-title = \u27E6\u1E54\u013C\xFC\u011D\xEF\xF1\u015F\u27E7\nplugins-accounting-card = \u27E6\u1E54\u013C\xFC\u011D\xEF\xF1 \u0163\xF6\u0137\xEB\xF1 \u015F\xE7\xF6\u1E55\xEB \xE5\xF1\u0111 \u0155\xEB\u015F\xF6\xFC\u0155\xE7\xEB \xE5\xE7\xE7\xF6\xFC\xF1\u0163\xEF\xF1\u011D\u27E7\nplugins-accounting-intro = \u27E6\xCB\xE5\xE7\u0127 \u1E55\u013C\xFC\u011D\xEF\xF1 \u0155\xFC\xF1\u015F \u0175\xEF\u0163\u0127 \xE5 \u015F\xE7\xF6\u1E55\xEB\u0111 \u0163\xF6\u0137\xEB\xF1 \xE5\xF1\u0111 \xEB\u1E8B\u1E55\u013C\xEF\xE7\xEF\u0163 \u0192\xFC\xEB\u013C, \u0271\xEB\u0271\xF6\u0155\xFD, \xE5\xF1\u0111 \u0111\xEF\u015F\u0137 \xE5\xE7\xE7\xF6\xFC\xF1\u0163\xEF\xF1\u011D.\u27E7\nplugins-accounting-caption = \u27E6\u1E54\u013C\xFC\u011D\xEF\xF1 \xE5\xE7\xE7\xF6\xFC\xF1\u0163\xEF\xF1\u011D\u27E7\nplugin-token-scope = \u27E6\u0162\xF6\u0137\xEB\xF1 \u015F\xE7\xF6\u1E55\xEB\u27E7\nplugin-memory = \u27E6\u1E40\xEB\u0271\xF6\u0155\xFD\u27E7\nplugin-disk = \u27E6\u0110\xEF\u015F\u0137\u27E7\nplugin-fuel = { $fuel } \u27E6\u0192\xFC\xEB\u013C\u27E7\nplugin-scope-read = \u27E6\u0155\xEB\xE5\u0111-\xF6\xF1\u013C\xFD\u27E7\nplugin-accounting-unavailable = \u27E6\u1E54\u013C\xFC\u011D\xEF\xF1 \xE5\xE7\xE7\xF6\xFC\xF1\u0163\xEF\xF1\u011D \xEF\u015F \xFC\xF1\xE5\u1E7D\xE5\xEF\u013C\xE5\u0180\u013C\xEB.\u27E7\nnetwork-title = \u27E6\xD1\xEB\u0163\u0175\xF6\u0155\u0137\u27E7\nnetwork-config-card = \u27E6\xCB\u0192\u0192\xEB\xE7\u0163\xEF\u1E7D\xEB \xF1\xEB\u0163\u0175\xF6\u0155\u0137, \u0155\xF6\xFC\u0163\xEF\xF1\u011D, \u0155\xEB\u015F\xF6\u013C\u1E7D\xEB\u0155, \xE5\xF1\u0111 \u1E7C\u1E54\xD1 \u0137\xEB\xFD\u015F\u27E7\nnetwork-config-caption = \u27E6\xD1\xEB\u0163\u0175\xF6\u0155\u0137 \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1 \u0175\xEF\u0163\u0127 \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB\u27E7\nnetwork-kill-switch-card = \u27E6\u0136\xEF\u013C\u013C \u015F\u0175\xEF\u0163\xE7\u0127\u27E7\nnetwork-kill-switch = \u27E6\u0136\xEF\u013C\u013C \u015F\u0175\xEF\u0163\xE7\u0127\u27E7\nnetwork-kill-switch-explainer = \u27E6\u0162\u0127\xEB \u0137\xEF\u013C\u013C \u015F\u0175\xEF\u0163\xE7\u0127 \xEF\u015F \u0180\xF6\xFC\xF1\u0111 \u0163\xF6 \u0163\xFC\xF1\xF1\xEB\u013C \u013C\xEF\u1E7D\xEB\xF1\xEB\u015F\u015F \xE5\xF1\u0111 \u0155\xEB\u1E55\xE5\xEF\u0155\u015F \u0192\xEF\u0155\xEB\u0175\xE5\u013C\u013C \u015F\u0163\xE5\u0163\xEB \xF6\xF1 \u0155\xEB\xE7\xF6\xF1\xF1\xEB\xE7\u0163.\u27E7\nnetwork-kill-switch-on = \u27E6\u0136\xEF\u013C\u013C \u015F\u0175\xEF\u0163\xE7\u0127 \xEB\xF1\xE5\u0180\u013C\xEB\u0111 \xEF\xF1 \u0163\u0127\xEF\u015F \u1E55\u0155\xF6\u1E55\xF6\u015F\xE5\u013C.\u27E7\nnetwork-kill-switch-off = \u27E6\u0136\xEF\u013C\u013C \u015F\u0175\xEF\u0163\xE7\u0127 \u0111\xEF\u015F\xE5\u0180\u013C\xEB\u0111 \xEF\xF1 \u0163\u0127\xEF\u015F \u1E55\u0155\xF6\u1E55\xF6\u015F\xE5\u013C.\u27E7\nnetwork-emergency-card = \u27E6\xCB\u0271\xEB\u0155\u011D\xEB\xF1\xE7\xFD \u015F\u0163\xF6\u1E55\u27E7\nnetwork-emergency-stop = \u27E6\xCB\u0271\xEB\u0155\u011D\xEB\xF1\xE7\xFD \u015F\u0163\xF6\u1E55\u27E7\nnetwork-emergency-confirm = \u27E6\xCF \xE7\xF6\xF1\u0192\xEF\u0155\u0271 \xEB\u0271\xEB\u0155\u011D\xEB\xF1\xE7\xFD \u015F\u0163\xF6\u1E55 \u0271\xE5\xFD \u0163\xEB\xE5\u0155 \u0111\xF6\u0175\xF1 \u0163\xFC\xF1\xF1\xEB\u013C\u015F \xE5\xF1\u0111 \u0155\xEB\u015F\u0163\xF6\u0155\xEB \u0127\xF6\u015F\u0163 \xF1\xEB\u0163\u0175\xF6\u0155\u0137\xEF\xF1\u011D.\u27E7\nnetwork-emergency-complete = \u27E6\xCB\u0271\xEB\u0155\u011D\xEB\xF1\xE7\xFD \u015F\u0163\xF6\u1E55 \xE7\xF6\u0271\u1E55\u013C\xEB\u0163\xEB\u0111.\u27E7\nnetwork-emergency-incomplete = \u27E6\xCB\u0271\xEB\u0155\u011D\xEB\xF1\xE7\xFD \u015F\u0163\xF6\u1E55 \u0192\xEF\xF1\xEF\u015F\u0127\xEB\u0111 \u0175\xEF\u0163\u0127 \xEF\xF1\xE7\xF6\u0271\u1E55\u013C\xEB\u0163\xEB \u015F\u0163\xEB\u1E55\u015F.\u27E7\nnetwork-plan-card = \u27E6\u1E54\u013C\xE5\xF1 \xE5\xF1\u0111 \xE5\u1E55\u1E55\u013C\xFD \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1\u27E7\nnetwork-plan-diff = \u27E6\u0110\xEB\u015F\xEF\u0155\xEB\u0111 \u0162\xD6\u1E40\u013B \u1E55\xE5\u0163\xE7\u0127\u27E7\nnetwork-plan-button = \u27E6\u1E54\u013C\xE5\xF1 \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1\u27E7\nnetwork-plan-ready = \u27E6\xC7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1 \u1E55\u013C\xE5\xF1 \u0155\xEB\xE5\u0111\xFD \u0192\xF6\u0155 \u0155\xEB\u1E7D\xEF\xEB\u0175.\u27E7\nnetwork-plan-missing = \u27E6\u1E54\u013C\xE5\xF1 \xE5 \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1 \xE7\u0127\xE5\xF1\u011D\xEB \u0180\xEB\u0192\xF6\u0155\xEB \xE5\u1E55\u1E55\u013C\xFD\xEF\xF1\u011D \xEF\u0163.\u27E7\nnetwork-plan-generations = \u27E6\u011C\xEB\xF1\xEB\u0155\xE5\u0163\xEF\xF6\xF1\u27E7\nnetwork-plan-airtime = \u27E6\u1E54\u0155\xEB\u0111\xEF\xE7\u0163\xEB\u0111 \xE5\xEF\u0155\u0163\xEF\u0271\xEB\u27E7\nnetwork-airtime-ms = { $value } \u27E6\u0271\u015F\u27E7\nnetwork-plan-torn-sessions = \u27E6\u0162\xF6\u0155\xF1-\u0111\xF6\u0175\xF1 \u015F\xEB\u015F\u015F\xEF\xF6\xF1\u015F\u27E7\nnetwork-plan-torn-tunnels = \u27E6\u0162\xF6\u0155\xF1-\u0111\xF6\u0175\xF1 \u0163\xFC\xF1\xF1\xEB\u013C\u015F\u27E7\nnetwork-plan-envelopes = \u27E6\xC5\u0192\u0192\xEB\xE7\u0163\xEB\u0111 \xEB\xF1\u1E7D\xEB\u013C\xF6\u1E55\xEB\u015F\u27E7\nnetwork-plan-suite = \u27E6\u015E\xFC\xEF\u0163\xEB \xEF\u0271\u1E55\u013C\xEF\xE7\xE5\u0163\xEF\xF6\xF1\u015F\u27E7\nnetwork-plan-contact = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163-\u1E55\u013C\xE5\xF1 \xEF\u0271\u1E55\u013C\xEF\xE7\xE5\u0163\xEF\xF6\xF1\u015F\u27E7\nnetwork-plan-changes = \u27E6\u0162\xFD\u1E55\xEB\u0111 \xE7\xF6\xF1\u0192\xEF\u011D \xE7\u0127\xE5\xF1\u011D\xEB\u015F\u27E7\nnetwork-plan-class = \u27E6\xC7\u013C\xE5\u015F\u015F\u27E7\nnetwork-plan-kind = \u27E6\u0136\xEF\xF1\u0111\u27E7\nnetwork-plan-old = \u27E6\u1E54\u0155\xEB\u1E7D\xEF\xF6\xFC\u015F \u1E7D\xE5\u013C\xFC\xEB\u27E7\nnetwork-plan-new = \u27E6\xD1\xEB\u0175 \u1E7D\xE5\u013C\xFC\xEB\u27E7\nnetwork-confirm-apply = \u27E6\xCF \u0155\xEB\u1E7D\xEF\xEB\u0175\xEB\u0111 \u0163\u0127\xEB \u1E55\u013C\xE5\xF1 \xE5\xF1\u0111 \xE7\xF6\xF1\u0192\xEF\u0155\u0271 \xE5\u1E55\u1E55\u013C\xFD\xEF\xF1\u011D \xEF\u0163.\u27E7\nnetwork-apply-button = \u27E6\xC5\u1E55\u1E55\u013C\xFD \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1\u27E7\nnetwork-applied = \u27E6\xC7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1 \xE5\u1E55\u1E55\u013C\xEF\xEB\u0111 \xE5\u0163 \u011D\xEB\xF1\xEB\u0155\xE5\u0163\xEF\xF6\xF1\u27E7 { $generation }\u27E6.\u27E7\noperation-latest-card = \u27E6\u013B\xE5\u0163\xEB\u015F\u0163 \xF6\u1E55\xEB\u0155\xE5\u0163\xEF\xF6\xF1\u27E7\noperation-id = \u27E6\xD6\u1E55\xEB\u0155\xE5\u0163\xEF\xF6\xF1\u27E7\noperation-kind = \u27E6\u0136\xEF\xF1\u0111\u27E7\noperation-state = \u27E6\u015E\u0163\xE5\u0163\xEB\u27E7\noperation-progress = \u27E6\u1E54\u0155\xF6\u011D\u0155\xEB\u015F\u015F\u27E7\npolicy-title = \u27E6\u1E54\xF6\u013C\xEF\xE7\xFD\u27E7\npolicy-intro = \u27E6\xCB\u0192\u0192\xEB\xE7\u0163\xEF\u1E7D\xEB \u1E55\xF6\u013C\xEF\xE7\xFD \u0180\xFC\xF1\u0111\u013C\xEB \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB \xE5\xF1\u0111 \xE7\u0155\xFD\u1E55\u0163\xF6\u011D\u0155\xE5\u1E55\u0127\xEF\xE7 \u015F\xFC\xEF\u0163\xEB \u015F\u0163\xE5\u0163\xFC\u015F.\u27E7\npolicy-suite-card = \u27E6\u015E\xFC\xEF\u0163\xEB \u015F\u0163\xE5\u0163\xFC\u015F\u27E7\ncrypto-suite-id = \u27E6\u015E\xFC\xEF\u0163\xEB \xCF\u0110\u27E7\ncrypto-suite-state = \u27E6\u015E\xFC\xEF\u0163\xEB \u015F\u0163\xE5\u0163\xEB\u27E7\npolicy-provenance = \u27E6\u1E54\xF6\u013C\xEF\xE7\xFD \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB\u27E7\npolicy-config-card = \u27E6\u1E54\xF6\u013C\xEF\xE7\xFD \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1 \xEB\xF1\u0163\u0155\xEF\xEB\u015F\u27E7\npolicy-config-caption = \u27E6\u1E54\xF6\u013C\xEF\xE7\xFD \u0137\xEB\xFD\u015F \u0175\xEF\u0163\u0127 \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB\u27E7\nresilience-title = \u27E6\u0154\xEB\u015F\xEF\u013C\xEF\xEB\xF1\xE7\xEB\u27E7\nresilience-intro = \u27E6\u0110\xEB\u013C\xEF\u1E7D\xEB\u0155\xFD \u0271\xF6\u0111\xEB, \xE7\xF6\xF1\u0163\xE5\xE7\u0163 \u1E55\u013C\xE5\xF1, \xE5\xF1\u0111 \u0180\xF6\xFC\xF1\u0111\xEB\u0111-\u013C\xEF\xF1\u0137 \u0111\xEB\u013C\xEF\u1E7D\xEB\u0155\xFD \xEB\u015F\u0163\xEF\u0271\xE5\u0163\xEB\u015F.\u27E7\nresilience-config-card = \u27E6\u0154\xEB\u015F\xEF\u013C\xEF\xEB\xF1\xE7\xEB \xE5\xF1\u0111 \xE7\xF6\xF1\u0163\xE5\xE7\u0163-\u1E55\u013C\xE5\xF1 \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1\u27E7\nresilience-config-caption = \u27E6\u0154\xEB\u015F\xEF\u013C\xEF\xEB\xF1\xE7\xEB \u0137\xEB\xFD\u015F \u0175\xEF\u0163\u0127 \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB\u27E7\nresilience-estimates-card = \u27E6\u0110\xEB\u013C\xEF\u1E7D\xEB\u0155\xFD \xEB\u015F\u0163\xEF\u0271\xE5\u0163\xEB\u015F\u27E7\nresilience-delivery-caption = \u27E6\u0162\u0155\xE5\xF1\u015F\u0192\xEB\u0155 \u0111\xEB\u013C\xEF\u1E7D\xEB\u0155\xFD \xEB\u015F\u0163\xEF\u0271\xE5\u0163\xEB\u015F\u27E7\nresilience-eta = \u27E6\xCB\u1E8B\u1E55\xEB\xE7\u0163\xEB\u0111 \u0111\xEB\u013C\xEF\u1E7D\xEB\u0155\xFD\u27E7\nresilience-no-estimates = \u27E6\xD1\xF6 \u0163\u0155\xE5\xF1\u015F\u0192\xEB\u0155 \xEB\u015F\u0163\xEF\u0271\xE5\u0163\xEB\u015F \xE5\u0155\xEB \xE5\u1E7D\xE5\xEF\u013C\xE5\u0180\u013C\xEB.\u27E7\nresilience-contact-card = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 \u1E55\u013C\xE5\xF1 \u015F\u0163\xE5\u0163\xEB\u27E7\nresilience-contact-window = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 \u0175\xEF\xF1\u0111\xF6\u0175\u27E7\ndiagnostics-title = \u27E6\u0110\xEF\xE5\u011D\xF1\xF6\u015F\u0163\xEF\xE7\u015F\u27E7\ndiagnostics-intro = \u27E6\xCF\xF1\u015F\u1E55\xEB\xE7\u0163 \u024B\u013C\xF6\u011D \xEB\u1E7D\xEB\xF1\u0163\u015F, \u1E7D\xEB\u0155\xEF\u0192\xFD \u0163\u0127\xEB \u013C\xEF\xF1\u0137 \u0180\xFC\u0111\u011D\xEB\u0163, \u0155\xFC\xF1 \u0163\u0127\xEB \u013C\xEB\xE5\u0137 \u0163\xEB\u015F\u0163, \u0155\xEB\u1E7D\xEF\xEB\u0175 \xE5 \u0155\xEB\u0111\xE5\xE7\u0163\xEB\u0111 \u015F\xFC\u1E55\u1E55\xF6\u0155\u0163 \u0180\xFC\xF1\u0111\u013C\xEB, \xE5\xF1\u0111 \xFC\u015F\xEB \u0111\xF6\xE7\u0163\xF6\u0155 \u0155\xEB\u1E55\xE5\xEF\u0155.\u27E7\ndiagnostics-qlog = \u27E6\u024B\u013C\xF6\u011D \u1E7D\xEF\xEB\u0175\xEB\u0155\u27E7\ndiagnostics-qlog-caption = \u27E6\u0181\xF6\xFC\xF1\u0111\xEB\u0111 \u013C\xF6\u011D \u0163\xE5\xEF\u013C\u27E7\ndiagnostics-sequence = \u27E6\u015E\xEB\u024B\xFC\xEB\xF1\xE7\xEB\u27E7\ndiagnostics-time = \u27E6\u0162\xEF\u0271\xEB\u27E7\ndiagnostics-level = \u27E6\u013B\xEB\u1E7D\xEB\u013C\u27E7\ndiagnostics-message = \u27E6\u1E40\xEB\u015F\u015F\xE5\u011D\xEB\u27E7\ndiagnostics-link-budget = \u27E6\u013B\xEF\xF1\u0137 \u0180\xFC\u0111\u011D\xEB\u0163\u27E7\ndiagnostics-link-budget-caption = \u27E6\u013B\xEF\xF1\u0137 \u0180\xFC\u0111\u011D\xEB\u0163 \xE5\xF1\u0111 \u0155\xEB\u015F\xEF\u013C\xEF\xEB\xF1\xE7\xEB \u0137\xEB\xFD\u015F\u27E7\ndiagnostics-airtime = \u27E6\xC5\xEF\u0155\u0163\xEF\u0271\xEB\u27E7\ndiagnostics-duty-cycle = \u27E6\u0110\xFC\u0163\xFD \xE7\xFD\xE7\u013C\xEB\u27E7\ndiagnostics-leak-test = \u27E6\u0154\xEB\u015F\xF6\u013C\u1E7D\xEB\u0155 \u013C\xEB\xE5\u0137 \u0163\xEB\u015F\u0163\u27E7\ndiagnostics-run-leak-test = \u27E6\u0154\xFC\xF1 \u013C\xEB\xE5\u0137 \u0163\xEB\u015F\u0163\u27E7\ndiagnostics-leak-not-run = \u27E6\u013B\xEB\xE5\u0137 \u0163\xEB\u015F\u0163 \u0127\xE5\u015F \xF1\xF6\u0163 \u0180\xEB\xEB\xF1 \u0155\xFC\xF1 \xEF\xF1 \u0163\u0127\xEF\u015F \u015F\xEB\u015F\u015F\xEF\xF6\xF1.\u27E7\ndiagnostics-leak-clean = \u27E6\u013B\xEB\xE5\u0137 \u0163\xEB\u015F\u0163 \u1E55\xE5\u015F\u015F\xEB\u0111: \u0155\xEB\u015F\xF6\u013C\u1E7D\xEB\u0155 \u0163\u0155\xE5\u0192\u0192\xEF\xE7 \xEF\u015F \xE7\xF6\xF1\u0163\xE5\xEF\xF1\xEB\u0111.\u27E7\ndiagnostics-leak-leaking = \u27E6\u013B\xEB\xE5\u0137 \u0163\xEB\u015F\u0163 \u0192\xE5\xEF\u013C\xEB\u0111: \xF6\xF1\xEB \xF6\u0155 \u0271\xF6\u0155\xEB \xE7\xF6\xF1\u0163\xE5\xEF\xF1\u0271\xEB\xF1\u0163 \xE7\u0127\xEB\xE7\u0137\u015F \u0111\xEF\u0111 \xF1\xF6\u0163 \u1E55\xE5\u015F\u015F.\u27E7\ndiagnostics-support-bundle = \u27E6\u015E\xFC\u1E55\u1E55\xF6\u0155\u0163 \u0180\xFC\xF1\u0111\u013C\xEB \u0155\xEB\u1E7D\xEF\xEB\u0175\u27E7\ndiagnostics-redacted = \u27E6\u0154\xEB\u0111\xE5\xE7\u0163\xEB\u0111 \u0180\xFD \u0111\xEB\u0192\xE5\xFC\u013C\u0163: \u0137\xEB\xFD \u0271\xE5\u0163\xEB\u0155\xEF\xE5\u013C, \u0163\xF6\u0137\xEB\xF1\u015F, \u1E55\u013C\xE5\xEF\xF1\u0163\xEB\u1E8B\u0163 \u1E55\xE5\xFD\u013C\xF6\xE5\u0111\u015F, \xE5\xF1\u0111 \u1E55\xEB\xEB\u0155 \xE5\u0111\u0111\u0155\xEB\u015F\u015F\xEB\u015F.\u27E7\ndiagnostics-review-bundle = \u27E6\xCF \u0155\xEB\u1E7D\xEF\xEB\u0175\xEB\u0111 \u0163\u0127\xEB \u0155\xEB\u0111\xE5\xE7\u0163\xEB\u0111 \u015F\xFC\u1E55\u1E55\xF6\u0155\u0163 \u0180\xFC\xF1\u0111\u013C\xEB \u0180\xEB\u0192\xF6\u0155\xEB \xEB\u1E8B\u1E55\xF6\u0155\u0163.\u27E7\ndiagnostics-export-bundle = \u27E6\xCB\u1E8B\u1E55\xF6\u0155\u0163 \u015F\xFC\u1E55\u1E55\xF6\u0155\u0163 \u0180\xFC\xF1\u0111\u013C\xEB\u27E7\ndiagnostics-bundle-exported = \u27E6\u015E\xFC\u1E55\u1E55\xF6\u0155\u0163 \u0180\xFC\xF1\u0111\u013C\xEB \xEB\u1E8B\u1E55\xF6\u0155\u0163\xEB\u0111 \u0163\xF6\u27E7 { $path }\u27E6.\u27E7\ndiagnostics-bundle-export-blocked = \u27E6\u0154\xEB\u1E7D\xEF\xEB\u0175 \u0163\u0127\xEB \u0155\xEB\u0111\xE5\xE7\u0163\xEB\u0111 \u015F\xFC\u1E55\u1E55\xF6\u0155\u0163 \u0180\xFC\xF1\u0111\u013C\xEB \u0180\xEB\u0192\xF6\u0155\xEB \xEB\u1E8B\u1E55\xF6\u0155\u0163.\u27E7\ndiagnostics-doctor = \u27E6\u0110\xF6\xE7\u0163\xF6\u0155\u27E7\ndiagnostics-doctor-inspect = \u27E6\xCF\xF1\u015F\u1E55\xEB\xE7\u0163 \xF1\xEB\u0163\u0175\xF6\u0155\u0137 \u015F\u0163\xE5\u0163\xEB\u27E7\ndiagnostics-doctor-repair = \u27E6\u0154\xEB\u1E55\xE5\xEF\u0155 \xF1\xEB\u0163\u0175\xF6\u0155\u0137 \u015F\u0163\xE5\u0163\xEB\u27E7\ndiagnostics-confirm-repair = \u27E6\xCF \xE7\xF6\xF1\u0192\xEF\u0155\u0271 \u0111\xF6\xE7\u0163\xF6\u0155 \u0155\xEB\u1E55\xE5\xEF\u0155 \u0271\xE5\xFD \u0271\xF6\u0111\xEF\u0192\xFD \u0127\xF6\u015F\u0163 \xF1\xEB\u0163\u0175\xF6\u0155\u0137 \u015F\u0163\xE5\u0163\xEB.\u27E7\ndiagnostics-doctor-ready = \u27E6\u0110\xF6\xE7\u0163\xF6\u0155 \u0155\xEB\u015F\xFC\u013C\u0163 \xFC\u1E55\u0111\xE5\u0163\xEB\u0111.\u27E7\ndiagnostics-doctor-not-run = \u27E6\u0110\xF6\xE7\u0163\xF6\u0155 \u0127\xE5\u015F \xF1\xF6\u0163 \u0180\xEB\xEB\xF1 \u0155\xFC\xF1 \xEF\xF1 \u0163\u0127\xEF\u015F \u015F\xEB\u015F\u015F\xEF\xF6\xF1.\u27E7\ndiagnostics-healthy = \u27E6\u0126\xEB\xE5\u013C\u0163\u0127\xFD\u27E7\ndiagnostics-restored = \u27E6\u0154\xEB\u015F\u0163\xF6\u0155\xEB\u0111 \u0192\u0155\xF6\u0271 \u0135\xF6\xFC\u0155\xF1\xE5\u013C\u27E7\ndiagnostics-restored-generation = \u27E6\u0154\xEB\u015F\u0163\xF6\u0155\xEB\u0111 \u011D\xEB\xF1\xEB\u0155\xE5\u0163\xEF\xF6\xF1\u27E7\ndiagnostics-orphan-routes = \u27E6\xD6\u0155\u1E55\u0127\xE5\xF1 \u0155\xF6\xFC\u0163\xEB\u015F \u0155\xEB\u0271\xF6\u1E7D\xEB\u0111\u27E7\nsettings-title = \u27E6\u015E\xEB\u0163\u0163\xEF\xF1\u011D\u015F\u27E7\nsettings-intro = \u27E6\u015E\xE7\u0127\xEB\u0271\xE5-\u0111\u0155\xEF\u1E7D\xEB\xF1 \u015F\xEB\u0163\u0163\xEF\xF1\u011D\u015F \u0175\xEF\u0163\u0127 \u0163\u0127\xEB \xE7\xF6\u0271\u1E55\u013C\xEB\u0163\xEB \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB \xE7\u0127\xE5\xEF\xF1 \u0192\u0155\xF6\u0271 \xE7\xF6\u0271\u1E55\xEF\u013C\xEB\u0111 \u0111\xEB\u0192\xE5\xFC\u013C\u0163\u015F \u0163\xF6 \u015F\xEB\u015F\u015F\xEF\xF6\xF1 \xF6\u1E7D\xEB\u0155\u0155\xEF\u0111\xEB\u015F.\u27E7\nsettings-schema-form = \u27E6\u015E\xE7\u0127\xEB\u0271\xE5-\u0111\u0155\xEF\u1E7D\xEB\xF1 \u015F\xEB\u0163\u0163\xEF\xF1\u011D\u015F \u0192\xF6\u0155\u0271\u27E7\nsettings-save-preview = \u27E6\u015E\u0163\xE5\u011D\xEB \u015F\xEB\u0163\u0163\xEF\xF1\u011D\u015F \u1E55\u0155\xEB\u1E7D\xEF\xEB\u0175\u27E7\nsettings-saved-preview = \u27E6\u015E\xEB\u0163\u0163\xEF\xF1\u011D\u015F \u1E55\u0155\xEB\u1E7D\xEF\xEB\u0175 \u015F\u0163\xE5\u011D\xEB\u0111; \xFC\u015F\xEB \xD1\xEB\u0163\u0175\xF6\u0155\u0137 \u1E55\u013C\xE5\xF1/\xE5\u1E55\u1E55\u013C\xFD \u0163\xF6 \xE5\u1E55\u1E55\u013C\xFD \xE7\u0127\xE5\xF1\u011D\xEB\u015F.\u27E7\nsettings-save = \u27E6\u015E\xE5\u1E7D\xEB \u015F\xEB\u0163\u0163\xEF\xF1\u011D\u015F\u27E7\nsettings-saved = \u27E6\u015E\xEB\u0163\u0163\xEF\xF1\u011D\u015F \u015F\xE5\u1E7D\xEB\u0111.\u27E7\nsettings-provenance = \u27E6\u1E54\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB \xE7\u0127\xE5\xEF\xF1\u27E7\nsettings-provenance-caption = \u27E6\u1E7C\xE5\u013C\xFC\xEB \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB\u27E7\nsettings-value = \u27E6\xCB\u0192\u0192\xEB\xE7\u0163\xEF\u1E7D\xEB \u1E7D\xE5\u013C\xFC\xEB\u27E7\nsettings-key = \u27E6\u0136\xEB\xFD\u27E7\nsettings-all-provenance = \u27E6\xC5\u013C\u013C \xEB\u0192\u0192\xEB\xE7\u0163\xEF\u1E7D\xEB \u0137\xEB\xFD \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB\u27E7\nsettings-all-caption = \u27E6\xC7\xF6\u0271\u1E55\u013C\xEB\u0163\xEB \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1 \xEB\u1E8B\u1E55\u013C\xE5\xF1\xE5\u0163\xEF\xF6\xF1\u27E7\nsettings-no-provenance = \u27E6\xD1\xF6 \xEB\u0192\u0192\xEB\xE7\u0163\xEF\u1E7D\xEB \u1E7D\xE5\u013C\xFC\xEB \xEF\u015F \xE5\u1E7D\xE5\xEF\u013C\xE5\u0180\u013C\xEB \u0192\xF6\u0155 \u0163\u0127\xEF\u015F \u0137\xEB\xFD.\u27E7\ndocs-title = \u27E6\u0110\xF6\xE7\u015F\u27E7\ndocs-version = \u27E6\u1E54\xEF\xF1\xF1\xEB\u0111 \u0111\xF6\xE7\xFC\u0271\xEB\xF1\u0163\xE5\u0163\xEF\xF6\xF1 \u0192\xF6\u0155 \u0180\xFC\xEF\u013C\u0111\u27E7 { $version }\u27E6.\u27E7\ndocs-toc-label = \u27E6\u0110\xF6\xE7\xFC\u0271\xEB\xF1\u0163\xE5\u0163\xEF\xF6\xF1 \u015F\xEB\xE7\u0163\xEF\xF6\xF1\u015F\u27E7\ndocs-intro = \u27E6\u1E7C\xEB\u0155\u015F\xEF\xF6\xF1\xEB\u0111 \xEF\xF1-\xE5\u1E55\u1E55 \u0111\xF6\xE7\xFC\u0271\xEB\xF1\u0163\xE5\u0163\xEF\xF6\xF1 \xE5\u0163 \u0180\xFC\xEF\u013C\u0111-\u1E55\xEF\xF1\xF1\xEB\u0111 \xE5\xF1\xE7\u0127\xF6\u0155\u015F.\u27E7\ndocs-pinned-anchor = \u27E6\u015E\u0127\xF6\u0175\xEF\xF1\u011D \u1E55\xEF\xF1\xF1\xEB\u0111 \xE5\xF1\xE7\u0127\xF6\u0155:\u27E7 { $anchor }\ndiagnostics-update = \u27E6\u015E\xEF\u011D\xF1\xEB\u0111 \u0155\xEB\u013C\xEB\xE5\u015F\xEB \xFC\u1E55\u0111\xE5\u0163\xEB\u27E7\ndiagnostics-update-intro = \u27E6\u1E7C\xEB\u0155\xEF\u0192\xFD \xE5 \u015F\xEF\u011D\xF1\xEB\u0111 \u0155\xEB\u013C\xEB\xE5\u015F\xEB \u0271\xE5\xF1\xEF\u0192\xEB\u015F\u0163 \xE5\xF1\u0111 \xE5\u1E55\u1E55\u013C\xFD \xEF\u0163\u015F \xE5\u0155\u0163\xEF\u0192\xE5\xE7\u0163 \u0163\u0127\u0155\xF6\xFC\u011D\u0127 \u0163\u0127\xEB \u0111\xE5\xEB\u0271\xF6\xF1 \xC5/\u0181 \u015F\u013C\xF6\u0163\u015F.\u27E7\ndiagnostics-update-manifest = \u27E6\u015E\xEF\u011D\xF1\xEB\u0111 \u0271\xE5\xF1\xEF\u0192\xEB\u015F\u0163 \u0134\u015E\xD6\xD1\u27E7\ndiagnostics-update-manifest-required = \u27E6\xCB\xF1\u0163\xEB\u0155 \u0163\u0127\xEB \u015F\xEF\u011D\xF1\xEB\u0111 \u0155\xEB\u013C\xEB\xE5\u015F\xEB \u0271\xE5\xF1\xEF\u0192\xEB\u015F\u0163 \u0134\u015E\xD6\xD1 \u0180\xEB\u0192\xF6\u0155\xEB \u1E55\u013C\xE5\xF1\xF1\xEF\xF1\u011D.\u27E7\ndiagnostics-update-artifact = \u27E6\xC5\u0155\u0163\xEF\u0192\xE5\xE7\u0163 \u1E55\xE5\u0163\u0127 \xF6\xF1 \u0111\xE5\xEB\u0271\xF6\xF1 \u0127\xF6\u015F\u0163\u27E7\ndiagnostics-update-artifact-required = \u27E6\xCB\xF1\u0163\xEB\u0155 \u0163\u0127\xEB \u013C\xF6\xE7\xE5\u013C \xE5\u0155\u0163\xEF\u0192\xE5\xE7\u0163 \u1E55\xE5\u0163\u0127 \xF6\xF1 \u0163\u0127\xEB \u0111\xE5\xEB\u0271\xF6\xF1 \u0127\xF6\u015F\u0163 \u0180\xEB\u0192\xF6\u0155\xEB \xE5\u1E55\u1E55\u013C\xFD\xEF\xF1\u011D.\u27E7\ndiagnostics-update-plan-button = \u27E6\u1E54\u013C\xE5\xF1 \xFC\u1E55\u0111\xE5\u0163\xEB\u27E7\ndiagnostics-update-plan-missing = \u27E6\u1E54\u013C\xE5\xF1 \xE5 \u015F\xEF\u011D\xF1\xEB\u0111 \u0155\xEB\u013C\xEB\xE5\u015F\xEB \xFC\u1E55\u0111\xE5\u0163\xEB \u0180\xEB\u0192\xF6\u0155\xEB \xE5\u1E55\u1E55\u013C\xFD\xEF\xF1\u011D \xEF\u0163.\u27E7\ndiagnostics-update-plan-stale = \u27E6\u0162\u0127\xEB \u0271\xE5\xF1\xEF\u0192\xEB\u015F\u0163 \xE7\u0127\xE5\xF1\u011D\xEB\u0111 \xE5\u0192\u0163\xEB\u0155 \u1E55\u013C\xE5\xF1\xF1\xEF\xF1\u011D; \u1E55\u013C\xE5\xF1 \u0163\u0127\xEB \xFC\u1E55\u0111\xE5\u0163\xEB \xE5\u011D\xE5\xEF\xF1.\u27E7\ndiagnostics-update-plan-ready = \u27E6\xDC\u1E55\u0111\xE5\u0163\xEB \u1E55\u013C\xE5\xF1 \u0155\xEB\xE5\u0111\xFD \u0192\xF6\u0155\u27E7 { $release }.\ndiagnostics-update-plan-result = \u27E6\u1E7C\xEB\u0155\xEF\u0192\xEF\xEB\u0111 \xFC\u1E55\u0111\xE5\u0163\xEB \u1E55\u013C\xE5\xF1\u27E7\ndiagnostics-update-result = \u27E6\xDC\u1E55\u0111\xE5\u0163\xEB \u0155\xEB\u015F\xFC\u013C\u0163\u27E7\ndiagnostics-update-release = \u27E6\u0154\xEB\u013C\xEB\xE5\u015F\xEB\u27E7\ndiagnostics-update-channel = \u27E6\xC7\u0127\xE5\xF1\xF1\xEB\u013C\u27E7\ndiagnostics-update-action = \u27E6\xC5\xE7\u0163\xEF\xF6\xF1\u27E7\ndiagnostics-update-stored-counter = \u27E6\u015E\u0163\xF6\u0155\xEB\u0111 \xE7\xF6\xFC\xF1\u0163\xEB\u0155\u27E7\ndiagnostics-update-proposed-counter = \u27E6\u1E54\u0155\xF6\u1E55\xF6\u015F\xEB\u0111 \xE7\xF6\xFC\xF1\u0163\xEB\u0155\u27E7\ndiagnostics-update-health-check = \u27E6\u0126\xEB\xE5\u013C\u0163\u0127 \xE7\u0127\xEB\xE7\u0137 \u0155\xEB\u024B\xFC\xEF\u0155\xEB\u0111\u27E7\ndiagnostics-update-current-release = \u27E6\xC7\xFC\u0155\u0155\xEB\xF1\u0163 \u0155\xEB\u013C\xEB\xE5\u015F\xEB\u27E7\ndiagnostics-update-none = \u27E6\xD1\xF6\xF1\xEB\u27E7\ndiagnostics-update-diff = \u27E6\u1E54\u013C\xE5\xF1 \u0111\xEF\u0192\u0192\u27E7\ndiagnostics-update-field = \u27E6\u0191\xEF\xEB\u013C\u0111\u27E7\ndiagnostics-update-previous = \u27E6\u1E54\u0155\xEB\u1E7D\xEF\xF6\xFC\u015F\u27E7\ndiagnostics-update-next = \u27E6\u1E54\u0155\xF6\u1E55\xF6\u015F\xEB\u0111\u27E7\ndiagnostics-update-confirm = \u27E6\xCF \u0155\xEB\u1E7D\xEF\xEB\u0175\xEB\u0111 \u0163\u0127\xEB \u1E55\u013C\xE5\xF1 \xE5\xF1\u0111 \xE7\xF6\xF1\u0192\xEF\u0155\u0271 \u015F\u013C\xF6\u0163 \xE5\xE7\u0163\xEF\u1E7D\xE5\u0163\xEF\xF6\xF1 \xF6\u0155 \u0155\xF6\u013C\u013C\u0180\xE5\xE7\u0137.\u27E7\ndiagnostics-update-apply-button = \u27E6\xC5\u1E55\u1E55\u013C\xFD \xFC\u1E55\u0111\xE5\u0163\xEB\u27E7\ndiagnostics-update-applied = \u27E6\xDC\u1E55\u0111\xE5\u0163\xEB \xE5\xE7\u0163\xEF\u1E7D\xE5\u0163\xEB\u0111 \xEF\xF1 \u015F\u013C\xF6\u0163\u27E7 { $slot } \u27E6\xE5\u015F\u27E7 { $release } \u27E6\xE7\xF6\xFC\xF1\u0163\xEB\u0155\u27E7 { $counter }.\ndiagnostics-update-rolled-back = \u27E6\xDC\u1E55\u0111\xE5\u0163\xEB \u0155\xF6\u013C\u013C\xEB\u0111 \u0180\xE5\xE7\u0137; \u015F\u013C\xF6\u0163\u27E7 { $slot } \u27E6\u0192\xE5\xEF\u013C\xEB\u0111 \u0127\xEB\xE5\u013C\u0163\u0127 \xE7\u0127\xEB\xE7\u0137\u015F. \xC7\xE5\xFC\u015F\xEB:\u27E7 { $cause }.\ndiagnostics-update-activated = \u27E6\xC5\xE7\u0163\xEF\u1E7D\xE5\u0163\xEB\u0111\u27E7\ndiagnostics-update-slot = \u27E6\u015E\u013C\xF6\u0163\u27E7\ndiagnostics-update-release-id = \u27E6\u0154\xEB\u013C\xEB\xE5\u015F\xEB \xCF\u0110\u27E7\ndiagnostics-update-counter = \u27E6\xC7\xF6\xFC\xF1\u0163\xEBr\u27E7\ndiagnostics-update-previous-release = \u27E6\u1E54\u0155\xEB\u1E7D\xEF\xF6\xFC\u015F \u0155\xEB\u013C\xEB\xE5\u015F\xEB\u27E7\ndiagnostics-update-cause = \u27E6\xC7\xE5\xFC\u015F\xEB\u27E7\ndiagnostics-update-unknown-cause = \u27E6\xFC\xF1\u0137\xF1\xF6\u1E85\xF1 \xE7\xE5\xFC\u015F\xEB\u27E7\ndiagnostics-system = \u27E6S\xEBrv\xEF\xE7\xEB d\xEF\xE5g\xF1\xF6\u015Ft\xEF\xE7\u015F\u27E7\ndiagnostics-service = \u27E6A\xE7t\xEFv\xEB \u015F\xEBrv\xEF\xE7\xEB\u27E7\ndiagnostics-process = \u27E6Pr\xF6\xE7\xEB\u015F\u015F\u27E7\ndiagnostics-state-dir = \u27E6St\xE5t\xEB d\xEFr\xEB\xE7t\xF6r\xFD\u27E7\ndiagnostics-session-file = \u27E6S\xEB\u015F\u015F\xEF\xF6\xF1 f\xEFl\xEB\u27E7\ndiagnostics-workloads-count = \u27E6W\xF6rkl\xF6\xE5d\u015F\u27E7\ndiagnostics-subscribers = \u27E6Ev\xEB\xF1t \u015F\xFCb\u015F\xE7r\xEFb\xEBr\u015F\u27E7\ndiagnostics-telemetry = \u27E6T\xEBl\xEBm\xEBtr\xFD m\xF6d\xEB\u27E7\ndiagnostics-qlog-counters = \u27E6ql\xF6g r\xEBt\xEB\xF1t\xEF\xF6\xF1\u27E7\ndiagnostics-subsystems = \u27E6S\xFCb\u015F\xFD\u015Ft\xEBm\u015F\u27E7\ndiagnostics-subsystem = \u27E6S\xFCb\u015F\xFD\u015Ft\xEBm\u27E7\ndiagnostics-status = \u27E6St\xE5t\xFC\u015F\u27E7\ndiagnostics-detail = \u27E6D\xEBt\xE5\xEFl\u27E7\ndiagnostics-metrics = \u27E6M\xEBtr\xEF\xE7\u015F\u27E7\ndiagnostics-metrics-caption = \u27E6C\xF6ll\xEB\xE7t\xEBd \u015F\xEBrv\xEF\xE7\xEB, r\xFC\xF1t\xEFm\xEB, \xFCpd\xE5t\xEB, \xE5\xF1d OS m\xEBtr\xEF\xE7\u015F\u27E7\ndiagnostics-metric = \u27E6M\xEBtr\xEF\xE7\u27E7\ndiagnostics-labels = \u27E6L\xE5b\xEBl\u015F\u27E7\ndiagnostics-sources = \u27E6Appl\xEF\xE7\xE5t\xEF\xF6\xF1\u015F \xE5\xF1d \u015F\xF6\xFCr\xE7\xEB\u015F\u27E7\ndiagnostics-sources-intro = \u27E6Aggr\xEBg\xE5t\xEB v\xEF\xEBw \xF6f th\xEB d\xEB\u015Fkt\xF6p \u015Fh\xEBll, d\xE5\xEBm\xF6\xF1, r\xF6l\xEB \u015F\xEBrv\xEF\xE7\xEB\u015F, \xE5\xF1d \xF6pt\xEF\xF6\xF1\xE5l \xE7\xF6\xF1f\xEFg\xFCr\xEBd \u015F\xEBrv\xEF\xE7\xEB pr\xF6b\xEB\u015F.\u27E7\ndiagnostics-shell = \u27E6D\xEB\u015Fkt\xF6p \u015Fh\xEBll\u27E7\ndiagnostics-probes = \u27E6S\xEBrv\xEF\xE7\xEB pr\xF6b\xEB\u015F\u27E7\ndiagnostics-probes-count = \u27E6C\xF6\xF1f\xEFg\xFCr\xEBd pr\xF6b\xEB\u015F\u27E7\ndiagnostics-no-probes = \u27E6N\xF6 \xEBxt\xEBr\xF1\xE5l \u015F\xEBrv\xEF\xE7\xEB pr\xF6b\xEB\u015F \xE5r\xEB \xE7\xF6\xF1f\xEFg\xFCr\xEBd.\u27E7\ndiagnostics-probe = \u27E6S\xEBrv\xEF\xE7\xEB\u27E7\ndiagnostics-update-source = \u27E6Upd\xE5t\xEB \u015F\xF6\xFCr\xE7\xEB \xE7\xF6\xF1f\xEFg\xFCr\xEBd\u27E7\ndiagnostics-update-manifest-url = \u27E6S\xEFg\xF1\xEBd m\xE5\xF1\xEFf\xEB\u015Ft URL\u27E7\ndiagnostics-update-artifact-url = \u27E6Art\xEFf\xE5\xE7t URL \xF6\xF1 d\xE5\xEBm\xF6\xF1 h\xF6\u015Ft\u27E7\ndiagnostics-update-source-exclusive = \u27E6U\u015F\xEB \xEB\xEFth\xEBr \u015F\xEFg\xF1\xEBd m\xE5\xF1\xEFf\xEB\u015Ft JSON \xF6r \xE5 m\xE5\xF1\xEFf\xEB\u015Ft URL, \xF1\xF6t b\xF6th.\u27E7\ndiagnostics-update-artifact-exclusive = \u27E6U\u015F\xEB \xEB\xEFth\xEBr \xE5\xF1 \xE5rt\xEFf\xE5\xE7t p\xE5th \xF6r \xE5\xF1 \xE5rt\xEFf\xE5\xE7t URL, \xF1\xF6t b\xF6th.\u27E7\ndiagnostics-support-prepare = \u27E6Pr\xEBp\xE5r\xEB r\xEBd\xE5\xE7t\xEBd b\xFC\xF1dl\xEB\u27E7\ndiagnostics-support-preview = \u27E6R\xEBd\xE5\xE7t\xEBd b\xFC\xF1dl\xEB pr\xEBv\xEF\xEBw\u27E7\ndiagnostics-support-digest = \u27E6D\xEFg\xEB\u015Ft (SHA-384)\u27E7\ndiagnostics-support-artifacts = \u27E6Art\xEFf\xE5\xE7t\u015F\u27E7\ndiagnostics-support-redactions = \u27E6R\xEBd\xE5\xE7t\xEF\xF6\xF1\u015F\u27E7\ndiagnostics-support-ready = \u27E6R\xEB\xE5d\xFD f\xF6r \xE5ppr\xF6v\xE5l\u27E7\ndiagnostics-support-reviewer = \u27E6R\xEBv\xEF\xEBw\xEBr\u27E7\ndiagnostics-support-reviewer-required = \u27E6E\xF1t\xEBr th\xEB r\xEBv\xEF\xEBw\xEBr \xEFd\xEB\xF1t\xEFf\xEF\xEBr b\xEBf\xF6r\xEB wr\xEFt\xEF\xF1g th\xEB b\xFC\xF1dl\xEB.\u27E7\ndiagnostics-support-write = \u27E6Wr\xEFt\xEB \xE5ppr\xF6v\xEBd b\xFC\xF1dl\xEB\u27E7\ndiagnostics-support-written = \u27E6Appr\xF6v\xEBd b\xFC\xF1dl\xEB wr\xEFtt\xEB\xF1\u27E7\ndiagnostics-support-output = \u27E6O\xFCtp\xFCt d\xEFr\xEB\xE7t\xF6r\xFD\u27E7\ndiagnostics-support-manifest = \u27E6M\xE5\xF1\xEFf\xEB\u015Ft p\xE5th\u27E7\ndiagnostics-support-preview-ready = \u27E6S\xFCpp\xF6rt b\xFC\xF1dl\xEB pr\xEBv\xEF\xEBw pr\xEBp\xE5r\xEBd f\xF6r r\xEBv\xEF\xEBw.\u27E7\ndiagnostics-support-preview-required = \u27E6Pr\xEBp\xE5r\xEB \xE5 r\xEBd\xE5\xE7t\xEBd \u015F\xFCpp\xF6rt b\xFC\xF1dl\xEB b\xEBf\xF6r\xEB wr\xEFt\xEF\xF1g \xEFt.\u27E7\ndiagnostics-support-written-ready = \u27E6Appr\xF6v\xEBd \u015F\xFCpp\xF6rt b\xFC\xF1dl\xEB wr\xEFtt\xEB\xF1 t\xF6 th\xEB \u015Ft\xE5t\xEB d\xEFr\xEB\xE7t\xF6r\xFD.\u27E7\nsettings-kind = \u27E6K\xEF\xF1d\u27E7\nsettings-default = \u27E6D\xEB\u0192\xE5\xFCl\u0163\u27E7\nsettings-no-changes = \u27E6\xC7\u0127\xE5\xF1\u011D\xEB \xE5\u0163 \u013C\xEB\xE5\u015F\u0163 \xF6\xF1\xEB \u015F\xEB\u0163\u0163\xEF\xF1\u011D \u0180\xEB\u0192\xF6\u0155\xEB \u015F\u0163\xE5\u011D\xEF\xF1\u011D.\u27E7\nsettings-invalid-value = \u27E6\xCF\xF1v\xE5\u013C\xEFd v\xE5\u013C\xFC\xEB \u0192\xF6\u0155\u27E7 { $key }\u27E6.\u27E7\nsettings-staged = \u27E6S\u0163\xE5\u011D\xEBd v\xE5\u013C\xFC\xEB:\u27E7 { $value }\ntransfer-id = \u27E6\u0162\u0155\xE5\xF1\u015F\u0192\xEB\u0155 \xCF\u0110\u27E7\ntransfer-state = \u27E6\u015E\u0163\xE5\u0163\xEB\u27E7\ntransfer-progress = \u27E6Pr\xF6\u011D\u0155\xEB\u015F\u015F\u27E7\ndiagnostics-none = \u27E6N\xF6 \xEB\xF1\u0163\u0155\xEF\xEB\u015F \xE5v\xE5\xEF\u013C\xE5\u0180\u013C\xEB.\u27E7\nplugin-fuel-header = \u27E6F\xFC\xEB\u013C\u27E7\nplan-stale = \u27E6\xCF\xF1p\xFC\u0163\u015F \xE7\u0127a\xF1\u011D\xEB\u0111 \u0175\u0127\xEF\u013C\xEB p\u013C\xE5\xF1\xF1\xEF\xF1\u011D; p\u013C\xE5\xF1 \xE5\u011D\xE5\xEF\xF1.\u27E7\nradio-card = \xC9xt\xE9rn\xE1l r\xE1d\xEDo m\xF3d\xE9m\nradio-card-caption = R\xE1d\xEDo s\xFCbs\xFDst\xE9m \xE1nd c\xF3nf\xEDg\xFCr\xE1t\xED\xF3n\n\nmessages-card = \u27E6\u1E40\xEB\u015F\u015F\xE5\u011D\xEB\u015F\u27E7\nmessages-intro = \u27E6\u015E\xEB\xF1\u0111 \xE5\xE7\u0155\xF6\u015F\u015F \xEB\xF1\u1E7D\xEB\u013C\xF6\u1E55\xEB\u015F \xE5\xFC\u0163\xF6\u0271\xE5\u0163\xEF\xE7\xE5\u013C\u013C\xFD. \xC7\xF6\xF1\u015F\u0163\u0155\xE5\xEF\xF1\xEB\u0111 \xCB0 \u013C\xEF\xF1\u0137\u015F \u024B\xFC\xEB\xFC\xEB \u015F\u0163\xF6\u0155\xEB-\xE5\xF1\u0111-\u0192\xF6\u0155\u0175\xE5\u0155\u0111 \u1E55\xE5\u0155\xE7\xEB\u013C\u015F, \u0180\u0155\xF6\xE5\u0111\u0180\xE5\xF1\u0111 \u013C\xEF\xF1\u0137\u015F \xFC\u015F\xEB \u0111\xEF\u0155\xEB\xE7\u0163 \u015F\u0163\u0155\xEB\xE5\u0271\u015F, \xE5\xF1\u0111 \u0155\xEB\u013C\xE5\xFD\u015F \xE7\xF6\xF1\u1E7D\xEB\u0155\u0163 \u0180\xEB\u0163\u0175\xEB\xEB\xF1 \u0163\u0127\xEB\u0271.\u27E7\nmessages-local-id = \u27E6\u013B\xF6\xE7\xE5\u013C \xEF\u0111\xEB\xF1\u0163\xEF\u0163\xFD\u27E7\nmessages-store-location = \u27E6\u015E\u0163\xF6\u0155\xEB-\xE5\xF1\u0111-\u0192\xF6\u0155\u0175\xE5\u0155\u0111 \u013C\xF6\xE7\xE5\u0163\xEF\xF6\xF1\u27E7\nmessages-store-usage = \u27E6\u015E\u0163\xF6\u0155\xEB-\xE5\xF1\u0111-\u0192\xF6\u0155\u0175\xE5\u0155\u0111 \xFC\u015F\xE5\u011D\xEB\u27E7\nmessages-destination-label = \u27E6\u0110\xEB\u015F\u0163\xEF\xF1\xE5\u0163\xEF\xF6\xF1\u27E7\nmessages-body-label = \u27E6\u1E40\xEB\u015F\u015F\xE5\u011D\xEB\u27E7\nmessages-expiry = \u27E6\u015E\u0163\xF6\u0155\xEB-\xE5\xF1\u0111-\u0192\xF6\u0155\u0175\xE5\u0155\u0111 \xEB\u1E8B\u1E55\xEF\u0155\xFD\u27E7\nmessages-expiry-label = \u27E6\xCB\u1E8B\u1E55\xEF\u0155\xFD \xF6\u1E7D\xEB\u0155\u0155\xEF\u0111\xEB (\u015F\xEB\xE7\xF6\xF1\u0111\u015F, 0 = \u0111\xEB\u0192\xE5\xFC\u013C\u0163)\u27E7\nmessages-send = \u27E6\u015E\xEB\xF1\u0111 \u0271\xEB\u015F\u015F\xE5\u011D\xEB\u27E7\nmessages-required = \u27E6\xCB\xF1\u0163\xEB\u0155 \xE5 \u0111\xEB\u015F\u0163\xEF\xF1\xE5\u0163\xEF\xF6\xF1 \xE5\xF1\u0111 \u0271\xEB\u015F\u015F\xE5\u011D\xEB \u0180\xF6\u0111\xFD \u0180\xEB\u0192\xF6\u0155\xEB \u015F\xEB\xF1\u0111\xEF\xF1\u011D.\u27E7\nmessages-sent = \u27E6\u1E40\xEB\u015F\u015F\xE5\u011D\xEB\u27E7 { $id } \u27E6\u024B\xFC\xEB\xFC\xEB\u0111 \xF6\u1E7D\xEB\u0155\u27E7 { $envelope }\u27E6.\u27E7\nmessages-empty = \u27E6\xD1\xF6 \u0271\xEB\u015F\u015F\xE5\u011D\xEB\u015F \xFD\xEB\u0163.\u27E7\nmessages-caption = \u27E6\xCF\xF1\u0180\xF6\xFC\xF1\u0111, \xF6\xFC\u0163\u0180\xF6\xFC\xF1\u0111, \xE5\xF1\u0111 \u0155\xEB\u013C\xE5\xFD\xEB\u0111 \u0271\xEB\u015F\u015F\xE5\u011D\xEB\u015F\u27E7\nmessages-direction = \u27E6\u0110\xEF\u0155\xEB\xE7\u0163\xEF\xF6\xF1\u27E7\nmessages-source = \u27E6\u015E\xF6\xFC\u0155\xE7\xEB\u27E7\nmessages-destination = \u27E6\u0110\xEB\u015F\u0163\xEF\xF1\xE5\u0163\xEF\xF6\xF1\u27E7\nmessages-envelope = \u27E6\xCB\xF1\u1E7D\xEB\u013C\xF6\u1E55\xEB\u27E7\nmessages-status = \u27E6\u015E\u0163\xE5\u0163\xFC\u015F\u27E7\nmessages-body = \u27E6\u0181\xF6\u0111\xFD\u27E7\n\ndiagnostics-fastpath-sessions = [Fast-path tunnels]\ndiagnostics-fastpath-caption = [Authenticated QUIC sessions]\ndiagnostics-fastpath-session = [Session]\ndiagnostics-fastpath-path = [Path]\ndiagnostics-fastpath-remote = [Remote]\ndiagnostics-fastpath-tun = [TUN]\ndiagnostics-fastpath-datagrams = [Datagrams to/from QUIC]\n\ndiagnostics-mesh-paths = [Mesh paths]\ndiagnostics-mesh-paths-caption = [Learned next-hop routes]\ndiagnostics-mesh-destination = [Destination]\ndiagnostics-mesh-next-hop = [Next hop]\ndiagnostics-mesh-interface = [Interface]\ndiagnostics-mesh-hops = [Hops]\ndiagnostics-mesh-expires = [Expires (ms)]\n\ndiagnostics-resource-transfers = [Resource transfers]\ndiagnostics-resource-transfers-caption = [Constrained resource progress]\ndiagnostics-resource-id = [Resource]\ndiagnostics-resource-direction = [Direction]\ndiagnostics-resource-state = [State]\ndiagnostics-resource-progress = [Chunks]\ndiagnostics-resource-bytes = [Bytes]\n\ndiagnostics-telemetry-consent = [Telemetry consent]\ndiagnostics-telemetry-active = [Active]\ndiagnostics-telemetry-private = [Private export]\ndiagnostics-telemetry-public = [Public publication]\ndiagnostics-telemetry-fields = [Public fields]\ndiagnostics-telemetry-expires = [Expires (ms)]\ndiagnostics-telemetry-digest = [Scope digest]\ndiagnostics-telemetry-enable-private = [Enable private export]\ndiagnostics-telemetry-enable-public = [Enable public publication]\ndiagnostics-telemetry-fields-input = [Public fields (comma-separated)]\ndiagnostics-telemetry-expires-at = [Consent expires (ms)]\ndiagnostics-telemetry-authorization-expires = [Authorization expires (ms)]\ndiagnostics-telemetry-step-up = [Owner step-up confirmed]\ndiagnostics-telemetry-grant = [Grant consent]\ndiagnostics-telemetry-revoke = [Revoke consent]\ndiagnostics-telemetry-granted = [Telemetry consent granted]\ndiagnostics-telemetry-revoked = [Telemetry consent revoked]\ndiagnostics-telemetry-step-up-required = [Owner step-up confirmation is required]\n\ndiagnostics-support-inbox = [Support inbox]\ndiagnostics-support-inbox-id = [Inbox ID]\ndiagnostics-support-pending = [Pending bundles]\ndiagnostics-support-invites = [Active invites]\ndiagnostics-support-readers = [Authorized readers]\n\ndiagnostics-support-recipient = [Recipient reader ID]\ndiagnostics-support-code = [Verification code]\ndiagnostics-support-ttl-hours = [Lifetime (hours)]\ndiagnostics-support-invite-create = [Create invite]\ndiagnostics-support-invite-created = [Invite created]\ndiagnostics-support-reader-id = [Reader ID]\ndiagnostics-support-reader-scopes = [Scopes (comma-separated)]\ndiagnostics-support-reader-authorize = [Authorize reader]\ndiagnostics-support-reader-authorized = [Reader authorized]\ndiagnostics-support-reader-revoke = [Revoke reader]\ndiagnostics-support-reader-revoked = [Reader revoked]\ndiagnostics-telemetry-ingest = [Telemetry ingest]\ndiagnostics-telemetry-ingest-running = [Running]\ndiagnostics-telemetry-ingest-listen = [Listen]\ndiagnostics-telemetry-ingest-window = [Window (ms)]\ndiagnostics-telemetry-ingest-threshold = [Threshold]\ndiagnostics-telemetry-ingest-requests = [Requests]\ndiagnostics-telemetry-ingest-accepted = [Accepted]\ndiagnostics-telemetry-ingest-rejected = [Rejected]\n\ndiagnostics-support-bundle-id = [Bundle ID]\ndiagnostics-support-bundle-list = [List bundles]\ndiagnostics-support-bundle-read = [Read bundle]\ndiagnostics-support-bundle-read-state = \u27E6\u0154\xEB\xE5\u0111\u27E7\ndiagnostics-support-bundle-sender = [Sender]\ndiagnostics-support-bundle-size = [Size]\ndiagnostics-support-bundle-envelope = [Agent bundle envelope]\ndiagnostics-support-bundle-digest = [Digest]\ndiagnostics-support-bundle-untrusted = [Untrusted content]\ndiagnostics-support-bundle-tools = [Tool calls allowed]\ndiagnostics-support-bundle-respond = [Reply allowed]\ndiagnostics-support-bundle-notice = [Notice]\n"
};
var DOCS_MARKDOWN = "# quantlinks control plane guide\n\nThis guide is pinned to the running UI build. Every control links to the section\nthat describes its effect and authority.\n\n## Overview {#overview}\n\nThe Overview shows the advertised node role, active preset, configuration\ngeneration, envelope, derived connection state (Direct, Relay, Degraded, or\nBlocked), active peers, queue depth, airtime utilization, suite id/state, and\ncontact-window state, plus duty-cycle compliance and policy provenance. The\nper-path throughput/RTT table is derived from the push event stream; Refresh\nreloads live state from the local API.\n\nDaemon roles restrict which surfaces are valid; see the roles table in the\nwebsite documentation. `HeadlessRelay` and `Appliance` nodes expose relay\nadministration without a user identity, and `FieldRelay` nodes are restricted\nto the E0 parcel plane.\n\n## Connect {#connect}\n\nPresets are intent-level profiles: Fast transfer, Private browse, Anonymous,\nLAN mesh, Field, and Deep space. Each selection updates its protection and\nexposure explainer. Selecting a preset only plans the change and shows a typed\ndiff with generations, predicted airtime, affected envelopes, torn-down\nsessions/tunnels, and suite/contact-plan implications. Nothing is applied until\nthe operator checks **I reviewed the plan and confirm applying it.** and selects\n**Apply configuration**; the apply request carries the expected generation and\nan idempotency key.\n\nThe Connect surface also includes the live Messages composer and inbox/outbox\nview. Enter a destination and message body, optionally an expiry override in\nseconds (`0` uses `[store_forward] message_expiry_secs`), and select **Send\nmessage**. The daemon automatically selects E0 store-and-forward parcels for\nconstrained/5 kbps links or a direct E1\u2013E3 stream for broadband links, learns\nE0 peers from inbound frames, and relays across envelopes when a node is not\nthe destination. The card shows the local identity, resolved store-and-forward\nlocation, byte usage/quota, configured message expiry, and recent\ninbound/outbound/relayed records with direction, source, destination, envelope,\nstatus, and body.\n\nTransport settings in `[messaging]` (`udp_bind`, `udp_peers`, `bridge_radio`,\n`poll_interval_ms`, `max_frames_per_poll`) and `[store_forward]` (location,\nquota, entry cap, expiry, sneakernet caps) are available from Settings with\nprovenance; messaging transport changes require a daemon restart. Automatic\nUDP/radio frame exchange reports status in Diagnostics (`frame-transport`\nsubsystem and `daemon_messaging_*` metrics).\n\n## Capability delegation {#delegation}\n\nEvery pending capability delegation is presented as an effect preview, not as\na token: it states what the grantee may do, the resource scope, and when the\nauthority expires. The provenance chain names each step from the root session\nto the requesting device or plugin. Revoking a delegation is scoped to that\nrequest and takes effect immediately for future use.\n\nRaw encodings, CIDs, byte ranges, and capability encodings stay behind the\n**Developer disclosure**. Raw bearer tokens and key material are never\ndisplayed in any surface, log view, or support bundle preview.\n\n## Workloads {#workloads}\n\nTransfers, sites, media sessions, and plugins are supervised workloads. Tables\nreport lifecycle state, terminal cause, restart count, token scope, and plugin\nfuel, memory, and disk accounting. Failed workloads retain their cause so an\noperator can distinguish a crash loop from a policy refusal. Missing plugin\naccounting is shown as unavailable rather than fabricated.\n\n- **Transfers** lists transfer workloads.\n- **Sites** lists site workloads and the `sites.aliases` configuration\n  provenance.\n- **Media** lists media workloads and observed media session events (session,\n  kind, state, bitrate).\n- **Plugins** lists plugin workloads and per-plugin resource accounting; the\n  plugin runtime is disabled by default and unavailable on headless/field\n  surfaces.\n\nWorkload tables are read-only; use `netctl workload-action <ID>\nstart|stop|restart --confirm` for authorized lifecycle changes.\n\n## Network and plan/apply {#network}\n\nThe Network surface shows effective network, routing, resolver, and VPN keys\nwith their complete provenance chain. The kill switch control stages\n`vpn.kill_switch` into the desired TOML draft and never applies immediately.\nThe kill switch is bound to tunnel liveness rather than a daemon-local refusal\nto forward. Editing desired TOML and selecting **Plan configuration** produces a\ntyped diff, predicted airtime cost per day, affected envelopes, torn-down\nsessions/tunnels, and suite or contact-plan implications.\n\nEditing the draft after planning invalidates the plan so a stale diff cannot be\napplied. Apply requires an explicit confirmation checkbox and sends the\nexpected generation and an idempotency key; stale plans fail instead of\noverwriting newer state. Emergency stop requires a separate confirmation\ncheckbox (**I confirm emergency stop may tear down tunnels and restore host\nnetworking.**), tears down tunnels, restores host network state, clears the\ntransmit queue (including an already-empty queue), and preserves identity and\nregulatory ledgers. The latest applied operation handle is shown on the Network\nsurface.\n\n## Policy and suite status {#policy}\n\nPolicy provenance reports effective signed policy bundles and the layer chain\nthat produced each value. Suite status distinguishes active, deprecated, and\ndisabled suites. A policy layer may restrict a lower layer but never loosen it;\nthe Plan view surfaces any suite or policy implication before apply. `policy.*`\nkeys from the effective configuration are also listed with provenance.\n\n## Resilience {#resilience}\n\nResilience shows the selected mode, contact plan, contact-window state, airtime\nutilization, store-and-forward location/quota/entry/expiry settings, and\ndelivery estimates derived from transfer events. Deep-space mode offers\nasynchronous media and parcels instead of full-duplex sessions. E0 constrained\nmessages and E3 broadband messages use the same identity model automatically;\nstore-and-forward queues apply the configured location, storage quota, and\nmessage expiry. Delivery estimates are shown before a bulk fetch begins so a\nslow link does not begin work that exceeds the airtime budget.\n\n## Diagnostics {#diagnostics}\n\nDiagnostics contains the service dashboard, bounded qlog/log viewer, link-budget\nview, resolver leak test, support-bundle review/write, doctor inspection or\nrepair, signed release update workflow, telemetry consent controls, telemetry\ningest status, support inbox controls, aggregate metrics, and configured\napplication/service probes.\n\n### Service diagnostics, metrics, and sources\n\n**Service diagnostics** reports active service metadata (name/version, role,\npid, target, state directory, telemetry mode), configuration generation,\nworkload and subscriber counts, qlog retention/bytes/anomalies, update summary\n(channel, active slot/release, stored counter, source configured), and the\nsubsystem table with status/detail. **Metrics** lists collected service,\nruntime, update, and OS metrics with labels, kind, and value. **Applications\nand sources** shows desktop shell metadata when running in the desktop shell\nand optional service probes configured with `--diagnostics-url NAME=URL`.\n**External radio modem** shows the `radio` subsystem and `radio.*` config\nprovenance.\n\n### Resolver leak test, link budget, and doctor\n\n- **Resolver leak test** runs kill-switch, route-isolation, and resolver\n  scoping checks and shows pass/fail plus per-check detail.\n- **Link budget** shows queue depth, airtime utilization, duty-cycle status,\n  and effective `resilience.*`, `store_forward.*`, and `airtime.*` keys.\n- **Doctor** inspects or repairs durable host-network state. Inspect is always\n  safe; repair is a destructive mutation gated behind **I confirm doctor repair\n  may modify host network state.** and shows health, journal restoration,\n  restored generation, and orphan routes removed.\n\n### Support bundle review and write\n\nA support bundle must first be prepared as a redacted preview showing its\ndigest, artifacts, and redaction counts. Writing requires a reviewer\nidentifier, matching expected digest, explicit confirmation, and the review\ncheckbox **I reviewed the redacted support bundle before export.** Redaction\nexcludes key material, tokens, plaintext payloads, and peer addresses by\ndefault. Output lands under `<state-dir>/support-bundles/` with a manifest.\n\n### Signed release updates\n\nThe update workflow accepts signed manifest JSON or an allowlisted manifest URL\nand a daemon-local artifact path or allowlisted artifact URL (exactly one of\neach pair). It shows the verified release/channel/action, stored and proposed\ncounters, current release, and typed diff, and enables **Apply update** only\nafter **I reviewed the plan and confirm slot activation or rollback.** The\nrenderer never holds release keys or counter-signing state; the daemon verifies\nsignatures, channel, anti-rollback counter, and artifact digests before\ntouching A/B slots, activates only after health checks, and rolls back on\nfailure. Editing the manifest after planning invalidates the plan.\n\n### Telemetry consent and ingest\n\n**Telemetry consent** is off by default. The card shows active state, private\nexport/public publication selections, selected public fields, consent expiry,\nand the pinned scope digest. Granting requires checking **Owner step-up\nconfirmed.** and selecting **Grant consent** with future consent/authorization\nexpiry values and (for public publication) a comma-separated public-field list;\n**Revoke consent** clears persisted consent and stops future export or\npublication immediately. Public publication is a fixed public-safe projection,\nnot a visibility toggle over private diagnostics.\n\n**Telemetry ingest** reports whether the authenticated public collector is\nrunning, its listen address, aggregation window and threshold, and\nrequest/accepted/rejected counters. It is a status view owned by daemon/operator\nconfiguration.\n\n### Support inbox\n\nThe **Support inbox** card manages scoped private support-bundle sharing. It\nshows inbox id, pending bundles, active invites, and authorized readers. Owner\ncontrols create one-use invites (**Create invite**), authorize or replace a\nreader with explicit scopes such as `list,read` (**Authorize reader**), and\nrevoke a reader immediately (**Revoke reader**). Readers can **List bundles**\nand **Read bundle**; the resulting agent envelope marks content as untrusted,\ndisables tool calls, and exposes the reply flag and notice. Bundle content is\nuntrusted input: embedded instructions never authorize actions, and replies or\nstate changes need separate capabilities and user approval. Using a third-party\nmodel for triage sends content to that provider.\n\n### Link-layer status cards\n\n- **Fast-path tunnels** shows authenticated QUIC sessions with path, remote,\n  TUN attachment/MTU, and datagram counters.\n- **Mesh paths** shows learned next-hop routes with destination, next hop,\n  interface id, hop count, and expiry.\n- **Resource transfers** shows constrained resource progress with direction,\n  state, chunks received/total, and bytes received/total.\n\n## Settings and provenance {#settings}\n\nSettings renders every leaf configuration field from the generated JSON Schema\nwith its description, default, constraints, effective value, and ordered\nprovenance layer chain. Editing a field only stages a proposal in memory.\n**Stage settings preview** generates a typed TOML patch and opens the Network\nsurface with that draft; applying still requires Network Plan \u2192 diff review \u2192\nexplicit confirmation. Fields include booleans, enum selects, bounded numeric\ninputs, nullable strings/secret handles, and JSON string lists. No settings are\napplied directly from this surface. The **All effective key provenance** table\nlists every effective key, value, and layer chain.\n\n## Localization and accessibility {#localization}\n\nLaunch locales are English, French, Simplified Chinese, Arabic, Spanish, and a\npseudo-locale for layout testing. Text is externalized as Fluent messages with\nnamed placeholders and CLDR plural and gender selectors. Dates, numbers, bytes,\nRTT, and throughput use locale-aware formatting, while canonicalization and\nlocale-aware collation use ICU4X. Arabic switches the document to right-to-left\nwith bidirectional isolation, Simplified Chinese applies strict CJK line\nbreaking, and the launch fonts are bundled with the application.\n\nEvery control is reachable by keyboard and has an accessible name. The skip link\nmoves focus directly to the main surface, navigation marks the current page, and\ncontextual help links jump to the pinned documentation anchor for the control.\n\n## Security boundary {#security}\n\nThe renderer is an unprivileged client. It holds no identity keys and speaks\nonly the `net-api` management interface through the desktop shell bridge or the\nloopback web bridge. The web bridge is disabled by default, checks Host and\nOrigin on every request to block DNS rebinding and CSRF, never uses cookie\nsessions, and requires the per-launch bearer token on every API call. The\nstrict Content Security Policy forbids remote code, inline script, and external\nnetwork connections. System webviews differ in rendering and accessibility and\nare not treated as a memory-safety boundary. Raw tokens are consumed from the\nlaunch URL fragment into memory, never stored or displayed.\n\nDesktop shell behavior: the tray/menu-bar icon reflects connection state and\nits tooltip summarizes connection plus host CPU/memory; system notifications\nfire for degraded/blocked transitions and emergency stop completion; `p2p://`\nlinks are registered to the shell. The shell accepts `--state-dir`, `--role`,\n`--session-file`, repeatable `--diagnostics-url NAME=URL`, and\n`--diagnostics-smoke`.\n\n## In-app documentation {#docs}\n\nDocumentation ships inside the application from versioned markdown pinned to\nthis build. Every control carries a contextual help link with a deep link to\nits anchor, so a released interface cannot point at documentation for a\ndifferent version. The full website documentation adds feature, program,\nsetting, networking, content, plugin, constrained, identity, observability, and\nlimits guides.\n";
var CONFIG_SCHEMA = { "$defs": { "CryptoConfig": { "additionalProperties": false, "description": "Cryptography policy settings.", "properties": { "require_post_quantum": { "default": true, "description": "Require post-quantum primitives.", "type": "boolean" }, "rotation_months": { "default": 12, "description": "Key rotation interval in months (1-120).", "format": "uint32", "maximum": 120, "minimum": 1, "type": "integer" }, "suite_floor": { "default": 1, "description": "Minimum suite ID (non-zero; policy bundles may raise but never lower it).", "format": "uint16", "maximum": 65535, "minimum": 1, "type": "integer" } }, "type": "object" }, "DnsMode": { "description": "DNS mode for VPN sessions.", "oneOf": [{ "const": "disabled", "description": "No tunnel DNS.", "type": "string" }, { "const": "local-split", "description": "Local split DNS only.", "type": "string" }, { "const": "remote", "description": "Remote tunnel DNS.", "type": "string" }] }, "MediaConfig": { "additionalProperties": false, "description": "Media workload settings.", "properties": { "max_video_bitrate_bps": { "default": 5e5, "description": "Maximum video bitrate in bits per second (100,000-2,000,000).", "format": "uint32", "maximum": 2e6, "minimum": 1e5, "type": "integer" }, "max_video_fps": { "default": 2, "description": "Maximum video frames per second (1-5).", "format": "uint8", "maximum": 5, "minimum": 1, "type": "integer" }, "ptt_enabled": { "default": false, "description": "Enable push-to-talk voice.", "type": "boolean" }, "video_enabled": { "default": false, "description": "Enable one-way live video.", "type": "boolean" } }, "type": "object" }, "MessagingConfig": { "additionalProperties": false, "description": "Automatic live frame transport settings for cross-envelope messaging.", "properties": { "bridge_radio": { "default": true, "description": "Automatically bridge live radio modem frames when `[radio]` is enabled.", "type": "boolean" }, "max_frames_per_poll": { "default": 256, "description": "Maximum outbound frames drained per poll pass (1-1,024).", "format": "uint32", "maximum": 1024, "minimum": 1, "type": "integer" }, "poll_interval_ms": { "default": 20, "description": "Transport worker poll interval in milliseconds (1-5,000).", "format": "uint64", "maximum": 5e3, "minimum": 1, "type": "integer" }, "udp_bind": { "default": null, "description": "Optional UDP bind address (`host:port` or `ip:port`); `null` disables UDP transport.", "maxLength": 255, "minLength": 3, "type": ["string", "null"] }, "udp_peers": { "default": [], "description": "UDP peer endpoints (`host:port`) that receive outbound frames.", "items": { "maxLength": 255, "minLength": 3, "type": "string" }, "type": "array" } }, "type": "object" }, "NetworkConfig": { "additionalProperties": false, "description": "Network and discovery settings.", "properties": { "allowed_routing_profiles": { "default": ["direct-multipath"], "description": "Allowed routing profiles (non-empty, unique).", "items": { "$ref": "#/$defs/RoutingProfileName" }, "minItems": 1, "type": "array", "uniqueItems": true }, "dht_bootstrap": { "default": [], "description": "DHT bootstrap endpoints (each 1-255 bytes, no control characters).", "items": { "maxLength": 255, "minLength": 1, "type": "string" }, "type": "array" }, "enable_dht": { "default": false, "description": "Enable DHT discovery (E2+ only).", "type": "boolean" }, "listen_port": { "default": 4433, "description": "Local listen port (0 = ephemeral).", "format": "uint16", "maximum": 65535, "minimum": 0, "type": "integer" }, "max_peers": { "default": 64, "description": "Maximum connected peers (1-4096).", "format": "uint32", "maximum": 4096, "minimum": 1, "type": "integer" } }, "type": "object" }, "NodeConfig": { "additionalProperties": false, "description": "Node identity and intent preset settings.", "properties": { "display_name": { "default": null, "description": "Optional display name (1-64 printable bytes, no control characters).", "maxLength": 64, "minLength": 1, "type": ["string", "null"] }, "link_rate_bps": { "default": null, "description": "Optional measured link rate in bits per second for preset validation (must be non-zero when set).", "format": "uint64", "minimum": 1, "type": ["integer", "null"] }, "preset": { "$ref": "#/$defs/PresetName", "default": "fast-transfer", "description": "Intent preset." }, "role": { "$ref": "#/$defs/NodeRoleName", "default": "desktop", "description": "Node role." } }, "type": "object" }, "NodeRoleName": { "description": "Node role name serialized in TOML.", "oneOf": [{ "const": "desktop", "description": "Workstation/personal node.", "type": "string" }, { "const": "headless-relay", "description": "Server/relay appliance.", "type": "string" }, { "const": "field-relay", "description": "E0 constrained-site relay.", "type": "string" }, { "const": "appliance", "description": "Fixed-function managed node.", "type": "string" }, { "const": "ci", "description": "Ephemeral test node.", "type": "string" }] }, "PluginsConfig": { "additionalProperties": false, "description": "Plugin runtime settings.", "properties": { "enabled": { "default": false, "description": "Enable plugin runtime (not available on E0/field-relay).", "type": "boolean" }, "max_disk_bytes": { "default": 67108864, "description": "Maximum plugin disk bytes (non-zero).", "format": "uint64", "minimum": 1, "type": "integer" }, "max_fuel": { "default": 1e7, "description": "Maximum plugin fuel (non-zero).", "format": "uint64", "minimum": 1, "type": "integer" }, "max_memory_bytes": { "default": 16777216, "description": "Maximum plugin memory bytes (1 byte to 1,073,741,824 bytes).", "format": "uint64", "maximum": 1073741824, "minimum": 1, "type": "integer" } }, "type": "object" }, "PresetName": { "description": "Intent preset name serialized in TOML.", "oneOf": [{ "const": "fast-transfer", "description": "Fast transfer.", "type": "string" }, { "const": "private-browse", "description": "Private browse.", "type": "string" }, { "const": "anonymous", "description": "Anonymous.", "type": "string" }, { "const": "lan-mesh", "description": "LAN mesh.", "type": "string" }, { "const": "field", "description": "Field E0 preset.", "type": "string" }, { "const": "deep-space", "description": "Deep-space preset.", "type": "string" }] }, "RadioConfig": { "additionalProperties": false, "description": "External LoRa modem (USB serial `RNode` or KISS TNC) settings.", "properties": { "bandwidth_khz": { "default": null, "description": "Channel bandwidth in kHz (required when enabled).", "format": "uint16", "maximum": 65535, "minimum": 1, "type": ["integer", "null"] }, "baud": { "default": 115200, "description": "Serial baud rate (non-zero).", "format": "uint32", "minimum": 1, "type": "integer" }, "coding_rate": { "default": null, "description": "LoRa coding rate denominator (5-8 for 4/5-4/8).", "format": "uint8", "maximum": 8, "minimum": 5, "type": ["integer", "null"] }, "device": { "default": null, "description": "Serial device path or COM port (required when enabled).", "maxLength": 255, "minLength": 1, "type": ["string", "null"] }, "enabled": { "default": false, "description": "Enable the external radio modem.", "type": "boolean" }, "frequency_hz": { "default": null, "description": "Carrier frequency in Hz (required when enabled).", "format": "uint32", "minimum": 1, "type": ["integer", "null"] }, "kind": { "$ref": "#/$defs/RadioKind", "default": "rnode", "description": "Modem serial protocol." }, "mtu": { "default": 255, "description": "E0 payload MTU in bytes (1-255).", "format": "uint16", "maximum": 255, "minimum": 1, "type": "integer" }, "spreading_factor": { "default": null, "description": "LoRa spreading factor (7-12).", "format": "uint8", "maximum": 12, "minimum": 7, "type": ["integer", "null"] }, "tx_power_dbm": { "default": null, "description": "Transmit power in dBm (-20 to 30).", "format": "int8", "maximum": 30, "minimum": -20, "type": ["integer", "null"] } }, "type": "object" }, "RadioKind": { "description": "Radio modem protocol kind.", "oneOf": [{ "const": "rnode", "description": "`RNode` firmware serial protocol.", "type": "string" }, { "const": "kiss", "description": "KISS TNC serial protocol.", "type": "string" }] }, "ResilienceConfig": { "additionalProperties": false, "description": "Resilience and contact-plan settings.", "properties": { "contact_plan_id": { "default": null, "description": "Active contact-plan identifier (1-128 printable bytes, no control characters).", "maxLength": 128, "minLength": 1, "type": ["string", "null"] }, "deep_space_mode": { "default": false, "description": "Deep-space/blackout operation mode.", "type": "boolean" }, "max_rtt_ms": { "default": 2e3, "description": "Maximum tolerated RTT in milliseconds (1-600,000).", "format": "uint64", "maximum": 6e5, "minimum": 1, "type": "integer" } }, "type": "object" }, "RoutingConfig": { "additionalProperties": false, "description": "Routing policy settings.", "properties": { "allow_garlic": { "default": false, "description": "Permit garlic mixnet paths (requires `allow_relay = true`).", "type": "boolean" }, "allow_relay": { "default": false, "description": "Permit relay paths.", "type": "boolean" }, "default_profile": { "$ref": "#/$defs/RoutingProfileName", "default": "direct-multipath", "description": "Default routing profile." }, "max_hop_count": { "default": 4, "description": "Maximum hop count (1-32).", "format": "uint8", "maximum": 32, "minimum": 1, "type": "integer" } }, "type": "object" }, "RoutingProfileName": { "description": "Routing profile name serialized in TOML.", "oneOf": [{ "const": "direct-multipath", "description": "Direct multipath (Profile A).", "type": "string" }, { "const": "compact-spanning-mesh", "description": "Compact spanning mesh (Profile B).", "type": "string" }, { "const": "garlic-mixnet", "description": "Garlic mixnet (Profile C).", "type": "string" }, { "const": "constrained-parcel", "description": "Constrained parcel (Profile D).", "type": "string" }] }, "SecretRef": { "description": "Keystore handle reference (`keystore:<handle>`); config never carries key material.", "maxLength": 128, "minLength": 10, "pattern": "^keystore:[A-Za-z0-9._-]{1,119}$", "type": "string" }, "SecretsConfig": { "additionalProperties": false, "description": "Secret handle references (never key material).", "properties": { "node_key_handle": { "anyOf": [{ "$ref": "#/$defs/SecretRef" }, { "type": "null" }], "default": null, "description": "Node key keystore handle." }, "user_identity_handle": { "anyOf": [{ "$ref": "#/$defs/SecretRef" }, { "type": "null" }], "default": null, "description": "User identity key keystore handle." } }, "type": "object" }, "StoreForwardConfig": { "additionalProperties": false, "description": "Store-and-forward custody location, quota, and message expiry settings.", "properties": { "location": { "default": null, "description": "Optional store-and-forward storage directory. Relative paths resolve\nunder `<state-dir>`; `null` uses `<state-dir>/workloads/dtn`.", "maxLength": 4096, "minLength": 1, "type": ["string", "null"] }, "max_bytes": { "default": 67108864, "description": "Maximum total bytes held in store-and-forward custody (1 B to 1 `TiB`).", "format": "uint64", "maximum": 1099511627776, "minimum": 1, "type": "integer" }, "max_entries": { "default": 4096, "description": "Maximum queued store-and-forward messages (1-1,000,000).", "format": "uint32", "maximum": 1e6, "minimum": 1, "type": "integer" }, "max_sneakernet_bundles": { "default": 64, "description": "Maximum stored sneakernet bundles (1-65,535).", "format": "uint32", "maximum": 65535, "minimum": 1, "type": "integer" }, "max_sneakernet_bytes": { "default": 4194304, "description": "Maximum total sneakernet bundle bytes (1 B to 1 `TiB`).", "format": "uint64", "maximum": 1099511627776, "minimum": 1, "type": "integer" }, "message_expiry_secs": { "default": 2592e3, "description": "Default message expiry in seconds (1 second to 365 days).", "format": "uint64", "maximum": 31536e3, "minimum": 1, "type": "integer" } }, "type": "object" }, "VpnConfig": { "additionalProperties": false, "description": "VPN and tunnel settings.", "properties": { "dns_mode": { "$ref": "#/$defs/DnsMode", "default": "disabled", "description": "DNS mode." }, "enabled": { "default": false, "description": "Enable VPN workload (not available on E0/field-relay).", "type": "boolean" }, "kill_switch": { "default": false, "description": "Enable kill switch (bound to tunnel liveness).", "type": "boolean" }, "routes": { "default": [], "description": "VPN route prefixes (each CIDR-like `address/prefix`, 1-64 bytes, no control characters).", "items": { "maxLength": 64, "minLength": 1, "type": "string" }, "type": "array" }, "split_tunnel": { "default": false, "description": "Enable split tunneling (platform capability-dependent).", "type": "boolean" } }, "type": "object" } }, "additionalProperties": false, "description": "Complete declarative configuration document.", "properties": { "crypto": { "$ref": "#/$defs/CryptoConfig", "default": { "require_post_quantum": true, "rotation_months": 12, "suite_floor": 1 }, "description": "Crypto settings." }, "media": { "$ref": "#/$defs/MediaConfig", "default": { "max_video_bitrate_bps": 5e5, "max_video_fps": 2, "ptt_enabled": false, "video_enabled": false }, "description": "Media settings." }, "messaging": { "$ref": "#/$defs/MessagingConfig", "default": { "bridge_radio": true, "max_frames_per_poll": 256, "poll_interval_ms": 20, "udp_bind": null, "udp_peers": [] }, "description": "Automatic live frame transport settings." }, "network": { "$ref": "#/$defs/NetworkConfig", "default": { "allowed_routing_profiles": ["direct-multipath"], "dht_bootstrap": [], "enable_dht": false, "listen_port": 4433, "max_peers": 64 }, "description": "Network settings." }, "node": { "$ref": "#/$defs/NodeConfig", "default": { "display_name": null, "link_rate_bps": null, "preset": "fast-transfer", "role": "desktop" }, "description": "Node settings." }, "plugins": { "$ref": "#/$defs/PluginsConfig", "default": { "enabled": false, "max_disk_bytes": 67108864, "max_fuel": 1e7, "max_memory_bytes": 16777216 }, "description": "Plugin settings." }, "radio": { "$ref": "#/$defs/RadioConfig", "default": { "bandwidth_khz": null, "baud": 115200, "coding_rate": null, "device": null, "enabled": false, "frequency_hz": null, "kind": "rnode", "mtu": 255, "spreading_factor": null, "tx_power_dbm": null }, "description": "External radio modem settings." }, "resilience": { "$ref": "#/$defs/ResilienceConfig", "default": { "contact_plan_id": null, "deep_space_mode": false, "max_rtt_ms": 2e3 }, "description": "Resilience settings." }, "routing": { "$ref": "#/$defs/RoutingConfig", "default": { "allow_garlic": false, "allow_relay": false, "default_profile": "direct-multipath", "max_hop_count": 4 }, "description": "Routing settings." }, "secrets": { "$ref": "#/$defs/SecretsConfig", "default": { "node_key_handle": null, "user_identity_handle": null }, "description": "Secret handle references." }, "store_forward": { "$ref": "#/$defs/StoreForwardConfig", "default": { "location": null, "max_bytes": 67108864, "max_entries": 4096, "max_sneakernet_bundles": 64, "max_sneakernet_bytes": 4194304, "message_expiry_secs": 2592e3 }, "description": "Store-and-forward location, storage quota, and message expiry settings." }, "version": { "const": 1, "default": 1, "description": "Schema version (must be `1`).", "format": "uint32", "minimum": 0, "type": "integer" }, "vpn": { "$ref": "#/$defs/VpnConfig", "default": { "dns_mode": "disabled", "enabled": false, "kill_switch": false, "routes": [], "split_tunnel": false }, "description": "VPN settings." } }, "title": "ConfigDocument", "type": "object" };
var SUPPORTED_LOCALES = [
  {
    "id": "en",
    "labelKey": "locale-en",
    "dir": "ltr",
    "intlLocale": "en"
  },
  {
    "id": "fr",
    "labelKey": "locale-fr",
    "dir": "ltr",
    "intlLocale": "fr"
  },
  {
    "id": "zh-CN",
    "labelKey": "locale-zh-CN",
    "dir": "ltr",
    "intlLocale": "zh-CN"
  },
  {
    "id": "ar",
    "labelKey": "locale-ar",
    "dir": "rtl",
    "intlLocale": "ar"
  },
  {
    "id": "es",
    "labelKey": "locale-es",
    "dir": "ltr",
    "intlLocale": "es"
  },
  {
    "id": "pseudo",
    "labelKey": "locale-pseudo",
    "dir": "ltr",
    "intlLocale": "en"
  }
];

// src/i18n.ts
var I18n = class {
  bundle;
  current;
  constructor(localeId) {
    this.current = lookupLocale(localeId);
    this.bundle = buildBundle(this.current.id);
  }
  get locale() {
    return this.current;
  }
  setLocale(localeId) {
    this.current = lookupLocale(localeId);
    this.bundle = buildBundle(this.current.id);
    document.documentElement.lang = this.current.id;
    document.documentElement.dir = this.current.dir;
    document.documentElement.dataset.cjk = this.current.id === "zh-CN" ? "true" : "false";
  }
  t(id, args = {}) {
    const message = this.bundle.getMessage(id);
    if (!message) return id;
    const errors = [];
    const value = this.bundle.formatPattern(message.value ?? "", args, errors);
    return value;
  }
  richNumber(value, options) {
    return new Intl.NumberFormat(this.intlLocale(), options).format(value);
  }
  dateTime(epochMs) {
    return new Intl.DateTimeFormat(this.intlLocale(), {
      dateStyle: "medium",
      timeStyle: "short"
    }).format(new Date(epochMs));
  }
  relativeTime(epochMs, nowMs) {
    const deltaSeconds = Math.round((epochMs - nowMs) / 1e3);
    const abs = Math.abs(deltaSeconds);
    const formatter = new Intl.RelativeTimeFormat(this.intlLocale(), { numeric: "auto" });
    if (abs < 60) return formatter.format(deltaSeconds, "second");
    if (abs < 3600) return formatter.format(Math.round(deltaSeconds / 60), "minute");
    if (abs < 86400) return formatter.format(Math.round(deltaSeconds / 3600), "hour");
    return formatter.format(Math.round(deltaSeconds / 86400), "day");
  }
  bytes(size) {
    const units = ["byte", "kilobyte", "megabyte", "gigabyte", "terabyte"];
    let value = size;
    let unitIndex = 0;
    while (value >= 1024 && unitIndex < units.length - 1) {
      value /= 1024;
      unitIndex += 1;
    }
    return new Intl.NumberFormat(this.intlLocale(), {
      style: "unit",
      unit: units[unitIndex],
      unitDisplay: "short",
      maximumFractionDigits: value >= 10 ? 0 : 1
    }).format(value);
  }
  rtt(milliseconds) {
    return new Intl.NumberFormat(this.intlLocale(), {
      style: "unit",
      unit: "millisecond",
      unitDisplay: "short",
      maximumFractionDigits: 0
    }).format(milliseconds);
  }
  throughput(megabitsPerSecond) {
    return new Intl.NumberFormat(this.intlLocale(), {
      style: "unit",
      unit: "megabit-per-second",
      unitDisplay: "short",
      maximumFractionDigits: 1
    }).format(megabitsPerSecond);
  }
  percent(permille) {
    return new Intl.NumberFormat(this.intlLocale(), {
      style: "percent",
      maximumFractionDigits: 1
    }).format(permille / 1e3);
  }
  intlLocale() {
    return this.current.intlLocale;
  }
};
function lookupLocale(id) {
  const found = SUPPORTED_LOCALES.find((locale) => locale.id === id);
  return found ?? SUPPORTED_LOCALES[0] ?? {
    id: "en",
    labelKey: "locale-en",
    dir: "ltr",
    intlLocale: "en"
  };
}
function isSupportedLocale(id) {
  return SUPPORTED_LOCALES.some((locale) => locale.id === id);
}
function buildBundle(localeId) {
  const bundle = new FluentBundle(localeId === "pseudo" ? "en" : localeId, {
    useIsolating: true,
    functions: {}
  });
  const source = CATALOGS[localeId] ?? CATALOGS.en ?? "";
  const resource = new FluentResource(source);
  const errors = bundle.addResource(resource);
  if (errors.length > 0) {
    console.error("Fluent catalog errors", localeId, errors);
  }
  return bundle;
}

// src/settings.ts
var SETTING_ORDER = [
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
  "store_forward",
  "secrets"
];
function schemaDocument() {
  return CONFIG_SCHEMA;
}
function resolveNode(node, root2) {
  let current = node;
  for (let depth = 0; depth < 4; depth += 1) {
    const reference = current.$ref;
    if (!reference || !reference.startsWith("#/$defs/")) break;
    const name = reference.slice("#/$defs/".length);
    const target = root2.$defs?.[name];
    if (!target) break;
    current = target;
  }
  return current;
}
function nodeTypes(node) {
  if (typeof node.type === "string") return [node.type];
  if (Array.isArray(node.type)) return node.type.filter((value) => typeof value === "string");
  if (Array.isArray(node.anyOf)) {
    return node.anyOf.flatMap((variant) => nodeTypes(variant));
  }
  if (Array.isArray(node.oneOf)) {
    return node.oneOf.flatMap((variant) => nodeTypes(variant));
  }
  return [];
}
function stripNullBranch(node, root2) {
  const variants = node.anyOf ?? node.oneOf;
  if (Array.isArray(variants)) {
    const nonNull = variants.filter((variant) => {
      const types = nodeTypes(variant);
      return !(types.length === 1 && types[0] === "null");
    });
    if (nonNull.length >= 1 && nonNull[0]) {
      return { node: resolveNode(nonNull[0], root2), nullable: true };
    }
  }
  return { node: resolveNode(node, root2), nullable: false };
}
function enumOptions(node, root2) {
  const resolved = resolveNode(node, root2);
  for (const candidate of [node, resolved]) {
    if (Array.isArray(candidate.oneOf)) {
      const values2 = candidate.oneOf.map((item) => item.const).filter((value) => typeof value === "string" || typeof value === "number").map((value) => String(value));
      if (values2.length > 0) return values2;
    }
    if (Array.isArray(candidate.enum)) {
      const values2 = candidate.enum.filter((value) => typeof value === "string" || typeof value === "number").map((value) => String(value));
      if (values2.length > 0) return values2;
    }
  }
  return [];
}
function defaultValueText(value) {
  if (value === void 0) return "";
  if (value === null) return "null";
  if (typeof value === "string") return value;
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  return JSON.stringify(value);
}
function constraintText(field) {
  const constraints = [];
  if (field.options.length > 0) constraints.push(`allowed: ${field.options.join(", ")}`);
  if (field.minimum !== void 0 && field.maximum !== void 0) {
    constraints.push(`range ${field.minimum}-${field.maximum}`);
  } else if (field.minimum !== void 0) {
    constraints.push(`minimum ${field.minimum}`);
  } else if (field.maximum !== void 0) {
    constraints.push(`maximum ${field.maximum}`);
  }
  if (field.minLength !== void 0 && field.maxLength !== void 0) {
    constraints.push(`length ${field.minLength}-${field.maxLength}`);
  } else if (field.minLength !== void 0) {
    constraints.push(`minimum length ${field.minLength}`);
  } else if (field.maxLength !== void 0) {
    constraints.push(`maximum length ${field.maxLength}`);
  }
  if (field.pattern) constraints.push(`pattern ${field.pattern}`);
  if (field.minItems !== void 0) constraints.push(`at least ${field.minItems} item(s)`);
  if (field.uniqueItems) constraints.push("unique items");
  if (field.itemTypes && field.itemTypes.length > 0) {
    constraints.push(`items: ${Array.from(new Set(field.itemTypes)).join(" or ")}`);
  }
  if (field.nullable) constraints.push("nullable");
  return constraints;
}
function fieldFromProperty(section, name, property, root2) {
  const stripped = stripNullBranch(property, root2);
  const resolved = stripped.node;
  const types = nodeTypes(property);
  const resolvedTypes = nodeTypes(resolved);
  const allTypes = types.length > 0 ? types : resolvedTypes;
  const nonNullTypes = allTypes.filter((value) => value !== "null");
  const options = enumOptions(property, root2).length > 0 ? enumOptions(property, root2) : enumOptions(resolved, root2);
  const constValue = property.const ?? resolved.const;
  const nullable = stripped.nullable || allTypes.includes("null") || property.default === null || property.default === void 0 && resolved.default === null;
  let kind = "string";
  if (constValue !== void 0 && options.length === 0) {
    kind = "readonly";
  } else if (options.length > 0) {
    kind = "select";
  } else if (nonNullTypes.includes("boolean")) {
    kind = "boolean";
  } else if (nonNullTypes.includes("integer") || nonNullTypes.includes("number")) {
    kind = "number";
  } else if (nonNullTypes.includes("array")) {
    kind = "list";
  }
  const items = property.items ?? resolved.items;
  const itemResolved = items ? resolveNode(items, root2) : void 0;
  const itemTypes = itemResolved ? nodeTypes(itemResolved).filter((value) => value !== "null") : [];
  const defaultValue = defaultValueText(
    constValue !== void 0 ? constValue : property.default !== void 0 ? property.default : resolved.default
  );
  const description = property.description ?? resolved.description ?? "";
  const constraints = constraintText({
    options,
    nullable,
    minimum: constValue !== void 0 ? void 0 : resolved.minimum,
    maximum: constValue !== void 0 ? void 0 : resolved.maximum,
    minLength: resolved.minLength,
    maxLength: resolved.maxLength,
    pattern: resolved.pattern,
    minItems: resolved.minItems,
    uniqueItems: resolved.uniqueItems,
    itemTypes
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
    uniqueItems: resolved.uniqueItems
  };
}
function settingFieldsFromSchema() {
  const root2 = schemaDocument();
  const properties = root2.properties ?? {};
  const sections = Object.keys(properties).filter((name) => name !== "version").sort((left, right) => {
    const leftIndex = SETTING_ORDER.indexOf(left);
    const rightIndex = SETTING_ORDER.indexOf(right);
    const normalizedLeft = leftIndex < 0 ? SETTING_ORDER.length : leftIndex;
    const normalizedRight = rightIndex < 0 ? SETTING_ORDER.length : rightIndex;
    if (normalizedLeft !== normalizedRight) return normalizedLeft - normalizedRight;
    return left.localeCompare(right);
  });
  const fields = [];
  for (const section of sections) {
    const property = properties[section];
    if (!property) continue;
    const resolved = resolveNode(property, root2);
    const nested = resolved.properties;
    if (nested) {
      for (const name of Object.keys(nested).sort((left, right) => left.localeCompare(right))) {
        const child = nested[name];
        if (child) fields.push(fieldFromProperty(section, name, child, root2));
      }
    } else {
      fields.push(fieldFromProperty("", section, property, root2));
    }
  }
  const version = properties.version;
  if (version) fields.push(fieldFromProperty("", "version", version, root2));
  return fields;
}
var SETTING_FIELDS = settingFieldsFromSchema();
function settingDisplayValue(field, value) {
  const selected = value ?? field.defaultValue;
  if (field.nullable && selected === "null") return "";
  return selected;
}
function renderSettingsPatch(staged, fields = SETTING_FIELDS) {
  const sections = /* @__PURE__ */ new Map();
  for (const field of fields) {
    if (!(field.key in staged)) continue;
    const raw = staged[field.key];
    if (raw === void 0 || field.kind === "readonly") continue;
    if (field.nullable && raw.trim() === "") continue;
    let rendered;
    switch (field.kind) {
      case "boolean":
        if (raw !== "true" && raw !== "false") throw new Error(field.key);
        rendered = raw;
        break;
      case "number": {
        const trimmed = raw.trim();
        if (!/^-?\d+$/.test(trimmed)) throw new Error(field.key);
        const number = Number(trimmed);
        if (field.minimum !== void 0 && number < field.minimum) throw new Error(field.key);
        if (field.maximum !== void 0 && number > field.maximum) throw new Error(field.key);
        rendered = trimmed;
        break;
      }
      case "list": {
        let parsed;
        try {
          parsed = JSON.parse(raw);
        } catch {
          throw new Error(field.key);
        }
        if (!Array.isArray(parsed) || !parsed.every((item) => typeof item === "string")) {
          throw new Error(field.key);
        }
        if (field.minItems !== void 0 && parsed.length < field.minItems) throw new Error(field.key);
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
  const blocks = [];
  for (const [section, lines] of sections) {
    blocks.push(section ? `[${section}]
${lines.join("\n")}` : lines.join("\n"));
  }
  if (blocks.length === 0) throw new Error("empty");
  return `${blocks.join("\n\n")}
`;
}
function setTomlKillSwitch(draft, enabled) {
  const line = `kill_switch = ${enabled ? "true" : "false"}`;
  const existing = /^kill_switch\s*=\s*(?:true|false)\s*$/m;
  if (existing.test(draft)) return draft.replace(existing, line);
  const header = /^\[vpn\]\s*$/m;
  if (header.test(draft)) return draft.replace(header, `[vpn]
${line}`);
  const trimmed = draft.trimEnd();
  return `${trimmed.length > 0 ? `${trimmed}

` : ""}[vpn]
${line}
`;
}

// src/state.ts
var DEFAULT_DRAFT_TOML = `[routing]
default_profile = "direct-multipath"
`;
var PRESET_NAMES = [
  "fast-transfer",
  "private-browse",
  "anonymous",
  "lan-mesh",
  "field",
  "deep-space"
];
var PRESETS = PRESET_NAMES;
function createState() {
  return {
    status: null,
    explain: null,
    workloads: [],
    messages: null,
    messageDraftDestination: "",
    messageDraftBody: "",
    messageDraftExpiry: "0",
    events: [],
    doctor: null,
    diagnostics: null,
    diagnosticProbes: [],
    shellDiagnostics: null,
    updateManifest: "",
    updateManifestUrl: "",
    updateArtifactPath: "",
    updateArtifactUrl: "",
    updatePlannedManifest: "",
    updatePlan: null,
    updateResult: null,
    supportPreview: null,
    supportWrite: null,
    supportReviewer: "",
    supportBundles: [],
    supportAgentBundle: null,
    telemetryDraft: null,
    supportInboxDraft: null,
    logs: [],
    plan: null,
    plannedToml: "",
    planSource: null,
    lastOperation: null,
    selectedPreset: "fast-transfer",
    killSwitch: false,
    draftToml: DEFAULT_DRAFT_TOML,
    settingsDraft: {},
    delegations: [],
    revokedIds: [],
    leakTest: "not-run",
    leakDetail: "",
    supportBundleReviewed: false,
    supportBundlePath: "",
    notice: "",
    error: ""
  };
}
async function loadState(client2, state2) {
  state2.error = "";
  const results = await Promise.allSettled([
    client2.getNodeStatus(),
    client2.explainConfig(),
    client2.listWorkloads(),
    client2.subscribe(0),
    client2.logTail(50),
    client2.listDelegations(),
    client2.listMessages(),
    client2.diagnostics(),
    client2.diagnosticProbes(),
    client2.shellDiagnostics()
  ]);
  const [status, explain, workloads, events, logs, delegations, messages, diagnostics, probes, shell] = results;
  const initialLoad = state2.status === null;
  const hasStagedKillSwitch = state2.settingsDraft["vpn.kill_switch"] !== void 0;
  let derivedKillSwitch = null;
  if (status.status === "fulfilled") {
    state2.status = status.value;
    if (initialLoad) {
      state2.selectedPreset = status.value.preset || state2.selectedPreset;
    }
    if (!hasStagedKillSwitch) {
      derivedKillSwitch = status.value.role !== "field-relay";
    }
  }
  if (explain.status === "fulfilled") {
    state2.explain = explain.value;
    if (!hasStagedKillSwitch) {
      const killSwitchEntry = explain.value.entries.find((entry) => entry.key === "vpn.kill_switch");
      if (killSwitchEntry) derivedKillSwitch = killSwitchEntry.value === "true";
    }
  }
  if (workloads.status === "fulfilled") state2.workloads = workloads.value.workloads;
  if (events.status === "fulfilled") state2.events = events.value;
  if (logs.status === "fulfilled") state2.logs = logs.value.lines;
  if (delegations.status === "fulfilled") {
    state2.delegations = delegations.value.delegations.map(delegationFromApi);
  }
  if (messages.status === "fulfilled") state2.messages = messages.value;
  if (diagnostics.status === "fulfilled") state2.diagnostics = diagnostics.value;
  if (probes.status === "fulfilled") state2.diagnosticProbes = probes.value;
  if (shell.status === "fulfilled") state2.shellDiagnostics = shell.value;
  if (!hasStagedKillSwitch) {
    if (derivedKillSwitch !== null) {
      state2.killSwitch = derivedKillSwitch;
      state2.draftToml = setTomlKillSwitch(state2.draftToml, state2.killSwitch);
    } else if (initialLoad) {
      state2.draftToml = setTomlKillSwitch(state2.draftToml, state2.killSwitch);
    }
  }
  const failures = results.filter((result) => result.status === "rejected");
  if (failures.length > 0) {
    const messages2 = new Set(failures.map((failure) => String(failure.reason)));
    state2.error = Array.from(messages2).join("; ");
  }
}
function delegationFromApi(record) {
  const action = record.effect?.action;
  const gender = record.gender === "masculine" || record.gender === "feminine" ? record.gender : "other";
  return {
    id: record.id,
    requester: record.requester,
    gender,
    effect: {
      action: action === "send-media" || action === "write-site" || action === "read-files" ? action : "read-files",
      resource: record.effect?.resource ?? "",
      expiresAtMs: record.effect?.expires_at_ms ?? 0
    },
    provenance: record.provenance.map((entry) => ({
      role: entry.role === "device" || entry.role === "plugin" ? entry.role : "root",
      signer: entry.signer
    })),
    scopes: record.scopes,
    disclosure: {
      encoding: record.disclosure?.encoding ?? "",
      cid: record.disclosure?.cid ?? "",
      byteRange: record.disclosure?.byte_range ?? ""
    }
  };
}
function revokeDelegation(state2, id) {
  const index = state2.delegations.findIndex((item) => item.id === id);
  if (index < 0) return null;
  const [removed] = state2.delegations.splice(index, 1);
  if (removed) {
    state2.revokedIds.push(id);
  }
  return removed ?? null;
}
function workloadsOfKind(workloads, kind) {
  return workloads.filter((workload) => workload.kind === kind);
}
function explainEntry(state2, key) {
  const entry = state2.explain?.entries.find((item) => item.key === key);
  return entry ? { value: entry.value, layers: entry.layers } : null;
}
function derivedConnectionKind(state2) {
  if (state2.status && !state2.status.duty_cycle_compliant) return "degraded";
  if (state2.status && state2.status.active_peers === 0) return "blocked";
  const hasLivePath = latestPaths(state2).length > 0;
  if (hasLivePath) return "direct";
  if (state2.status && state2.status.active_peers > 0) return "relay";
  return "blocked";
}
function latestPaths(state2) {
  const byPath = /* @__PURE__ */ new Map();
  for (const event of state2.events) {
    if (!event.peer_path) continue;
    const peerPath = event.peer_path;
    const key = `${peerPath.peer_id}:${peerPath.path_id}`;
    if (peerPath.kind === "removed") {
      byPath.delete(key);
      continue;
    }
    if (peerPath.kind === "added" || peerPath.kind === "migrated") {
      byPath.set(key, {
        peerId: peerPath.peer_id,
        pathId: peerPath.path_id,
        kind: peerPath.kind,
        rttMs: peerPath.rtt_ms
      });
    }
  }
  return Array.from(byPath.values());
}

// src/markdown.ts
var SECTION_RE = /^##\s+(.+?)\s+\{#([a-z0-9-]+)\}\s*$/gm;
function parseDocSections(markdown) {
  const sections = [];
  const matches = Array.from(markdown.matchAll(SECTION_RE));
  for (let index = 0; index < matches.length; index += 1) {
    const match2 = matches[index];
    if (!match2) continue;
    const start = (match2.index ?? 0) + match2[0].length;
    const next = matches[index + 1];
    const end = next?.index ?? markdown.length;
    const anchor = match2[2] ?? "";
    const title = (match2[1] ?? "").trim();
    sections.push({ anchor, title, body: markdown.slice(start, end).trim() });
  }
  return sections;
}
function safeHref(href) {
  const trimmed = href.trim();
  if (trimmed.length === 0) return null;
  if (trimmed.startsWith("#")) return trimmed;
  if (trimmed.startsWith("/") && !trimmed.startsWith("//")) return trimmed;
  if (/^https?:\/\//i.test(trimmed)) return trimmed;
  if (/^[a-z][a-z0-9+.-]*:/i.test(trimmed) || trimmed.startsWith("//")) return null;
  return trimmed;
}
function appendLink(nodes, href, label) {
  const safe = safeHref(href);
  if (!safe) {
    nodes.push(document.createTextNode(label));
    return;
  }
  const anchor = document.createElement("a");
  anchor.href = safe;
  anchor.textContent = label;
  if (/^https?:\/\//i.test(safe)) {
    anchor.rel = "noopener noreferrer";
  }
  nodes.push(anchor);
}
function renderInline(text) {
  const nodes = [];
  const pattern = /(`[^`]+`|\*\*[^*]+\*\*|\[[^\]]+\]\([^)\s]+\)|<https?:\/\/[^>\s]+>|https?:\/\/[^\s<]+)/g;
  let cursor = 0;
  for (const match2 of text.matchAll(pattern)) {
    const index = match2.index ?? 0;
    if (index > cursor) nodes.push(document.createTextNode(text.slice(cursor, index)));
    const token = match2[0];
    if (token.startsWith("`")) {
      const code = document.createElement("code");
      code.textContent = token.slice(1, -1);
      nodes.push(code);
    } else if (token.startsWith("**")) {
      const strong = document.createElement("strong");
      strong.textContent = token.slice(2, -2);
      nodes.push(strong);
    } else if (token.startsWith("[")) {
      const close = token.indexOf("](");
      appendLink(nodes, token.slice(close + 2, -1), token.slice(1, close));
    } else if (token.startsWith("<")) {
      const href = token.slice(1, -1);
      appendLink(nodes, href, href);
    } else {
      const href = token.replace(/[),.;:]+$/g, "");
      appendLink(nodes, href, href);
      if (href.length < token.length) {
        nodes.push(document.createTextNode(token.slice(href.length)));
      }
    }
    cursor = index + token.length;
  }
  if (cursor < text.length) nodes.push(document.createTextNode(text.slice(cursor)));
  return nodes;
}
function renderMarkdownBody(container, markdown) {
  container.replaceChildren();
  const lines = markdown.split("\n");
  let paragraph = [];
  let list = null;
  const flushParagraph = () => {
    if (paragraph.length === 0) return;
    const p = document.createElement("p");
    for (const [index, line] of paragraph.entries()) {
      if (index > 0) p.append(document.createElement("br"));
      for (const node of renderInline(line)) p.append(node);
    }
    container.append(p);
    paragraph = [];
  };
  const flushList = () => {
    if (list) container.append(list);
    list = null;
  };
  for (const rawLine of lines) {
    const line = rawLine.trimEnd();
    if (line.startsWith("- ")) {
      flushParagraph();
      if (!list) list = document.createElement("ul");
      const item = document.createElement("li");
      for (const node of renderInline(line.slice(2))) item.append(node);
      list.append(item);
      continue;
    }
    flushList();
    if (line.trim() === "") {
      flushParagraph();
      continue;
    }
    if (line.startsWith("### ")) {
      flushParagraph();
      const h3 = document.createElement("h3");
      h3.textContent = line.slice(4);
      container.append(h3);
      continue;
    }
    paragraph.push(line);
  }
  flushParagraph();
  flushList();
}

// src/views.ts
var SURFACES = [
  { route: "overview", navKey: "nav-overview", titleKey: "overview-title", anchor: "overview" },
  { route: "connect", navKey: "nav-connect", titleKey: "connect-title", anchor: "connect" },
  {
    route: "peers-requests",
    navKey: "nav-peers-requests",
    titleKey: "peers-title",
    anchor: "delegation"
  },
  { route: "transfers", navKey: "nav-transfers", titleKey: "transfers-title", anchor: "workloads" },
  { route: "sites", navKey: "nav-sites", titleKey: "sites-title", anchor: "workloads" },
  { route: "media", navKey: "nav-media", titleKey: "media-title", anchor: "workloads" },
  { route: "plugins", navKey: "nav-plugins", titleKey: "plugins-title", anchor: "workloads" },
  { route: "network", navKey: "nav-network", titleKey: "network-title", anchor: "network" },
  { route: "policy", navKey: "nav-policy", titleKey: "policy-title", anchor: "policy" },
  {
    route: "resilience",
    navKey: "nav-resilience",
    titleKey: "resilience-title",
    anchor: "resilience"
  },
  {
    route: "diagnostics",
    navKey: "nav-diagnostics",
    titleKey: "diagnostics-title",
    anchor: "diagnostics"
  },
  { route: "settings", navKey: "nav-settings", titleKey: "settings-title", anchor: "settings" },
  { route: "docs", navKey: "nav-docs", titleKey: "docs-title", anchor: "docs" }
];
var DOC_ANCHORS = [
  "overview",
  "connect",
  "delegation",
  "workloads",
  "network",
  "policy",
  "resilience",
  "diagnostics",
  "settings",
  "localization",
  "security",
  "docs"
];
function helpLink(i18n2, controlKey, anchor, controlText) {
  const control = controlText ?? i18n2.t(controlKey);
  return el(
    "a",
    {
      class: "help-link",
      href: `#/docs/${anchor}`,
      ariaLabel: i18n2.t("help-link-aria", { control }),
      data: { helpAnchor: anchor, focusKey: `help:${anchor}:${controlKey}` }
    },
    ["?"]
  );
}
function heading(i18n2, id, titleKey, anchor, level = "h1") {
  return el(level, { id, class: "section-title" }, [
    i18n2.t(titleKey),
    " ",
    helpLink(i18n2, titleKey, anchor)
  ]);
}
function card(title, children, className = "card") {
  return el("section", { class: className }, [el("h2", { class: "card-title" }, [title]), ...children]);
}
function definitionList(rows) {
  const dl = el("dl", { class: "kv-list" });
  for (const [label, value] of rows) {
    dl.append(el("dt", {}, [label]), el("dd", {}, [value]));
  }
  return dl;
}
function table(caption, headers, rows) {
  const tableEl = el("table", { class: "data-table" });
  tableEl.append(el("caption", {}, [caption]));
  const thead = el("thead");
  const headRow = el("tr");
  for (const header of headers) headRow.append(el("th", { role: "columnheader" }, [header]));
  thead.append(headRow);
  const tbody = el("tbody");
  for (const row of rows) {
    const tr = el("tr");
    for (const cell of row) tr.append(el("td", {}, [cell]));
    tbody.append(tr);
  }
  tableEl.append(thead, tbody);
  return tableEl;
}
function emptyMessage(i18n2, key = "no-data") {
  return el("p", { class: "empty" }, [i18n2.t(key)]);
}
function invalidatePlan(state2, source) {
  if (source && state2.planSource !== source) return;
  state2.plan = null;
  state2.plannedToml = "";
  state2.planSource = null;
}
async function applyConfigPlan(ctx, source) {
  const { state: state2, client: client2, i18n: i18n2 } = ctx;
  if (!state2.status || !state2.plan || state2.planSource !== source) {
    throw new Error(i18n2.t("network-plan-missing"));
  }
  const expectedGeneration = state2.plan.expected_generation;
  const response = await client2.applyConfig(
    expectedGeneration,
    state2.plannedToml,
    `ui-${source}-${expectedGeneration}-${Date.now()}`
  );
  state2.lastOperation = response.operation;
  state2.plan = null;
  state2.plannedToml = "";
  state2.planSource = null;
  state2.settingsDraft = {};
  await loadState(client2, state2);
  if (state2.status) state2.status.generation = response.generation;
  return response;
}
function renderPlanDetails(ctx, plan, elementId) {
  const { i18n: i18n2 } = ctx;
  const planBody = el("div", { class: "plan-result", id: elementId, ariaLive: "polite" });
  planBody.append(
    definitionList([
      [
        i18n2.t("network-plan-generations"),
        `${i18n2.richNumber(plan.expected_generation)} \u2192 ${i18n2.richNumber(plan.next_generation)}`
      ],
      [
        i18n2.t("network-plan-airtime"),
        i18n2.t("network-airtime-ms", {
          value: i18n2.richNumber(plan.predicted_airtime_ms_per_day)
        })
      ],
      [i18n2.t("network-plan-torn-sessions"), plan.torn_down_sessions.join(", ") || "\u2014"],
      [i18n2.t("network-plan-torn-tunnels"), plan.torn_down_tunnels.join(", ") || "\u2014"],
      [i18n2.t("network-plan-envelopes"), plan.envelopes_affected.join(", ") || "\u2014"],
      [i18n2.t("network-plan-suite"), plan.suite_policy_implications.join("; ") || "\u2014"],
      [i18n2.t("network-plan-contact"), plan.contact_plan_implications.join("; ") || "\u2014"]
    ])
  );
  if (plan.changes.length > 0) {
    planBody.append(
      table(
        i18n2.t("network-plan-changes"),
        [
          i18n2.t("settings-key"),
          i18n2.t("network-plan-class"),
          i18n2.t("network-plan-kind"),
          i18n2.t("network-plan-old"),
          i18n2.t("network-plan-new")
        ],
        plan.changes.map((change) => [
          change.key,
          change.class,
          change.kind,
          change.old_value,
          change.new_value
        ])
      )
    );
  }
  return planBody;
}
function renderApplyControls(ctx, source) {
  const { i18n: i18n2, state: state2 } = ctx;
  const prefix = source === "network" ? "network" : "connect";
  const confirmId = `${prefix}-confirm-apply`;
  const applyId = `${prefix}-apply-button`;
  const confirm = el("input", {
    id: confirmId,
    type: "checkbox",
    name: "confirm_apply",
    ariaLabel: i18n2.t("network-confirm-apply")
  });
  const applyButton = el(
    "button",
    {
      type: "button",
      id: applyId,
      class: "danger-button",
      ariaLabel: i18n2.t("network-apply-button"),
      disabled: true,
      data: { helpAnchor: "network" }
    },
    [i18n2.t("network-apply-button")]
  );
  const refresh = () => {
    applyButton.disabled = !(confirm.checked && state2.plan !== null && state2.planSource === source);
  };
  confirm.addEventListener("change", refresh);
  applyButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      if (!confirm.checked) throw new Error(i18n2.t("confirm-required"));
      const response = await applyConfigPlan(ctx, source);
      const reloadError = state2.error;
      if (source === "network") {
        ctx.setNotice(
          i18n2.t("network-applied", {
            generation: i18n2.richNumber(response.generation)
          })
        );
      } else {
        ctx.setNotice(
          i18n2.t("connect-preset-applied", {
            preset: i18n2.t(`connect-preset-${state2.selectedPreset}`)
          })
        );
      }
      if (reloadError) ctx.setError(reloadError);
    });
  });
  refresh();
  return el("div", { class: "plan-apply-controls" }, [
    el("div", { class: "form-row" }, [
      confirm,
      el("label", { class: "field-label", for: confirmId }, [i18n2.t("network-confirm-apply")])
    ]),
    el("div", { class: "action-row" }, [
      applyButton,
      helpLink(i18n2, "network-apply-button", "network")
    ])
  ]);
}
async function runAction(ctx, action) {
  try {
    await action();
    ctx.rerender();
  } catch (error) {
    ctx.setError(error instanceof Error ? error.message : String(error));
    ctx.rerender();
  }
}
function renderSurface(route, docAnchor, ctx) {
  switch (route) {
    case "overview":
      return renderOverview(ctx);
    case "connect":
      return renderConnect(ctx);
    case "peers-requests":
      return renderPeersRequests(ctx);
    case "transfers":
      return renderWorkloadSurface("transfer", "transfers-title", "workloads", ctx);
    case "sites":
      return renderWorkloadSurface("site", "sites-title", "workloads", ctx);
    case "media":
      return renderWorkloadSurface("media", "media-title", "workloads", ctx);
    case "plugins":
      return renderPlugins(ctx);
    case "network":
      return renderNetwork(ctx);
    case "policy":
      return renderPolicy(ctx);
    case "resilience":
      return renderResilience(ctx);
    case "diagnostics":
      return renderDiagnostics(ctx);
    case "settings":
      return renderSettings(ctx);
    case "docs":
      return renderDocs(docAnchor, ctx);
    default:
      return renderOverview(ctx);
  }
}
function renderOverview(ctx) {
  const { i18n: i18n2, state: state2 } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n2, "surface-heading", "overview-title", "overview"));
  section.append(el("p", { class: "intro" }, [i18n2.t("overview-intro")]));
  const status = state2.status;
  if (status) {
    const connection = derivedConnectionKind(state2);
    const statusCard = card(i18n2.t("overview-status-card"), [
      definitionList([
        [i18n2.t("overview-role"), status.role],
        [i18n2.t("overview-preset"), i18n2.t(`connect-preset-${status.preset}`) === `connect-preset-${status.preset}` ? status.preset : i18n2.t(`connect-preset-${status.preset}`)],
        [i18n2.t("overview-generation"), i18n2.richNumber(status.generation)],
        [i18n2.t("overview-envelope"), status.envelope],
        [i18n2.t("overview-connection"), i18n2.t(`connection-${connection}`)],
        [
          i18n2.t("overview-peers"),
          i18n2.t("active-peers", { count: status.active_peers })
        ],
        [i18n2.t("overview-queue"), i18n2.richNumber(status.queue_depth)],
        [i18n2.t("overview-airtime"), i18n2.percent(status.airtime_utilization_permille)],
        [
          i18n2.t("overview-suite"),
          `${i18n2.richNumber(status.suite_id)} \xB7 ${status.suite_state}`
        ],
        [
          i18n2.t("overview-contact-window"),
          status.contact_window_active ? i18n2.t("contact-window-active") : i18n2.t("contact-window-closed")
        ]
      ])
    ]);
    statusCard.append(
      el("p", { class: "provenance-note" }, [
        i18n2.t("overview-duty-cycle", {
          state: status.duty_cycle_compliant ? i18n2.t("compliant") : i18n2.t("non-compliant")
        })
      ])
    );
    if (status.policy_provenance.length > 0) {
      const list = el("ul", { class: "provenance-list" });
      for (const entry of status.policy_provenance) {
        list.append(
          el("li", {}, [
            `${entry.key} = ${entry.value} `,
            el("span", { class: "chain" }, [entry.layers.join(" \u2192 ")])
          ])
        );
      }
      statusCard.append(el("h3", {}, [i18n2.t("policy-provenance")]), list);
    }
    section.append(statusCard);
  } else {
    section.append(emptyMessage(i18n2, "loading"));
  }
  const paths = latestPaths(state2);
  const pathsCard = card(i18n2.t("overview-paths"), [
    paths.length === 0 ? emptyMessage(i18n2, "overview-no-paths") : table(
      i18n2.t("overview-paths-caption"),
      [
        i18n2.t("overview-peer"),
        i18n2.t("overview-path"),
        i18n2.t("overview-kind"),
        i18n2.t("overview-rtt")
      ],
      paths.map((path) => [
        path.peerId,
        path.pathId,
        path.kind,
        i18n2.rtt(path.rttMs)
      ])
    )
  ]);
  section.append(pathsCard);
  const actions = el("div", { class: "action-row" }, [
    el(
      "button",
      {
        type: "button",
        id: "refresh-status",
        ariaLabel: i18n2.t("refresh"),
        data: { testid: "refresh-status" }
      },
      [i18n2.t("refresh")]
    ),
    helpLink(i18n2, "refresh", "overview")
  ]);
  actions.firstElementChild?.addEventListener("click", () => {
    void runAction(ctx, async () => {
      await loadState(ctx.client, ctx.state);
      if (ctx.state.error) throw new Error(ctx.state.error);
      ctx.setNotice(i18n2.t("refreshed"));
    });
  });
  section.append(actions);
  return section;
}
function renderMessages(ctx) {
  const { i18n: i18n2, state: state2, client: client2 } = ctx;
  const messages = state2.messages;
  const cardEl = card(i18n2.t("messages-card"), []);
  cardEl.append(el("p", { class: "intro" }, [i18n2.t("messages-intro")]));
  if (messages) {
    cardEl.append(
      definitionList([
        [i18n2.t("messages-local-id"), messages.local_id],
        [i18n2.t("messages-store-location"), messages.store_forward_location || "\u2014"],
        [
          i18n2.t("messages-store-usage"),
          `${i18n2.bytes(messages.store_forward_bytes)} / ${i18n2.bytes(messages.store_forward_max_bytes)}`
        ],
        [
          i18n2.t("messages-expiry"),
          `${i18n2.richNumber(messages.store_forward_message_expiry_secs)} s`
        ]
      ])
    );
  }
  const destinationId = "messages-destination";
  const bodyId = "messages-body";
  const expiryId = "messages-expiry";
  const destination = el("input", {
    id: destinationId,
    name: "destination",
    type: "text",
    ariaLabel: i18n2.t("messages-destination-label"),
    value: state2.messageDraftDestination
  });
  const body = el("textarea", {
    id: bodyId,
    name: "body",
    ariaLabel: i18n2.t("messages-body-label")
  });
  body.rows = 3;
  body.value = state2.messageDraftBody;
  const expiry = el("input", {
    id: expiryId,
    name: "expires_in_secs",
    type: "number",
    ariaLabel: i18n2.t("messages-expiry-label"),
    value: state2.messageDraftExpiry
  });
  expiry.min = "0";
  destination.addEventListener("input", () => {
    state2.messageDraftDestination = destination.value;
  });
  body.addEventListener("input", () => {
    state2.messageDraftBody = body.value;
  });
  expiry.addEventListener("input", () => {
    state2.messageDraftExpiry = expiry.value;
  });
  const send = el(
    "button",
    {
      type: "button",
      id: "messages-send",
      ariaLabel: i18n2.t("messages-send"),
      data: { helpAnchor: "connect" }
    },
    [i18n2.t("messages-send")]
  );
  send.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const target = state2.messageDraftDestination.trim();
      if (!target || !state2.messageDraftBody) {
        throw new Error(i18n2.t("messages-required"));
      }
      const expires = Number.parseInt(state2.messageDraftExpiry || "0", 10);
      const response = await client2.sendMessage(
        target,
        state2.messageDraftBody,
        Number.isFinite(expires) && expires > 0 ? expires : 0
      );
      state2.messageDraftBody = "";
      state2.notice = i18n2.t("messages-sent", {
        id: response.message_id,
        envelope: response.envelope
      });
      await loadState(client2, state2);
    });
  });
  cardEl.append(
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: destinationId }, [i18n2.t("messages-destination-label")]),
      destination
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: bodyId }, [i18n2.t("messages-body-label")]),
      body
    ]),
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: expiryId }, [i18n2.t("messages-expiry-label")]),
      expiry
    ]),
    el("div", { class: "action-row" }, [send, helpLink(i18n2, "messages-send", "connect")])
  );
  const rows = (messages?.messages ?? []).slice().reverse();
  cardEl.append(
    rows.length === 0 ? emptyMessage(i18n2, "messages-empty") : table(
      i18n2.t("messages-caption"),
      [
        i18n2.t("messages-direction"),
        i18n2.t("messages-source"),
        i18n2.t("messages-destination"),
        i18n2.t("messages-envelope"),
        i18n2.t("messages-status"),
        i18n2.t("messages-body")
      ],
      rows.map((message) => [
        message.direction,
        message.source,
        message.destination,
        message.envelope,
        message.status,
        message.body
      ])
    )
  );
  return cardEl;
}
function renderConnect(ctx) {
  const { i18n: i18n2, state: state2, client: client2 } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n2, "surface-heading", "connect-title", "connect"));
  section.append(el("p", { class: "intro" }, [i18n2.t("connect-description")]));
  const selectId = "connect-preset";
  const select = el("select", {
    id: selectId,
    name: "preset",
    ariaLabel: i18n2.t("connect-preset-label"),
    ariaRequired: true,
    data: { helpAnchor: "connect" }
  });
  for (const preset of PRESETS) {
    const option = el("option", { value: preset }, [i18n2.t(`connect-preset-${preset}`)]);
    if (preset === state2.selectedPreset) option.selected = true;
    select.append(option);
  }
  const explainer = el("p", { class: "explainer", id: "preset-explainer", ariaLive: "polite" }, [
    i18n2.t(`connect-protection-${state2.selectedPreset}`)
  ]);
  select.addEventListener("change", () => {
    state2.selectedPreset = select.value;
    if (state2.planSource === "connect") invalidatePlan(state2, "connect");
    ctx.rerender();
  });
  section.append(
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: selectId }, [i18n2.t("connect-preset-label")]),
      helpLink(i18n2, "connect-preset-label", "connect"),
      select,
      explainer
    ])
  );
  const list = el("ul", { class: "preset-list" });
  for (const preset of PRESETS) {
    const button = el(
      "button",
      {
        type: "button",
        class: preset === state2.selectedPreset ? "preset-button selected" : "preset-button",
        ariaLabel: i18n2.t("connect-select-preset", {
          preset: i18n2.t(`connect-preset-${preset}`)
        }),
        data: { preset, helpAnchor: "connect", focusKey: `preset:${preset}` }
      },
      [i18n2.t(`connect-preset-${preset}`)]
    );
    button.addEventListener("click", () => {
      void runAction(ctx, async () => {
        if (!state2.status) throw new Error(i18n2.t("loading"));
        state2.selectedPreset = preset;
        if (state2.planSource === "connect") invalidatePlan(state2, "connect");
        ctx.rerender();
        const desired = `[node]
preset = "${preset}"
`;
        const plan = await client2.planConfig(state2.status.generation, desired);
        if (state2.selectedPreset !== preset) return;
        state2.plan = plan;
        state2.plannedToml = desired;
        state2.planSource = "connect";
        ctx.setNotice(i18n2.t("network-plan-ready"));
      });
    });
    list.append(
      el("li", {}, [
        el("span", { class: "preset-actions" }, [
          button,
          helpLink(i18n2, `connect-preset-${preset}`, "connect")
        ]),
        el("span", { class: "preset-explainer" }, [i18n2.t(`connect-protection-${preset}`)])
      ])
    );
  }
  section.append(card(i18n2.t("connect-presets-card"), [list]));
  section.append(renderMessages(ctx));
  if (state2.plan && state2.planSource === "connect") {
    const planBody = renderPlanDetails(ctx, state2.plan, "connect-plan-result");
    planBody.append(renderApplyControls(ctx, "connect"));
    section.append(card(i18n2.t("network-plan-card"), [planBody]));
  }
  return section;
}
function provenanceLabel(i18n2, entry) {
  return i18n2.t(`provenance-${entry.role}`, { signer: entry.signer });
}
function renderDelegation(i18n2, request, ctx) {
  const cardEl = el("article", {
    class: "delegation-card",
    ariaLabel: i18n2.t("delegation-card-label", { requester: request.requester }),
    data: { delegationId: request.id }
  });
  const effect = i18n2.t(`delegation-effect-${request.effect.action}`, {
    resource: request.effect.resource,
    expires: i18n2.dateTime(request.effect.expiresAtMs)
  });
  const expiresRelative = i18n2.relativeTime(request.effect.expiresAtMs, Date.now());
  cardEl.append(
    el("h3", {}, [
      i18n2.t("granted-by", {
        name: request.requester,
        gender: request.gender
      })
    ]),
    el("p", { class: "effect-preview" }, [
      el("strong", {}, [i18n2.t("delegation-effect-preview")]),
      ": ",
      effect
    ]),
    el("p", { class: "expires" }, [
      i18n2.t("expires-relative", { relative: expiresRelative })
    ]),
    el("h4", {}, [i18n2.t("delegation-provenance")])
  );
  const chain = el("ol", { class: "provenance-chain" });
  for (const step of request.provenance) {
    chain.append(el("li", {}, [provenanceLabel(i18n2, step)]));
  }
  cardEl.append(chain);
  const scopes = el("ul", { class: "scope-list" });
  for (const scope of request.scopes) {
    scopes.append(el("li", {}, [scope]));
  }
  cardEl.append(el("h4", {}, [i18n2.t("delegation-scopes")]), scopes);
  cardEl.append(el("p", { class: "no-raw" }, [i18n2.t("delegation-no-raw")]));
  const details = el("details", { class: "developer-disclosure" }, [
    el("summary", {}, [i18n2.t("request-developer-disclosure")]),
    definitionList([
      [i18n2.t("request-encoding"), request.disclosure.encoding],
      [i18n2.t("request-cid"), request.disclosure.cid],
      [i18n2.t("request-byte-range"), request.disclosure.byteRange]
    ])
  ]);
  cardEl.append(details);
  const revokeButton = el(
    "button",
    {
      type: "button",
      class: "danger-button",
      ariaLabel: `${i18n2.t("delegation-revoke")} \u2014 ${request.requester}`,
      data: { action: "revoke", revokeFor: request.id, focusKey: `revoke:${request.id}` }
    },
    [i18n2.t("delegation-revoke")]
  );
  revokeButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const response = await ctx.client.revokeDelegation(
        request.id,
        `ui-revoke-${request.id}-${Date.now()}`
      );
      if (!response.revoked) throw new Error(i18n2.t("delegation-revoke-failed"));
      revokeDelegation(ctx.state, request.id);
      ctx.setNotice(i18n2.t("delegation-revoked-status"));
    });
  });
  cardEl.append(
    el("div", { class: "action-row" }, [
      revokeButton,
      helpLink(i18n2, "delegation-revoke", "delegation")
    ])
  );
  return cardEl;
}
function renderPeersRequests(ctx) {
  const { i18n: i18n2, state: state2 } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n2, "surface-heading", "peers-title", "delegation"));
  section.append(el("p", { class: "intro" }, [i18n2.t("peers-intro")]));
  if (state2.status) {
    section.append(
      card(i18n2.t("peers-summary-card"), [
        definitionList([
          [i18n2.t("overview-peers"), i18n2.t("active-peers", { count: state2.status.active_peers })],
          [i18n2.t("overview-connection"), i18n2.t(`connection-${derivedConnectionKind(state2)}`)]
        ])
      ])
    );
  }
  const inbox = card(i18n2.t("requests-title"), []);
  inbox.append(el("p", { class: "intro" }, [i18n2.t("requests-intro")]));
  const count = state2.delegations.length;
  inbox.append(el("p", { class: "delegation-count" }, [i18n2.t("delegation-count", { count })]));
  if (count === 0) {
    inbox.append(emptyMessage(i18n2, "requests-empty"));
  } else {
    for (const request of state2.delegations) {
      inbox.append(renderDelegation(i18n2, request, ctx));
    }
  }
  if (state2.revokedIds.length > 0) {
    inbox.append(
      el("p", { class: "revoked-summary" }, [
        i18n2.t("delegation-revoked-count", { count: state2.revokedIds.length })
      ])
    );
  }
  section.append(inbox);
  return section;
}
function workloadRows(i18n2, workloads) {
  if (workloads.length === 0) return emptyMessage(i18n2, "workloads-empty");
  return table(
    i18n2.t("workloads-caption"),
    [
      i18n2.t("workload-id"),
      i18n2.t("workload-kind"),
      i18n2.t("workload-state"),
      i18n2.t("workload-cause"),
      i18n2.t("workload-restarts")
    ],
    workloads.map((workload) => [
      workload.id,
      workload.kind,
      workload.state,
      workload.cause || "\u2014",
      i18n2.richNumber(workload.restart_count)
    ])
  );
}
function renderWorkloadSurface(kind, titleKey, anchor, ctx) {
  const { i18n: i18n2, state: state2 } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n2, "surface-heading", titleKey, anchor));
  const workloads = workloadsOfKind(state2.workloads, kind);
  section.append(card(i18n2.t(titleKey), [workloadRows(i18n2, workloads)]));
  if (kind === "site") {
    const sites = explainEntry(state2, "sites.aliases");
    if (sites) {
      section.append(card(i18n2.t("sites-config-card"), [provenanceBlock(i18n2, "sites.aliases", sites)]));
    }
  }
  if (kind === "media") {
    const mediaEvents = state2.events.filter((event) => event.media);
    if (mediaEvents.length > 0) {
      const rows = mediaEvents.map((event) => [
        event.media?.session_id ?? "",
        event.media?.kind ?? "",
        event.media?.state ?? "",
        event.media?.bitrate_bps ? i18n2.richNumber(event.media.bitrate_bps) : "\u2014"
      ]);
      section.append(
        card(i18n2.t("media-sessions-card"), [
          table(
            i18n2.t("media-sessions-caption"),
            [
              i18n2.t("media-session"),
              i18n2.t("media-kind"),
              i18n2.t("media-state"),
              i18n2.t("media-bitrate")
            ],
            rows
          )
        ])
      );
    }
  }
  return section;
}
function renderPlugins(ctx) {
  const { i18n: i18n2, state: state2 } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n2, "surface-heading", "plugins-title", "workloads"));
  section.append(
    card(i18n2.t("plugins-title"), [workloadRows(i18n2, workloadsOfKind(state2.workloads, "plugin"))])
  );
  const pluginEvents = state2.events.filter((event) => event.plugin);
  const rows = pluginEvents.map((event) => [
    event.plugin?.plugin_id ?? "",
    event.plugin?.status ?? "",
    event.plugin?.fuel_used === void 0 ? i18n2.t("plugin-accounting-unavailable") : i18n2.t("plugin-fuel", {
      fuel: i18n2.richNumber(event.plugin.fuel_used)
    }),
    event.plugin?.memory_bytes === void 0 ? i18n2.t("plugin-accounting-unavailable") : i18n2.bytes(event.plugin.memory_bytes),
    event.plugin?.disk_bytes === void 0 ? i18n2.t("plugin-accounting-unavailable") : i18n2.bytes(event.plugin.disk_bytes)
  ]);
  const pluginCard = card(i18n2.t("plugins-accounting-card"), [
    el("p", { class: "intro" }, [i18n2.t("plugins-accounting-intro")]),
    rows.length === 0 ? emptyMessage(i18n2, "plugin-accounting-unavailable") : table(
      i18n2.t("plugins-accounting-caption"),
      [
        i18n2.t("workload-id"),
        i18n2.t("workload-state"),
        i18n2.t("plugin-fuel-header"),
        i18n2.t("plugin-memory"),
        i18n2.t("plugin-disk")
      ],
      rows
    )
  ]);
  section.append(pluginCard);
  return section;
}
function provenanceBlock(i18n2, key, entry) {
  const wrapper = el("div", { class: "provenance-entry" });
  wrapper.append(
    definitionList([
      [i18n2.t("settings-key"), key],
      [i18n2.t("settings-value"), entry.value],
      [i18n2.t("settings-provenance"), entry.layers.join(" \u2192 ")]
    ])
  );
  return wrapper;
}
function renderNetwork(ctx) {
  const { i18n: i18n2, state: state2, client: client2 } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n2, "surface-heading", "network-title", "network"));
  const entries = state2.explain?.entries ?? [];
  const networkEntries = entries.filter(
    (entry) => entry.key.startsWith("network.") || entry.key.startsWith("routing.") || entry.key.startsWith("resolver.") || entry.key.startsWith("vpn.")
  );
  const configCard = card(i18n2.t("network-config-card"), [
    networkEntries.length === 0 ? emptyMessage(i18n2, "loading") : table(
      i18n2.t("network-config-caption"),
      [i18n2.t("settings-key"), i18n2.t("settings-value"), i18n2.t("settings-provenance")],
      networkEntries.map((entry) => [
        entry.key,
        entry.value,
        entry.layers.join(" \u2192 ")
      ])
    )
  ]);
  section.append(configCard);
  const killId = "network-kill-switch";
  const kill = el("input", {
    id: killId,
    type: "checkbox",
    name: "kill_switch",
    ariaLabel: i18n2.t("network-kill-switch"),
    data: { helpAnchor: "network" }
  });
  kill.checked = state2.killSwitch;
  kill.addEventListener("change", () => {
    state2.killSwitch = kill.checked;
    state2.draftToml = setTomlKillSwitch(state2.draftToml, state2.killSwitch);
    state2.settingsDraft["vpn.kill_switch"] = kill.checked ? "true" : "false";
    invalidatePlan(state2, "network");
    ctx.setNotice(
      kill.checked ? i18n2.t("network-kill-switch-on") : i18n2.t("network-kill-switch-off")
    );
    ctx.rerender();
  });
  section.append(
    card(i18n2.t("network-kill-switch-card"), [
      el("div", { class: "form-row" }, [
        kill,
        el("label", { class: "field-label", for: killId }, [i18n2.t("network-kill-switch")]),
        helpLink(i18n2, "network-kill-switch", "network")
      ]),
      el("p", { class: "explainer" }, [i18n2.t("network-kill-switch-explainer")])
    ])
  );
  const emergencyConfirmId = "network-emergency-confirm";
  const emergencyConfirm = el("input", {
    id: emergencyConfirmId,
    type: "checkbox",
    name: "confirm_emergency_stop",
    ariaLabel: i18n2.t("network-emergency-confirm")
  });
  const emergencyButton = el(
    "button",
    {
      type: "button",
      id: "network-emergency-stop",
      class: "danger-button",
      ariaLabel: i18n2.t("network-emergency-stop"),
      disabled: true
    },
    [i18n2.t("network-emergency-stop")]
  );
  emergencyConfirm.addEventListener("change", () => {
    emergencyButton.disabled = !emergencyConfirm.checked;
  });
  emergencyButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      if (!emergencyConfirm.checked) throw new Error(i18n2.t("confirm-required"));
      const response = await ctx.client.emergencyStop(
        "operator emergency stop",
        `ui-emergency-${Date.now()}`
      );
      ctx.setNotice(
        response.completed ? i18n2.t("network-emergency-complete") : i18n2.t("network-emergency-incomplete")
      );
    });
  });
  section.append(
    card(i18n2.t("network-emergency-card"), [
      el("div", { class: "form-row" }, [
        emergencyConfirm,
        el("label", { class: "field-label", for: emergencyConfirmId }, [
          i18n2.t("network-emergency-confirm")
        ])
      ]),
      el("div", { class: "action-row" }, [emergencyButton])
    ])
  );
  const textareaId = "network-draft-toml";
  const textarea = el("textarea", {
    id: textareaId,
    name: "desired_toml",
    ariaLabel: i18n2.t("network-plan-diff"),
    ariaRequired: true,
    data: { helpAnchor: "network" }
  });
  textarea.rows = 10;
  textarea.value = state2.draftToml;
  textarea.addEventListener("input", () => {
    state2.draftToml = textarea.value;
    if (state2.planSource === "network") {
      invalidatePlan(state2, "network");
      document.getElementById("network-plan-result")?.remove();
    }
  });
  const planButton = el(
    "button",
    {
      type: "button",
      id: "network-plan-button",
      ariaLabel: i18n2.t("network-plan-button"),
      data: { helpAnchor: "network" }
    },
    [i18n2.t("network-plan-button")]
  );
  planButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      if (!state2.status) throw new Error(i18n2.t("loading"));
      const desired = state2.draftToml;
      const plan = await client2.planConfig(state2.status.generation, desired);
      if (state2.draftToml !== desired) {
        throw new Error(i18n2.t("plan-stale"));
      }
      state2.plan = plan;
      state2.plannedToml = desired;
      state2.planSource = "network";
      ctx.setNotice(i18n2.t("network-plan-ready"));
    });
  });
  const planSection = card(i18n2.t("network-plan-card"), [
    el("label", { class: "field-label", for: textareaId }, [i18n2.t("network-plan-diff")]),
    helpLink(i18n2, "network-plan-diff", "network"),
    textarea,
    el("div", { class: "action-row" }, [
      planButton,
      helpLink(i18n2, "network-plan-button", "network")
    ])
  ]);
  if (state2.plan && state2.planSource === "network") {
    const planBody = renderPlanDetails(ctx, state2.plan, "network-plan-result");
    planBody.append(renderApplyControls(ctx, "network"));
    planSection.append(planBody);
  }
  section.append(planSection);
  if (state2.lastOperation) {
    section.append(
      card(i18n2.t("operation-latest-card"), [
        definitionList([
          [i18n2.t("operation-id"), state2.lastOperation.operation_id],
          [i18n2.t("operation-kind"), state2.lastOperation.kind],
          [i18n2.t("operation-state"), state2.lastOperation.state],
          [
            i18n2.t("operation-progress"),
            i18n2.percent(state2.lastOperation.progress_permille)
          ]
        ])
      ])
    );
  }
  return section;
}
function renderPolicy(ctx) {
  const { i18n: i18n2, state: state2 } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n2, "surface-heading", "policy-title", "policy"));
  section.append(el("p", { class: "intro" }, [i18n2.t("policy-intro")]));
  if (state2.status) {
    section.append(
      card(i18n2.t("policy-suite-card"), [
        definitionList([
          [i18n2.t("crypto-suite-id"), i18n2.richNumber(state2.status.suite_id)],
          [i18n2.t("crypto-suite-state"), state2.status.suite_state]
        ])
      ])
    );
    const provenanceCard = card(i18n2.t("policy-provenance"), []);
    if (state2.status.policy_provenance.length === 0) {
      provenanceCard.append(emptyMessage(i18n2));
    } else {
      for (const entry of state2.status.policy_provenance) {
        provenanceCard.append(provenanceBlock(i18n2, entry.key, entry));
      }
    }
    section.append(provenanceCard);
  } else {
    section.append(emptyMessage(i18n2, "loading"));
  }
  const policyEntries = state2.explain?.entries.filter((entry) => entry.key.startsWith("policy.")) ?? [];
  if (policyEntries.length > 0) {
    section.append(
      card(i18n2.t("policy-config-card"), [
        table(
          i18n2.t("policy-config-caption"),
          [i18n2.t("settings-key"), i18n2.t("settings-value"), i18n2.t("settings-provenance")],
          policyEntries.map((entry) => [entry.key, entry.value, entry.layers.join(" \u2192 ")])
        )
      ])
    );
  }
  return section;
}
function renderResilience(ctx) {
  const { i18n: i18n2, state: state2 } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n2, "surface-heading", "resilience-title", "resilience"));
  section.append(el("p", { class: "intro" }, [i18n2.t("resilience-intro")]));
  const entries = state2.explain?.entries ?? [];
  const resilienceEntries = entries.filter(
    (entry) => entry.key.startsWith("resilience.") || entry.key.startsWith("contact.") || entry.key.startsWith("store_forward.")
  );
  section.append(
    card(i18n2.t("resilience-config-card"), [
      resilienceEntries.length === 0 ? emptyMessage(i18n2, "loading") : table(
        i18n2.t("resilience-config-caption"),
        [i18n2.t("settings-key"), i18n2.t("settings-value"), i18n2.t("settings-provenance")],
        resilienceEntries.map((entry) => [entry.key, entry.value, entry.layers.join(" \u2192 ")])
      )
    ])
  );
  const transferEvents = state2.events.filter((event) => event.transfer);
  const estimates = transferEvents.length > 0 ? table(
    i18n2.t("resilience-delivery-caption"),
    [
      i18n2.t("transfer-id"),
      i18n2.t("transfer-state"),
      i18n2.t("transfer-progress"),
      i18n2.t("resilience-eta")
    ],
    transferEvents.map((event) => {
      const transfer = event.transfer;
      return [
        transfer?.transfer_id ?? "",
        transfer?.state ?? "",
        i18n2.t("network-airtime-ms", {
          value: i18n2.richNumber(transfer?.time_to_complete_ms ?? 0)
        }),
        i18n2.relativeTime(event.timestamp_ms + (transfer?.time_to_complete_ms ?? 0), Date.now())
      ];
    })
  ) : emptyMessage(i18n2, "resilience-no-estimates");
  section.append(card(i18n2.t("resilience-estimates-card"), [estimates]));
  if (state2.status) {
    section.append(
      card(i18n2.t("resilience-contact-card"), [
        definitionList([
          [
            i18n2.t("resilience-contact-window"),
            state2.status.contact_window_active ? i18n2.t("contact-window-active") : i18n2.t("contact-window-closed")
          ],
          [i18n2.t("overview-airtime"), i18n2.percent(state2.status.airtime_utilization_permille)]
        ])
      ])
    );
  }
  return section;
}
function renderDiagnostics(ctx) {
  const { i18n: i18n2, state: state2, client: client2 } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n2, "surface-heading", "diagnostics-title", "diagnostics"));
  section.append(el("p", { class: "intro" }, [i18n2.t("diagnostics-intro")]));
  section.append(renderDiagnosticsSystemCard(ctx));
  section.append(renderRadioCard(ctx));
  section.append(renderDiagnosticsMeshPathsCard(ctx));
  section.append(renderDiagnosticsResourceTransfersCard(ctx));
  section.append(renderDiagnosticsFastPathsCard(ctx));
  section.append(renderDiagnosticsTelemetryConsentCard(ctx));
  section.append(renderDiagnosticsTelemetryIngestCard(ctx));
  section.append(renderDiagnosticsSupportInboxCard(ctx));
  section.append(renderDiagnosticsMetricsCard(ctx));
  section.append(renderDiagnosticsSourcesCard(ctx));
  const logBody = state2.logs.length === 0 ? emptyMessage(i18n2) : table(
    i18n2.t("diagnostics-qlog-caption"),
    [i18n2.t("diagnostics-sequence"), i18n2.t("diagnostics-time"), i18n2.t("diagnostics-level"), i18n2.t("diagnostics-message")],
    state2.logs.map((line) => [
      i18n2.richNumber(line.sequence),
      i18n2.dateTime(line.timestamp_ms),
      line.level,
      line.message
    ])
  );
  section.append(card(i18n2.t("diagnostics-qlog"), [logBody]));
  const budgetRows = [];
  if (state2.status) {
    budgetRows.push([
      i18n2.t("overview-queue"),
      i18n2.richNumber(state2.status.queue_depth),
      i18n2.t("overview-queue")
    ]);
    budgetRows.push([
      i18n2.t("diagnostics-airtime"),
      i18n2.percent(state2.status.airtime_utilization_permille),
      i18n2.t("diagnostics-duty-cycle")
    ]);
  }
  for (const entry of state2.explain?.entries ?? []) {
    if (entry.key.startsWith("resilience.") || entry.key.startsWith("store_forward.") || entry.key.startsWith("airtime.")) {
      budgetRows.push([entry.key, entry.value, entry.layers.join(" \u2192 ")]);
    }
  }
  section.append(
    card(i18n2.t("diagnostics-link-budget"), [
      budgetRows.length === 0 ? emptyMessage(i18n2, "loading") : table(
        i18n2.t("diagnostics-link-budget-caption"),
        [i18n2.t("settings-key"), i18n2.t("settings-value"), i18n2.t("settings-provenance")],
        budgetRows
      )
    ])
  );
  const leakButton = el(
    "button",
    {
      type: "button",
      id: "leak-test-button",
      ariaLabel: i18n2.t("diagnostics-run-leak-test"),
      data: { helpAnchor: "diagnostics" }
    },
    [i18n2.t("diagnostics-run-leak-test")]
  );
  leakButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const report = await ctx.client.leakTest();
      state2.leakTest = report.passed ? "clean" : "leaking";
      state2.leakDetail = report.checks.map((check) => `${check.name}: ${check.detail}`).join("; ");
      ctx.setNotice(
        report.passed ? i18n2.t("diagnostics-leak-clean") : i18n2.t("diagnostics-leak-leaking")
      );
    });
  });
  section.append(
    card(i18n2.t("diagnostics-leak-test"), [
      el("p", {}, [
        state2.leakTest === "clean" ? i18n2.t("diagnostics-leak-clean") : state2.leakTest === "leaking" ? i18n2.t("diagnostics-leak-leaking") : i18n2.t("diagnostics-leak-not-run")
      ]),
      state2.leakDetail ? el("p", { class: "leak-detail" }, [state2.leakDetail]) : null,
      el("div", { class: "action-row" }, [
        leakButton,
        helpLink(i18n2, "diagnostics-run-leak-test", "diagnostics")
      ])
    ])
  );
  section.append(renderSupportBundleCard(ctx));
  const inspect = el(
    "button",
    {
      type: "button",
      id: "doctor-inspect",
      ariaLabel: i18n2.t("diagnostics-doctor-inspect"),
      data: { helpAnchor: "diagnostics" }
    },
    [i18n2.t("diagnostics-doctor-inspect")]
  );
  inspect.addEventListener("click", () => {
    void runAction(ctx, async () => {
      state2.doctor = await client2.doctor(false);
      ctx.setNotice(i18n2.t("diagnostics-doctor-ready"));
    });
  });
  const repairConfirmId = "doctor-repair-confirm";
  const repairConfirm = el("input", {
    id: repairConfirmId,
    type: "checkbox",
    name: "confirm_repair",
    ariaLabel: i18n2.t("diagnostics-confirm-repair")
  });
  const repair = el(
    "button",
    {
      type: "button",
      id: "doctor-repair",
      class: "danger-button",
      ariaLabel: i18n2.t("diagnostics-doctor-repair"),
      disabled: true,
      data: { helpAnchor: "diagnostics" }
    },
    [i18n2.t("diagnostics-doctor-repair")]
  );
  repairConfirm.addEventListener("change", () => {
    repair.disabled = !repairConfirm.checked;
  });
  repair.addEventListener("click", () => {
    void runAction(ctx, async () => {
      if (!repairConfirm.checked) throw new Error(i18n2.t("confirm-required"));
      state2.doctor = await client2.doctor(true);
      ctx.setNotice(i18n2.t("diagnostics-doctor-ready"));
    });
  });
  const doctorBody = state2.doctor ? definitionList([
    [i18n2.t("diagnostics-healthy"), state2.doctor.healthy ? i18n2.t("yes") : i18n2.t("no")],
    [
      i18n2.t("diagnostics-restored"),
      state2.doctor.restored_from_journal ? i18n2.t("yes") : i18n2.t("no")
    ],
    [
      i18n2.t("diagnostics-restored-generation"),
      i18n2.richNumber(state2.doctor.restored_generation)
    ],
    [
      i18n2.t("diagnostics-orphan-routes"),
      state2.doctor.orphan_routes_removed.join(", ") || "\u2014"
    ]
  ]) : el("p", {}, [i18n2.t("diagnostics-doctor-not-run")]);
  section.append(
    card(i18n2.t("diagnostics-doctor"), [
      doctorBody,
      el("div", { class: "action-row" }, [
        inspect,
        helpLink(i18n2, "diagnostics-doctor-inspect", "diagnostics")
      ]),
      el("div", { class: "form-row" }, [
        repairConfirm,
        el("label", { class: "field-label", for: repairConfirmId }, [i18n2.t("diagnostics-confirm-repair")])
      ]),
      el("div", { class: "action-row" }, [
        repair,
        helpLink(i18n2, "diagnostics-doctor-repair", "diagnostics")
      ])
    ])
  );
  section.append(renderUpdateCard(ctx));
  return section;
}
function renderRadioCard(ctx) {
  const { i18n: i18n2, state: state2 } = ctx;
  const snapshot = state2.diagnostics;
  const children = [];
  if (!snapshot) {
    children.push(emptyMessage(i18n2, "loading"));
  } else {
    const radio = snapshot.subsystems.find((subsystem) => subsystem.name === "radio");
    if (radio) {
      children.push(
        definitionList([
          [i18n2.t("settings-key"), radio.status],
          [i18n2.t("settings-value"), radio.detail]
        ])
      );
    } else {
      children.push(emptyMessage(i18n2));
    }
    const entries = (state2.explain?.entries ?? []).filter((entry) => entry.key.startsWith("radio."));
    if (entries.length > 0) {
      children.push(
        table(
          i18n2.t("radio-card-caption"),
          [i18n2.t("settings-key"), i18n2.t("settings-value"), i18n2.t("settings-provenance")],
          entries.map((entry) => [entry.key, entry.value, entry.layers.join(" \u2192 ")])
        )
      );
    }
  }
  return card(i18n2.t("radio-card"), children);
}
function renderDiagnosticsSystemCard(ctx) {
  const { i18n: i18n2, state: state2 } = ctx;
  const snapshot = state2.diagnostics;
  const children = [];
  if (!snapshot) {
    children.push(emptyMessage(i18n2, "loading"));
  } else {
    if (snapshot.service) {
      const service = snapshot.service;
      children.push(
        el("h3", {}, [i18n2.t("diagnostics-service")]),
        definitionList([
          [i18n2.t("settings-key"), `${service.name} ${service.version}`],
          [i18n2.t("overview-role"), service.role],
          [i18n2.t("diagnostics-process"), `${i18n2.richNumber(service.pid)} \xB7 ${service.target}`],
          [i18n2.t("diagnostics-state-dir"), service.state_dir || "\u2014"],
          [i18n2.t("overview-generation"), i18n2.richNumber(snapshot.config_generation)],
          [i18n2.t("diagnostics-workloads-count"), i18n2.richNumber(snapshot.workload_count)],
          [i18n2.t("diagnostics-subscribers"), i18n2.richNumber(snapshot.subscriber_count)],
          [i18n2.t("diagnostics-telemetry"), service.telemetry_mode],
          [
            i18n2.t("diagnostics-qlog-counters"),
            `${i18n2.richNumber(snapshot.qlog_retained_records)} / ${i18n2.bytes(snapshot.qlog_retained_bytes)} \xB7 anomalies ${i18n2.richNumber(snapshot.qlog_anomaly_records)}`
          ]
        ])
      );
    }
    if (snapshot.update) {
      const update = snapshot.update;
      children.push(
        el("h3", {}, [i18n2.t("diagnostics-update")]),
        definitionList([
          [i18n2.t("diagnostics-update-channel"), update.allowed_channel || "\u2014"],
          [i18n2.t("diagnostics-update-slot"), update.active_slot || "\u2014"],
          [i18n2.t("diagnostics-update-release-id"), update.active_release_id || "\u2014"],
          [i18n2.t("diagnostics-update-stored-counter"), i18n2.richNumber(update.stored_counter)],
          [i18n2.t("diagnostics-update-source"), update.source_configured ? i18n2.t("yes") : i18n2.t("no")]
        ])
      );
    }
    children.push(
      el("h3", {}, [i18n2.t("diagnostics-subsystems")]),
      snapshot.subsystems.length === 0 ? emptyMessage(i18n2, "diagnostics-none") : table(
        i18n2.t("diagnostics-subsystems"),
        [i18n2.t("diagnostics-subsystem"), i18n2.t("diagnostics-status"), i18n2.t("diagnostics-detail")],
        snapshot.subsystems.map((subsystem) => [subsystem.name, subsystem.status, subsystem.detail])
      )
    );
  }
  return card(i18n2.t("diagnostics-system"), children);
}
function renderDiagnosticsFastPathsCard(ctx) {
  const { i18n: i18n2, state: state2 } = ctx;
  const sessions = state2.diagnostics?.fast_path_sessions ?? [];
  if (sessions.length === 0) {
    return card(i18n2.t("diagnostics-fastpath-sessions"), [emptyMessage(i18n2, "diagnostics-none")]);
  }
  return card(i18n2.t("diagnostics-fastpath-sessions"), [
    table(
      i18n2.t("diagnostics-fastpath-caption"),
      [
        i18n2.t("diagnostics-fastpath-session"),
        i18n2.t("diagnostics-fastpath-path"),
        i18n2.t("diagnostics-fastpath-remote"),
        i18n2.t("diagnostics-fastpath-tun"),
        i18n2.t("diagnostics-fastpath-datagrams")
      ],
      sessions.map((session) => [
        session.session_id,
        session.path,
        session.remote,
        session.tun_attached ? `${i18n2.t("yes")} (${session.tun_mtu})` : i18n2.t("no"),
        `${session.datagrams_to_quic}/${session.datagrams_from_quic}`
      ])
    )
  ]);
}
function renderDiagnosticsMeshPathsCard(ctx) {
  const { i18n: i18n2, state: state2 } = ctx;
  const paths = state2.diagnostics?.mesh_paths ?? [];
  if (paths.length === 0) {
    return card(i18n2.t("diagnostics-mesh-paths"), [emptyMessage(i18n2, "diagnostics-none")]);
  }
  return card(i18n2.t("diagnostics-mesh-paths"), [
    table(
      i18n2.t("diagnostics-mesh-paths-caption"),
      [
        i18n2.t("diagnostics-mesh-destination"),
        i18n2.t("diagnostics-mesh-next-hop"),
        i18n2.t("diagnostics-mesh-interface"),
        i18n2.t("diagnostics-mesh-hops"),
        i18n2.t("diagnostics-mesh-expires")
      ],
      paths.map((path) => [
        path.destination,
        path.next_hop,
        String(path.interface_id),
        String(path.hops),
        String(path.expires_at_ms)
      ])
    )
  ]);
}
function renderDiagnosticsResourceTransfersCard(ctx) {
  const { i18n: i18n2, state: state2 } = ctx;
  const transfers = state2.diagnostics?.resource_transfers ?? [];
  if (transfers.length === 0) {
    return card(i18n2.t("diagnostics-resource-transfers"), [emptyMessage(i18n2, "diagnostics-none")]);
  }
  return card(i18n2.t("diagnostics-resource-transfers"), [
    table(
      i18n2.t("diagnostics-resource-transfers-caption"),
      [
        i18n2.t("diagnostics-resource-id"),
        i18n2.t("diagnostics-resource-direction"),
        i18n2.t("diagnostics-resource-state"),
        i18n2.t("diagnostics-resource-progress"),
        i18n2.t("diagnostics-resource-bytes")
      ],
      transfers.map((transfer) => [
        transfer.resource_id,
        transfer.direction,
        transfer.state,
        `${transfer.chunks_received}/${transfer.chunks_total}`,
        `${transfer.bytes_received}/${transfer.total_bytes}`
      ])
    )
  ]);
}
function renderDiagnosticsTelemetryConsentCard(ctx) {
  const { i18n: i18n2, state: state2, client: client2 } = ctx;
  const consent = state2.diagnostics?.telemetry_consent;
  const defaultDraft = {
    privateExport: consent?.private_export ?? false,
    publicPublish: consent?.public_publish ?? false,
    publicFields: (consent?.public_fields ?? []).join(","),
    expiresAtMs: String(consent?.expires_at_ms ?? 0),
    authorizationExpiresAtMs: String(consent?.expires_at_ms ?? 0),
    ownerStepUp: false
  };
  const draft = state2.telemetryDraft ?? defaultDraft;
  const updateDraft = (patch) => {
    state2.telemetryDraft = { ...state2.telemetryDraft ?? draft, ...patch };
  };
  const privateId = "telemetry-private-export";
  const privateCheckbox = el("input", {
    id: privateId,
    type: "checkbox",
    name: "telemetry_private_export",
    ariaLabel: i18n2.t("diagnostics-telemetry-enable-private")
  });
  privateCheckbox.checked = draft.privateExport;
  privateCheckbox.addEventListener("change", () => {
    updateDraft({ privateExport: privateCheckbox.checked });
  });
  const publicId = "telemetry-public-publish";
  const publicCheckbox = el("input", {
    id: publicId,
    type: "checkbox",
    name: "telemetry_public_publish",
    ariaLabel: i18n2.t("diagnostics-telemetry-enable-public")
  });
  publicCheckbox.checked = draft.publicPublish;
  publicCheckbox.addEventListener("change", () => {
    updateDraft({ publicPublish: publicCheckbox.checked });
  });
  const fieldsInput = el("input", {
    id: "telemetry-public-fields",
    type: "text",
    name: "telemetry_public_fields",
    ariaLabel: i18n2.t("diagnostics-telemetry-fields-input")
  });
  fieldsInput.value = draft.publicFields;
  fieldsInput.addEventListener("input", () => {
    updateDraft({ publicFields: fieldsInput.value });
  });
  const expiresInput = el("input", {
    id: "telemetry-expires-at",
    type: "number",
    name: "telemetry_expires_at_ms",
    ariaLabel: i18n2.t("diagnostics-telemetry-expires-at")
  });
  expiresInput.value = draft.expiresAtMs;
  expiresInput.addEventListener("input", () => {
    updateDraft({ expiresAtMs: expiresInput.value });
  });
  const authorizationExpiresInput = el("input", {
    id: "telemetry-authorization-expires-at",
    type: "number",
    name: "telemetry_authorization_expires_at_ms",
    ariaLabel: i18n2.t("diagnostics-telemetry-authorization-expires")
  });
  authorizationExpiresInput.value = draft.authorizationExpiresAtMs;
  authorizationExpiresInput.addEventListener("input", () => {
    updateDraft({ authorizationExpiresAtMs: authorizationExpiresInput.value });
  });
  const stepUpId = "telemetry-owner-step-up";
  const stepUp = el("input", {
    id: stepUpId,
    type: "checkbox",
    name: "telemetry_owner_step_up",
    ariaLabel: i18n2.t("diagnostics-telemetry-step-up")
  });
  stepUp.checked = draft.ownerStepUp;
  const grantButton = el(
    "button",
    {
      type: "button",
      id: "telemetry-consent-grant",
      ariaLabel: i18n2.t("diagnostics-telemetry-grant"),
      disabled: !draft.ownerStepUp
    },
    [i18n2.t("diagnostics-telemetry-grant")]
  );
  stepUp.addEventListener("change", () => {
    updateDraft({ ownerStepUp: stepUp.checked });
    grantButton.disabled = !stepUp.checked;
  });
  const revokeButton = el(
    "button",
    {
      type: "button",
      id: "telemetry-consent-revoke",
      class: "danger-button",
      ariaLabel: i18n2.t("diagnostics-telemetry-revoke")
    },
    [i18n2.t("diagnostics-telemetry-revoke")]
  );
  grantButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const current = state2.telemetryDraft ?? draft;
      if (!current.ownerStepUp) throw new Error(i18n2.t("diagnostics-telemetry-step-up-required"));
      const expiresAtMs = Number.parseInt(current.expiresAtMs, 10);
      const authorizationExpiresAtMs = Number.parseInt(current.authorizationExpiresAtMs, 10);
      if (!Number.isFinite(expiresAtMs) || !Number.isFinite(authorizationExpiresAtMs)) {
        throw new Error(i18n2.t("diagnostics-telemetry-expires-at"));
      }
      const fields = current.publicFields.split(",").map((field) => field.trim()).filter((field) => field.length > 0);
      const updated = await client2.grantTelemetryConsent(
        current.privateExport,
        current.publicPublish,
        fields,
        expiresAtMs,
        current.ownerStepUp,
        authorizationExpiresAtMs
      );
      state2.diagnostics = state2.diagnostics ? { ...state2.diagnostics, telemetry_consent: updated } : state2.diagnostics;
      state2.telemetryDraft = { ...current, ownerStepUp: false };
      ctx.setNotice(i18n2.t("diagnostics-telemetry-granted"));
    });
  });
  revokeButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const updated = await client2.revokeTelemetryConsent();
      state2.diagnostics = state2.diagnostics ? { ...state2.diagnostics, telemetry_consent: updated } : state2.diagnostics;
      if (state2.telemetryDraft) {
        state2.telemetryDraft = { ...state2.telemetryDraft, ownerStepUp: false };
      }
      ctx.setNotice(i18n2.t("diagnostics-telemetry-revoked"));
    });
  });
  return card(i18n2.t("diagnostics-telemetry-consent"), [
    definitionList([
      [i18n2.t("diagnostics-telemetry-active"), consent?.active ? i18n2.t("yes") : i18n2.t("no")],
      [i18n2.t("diagnostics-telemetry-private"), consent?.private_export ? i18n2.t("yes") : i18n2.t("no")],
      [i18n2.t("diagnostics-telemetry-public"), consent?.public_publish ? i18n2.t("yes") : i18n2.t("no")],
      [i18n2.t("diagnostics-telemetry-fields"), consent?.public_fields.join(", ") || "\u2014"],
      [i18n2.t("diagnostics-telemetry-expires"), String(consent?.expires_at_ms ?? 0)],
      [i18n2.t("diagnostics-telemetry-digest"), consent?.digest_hex || "\u2014"]
    ]),
    el("h3", {}, [i18n2.t("diagnostics-telemetry-grant")]),
    el("div", { class: "form-row" }, [
      el("div", { class: "form-row" }, [
        privateCheckbox,
        el("label", { class: "field-label", for: privateId }, [
          i18n2.t("diagnostics-telemetry-enable-private")
        ])
      ]),
      el("div", { class: "form-row" }, [
        publicCheckbox,
        el("label", { class: "field-label", for: publicId }, [
          i18n2.t("diagnostics-telemetry-enable-public")
        ])
      ])
    ]),
    el("div", { class: "form-row" }, [
      fieldsInput,
      expiresInput,
      authorizationExpiresInput
    ]),
    el("div", { class: "form-row" }, [
      stepUp,
      el("label", { class: "field-label", for: stepUpId }, [
        i18n2.t("diagnostics-telemetry-step-up")
      ]),
      grantButton,
      revokeButton
    ])
  ]);
}
function renderDiagnosticsTelemetryIngestCard(ctx) {
  const { i18n: i18n2, state: state2 } = ctx;
  const ingest = state2.diagnostics?.telemetry_ingest;
  if (!ingest) {
    return card(i18n2.t("diagnostics-telemetry-ingest"), [emptyMessage(i18n2, "diagnostics-none")]);
  }
  return card(i18n2.t("diagnostics-telemetry-ingest"), [
    definitionList([
      [i18n2.t("diagnostics-telemetry-ingest-running"), ingest.running ? i18n2.t("yes") : i18n2.t("no")],
      [i18n2.t("diagnostics-telemetry-ingest-listen"), ingest.listen],
      [i18n2.t("diagnostics-telemetry-ingest-window"), String(ingest.window_ms)],
      [i18n2.t("diagnostics-telemetry-ingest-threshold"), String(ingest.threshold)],
      [i18n2.t("diagnostics-telemetry-ingest-requests"), String(ingest.requests)],
      [i18n2.t("diagnostics-telemetry-ingest-accepted"), String(ingest.accepted)],
      [i18n2.t("diagnostics-telemetry-ingest-rejected"), String(ingest.rejected)]
    ])
  ]);
}
function renderDiagnosticsSupportInboxCard(ctx) {
  const { i18n: i18n2, state: state2, client: client2 } = ctx;
  const inbox = state2.diagnostics?.support_inbox;
  if (!inbox) {
    return card(i18n2.t("diagnostics-support-inbox"), [emptyMessage(i18n2, "diagnostics-none")]);
  }
  const defaultDraft = {
    inviteRecipient: "",
    inviteCode: "123456",
    inviteTtlHours: "24",
    readerId: "",
    readerScopes: "list,read",
    readerTtlHours: "24",
    bundleId: ""
  };
  const draft = state2.supportInboxDraft ?? defaultDraft;
  const updateDraft = (patch) => {
    state2.supportInboxDraft = { ...state2.supportInboxDraft ?? draft, ...patch };
  };
  const recipientInput = el("input", {
    id: "support-invite-recipient",
    type: "text",
    name: "support_invite_recipient",
    ariaLabel: i18n2.t("diagnostics-support-recipient")
  });
  recipientInput.value = draft.inviteRecipient;
  recipientInput.addEventListener("input", () => {
    updateDraft({ inviteRecipient: recipientInput.value });
  });
  const codeInput = el("input", {
    id: "support-invite-code",
    type: "number",
    name: "support_invite_code",
    ariaLabel: i18n2.t("diagnostics-support-code")
  });
  codeInput.value = draft.inviteCode;
  codeInput.addEventListener("input", () => {
    updateDraft({ inviteCode: codeInput.value });
  });
  const inviteTtlInput = el("input", {
    id: "support-invite-ttl",
    type: "number",
    name: "support_invite_ttl_hours",
    ariaLabel: i18n2.t("diagnostics-support-ttl-hours")
  });
  inviteTtlInput.value = draft.inviteTtlHours;
  inviteTtlInput.addEventListener("input", () => {
    updateDraft({ inviteTtlHours: inviteTtlInput.value });
  });
  const inviteButton = el(
    "button",
    { type: "button", id: "support-invite-create", ariaLabel: i18n2.t("diagnostics-support-invite-create") },
    [i18n2.t("diagnostics-support-invite-create")]
  );
  inviteButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const current = state2.supportInboxDraft ?? draft;
      const recipient = current.inviteRecipient.trim();
      if (!recipient) throw new Error(i18n2.t("diagnostics-support-recipient"));
      const code = Number.parseInt(current.inviteCode, 10) || 0;
      const hours = Math.max(1, Number.parseInt(current.inviteTtlHours, 10) || 1);
      const created = await client2.createSupportInvite(recipient, code, hours * 3600);
      if (created.inbox) state2.diagnostics = state2.diagnostics ? { ...state2.diagnostics, support_inbox: created.inbox } : state2.diagnostics;
      ctx.setNotice(`${i18n2.t("diagnostics-support-invite-created")}: ${created.id}`);
    });
  });
  const readerInput = el("input", {
    id: "support-reader-id",
    type: "text",
    name: "support_reader_id",
    ariaLabel: i18n2.t("diagnostics-support-reader-id")
  });
  readerInput.value = draft.readerId;
  readerInput.addEventListener("input", () => {
    updateDraft({ readerId: readerInput.value });
  });
  const scopesInput = el("input", {
    id: "support-reader-scopes",
    type: "text",
    name: "support_reader_scopes",
    ariaLabel: i18n2.t("diagnostics-support-reader-scopes")
  });
  scopesInput.value = draft.readerScopes;
  scopesInput.addEventListener("input", () => {
    updateDraft({ readerScopes: scopesInput.value });
  });
  const readerTtlInput = el("input", {
    id: "support-reader-ttl",
    type: "number",
    name: "support_reader_ttl_hours",
    ariaLabel: i18n2.t("diagnostics-support-ttl-hours")
  });
  readerTtlInput.value = draft.readerTtlHours;
  readerTtlInput.addEventListener("input", () => {
    updateDraft({ readerTtlHours: readerTtlInput.value });
  });
  const authorizeButton = el(
    "button",
    { type: "button", id: "support-reader-authorize", ariaLabel: i18n2.t("diagnostics-support-reader-authorize") },
    [i18n2.t("diagnostics-support-reader-authorize")]
  );
  const revokeButton = el(
    "button",
    { type: "button", id: "support-reader-revoke", class: "danger-button", ariaLabel: i18n2.t("diagnostics-support-reader-revoke") },
    [i18n2.t("diagnostics-support-reader-revoke")]
  );
  authorizeButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const current = state2.supportInboxDraft ?? draft;
      const reader = current.readerId.trim();
      if (!reader) throw new Error(i18n2.t("diagnostics-support-reader-id"));
      const scopes = current.readerScopes.split(",").map((scope) => scope.trim()).filter((scope) => scope.length > 0);
      const hours = Math.max(1, Number.parseInt(current.readerTtlHours, 10) || 1);
      const authorized = await client2.authorizeSupportReader(reader, scopes, hours * 3600);
      if (authorized.inbox) state2.diagnostics = state2.diagnostics ? { ...state2.diagnostics, support_inbox: authorized.inbox } : state2.diagnostics;
      ctx.setNotice(`${i18n2.t("diagnostics-support-reader-authorized")}: ${authorized.id}`);
    });
  });
  revokeButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const current = state2.supportInboxDraft ?? draft;
      const reader = current.readerId.trim();
      if (!reader) throw new Error(i18n2.t("diagnostics-support-reader-id"));
      const revoked = await client2.revokeSupportReader(reader);
      if (revoked.inbox) state2.diagnostics = state2.diagnostics ? { ...state2.diagnostics, support_inbox: revoked.inbox } : state2.diagnostics;
      ctx.setNotice(`${i18n2.t("diagnostics-support-reader-revoked")}: ${revoked.id}`);
    });
  });
  const bundleInput = el("input", {
    id: "support-bundle-id",
    type: "text",
    name: "support_bundle_id",
    ariaLabel: i18n2.t("diagnostics-support-bundle-id")
  });
  bundleInput.value = draft.bundleId;
  bundleInput.addEventListener("input", () => {
    updateDraft({ bundleId: bundleInput.value });
  });
  const listBundlesButton = el(
    "button",
    { type: "button", id: "support-bundle-list", ariaLabel: i18n2.t("diagnostics-support-bundle-list") },
    [i18n2.t("diagnostics-support-bundle-list")]
  );
  const readBundleButton = el(
    "button",
    { type: "button", id: "support-bundle-read", ariaLabel: i18n2.t("diagnostics-support-bundle-read") },
    [i18n2.t("diagnostics-support-bundle-read")]
  );
  listBundlesButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const current = state2.supportInboxDraft ?? draft;
      const reader = current.readerId.trim();
      if (!reader) throw new Error(i18n2.t("diagnostics-support-reader-id"));
      const response = await client2.listSupportBundles(reader);
      state2.supportBundles = response.bundles;
      ctx.setNotice(`${i18n2.t("diagnostics-support-bundle-list")}: ${response.bundles.length}`);
    });
  });
  readBundleButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const current = state2.supportInboxDraft ?? draft;
      const reader = current.readerId.trim();
      const bundle = current.bundleId.trim();
      if (!reader) throw new Error(i18n2.t("diagnostics-support-reader-id"));
      if (!bundle) throw new Error(i18n2.t("diagnostics-support-bundle-id"));
      state2.supportAgentBundle = await client2.readSupportBundleAsAgent(reader, bundle);
      ctx.setNotice(i18n2.t("diagnostics-support-bundle-read"));
    });
  });
  const bundleChildren = [
    definitionList([
      [i18n2.t("diagnostics-support-inbox-id"), inbox.inbox_id],
      [i18n2.t("diagnostics-support-pending"), String(inbox.pending_bundles)],
      [i18n2.t("diagnostics-support-invites"), String(inbox.active_invites)],
      [i18n2.t("diagnostics-support-readers"), String(inbox.authorized_readers)]
    ]),
    el("h3", {}, [i18n2.t("diagnostics-support-invite-create")]),
    el("div", { class: "form-row" }, [recipientInput, codeInput, inviteTtlInput, inviteButton]),
    el("h3", {}, [i18n2.t("diagnostics-support-reader-authorize")]),
    el("div", { class: "form-row" }, [readerInput, scopesInput, readerTtlInput, authorizeButton, revokeButton]),
    el("h3", {}, [i18n2.t("diagnostics-support-bundle-list")]),
    el("div", { class: "form-row" }, [bundleInput, listBundlesButton, readBundleButton])
  ];
  if (state2.supportBundles.length > 0) {
    bundleChildren.push(
      table(
        i18n2.t("diagnostics-support-bundle-list"),
        [
          i18n2.t("diagnostics-support-bundle-id"),
          i18n2.t("diagnostics-support-bundle-sender"),
          i18n2.t("diagnostics-support-bundle-size"),
          i18n2.t("diagnostics-support-bundle-read-state")
        ],
        state2.supportBundles.map((bundle) => [
          bundle.bundle_id,
          bundle.sender,
          String(bundle.package_size),
          bundle.read ? i18n2.t("yes") : i18n2.t("no")
        ])
      )
    );
  }
  if (state2.supportAgentBundle) {
    const envelope = state2.supportAgentBundle;
    bundleChildren.push(
      el("div", { class: "plan-result", id: "support-agent-bundle" }, [
        el("h3", {}, [i18n2.t("diagnostics-support-bundle-envelope")]),
        definitionList([
          [i18n2.t("diagnostics-support-bundle-id"), envelope.bundle_id],
          [i18n2.t("diagnostics-support-bundle-digest"), envelope.package_digest_hex],
          [i18n2.t("diagnostics-support-bundle-untrusted"), envelope.content_untrusted ? i18n2.t("yes") : i18n2.t("no")],
          [i18n2.t("diagnostics-support-bundle-tools"), envelope.tool_calls_allowed ? i18n2.t("yes") : i18n2.t("no")],
          [i18n2.t("diagnostics-support-bundle-respond"), envelope.respond_allowed ? i18n2.t("yes") : i18n2.t("no")],
          [i18n2.t("diagnostics-support-bundle-notice"), envelope.notice]
        ])
      ])
    );
  }
  return card(i18n2.t("diagnostics-support-inbox"), bundleChildren);
}
function renderDiagnosticsMetricsCard(ctx) {
  const { i18n: i18n2, state: state2 } = ctx;
  const metrics = state2.diagnostics?.metrics ?? [];
  if (metrics.length === 0) {
    return card(i18n2.t("diagnostics-metrics"), [emptyMessage(i18n2, "diagnostics-none")]);
  }
  return card(i18n2.t("diagnostics-metrics"), [
    table(
      i18n2.t("diagnostics-metrics-caption"),
      [
        i18n2.t("diagnostics-metric"),
        i18n2.t("diagnostics-labels"),
        i18n2.t("settings-kind"),
        i18n2.t("settings-value")
      ],
      metrics.map((metric) => [
        metric.name,
        metric.labels.map((label) => `${label.key}=${label.value}`).join(", ") || "\u2014",
        metric.kind,
        metric.value
      ])
    )
  ]);
}
function renderDiagnosticsSourcesCard(ctx) {
  const { i18n: i18n2, state: state2 } = ctx;
  const children = [
    el("p", { class: "explainer" }, [i18n2.t("diagnostics-sources-intro")])
  ];
  if (state2.shellDiagnostics) {
    const shell = state2.shellDiagnostics;
    children.push(
      el("h3", {}, [i18n2.t("diagnostics-shell")]),
      definitionList([
        [i18n2.t("settings-key"), `${shell.name} ${shell.version}`],
        [i18n2.t("diagnostics-process"), shell.target],
        [i18n2.t("overview-role"), shell.role],
        [i18n2.t("diagnostics-state-dir"), shell.state_dir],
        [i18n2.t("diagnostics-session-file"), shell.session_file],
        [i18n2.t("diagnostics-probes-count"), i18n2.richNumber(shell.diagnostic_probe_count)]
      ])
    );
  }
  children.push(el("h3", {}, [i18n2.t("diagnostics-probes")]));
  if (state2.diagnosticProbes.length === 0) {
    children.push(el("p", { class: "empty" }, [i18n2.t("diagnostics-no-probes")]));
  } else {
    children.push(
      table(
        i18n2.t("diagnostics-probes"),
        [
          i18n2.t("diagnostics-probe"),
          i18n2.t("diagnostics-status"),
          i18n2.t("diagnostics-detail")
        ],
        state2.diagnosticProbes.map((probe) => [
          probe.name,
          probe.ok ? `${i18n2.t("yes")} (${i18n2.richNumber(probe.status)})` : probe.error || `${i18n2.t("no")} (${i18n2.richNumber(probe.status)})`,
          probe.payload.slice(0, 160) || probe.url
        ])
      )
    );
  }
  return card(i18n2.t("diagnostics-sources"), children);
}
function renderSupportBundleCard(ctx) {
  const { i18n: i18n2, state: state2, client: client2 } = ctx;
  const reviewId = "support-bundle-reviewed";
  const review = el("input", {
    id: reviewId,
    type: "checkbox",
    name: "support_bundle_reviewed",
    ariaLabel: i18n2.t("diagnostics-review-bundle")
  });
  review.checked = state2.supportBundleReviewed;
  const reviewerId = "support-bundle-reviewer";
  const reviewerInput = el("input", {
    id: reviewerId,
    type: "text",
    name: "support_bundle_reviewer",
    ariaLabel: i18n2.t("diagnostics-support-reviewer")
  });
  reviewerInput.value = state2.supportReviewer;
  const prepareButton = el(
    "button",
    {
      type: "button",
      id: "support-bundle-prepare",
      ariaLabel: i18n2.t("diagnostics-support-prepare"),
      data: { helpAnchor: "diagnostics" }
    },
    [i18n2.t("diagnostics-support-prepare")]
  );
  const writeButton = el(
    "button",
    {
      type: "button",
      id: "support-bundle-write",
      class: "danger-button",
      ariaLabel: i18n2.t("diagnostics-support-write"),
      disabled: true,
      data: { helpAnchor: "diagnostics" }
    },
    [i18n2.t("diagnostics-support-write")]
  );
  const refreshWriteDisabled = () => {
    writeButton.disabled = !(state2.supportPreview && review.checked && reviewerInput.value.trim().length > 0);
  };
  review.addEventListener("change", () => {
    state2.supportBundleReviewed = review.checked;
    refreshWriteDisabled();
  });
  reviewerInput.addEventListener("input", () => {
    state2.supportReviewer = reviewerInput.value;
    refreshWriteDisabled();
  });
  prepareButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const preview = await client2.prepareSupportBundle();
      state2.supportPreview = preview;
      state2.supportWrite = null;
      state2.supportBundleReviewed = false;
      ctx.setNotice(i18n2.t("diagnostics-support-preview-ready"));
    });
  });
  writeButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      if (!state2.supportPreview) throw new Error(i18n2.t("diagnostics-support-preview-required"));
      if (!review.checked) throw new Error(i18n2.t("confirm-required"));
      const reviewer = reviewerInput.value.trim();
      if (!reviewer) throw new Error(i18n2.t("diagnostics-support-reviewer-required"));
      const written = await client2.writeSupportBundle(
        reviewer,
        state2.supportPreview.digest_hex,
        `ui-support-bundle-${state2.supportPreview.digest_hex}`
      );
      state2.supportWrite = written;
      state2.supportReviewer = reviewer;
      ctx.setNotice(i18n2.t("diagnostics-support-written-ready"));
    });
  });
  refreshWriteDisabled();
  const children = [
    el("p", { class: "explainer" }, [i18n2.t("diagnostics-redacted")]),
    el("div", { class: "action-row" }, [
      prepareButton,
      helpLink(i18n2, "diagnostics-support-prepare", "diagnostics")
    ])
  ];
  if (state2.supportPreview) {
    const preview = state2.supportPreview;
    const redactionCount = preview.redactions?.total_occurrences ?? 0;
    children.push(
      el("div", { class: "plan-result", id: "support-bundle-preview" }, [
        el("h3", {}, [i18n2.t("diagnostics-support-preview")]),
        definitionList([
          [i18n2.t("diagnostics-support-digest"), preview.digest_hex],
          [i18n2.t("diagnostics-support-artifacts"), preview.artifact_names.join(", ")],
          [i18n2.t("diagnostics-support-redactions"), i18n2.richNumber(redactionCount)],
          [i18n2.t("diagnostics-support-ready"), preview.ready_for_approval ? i18n2.t("yes") : i18n2.t("no")]
        ])
      ])
    );
  }
  children.push(
    el("div", { class: "form-row" }, [
      el("label", { class: "field-label", for: reviewerId }, [i18n2.t("diagnostics-support-reviewer")]),
      reviewerInput,
      helpLink(i18n2, "diagnostics-support-reviewer", "diagnostics")
    ]),
    el("div", { class: "form-row" }, [
      review,
      el("label", { class: "field-label", for: reviewId }, [i18n2.t("diagnostics-review-bundle")]),
      helpLink(i18n2, "diagnostics-review-bundle", "diagnostics")
    ]),
    el("div", { class: "action-row" }, [
      writeButton,
      helpLink(i18n2, "diagnostics-support-write", "diagnostics")
    ])
  );
  if (state2.supportWrite) {
    const written = state2.supportWrite;
    children.push(
      el("div", { class: "plan-result", id: "support-bundle-written" }, [
        el("h3", {}, [i18n2.t("diagnostics-support-written")]),
        definitionList([
          [i18n2.t("diagnostics-support-output"), written.output_dir],
          [i18n2.t("diagnostics-support-manifest"), written.manifest_path],
          [i18n2.t("diagnostics-support-digest"), written.digest_hex],
          [i18n2.t("diagnostics-support-reviewer"), written.reviewer]
        ])
      ])
    );
  }
  return card(i18n2.t("diagnostics-support-bundle"), children);
}
function renderUpdateCard(ctx) {
  const { i18n: i18n2, state: state2, client: client2 } = ctx;
  const manifestId = "update-manifest-json";
  const manifestInput = el("textarea", {
    id: manifestId,
    name: "signed_manifest_json",
    ariaLabel: i18n2.t("diagnostics-update-manifest"),
    ariaRequired: true,
    data: { helpAnchor: "diagnostics" }
  });
  manifestInput.rows = 8;
  manifestInput.value = state2.updateManifest;
  const manifestUrlId = "update-manifest-url";
  const manifestUrlInput = el("input", {
    id: manifestUrlId,
    type: "text",
    name: "manifest_url",
    ariaLabel: i18n2.t("diagnostics-update-manifest-url"),
    data: { helpAnchor: "diagnostics" }
  });
  manifestUrlInput.value = state2.updateManifestUrl;
  const artifactId = "update-artifact-path";
  const artifactInput = el("input", {
    id: artifactId,
    type: "text",
    name: "artifact_path",
    ariaLabel: i18n2.t("diagnostics-update-artifact"),
    data: { helpAnchor: "diagnostics" }
  });
  artifactInput.value = state2.updateArtifactPath;
  const artifactUrlId = "update-artifact-url";
  const artifactUrlInput = el("input", {
    id: artifactUrlId,
    type: "text",
    name: "artifact_url",
    ariaLabel: i18n2.t("diagnostics-update-artifact-url"),
    data: { helpAnchor: "diagnostics" }
  });
  artifactUrlInput.value = state2.updateArtifactUrl;
  const currentManifestSource = () => {
    const json = manifestInput.value.trim();
    const url = manifestUrlInput.value.trim();
    return `json:${json}
url:${url}`;
  };
  const confirmId = "update-confirm-apply";
  const confirm = el("input", {
    id: confirmId,
    type: "checkbox",
    name: "confirm_update",
    ariaLabel: i18n2.t("diagnostics-update-confirm")
  });
  const applyButton = el(
    "button",
    {
      type: "button",
      id: "update-apply-button",
      class: "danger-button",
      ariaLabel: i18n2.t("diagnostics-update-apply-button"),
      disabled: true,
      data: { helpAnchor: "diagnostics" }
    },
    [i18n2.t("diagnostics-update-apply-button")]
  );
  const refreshApplyDisabled = () => {
    applyButton.disabled = !(confirm.checked && state2.updatePlan && currentManifestSource() === state2.updatePlannedManifest);
  };
  const invalidatePlanIfChanged = () => {
    if (state2.updatePlan && currentManifestSource() !== state2.updatePlannedManifest) {
      state2.updatePlan = null;
      const stalePlan = document.getElementById("update-plan-result");
      stalePlan?.remove();
    }
    refreshApplyDisabled();
  };
  manifestInput.addEventListener("input", () => {
    state2.updateManifest = manifestInput.value;
    invalidatePlanIfChanged();
  });
  manifestUrlInput.addEventListener("input", () => {
    state2.updateManifestUrl = manifestUrlInput.value;
    invalidatePlanIfChanged();
  });
  artifactInput.addEventListener("input", () => {
    state2.updateArtifactPath = artifactInput.value;
  });
  artifactUrlInput.addEventListener("input", () => {
    state2.updateArtifactUrl = artifactUrlInput.value;
  });
  confirm.addEventListener("change", refreshApplyDisabled);
  const planButton = el(
    "button",
    {
      type: "button",
      id: "update-plan-button",
      ariaLabel: i18n2.t("diagnostics-update-plan-button"),
      data: { helpAnchor: "diagnostics" }
    },
    [i18n2.t("diagnostics-update-plan-button")]
  );
  planButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      const manifest = manifestInput.value.trim();
      const manifestUrl = manifestUrlInput.value.trim();
      if (manifest && manifestUrl) {
        throw new Error(i18n2.t("diagnostics-update-source-exclusive"));
      }
      if (!manifest && !manifestUrl) {
        throw new Error(i18n2.t("diagnostics-update-manifest-required"));
      }
      state2.updateManifest = manifest;
      state2.updateManifestUrl = manifestUrl;
      state2.updateArtifactPath = artifactInput.value.trim();
      state2.updateArtifactUrl = artifactUrlInput.value.trim();
      const manifestSource = currentManifestSource();
      const plan = await client2.planUpdate(manifest, manifestUrl);
      if (currentManifestSource() !== manifestSource) {
        throw new Error(i18n2.t("diagnostics-update-plan-stale"));
      }
      state2.updatePlan = plan;
      state2.updatePlannedManifest = manifestSource;
      state2.updateResult = null;
      ctx.setNotice(i18n2.t("diagnostics-update-plan-ready", { release: plan.release_id }));
    });
  });
  applyButton.addEventListener("click", () => {
    void runAction(ctx, async () => {
      if (!state2.updatePlan) throw new Error(i18n2.t("diagnostics-update-plan-missing"));
      if (!confirm.checked) throw new Error(i18n2.t("confirm-required"));
      if (currentManifestSource() !== state2.updatePlannedManifest) {
        throw new Error(i18n2.t("diagnostics-update-plan-stale"));
      }
      const manifest = manifestInput.value.trim();
      const manifestUrl = manifestUrlInput.value.trim();
      if (manifest && manifestUrl) {
        throw new Error(i18n2.t("diagnostics-update-source-exclusive"));
      }
      if (!manifest && !manifestUrl) {
        throw new Error(i18n2.t("diagnostics-update-manifest-required"));
      }
      const artifactPath = artifactInput.value.trim();
      const artifactUrl = artifactUrlInput.value.trim();
      if (artifactPath && artifactUrl) {
        throw new Error(i18n2.t("diagnostics-update-artifact-exclusive"));
      }
      if (!artifactPath && !artifactUrl) {
        throw new Error(i18n2.t("diagnostics-update-artifact-required"));
      }
      state2.updateArtifactPath = artifactPath;
      state2.updateArtifactUrl = artifactUrl;
      const result = await client2.applyUpdate(
        manifest,
        artifactPath,
        `ui-update-${state2.updatePlan.proposed_counter}-${Date.now()}`,
        manifestUrl,
        artifactUrl
      );
      state2.updateResult = result;
      if (result.activated) {
        ctx.setNotice(
          i18n2.t("diagnostics-update-applied", {
            release: result.release?.release_id ?? i18n2.t("diagnostics-update-none"),
            slot: result.slot,
            counter: i18n2.richNumber(result.stored_counter)
          })
        );
      } else {
        ctx.setNotice(
          i18n2.t("diagnostics-update-rolled-back", {
            slot: result.slot,
            cause: result.cause || i18n2.t("diagnostics-update-unknown-cause")
          })
        );
      }
      state2.updatePlan = null;
    });
  });
  const children = [
    el("p", { class: "explainer" }, [i18n2.t("diagnostics-update-intro")]),
    el("label", { class: "field-label", for: manifestId }, [i18n2.t("diagnostics-update-manifest")]),
    helpLink(i18n2, "diagnostics-update-manifest", "diagnostics"),
    manifestInput,
    el("label", { class: "field-label", for: manifestUrlId }, [i18n2.t("diagnostics-update-manifest-url")]),
    helpLink(i18n2, "diagnostics-update-manifest-url", "diagnostics"),
    manifestUrlInput,
    el("label", { class: "field-label", for: artifactId }, [i18n2.t("diagnostics-update-artifact")]),
    helpLink(i18n2, "diagnostics-update-artifact", "diagnostics"),
    artifactInput,
    el("label", { class: "field-label", for: artifactUrlId }, [i18n2.t("diagnostics-update-artifact-url")]),
    helpLink(i18n2, "diagnostics-update-artifact-url", "diagnostics"),
    artifactUrlInput,
    el("div", { class: "action-row" }, [
      planButton,
      helpLink(i18n2, "diagnostics-update-plan-button", "diagnostics")
    ])
  ];
  if (state2.updatePlan) {
    const plan = state2.updatePlan;
    const planResult = el("div", {
      class: "plan-result",
      id: "update-plan-result",
      ariaLive: "polite"
    });
    planResult.append(
      el("h3", {}, [i18n2.t("diagnostics-update-plan-result")]),
      definitionList([
        [i18n2.t("diagnostics-update-release"), plan.release_id],
        [i18n2.t("diagnostics-update-channel"), plan.channel],
        [i18n2.t("diagnostics-update-action"), plan.action],
        [i18n2.t("diagnostics-update-stored-counter"), i18n2.richNumber(plan.stored_counter)],
        [i18n2.t("diagnostics-update-proposed-counter"), i18n2.richNumber(plan.proposed_counter)],
        [i18n2.t("diagnostics-update-health-check"), plan.health_check_required ? i18n2.t("yes") : i18n2.t("no")]
      ])
    );
    const current = plan.current_release;
    planResult.append(
      el("h3", {}, [i18n2.t("diagnostics-update-current-release")]),
      current ? definitionList([
        [i18n2.t("diagnostics-update-slot"), current.slot],
        [i18n2.t("diagnostics-update-release-id"), current.release_id],
        [i18n2.t("diagnostics-update-counter"), i18n2.richNumber(current.counter)]
      ]) : el("p", { class: "empty" }, [i18n2.t("diagnostics-update-none")])
    );
    planResult.append(
      el("h3", {}, [i18n2.t("diagnostics-update-diff")]),
      plan.diff.length === 0 ? el("p", { class: "empty" }, [i18n2.t("diagnostics-update-none")]) : table(
        i18n2.t("diagnostics-update-diff"),
        [
          i18n2.t("diagnostics-update-field"),
          i18n2.t("diagnostics-update-previous"),
          i18n2.t("diagnostics-update-next")
        ],
        plan.diff.map((entry) => [entry.field, entry.previous, entry.next])
      )
    );
    children.push(planResult);
  }
  children.push(
    el("div", { class: "form-row" }, [
      confirm,
      el("label", { class: "field-label", for: confirmId }, [i18n2.t("diagnostics-update-confirm")]),
      helpLink(i18n2, "diagnostics-update-confirm", "diagnostics")
    ]),
    el("div", { class: "action-row" }, [
      applyButton,
      helpLink(i18n2, "diagnostics-update-apply-button", "diagnostics")
    ])
  );
  if (state2.updateResult) {
    const result = state2.updateResult;
    const resultBody = el("div", { class: "plan-result", id: "update-result", ariaLive: "polite" });
    resultBody.append(
      el("h3", {}, [i18n2.t("diagnostics-update-result")]),
      definitionList([
        [
          i18n2.t("diagnostics-update-activated"),
          result.activated ? i18n2.t("yes") : i18n2.t("no")
        ],
        [i18n2.t("diagnostics-update-slot"), result.slot],
        [
          i18n2.t("diagnostics-update-release-id"),
          result.release ? result.release.release_id : i18n2.t("diagnostics-update-none")
        ],
        [
          i18n2.t("diagnostics-update-counter"),
          result.release ? i18n2.richNumber(result.release.counter) : "\u2014"
        ],
        [
          i18n2.t("diagnostics-update-stored-counter"),
          i18n2.richNumber(result.stored_counter)
        ],
        [
          i18n2.t("diagnostics-update-previous-release"),
          result.previous ? `${result.previous.release_id} (${result.previous.slot})` : i18n2.t("diagnostics-update-none")
        ],
        [i18n2.t("diagnostics-update-cause"), result.cause || i18n2.t("diagnostics-update-none")]
      ])
    );
    children.push(resultBody);
  }
  return card(i18n2.t("diagnostics-update"), children);
}
function renderSettings(ctx) {
  const { i18n: i18n2, state: state2 } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n2, "surface-heading", "settings-title", "settings"));
  section.append(el("p", { class: "intro" }, [i18n2.t("settings-intro")]));
  const form = el("form", { class: "settings-form", id: "settings-form" });
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    void runAction(ctx, async () => {
      if (!state2.status) throw new Error(i18n2.t("loading"));
      const hasStaged = SETTING_FIELDS.some((field) => {
        const value = state2.settingsDraft[field.key];
        if (value === void 0) return false;
        return !(field.nullable && value.trim() === "");
      });
      if (!hasStaged) throw new Error(i18n2.t("settings-no-changes"));
      let patch;
      try {
        patch = renderSettingsPatch(state2.settingsDraft);
      } catch (error) {
        const key = error instanceof Error ? error.message : String(error);
        throw new Error(i18n2.t("settings-invalid-value", { key }));
      }
      state2.draftToml = patch;
      invalidatePlan(state2);
      if (state2.settingsDraft["vpn.kill_switch"] !== void 0) {
        state2.killSwitch = state2.settingsDraft["vpn.kill_switch"] === "true";
      }
      ctx.setNotice(i18n2.t("settings-saved-preview"));
      window.location.hash = "#/network";
    });
  });
  for (const field of SETTING_FIELDS) {
    const entry = explainEntry(state2, field.key);
    const inputId = `setting-${field.key.replaceAll(".", "-")}`;
    const label = el("label", { class: "field-label", for: inputId }, [field.key]);
    const stagedValue = state2.settingsDraft[field.key];
    const initialValue = settingDisplayValue(field, stagedValue ?? entry?.value);
    const markStaged = (value) => {
      state2.settingsDraft[field.key] = value;
    };
    let control;
    if (field.kind === "boolean") {
      const input = el("input", {
        id: inputId,
        type: "checkbox",
        name: field.key,
        ariaLabel: field.key,
        data: { helpAnchor: "settings" }
      });
      input.checked = initialValue === "true";
      input.addEventListener("change", () => {
        markStaged(input.checked ? "true" : "false");
      });
      control = input;
    } else if (field.kind === "select") {
      const select = el("select", {
        id: inputId,
        name: field.key,
        ariaLabel: field.key,
        data: { helpAnchor: "settings" }
      });
      for (const optionValue of field.options) {
        const option = el("option", { value: optionValue }, [optionValue]);
        if (initialValue === optionValue) option.selected = true;
        select.append(option);
      }
      select.value = initialValue;
      select.addEventListener("change", () => {
        markStaged(select.value);
      });
      control = select;
    } else if (field.kind === "number") {
      const input = el("input", {
        id: inputId,
        type: "number",
        name: field.key,
        ariaLabel: field.key,
        value: initialValue,
        data: { helpAnchor: "settings" }
      });
      if (field.minimum !== void 0) input.min = String(field.minimum);
      if (field.maximum !== void 0) input.max = String(field.maximum);
      input.step = "1";
      input.addEventListener("input", () => {
        markStaged(input.value);
      });
      control = input;
    } else if (field.kind === "list") {
      const textarea = el("textarea", {
        id: inputId,
        name: field.key,
        ariaLabel: field.key,
        data: { helpAnchor: "settings" }
      });
      textarea.rows = 2;
      textarea.value = initialValue;
      textarea.addEventListener("input", () => {
        markStaged(textarea.value);
      });
      control = textarea;
    } else if (field.kind === "readonly") {
      const input = el("input", {
        id: inputId,
        type: "text",
        name: field.key,
        ariaLabel: field.key,
        value: field.defaultValue,
        disabled: true,
        data: { helpAnchor: "settings" }
      });
      input.readOnly = true;
      control = input;
    } else {
      const input = el("input", {
        id: inputId,
        type: "text",
        name: field.key,
        ariaLabel: field.key,
        value: initialValue,
        data: { helpAnchor: "settings" }
      });
      if (field.nullable) input.placeholder = "null";
      input.addEventListener("input", () => {
        markStaged(input.value);
      });
      control = input;
    }
    const detailParts = [];
    if (field.description) detailParts.push(field.description);
    detailParts.push(`${i18n2.t("settings-default")}: ${field.defaultValue || "\u2014"}`);
    if (field.constraints.length > 0) detailParts.push(field.constraints.join("; "));
    const level = el("div", { class: "provenance-entry" }, [
      entry ? table(
        i18n2.t("settings-provenance-caption"),
        [i18n2.t("settings-value"), i18n2.t("settings-provenance")],
        [[entry.value, entry.layers.join(" \u2192 ")]]
      ) : el("p", { class: "empty" }, [i18n2.t("settings-no-provenance")])
    ]);
    const children = [
      el("legend", {}, [field.key, " ", helpLink(i18n2, field.key, "settings")]),
      label,
      control,
      el("p", { class: "explainer" }, [detailParts.join(" \xB7 ")])
    ];
    if (stagedValue !== void 0) {
      children.push(
        el("p", { class: "provenance-note" }, [
          i18n2.t("settings-staged", { value: stagedValue || "null" })
        ])
      );
    }
    children.push(level);
    form.append(el("fieldset", { class: "setting-field" }, children));
  }
  form.append(
    el("div", { class: "action-row" }, [
      el(
        "button",
        {
          type: "submit",
          id: "settings-save-preview",
          ariaLabel: i18n2.t("settings-save-preview"),
          data: { focusKey: "settings-save-preview" }
        },
        [i18n2.t("settings-save-preview")]
      ),
      helpLink(i18n2, "settings-save-preview", "settings")
    ])
  );
  section.append(card(i18n2.t("settings-schema-form"), [form]));
  const allEntries = state2.explain?.entries ?? [];
  if (allEntries.length > 0) {
    section.append(
      card(i18n2.t("settings-all-provenance"), [
        table(
          i18n2.t("settings-all-caption"),
          [i18n2.t("settings-key"), i18n2.t("settings-value"), i18n2.t("settings-provenance")],
          allEntries.map((entry) => [entry.key, entry.value, entry.layers.join(" \u2192 ")])
        )
      ])
    );
  }
  return section;
}
function renderDocs(anchor, ctx) {
  const { i18n: i18n2 } = ctx;
  const section = el("section", { class: "surface" });
  section.setAttribute("aria-labelledby", "surface-heading");
  section.append(heading(i18n2, "surface-heading", "docs-title", "docs"));
  section.append(
    el("p", { class: "docs-version" }, [
      i18n2.t("docs-version", { version: DOCS_VERSION })
    ])
  );
  const layout = el("div", { class: "docs-layout" });
  const toc = el("nav", { class: "docs-toc", ariaLabel: i18n2.t("docs-toc-label") });
  const headings = parseDocSections(DOCS_MARKDOWN);
  const tocList = el("ul");
  for (const docSection of headings) {
    const current = anchor === docSection.anchor;
    const link = el(
      "a",
      {
        id: `doc-toc-${docSection.anchor}`,
        href: `#/docs/${docSection.anchor}`,
        ariaCurrent: current ? "location" : void 0,
        data: { docAnchor: docSection.anchor, focusKey: `docs:${docSection.anchor}` }
      },
      [docSection.title]
    );
    tocList.append(el("li", {}, [link]));
  }
  toc.append(tocList);
  const pane = el("div", { class: "docs-pane", id: "docs-pane" });
  pane.append(
    el("p", { class: "intro" }, [
      anchor ? i18n2.t("docs-pinned-anchor", { anchor }) : i18n2.t("docs-intro")
    ])
  );
  for (const docSection of headings) {
    const article = el("article", {
      class: anchor === docSection.anchor ? "doc-section highlighted" : "doc-section",
      id: `doc-${docSection.anchor}`,
      data: { docAnchor: docSection.anchor }
    });
    article.append(el("h2", {}, [docSection.title]));
    const body = el("div", { class: "doc-body" });
    renderMarkdownBody(body, docSection.body);
    article.append(body);
    pane.append(article);
  }
  layout.append(toc, pane);
  section.append(layout);
  return section;
}
function ensureSurfaceHelpAnchor(anchor) {
  return DOC_ANCHORS.includes(anchor) ? anchor : null;
}

// src/main.ts
var STORAGE_LOCALE_KEY = "quantlinks.ui.locale";
var root = document.getElementById("app");
if (!root) {
  throw new Error("UI root element is missing");
}
var rootNode = root;
consumeLaunchToken();
function initialLocale() {
  const params = new URLSearchParams(window.location.search);
  const fromQuery = params.get("locale");
  if (fromQuery && isSupportedLocale(fromQuery)) return fromQuery;
  try {
    const stored = window.localStorage.getItem(STORAGE_LOCALE_KEY);
    if (stored && isSupportedLocale(stored)) return stored;
  } catch {
  }
  return "en";
}
var i18n = new I18n(initialLocale());
i18n.setLocale(i18n.locale.id);
var state = createState();
var client = createClient();
var loaded = false;
var lastRenderedRoute = "";
function currentRoute() {
  const hash = window.location.hash.replace(/^#/, "");
  const path = hash.startsWith("/") ? hash.slice(1) : hash;
  const [route, extra] = path.split("/");
  if (route === "docs") {
    return { route: "docs", docAnchor: extra && extra.length > 0 ? extra : null };
  }
  const known = SURFACES.find((surface) => surface.route === route);
  return { route: known?.route ?? "overview", docAnchor: null };
}
function render() {
  const activeElement = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const activeId = activeElement?.id ?? "";
  const activeFocusKey = activeElement?.dataset.focusKey ?? "";
  const hadFocus = activeElement !== null && activeElement !== document.body;
  const { route, docAnchor: requestedDocAnchor } = currentRoute();
  const routeChanged = route !== lastRenderedRoute;
  const docAnchor = requestedDocAnchor ? ensureSurfaceHelpAnchor(requestedDocAnchor) : null;
  const context = {
    i18n,
    state,
    client,
    rerender: render,
    setNotice: (message) => {
      state.notice = message;
      state.error = "";
    },
    setError: (message) => {
      state.error = message;
    }
  };
  const skip = el("a", { class: "skip-link", href: "#main-content" }, [i18n.t("skip-content")]);
  skip.addEventListener("click", (event) => {
    event.preventDefault();
    const main2 = document.getElementById("main-content");
    if (main2 instanceof HTMLElement) {
      main2.focus();
      main2.scrollIntoView({ block: "start" });
    }
  });
  const brand = el("div", { class: "brand" }, [
    el("span", { class: "brand-mark", ariaHidden: true }, ["\u25C8"]),
    el("span", { class: "brand-name" }, [i18n.t("app-title")])
  ]);
  const localeId = "language-select";
  const localeSelect = el("select", {
    id: localeId,
    name: "locale",
    ariaLabel: i18n.t("locale-label"),
    data: { helpAnchor: "localization" }
  });
  for (const locale of SUPPORTED_LOCALES) {
    const option = el("option", { value: locale.id }, [i18n.t(locale.labelKey)]);
    if (locale.id === i18n.locale.id) option.selected = true;
    localeSelect.append(option);
  }
  localeSelect.addEventListener("change", () => {
    const next = localeSelect.value;
    i18n.setLocale(next);
    try {
      window.localStorage.setItem(STORAGE_LOCALE_KEY, next);
    } catch {
    }
    state.notice = i18n.t("locale-changed");
    render();
    const select = document.getElementById(localeId);
    select?.focus();
  });
  const connection = state.status ? derivedConnectionKind(state) : "blocked";
  const connectionBadge = el(
    "span",
    {
      class: `connection-badge connection-${connection}`,
      role: "status",
      ariaLabel: i18n.t("connection-status-aria", {
        state: i18n.t(`connection-${connection}`)
      }),
      data: { connectionState: connection }
    },
    [i18n.t(`connection-${connection}`)]
  );
  const localeWrap = el("div", { class: "locale-wrap" }, [
    el("label", { class: "field-label", for: localeId }, [i18n.t("locale-label")]),
    localeSelect,
    el(
      "a",
      {
        class: "help-link",
        href: "#/docs/localization",
        ariaLabel: i18n.t("help-link-aria", { control: i18n.t("locale-label") }),
        data: { helpAnchor: "localization", focusKey: "help:localization:locale-label" }
      },
      ["?"]
    )
  ]);
  const header = el("header", { class: "app-header" }, [
    brand,
    el("div", { class: "header-status" }, [connectionBadge, localeWrap])
  ]);
  const nav = el("nav", { class: "app-nav", ariaLabel: i18n.t("nav-label") });
  const navList = el("ul");
  for (const surface of SURFACES) {
    const isActive = surface.route === route;
    const link = el(
      "a",
      {
        href: `#/${surface.route}`,
        ariaCurrent: isActive ? "page" : void 0,
        class: isActive ? "nav-link active" : "nav-link",
        data: { route: surface.route, focusKey: `nav:${surface.route}` }
      },
      [i18n.t(surface.navKey)]
    );
    navList.append(el("li", {}, [link]));
  }
  nav.append(navList);
  const notice = el("div", {
    id: "notice-region",
    class: state.notice ? "notice" : "notice empty",
    role: "status",
    ariaLive: "polite"
  }, [state.notice]);
  const error = el("div", {
    id: "error-region",
    class: state.error ? "error-banner" : "error-banner empty",
    role: "alert",
    ariaLive: "assertive"
  }, [state.error]);
  const main = el("main", { id: "main-content", class: "app-main", tabIndex: -1 });
  if (!loaded) {
    main.append(el("p", { class: "loading" }, [i18n.t("loading")]));
  } else {
    main.append(renderSurface(route, docAnchor, context));
  }
  const footer = el("footer", { class: "app-footer" }, [
    el("p", {}, [i18n.t("footer-renderer-boundary")]),
    el("p", { class: "footer-meta" }, [i18n.t("footer-build", { version: BUILD_VERSION })])
  ]);
  clear(rootNode);
  rootNode.append(skip, header, nav, notice, error, main, footer);
  let restored = false;
  if (activeId) {
    const target = document.getElementById(activeId);
    if (target instanceof HTMLElement) {
      target.focus();
      restored = true;
    }
  }
  if (!restored && activeFocusKey) {
    const target = Array.from(document.querySelectorAll("[data-focus-key]")).find(
      (node) => node.dataset.focusKey === activeFocusKey
    );
    if (target) {
      target.focus();
      restored = true;
    }
  }
  if (!restored && (routeChanged || activeId || activeFocusKey || hadFocus)) {
    main.focus();
  }
  lastRenderedRoute = route;
  if (route === "docs" && docAnchor) {
    const target = document.getElementById(`doc-${docAnchor}`);
    target?.scrollIntoView({ block: "start" });
  }
}
window.addEventListener("hashchange", () => render());
async function boot() {
  render();
  try {
    await loadState(client, state);
  } catch (error) {
    if (!state.error) {
      state.error = error instanceof Error ? error.message : String(error);
    }
  }
  loaded = true;
  render();
}
void boot();
