function Be(t){return typeof t=="object"&&t!==null}function Hn(t){return!Be(t)||typeof t.ok!="boolean"?!1:t.error===void 0||typeof t.error=="string"}function Vn(t){return Be(t)&&typeof t.name=="string"&&typeof t.version=="string"&&typeof t.target=="string"&&typeof t.state_dir=="string"&&typeof t.role=="string"&&typeof t.session_file=="string"&&typeof t.diagnostic_probe_count=="number"}function Fe(t){return JSON.parse(t)}var He=null;function Ve(){let t=window.location.hash;if(!t.startsWith("#token="))return;let e=new URLSearchParams(t.slice(1));He=e.get("token");let n=e.get("route")??"/overview";window.history.replaceState(null,"",`${window.location.pathname}${window.location.search}#/${n.replace(/^\/+/,"")}`)}function Ke(){return window.__TAURI_INTERNALS__?je(Wn(window.__TAURI_INTERNALS__)):je(Kn(He))}function je(t){return{readShareLink:(e,n=0)=>t("read_share_link",{id:e,max_bytes:n}),installPlugin:(e,n,i,s)=>t("install_plugin",{manifest_path:e,wasm_path:n,token_chain_hex:i,idempotency_key:s}),getDnsPolicy:()=>t("get_dns_policy"),updateDnsBlocklist:(e,n,i)=>t("update_dns_blocklist",{blocklist_text:e,allowlist_text:n,idempotency_key:i}),getWorkspace:()=>t("get_workspace"),mutateContact:(e,n,i,s,o)=>t("mutate_contact",{action:e,peer:n,petname:i,claimed_name:s,idempotency_key:o}),saveProfile:(e,n,i,s)=>t("save_profile",{name:e,description:n,toml:i,idempotency_key:s}),deleteProfile:(e,n)=>t("delete_profile",{name:e,idempotency_key:n}),setConnectivityPaused:(e,n,i)=>t("set_connectivity_paused",{paused:e,reason:n,idempotency_key:i}),mutateWorkspaceExtras:e=>t("mutate_workspace_extras",{...e}),getNodeStatus:()=>t("status"),explainConfig:()=>t("explain_config"),planConfig:(e,n)=>t("plan_config",{expected_generation:e,desired_toml:n}),applyConfig:(e,n,i)=>t("apply_config",{expected_generation:e,desired_toml:n,idempotency_key:i}),listWorkloads:()=>t("list_workloads"),workloadAction:(e,n,i)=>t("workload_action",{workload_id:e,action:n,idempotency_key:i}),getOperation:e=>t("get_operation",{operation_id:e}),emergencyStop:(e,n)=>t("emergency_stop",{reason:e,idempotency_key:n}),logTail:e=>t("log_tail",{max_lines:e}),subscribe:e=>t("subscribe",{after_sequence:e}),doctor:e=>t("doctor",{repair:e}),planUpdate:(e,n="")=>t("plan_update",{signed_manifest_json:e,manifest_url:n}),applyUpdate:(e,n,i,s="",o="")=>t("apply_update",{signed_manifest_json:e,manifest_url:s,artifact_path:n,artifact_url:o,idempotency_key:i}),listDelegations:()=>t("list_delegations"),revokeDelegation:(e,n)=>t("revoke_delegation",{delegation_id:e,idempotency_key:n}),leakTest:()=>t("leak_test"),sendMessage:(e,n,i=0)=>t("send_message",{destination:e,body:n,expires_in_secs:i}),listMessages:()=>t("list_messages"),diagnostics:()=>t("diagnostics"),grantTelemetryConsent:(e,n,i,s,o,r)=>t("telemetry_consent_grant",{private_export:e,public_publish:n,public_fields:i,expires_at_ms:s,owner_step_up:o,authorization_expires_at_ms:r}),revokeTelemetryConsent:()=>t("telemetry_consent_revoke"),prepareSupportBundle:()=>t("support_bundle_prepare"),writeSupportBundle:(e,n,i)=>t("support_bundle_write",{reviewer:e,expected_digest_hex:n,idempotency_key:i}),createSupportInvite:(e,n,i)=>t("support_invite_create",{recipient_hex:e,verification_code:n,ttl_seconds:i}),authorizeSupportReader:(e,n,i)=>t("support_reader_authorize",{reader_hex:e,scopes:n,ttl_seconds:i}),revokeSupportReader:e=>t("support_reader_revoke",{reader_hex:e}),listSupportBundles:e=>t("support_bundle_list",{reader_hex:e}),readSupportBundleAsAgent:(e,n)=>t("support_bundle_read_agent",{reader_hex:e,bundle_id_hex:n}),diagnosticProbes:()=>t("diagnostic_probes"),shellDiagnostics:async()=>{if(!window.__TAURI_INTERNALS__)return null;let e=await window.__TAURI_INTERNALS__.invoke("shell_diagnostics"),n=typeof e=="string"?Fe(e):e;if(!Vn(n))throw new Error("shell diagnostics returned an invalid payload");return n}}}function Kn(t){return async(e,n={})=>{if(!t)throw new Error("launch token is missing from this session");let i=await fetch(`/api/${e}`,{method:"POST",credentials:"omit",cache:"no-store",headers:{Authorization:`Bearer ${t}`,"Content-Type":"application/json"},body:JSON.stringify(n)}),s=null;try{let o=await i.json();s=Hn(o)?o:null}catch{s=null}if(!i.ok)throw new Error(s?.error??`local API returned HTTP ${i.status}`);if(!s)throw new Error("local API returned an invalid JSON envelope");if(!s.ok)throw new Error(s.error??"local API call failed");return s.result}}function Wn(t){return async(e,n={})=>{let i=await t.invoke("net_api_call",{method:e,params:n});return typeof i=="string"?Fe(i):i}}function a(t,e={},n=[]){let i=document.createElement(t);if(e.id&&(i.id=e.id),e.for&&i instanceof HTMLLabelElement&&(i.htmlFor=e.for),e.class&&(i.className=e.class),e.title&&(i.title=e.title),e.href&&(i instanceof HTMLAnchorElement||i instanceof HTMLAreaElement||i instanceof HTMLLinkElement)&&(i.href=e.href),e.type&&(i instanceof HTMLInputElement||i instanceof HTMLButtonElement)&&(i.type=e.type),e.name&&(i instanceof HTMLInputElement||i instanceof HTMLSelectElement||i instanceof HTMLTextAreaElement)&&(i.name=e.name),e.value!==void 0&&(i instanceof HTMLInputElement||i instanceof HTMLSelectElement||i instanceof HTMLTextAreaElement||i instanceof HTMLOptionElement||i instanceof HTMLButtonElement)&&(i.value=e.value),e.readOnly&&(i instanceof HTMLInputElement||i instanceof HTMLTextAreaElement)&&(i.readOnly=!0),e.disabled&&"disabled"in i&&(i instanceof HTMLButtonElement||i instanceof HTMLInputElement||i instanceof HTMLSelectElement||i instanceof HTMLTextAreaElement)&&(i.disabled=!0),e.hidden&&(i.hidden=!0),e.role&&i.setAttribute("role",e.role),e.ariaLabel&&i.setAttribute("aria-label",e.ariaLabel),e.ariaLabelledBy&&i.setAttribute("aria-labelledby",e.ariaLabelledBy),e.ariaHidden!==void 0&&i.setAttribute("aria-hidden",String(e.ariaHidden)),e.ariaLive&&i.setAttribute("aria-live",e.ariaLive),e.tabIndex!==void 0&&(i.tabIndex=e.tabIndex),e.ariaCurrent&&i.setAttribute("aria-current",e.ariaCurrent),e.ariaExpanded!==void 0&&i.setAttribute("aria-expanded",String(e.ariaExpanded)),e.ariaControls&&i.setAttribute("aria-controls",e.ariaControls),e.ariaRequired!==void 0&&i.setAttribute("aria-required",String(e.ariaRequired)),e.ariaInvalid!==void 0&&i.setAttribute("aria-invalid",String(e.ariaInvalid)),e.dir&&(i.dir=e.dir),e.lang&&(i.lang=e.lang),e.data)for(let[s,o]of Object.entries(e.data))i.dataset[s]=o;for(let s of n)s!=null&&i.append(typeof s=="string"?document.createTextNode(s):s);return i}function We(t){for(;t.firstChild;)t.removeChild(t.firstChild)}var B=class{constructor(e){this.value=e}valueOf(){return this.value}},T=class extends B{constructor(e="???"){super(e)}toString(e){return`{${this.value}}`}},z=class extends B{constructor(e,n={}){super(e),this.opts=n}toString(e){if(e)try{return e.memoizeIntlObject(Intl.NumberFormat,this.opts).format(this.value)}catch(n){e.reportError(n)}return this.value.toString(10)}},F=class t extends B{static supportsValue(e){if(typeof e=="number"||e instanceof Date)return!0;if(e instanceof B)return t.supportsValue(e.valueOf());if("Temporal"in globalThis){let n=globalThis.Temporal;if(e instanceof n.Instant||e instanceof n.PlainDateTime||e instanceof n.PlainDate||e instanceof n.PlainMonthDay||e instanceof n.PlainTime||e instanceof n.PlainYearMonth)return!0}return!1}constructor(e,n={}){e instanceof t?(n={...e.opts,...n},e=e.value):e instanceof B&&(e=e.valueOf()),typeof e=="object"&&"calendarId"in e&&n.calendar===void 0&&(n={...n,calendar:e.calendarId}),super(e),this.opts=n}[Symbol.toPrimitive](e){return e==="string"?this.toString():this.toNumber()}toNumber(){let e=this.value;if(typeof e=="number")return e;if(e instanceof Date)return e.getTime();if("epochMilliseconds"in e)return e.epochMilliseconds;if("toZonedDateTime"in e)return e.toZonedDateTime("UTC").epochMilliseconds;throw new TypeError("Unwrapping a non-number value as a number")}toString(e){if(e)try{return e.memoizeIntlObject(Intl.DateTimeFormat,this.opts).format(this.value)}catch(n){e.reportError(n)}return typeof this.value=="number"||this.value instanceof Date?new Date(this.value).toISOString():this.value.toString()}};var Ge=100,Gn="\u2068",Jn="\u2069";function Qn(t,e,n){if(n===e||n instanceof z&&e instanceof z&&n.value===e.value)return!0;if(e instanceof z&&typeof n=="string"){let i=t.memoizeIntlObject(Intl.PluralRules,e.opts).select(e.value);if(n===i)return!0}return!1}function Je(t,e,n){return e[n]?K(t,e[n].value):(t.reportError(new RangeError("No default")),new T)}function be(t,e){let n=[],i=Object.create(null);for(let s of e)s.type==="narg"?i[s.name]=ne(t,s.value):n.push(ne(t,s));return{positional:n,named:i}}function ne(t,e){switch(e.type){case"str":return e.value;case"num":return new z(e.value,{minimumFractionDigits:e.precision});case"var":return Xn(t,e);case"mesg":return Zn(t,e);case"term":return Yn(t,e);case"func":return et(t,e);case"select":return nt(t,e);default:return new T}}function Xn(t,{name:e}){let n;if(t.params)if(Object.prototype.hasOwnProperty.call(t.params,e))n=t.params[e];else return new T(`$${e}`);else if(t.args&&Object.prototype.hasOwnProperty.call(t.args,e))n=t.args[e];else return t.reportError(new ReferenceError(`Unknown variable: $${e}`)),new T(`$${e}`);if(n instanceof B)return n;switch(typeof n){case"string":return n;case"number":return new z(n);case"object":if(F.supportsValue(n))return new F(n);default:return t.reportError(new TypeError(`Variable type not supported: $${e}, ${typeof n}`)),new T(`$${e}`)}}function Zn(t,{name:e,attr:n}){let i=t.bundle._messages.get(e);if(!i)return t.reportError(new ReferenceError(`Unknown message: ${e}`)),new T(e);if(n){let s=i.attributes[n];return s?K(t,s):(t.reportError(new ReferenceError(`Unknown attribute: ${n}`)),new T(`${e}.${n}`))}return i.value?K(t,i.value):(t.reportError(new ReferenceError(`No value: ${e}`)),new T(e))}function Yn(t,{name:e,attr:n,args:i}){let s=`-${e}`,o=t.bundle._terms.get(s);if(!o)return t.reportError(new ReferenceError(`Unknown term: ${s}`)),new T(s);if(n){let c=o.attributes[n];if(c){t.params=be(t,i).named;let d=K(t,c);return t.params=null,d}return t.reportError(new ReferenceError(`Unknown attribute: ${n}`)),new T(`${s}.${n}`)}t.params=be(t,i).named;let r=K(t,o.value);return t.params=null,r}function et(t,{name:e,args:n}){let i=t.bundle._functions[e];if(!i)return t.reportError(new ReferenceError(`Unknown function: ${e}()`)),new T(`${e}()`);if(typeof i!="function")return t.reportError(new TypeError(`Function ${e}() is not callable`)),new T(`${e}()`);try{let s=be(t,n);return i(s.positional,s.named)}catch(s){return t.reportError(s),new T(`${e}()`)}}function nt(t,{selector:e,variants:n,star:i}){let s=ne(t,e);if(s instanceof T)return Je(t,n,i);for(let o of n){let r=ne(t,o.key);if(Qn(t,s,r))return K(t,o.value)}return Je(t,n,i)}function ke(t,e){if(t.dirty.has(e))return t.reportError(new RangeError("Cyclic reference")),new T;t.dirty.add(e);let n=[],i=t.bundle._useIsolating&&e.length>1;for(let s of e){if(typeof s=="string"){n.push(t.bundle._transform(s));continue}if(t.placeables++,t.placeables>Ge)throw t.dirty.delete(e),new RangeError(`Too many placeables expanded: ${t.placeables}, max allowed is ${Ge}`);i&&n.push(Gn),n.push(ne(t,s).toString(t)),i&&n.push(Jn)}return t.dirty.delete(e),n.join("")}function K(t,e){return typeof e=="string"?t.bundle._transform(e):ke(t,e)}var ue=class{constructor(e,n,i){this.dirty=new WeakSet,this.params=null,this.placeables=0,this.bundle=e,this.errors=n,this.args=i}reportError(e){if(!this.errors||!(e instanceof Error))throw e;this.errors.push(e)}memoizeIntlObject(e,n){let i=this.bundle._intls.get(e);i||(i={},this.bundle._intls.set(e,i));let s=JSON.stringify(n);return i[s]||(i[s]=new e(this.bundle.locales,n)),i[s]}};function we(t,e){let n=Object.create(null);for(let[i,s]of Object.entries(t))e.includes(i)&&(n[i]=s.valueOf());return n}var Qe=["unitDisplay","currencyDisplay","useGrouping","minimumIntegerDigits","minimumFractionDigits","maximumFractionDigits","minimumSignificantDigits","maximumSignificantDigits"];function Xe(t,e){let n=t[0];if(n instanceof T)return new T(`NUMBER(${n.valueOf()})`);if(n instanceof z)return new z(n.valueOf(),{...n.opts,...we(e,Qe)});if(n instanceof F)return new z(n.toNumber(),{...we(e,Qe)});throw new TypeError("Invalid argument to NUMBER")}var tt=["dateStyle","timeStyle","fractionalSecondDigits","dayPeriod","hour12","weekday","era","year","month","day","hour","minute","second","timeZoneName"];function Ze(t,e){let n=t[0];if(n instanceof T)return new T(`DATETIME(${n.valueOf()})`);if(n instanceof F||n instanceof z)return new F(n,we(e,tt));throw new TypeError("Invalid argument to DATETIME")}var Ye=new Map;function en(t){let e=Array.isArray(t)?t.join(" "):t,n=Ye.get(e);return n===void 0&&(n=new Map,Ye.set(e,n)),n}var te=class{constructor(e,{functions:n,useIsolating:i=!0,transform:s=o=>o}={}){this._terms=new Map,this._messages=new Map,this.locales=Array.isArray(e)?e:[e],this._functions={NUMBER:Xe,DATETIME:Ze,...n},this._useIsolating=i,this._transform=s,this._intls=en(e)}hasMessage(e){return this._messages.has(e)}getMessage(e){return this._messages.get(e)}addResource(e,{allowOverrides:n=!1}={}){let i=[];for(let s=0;s<e.body.length;s++){let o=e.body[s];if(o.id.startsWith("-")){if(n===!1&&this._terms.has(o.id)){i.push(new Error(`Attempt to override an existing term: "${o.id}"`));continue}this._terms.set(o.id,o)}else{if(n===!1&&this._messages.has(o.id)){i.push(new Error(`Attempt to override an existing message: "${o.id}"`));continue}this._messages.set(o.id,o)}}return i}formatPattern(e,n=null,i=null){if(typeof e=="string")return this._transform(e);let s=new ue(this,i,n);try{return ke(s,e).toString(s)}catch(o){if(s.errors&&o instanceof Error)return s.errors.push(o),new T().toString(s);throw o}}};var _e=/^(-?[a-zA-Z][\w-]*) *= */gm,nn=/\.([a-zA-Z][\w-]*) *= */y,it=/\*?\[/y,xe=/(-?[0-9]+(?:\.([0-9]+))?)/y,st=/([a-zA-Z][\w-]*)/y,tn=/([$-])?([a-zA-Z][\w-]*)(?:\.([a-zA-Z][\w-]*))?/y,at=/^[A-Z][A-Z0-9_-]*$/,ge=/([^{}\n\r]+)/y,ot=/([^\\"\n\r]*)/y,sn=/\\([\\"])/y,an=/\\u([a-fA-F0-9]{4})|\\U([a-fA-F0-9]{6})/y,rt=/^\n+/,on=/ +$/,ct=/ *\r?\n/g,lt=/( *)$/,dt=/{\s*/y,rn=/\s*}/y,pt=/\[\s*/y,ut=/\s*] */y,gt=/\s*\(\s*/y,mt=/\s*->\s*/y,ft=/\s*:\s*/y,vt=/\s*,?\s*/y,ht=/\s+/y,ie=class{constructor(e){this.body=[],_e.lastIndex=0;let n=0;for(;;){let f=_e.exec(e);if(f===null)break;n=_e.lastIndex;try{this.body.push(d(f[1]))}catch(x){if(x instanceof SyntaxError)continue;throw x}}function i(f){return f.lastIndex=n,f.test(e)}function s(f,x){if(e[n]===f)return n++,!0;if(x)throw new x(`Expected ${f}`);return!1}function o(f,x){if(i(f))return n=f.lastIndex,!0;if(x)throw new x(`Expected ${f.toString()}`);return!1}function r(f){f.lastIndex=n;let x=f.exec(e);if(x===null)throw new SyntaxError(`Expected ${f.toString()}`);return n=f.lastIndex,x}function c(f){return r(f)[1]}function d(f){let x=p(),N=l();if(x===null&&Object.keys(N).length===0)throw new SyntaxError("Expected message value or attributes");return{id:f,value:x,attributes:N}}function l(){let f=Object.create(null);for(;i(nn);){let x=c(nn),N=p();if(N===null)throw new SyntaxError("Expected attribute value");f[x]=N}return f}function p(){let f;if(i(ge)&&(f=c(ge)),e[n]==="{"||e[n]==="}")return g(f?[f]:[],1/0);let x=L();return x?f?g([f,x],x.length):(x.value=E(x.value,rt),g([x],x.length)):f?E(f,on):null}function g(f=[],x){for(;;){if(i(ge)){f.push(c(ge));continue}if(e[n]==="{"){f.push(m());continue}if(e[n]==="}")throw new SyntaxError("Unbalanced closing brace");let j=L();if(j){f.push(j),x=Math.min(x,j.length);continue}break}let N=f.length-1,H=f[N];typeof H=="string"&&(f[N]=E(H,on));let ee=[];for(let j of f)j instanceof me&&(j=j.value.slice(0,j.value.length-x)),j&&ee.push(j);return ee}function m(){o(dt,SyntaxError);let f=v();if(o(rn))return f;if(o(mt)){let x=h();return o(rn,SyntaxError),{type:"select",selector:f,...x}}throw new SyntaxError("Unclosed placeable")}function v(){if(e[n]==="{")return m();if(i(tn)){let[,f,x,N=null]=r(tn);if(f==="$")return{type:"var",name:x};if(o(gt)){let H=b();if(f==="-")return{type:"term",name:x,attr:N,args:H};if(at.test(x))return{type:"func",name:x,args:H};throw new SyntaxError("Function names must be all upper-case")}return f==="-"?{type:"term",name:x,attr:N,args:[]}:{type:"mesg",name:x,attr:N}}return $()}function b(){let f=[];for(;;){switch(e[n]){case")":return n++,f;case void 0:throw new SyntaxError("Unclosed argument list")}f.push(S()),o(vt)}}function S(){let f=v();return f.type!=="mesg"?f:o(ft)?{type:"narg",name:f.name,value:$()}:f}function h(){let f=[],x=0,N;for(;i(it);){s("*")&&(N=x);let H=u(),ee=p();if(ee===null)throw new SyntaxError("Expected variant value");f[x++]={key:H,value:ee}}if(x===0)return null;if(N===void 0)throw new SyntaxError("Expected default variant");return{variants:f,star:N}}function u(){o(pt,SyntaxError);let f;return i(xe)?f=_():f={type:"str",value:c(st)},o(ut,SyntaxError),f}function $(){if(i(xe))return _();if(e[n]==='"')return k();throw new SyntaxError("Invalid expression")}function _(){let[,f,x=""]=r(xe),N=x.length;return{type:"num",value:parseFloat(f),precision:N}}function k(){s('"',SyntaxError);let f="";for(;;){if(f+=c(ot),e[n]==="\\"){f+=y();continue}if(s('"'))return{type:"str",value:f};throw new SyntaxError("Unclosed string literal")}}function y(){if(i(sn))return c(sn);if(i(an)){let[,f,x]=r(an),N=parseInt(f||x,16);return N<=55295||57344<=N?String.fromCodePoint(N):"\uFFFD"}throw new SyntaxError("Unknown escape sequence")}function L(){let f=n;switch(o(ht),e[n]){case".":case"[":case"*":case"}":case void 0:return!1;case"{":return C(e.slice(f,n))}return e[n-1]===" "?C(e.slice(f,n)):!1}function E(f,x){return f.replace(x,"")}function C(f){let x=f.replace(ct,`
`),N=lt.exec(f)[1].length;return new me(x,N)}}},me=class{constructor(e,n){this.value=e,this.length=n}};var $e="1.2.0",cn=$e,Se={en:`# quantlinks control plane UI catalog (en)
app-title = quantlinks control plane
skip-content = Skip to main content
nav-label = Primary navigation
nav-overview = Overview
nav-connect = Connect
nav-peers-requests = Peers & Requests
nav-transfers = Transfers
nav-sites = Sites
nav-media = Media
nav-plugins = Plugins
nav-network = Network
nav-policy = Policy
nav-resilience = Resilience
nav-diagnostics = Diagnostics
nav-settings = Settings
nav-docs = Docs
locale-label = Language
locale-en = English
locale-fr = Fran\xE7ais
locale-zh-CN = \u7B80\u4F53\u4E2D\u6587
locale-ar = \u0627\u0644\u0639\u0631\u0628\u064A\u0629
locale-es = Espa\xF1ol
locale-pseudo = Pseudo-locale
locale-changed = Language changed.
help-link-aria = Open help for { $control }
loading = Loading control-plane data\u2026
refresh = Refresh
refreshed = Status refreshed.
confirm-required = Confirmation is required before this action.
yes = Yes
no = No
compliant = compliant
non-compliant = non-compliant
contact-window-active = active
contact-window-closed = closed
footer-renderer-boundary = The renderer is an unprivileged client: no keys are held here and all calls use the local net-api boundary.
footer-build = Build { $version } \xB7 versioned in-app documentation
connection-status-aria = Connection state: { $state }
connection-direct = Direct
connection-relay = Relay
connection-degraded = Degraded
connection-blocked = Blocked
overview-title = Overview
overview-intro = Node role, active preset, suite state, and live path telemetry from the local management API.
overview-status-card = Node status
overview-role = Role
overview-preset = Active preset
overview-generation = Config generation
overview-envelope = Envelope
overview-connection = Connection
overview-peers = Peers
active-peers = { $count ->
    [one] { $count } active peer
   *[other] { $count } active peers
}
overview-queue = Queue depth
overview-airtime = Airtime utilization
overview-suite = Suite
overview-contact-window = Contact window
overview-duty-cycle = Duty-cycle status: { $state }.
overview-paths = Per-path throughput and RTT
overview-paths-caption = Active peer paths
overview-no-paths = No peer path events have been observed yet.
overview-peer = Peer
overview-path = Path
overview-kind = Kind
overview-rtt = RTT
overview-throughput = Throughput
connect-title = Connect
connect-description = Choose an intent preset. Each preset explains what it protects and what it exposes before any configuration is planned.
connect-preset-label = Preset
connect-presets-card = Intent presets
connect-preset-fast-transfer = Fast transfer
connect-preset-private-browse = Private browse
connect-preset-anonymous = Anonymous
connect-preset-lan-mesh = LAN mesh
connect-preset-field = Field
connect-preset-deep-space = Deep space
connect-protection-fast-transfer = Maximizes throughput with direct and multipath QUIC while revealing peer addresses to direct peers.
connect-protection-private-browse = Keeps overlay traffic isolated from clearnet DNS and routes through trusted peers.
connect-protection-anonymous = Routes through overlay guards to reduce observer correlation; throughput is intentionally lower.
connect-protection-lan-mesh = Keeps traffic on the local mesh segment for nearby devices without public discovery.
connect-protection-field = Selects the E0 parcel plane and constrained relay behavior; live media and TUN VPN are unavailable.
connect-protection-deep-space = Selects asynchronous contact windows and deep-space delivery; full-duplex media is not offered.
connect-select-preset = Select preset { $preset }
connect-preset-changed = Preset preview set to { $preset }.
connect-preset-applied = Preset applied: { $preset }.
peers-title = Peers & Requests
peers-intro = Pending capability delegations appear as effect previews with provenance and scoped revocation.
peers-summary-card = Peer summary
requests-title = Pending delegation inbox
requests-intro = Review the effect, provenance chain, and scope before granting authority. Reviewing a request never reveals a raw token.
requests-empty = No pending delegation requests.
delegation-count = { $count ->
    [one] { $count } pending delegation
   *[other] { $count } pending delegations
}
delegation-card-label = Delegation request from { $requester }
granted-by = { $name } { $gender ->
    [masculine] (he/him)
    [feminine] (she/her)
   *[other] (they/them)
}
delegation-effect-preview = Effect preview
delegation-effect-read-files = May read { $resource } until { $expires }.
delegation-effect-send-media = May send and receive { $resource } until { $expires }.
delegation-effect-write-site = May publish updates to { $resource } until { $expires }.
expires-relative = Expires { $relative }.
delegation-provenance = Provenance chain
provenance-root = Root session: { $signer }
provenance-device = Device delegation: { $signer }
provenance-plugin = Plugin request: { $signer }
delegation-scopes = Scoped capabilities
delegation-no-raw = Raw tokens and key material are never displayed here.
request-developer-disclosure = Developer disclosure (encodings and CIDs)
request-encoding = Encoding
request-cid = CID
request-byte-range = Byte range
delegation-revoke = Revoke this delegation
delegation-revoked-status = Delegation revoked; future use is blocked immediately.
delegation-revoke-failed = The daemon did not revoke this delegation.
delegation-revoked-count = { $count ->
    [one] { $count } delegation revoked in this session.
   *[other] { $count } delegations revoked in this session.
}
transfers-title = Transfers
workloads-caption = Supervised workloads
workloads-empty = No workloads of this kind.
workload-id = Identifier
workload-kind = Kind
workload-state = State
workload-cause = Terminal cause
workload-restarts = Restarts
sites-title = Sites
sites-config-card = Site configuration provenance
media-title = Media
media-sessions-card = Media sessions
media-sessions-caption = Observed media sessions
media-session = Session
media-kind = Kind
media-state = State
media-bitrate = Bitrate (bps)
plugins-title = Plugins
plugins-accounting-card = Plugin token scope and resource accounting
plugins-accounting-intro = Each plugin runs with a scoped token and explicit fuel, memory, and disk accounting.
plugins-accounting-caption = Plugin accounting
plugin-token-scope = Token scope
plugin-memory = Memory
plugin-disk = Disk
plugin-fuel = { $fuel } fuel
plugin-scope-read = read-only
plugin-accounting-unavailable = Plugin accounting is unavailable.
network-title = Network
network-config-card = Effective network, routing, resolver, and VPN keys
network-config-caption = Network configuration with provenance
network-kill-switch-card = Kill switch
network-kill-switch = Kill switch
network-kill-switch-explainer = The kill switch is bound to tunnel liveness and repairs firewall state on reconnect.
network-kill-switch-on = Kill switch enabled in this proposal.
network-kill-switch-off = Kill switch disabled in this proposal.
network-emergency-card = Emergency stop
network-emergency-stop = Emergency stop
network-emergency-confirm = I confirm emergency stop may tear down tunnels and restore host networking.
network-emergency-complete = Emergency stop completed.
network-emergency-incomplete = Emergency stop finished with incomplete steps.
network-plan-card = Plan and apply configuration
network-plan-diff = Desired TOML patch
network-plan-button = Plan configuration
network-plan-ready = Configuration plan ready for review.
network-plan-missing = Plan a configuration change before applying it.
network-plan-generations = Generation
network-plan-airtime = Predicted airtime
network-airtime-ms = { $value } ms
network-plan-torn-sessions = Torn-down sessions
network-plan-torn-tunnels = Torn-down tunnels
network-plan-envelopes = Affected envelopes
network-plan-suite = Suite implications
network-plan-contact = Contact-plan implications
network-plan-changes = Typed config changes
network-plan-class = Class
network-plan-kind = Kind
network-plan-old = Previous value
network-plan-new = New value
network-confirm-apply = I reviewed the plan and confirm applying it.
network-apply-button = Apply configuration
network-applied = Configuration applied at generation { $generation }.
operation-latest-card = Latest operation
operation-id = Operation
operation-kind = Kind
operation-state = State
operation-progress = Progress
policy-title = Policy
policy-intro = Effective policy bundle provenance and cryptographic suite status.
policy-suite-card = Suite status
crypto-suite-id = Suite ID
crypto-suite-state = Suite state
policy-provenance = Policy provenance
policy-config-card = Policy configuration entries
policy-config-caption = Policy keys with provenance
resilience-title = Resilience
resilience-intro = Delivery mode, contact plan, and bounded-link delivery estimates.
resilience-config-card = Resilience and contact-plan configuration
resilience-config-caption = Resilience keys with provenance
resilience-estimates-card = Delivery estimates
resilience-delivery-caption = Transfer delivery estimates
resilience-eta = Expected delivery
resilience-no-estimates = No transfer estimates are available.
resilience-contact-card = Contact plan state
resilience-contact-window = Contact window
diagnostics-title = Diagnostics
diagnostics-intro = Inspect qlog events, verify the link budget, run the leak test, review a redacted support bundle, and use doctor repair.
diagnostics-qlog = qlog viewer
diagnostics-qlog-caption = Bounded log tail
diagnostics-sequence = Sequence
diagnostics-time = Time
diagnostics-level = Level
diagnostics-message = Message
diagnostics-link-budget = Link budget
diagnostics-link-budget-caption = Link budget and resilience keys
diagnostics-airtime = Airtime
diagnostics-duty-cycle = Duty cycle
diagnostics-leak-test = Resolver leak test
diagnostics-run-leak-test = Run leak test
diagnostics-leak-not-run = Leak test has not been run in this session.
diagnostics-leak-clean = Leak test passed: resolver traffic is contained.
diagnostics-leak-leaking = Leak test failed: one or more containment checks did not pass.
diagnostics-support-bundle = Support bundle review
diagnostics-redacted = Redacted by default: key material, tokens, plaintext payloads, and peer addresses.
diagnostics-review-bundle = I reviewed the redacted support bundle before export.
diagnostics-export-bundle = Export support bundle
diagnostics-bundle-exported = Support bundle exported to { $path }.
diagnostics-bundle-export-blocked = Review the redacted support bundle before export.
diagnostics-doctor = Doctor
diagnostics-doctor-inspect = Inspect network state
diagnostics-doctor-repair = Repair network state
diagnostics-confirm-repair = I confirm doctor repair may modify host network state.
diagnostics-doctor-ready = Doctor result updated.
diagnostics-doctor-not-run = Doctor has not been run in this session.
diagnostics-healthy = Healthy
diagnostics-restored = Restored from journal
diagnostics-restored-generation = Restored generation
diagnostics-orphan-routes = Orphan routes removed
settings-title = Settings
settings-intro = Schema-driven settings with the complete provenance chain from compiled defaults to session overrides.
settings-schema-form = Schema-driven settings form
settings-save-preview = Stage settings preview
settings-saved-preview = Settings preview staged; use Network plan/apply to apply changes.
settings-save = Save settings
settings-saved = Settings saved.
settings-provenance = Provenance chain
settings-provenance-caption = Value provenance
settings-value = Effective value
settings-key = Key
settings-all-provenance = All effective key provenance
settings-all-caption = Complete configuration explanation
settings-no-provenance = No effective value is available for this key.
docs-title = Docs
docs-version = Pinned documentation for build { $version }.
docs-toc-label = Documentation sections
docs-intro = Versioned in-app documentation at build-pinned anchors.
docs-pinned-anchor = Showing pinned anchor: { $anchor }
diagnostics-update = Signed release update
diagnostics-update-intro = Verify a signed release manifest and apply its artifact through the daemon A/B slots. Plan checks signatures, channel, anti-rollback counter, and digests before any slot changes.
diagnostics-update-manifest = Signed manifest JSON
diagnostics-update-manifest-required = Enter the signed release manifest JSON before planning.
diagnostics-update-artifact = Artifact path on daemon host
diagnostics-update-artifact-required = Enter the local artifact path on the daemon host before applying.
diagnostics-update-plan-button = Plan update
diagnostics-update-plan-missing = Plan a signed release update before applying it.
diagnostics-update-plan-stale = The manifest changed after planning; plan the update again.
diagnostics-update-plan-ready = Update plan ready for { $release }.
diagnostics-update-plan-result = Verified update plan
diagnostics-update-result = Update result
diagnostics-update-release = Release
diagnostics-update-channel = Channel
diagnostics-update-action = Action
diagnostics-update-stored-counter = Stored counter
diagnostics-update-proposed-counter = Proposed counter
diagnostics-update-health-check = Health check required
diagnostics-update-current-release = Current release
diagnostics-update-none = None
diagnostics-update-diff = Plan diff
diagnostics-update-field = Field
diagnostics-update-previous = Previous
diagnostics-update-next = Proposed
diagnostics-update-confirm = I reviewed the plan and confirm slot activation or rollback.
diagnostics-update-apply-button = Apply update
diagnostics-update-applied = Update activated in slot { $slot } as { $release } counter { $counter }.
diagnostics-update-rolled-back = Update rolled back; slot { $slot } failed health checks. Cause: { $cause }.
diagnostics-update-activated = Activated
diagnostics-update-slot = Slot
diagnostics-update-release-id = Release ID
diagnostics-update-counter = Counter
diagnostics-update-previous-release = Previous release
diagnostics-update-cause = Cause
diagnostics-update-unknown-cause = unknown cause
diagnostics-system = Service diagnostics
diagnostics-service = Active service
diagnostics-process = Process
diagnostics-state-dir = State directory
diagnostics-session-file = Session file
diagnostics-workloads-count = Workloads
diagnostics-subscribers = Event subscribers
diagnostics-telemetry = Telemetry mode
diagnostics-qlog-counters = qlog retention
diagnostics-subsystems = Subsystems
diagnostics-subsystem = Subsystem
diagnostics-status = Status
diagnostics-detail = Detail
diagnostics-metrics = Metrics
diagnostics-metrics-caption = Collected service, runtime, update, and OS metrics
diagnostics-metric = Metric
diagnostics-labels = Labels
diagnostics-sources = Applications and sources
diagnostics-sources-intro = Aggregate view of the desktop shell, daemon, role services, and optional configured service probes.
diagnostics-shell = Desktop shell
diagnostics-probes = Service probes
diagnostics-probes-count = Configured probes
diagnostics-no-probes = No external service probes are configured.
diagnostics-probe = Service
diagnostics-update-source = Update source configured
diagnostics-update-manifest-url = Signed manifest URL
diagnostics-update-artifact-url = Artifact URL on daemon host
diagnostics-update-source-exclusive = Use either signed manifest JSON or a manifest URL, not both.
diagnostics-update-artifact-exclusive = Use either an artifact path or an artifact URL, not both.
diagnostics-support-prepare = Prepare redacted bundle
diagnostics-support-preview = Redacted bundle preview
diagnostics-support-digest = Digest (SHA-384)
diagnostics-support-artifacts = Artifacts
diagnostics-support-redactions = Redactions
diagnostics-support-ready = Ready for approval
diagnostics-support-reviewer = Reviewer
diagnostics-support-reviewer-required = Enter the reviewer identifier before writing the bundle.
diagnostics-support-write = Write approved bundle
diagnostics-support-written = Approved bundle written
diagnostics-support-output = Output directory
diagnostics-support-manifest = Manifest path
diagnostics-support-preview-ready = Support bundle preview prepared for review.
diagnostics-support-preview-required = Prepare a redacted support bundle before writing it.
diagnostics-support-written-ready = Approved support bundle written to the state directory.
settings-kind = Kind
settings-default = Default
settings-no-changes = Change at least one setting before staging.
settings-invalid-value = Invalid value for { $key }.
settings-staged = Staged value: { $value }
transfer-id = Transfer ID
transfer-state = State
transfer-progress = Progress
diagnostics-none = No entries available.
plugin-fuel-header = Fuel
plan-stale = Inputs changed while planning; plan again.
radio-card = External radio modem
radio-card-caption = Radio subsystem and configuration

messages-card = Messages
messages-intro = Send across envelopes automatically. Constrained E0 links queue store-and-forward parcels, broadband links use direct streams, and relays convert between them.
messages-local-id = Local identity
messages-store-location = Store-and-forward location
messages-store-usage = Store-and-forward usage
messages-destination-label = Destination
messages-body-label = Message
messages-expiry = Store-and-forward expiry
messages-expiry-label = Expiry override (seconds, 0 = default)
messages-send = Send message
messages-required = Enter a destination and message body before sending.
messages-sent = Message { $id } queued over { $envelope }.
messages-empty = No messages yet.
messages-caption = Inbound, outbound, and relayed messages
messages-direction = Direction
messages-source = Source
messages-destination = Destination
messages-envelope = Envelope
messages-status = Status
messages-body = Body

diagnostics-fastpath-sessions = Fast-path tunnels
diagnostics-fastpath-caption = Authenticated QUIC sessions
diagnostics-fastpath-session = Session
diagnostics-fastpath-path = Path
diagnostics-fastpath-remote = Remote
diagnostics-fastpath-tun = TUN
diagnostics-fastpath-datagrams = Datagrams to/from QUIC

diagnostics-mesh-paths = Mesh paths
diagnostics-mesh-paths-caption = Learned next-hop routes
diagnostics-mesh-destination = Destination
diagnostics-mesh-next-hop = Next hop
diagnostics-mesh-interface = Interface
diagnostics-mesh-hops = Hops
diagnostics-mesh-expires = Expires (ms)

diagnostics-resource-transfers = Resource transfers
diagnostics-resource-transfers-caption = Constrained resource progress
diagnostics-resource-id = Resource
diagnostics-resource-direction = Direction
diagnostics-resource-state = State
diagnostics-resource-progress = Chunks
diagnostics-resource-bytes = Bytes

diagnostics-telemetry-consent = Telemetry consent
diagnostics-telemetry-active = Active
diagnostics-telemetry-private = Private export
diagnostics-telemetry-public = Public publication
diagnostics-telemetry-fields = Public fields
diagnostics-telemetry-expires = Expires (ms)
diagnostics-telemetry-digest = Scope digest
diagnostics-telemetry-enable-private = Enable private export
diagnostics-telemetry-enable-public = Enable public publication
diagnostics-telemetry-fields-input = Public fields (comma-separated)
diagnostics-telemetry-expires-at = Consent expires (ms)
diagnostics-telemetry-authorization-expires = Authorization expires (ms)
diagnostics-telemetry-step-up = Owner step-up confirmed
diagnostics-telemetry-grant = Grant consent
diagnostics-telemetry-revoke = Revoke consent
diagnostics-telemetry-granted = Telemetry consent granted
diagnostics-telemetry-revoked = Telemetry consent revoked
diagnostics-telemetry-step-up-required = Owner step-up confirmation is required

diagnostics-support-inbox = Support inbox
diagnostics-support-inbox-id = Inbox ID
diagnostics-support-pending = Pending bundles
diagnostics-support-invites = Active invites
diagnostics-support-readers = Authorized readers

diagnostics-support-recipient = Recipient reader ID
diagnostics-support-code = Verification code
diagnostics-support-ttl-hours = Lifetime (hours)
diagnostics-support-invite-create = Create invite
diagnostics-support-invite-created = Invite created
diagnostics-support-reader-id = Reader ID
diagnostics-support-reader-scopes = Scopes (comma-separated)
diagnostics-support-reader-authorize = Authorize reader
diagnostics-support-reader-authorized = Reader authorized
diagnostics-support-reader-revoke = Revoke reader
diagnostics-support-reader-revoked = Reader revoked
diagnostics-telemetry-ingest = Telemetry ingest
diagnostics-telemetry-ingest-running = Running
diagnostics-telemetry-ingest-listen = Listen
diagnostics-telemetry-ingest-window = Window (ms)
diagnostics-telemetry-ingest-threshold = Threshold
diagnostics-telemetry-ingest-requests = Requests
diagnostics-telemetry-ingest-accepted = Accepted
diagnostics-telemetry-ingest-rejected = Rejected

diagnostics-support-bundle-id = Bundle ID
diagnostics-support-bundle-list = List bundles
diagnostics-support-bundle-read = Read bundle
diagnostics-support-bundle-read-state = Read
diagnostics-support-bundle-sender = Sender
diagnostics-support-bundle-size = Size
diagnostics-support-bundle-envelope = Agent bundle envelope
diagnostics-support-bundle-digest = Digest
diagnostics-support-bundle-untrusted = Untrusted content
diagnostics-support-bundle-tools = Tool calls allowed
diagnostics-support-bundle-respond = Reply allowed
diagnostics-support-bundle-notice = Notice

setup-title = Set up this node
setup-progress = { $completed } of { $total } first steps complete.
setup-done = Done
setup-todo = To do
setup-step-role = Confirm your role and preset
setup-step-check = Run a connection check
setup-step-contact = Add a trusted contact
setup-step-message = Send your first message
setup-open-connect = Open Connect
setup-open-people = Open People
setup-open-messages = Open messages
setup-run-check = Check now
setup-dismiss = Hide setup guide
setup-dismissed = Setup guide hidden.
setup-show = Show setup guide
setup-shown = Setup guide shown.

connection-check-title = Check connection
connection-check-run = Check connection
connection-check-intro = Runs read-only checks against current daemon diagnostics. Nothing is changed or repaired automatically.
connection-check-done = Connection check complete: { $actions } items need action, { $notices } notes.
connection-check-summary-ok = Everything checked looks ready.
connection-check-summary-notices = No blocking problems found, but review { $notices } notes.
connection-check-summary-actions = { $actions } items need attention. Open the relevant surface below.
check-open-surface = Open
check-status-failed = Node status could not be read. Open Diagnostics and check the daemon logs.
check-suite-ok = Crypto suite { $suite } is { $state }.
check-suite-action = Crypto suite { $suite } is { $state }; review suite status before relying on the node.
check-duty-cycle-ok = Airtime duty cycle is compliant ({ $utilization }% utilized).
check-duty-cycle-action = Airtime duty cycle is not compliant ({ $utilization }% utilized). Review policy and radio settings.
check-doctor-ok = Doctor reports a healthy daemon state.
check-doctor-action = Doctor found issues that may need inspection or repair.
check-doctor-unavailable = Doctor output was unavailable. Open Diagnostics to inspect it directly.
check-leak-ok = Leak test passed all { $total } checks.
check-leak-action = Leak test failed: { $failed }. Review DNS, route, and kill-switch settings.
check-leak-unavailable = Leak test output was unavailable. Run the leak test in Diagnostics.
check-peers-empty = No active peers yet. Share your contact link or add a peer to connect.
check-path-empty = { $count } active peers exist, but no live path has been observed yet.
check-peers-ok = { $count } active peers with { $paths } live paths.
check-telemetry-on = Telemetry sharing is enabled. Review and revoke it if you did not intend to share.
check-telemetry-off = Telemetry is off and no sharing is active.
check-routing = Current routing profile: { $profile }.

privacy-summary-title = Privacy and sharing summary
privacy-summary-intro = A read-only overview of the settings most likely to expose data. Use the links to review or change them.
privacy-telemetry = Telemetry
privacy-kill-switch = VPN kill switch
privacy-routing = Routing profile
privacy-dht = DHT discovery
privacy-resolver = Resolver
privacy-support = Support sharing
privacy-on = On
privacy-off = Off
privacy-unknown = Not reported
privacy-support-value = { $pending } pending bundles, { $readers } authorized readers
privacy-open-diagnostics = Review in Diagnostics
privacy-open-network = Review in Network
privacy-open-connect = Review in Connect

people-title = People
people-intro = Keep friendly names for the peers you talk to and compare a safety number out of band before marking a contact verified. Contacts and verification are local aids and never grant capabilities automatically.
people-your-link = Your contact link
contact-link-copy = Copy link
contact-link-copied = Contact link copied.
contact-link-copy-unavailable = Clipboard is not available in this context.
people-link-explainer = A contact link only shares your endpoint identifier and display name. Anyone can create a link claiming any name, so compare the safety number after connecting.
people-link-unavailable = Your local endpoint identifier is not available yet. Send or receive a message first, then return here for your contact link.
contact-add-link-label = Contact link or peer identifier
contact-add-link-placeholder = Paste p2p://contact?... or a peer identifier
contact-add-petname-label = Friendly name (optional)
contact-add-petname-placeholder = e.g. Mira\u2019s laptop
contact-add-button = Add contact
contact-added = Contact added. Verify the safety number before marking it verified.
contact-updated = Contact updated.
contact-limit = Contact limit reached (4096).
contacts-empty = No contacts yet. Add someone with their contact link or peer identifier.
contact-card-label = Contact { $name }
contact-verified = Verified
contact-unverified = Unverified
contact-blocked = Blocked locally \u2014 sending to this peer is refused in this UI and their messages are hidden here. This is not a network-level block.
contact-claimed-name = Claimed name: { $name } (unverified).
contact-message = Message { $name }
contact-message-action = Message
contact-message-ready = Ready to message { $name }.
contact-verify-action = Verify { $name }
contact-unverify-action = Unverify { $name }
contact-verify = Mark verified
contact-unverify = Mark unverified
contact-block-action = Block { $name }
contact-unblock-action = Unblock { $name }
contact-block = Block
contact-unblock = Unblock
contact-remove-action = Remove { $name }
contact-remove = Remove
contact-marked-verified = Contact marked verified locally.
contact-marked-unverified = Contact marked unverified.
contact-blocked-notice = Contact blocked locally.
contact-unblocked-notice = Contact unblocked.
contact-removed = Contact removed.
contact-blocked-send = This contact is blocked locally. Unblock them before sending a message.
safety-calculating = Calculating safety number\u2026
safety-unavailable = Safety number unavailable in this context.
safety-local-missing = Add a local identifier before comparing.
safety-number-label = Safety number
safety-number-explainer = Compare this number with the other person over a separate trusted channel. Marking verified is a local reminder only; it does not change keys or grant authority.
contact-label = Contact { $name }

profiles-title = Saved connection profiles
profiles-intro = Save named TOML patches for setups you reuse. Loading a profile only fills the Network draft; you must still plan, review, confirm, and apply it.
profiles-empty = No saved profiles yet. Configure a draft below and save it with a name.
profile-card-label = Saved profile { $name }
profile-show-patch = Show TOML patch
profile-load-action = Load { $name } into the draft
profile-load = Load into draft
profile-delete-action = Delete profile { $name }
profile-delete = Delete
profile-loaded = Loaded profile { $name } into the Network draft. Plan configuration to review it before applying.
profile-deleted = Profile { $name } deleted.
profile-name-label = Profile name
profile-name-placeholder = e.g. Travel private
profile-description-label = Description (optional)
profile-save = Save current draft as profile
profile-saved = Profile { $name } saved.
profile-updated = Profile { $name } updated.
profile-limit = Profile limit reached (32).

privacy-offline-pause = Offline pause
pause-title = Offline pause
pause-intro = Pausing stops live frame transport and clears active fast-path and mesh-link sessions while local administration stays available. The pause reason is persisted so a crash or restart cannot silently resume traffic.
pause-status-paused = Paused: { $reason }
pause-status-online = Online
pause-reason-label = Pause reason
pause-reason-placeholder = e.g. maintenance
pause-reason-required = Enter a short reason before pausing.
pause-action = Pause networking
pause-resume-action = Resume networking
pause-notice-paused = Networking paused. Local administration remains available.
pause-notice-resumed = Networking resumed.

plugins-permissions-card = Plugin install and permissions
plugins-permissions-intro = Plugins are deny-by-default WASI 0.3 components. Installation requires a signed manifest, a matching attenuated token, and a role/envelope that allows the plugin surface. This page never grants permissions by itself.
plugins-install-guidance = Stage the signed manifest and wasm component on the daemon host, review the manifest resources, then enable [plugins] in configuration and load the component with its bound token.
plugins-permissions-status = Plugin host
plugins-permissions-enabled = Enabled
plugins-permissions-disabled = Disabled
plugins-permissions-unreported = Not reported
plugins-permissions-worlds = Component worlds: HTTP service, HTTP middleware, chat, and blob storage.
plugins-permissions-limits = Configured resource caps
plugins-permissions-open-settings = Review plugin settings

workspace-extras-card = Sharing and sync folders
workspace-extras-intro = Keep local descriptors for file/site share links and sync-folder invites. These records are local control-plane metadata; sharing still requires an available target and an authorized peer.
share-links-title = File and site share links
share-kind-label = Target type
share-kind-file = File
share-kind-site = Site
share-target-label = File path or site alias
share-label-label = Label (optional)
share-create = Create share link
share-created = Share link created locally.
share-deleted = Share link deleted.
share-empty = No share links yet.
share-link-explainer = Share links are local p2p descriptors; only share targets you intend to make available.
share-copy = Copy link
share-copied = Share link copied.
sync-folders-title = Sync folders and invites
sync-name-label = Folder name
sync-path-label = Local folder path
sync-policy-label = Conflict policy
sync-policy-prompt = Ask me
sync-policy-prefer-local = Prefer local
sync-policy-prefer-remote = Prefer remote
sync-add = Add sync folder
sync-created = Sync folder added.
sync-deleted = Sync folder deleted.
sync-invite-rotated = Sync invite rotated.
sync-empty = No sync folders yet.
sync-invite-copy = Copy invite
sync-invite-copied = Sync invite copied.
sync-rotate = Rotate invite
sync-conflicts-title = Conflict queue
sync-conflicts-empty = No sync conflicts recorded.
sync-conflict-resolved = Sync conflict marked resolved locally.
sync-resolve = Mark resolved
sync-resolved = Resolved
sync-unresolved = Unresolved

dns-card = Local DNS stub and blocklists
dns-intro = The local UDP stub answers blocked domains with NXDOMAIN and forwards allowed queries to the configured upstream when available. Allowlist entries override blocklist entries.
dns-status = Stub status
dns-enabled = Enabled
dns-disabled = Disabled
dns-listen = Listen address
dns-upstream = Upstream
dns-queries = Queries
dns-blocked = Blocked
dns-forwarded = Forwarded
dns-errors = Errors
dns-entries = Rule entries
dns-blocklist-label = Blocklist
dns-allowlist-label = Allowlist (overrides blocklist)
dns-update = Save DNS rules
dns-updated = DNS rules saved.
dns-stub-none = none

plugins-installed-title = Installed plugins
plugins-installed-empty = No plugins installed yet.
plugins-installed-id = Plugin ID
plugins-installed-status = Status
plugins-install-path-manifest = Signed manifest path
plugins-install-path-wasm = Wasm component path
plugins-install-token-chain = Delegation chain (hex, one per line)
plugins-install-confirm = I reviewed the signed manifest and scoped delegation chain
plugins-install-button = Install and start plugin
plugins-installed-notice = Plugin { $id } installed and started.
plugins-install-required = Fill in the manifest path, component path, and token chain, and confirm review before installing.

share-preview = Preview content
share-preview-notice = Share link { $id } returned { $size } bytes (digest { $digest }).
share-delete = Delete share link
sync-delete = Delete sync folder
diagnostics-support-invite-message = Signed invite message (hex)
sync-resolution-local = resolved locally
emergency-stop-reason = operator emergency stop
validation-peer-length = Contact identifier must be between 1 and 4096 characters.
validation-peer-chars = Contact identifier must not contain control characters or whitespace.
validation-contact-name-required = Contact name is required.
validation-contact-name-length = Contact name must be at most 64 printable characters.
validation-profile-name = Profile name must be between 1 and 48 printable characters.
validation-profile-description = Profile description must be at most 160 printable characters.
validation-profile-toml-empty = Profile TOML must be non-empty.
validation-profile-toml-size = Profile TOML is too large.
validation-profile-toml-control = Profile TOML must not contain control characters.
validation-profile-toml-secrets = Profiles cannot contain secrets.
validation-profile-toml-unsupported = Profile TOML contains an unsupported line.
validation-profile-toml-section = Profile TOML section header is invalid.
validation-profile-toml-key = Profile TOML key is invalid.
validation-profile-toml-role = Profiles cannot change the node role or contain secrets.
validation-profile-toml-line = Profile TOML line is too long.
validation-contact-link-empty = Paste a contact link or peer identifier.
validation-contact-link-malformed = Contact link is malformed.
validation-contact-link = Link is not a p2p contact link.
`,fr:`# Machine-generated translation; pending human review.
# quantlinks control plane UI catalog (fr)
app-title = plan de contr\xF4le quantlinks
skip-content = Aller au contenu principal
nav-label = Navigation principale
nav-overview = Vue d\u2019ensemble
nav-connect = Connexion
nav-peers-requests = Pairs et demandes
nav-transfers = Transferts
nav-sites = Sites
nav-media = M\xE9dias
nav-plugins = Greffons
nav-network = R\xE9seau
nav-policy = Politique
nav-resilience = R\xE9silience
nav-diagnostics = Diagnostics
nav-settings = Param\xE8tres
nav-docs = Documentation
locale-label = Langue
locale-en = English
locale-fr = Fran\xE7ais
locale-zh-CN = \u7B80\u4F53\u4E2D\u6587
locale-ar = \u0627\u0644\u0639\u0631\u0628\u064A\u0629
locale-es = Espa\xF1ol
locale-pseudo = Pseudo-locale
locale-changed = Langue modifi\xE9e.
help-link-aria = Ouvrir l\u2019aide pour { $control }
loading = Chargement des donn\xE9es du plan de contr\xF4le\u2026
refresh = Actualiser
refreshed = \xC9tat actualis\xE9.
confirm-required = Une confirmation est requise avant cette action.
yes = Oui
no = Non
compliant = conforme
non-compliant = non conforme
contact-window-active = active
contact-window-closed = ferm\xE9e
footer-renderer-boundary = Le moteur de rendu est un client sans privil\xE8ges : aucune cl\xE9 n\u2019est d\xE9tenue ici et tous les appels passent par l\u2019interface locale net-api.
footer-build = Build { $version } \xB7 documentation int\xE9gr\xE9e versionn\xE9e
connection-status-aria = \xC9tat de connexion : { $state }
connection-direct = Directe
connection-relay = Relais
connection-degraded = D\xE9grad\xE9e
connection-blocked = Bloqu\xE9e
overview-title = Vue d\u2019ensemble
overview-intro = R\xF4le du n\u0153ud, pr\xE9r\xE9glage actif, \xE9tat de la suite et t\xE9l\xE9m\xE9trie des chemins en direct depuis l\u2019API de gestion locale.
overview-status-card = \xC9tat du n\u0153ud
overview-role = R\xF4le
overview-preset = Pr\xE9r\xE9glage actif
overview-generation = G\xE9n\xE9ration de configuration
overview-envelope = Enveloppe
overview-connection = Connexion
overview-peers = Pairs
active-peers = { $count ->
    [one] { $count } pair actif
   *[other] { $count } pairs actifs
}
overview-queue = Profondeur de file
overview-airtime = Utilisation du temps d\u2019antenne
overview-suite = Suite
overview-contact-window = Fen\xEAtre de contact
overview-duty-cycle = \xC9tat du cycle de service : { $state }.
overview-paths = D\xE9bit et RTT par chemin
overview-paths-caption = Chemins de pairs actifs
overview-no-paths = Aucun \xE9v\xE9nement de chemin de pair observ\xE9.
overview-peer = Pair
overview-path = Chemin
overview-kind = Type
overview-rtt = RTT
overview-throughput = D\xE9bit
connect-title = Connexion
connect-description = Choisissez un pr\xE9r\xE9glage d\u2019intention. Chaque pr\xE9r\xE9glage explique ce qu\u2019il prot\xE8ge et ce qu\u2019il expose avant toute planification.
connect-preset-label = Pr\xE9r\xE9glage
connect-presets-card = Pr\xE9r\xE9glages d\u2019intention
connect-preset-fast-transfer = Transfert rapide
connect-preset-private-browse = Navigation priv\xE9e
connect-preset-anonymous = Anonyme
connect-preset-lan-mesh = Maillage local
connect-preset-field = Terrain
connect-preset-deep-space = Espace lointain
connect-protection-fast-transfer = Maximise le d\xE9bit avec QUIC direct et multichemin tout en r\xE9v\xE9lant les adresses des pairs directs.
connect-protection-private-browse = Isole le trafic superpos\xE9 du DNS public et l\u2019achemine via des pairs de confiance.
connect-protection-anonymous = Achemine par des gardes superpos\xE9s pour r\xE9duire la corr\xE9lation par observation ; le d\xE9bit est volontairement r\xE9duit.
connect-protection-lan-mesh = Garde le trafic sur le segment de maillage local sans d\xE9couverte publique.
connect-protection-field = S\xE9lectionne le plan de parcelles E0 et le comportement de relais contraint ; les m\xE9dias en direct et le VPN TUN sont indisponibles.
connect-protection-deep-space = S\xE9lectionne des fen\xEAtres de contact asynchrones et une livraison espace lointain ; les m\xE9dias bidirectionnels ne sont pas propos\xE9s.
connect-select-preset = S\xE9lectionner le pr\xE9r\xE9glage { $preset }
connect-preset-changed = Aper\xE7u du pr\xE9r\xE9glage d\xE9fini sur { $preset }.
connect-preset-applied = Pr\xE9r\xE9glage appliqu\xE9 : { $preset }.
peers-title = Pairs et demandes
peers-intro = Les d\xE9l\xE9gations de capacit\xE9s en attente s\u2019affichent sous forme d\u2019aper\xE7us d\u2019effet avec provenance et r\xE9vocation limit\xE9e.
peers-summary-card = R\xE9sum\xE9 des pairs
requests-title = Bo\xEEte de r\xE9ception des d\xE9l\xE9gations
requests-intro = Examinez l\u2019effet, la cha\xEEne de provenance et la port\xE9e avant d\u2019accorder l\u2019autorit\xE9. L\u2019examen d\u2019une demande ne r\xE9v\xE8le jamais de jeton brut.
requests-empty = Aucune demande de d\xE9l\xE9gation en attente.
delegation-count = { $count ->
    [one] { $count } d\xE9l\xE9gation en attente
   *[other] { $count } d\xE9l\xE9gations en attente
}
delegation-card-label = Demande de d\xE9l\xE9gation de { $requester }
granted-by = { $name } { $gender ->
    [masculine] (il/lui)
    [feminine] (elle/elle)
   *[other] (iel)
}
delegation-effect-preview = Aper\xE7u de l\u2019effet
delegation-effect-read-files = Peut lire { $resource } jusqu\u2019\xE0 { $expires }.
delegation-effect-send-media = Peut envoyer et recevoir { $resource } jusqu\u2019\xE0 { $expires }.
delegation-effect-write-site = Peut publier des mises \xE0 jour vers { $resource } jusqu\u2019\xE0 { $expires }.
expires-relative = Expire { $relative }.
delegation-provenance = Cha\xEEne de provenance
provenance-root = Session racine : { $signer }
provenance-device = D\xE9l\xE9gation d\u2019appareil : { $signer }
provenance-plugin = Demande de greffon : { $signer }
delegation-scopes = Capacit\xE9s limit\xE9es
delegation-no-raw = Les jetons bruts et le mat\xE9riel de cl\xE9 ne sont jamais affich\xE9s ici.
request-developer-disclosure = Divulgation d\xE9veloppeur (encodages et CID)
request-encoding = Encodage
request-cid = CID
request-byte-range = Plage d\u2019octets
delegation-revoke = R\xE9voquer cette d\xE9l\xE9gation
delegation-revoked-status = D\xE9l\xE9gation r\xE9voqu\xE9e ; toute utilisation future est imm\xE9diatement bloqu\xE9e.
delegation-revoke-failed = Le d\xE9mon n\u2019a pas r\xE9voqu\xE9 cette d\xE9l\xE9gation.
delegation-revoked-count = { $count ->
    [one] { $count } d\xE9l\xE9gation r\xE9voqu\xE9e dans cette session.
   *[other] { $count } d\xE9l\xE9gations r\xE9voqu\xE9es dans cette session.
}
transfers-title = Transferts
workloads-caption = Charges de travail supervis\xE9es
workloads-empty = Aucune charge de travail de ce type.
workload-id = Identifiant
workload-kind = Type
workload-state = \xC9tat
workload-cause = Cause terminale
workload-restarts = Red\xE9marrages
sites-title = Sites
sites-config-card = Provenance de la configuration des sites
media-title = M\xE9dias
media-sessions-card = Sessions multim\xE9dias
media-sessions-caption = Sessions multim\xE9dias observ\xE9es
media-session = Session
media-kind = Type
media-state = \xC9tat
media-bitrate = D\xE9bit (bit/s)
plugins-title = Greffons
plugins-accounting-card = Port\xE9e du jeton et comptabilit\xE9 des ressources des greffons
plugins-accounting-intro = Chaque greffon s\u2019ex\xE9cute avec un jeton limit\xE9 et une comptabilit\xE9 explicite du carburant, de la m\xE9moire et du disque.
plugins-accounting-caption = Comptabilit\xE9 des greffons
plugin-token-scope = Port\xE9e du jeton
plugin-memory = M\xE9moire
plugin-disk = Disque
plugin-fuel = { $fuel } carburant
plugin-scope-read = lecture seule
plugin-accounting-unavailable = La comptabilit\xE9 du greffon est indisponible.
network-title = R\xE9seau
network-config-card = Cl\xE9s r\xE9seau, routage, r\xE9solveur et VPN effectives
network-config-caption = Configuration r\xE9seau avec provenance
network-kill-switch-card = Interrupteur de s\xE9curit\xE9
network-kill-switch = Interrupteur de s\xE9curit\xE9
network-kill-switch-explainer = L\u2019interrupteur est li\xE9 \xE0 la vivacit\xE9 du tunnel et r\xE9pare l\u2019\xE9tat du pare-feu \xE0 la reconnexion.
network-kill-switch-on = Interrupteur activ\xE9 dans cette proposition.
network-kill-switch-off = Interrupteur d\xE9sactiv\xE9 dans cette proposition.
network-emergency-card = Arr\xEAt d\u2019urgence
network-emergency-stop = Arr\xEAt d\u2019urgence
network-emergency-confirm = Je confirme que l\u2019arr\xEAt d\u2019urgence peut d\xE9monter les tunnels et restaurer le r\xE9seau h\xF4te.
network-emergency-complete = Arr\xEAt d\u2019urgence termin\xE9.
network-emergency-incomplete = Arr\xEAt d\u2019urgence termin\xE9 avec des \xE9tapes incompl\xE8tes.
network-plan-card = Planifier et appliquer la configuration
network-plan-diff = Correctif TOML souhait\xE9
network-plan-button = Planifier la configuration
network-plan-ready = Plan de configuration pr\xEAt \xE0 \xEAtre examin\xE9.
network-plan-missing = Planifiez une modification de configuration avant de l\u2019appliquer.
network-plan-generations = G\xE9n\xE9ration
network-plan-airtime = Temps d\u2019antenne pr\xE9vu
network-airtime-ms = { $value } ms
network-plan-torn-sessions = Sessions ferm\xE9es
network-plan-torn-tunnels = Tunnels ferm\xE9s
network-plan-envelopes = Enveloppes concern\xE9es
network-plan-suite = Implications de suite
network-plan-contact = Implications du plan de contact
network-plan-changes = Modifications de configuration typ\xE9es
network-plan-class = Classe
network-plan-kind = Type
network-plan-old = Valeur pr\xE9c\xE9dente
network-plan-new = Nouvelle valeur
network-confirm-apply = Je confirme avoir examin\xE9 le plan et j\u2019autorise son application.
network-apply-button = Appliquer la configuration
network-applied = Configuration appliqu\xE9e \xE0 la g\xE9n\xE9ration { $generation }.
operation-latest-card = Derni\xE8re op\xE9ration
operation-id = Op\xE9ration
operation-kind = Type
operation-state = \xC9tat
operation-progress = Progression
policy-title = Politique
policy-intro = Provenance du paquet de politique effectif et \xE9tat de la suite cryptographique.
policy-suite-card = \xC9tat de la suite
crypto-suite-id = ID de suite
crypto-suite-state = \xC9tat de la suite
policy-provenance = Provenance de la politique
policy-config-card = Entr\xE9es de configuration de politique
policy-config-caption = Cl\xE9s de politique avec provenance
resilience-title = R\xE9silience
resilience-intro = Mode de livraison, plan de contact et estimations de livraison sur lien contraint.
resilience-config-card = Configuration de r\xE9silience et de plan de contact
resilience-config-caption = Cl\xE9s de r\xE9silience avec provenance
resilience-estimates-card = Estimations de livraison
resilience-delivery-caption = Estimations de livraison des transferts
resilience-eta = Livraison pr\xE9vue
resilience-no-estimates = Aucune estimation de transfert disponible.
resilience-contact-card = \xC9tat du plan de contact
resilience-contact-window = Fen\xEAtre de contact
diagnostics-title = Diagnostics
diagnostics-intro = Consultez les \xE9v\xE9nements qlog, v\xE9rifiez le budget de liaison, ex\xE9cutez le test de fuite, examinez un paquet d\u2019assistance caviard\xE9 et utilisez la r\xE9paration doctor.
diagnostics-qlog = Visionneuse qlog
diagnostics-qlog-caption = Fin de journal born\xE9e
diagnostics-sequence = S\xE9quence
diagnostics-time = Heure
diagnostics-level = Niveau
diagnostics-message = Message
diagnostics-link-budget = Budget de liaison
diagnostics-link-budget-caption = Budget de liaison et cl\xE9s de r\xE9silience
diagnostics-airtime = Temps d\u2019antenne
diagnostics-duty-cycle = Cycle de service
diagnostics-leak-test = Test de fuite du r\xE9solveur
diagnostics-run-leak-test = Ex\xE9cuter le test de fuite
diagnostics-leak-not-run = Le test de fuite n\u2019a pas \xE9t\xE9 ex\xE9cut\xE9 dans cette session.
diagnostics-leak-clean = Test de fuite r\xE9ussi : le trafic du r\xE9solveur est contenu.
diagnostics-leak-leaking = \xC9chec du test de fuite : un ou plusieurs contr\xF4les de confinement ont \xE9chou\xE9.
diagnostics-support-bundle = Examen du paquet d\u2019assistance
diagnostics-redacted = Caviard\xE9 par d\xE9faut : mat\xE9riel de cl\xE9, jetons, charges utiles en clair et adresses des pairs.
diagnostics-review-bundle = J\u2019ai examin\xE9 le paquet d\u2019assistance caviard\xE9 avant l\u2019export.
diagnostics-export-bundle = Exporter le paquet d\u2019assistance
diagnostics-bundle-exported = Paquet d\u2019assistance export\xE9 vers { $path }.
diagnostics-bundle-export-blocked = Examinez le paquet d\u2019assistance caviard\xE9 avant l\u2019export.
diagnostics-doctor = Doctor
diagnostics-doctor-inspect = Inspecter l\u2019\xE9tat r\xE9seau
diagnostics-doctor-repair = R\xE9parer l\u2019\xE9tat r\xE9seau
diagnostics-confirm-repair = Je confirme que la r\xE9paration doctor peut modifier l\u2019\xE9tat r\xE9seau de l\u2019h\xF4te.
diagnostics-doctor-ready = R\xE9sultat doctor mis \xE0 jour.
diagnostics-doctor-not-run = Doctor n\u2019a pas \xE9t\xE9 ex\xE9cut\xE9 dans cette session.
diagnostics-healthy = Sain
diagnostics-restored = Restaur\xE9 depuis le journal
diagnostics-restored-generation = G\xE9n\xE9ration restaur\xE9e
diagnostics-orphan-routes = Routes orphelines supprim\xE9es
settings-title = Param\xE8tres
settings-intro = Param\xE8tres g\xE9n\xE9r\xE9s par sch\xE9ma avec la cha\xEEne de provenance compl\xE8te, des valeurs par d\xE9faut compil\xE9es aux substitutions de session.
settings-schema-form = Formulaire de param\xE8tres g\xE9n\xE9r\xE9 par sch\xE9ma
settings-save-preview = Pr\xE9parer l\u2019aper\xE7u des param\xE8tres
settings-saved-preview = Aper\xE7u des param\xE8tres pr\xE9par\xE9 ; utilisez Plan/Appliquer dans R\xE9seau pour appliquer les modifications.
settings-save = Enregistrer les param\xE8tres
settings-saved = Param\xE8tres enregistr\xE9s.
settings-provenance = Cha\xEEne de provenance
settings-provenance-caption = Provenance de la valeur
settings-value = Valeur effective
settings-key = Cl\xE9
settings-all-provenance = Provenance de toutes les cl\xE9s effectives
settings-all-caption = Explication compl\xE8te de la configuration
settings-no-provenance = Aucune valeur effective n\u2019est disponible pour cette cl\xE9.
docs-title = Documentation
docs-version = Documentation \xE9pingl\xE9e pour la build { $version }.
docs-toc-label = Sections de documentation
docs-intro = Documentation int\xE9gr\xE9e et versionn\xE9e \xE0 des ancres \xE9pingl\xE9es sur la build.
docs-pinned-anchor = Affichage de l\u2019ancre \xE9pingl\xE9e : { $anchor }
diagnostics-update = Mise \xE0 jour sign\xE9e
diagnostics-update-intro = V\xE9rifiez un manifeste de version sign\xE9 et appliquez son artefact via les emplacements A/B du daemon. La planification v\xE9rifie les signatures, le canal, le compteur anti-retour et les empreintes avant toute modification d\u2019emplacement.
diagnostics-update-manifest = JSON du manifeste sign\xE9
diagnostics-update-manifest-required = Saisissez le JSON du manifeste de version sign\xE9 avant de planifier.
diagnostics-update-artifact = Chemin de l\u2019artefact sur l\u2019h\xF4te du daemon
diagnostics-update-artifact-required = Saisissez le chemin local de l\u2019artefact sur l\u2019h\xF4te du daemon avant d\u2019appliquer.
diagnostics-update-plan-button = Planifier la mise \xE0 jour
diagnostics-update-plan-missing = Planifiez une mise \xE0 jour de version sign\xE9e avant de l\u2019appliquer.
diagnostics-update-plan-stale = Le manifeste a chang\xE9 apr\xE8s la planification ; replanifiez la mise \xE0 jour.
diagnostics-update-plan-ready = Plan de mise \xE0 jour pr\xEAt pour { $release }.
diagnostics-update-plan-result = Plan de mise \xE0 jour v\xE9rifi\xE9
diagnostics-update-result = R\xE9sultat de la mise \xE0 jour
diagnostics-update-release = Version
diagnostics-update-channel = Canal
diagnostics-update-action = Action
diagnostics-update-stored-counter = Compteur enregistr\xE9
diagnostics-update-proposed-counter = Compteur propos\xE9
diagnostics-update-health-check = V\xE9rification de sant\xE9 requise
diagnostics-update-current-release = Version active
diagnostics-update-none = Aucun
diagnostics-update-diff = Diff\xE9rences du plan
diagnostics-update-field = Champ
diagnostics-update-previous = Pr\xE9c\xE9dent
diagnostics-update-next = Propos\xE9
diagnostics-update-confirm = J\u2019ai examin\xE9 le plan et je confirme l\u2019activation ou le retour arri\xE8re de l\u2019emplacement.
diagnostics-update-apply-button = Appliquer la mise \xE0 jour
diagnostics-update-applied = Mise \xE0 jour activ\xE9e dans l\u2019emplacement { $slot } en tant que { $release }, compteur { $counter }.
diagnostics-update-rolled-back = Mise \xE0 jour restaur\xE9e ; l\u2019emplacement { $slot } a \xE9chou\xE9 aux contr\xF4les de sant\xE9. Cause : { $cause }.
diagnostics-update-activated = Activ\xE9
diagnostics-update-slot = Emplacement
diagnostics-update-release-id = ID de version
diagnostics-update-counter = Compteur
diagnostics-update-previous-release = Version pr\xE9c\xE9dente
diagnostics-update-cause = Cause
diagnostics-update-unknown-cause = cause inconnue
diagnostics-system = Diagnostics du service
diagnostics-service = Service actif
diagnostics-process = Processus
diagnostics-state-dir = R\xE9pertoire d\u2019\xE9tat
diagnostics-session-file = Fichier de session
diagnostics-workloads-count = Charges de travail
diagnostics-subscribers = Abonn\xE9s aux \xE9v\xE9nements
diagnostics-telemetry = Mode de t\xE9l\xE9m\xE9trie
diagnostics-qlog-counters = R\xE9tention qlog
diagnostics-subsystems = Sous-syst\xE8mes
diagnostics-subsystem = Sous-syst\xE8me
diagnostics-status = \xC9tat
diagnostics-detail = D\xE9tail
diagnostics-metrics = M\xE9triques
diagnostics-metrics-caption = M\xE9triques collect\xE9es du service, du runtime, des mises \xE0 jour et du syst\xE8me
diagnostics-metric = M\xE9trique
diagnostics-labels = \xC9tiquettes
diagnostics-sources = Applications et sources
diagnostics-sources-intro = Vue agr\xE9g\xE9e du shell de bureau, du daemon, des services de r\xF4le et des sondes optionnelles.
diagnostics-shell = Shell de bureau
diagnostics-probes = Sondes de service
diagnostics-probes-count = Sondes configur\xE9es
diagnostics-no-probes = Aucune sonde de service externe n\u2019est configur\xE9e.
diagnostics-probe = Service
diagnostics-update-source = Source de mise \xE0 jour configur\xE9e
diagnostics-update-manifest-url = URL du manifeste sign\xE9
diagnostics-update-artifact-url = URL de l\u2019artefact sur l\u2019h\xF4te du daemon
diagnostics-update-source-exclusive = Utilisez soit le JSON du manifeste sign\xE9, soit une URL de manifeste, pas les deux.
diagnostics-update-artifact-exclusive = Utilisez soit un chemin d\u2019artefact, soit une URL d\u2019artefact, pas les deux.
diagnostics-support-prepare = Pr\xE9parer le paquet caviard\xE9
diagnostics-support-preview = Aper\xE7u du paquet caviard\xE9
diagnostics-support-digest = Empreinte (SHA-384)
diagnostics-support-artifacts = Artefacts
diagnostics-support-redactions = Caviardages
diagnostics-support-ready = Pr\xEAt pour approbation
diagnostics-support-reviewer = R\xE9viseur
diagnostics-support-reviewer-required = Saisissez l\u2019identifiant du r\xE9viseur avant d\u2019\xE9crire le paquet.
diagnostics-support-write = \xC9crire le paquet approuv\xE9
diagnostics-support-written = Paquet approuv\xE9 \xE9crit
diagnostics-support-output = R\xE9pertoire de sortie
diagnostics-support-manifest = Chemin du manifeste
diagnostics-support-preview-ready = Aper\xE7u du paquet d\u2019assistance pr\xEAt pour examen.
diagnostics-support-preview-required = Pr\xE9parez un paquet d\u2019assistance caviard\xE9 avant de l\u2019\xE9crire.
diagnostics-support-written-ready = Paquet d\u2019assistance approuv\xE9 \xE9crit dans le r\xE9pertoire d\u2019\xE9tat.
settings-kind = Type
settings-default = Valeur par d\xE9faut
settings-no-changes = Modifiez au moins un param\xE8tre avant de le pr\xE9parer.
settings-invalid-value = Valeur non valide pour { $key }.
settings-staged = Valeur pr\xE9par\xE9e : { $value }
transfer-id = ID de transfert
transfer-state = \xC9tat
transfer-progress = Progression
diagnostics-none = Aucune entr\xE9e disponible.
plugin-fuel-header = Carburant
plan-stale = Les entr\xE9es ont chang\xE9 pendant la planification ; planifiez \xE0 nouveau.
radio-card = Modem radio externe
radio-card-caption = Sous-syst\xE8me et configuration radio

messages-card = Messages
messages-intro = Envoyez automatiquement selon les enveloppes. Les liens E0 contraints mettent en file les colis de stockage-retransmission, les liens large bande utilisent des flux directs et les relais effectuent la conversion entre eux.
messages-local-id = Identit\xE9 locale
messages-store-location = Emplacement de stockage-retransmission
messages-store-usage = Utilisation du stockage-retransmission
messages-destination-label = Destination
messages-body-label = Message
messages-expiry = Expiration du stockage-retransmission
messages-expiry-label = D\xE9rogation d\u2019expiration (secondes, 0 = valeur par d\xE9faut)
messages-send = Envoyer le message
messages-required = Saisissez une destination et le corps du message avant l\u2019envoi.
messages-sent = Message { $id } mis en file via { $envelope }.
messages-empty = Aucun message pour le moment.
messages-caption = Messages entrants, sortants et relay\xE9s
messages-direction = Direction
messages-source = Source
messages-destination = Destination
messages-envelope = Enveloppe
messages-status = Statut
messages-body = Corps

diagnostics-fastpath-sessions = Tunnels rapides
diagnostics-fastpath-caption = Sessions QUIC authentifi\xE9es
diagnostics-fastpath-session = Session
diagnostics-fastpath-path = Chemin
diagnostics-fastpath-remote = Distant
diagnostics-fastpath-tun = TUN
diagnostics-fastpath-datagrams = Datagrammes vers/depuis QUIC

diagnostics-mesh-paths = Chemins du maillage
diagnostics-mesh-paths-caption = Routes de saut suivant apprises
diagnostics-mesh-destination = Destination
diagnostics-mesh-next-hop = Saut suivant
diagnostics-mesh-interface = Interface
diagnostics-mesh-hops = Sauts
diagnostics-mesh-expires = Expiration (ms)

diagnostics-resource-transfers = Transferts de ressources
diagnostics-resource-transfers-caption = Progression des ressources contraintes
diagnostics-resource-id = Ressource
diagnostics-resource-direction = Sens
diagnostics-resource-state = \xC9tat
diagnostics-resource-progress = Blocs
diagnostics-resource-bytes = Octets

diagnostics-telemetry-consent = Consentement t\xE9l\xE9m\xE9trie
diagnostics-telemetry-active = Actif
diagnostics-telemetry-private = Export priv\xE9
diagnostics-telemetry-public = Publication publique
diagnostics-telemetry-fields = Champs publics
diagnostics-telemetry-expires = Expiration (ms)
diagnostics-telemetry-digest = Empreinte de port\xE9e
diagnostics-telemetry-enable-private = Activer l'export priv\xE9
diagnostics-telemetry-enable-public = Activer la publication publique
diagnostics-telemetry-fields-input = Champs publics (s\xE9par\xE9s par des virgules)
diagnostics-telemetry-expires-at = Expiration du consentement (ms)
diagnostics-telemetry-authorization-expires = Expiration de l'autorisation (ms)
diagnostics-telemetry-step-up = Authentification renforc\xE9e du propri\xE9taire confirm\xE9e
diagnostics-telemetry-grant = Accorder le consentement
diagnostics-telemetry-revoke = R\xE9voquer le consentement
diagnostics-telemetry-granted = Consentement t\xE9l\xE9m\xE9trie accord\xE9
diagnostics-telemetry-revoked = Consentement t\xE9l\xE9m\xE9trie r\xE9voqu\xE9
diagnostics-telemetry-step-up-required = La confirmation d'authentification renforc\xE9e du propri\xE9taire est requise

diagnostics-support-inbox = Bo\xEEte de support
diagnostics-support-inbox-id = ID de bo\xEEte
diagnostics-support-pending = Colis en attente
diagnostics-support-invites = Invitations actives
diagnostics-support-readers = Lecteurs autoris\xE9s

diagnostics-support-recipient = ID du lecteur destinataire
diagnostics-support-code = Code de v\xE9rification
diagnostics-support-ttl-hours = Dur\xE9e de vie (heures)
diagnostics-support-invite-create = Cr\xE9er une invitation
diagnostics-support-invite-created = Invitation cr\xE9\xE9e
diagnostics-support-reader-id = ID du lecteur
diagnostics-support-reader-scopes = Port\xE9es (s\xE9par\xE9es par des virgules)
diagnostics-support-reader-authorize = Autoriser le lecteur
diagnostics-support-reader-authorized = Lecteur autoris\xE9
diagnostics-support-reader-revoke = R\xE9voquer le lecteur
diagnostics-support-reader-revoked = Lecteur r\xE9voqu\xE9
diagnostics-telemetry-ingest = Ingestion de t\xE9l\xE9m\xE9trie
diagnostics-telemetry-ingest-running = En cours
diagnostics-telemetry-ingest-listen = \xC9coute
diagnostics-telemetry-ingest-window = Fen\xEAtre (ms)
diagnostics-telemetry-ingest-threshold = Seuil
diagnostics-telemetry-ingest-requests = Requ\xEAtes
diagnostics-telemetry-ingest-accepted = Accept\xE9es
diagnostics-telemetry-ingest-rejected = Rejet\xE9es

diagnostics-support-bundle-id = ID du lot
diagnostics-support-bundle-list = Lister les lots
diagnostics-support-bundle-read = Lire le lot
diagnostics-support-bundle-read-state = Lu
diagnostics-support-bundle-sender = Exp\xE9diteur
diagnostics-support-bundle-size = Taille
diagnostics-support-bundle-envelope = Enveloppe agent
diagnostics-support-bundle-digest = Empreinte
diagnostics-support-bundle-untrusted = Contenu non fiable
diagnostics-support-bundle-tools = Appels d'outils autoris\xE9s
diagnostics-support-bundle-respond = R\xE9ponse autoris\xE9e
diagnostics-support-bundle-notice = Avis

setup-title = Configurer ce n\u0153ud
setup-progress = { $completed } sur { $total } premi\xE8res \xE9tapes termin\xE9es.
setup-done = Termin\xE9
setup-todo = \xC0 faire
setup-step-role = Confirmez votre r\xF4le et votre pr\xE9r\xE9glage
setup-step-check = Lancer un contr\xF4le de connexion
setup-step-contact = Ajouter un contact de confiance
setup-step-message = Envoyer votre premier message
setup-open-connect = Ouvrir Connecter
setup-open-people = Ouvrir Personnes
setup-open-messages = Ouvrir les messages
setup-run-check = V\xE9rifier maintenant
setup-dismiss = Masquer le guide de configuration
setup-dismissed = Guide de configuration masqu\xE9.
setup-show = Afficher le guide de configuration
setup-shown = Guide de configuration affich\xE9.

connection-check-title = Contr\xF4ler la connexion
connection-check-run = Contr\xF4ler la connexion
connection-check-intro = Ex\xE9cute des contr\xF4les en lecture seule sur les diagnostics actuels du d\xE9mon. Rien n'est modifi\xE9 ni r\xE9par\xE9 automatiquement.
connection-check-done = Contr\xF4le de connexion termin\xE9 : { $actions } \xE9l\xE9ments \xE0 traiter, { $notices } notes.
connection-check-summary-ok = Tous les contr\xF4les semblent pr\xEAts.
connection-check-summary-notices = Aucun probl\xE8me bloquant, mais consultez { $notices } notes.
connection-check-summary-actions = { $actions } \xE9l\xE9ments n\xE9cessitent votre attention. Ouvrez la surface concern\xE9e ci-dessous.
check-open-surface = Ouvrir
check-status-failed = L'\xE9tat du n\u0153ud n'a pas pu \xEAtre lu. Ouvrez Diagnostics et v\xE9rifiez les journaux du d\xE9mon.
check-suite-ok = La suite cryptographique { $suite } est { $state }.
check-suite-action = La suite cryptographique { $suite } est { $state } ; v\xE9rifiez l'\xE9tat de la suite avant de faire confiance au n\u0153ud.
check-duty-cycle-ok = Le cycle de service radio est conforme ({ $utilization } % utilis\xE9).
check-duty-cycle-action = Le cycle de service radio n'est pas conforme ({ $utilization } % utilis\xE9). V\xE9rifiez la politique et les r\xE9glages radio.
check-doctor-ok = Doctor signale un \xE9tat de d\xE9mon sain.
check-doctor-action = Doctor a trouv\xE9 des probl\xE8mes \xE0 inspecter ou r\xE9parer.
check-doctor-unavailable = La sortie de Doctor est indisponible. Ouvrez Diagnostics pour l'inspecter directement.
check-leak-ok = Le test de fuite a r\xE9ussi les { $total } contr\xF4les.
check-leak-action = Le test de fuite a \xE9chou\xE9 : { $failed }. V\xE9rifiez DNS, routes et kill switch.
check-leak-unavailable = La sortie du test de fuite est indisponible. Lancez-le dans Diagnostics.
check-peers-empty = Aucun pair actif pour l'instant. Partagez votre lien de contact ou ajoutez un pair \xE0 connecter.
check-path-empty = { $count } pairs actifs existent, mais aucun chemin actif n'a encore \xE9t\xE9 observ\xE9.
check-peers-ok = { $count } pairs actifs avec { $paths } chemins actifs.
check-telemetry-on = Le partage de t\xE9l\xE9m\xE9trie est activ\xE9. V\xE9rifiez-le et r\xE9voquez-le si vous ne vouliez pas partager.
check-telemetry-off = La t\xE9l\xE9m\xE9trie est d\xE9sactiv\xE9e et aucun partage n'est actif.
check-routing = Profil de routage actuel : { $profile }.

privacy-summary-title = R\xE9sum\xE9 de confidentialit\xE9 et de partage
privacy-summary-intro = Vue en lecture seule des r\xE9glages les plus susceptibles d'exposer des donn\xE9es. Utilisez les liens pour les v\xE9rifier ou les modifier.
privacy-telemetry = T\xE9l\xE9m\xE9trie
privacy-kill-switch = Kill switch VPN
privacy-routing = Profil de routage
privacy-dht = D\xE9couverte DHT
privacy-resolver = R\xE9solveur
privacy-support = Partage de support
privacy-on = Activ\xE9
privacy-off = D\xE9sactiv\xE9
privacy-unknown = Non signal\xE9
privacy-support-value = { $pending } paquets en attente, { $readers } lecteurs autoris\xE9s
privacy-open-diagnostics = Voir dans Diagnostics
privacy-open-network = Voir dans R\xE9seau
privacy-open-connect = Voir dans Connecter

people-title = Personnes
people-intro = Gardez des noms conviviaux pour les pairs avec qui vous \xE9changez et comparez un num\xE9ro de s\xE9curit\xE9 hors ligne avant de marquer un contact comme v\xE9rifi\xE9. Contacts et v\xE9rification sont des aides locales et n'accordent jamais de capacit\xE9s automatiquement.
people-your-link = Votre lien de contact
contact-link-copy = Copier le lien
contact-link-copied = Lien de contact copi\xE9.
contact-link-copy-unavailable = Le presse-papiers est indisponible dans ce contexte.
people-link-explainer = Un lien de contact partage seulement votre identifiant de point de terminaison et votre nom affich\xE9. N'importe qui peut cr\xE9er un lien avec n'importe quel nom ; comparez donc le num\xE9ro de s\xE9curit\xE9 apr\xE8s connexion.
people-link-unavailable = Votre identifiant local de point de terminaison n'est pas encore disponible. Envoyez ou recevez d'abord un message, puis revenez ici pour votre lien de contact.
contact-add-link-label = Lien de contact ou identifiant de pair
contact-add-link-placeholder = Collez p2p://contact?... ou un identifiant de pair
contact-add-petname-label = Nom convivial (facultatif)
contact-add-petname-placeholder = p. ex. ordinateur de Mira
contact-add-button = Ajouter le contact
contact-added = Contact ajout\xE9. V\xE9rifiez le num\xE9ro de s\xE9curit\xE9 avant de le marquer comme v\xE9rifi\xE9.
contact-updated = Contact mis \xE0 jour.
contact-limit = Limite de contacts atteinte (4096).
contacts-empty = Aucun contact pour l'instant. Ajoutez quelqu'un avec son lien de contact ou son identifiant de pair.
contact-card-label = Contact { $name }
contact-verified = V\xE9rifi\xE9
contact-unverified = Non v\xE9rifi\xE9
contact-blocked = Bloqu\xE9 localement \u2014 l'envoi \xE0 ce pair est refus\xE9 dans cette interface et ses messages sont masqu\xE9s ici. Il ne s'agit pas d'un blocage au niveau du r\xE9seau.
contact-claimed-name = Nom d\xE9clar\xE9 : { $name } (non v\xE9rifi\xE9).
contact-message = Message { $name }
contact-message-action = Message
contact-message-ready = Pr\xEAt \xE0 envoyer un message \xE0 { $name }.
contact-verify-action = V\xE9rifier { $name }
contact-unverify-action = D\xE9v\xE9rifier { $name }
contact-verify = Marquer v\xE9rifi\xE9
contact-unverify = Marquer non v\xE9rifi\xE9
contact-block-action = Bloquer { $name }
contact-unblock-action = D\xE9bloquer { $name }
contact-block = Bloquer
contact-unblock = D\xE9bloquer
contact-remove-action = Supprimer { $name }
contact-remove = Supprimer
contact-marked-verified = Contact marqu\xE9 v\xE9rifi\xE9 localement.
contact-marked-unverified = Contact marqu\xE9 non v\xE9rifi\xE9.
contact-blocked-notice = Contact bloqu\xE9 localement.
contact-unblocked-notice = Contact d\xE9bloqu\xE9.
contact-removed = Contact supprim\xE9.
contact-blocked-send = Ce contact est bloqu\xE9 localement. D\xE9bloquez-le avant d'envoyer un message.
safety-calculating = Calcul du num\xE9ro de s\xE9curit\xE9\u2026
safety-unavailable = Num\xE9ro de s\xE9curit\xE9 indisponible dans ce contexte.
safety-local-missing = Ajoutez un identifiant local avant de comparer.
safety-number-label = Num\xE9ro de s\xE9curit\xE9
safety-number-explainer = Comparez ce num\xE9ro avec l'autre personne via un canal de confiance s\xE9par\xE9. Le marquage v\xE9rifi\xE9 n'est qu'un rappel local ; il ne change pas les cl\xE9s ni n'accorde d'autorit\xE9.
contact-label = Contact { $name }

profiles-title = Profils de connexion enregistr\xE9s
profiles-intro = Enregistrez des correctifs TOML nomm\xE9s pour vos configurations r\xE9utilis\xE9es. Charger un profil ne remplit que le brouillon R\xE9seau ; vous devez encore planifier, relire, confirmer et appliquer.
profiles-empty = Aucun profil enregistr\xE9. Configurez un brouillon ci-dessous et enregistrez-le avec un nom.
profile-card-label = Profil enregistr\xE9 { $name }
profile-show-patch = Afficher le correctif TOML
profile-load-action = Charger { $name } dans le brouillon
profile-load = Charger dans le brouillon
profile-delete-action = Supprimer le profil { $name }
profile-delete = Supprimer
profile-loaded = Profil { $name } charg\xE9 dans le brouillon R\xE9seau. Planifiez la configuration pour le relire avant application.
profile-deleted = Profil { $name } supprim\xE9.
profile-name-label = Nom du profil
profile-name-placeholder = p. ex. Voyage priv\xE9
profile-description-label = Description (facultative)
profile-save = Enregistrer le brouillon comme profil
profile-saved = Profil { $name } enregistr\xE9.
profile-updated = Profil { $name } mis \xE0 jour.
profile-limit = Limite de profils atteinte (32).

privacy-offline-pause = Pause hors ligne
pause-title = Pause hors ligne
pause-intro = La pause arr\xEAte le transport de trames en direct et efface les sessions fast-path et mesh-link actives tout en gardant l'administration locale disponible. La raison de la pause est conserv\xE9e pour qu'un plantage ou red\xE9marrage ne reprenne pas silencieusement le trafic.
pause-status-paused = En pause : { $reason }
pause-status-online = En ligne
pause-reason-label = Raison de la pause
pause-reason-placeholder = p. ex. maintenance
pause-reason-required = Saisissez une courte raison avant de mettre en pause.
pause-action = Mettre le r\xE9seau en pause
pause-resume-action = Reprendre le r\xE9seau
pause-notice-paused = R\xE9seau en pause. L'administration locale reste disponible.
pause-notice-resumed = R\xE9seau repris.

plugins-permissions-card = Installation de plugins et permissions
plugins-permissions-intro = Les plugins sont des composants WASI 0.3 refus\xE9s par d\xE9faut. L'installation exige un manifeste sign\xE9, un jeton att\xE9nu\xE9 correspondant et un r\xF4le/enveloppe autorisant la surface des plugins. Cette page n'accorde jamais de permissions par elle-m\xEAme.
plugins-install-guidance = D\xE9posez le manifeste sign\xE9 et le composant wasm sur l'h\xF4te du d\xE9mon, v\xE9rifiez les ressources du manifeste, activez ensuite [plugins] dans la configuration et chargez le composant avec son jeton li\xE9.
plugins-permissions-status = H\xF4te de plugins
plugins-permissions-enabled = Activ\xE9
plugins-permissions-disabled = D\xE9sactiv\xE9
plugins-permissions-unreported = Non signal\xE9
plugins-permissions-worlds = Mondes de composant : service HTTP, middleware HTTP, chat et stockage blob.
plugins-permissions-limits = Plafonds de ressources configur\xE9s
plugins-permissions-open-settings = V\xE9rifier les r\xE9glages des plugins

workspace-extras-card = Partage et dossiers de synchronisation
workspace-extras-intro = Conservez des descripteurs locaux pour les liens de partage fichier/site et les invitations de dossier de synchronisation. Ces enregistrements sont des m\xE9tadonn\xE9es locales du plan de contr\xF4le ; le partage exige encore une cible disponible et un pair autoris\xE9.
share-links-title = Liens de partage fichier et site
share-kind-label = Type de cible
share-kind-file = Fichier
share-kind-site = Site
share-target-label = Chemin de fichier ou alias de site
share-label-label = \xC9tiquette (facultative)
share-create = Cr\xE9er un lien de partage
share-created = Lien de partage cr\xE9\xE9 localement.
share-deleted = Lien de partage supprim\xE9.
share-empty = Aucun lien de partage pour l'instant.
share-link-explainer = Les liens de partage sont des descripteurs p2p locaux ; ne partagez que les cibles que vous voulez rendre disponibles.
share-copy = Copier le lien
share-copied = Lien de partage copi\xE9.
sync-folders-title = Dossiers de synchronisation et invitations
sync-name-label = Nom du dossier
sync-path-label = Chemin local du dossier
sync-policy-label = Politique de conflit
sync-policy-prompt = Me demander
sync-policy-prefer-local = Pr\xE9f\xE9rer local
sync-policy-prefer-remote = Pr\xE9f\xE9rer distant
sync-add = Ajouter un dossier de synchronisation
sync-created = Dossier de synchronisation ajout\xE9.
sync-deleted = Dossier de synchronisation supprim\xE9.
sync-invite-rotated = Invitation de synchronisation renouvel\xE9e.
sync-empty = Aucun dossier de synchronisation pour l'instant.
sync-invite-copy = Copier l'invitation
sync-invite-copied = Invitation de synchronisation copi\xE9e.
sync-rotate = Renouveler l'invitation
sync-conflicts-title = File des conflits
sync-conflicts-empty = Aucun conflit de synchronisation enregistr\xE9.
sync-conflict-resolved = Conflit de synchronisation marqu\xE9 r\xE9solu localement.
sync-resolve = Marquer r\xE9solu
sync-resolved = R\xE9solu
sync-unresolved = Non r\xE9solu

dns-card = Stub DNS local et listes de blocage
dns-intro = Le stub UDP local r\xE9pond NXDOMAIN aux domaines bloqu\xE9s et transf\xE8re les requ\xEAtes autoris\xE9es au r\xE9solveur amont configur\xE9 lorsqu'il est disponible. Les entr\xE9es de la liste d'autorisation priment sur la liste de blocage.
dns-status = \xC9tat du stub
dns-enabled = Activ\xE9
dns-disabled = D\xE9sactiv\xE9
dns-listen = Adresse d'\xE9coute
dns-upstream = Amont
dns-queries = Requ\xEAtes
dns-blocked = Bloqu\xE9es
dns-forwarded = Transf\xE9r\xE9es
dns-errors = Erreurs
dns-entries = Entr\xE9es de r\xE8gles
dns-blocklist-label = Liste de blocage
dns-allowlist-label = Liste d'autorisation (prime sur la liste de blocage)
dns-update = Enregistrer les r\xE8gles DNS
dns-updated = R\xE8gles DNS enregistr\xE9es.
dns-stub-none = aucun

plugins-installed-title = Plugins install\xE9s
plugins-installed-empty = Aucun plugin install\xE9 pour l'instant.
plugins-installed-id = ID du plugin
plugins-installed-status = \xC9tat
plugins-install-path-manifest = Chemin du manifeste sign\xE9
plugins-install-path-wasm = Chemin du composant wasm
plugins-install-token-chain = Cha\xEEne de d\xE9l\xE9gation (hex, une par ligne)
plugins-install-confirm = J'ai v\xE9rifi\xE9 le manifeste sign\xE9 et la cha\xEEne de d\xE9l\xE9gation limit\xE9e
plugins-install-button = Installer et d\xE9marrer le plugin
plugins-installed-notice = Plugin { $id } install\xE9 et d\xE9marr\xE9.
plugins-install-required = Renseignez le chemin du manifeste, le chemin du composant et la cha\xEEne de jetons, et confirmez la relecture avant l'installation.

share-preview = Aper\xE7u du contenu
share-preview-notice = Le lien de partage { $id } a renvoy\xE9 { $size } octets (empreinte { $digest }).
share-delete = Supprimer le lien de partage
sync-delete = Supprimer le dossier de synchronisation
diagnostics-support-invite-message = Message d'invitation sign\xE9 (hex)
sync-resolution-local = r\xE9solu localement
emergency-stop-reason = arr\xEAt d'urgence op\xE9rateur
validation-peer-length = L'identifiant de contact doit comporter entre 1 et 4096 caract\xE8res.
validation-peer-chars = L'identifiant de contact ne doit pas contenir de caract\xE8res de contr\xF4le ni d'espaces.
validation-contact-name-required = Le nom du contact est requis.
validation-contact-name-length = Le nom du contact doit comporter au plus 64 caract\xE8res imprimables.
validation-profile-name = Le nom du profil doit comporter entre 1 et 48 caract\xE8res imprimables.
validation-profile-description = La description du profil doit comporter au plus 160 caract\xE8res imprimables.
validation-profile-toml-empty = Le TOML du profil ne doit pas \xEAtre vide.
validation-profile-toml-size = Le TOML du profil est trop volumineux.
validation-profile-toml-control = Le TOML du profil ne doit pas contenir de caract\xE8res de contr\xF4le.
validation-profile-toml-secrets = Les profils ne peuvent pas contenir de secrets.
validation-profile-toml-unsupported = Le TOML du profil contient une ligne non prise en charge.
validation-profile-toml-section = L'en-t\xEAte de section TOML du profil est invalide.
validation-profile-toml-key = La cl\xE9 TOML du profil est invalide.
validation-profile-toml-role = Les profils ne peuvent pas modifier le r\xF4le du n\u0153ud ni contenir de secrets.
validation-profile-toml-line = Une ligne TOML du profil est trop longue.
validation-contact-link-empty = Collez un lien de contact ou un identifiant de pair.
validation-contact-link-malformed = Le lien de contact est mal form\xE9.
validation-contact-link = Le lien n'est pas un lien de contact p2p.
`,"zh-CN":`# Machine-generated translation; pending human review.
# quantlinks control plane UI catalog (zh-CN)
app-title = quantlinks \u63A7\u5236\u5E73\u9762
skip-content = \u8DF3\u5230\u4E3B\u8981\u5185\u5BB9
nav-label = \u4E3B\u5BFC\u822A
nav-overview = \u6982\u89C8
nav-connect = \u8FDE\u63A5
nav-peers-requests = \u5BF9\u7B49\u8282\u70B9\u4E0E\u8BF7\u6C42
nav-transfers = \u4F20\u8F93
nav-sites = \u7AD9\u70B9
nav-media = \u5A92\u4F53
nav-plugins = \u63D2\u4EF6
nav-network = \u7F51\u7EDC
nav-policy = \u7B56\u7565
nav-resilience = \u97E7\u6027
nav-diagnostics = \u8BCA\u65AD
nav-settings = \u8BBE\u7F6E
nav-docs = \u6587\u6863
locale-label = \u8BED\u8A00
locale-en = English
locale-fr = Fran\xE7ais
locale-zh-CN = \u7B80\u4F53\u4E2D\u6587
locale-ar = \u0627\u0644\u0639\u0631\u0628\u064A\u0629
locale-es = Espa\xF1ol
locale-pseudo = \u4F2A\u8BED\u8A00\u73AF\u5883
locale-changed = \u8BED\u8A00\u5DF2\u66F4\u6539\u3002
help-link-aria = \u6253\u5F00 { $control } \u7684\u5E2E\u52A9
loading = \u6B63\u5728\u52A0\u8F7D\u63A7\u5236\u5E73\u9762\u6570\u636E\u2026
refresh = \u5237\u65B0
refreshed = \u72B6\u6001\u5DF2\u5237\u65B0\u3002
confirm-required = \u6B64\u64CD\u4F5C\u524D\u9700\u8981\u786E\u8BA4\u3002
yes = \u662F
no = \u5426
compliant = \u5408\u89C4
non-compliant = \u4E0D\u5408\u89C4
contact-window-active = \u6D3B\u52A8
contact-window-closed = \u5173\u95ED
footer-renderer-boundary = \u6E32\u67D3\u5668\u662F\u65E0\u7279\u6743\u5BA2\u6237\u7AEF\uFF1A\u6B64\u5904\u4E0D\u6301\u6709\u5BC6\u94A5\uFF0C\u6240\u6709\u8C03\u7528\u90FD\u901A\u8FC7\u672C\u5730 net-api \u8FB9\u754C\u8FDB\u884C\u3002
footer-build = \u6784\u5EFA { $version } \xB7 \u7248\u672C\u5316\u5185\u7F6E\u6587\u6863
connection-status-aria = \u8FDE\u63A5\u72B6\u6001\uFF1A{ $state }
connection-direct = \u76F4\u8FDE
connection-relay = \u4E2D\u7EE7
connection-degraded = \u964D\u7EA7
connection-blocked = \u963B\u585E
overview-title = \u6982\u89C8
overview-intro = \u8282\u70B9\u89D2\u8272\u3001\u6D3B\u52A8\u9884\u8BBE\u3001\u5957\u4EF6\u72B6\u6001\u4EE5\u53CA\u6765\u81EA\u672C\u5730\u7BA1\u7406 API \u7684\u5B9E\u65F6\u8DEF\u5F84\u9065\u6D4B\u3002
overview-status-card = \u8282\u70B9\u72B6\u6001
overview-role = \u89D2\u8272
overview-preset = \u6D3B\u52A8\u9884\u8BBE
overview-generation = \u914D\u7F6E\u4EE3\u6B21
overview-envelope = \u7F51\u7EDC\u8303\u56F4
overview-connection = \u8FDE\u63A5
overview-peers = \u5BF9\u7B49\u8282\u70B9
active-peers = { $count ->
   *[other] { $count } \u4E2A\u6D3B\u52A8\u5BF9\u7B49\u8282\u70B9
}
overview-queue = \u961F\u5217\u6DF1\u5EA6
overview-airtime = \u7A7A\u53E3\u65F6\u95F4\u5229\u7528\u7387
overview-suite = \u5957\u4EF6
overview-contact-window = \u8054\u7EDC\u7A97\u53E3
overview-duty-cycle = \u5360\u7A7A\u6BD4\u72B6\u6001\uFF1A{ $state }\u3002
overview-paths = \u6BCF\u6761\u8DEF\u5F84\u7684\u541E\u5410\u91CF\u4E0E\u5F80\u8FD4\u65F6\u95F4
overview-paths-caption = \u6D3B\u52A8\u5BF9\u7B49\u8282\u70B9\u8DEF\u5F84
overview-no-paths = \u5C1A\u672A\u89C2\u6D4B\u5230\u5BF9\u7B49\u8282\u70B9\u8DEF\u5F84\u4E8B\u4EF6\u3002
overview-peer = \u5BF9\u7B49\u8282\u70B9
overview-path = \u8DEF\u5F84
overview-kind = \u7C7B\u578B
overview-rtt = \u5F80\u8FD4\u65F6\u95F4
overview-throughput = \u541E\u5410\u91CF
connect-title = \u8FDE\u63A5
connect-description = \u9009\u62E9\u610F\u56FE\u9884\u8BBE\u3002\u6BCF\u4E2A\u9884\u8BBE\u90FD\u4F1A\u5728\u89C4\u5212\u914D\u7F6E\u524D\u8BF4\u660E\u5176\u4FDD\u62A4\u5185\u5BB9\u548C\u66B4\u9732\u5185\u5BB9\u3002
connect-preset-label = \u9884\u8BBE
connect-presets-card = \u610F\u56FE\u9884\u8BBE
connect-preset-fast-transfer = \u5FEB\u901F\u4F20\u8F93
connect-preset-private-browse = \u79C1\u5BC6\u6D4F\u89C8
connect-preset-anonymous = \u533F\u540D
connect-preset-lan-mesh = \u5C40\u57DF\u7F51\u7F51\u683C
connect-preset-field = \u73B0\u573A
connect-preset-deep-space = \u6DF1\u7A7A
connect-protection-fast-transfer = \u4F7F\u7528\u76F4\u63A5\u4E0E\u591A\u8DEF\u5F84 QUIC \u6700\u5927\u5316\u541E\u5410\u91CF\uFF0C\u540C\u65F6\u5411\u76F4\u8FDE\u5BF9\u7B49\u8282\u70B9\u66B4\u9732\u5730\u5740\u3002
connect-protection-private-browse = \u5C06\u8986\u76D6\u7F51\u7EDC\u6D41\u91CF\u4E0E\u516C\u7F51 DNS \u9694\u79BB\uFF0C\u5E76\u901A\u8FC7\u53D7\u4FE1\u4EFB\u5BF9\u7B49\u8282\u70B9\u8DEF\u7531\u3002
connect-protection-anonymous = \u901A\u8FC7\u8986\u76D6\u7F51\u7EDC\u5B88\u536B\u8DEF\u7531\u4EE5\u51CF\u5C11\u89C2\u5BDF\u8005\u5173\u8054\uFF1B\u541E\u5410\u91CF\u6709\u610F\u964D\u4F4E\u3002
connect-protection-lan-mesh = \u5C06\u6D41\u91CF\u4FDD\u7559\u5728\u672C\u5730\u7F51\u683C\u7F51\u6BB5\u5185\uFF0C\u4E0D\u8FDB\u884C\u516C\u5171\u53D1\u73B0\u3002
connect-protection-field = \u9009\u62E9 E0 \u5305\u88F9\u5E73\u9762\u548C\u53D7\u9650\u4E2D\u7EE7\u884C\u4E3A\uFF1B\u4E0D\u53EF\u7528\u5B9E\u65F6\u5A92\u4F53\u548C TUN VPN\u3002
connect-protection-deep-space = \u9009\u62E9\u5F02\u6B65\u8054\u7EDC\u7A97\u53E3\u548C\u6DF1\u7A7A\u6295\u9012\uFF1B\u4E0D\u63D0\u4F9B\u5168\u53CC\u5DE5\u5A92\u4F53\u3002
connect-select-preset = \u9009\u62E9\u9884\u8BBE { $preset }
connect-preset-changed = \u9884\u8BBE\u9884\u89C8\u5DF2\u8BBE\u4E3A { $preset }\u3002
connect-preset-applied = \u5DF2\u5E94\u7528\u9884\u8BBE\uFF1A{ $preset }\u3002
peers-title = \u5BF9\u7B49\u8282\u70B9\u4E0E\u8BF7\u6C42
peers-intro = \u5F85\u5904\u7406\u7684\u80FD\u529B\u59D4\u6D3E\u4F1A\u663E\u793A\u4E3A\u5F71\u54CD\u9884\u89C8\uFF0C\u5E76\u9644\u5E26\u6765\u6E90\u94FE\u548C\u9650\u5B9A\u8303\u56F4\u64A4\u9500\u3002
peers-summary-card = \u5BF9\u7B49\u8282\u70B9\u6458\u8981
requests-title = \u5F85\u5904\u7406\u59D4\u6D3E\u6536\u4EF6\u7BB1
requests-intro = \u5728\u6388\u4E88\u6743\u9650\u4E4B\u524D\u5BA1\u67E5\u5F71\u54CD\u3001\u6765\u6E90\u94FE\u548C\u8303\u56F4\u3002\u5BA1\u67E5\u8BF7\u6C42\u7EDD\u4E0D\u4F1A\u663E\u793A\u539F\u59CB\u4EE4\u724C\u3002
requests-empty = \u6CA1\u6709\u5F85\u5904\u7406\u7684\u59D4\u6D3E\u8BF7\u6C42\u3002
delegation-count = { $count ->
   *[other] { $count } \u4E2A\u5F85\u5904\u7406\u59D4\u6D3E
}
delegation-card-label = \u6765\u81EA { $requester } \u7684\u59D4\u6D3E\u8BF7\u6C42
granted-by = { $name } { $gender ->
   *[other] \uFF08TA\uFF09
}
delegation-effect-preview = \u5F71\u54CD\u9884\u89C8
delegation-effect-read-files = \u53EF\u5728 { $expires } \u524D\u8BFB\u53D6 { $resource }\u3002
delegation-effect-send-media = \u53EF\u5728 { $expires } \u524D\u53D1\u9001\u548C\u63A5\u6536 { $resource }\u3002
delegation-effect-write-site = \u53EF\u5728 { $expires } \u524D\u5411 { $resource } \u53D1\u5E03\u66F4\u65B0\u3002
expires-relative = { $relative }\u5230\u671F\u3002
delegation-provenance = \u6765\u6E90\u94FE
provenance-root = \u6839\u4F1A\u8BDD\uFF1A{ $signer }
provenance-device = \u8BBE\u5907\u59D4\u6D3E\uFF1A{ $signer }
provenance-plugin = \u63D2\u4EF6\u8BF7\u6C42\uFF1A{ $signer }
delegation-scopes = \u9650\u5B9A\u80FD\u529B
delegation-no-raw = \u6B64\u5904\u7EDD\u4E0D\u663E\u793A\u539F\u59CB\u4EE4\u724C\u548C\u5BC6\u94A5\u6750\u6599\u3002
request-developer-disclosure = \u5F00\u53D1\u8005\u62AB\u9732\uFF08\u7F16\u7801\u4E0E CID\uFF09
request-encoding = \u7F16\u7801
request-cid = CID
request-byte-range = \u5B57\u8282\u8303\u56F4
delegation-revoke = \u64A4\u9500\u6B64\u59D4\u6D3E
delegation-revoked-status = \u59D4\u6D3E\u5DF2\u64A4\u9500\uFF1B\u540E\u7EED\u4F7F\u7528\u5C06\u7ACB\u5373\u88AB\u963B\u6B62\u3002
delegation-revoke-failed = \u5B88\u62A4\u8FDB\u7A0B\u672A\u80FD\u64A4\u9500\u6B64\u59D4\u6D3E\u3002
delegation-revoked-count = { $count ->
   *[other] \u672C\u6B21\u4F1A\u8BDD\u5DF2\u64A4\u9500 { $count } \u4E2A\u59D4\u6D3E\u3002
}
transfers-title = \u4F20\u8F93
workloads-caption = \u53D7\u76D1\u7763\u5DE5\u4F5C\u8D1F\u8F7D
workloads-empty = \u6CA1\u6709\u6B64\u7C7B\u578B\u7684\u5DE5\u4F5C\u8D1F\u8F7D\u3002
workload-id = \u6807\u8BC6\u7B26
workload-kind = \u7C7B\u578B
workload-state = \u72B6\u6001
workload-cause = \u7EC8\u6B62\u539F\u56E0
workload-restarts = \u91CD\u542F\u6B21\u6570
sites-title = \u7AD9\u70B9
sites-config-card = \u7AD9\u70B9\u914D\u7F6E\u6765\u6E90
media-title = \u5A92\u4F53
media-sessions-card = \u5A92\u4F53\u4F1A\u8BDD
media-sessions-caption = \u5DF2\u89C2\u6D4B\u5A92\u4F53\u4F1A\u8BDD
media-session = \u4F1A\u8BDD
media-kind = \u7C7B\u578B
media-state = \u72B6\u6001
media-bitrate = \u6BD4\u7279\u7387\uFF08bps\uFF09
plugins-title = \u63D2\u4EF6
plugins-accounting-card = \u63D2\u4EF6\u4EE4\u724C\u8303\u56F4\u4E0E\u8D44\u6E90\u6838\u7B97
plugins-accounting-intro = \u6BCF\u4E2A\u63D2\u4EF6\u90FD\u4EE5\u9650\u5B9A\u4EE4\u724C\u8FD0\u884C\uFF0C\u5E76\u660E\u786E\u6838\u7B97\u71C3\u6599\u3001\u5185\u5B58\u548C\u78C1\u76D8\u3002
plugins-accounting-caption = \u63D2\u4EF6\u6838\u7B97
plugin-token-scope = \u4EE4\u724C\u8303\u56F4
plugin-memory = \u5185\u5B58
plugin-disk = \u78C1\u76D8
plugin-fuel = { $fuel } \u71C3\u6599
plugin-scope-read = \u53EA\u8BFB
plugin-accounting-unavailable = \u63D2\u4EF6\u8BA1\u8D39\u6570\u636E\u4E0D\u53EF\u7528\u3002
network-title = \u7F51\u7EDC
network-config-card = \u751F\u6548\u7684\u7F51\u7EDC\u3001\u8DEF\u7531\u3001\u89E3\u6790\u5668\u548C VPN \u952E
network-config-caption = \u5E26\u6765\u6E90\u7684\u7F51\u7EDC\u914D\u7F6E
network-kill-switch-card = \u65AD\u7F51\u5F00\u5173
network-kill-switch = \u65AD\u7F51\u5F00\u5173
network-kill-switch-explainer = \u65AD\u7F51\u5F00\u5173\u7ED1\u5B9A\u96A7\u9053\u5B58\u6D3B\u72B6\u6001\uFF0C\u5E76\u5728\u91CD\u8FDE\u65F6\u4FEE\u590D\u9632\u706B\u5899\u72B6\u6001\u3002
network-kill-switch-on = \u6B64\u63D0\u6848\u4E2D\u5DF2\u542F\u7528\u65AD\u7F51\u5F00\u5173\u3002
network-kill-switch-off = \u6B64\u63D0\u6848\u4E2D\u5DF2\u7981\u7528\u65AD\u7F51\u5F00\u5173\u3002
network-emergency-card = \u7D27\u6025\u505C\u6B62
network-emergency-stop = \u7D27\u6025\u505C\u6B62
network-emergency-confirm = \u6211\u786E\u8BA4\u7D27\u6025\u505C\u6B62\u53EF\u80FD\u4F1A\u62C6\u9664\u96A7\u9053\u5E76\u6062\u590D\u4E3B\u673A\u7F51\u7EDC\u3002
network-emergency-complete = \u7D27\u6025\u505C\u6B62\u5DF2\u5B8C\u6210\u3002
network-emergency-incomplete = \u7D27\u6025\u505C\u6B62\u5DF2\u7ED3\u675F\uFF0C\u4F46\u4ECD\u6709\u672A\u5B8C\u6210\u6B65\u9AA4\u3002
network-plan-card = \u89C4\u5212\u5E76\u5E94\u7528\u914D\u7F6E
network-plan-diff = \u671F\u671B\u7684 TOML \u8865\u4E01
network-plan-button = \u89C4\u5212\u914D\u7F6E
network-plan-ready = \u914D\u7F6E\u8BA1\u5212\u5DF2\u51C6\u5907\u597D\u5BA1\u67E5\u3002
network-plan-missing = \u8BF7\u5148\u89C4\u5212\u914D\u7F6E\u66F4\u6539\u518D\u5E94\u7528\u3002
network-plan-generations = \u4EE3\u6B21
network-plan-airtime = \u9884\u8BA1\u7A7A\u53E3\u65F6\u95F4
network-airtime-ms = { $value } \u6BEB\u79D2
network-plan-torn-sessions = \u62C6\u9664\u7684\u4F1A\u8BDD
network-plan-torn-tunnels = \u62C6\u9664\u7684\u96A7\u9053
network-plan-envelopes = \u53D7\u5F71\u54CD\u7684\u7F51\u7EDC\u8303\u56F4
network-plan-suite = \u5957\u4EF6\u5F71\u54CD
network-plan-contact = \u8054\u7EDC\u8BA1\u5212\u5F71\u54CD
network-plan-changes = \u7C7B\u578B\u5316\u914D\u7F6E\u53D8\u66F4
network-plan-class = \u7C7B\u522B
network-plan-kind = \u7C7B\u578B
network-plan-old = \u539F\u503C
network-plan-new = \u65B0\u503C
network-confirm-apply = \u6211\u5DF2\u5BA1\u67E5\u8BA1\u5212\u5E76\u786E\u8BA4\u5E94\u7528\u3002
network-apply-button = \u5E94\u7528\u914D\u7F6E
network-applied = \u914D\u7F6E\u5DF2\u5E94\u7528\u4E8E\u4EE3\u6B21 { $generation }\u3002
operation-latest-card = \u6700\u65B0\u64CD\u4F5C
operation-id = \u64CD\u4F5C
operation-kind = \u7C7B\u578B
operation-state = \u72B6\u6001
operation-progress = \u8FDB\u5EA6
policy-title = \u7B56\u7565
policy-intro = \u751F\u6548\u7B56\u7565\u5305\u6765\u6E90\u4E0E\u5BC6\u7801\u5957\u4EF6\u72B6\u6001\u3002
policy-suite-card = \u5957\u4EF6\u72B6\u6001
crypto-suite-id = \u5957\u4EF6 ID
crypto-suite-state = \u5957\u4EF6\u72B6\u6001
policy-provenance = \u7B56\u7565\u6765\u6E90
policy-config-card = \u7B56\u7565\u914D\u7F6E\u9879
policy-config-caption = \u5E26\u6765\u6E90\u7684\u7B56\u7565\u952E
resilience-title = \u97E7\u6027
resilience-intro = \u6295\u9012\u6A21\u5F0F\u3001\u8054\u7EDC\u8BA1\u5212\u548C\u53D7\u9650\u94FE\u8DEF\u6295\u9012\u4F30\u7B97\u3002
resilience-config-card = \u97E7\u6027\u4E0E\u8054\u7EDC\u8BA1\u5212\u914D\u7F6E
resilience-config-caption = \u5E26\u6765\u6E90\u7684\u97E7\u6027\u952E
resilience-estimates-card = \u6295\u9012\u4F30\u7B97
resilience-delivery-caption = \u4F20\u8F93\u6295\u9012\u4F30\u7B97
resilience-eta = \u9884\u8BA1\u6295\u9012
resilience-no-estimates = \u6CA1\u6709\u53EF\u7528\u7684\u4F20\u8F93\u4F30\u7B97\u3002
resilience-contact-card = \u8054\u7EDC\u8BA1\u5212\u72B6\u6001
resilience-contact-window = \u8054\u7EDC\u7A97\u53E3
diagnostics-title = \u8BCA\u65AD
diagnostics-intro = \u68C0\u67E5 qlog \u4E8B\u4EF6\u3001\u9A8C\u8BC1\u94FE\u8DEF\u9884\u7B97\u3001\u8FD0\u884C\u6CC4\u6F0F\u6D4B\u8BD5\u3001\u5BA1\u67E5\u8131\u654F\u652F\u6301\u5305\u5E76\u4F7F\u7528 doctor \u4FEE\u590D\u3002
diagnostics-qlog = qlog \u67E5\u770B\u5668
diagnostics-qlog-caption = \u6709\u754C\u65E5\u5FD7\u5C3E\u90E8
diagnostics-sequence = \u5E8F\u53F7
diagnostics-time = \u65F6\u95F4
diagnostics-level = \u7EA7\u522B
diagnostics-message = \u6D88\u606F
diagnostics-link-budget = \u94FE\u8DEF\u9884\u7B97
diagnostics-link-budget-caption = \u94FE\u8DEF\u9884\u7B97\u4E0E\u97E7\u6027\u952E
diagnostics-airtime = \u7A7A\u53E3\u65F6\u95F4
diagnostics-duty-cycle = \u5360\u7A7A\u6BD4
diagnostics-leak-test = \u89E3\u6790\u5668\u6CC4\u6F0F\u6D4B\u8BD5
diagnostics-run-leak-test = \u8FD0\u884C\u6CC4\u6F0F\u6D4B\u8BD5
diagnostics-leak-not-run = \u672C\u6B21\u4F1A\u8BDD\u5C1A\u672A\u8FD0\u884C\u6CC4\u6F0F\u6D4B\u8BD5\u3002
diagnostics-leak-clean = \u6CC4\u6F0F\u6D4B\u8BD5\u901A\u8FC7\uFF1A\u89E3\u6790\u5668\u6D41\u91CF\u5DF2\u88AB\u9694\u79BB\u3002
diagnostics-leak-leaking = \u6CC4\u6F0F\u6D4B\u8BD5\u5931\u8D25\uFF1A\u4E00\u9879\u6216\u591A\u9879\u9694\u79BB\u68C0\u67E5\u672A\u901A\u8FC7\u3002
diagnostics-support-bundle = \u652F\u6301\u5305\u5BA1\u67E5
diagnostics-redacted = \u9ED8\u8BA4\u8131\u654F\uFF1A\u5BC6\u94A5\u6750\u6599\u3001\u4EE4\u724C\u3001\u660E\u6587\u8F7D\u8377\u548C\u5BF9\u7B49\u8282\u70B9\u5730\u5740\u3002
diagnostics-review-bundle = \u6211\u5728\u5BFC\u51FA\u524D\u5DF2\u5BA1\u67E5\u8131\u654F\u652F\u6301\u5305\u3002
diagnostics-export-bundle = \u5BFC\u51FA\u652F\u6301\u5305
diagnostics-bundle-exported = \u652F\u6301\u5305\u5DF2\u5BFC\u51FA\u5230 { $path }\u3002
diagnostics-bundle-export-blocked = \u5BFC\u51FA\u524D\u8BF7\u5148\u5BA1\u67E5\u8131\u654F\u652F\u6301\u5305\u3002
diagnostics-doctor = Doctor
diagnostics-doctor-inspect = \u68C0\u67E5\u7F51\u7EDC\u72B6\u6001
diagnostics-doctor-repair = \u4FEE\u590D\u7F51\u7EDC\u72B6\u6001
diagnostics-confirm-repair = \u6211\u786E\u8BA4 doctor \u4FEE\u590D\u53EF\u80FD\u4FEE\u6539\u4E3B\u673A\u7F51\u7EDC\u72B6\u6001\u3002
diagnostics-doctor-ready = Doctor \u7ED3\u679C\u5DF2\u66F4\u65B0\u3002
diagnostics-doctor-not-run = \u672C\u6B21\u4F1A\u8BDD\u5C1A\u672A\u8FD0\u884C doctor\u3002
diagnostics-healthy = \u5065\u5EB7
diagnostics-restored = \u5DF2\u4ECE\u65E5\u5FD7\u6062\u590D
diagnostics-restored-generation = \u6062\u590D\u7684\u4EE3\u6B21
diagnostics-orphan-routes = \u5DF2\u79FB\u9664\u7684\u5B64\u7ACB\u8DEF\u7531
settings-title = \u8BBE\u7F6E
settings-intro = \u7531\u6A21\u5F0F\u9A71\u52A8\u7684\u8BBE\u7F6E\uFF0C\u9644\u5E26\u4ECE\u7F16\u8BD1\u9ED8\u8BA4\u503C\u5230\u4F1A\u8BDD\u8986\u76D6\u7684\u5B8C\u6574\u6765\u6E90\u94FE\u3002
settings-schema-form = \u6A21\u5F0F\u9A71\u52A8\u7684\u8BBE\u7F6E\u8868\u5355
settings-save-preview = \u6682\u5B58\u8BBE\u7F6E\u9884\u89C8
settings-saved-preview = \u8BBE\u7F6E\u9884\u89C8\u5DF2\u6682\u5B58\uFF1B\u8BF7\u4F7F\u7528\u7F51\u7EDC\u4E2D\u7684\u89C4\u5212/\u5E94\u7528\u6765\u5E94\u7528\u66F4\u6539\u3002
settings-save = \u4FDD\u5B58\u8BBE\u7F6E
settings-saved = \u8BBE\u7F6E\u5DF2\u4FDD\u5B58\u3002
settings-provenance = \u6765\u6E90\u94FE
settings-provenance-caption = \u503C\u6765\u6E90
settings-value = \u751F\u6548\u503C
settings-key = \u952E
settings-all-provenance = \u6240\u6709\u751F\u6548\u952E\u7684\u6765\u6E90
settings-all-caption = \u5B8C\u6574\u914D\u7F6E\u8BF4\u660E
settings-no-provenance = \u6B64\u952E\u6CA1\u6709\u53EF\u7528\u7684\u751F\u6548\u503C\u3002
docs-title = \u6587\u6863
docs-version = \u6784\u5EFA { $version } \u7684\u56FA\u5B9A\u6587\u6863\u3002
docs-toc-label = \u6587\u6863\u7AE0\u8282
docs-intro = \u4F4D\u4E8E\u6784\u5EFA\u56FA\u5B9A\u951A\u70B9\u7684\u7248\u672C\u5316\u5185\u7F6E\u6587\u6863\u3002
docs-pinned-anchor = \u6B63\u5728\u663E\u793A\u56FA\u5B9A\u951A\u70B9\uFF1A{ $anchor }
diagnostics-update = \u5DF2\u7B7E\u540D\u7248\u672C\u66F4\u65B0
diagnostics-update-intro = \u9A8C\u8BC1\u5DF2\u7B7E\u540D\u7248\u672C\u6E05\u5355\u5E76\u901A\u8FC7\u5B88\u62A4\u8FDB\u7A0B A/B \u69FD\u4F4D\u5E94\u7528\u5176\u4EA7\u7269\u3002\u8BA1\u5212\u9636\u6BB5\u4F1A\u5728\u4EFB\u4F55\u69FD\u4F4D\u53D8\u66F4\u524D\u68C0\u67E5\u7B7E\u540D\u3001\u901A\u9053\u3001\u9632\u56DE\u6EDA\u8BA1\u6570\u5668\u548C\u6458\u8981\u3002
diagnostics-update-manifest = \u5DF2\u7B7E\u540D\u6E05\u5355 JSON
diagnostics-update-manifest-required = \u89C4\u5212\u524D\u8BF7\u8F93\u5165\u5DF2\u7B7E\u540D\u7248\u672C\u6E05\u5355 JSON\u3002
diagnostics-update-artifact = \u5B88\u62A4\u8FDB\u7A0B\u4E3B\u673A\u4E0A\u7684\u4EA7\u7269\u8DEF\u5F84
diagnostics-update-artifact-required = \u5E94\u7528\u524D\u8BF7\u8F93\u5165\u5B88\u62A4\u8FDB\u7A0B\u4E3B\u673A\u4E0A\u7684\u672C\u5730\u4EA7\u7269\u8DEF\u5F84\u3002
diagnostics-update-plan-button = \u89C4\u5212\u66F4\u65B0
diagnostics-update-plan-missing = \u5E94\u7528\u524D\u8BF7\u5148\u89C4\u5212\u5DF2\u7B7E\u540D\u7248\u672C\u66F4\u65B0\u3002
diagnostics-update-plan-stale = \u89C4\u5212\u540E\u6E05\u5355\u5DF2\u66F4\u6539\uFF1B\u8BF7\u91CD\u65B0\u89C4\u5212\u66F4\u65B0\u3002
diagnostics-update-plan-ready = { $release } \u7684\u66F4\u65B0\u8BA1\u5212\u5DF2\u5C31\u7EEA\u3002
diagnostics-update-plan-result = \u5DF2\u9A8C\u8BC1\u66F4\u65B0\u8BA1\u5212
diagnostics-update-result = \u66F4\u65B0\u7ED3\u679C
diagnostics-update-release = \u7248\u672C
diagnostics-update-channel = \u901A\u9053
diagnostics-update-action = \u64CD\u4F5C
diagnostics-update-stored-counter = \u5DF2\u5B58\u50A8\u8BA1\u6570\u5668
diagnostics-update-proposed-counter = \u5EFA\u8BAE\u8BA1\u6570\u5668
diagnostics-update-health-check = \u9700\u8981\u5065\u5EB7\u68C0\u67E5
diagnostics-update-current-release = \u5F53\u524D\u7248\u672C
diagnostics-update-none = \u65E0
diagnostics-update-diff = \u8BA1\u5212\u5DEE\u5F02
diagnostics-update-field = \u5B57\u6BB5
diagnostics-update-previous = \u4E4B\u524D
diagnostics-update-next = \u5EFA\u8BAE
diagnostics-update-confirm = \u6211\u5DF2\u5BA1\u67E5\u8BA1\u5212\uFF0C\u5E76\u786E\u8BA4\u6FC0\u6D3B\u6216\u56DE\u6EDA\u69FD\u4F4D\u3002
diagnostics-update-apply-button = \u5E94\u7528\u66F4\u65B0
diagnostics-update-applied = \u66F4\u65B0\u5DF2\u5728\u69FD\u4F4D { $slot } \u6FC0\u6D3B\u4E3A { $release }\uFF0C\u8BA1\u6570\u5668 { $counter }\u3002
diagnostics-update-rolled-back = \u66F4\u65B0\u5DF2\u56DE\u6EDA\uFF1B\u69FD\u4F4D { $slot } \u672A\u901A\u8FC7\u5065\u5EB7\u68C0\u67E5\u3002\u539F\u56E0\uFF1A{ $cause }\u3002
diagnostics-update-activated = \u5DF2\u6FC0\u6D3B
diagnostics-update-slot = \u69FD\u4F4D
diagnostics-update-release-id = \u7248\u672C ID
diagnostics-update-counter = \u8BA1\u6570\u5668
diagnostics-update-previous-release = \u4E0A\u4E00\u7248\u672C
diagnostics-update-cause = \u539F\u56E0
diagnostics-update-unknown-cause = \u672A\u77E5\u539F\u56E0
diagnostics-system = \u670D\u52A1\u8BCA\u65AD
diagnostics-service = \u6D3B\u52A8\u670D\u52A1
diagnostics-process = \u8FDB\u7A0B
diagnostics-state-dir = \u72B6\u6001\u76EE\u5F55
diagnostics-session-file = \u4F1A\u8BDD\u6587\u4EF6
diagnostics-workloads-count = \u5DE5\u4F5C\u8D1F\u8F7D
diagnostics-subscribers = \u4E8B\u4EF6\u8BA2\u9605\u8005
diagnostics-telemetry = \u9065\u6D4B\u6A21\u5F0F
diagnostics-qlog-counters = qlog \u4FDD\u7559
diagnostics-subsystems = \u5B50\u7CFB\u7EDF
diagnostics-subsystem = \u5B50\u7CFB\u7EDF
diagnostics-status = \u72B6\u6001
diagnostics-detail = \u8BE6\u60C5
diagnostics-metrics = \u6307\u6807
diagnostics-metrics-caption = \u6536\u96C6\u7684\u670D\u52A1\u3001\u8FD0\u884C\u65F6\u3001\u66F4\u65B0\u548C\u64CD\u4F5C\u7CFB\u7EDF\u6307\u6807
diagnostics-metric = \u6307\u6807
diagnostics-labels = \u6807\u7B7E
diagnostics-sources = \u5E94\u7528\u7A0B\u5E8F\u4E0E\u6765\u6E90
diagnostics-sources-intro = \u684C\u9762\u5916\u58F3\u3001\u5B88\u62A4\u8FDB\u7A0B\u3001\u89D2\u8272\u670D\u52A1\u548C\u53EF\u9009\u670D\u52A1\u63A2\u6D4B\u7684\u805A\u5408\u89C6\u56FE\u3002
diagnostics-shell = \u684C\u9762\u5916\u58F3
diagnostics-probes = \u670D\u52A1\u63A2\u6D4B
diagnostics-probes-count = \u5DF2\u914D\u7F6E\u63A2\u6D4B
diagnostics-no-probes = \u672A\u914D\u7F6E\u5916\u90E8\u670D\u52A1\u63A2\u6D4B\u3002
diagnostics-probe = \u670D\u52A1
diagnostics-update-source = \u5DF2\u914D\u7F6E\u66F4\u65B0\u6E90
diagnostics-update-manifest-url = \u5DF2\u7B7E\u540D\u6E05\u5355 URL
diagnostics-update-artifact-url = \u5B88\u62A4\u8FDB\u7A0B\u4E3B\u673A\u4E0A\u7684\u4EA7\u7269 URL
diagnostics-update-source-exclusive = \u53EA\u80FD\u4F7F\u7528\u5DF2\u7B7E\u540D\u6E05\u5355 JSON \u6216\u6E05\u5355 URL \u4E4B\u4E00\u3002
diagnostics-update-artifact-exclusive = \u53EA\u80FD\u4F7F\u7528\u4EA7\u7269\u8DEF\u5F84\u6216\u4EA7\u7269 URL \u4E4B\u4E00\u3002
diagnostics-support-prepare = \u51C6\u5907\u8131\u654F\u5305
diagnostics-support-preview = \u8131\u654F\u5305\u9884\u89C8
diagnostics-support-digest = \u6458\u8981 (SHA-384)
diagnostics-support-artifacts = \u4EA7\u7269
diagnostics-support-redactions = \u8131\u654F
diagnostics-support-ready = \u53EF\u6279\u51C6
diagnostics-support-reviewer = \u5BA1\u6838\u4EBA
diagnostics-support-reviewer-required = \u5199\u5165\u524D\u8BF7\u8F93\u5165\u5BA1\u6838\u4EBA\u6807\u8BC6\u3002
diagnostics-support-write = \u5199\u5165\u5DF2\u6279\u51C6\u5305
diagnostics-support-written = \u5DF2\u5199\u5165\u6279\u51C6\u5305
diagnostics-support-output = \u8F93\u51FA\u76EE\u5F55
diagnostics-support-manifest = \u6E05\u5355\u8DEF\u5F84
diagnostics-support-preview-ready = \u652F\u6301\u5305\u9884\u89C8\u5DF2\u51C6\u5907\u4F9B\u5BA1\u6838\u3002
diagnostics-support-preview-required = \u5199\u5165\u524D\u8BF7\u5148\u51C6\u5907\u8131\u654F\u652F\u6301\u5305\u3002
diagnostics-support-written-ready = \u5DF2\u6279\u51C6\u652F\u6301\u5305\u5DF2\u5199\u5165\u72B6\u6001\u76EE\u5F55\u3002
settings-kind = \u7C7B\u578B
settings-default = \u9ED8\u8BA4\u503C
settings-no-changes = \u8BF7\u81F3\u5C11\u4FEE\u6539\u4E00\u9879\u8BBE\u7F6E\u540E\u518D\u6682\u5B58\u3002
settings-invalid-value = { $key } \u7684\u503C\u65E0\u6548\u3002
settings-staged = \u6682\u5B58\u503C\uFF1A{ $value }
transfer-id = \u4F20\u8F93 ID
transfer-state = \u72B6\u6001
transfer-progress = \u8FDB\u5EA6
diagnostics-none = \u6CA1\u6709\u53EF\u7528\u6761\u76EE\u3002
plugin-fuel-header = \u71C3\u6599
plan-stale = \u89C4\u5212\u671F\u95F4\u8F93\u5165\u5DF2\u66F4\u6539\uFF1B\u8BF7\u91CD\u65B0\u89C4\u5212\u3002
radio-card = \u5916\u90E8\u65E0\u7EBF\u7535\u8C03\u5236\u89E3\u8C03\u5668
radio-card-caption = \u65E0\u7EBF\u7535\u5B50\u7CFB\u7EDF\u4E0E\u914D\u7F6E

messages-card = \u6D88\u606F
messages-intro = \u6309\u4FE1\u5C01\u81EA\u52A8\u53D1\u9001\u3002\u53D7\u9650 E0 \u94FE\u8DEF\u4F1A\u961F\u5217\u5B58\u50A8\u8F6C\u53D1\u5305\u88F9\uFF0C\u5BBD\u5E26\u94FE\u8DEF\u4F7F\u7528\u76F4\u63A5\u6D41\uFF0C\u4E2D\u7EE7\u4F1A\u5728\u4E24\u8005\u4E4B\u95F4\u8F6C\u6362\u3002
messages-local-id = \u672C\u5730\u8EAB\u4EFD
messages-store-location = \u5B58\u50A8\u8F6C\u53D1\u4F4D\u7F6E
messages-store-usage = \u5B58\u50A8\u8F6C\u53D1\u7528\u91CF
messages-destination-label = \u76EE\u6807
messages-body-label = \u6D88\u606F
messages-expiry = \u5B58\u50A8\u8F6C\u53D1\u5230\u671F\u65F6\u95F4
messages-expiry-label = \u5230\u671F\u65F6\u95F4\u8986\u76D6\uFF08\u79D2\uFF0C0 = \u9ED8\u8BA4\uFF09
messages-send = \u53D1\u9001\u6D88\u606F
messages-required = \u53D1\u9001\u524D\u8BF7\u8F93\u5165\u76EE\u6807\u548C\u6D88\u606F\u6B63\u6587\u3002
messages-sent = \u6D88\u606F { $id } \u5DF2\u901A\u8FC7 { $envelope } \u6392\u961F\u3002
messages-empty = \u6682\u65E0\u6D88\u606F\u3002
messages-caption = \u5165\u7AD9\u3001\u51FA\u7AD9\u548C\u4E2D\u7EE7\u6D88\u606F
messages-direction = \u65B9\u5411
messages-source = \u6765\u6E90
messages-destination = \u76EE\u6807
messages-envelope = \u4FE1\u5C01
messages-status = \u72B6\u6001
messages-body = \u6B63\u6587

diagnostics-fastpath-sessions = \u5FEB\u901F\u8DEF\u5F84\u96A7\u9053
diagnostics-fastpath-caption = \u5DF2\u8BA4\u8BC1\u7684 QUIC \u4F1A\u8BDD
diagnostics-fastpath-session = \u4F1A\u8BDD
diagnostics-fastpath-path = \u8DEF\u5F84
diagnostics-fastpath-remote = \u8FDC\u7AEF
diagnostics-fastpath-tun = TUN
diagnostics-fastpath-datagrams = \u53D1\u5F80/\u6765\u81EA QUIC \u7684\u6570\u636E\u62A5

diagnostics-mesh-paths = \u7F51\u72B6\u8DEF\u5F84
diagnostics-mesh-paths-caption = \u5DF2\u5B66\u4E60\u7684\u4E0B\u4E00\u8DF3\u8DEF\u7531
diagnostics-mesh-destination = \u76EE\u6807
diagnostics-mesh-next-hop = \u4E0B\u4E00\u8DF3
diagnostics-mesh-interface = \u63A5\u53E3
diagnostics-mesh-hops = \u8DF3\u6570
diagnostics-mesh-expires = \u8FC7\u671F\u65F6\u95F4\uFF08\u6BEB\u79D2\uFF09

diagnostics-resource-transfers = \u8D44\u6E90\u4F20\u8F93
diagnostics-resource-transfers-caption = \u53D7\u9650\u8D44\u6E90\u8FDB\u5EA6
diagnostics-resource-id = \u8D44\u6E90
diagnostics-resource-direction = \u65B9\u5411
diagnostics-resource-state = \u72B6\u6001
diagnostics-resource-progress = \u5206\u5757
diagnostics-resource-bytes = \u5B57\u8282

diagnostics-telemetry-consent = \u9065\u6D4B\u540C\u610F
diagnostics-telemetry-active = \u5DF2\u542F\u7528
diagnostics-telemetry-private = \u79C1\u6709\u5BFC\u51FA
diagnostics-telemetry-public = \u516C\u5F00\u53D1\u5E03
diagnostics-telemetry-fields = \u516C\u5F00\u5B57\u6BB5
diagnostics-telemetry-expires = \u8FC7\u671F\u65F6\u95F4\uFF08\u6BEB\u79D2\uFF09
diagnostics-telemetry-digest = \u8303\u56F4\u6458\u8981
diagnostics-telemetry-enable-private = \u542F\u7528\u79C1\u6709\u5BFC\u51FA
diagnostics-telemetry-enable-public = \u542F\u7528\u516C\u5F00\u53D1\u5E03
diagnostics-telemetry-fields-input = \u516C\u5F00\u5B57\u6BB5\uFF08\u9017\u53F7\u5206\u9694\uFF09
diagnostics-telemetry-expires-at = \u540C\u610F\u5230\u671F\u65F6\u95F4\uFF08\u6BEB\u79D2\uFF09
diagnostics-telemetry-authorization-expires = \u6388\u6743\u5230\u671F\u65F6\u95F4\uFF08\u6BEB\u79D2\uFF09
diagnostics-telemetry-step-up = \u5DF2\u786E\u8BA4\u6240\u6709\u8005\u5F3A\u8BA4\u8BC1
diagnostics-telemetry-grant = \u6388\u4E88\u540C\u610F
diagnostics-telemetry-revoke = \u64A4\u9500\u540C\u610F
diagnostics-telemetry-granted = \u5DF2\u6388\u4E88\u9065\u6D4B\u540C\u610F
diagnostics-telemetry-revoked = \u5DF2\u64A4\u9500\u9065\u6D4B\u540C\u610F
diagnostics-telemetry-step-up-required = \u9700\u8981\u6240\u6709\u8005\u5F3A\u8BA4\u8BC1\u786E\u8BA4

diagnostics-support-inbox = \u652F\u6301\u6536\u4EF6\u7BB1
diagnostics-support-inbox-id = \u6536\u4EF6\u7BB1 ID
diagnostics-support-pending = \u5F85\u5904\u7406\u5305
diagnostics-support-invites = \u6709\u6548\u9080\u8BF7
diagnostics-support-readers = \u5DF2\u6388\u6743\u8BFB\u53D6\u8005

diagnostics-support-recipient = \u63A5\u6536\u65B9\u8BFB\u53D6\u8005 ID
diagnostics-support-code = \u9A8C\u8BC1\u7801
diagnostics-support-ttl-hours = \u6709\u6548\u671F\uFF08\u5C0F\u65F6\uFF09
diagnostics-support-invite-create = \u521B\u5EFA\u9080\u8BF7
diagnostics-support-invite-created = \u9080\u8BF7\u5DF2\u521B\u5EFA
diagnostics-support-reader-id = \u8BFB\u53D6\u8005 ID
diagnostics-support-reader-scopes = \u8303\u56F4\uFF08\u9017\u53F7\u5206\u9694\uFF09
diagnostics-support-reader-authorize = \u6388\u6743\u8BFB\u53D6\u8005
diagnostics-support-reader-authorized = \u8BFB\u53D6\u8005\u5DF2\u6388\u6743
diagnostics-support-reader-revoke = \u64A4\u9500\u8BFB\u53D6\u8005
diagnostics-support-reader-revoked = \u8BFB\u53D6\u8005\u5DF2\u64A4\u9500
diagnostics-telemetry-ingest = \u9065\u6D4B\u63A5\u5165
diagnostics-telemetry-ingest-running = \u8FD0\u884C\u4E2D
diagnostics-telemetry-ingest-listen = \u76D1\u542C
diagnostics-telemetry-ingest-window = \u7A97\u53E3\uFF08\u6BEB\u79D2\uFF09
diagnostics-telemetry-ingest-threshold = \u9608\u503C
diagnostics-telemetry-ingest-requests = \u8BF7\u6C42
diagnostics-telemetry-ingest-accepted = \u5DF2\u63A5\u53D7
diagnostics-telemetry-ingest-rejected = \u5DF2\u62D2\u7EDD

diagnostics-support-bundle-id = \u5305 ID
diagnostics-support-bundle-list = \u5217\u51FA\u5305
diagnostics-support-bundle-read = \u8BFB\u53D6\u5305
diagnostics-support-bundle-read-state = \u5DF2\u8BFB
diagnostics-support-bundle-sender = \u53D1\u9001\u8005
diagnostics-support-bundle-size = \u5927\u5C0F
diagnostics-support-bundle-envelope = \u4EE3\u7406\u4FE1\u5C01
diagnostics-support-bundle-digest = \u6458\u8981
diagnostics-support-bundle-untrusted = \u4E0D\u53D7\u4FE1\u4EFB\u5185\u5BB9
diagnostics-support-bundle-tools = \u5141\u8BB8\u5DE5\u5177\u8C03\u7528
diagnostics-support-bundle-respond = \u5141\u8BB8\u56DE\u590D
diagnostics-support-bundle-notice = \u63D0\u793A

setup-title = \u8BBE\u7F6E\u6B64\u8282\u70B9
setup-progress = \u5DF2\u5B8C\u6210 { $completed } / { $total } \u4E2A\u521D\u59CB\u6B65\u9AA4\u3002
setup-done = \u5DF2\u5B8C\u6210
setup-todo = \u5F85\u529E
setup-step-role = \u786E\u8BA4\u60A8\u7684\u89D2\u8272\u548C\u9884\u8BBE
setup-step-check = \u8FD0\u884C\u8FDE\u63A5\u68C0\u67E5
setup-step-contact = \u6DFB\u52A0\u53D7\u4FE1\u4EFB\u8054\u7CFB\u4EBA
setup-step-message = \u53D1\u9001\u7B2C\u4E00\u6761\u6D88\u606F
setup-open-connect = \u6253\u5F00\u8FDE\u63A5
setup-open-people = \u6253\u5F00\u8054\u7CFB\u4EBA
setup-open-messages = \u6253\u5F00\u6D88\u606F
setup-run-check = \u7ACB\u5373\u68C0\u67E5
setup-dismiss = \u9690\u85CF\u8BBE\u7F6E\u5411\u5BFC
setup-dismissed = \u8BBE\u7F6E\u5411\u5BFC\u5DF2\u9690\u85CF\u3002
setup-show = \u663E\u793A\u8BBE\u7F6E\u5411\u5BFC
setup-shown = \u8BBE\u7F6E\u5411\u5BFC\u5DF2\u663E\u793A\u3002

connection-check-title = \u68C0\u67E5\u8FDE\u63A5
connection-check-run = \u68C0\u67E5\u8FDE\u63A5
connection-check-intro = \u5BF9\u5F53\u524D\u5B88\u62A4\u8FDB\u7A0B\u8BCA\u65AD\u6267\u884C\u53EA\u8BFB\u68C0\u67E5\u3002\u4E0D\u4F1A\u81EA\u52A8\u66F4\u6539\u6216\u4FEE\u590D\u4EFB\u4F55\u5185\u5BB9\u3002
connection-check-done = \u8FDE\u63A5\u68C0\u67E5\u5B8C\u6210\uFF1A{ $actions } \u9879\u9700\u8981\u5904\u7406\uFF0C{ $notices } \u6761\u63D0\u793A\u3002
connection-check-summary-ok = \u6240\u6709\u5DF2\u68C0\u67E5\u9879\u770B\u8D77\u6765\u5C31\u7EEA\u3002
connection-check-summary-notices = \u672A\u53D1\u73B0\u963B\u585E\u95EE\u9898\uFF0C\u4F46\u8BF7\u67E5\u770B { $notices } \u6761\u63D0\u793A\u3002
connection-check-summary-actions = { $actions } \u9879\u9700\u8981\u5173\u6CE8\u3002\u8BF7\u6253\u5F00\u4E0B\u65B9\u76F8\u5E94\u754C\u9762\u3002
check-open-surface = \u6253\u5F00
check-status-failed = \u65E0\u6CD5\u8BFB\u53D6\u8282\u70B9\u72B6\u6001\u3002\u8BF7\u6253\u5F00\u8BCA\u65AD\u5E76\u68C0\u67E5\u5B88\u62A4\u8FDB\u7A0B\u65E5\u5FD7\u3002
check-suite-ok = \u5BC6\u7801\u5957\u4EF6 { $suite } \u4E3A { $state }\u3002
check-suite-action = \u5BC6\u7801\u5957\u4EF6 { $suite } \u4E3A { $state }\uFF1B\u4F9D\u8D56\u6B64\u8282\u70B9\u524D\u8BF7\u67E5\u770B\u5957\u4EF6\u72B6\u6001\u3002
check-duty-cycle-ok = \u65E0\u7EBF\u5360\u7A7A\u6BD4\u5408\u89C4\uFF08\u5DF2\u4F7F\u7528 { $utilization }%\uFF09\u3002
check-duty-cycle-action = \u65E0\u7EBF\u5360\u7A7A\u6BD4\u4E0D\u5408\u89C4\uFF08\u5DF2\u4F7F\u7528 { $utilization }%\uFF09\u3002\u8BF7\u68C0\u67E5\u7B56\u7565\u548C\u65E0\u7EBF\u7535\u8BBE\u7F6E\u3002
check-doctor-ok = Doctor \u62A5\u544A\u5B88\u62A4\u8FDB\u7A0B\u72B6\u6001\u5065\u5EB7\u3002
check-doctor-action = Doctor \u53D1\u73B0\u95EE\u9898\uFF0C\u53EF\u80FD\u9700\u8981\u68C0\u67E5\u6216\u4FEE\u590D\u3002
check-doctor-unavailable = \u65E0\u6CD5\u83B7\u5F97 Doctor \u8F93\u51FA\u3002\u8BF7\u6253\u5F00\u8BCA\u65AD\u76F4\u63A5\u67E5\u770B\u3002
check-leak-ok = \u6CC4\u6F0F\u6D4B\u8BD5\u901A\u8FC7\u4E86\u5168\u90E8 { $total } \u9879\u68C0\u67E5\u3002
check-leak-action = \u6CC4\u6F0F\u6D4B\u8BD5\u5931\u8D25\uFF1A{ $failed }\u3002\u8BF7\u68C0\u67E5 DNS\u3001\u8DEF\u7531\u548C\u7EC8\u6B62\u5F00\u5173\u8BBE\u7F6E\u3002
check-leak-unavailable = \u65E0\u6CD5\u83B7\u5F97\u6CC4\u6F0F\u6D4B\u8BD5\u8F93\u51FA\u3002\u8BF7\u5728\u8BCA\u65AD\u4E2D\u8FD0\u884C\u6CC4\u6F0F\u6D4B\u8BD5\u3002
check-peers-empty = \u5C1A\u65E0\u6D3B\u52A8\u5BF9\u7B49\u8282\u70B9\u3002\u5206\u4EAB\u60A8\u7684\u8054\u7CFB\u4EBA\u94FE\u63A5\u6216\u6DFB\u52A0\u5BF9\u7B49\u8282\u70B9\u4EE5\u8FDE\u63A5\u3002
check-path-empty = \u5B58\u5728 { $count } \u4E2A\u6D3B\u52A8\u5BF9\u7B49\u8282\u70B9\uFF0C\u4F46\u5C1A\u672A\u89C2\u5BDF\u5230\u6D3B\u52A8\u8DEF\u5F84\u3002
check-peers-ok = { $count } \u4E2A\u6D3B\u52A8\u5BF9\u7B49\u8282\u70B9\uFF0C\u5171 { $paths } \u6761\u6D3B\u52A8\u8DEF\u5F84\u3002
check-telemetry-on = \u9065\u6D4B\u5171\u4EAB\u5DF2\u542F\u7528\u3002\u5982\u975E\u6709\u610F\u5171\u4EAB\uFF0C\u8BF7\u68C0\u67E5\u5E76\u64A4\u9500\u3002
check-telemetry-off = \u9065\u6D4B\u5DF2\u5173\u95ED\u4E14\u672A\u5171\u4EAB\u3002
check-routing = \u5F53\u524D\u8DEF\u7531\u914D\u7F6E\uFF1A{ $profile }\u3002

privacy-summary-title = \u9690\u79C1\u4E0E\u5171\u4EAB\u6458\u8981
privacy-summary-intro = \u53EA\u8BFB\u6982\u89C8\u6700\u53EF\u80FD\u66B4\u9732\u6570\u636E\u7684\u8BBE\u7F6E\u3002\u4F7F\u7528\u94FE\u63A5\u67E5\u770B\u6216\u66F4\u6539\u5B83\u4EEC\u3002
privacy-telemetry = \u9065\u6D4B
privacy-kill-switch = VPN \u7EC8\u6B62\u5F00\u5173
privacy-routing = \u8DEF\u7531\u914D\u7F6E
privacy-dht = DHT \u53D1\u73B0
privacy-resolver = \u89E3\u6790\u5668
privacy-support = \u652F\u6301\u5171\u4EAB
privacy-on = \u5F00\u542F
privacy-off = \u5173\u95ED
privacy-unknown = \u672A\u62A5\u544A
privacy-support-value = { $pending } \u4E2A\u5F85\u5904\u7406\u5305\uFF0C{ $readers } \u4E2A\u5DF2\u6388\u6743\u8BFB\u8005
privacy-open-diagnostics = \u5728\u8BCA\u65AD\u4E2D\u67E5\u770B
privacy-open-network = \u5728\u7F51\u7EDC\u4E2D\u67E5\u770B
privacy-open-connect = \u5728\u8FDE\u63A5\u4E2D\u67E5\u770B

people-title = \u8054\u7CFB\u4EBA
people-intro = \u4E3A\u60A8\u4EA4\u6D41\u7684\u5BF9\u7B49\u8282\u70B9\u4FDD\u7559\u53CB\u597D\u540D\u79F0\uFF0C\u5E76\u5728\u6807\u8BB0\u8054\u7CFB\u4EBA\u5DF2\u9A8C\u8BC1\u524D\u901A\u8FC7\u5E26\u5916\u65B9\u5F0F\u6838\u5BF9\u5B89\u5168\u53F7\u7801\u3002\u8054\u7CFB\u4EBA\u548C\u9A8C\u8BC1\u4EC5\u662F\u672C\u673A\u8F85\u52A9\uFF0C\u7EDD\u4E0D\u4F1A\u81EA\u52A8\u6388\u4E88\u6743\u9650\u3002
people-your-link = \u60A8\u7684\u8054\u7CFB\u4EBA\u94FE\u63A5
contact-link-copy = \u590D\u5236\u94FE\u63A5
contact-link-copied = \u8054\u7CFB\u4EBA\u94FE\u63A5\u5DF2\u590D\u5236\u3002
contact-link-copy-unavailable = \u6B64\u73AF\u5883\u4E2D\u526A\u8D34\u677F\u4E0D\u53EF\u7528\u3002
people-link-explainer = \u8054\u7CFB\u4EBA\u94FE\u63A5\u4EC5\u5171\u4EAB\u60A8\u7684\u7AEF\u70B9\u6807\u8BC6\u7B26\u548C\u663E\u793A\u540D\u79F0\u3002\u4EFB\u4F55\u4EBA\u90FD\u53EF\u4EE5\u521B\u5EFA\u58F0\u79F0\u4EFB\u610F\u540D\u79F0\u7684\u94FE\u63A5\uFF0C\u56E0\u6B64\u8FDE\u63A5\u540E\u8BF7\u6838\u5BF9\u5B89\u5168\u53F7\u7801\u3002
people-link-unavailable = \u60A8\u7684\u672C\u673A\u7AEF\u70B9\u6807\u8BC6\u7B26\u5C1A\u4E0D\u53EF\u7528\u3002\u8BF7\u5148\u53D1\u9001\u6216\u63A5\u6536\u4E00\u6761\u6D88\u606F\uFF0C\u7136\u540E\u8FD4\u56DE\u6B64\u5904\u83B7\u53D6\u8054\u7CFB\u4EBA\u94FE\u63A5\u3002
contact-add-link-label = \u8054\u7CFB\u4EBA\u94FE\u63A5\u6216\u5BF9\u7B49\u8282\u70B9\u6807\u8BC6\u7B26
contact-add-link-placeholder = \u7C98\u8D34 p2p://contact?... \u6216\u5BF9\u7B49\u8282\u70B9\u6807\u8BC6\u7B26
contact-add-petname-label = \u53CB\u597D\u540D\u79F0\uFF08\u53EF\u9009\uFF09
contact-add-petname-placeholder = \u4F8B\u5982 Mira \u7684\u7B14\u8BB0\u672C
contact-add-button = \u6DFB\u52A0\u8054\u7CFB\u4EBA
contact-added = \u8054\u7CFB\u4EBA\u5DF2\u6DFB\u52A0\u3002\u8BF7\u5728\u6807\u8BB0\u5DF2\u9A8C\u8BC1\u524D\u6838\u5BF9\u5B89\u5168\u53F7\u7801\u3002
contact-updated = \u8054\u7CFB\u4EBA\u5DF2\u66F4\u65B0\u3002
contact-limit = \u5DF2\u8FBE\u5230\u8054\u7CFB\u4EBA\u4E0A\u9650\uFF084096\uFF09\u3002
contacts-empty = \u5C1A\u65E0\u8054\u7CFB\u4EBA\u3002\u4F7F\u7528\u5176\u8054\u7CFB\u4EBA\u94FE\u63A5\u6216\u5BF9\u7B49\u8282\u70B9\u6807\u8BC6\u7B26\u6DFB\u52A0\u3002
contact-card-label = \u8054\u7CFB\u4EBA { $name }
contact-verified = \u5DF2\u9A8C\u8BC1
contact-unverified = \u672A\u9A8C\u8BC1
contact-blocked = \u5DF2\u5728\u672C\u673A\u5C4F\u853D \u2014 \u6B64\u754C\u9762\u4F1A\u62D2\u7EDD\u5411\u8BE5\u5BF9\u7B49\u8282\u70B9\u53D1\u9001\u6D88\u606F\u5E76\u5728\u6B64\u9690\u85CF\u5176\u6D88\u606F\u3002\u8FD9\u4E0D\u662F\u7F51\u7EDC\u7EA7\u5C4F\u853D\u3002
contact-claimed-name = \u58F0\u660E\u7684\u540D\u79F0\uFF1A{ $name }\uFF08\u672A\u9A8C\u8BC1\uFF09\u3002
contact-message = \u7ED9 { $name } \u53D1\u6D88\u606F
contact-message-action = \u53D1\u6D88\u606F
contact-message-ready = \u5DF2\u51C6\u5907\u597D\u5411 { $name } \u53D1\u9001\u6D88\u606F\u3002
contact-verify-action = \u9A8C\u8BC1 { $name }
contact-unverify-action = \u53D6\u6D88\u9A8C\u8BC1 { $name }
contact-verify = \u6807\u8BB0\u4E3A\u5DF2\u9A8C\u8BC1
contact-unverify = \u6807\u8BB0\u4E3A\u672A\u9A8C\u8BC1
contact-block-action = \u5C4F\u853D { $name }
contact-unblock-action = \u53D6\u6D88\u5C4F\u853D { $name }
contact-block = \u5C4F\u853D
contact-unblock = \u53D6\u6D88\u5C4F\u853D
contact-remove-action = \u79FB\u9664 { $name }
contact-remove = \u79FB\u9664
contact-marked-verified = \u8054\u7CFB\u4EBA\u5728\u672C\u673A\u6807\u8BB0\u4E3A\u5DF2\u9A8C\u8BC1\u3002
contact-marked-unverified = \u8054\u7CFB\u4EBA\u5DF2\u6807\u8BB0\u4E3A\u672A\u9A8C\u8BC1\u3002
contact-blocked-notice = \u8054\u7CFB\u4EBA\u5DF2\u5728\u672C\u673A\u5C4F\u853D\u3002
contact-unblocked-notice = \u8054\u7CFB\u4EBA\u5DF2\u53D6\u6D88\u5C4F\u853D\u3002
contact-removed = \u8054\u7CFB\u4EBA\u5DF2\u79FB\u9664\u3002
contact-blocked-send = \u6B64\u8054\u7CFB\u4EBA\u5DF2\u5728\u672C\u673A\u5C4F\u853D\u3002\u53D1\u9001\u6D88\u606F\u524D\u8BF7\u53D6\u6D88\u5C4F\u853D\u3002
safety-calculating = \u6B63\u5728\u8BA1\u7B97\u5B89\u5168\u53F7\u7801\u2026
safety-unavailable = \u6B64\u73AF\u5883\u4E2D\u5B89\u5168\u53F7\u7801\u4E0D\u53EF\u7528\u3002
safety-local-missing = \u6BD4\u8F83\u524D\u8BF7\u6DFB\u52A0\u672C\u673A\u6807\u8BC6\u7B26\u3002
safety-number-label = \u5B89\u5168\u53F7\u7801
safety-number-explainer = \u8BF7\u901A\u8FC7\u5355\u72EC\u7684\u53D7\u4FE1\u4EFB\u6E20\u9053\u4E0E\u5BF9\u65B9\u6838\u5BF9\u6B64\u53F7\u7801\u3002\u6807\u8BB0\u5DF2\u9A8C\u8BC1\u4EC5\u662F\u672C\u5730\u63D0\u9192\uFF1B\u4E0D\u4F1A\u66F4\u6539\u5BC6\u94A5\u6216\u6388\u4E88\u6743\u9650\u3002
contact-label = \u8054\u7CFB\u4EBA { $name }

profiles-title = \u5DF2\u4FDD\u5B58\u7684\u8FDE\u63A5\u914D\u7F6E
profiles-intro = \u4E3A\u60A8\u590D\u7528\u7684\u8BBE\u7F6E\u4FDD\u5B58\u547D\u540D\u7684 TOML \u8865\u4E01\u3002\u52A0\u8F7D\u914D\u7F6E\u53EA\u4F1A\u586B\u5145\u7F51\u7EDC\u8349\u7A3F\uFF1B\u60A8\u4ECD\u9700\u89C4\u5212\u3001\u68C0\u67E5\u3001\u786E\u8BA4\u5E76\u5E94\u7528\u3002
profiles-empty = \u5C1A\u65E0\u5DF2\u4FDD\u5B58\u914D\u7F6E\u3002\u5728\u4E0B\u65B9\u914D\u7F6E\u8349\u7A3F\u5E76\u7528\u540D\u79F0\u4FDD\u5B58\u3002
profile-card-label = \u5DF2\u4FDD\u5B58\u914D\u7F6E { $name }
profile-show-patch = \u663E\u793A TOML \u8865\u4E01
profile-load-action = \u5C06 { $name } \u8F7D\u5165\u8349\u7A3F
profile-load = \u8F7D\u5165\u8349\u7A3F
profile-delete-action = \u5220\u9664\u914D\u7F6E { $name }
profile-delete = \u5220\u9664
profile-loaded = \u5DF2\u5C06\u914D\u7F6E { $name } \u8F7D\u5165\u7F51\u7EDC\u8349\u7A3F\u3002\u8BF7\u89C4\u5212\u914D\u7F6E\u4EE5\u4FBF\u5E94\u7528\u524D\u68C0\u67E5\u3002
profile-deleted = \u914D\u7F6E { $name } \u5DF2\u5220\u9664\u3002
profile-name-label = \u914D\u7F6E\u540D\u79F0
profile-name-placeholder = \u4F8B\u5982 \u79C1\u4EBA\u65C5\u884C
profile-description-label = \u63CF\u8FF0\uFF08\u53EF\u9009\uFF09
profile-save = \u5C06\u5F53\u524D\u8349\u7A3F\u4FDD\u5B58\u4E3A\u914D\u7F6E
profile-saved = \u914D\u7F6E { $name } \u5DF2\u4FDD\u5B58\u3002
profile-updated = \u914D\u7F6E { $name } \u5DF2\u66F4\u65B0\u3002
profile-limit = \u5DF2\u8FBE\u5230\u914D\u7F6E\u4E0A\u9650\uFF0832\uFF09\u3002

privacy-offline-pause = \u79BB\u7EBF\u6682\u505C
pause-title = \u79BB\u7EBF\u6682\u505C
pause-intro = \u6682\u505C\u4F1A\u505C\u6B62\u5B9E\u65F6\u5E27\u4F20\u8F93\u5E76\u6E05\u9664\u6D3B\u52A8\u7684 fast-path \u548C mesh-link \u4F1A\u8BDD\uFF0C\u540C\u65F6\u672C\u5730\u7BA1\u7406\u4ECD\u53EF\u7528\u3002\u6682\u505C\u539F\u56E0\u4F1A\u88AB\u6301\u4E45\u5316\uFF0C\u4EE5\u514D\u5D29\u6E83\u6216\u91CD\u542F\u540E\u9759\u9ED8\u6062\u590D\u6D41\u91CF\u3002
pause-status-paused = \u5DF2\u6682\u505C\uFF1A{ $reason }
pause-status-online = \u5728\u7EBF
pause-reason-label = \u6682\u505C\u539F\u56E0
pause-reason-placeholder = \u4F8B\u5982 \u7EF4\u62A4
pause-reason-required = \u6682\u505C\u524D\u8BF7\u8F93\u5165\u7B80\u77ED\u539F\u56E0\u3002
pause-action = \u6682\u505C\u7F51\u7EDC
pause-resume-action = \u6062\u590D\u7F51\u7EDC
pause-notice-paused = \u7F51\u7EDC\u5DF2\u6682\u505C\u3002\u672C\u5730\u7BA1\u7406\u4ECD\u53EF\u7528\u3002
pause-notice-resumed = \u7F51\u7EDC\u5DF2\u6062\u590D\u3002

plugins-permissions-card = \u63D2\u4EF6\u5B89\u88C5\u4E0E\u6743\u9650
plugins-permissions-intro = \u63D2\u4EF6\u662F\u9ED8\u8BA4\u62D2\u7EDD\u7684 WASI 0.3 \u7EC4\u4EF6\u3002\u5B89\u88C5\u9700\u8981\u5DF2\u7B7E\u540D\u7684\u6E05\u5355\u3001\u5339\u914D\u7684\u53D7\u9650\u4EE4\u724C\u4EE5\u53CA\u5141\u8BB8\u63D2\u4EF6\u754C\u9762\u7684\u89D2\u8272/\u4FE1\u5C01\u3002\u6B64\u9875\u9762\u672C\u8EAB\u7EDD\u4E0D\u4F1A\u6388\u4E88\u6743\u9650\u3002
plugins-install-guidance = \u5C06\u5DF2\u7B7E\u540D\u6E05\u5355\u548C wasm \u7EC4\u4EF6\u653E\u5230\u5B88\u62A4\u8FDB\u7A0B\u4E3B\u673A\u4E0A\uFF0C\u68C0\u67E5\u6E05\u5355\u8D44\u6E90\uFF0C\u7136\u540E\u5728\u914D\u7F6E\u4E2D\u542F\u7528 [plugins] \u5E76\u4F7F\u7528\u7ED1\u5B9A\u7684\u4EE4\u724C\u52A0\u8F7D\u7EC4\u4EF6\u3002
plugins-permissions-status = \u63D2\u4EF6\u4E3B\u673A
plugins-permissions-enabled = \u5DF2\u542F\u7528
plugins-permissions-disabled = \u5DF2\u7981\u7528
plugins-permissions-unreported = \u672A\u62A5\u544A
plugins-permissions-worlds = \u7EC4\u4EF6\u4E16\u754C\uFF1AHTTP \u670D\u52A1\u3001HTTP \u4E2D\u95F4\u4EF6\u3001\u804A\u5929\u548C blob \u5B58\u50A8\u3002
plugins-permissions-limits = \u5DF2\u914D\u7F6E\u7684\u8D44\u6E90\u4E0A\u9650
plugins-permissions-open-settings = \u68C0\u67E5\u63D2\u4EF6\u8BBE\u7F6E

workspace-extras-card = \u5171\u4EAB\u548C\u540C\u6B65\u6587\u4EF6\u5939
workspace-extras-intro = \u4FDD\u7559\u6587\u4EF6/\u7AD9\u70B9\u5171\u4EAB\u94FE\u63A5\u548C\u540C\u6B65\u6587\u4EF6\u5939\u9080\u8BF7\u7684\u672C\u5730\u63CF\u8FF0\u7B26\u3002\u8FD9\u4E9B\u8BB0\u5F55\u662F\u672C\u5730\u63A7\u5236\u9762\u5143\u6570\u636E\uFF1B\u5171\u4EAB\u4ECD\u9700\u8981\u53EF\u7528\u76EE\u6807\u548C\u5DF2\u6388\u6743\u5BF9\u7B49\u8282\u70B9\u3002
share-links-title = \u6587\u4EF6\u548C\u7AD9\u70B9\u5171\u4EAB\u94FE\u63A5
share-kind-label = \u76EE\u6807\u7C7B\u578B
share-kind-file = \u6587\u4EF6
share-kind-site = \u7AD9\u70B9
share-target-label = \u6587\u4EF6\u8DEF\u5F84\u6216\u7AD9\u70B9\u522B\u540D
share-label-label = \u6807\u7B7E\uFF08\u53EF\u9009\uFF09
share-create = \u521B\u5EFA\u5171\u4EAB\u94FE\u63A5
share-created = \u5171\u4EAB\u94FE\u63A5\u5DF2\u5728\u672C\u5730\u521B\u5EFA\u3002
share-deleted = \u5171\u4EAB\u94FE\u63A5\u5DF2\u5220\u9664\u3002
share-empty = \u5C1A\u65E0\u5171\u4EAB\u94FE\u63A5\u3002
share-link-explainer = \u5171\u4EAB\u94FE\u63A5\u662F\u672C\u5730 p2p \u63CF\u8FF0\u7B26\uFF1B\u53EA\u5171\u4EAB\u60A8\u6253\u7B97\u516C\u5F00\u7684\u76EE\u6807\u3002
share-copy = \u590D\u5236\u94FE\u63A5
share-copied = \u5171\u4EAB\u94FE\u63A5\u5DF2\u590D\u5236\u3002
sync-folders-title = \u540C\u6B65\u6587\u4EF6\u5939\u548C\u9080\u8BF7
sync-name-label = \u6587\u4EF6\u5939\u540D\u79F0
sync-path-label = \u672C\u5730\u6587\u4EF6\u5939\u8DEF\u5F84
sync-policy-label = \u51B2\u7A81\u7B56\u7565
sync-policy-prompt = \u8BE2\u95EE\u6211
sync-policy-prefer-local = \u4F18\u5148\u672C\u5730
sync-policy-prefer-remote = \u4F18\u5148\u8FDC\u7A0B
sync-add = \u6DFB\u52A0\u540C\u6B65\u6587\u4EF6\u5939
sync-created = \u540C\u6B65\u6587\u4EF6\u5939\u5DF2\u6DFB\u52A0\u3002
sync-deleted = \u540C\u6B65\u6587\u4EF6\u5939\u5DF2\u5220\u9664\u3002
sync-invite-rotated = \u540C\u6B65\u9080\u8BF7\u5DF2\u8F6E\u6362\u3002
sync-empty = \u5C1A\u65E0\u540C\u6B65\u6587\u4EF6\u5939\u3002
sync-invite-copy = \u590D\u5236\u9080\u8BF7
sync-invite-copied = \u540C\u6B65\u9080\u8BF7\u5DF2\u590D\u5236\u3002
sync-rotate = \u8F6E\u6362\u9080\u8BF7
sync-conflicts-title = \u51B2\u7A81\u961F\u5217
sync-conflicts-empty = \u672A\u8BB0\u5F55\u540C\u6B65\u51B2\u7A81\u3002
sync-conflict-resolved = \u540C\u6B65\u51B2\u7A81\u5DF2\u5728\u672C\u5730\u6807\u8BB0\u4E3A\u89E3\u51B3\u3002
sync-resolve = \u6807\u8BB0\u4E3A\u89E3\u51B3
sync-resolved = \u5DF2\u89E3\u51B3
sync-unresolved = \u672A\u89E3\u51B3

dns-card = \u672C\u5730 DNS \u5B58\u6839\u548C\u9ED1\u540D\u5355
dns-intro = \u672C\u5730 UDP \u5B58\u6839\u5BF9\u5DF2\u963B\u6B62\u57DF\u540D\u8FD4\u56DE NXDOMAIN\uFF0C\u5E76\u5728\u914D\u7F6E\u4E86\u4E0A\u6E38\u65F6\u8F6C\u53D1\u5141\u8BB8\u7684\u67E5\u8BE2\u3002\u767D\u540D\u5355\u6761\u76EE\u4F18\u5148\u4E8E\u9ED1\u540D\u5355\u6761\u76EE\u3002
dns-status = \u5B58\u6839\u72B6\u6001
dns-enabled = \u5DF2\u542F\u7528
dns-disabled = \u5DF2\u7981\u7528
dns-listen = \u76D1\u542C\u5730\u5740
dns-upstream = \u4E0A\u6E38
dns-queries = \u67E5\u8BE2
dns-blocked = \u5DF2\u963B\u6B62
dns-forwarded = \u5DF2\u8F6C\u53D1
dns-errors = \u9519\u8BEF
dns-entries = \u89C4\u5219\u6761\u76EE
dns-blocklist-label = \u9ED1\u540D\u5355
dns-allowlist-label = \u767D\u540D\u5355\uFF08\u8986\u76D6\u9ED1\u540D\u5355\uFF09
dns-update = \u4FDD\u5B58 DNS \u89C4\u5219
dns-updated = DNS \u89C4\u5219\u5DF2\u4FDD\u5B58\u3002
dns-stub-none = \u65E0

plugins-installed-title = \u5DF2\u5B89\u88C5\u63D2\u4EF6
plugins-installed-empty = \u5C1A\u672A\u5B89\u88C5\u63D2\u4EF6\u3002
plugins-installed-id = \u63D2\u4EF6 ID
plugins-installed-status = \u72B6\u6001
plugins-install-path-manifest = \u5DF2\u7B7E\u540D\u6E05\u5355\u8DEF\u5F84
plugins-install-path-wasm = Wasm \u7EC4\u4EF6\u8DEF\u5F84
plugins-install-token-chain = \u59D4\u6258\u94FE\uFF08\u5341\u516D\u8FDB\u5236\uFF0C\u6BCF\u884C\u4E00\u4E2A\uFF09
plugins-install-confirm = \u6211\u5DF2\u68C0\u67E5\u5DF2\u7B7E\u540D\u6E05\u5355\u548C\u53D7\u9650\u59D4\u6258\u94FE
plugins-install-button = \u5B89\u88C5\u5E76\u542F\u52A8\u63D2\u4EF6
plugins-installed-notice = \u63D2\u4EF6 { $id } \u5DF2\u5B89\u88C5\u5E76\u542F\u52A8\u3002
plugins-install-required = \u8BF7\u586B\u5199\u6E05\u5355\u8DEF\u5F84\u3001\u7EC4\u4EF6\u8DEF\u5F84\u548C\u4EE4\u724C\u94FE\uFF0C\u5E76\u5728\u5B89\u88C5\u524D\u786E\u8BA4\u5DF2\u68C0\u67E5\u3002

share-preview = \u9884\u89C8\u5185\u5BB9
share-preview-notice = \u5171\u4EAB\u94FE\u63A5 { $id } \u8FD4\u56DE\u4E86 { $size } \u5B57\u8282\uFF08\u6458\u8981 { $digest }\uFF09\u3002
share-delete = \u5220\u9664\u5171\u4EAB\u94FE\u63A5
sync-delete = \u5220\u9664\u540C\u6B65\u6587\u4EF6\u5939
diagnostics-support-invite-message = \u5DF2\u7B7E\u540D\u9080\u8BF7\u6D88\u606F\uFF08\u5341\u516D\u8FDB\u5236\uFF09
sync-resolution-local = \u672C\u5730\u89E3\u51B3
emergency-stop-reason = \u64CD\u4F5C\u5458\u7D27\u6025\u505C\u6B62
validation-peer-length = \u8054\u7CFB\u4EBA\u6807\u8BC6\u7B26\u5FC5\u987B\u5728 1 \u5230 4096 \u4E2A\u5B57\u7B26\u4E4B\u95F4\u3002
validation-peer-chars = \u8054\u7CFB\u4EBA\u6807\u8BC6\u7B26\u4E0D\u5F97\u5305\u542B\u63A7\u5236\u5B57\u7B26\u6216\u7A7A\u767D\u3002
validation-contact-name-required = \u8054\u7CFB\u4EBA\u540D\u79F0\u4E3A\u5FC5\u586B\u9879\u3002
validation-contact-name-length = \u8054\u7CFB\u4EBA\u540D\u79F0\u6700\u591A\u4E3A 64 \u4E2A\u53EF\u6253\u5370\u5B57\u7B26\u3002
validation-profile-name = \u914D\u7F6E\u540D\u79F0\u5FC5\u987B\u5728 1 \u5230 48 \u4E2A\u53EF\u6253\u5370\u5B57\u7B26\u4E4B\u95F4\u3002
validation-profile-description = \u914D\u7F6E\u63CF\u8FF0\u6700\u591A\u4E3A 160 \u4E2A\u53EF\u6253\u5370\u5B57\u7B26\u3002
validation-profile-toml-empty = \u914D\u7F6E TOML \u4E0D\u80FD\u4E3A\u7A7A\u3002
validation-profile-toml-size = \u914D\u7F6E TOML \u8FC7\u5927\u3002
validation-profile-toml-control = \u914D\u7F6E TOML \u4E0D\u5F97\u5305\u542B\u63A7\u5236\u5B57\u7B26\u3002
validation-profile-toml-secrets = \u914D\u7F6E\u4E0D\u80FD\u5305\u542B\u673A\u5BC6\u3002
validation-profile-toml-unsupported = \u914D\u7F6E TOML \u5305\u542B\u4E0D\u53D7\u652F\u6301\u7684\u884C\u3002
validation-profile-toml-section = \u914D\u7F6E TOML \u8282\u6807\u9898\u65E0\u6548\u3002
validation-profile-toml-key = \u914D\u7F6E TOML \u952E\u65E0\u6548\u3002
validation-profile-toml-role = \u914D\u7F6E\u4E0D\u80FD\u66F4\u6539\u8282\u70B9\u89D2\u8272\u6216\u5305\u542B\u673A\u5BC6\u3002
validation-profile-toml-line = \u914D\u7F6E TOML \u884C\u8FC7\u957F\u3002
validation-contact-link-empty = \u8BF7\u7C98\u8D34\u8054\u7CFB\u4EBA\u94FE\u63A5\u6216\u5BF9\u7B49\u8282\u70B9\u6807\u8BC6\u7B26\u3002
validation-contact-link-malformed = \u8054\u7CFB\u4EBA\u94FE\u63A5\u683C\u5F0F\u65E0\u6548\u3002
validation-contact-link = \u8BE5\u94FE\u63A5\u4E0D\u662F p2p \u8054\u7CFB\u4EBA\u94FE\u63A5\u3002
`,ar:`# Machine-generated translation; pending human review.
# quantlinks control plane UI catalog (ar)
app-title = \u0644\u0648\u062D\u0629 \u062A\u062D\u0643\u0645 quantlinks
skip-content = \u0627\u0646\u062A\u0642\u0644 \u0625\u0644\u0649 \u0627\u0644\u0645\u062D\u062A\u0648\u0649 \u0627\u0644\u0631\u0626\u064A\u0633\u064A
nav-label = \u0627\u0644\u062A\u0646\u0642\u0644 \u0627\u0644\u0631\u0626\u064A\u0633\u064A
nav-overview = \u0646\u0638\u0631\u0629 \u0639\u0627\u0645\u0629
nav-connect = \u0627\u0644\u0627\u062A\u0635\u0627\u0644
nav-peers-requests = \u0627\u0644\u0623\u0642\u0631\u0627\u0646 \u0648\u0627\u0644\u0637\u0644\u0628\u0627\u062A
nav-transfers = \u0627\u0644\u0646\u0642\u0644
nav-sites = \u0627\u0644\u0645\u0648\u0627\u0642\u0639
nav-media = \u0627\u0644\u0648\u0633\u0627\u0626\u0637
nav-plugins = \u0627\u0644\u0625\u0636\u0627\u0641\u0627\u062A
nav-network = \u0627\u0644\u0634\u0628\u0643\u0629
nav-policy = \u0627\u0644\u0633\u064A\u0627\u0633\u0629
nav-resilience = \u0627\u0644\u0645\u0631\u0648\u0646\u0629
nav-diagnostics = \u0627\u0644\u062A\u0634\u062E\u064A\u0635
nav-settings = \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A
nav-docs = \u0627\u0644\u0648\u062B\u0627\u0626\u0642
locale-label = \u0627\u0644\u0644\u063A\u0629
locale-en = English
locale-fr = Fran\xE7ais
locale-zh-CN = \u7B80\u4F53\u4E2D\u6587
locale-ar = \u0627\u0644\u0639\u0631\u0628\u064A\u0629
locale-es = Espa\xF1ol
locale-pseudo = \u0644\u063A\u0629 \u0632\u0627\u0626\u0641\u0629
locale-changed = \u062A\u0645 \u062A\u063A\u064A\u064A\u0631 \u0627\u0644\u0644\u063A\u0629.
help-link-aria = \u0627\u0641\u062A\u062D \u0627\u0644\u0645\u0633\u0627\u0639\u062F\u0629 \u0644\u0640 { $control }
loading = \u062C\u0627\u0631\u064D \u062A\u062D\u0645\u064A\u0644 \u0628\u064A\u0627\u0646\u0627\u062A \u0644\u0648\u062D\u0629 \u0627\u0644\u062A\u062D\u0643\u0645\u2026
refresh = \u062A\u062D\u062F\u064A\u062B
refreshed = \u062A\u0645 \u062A\u062D\u062F\u064A\u062B \u0627\u0644\u062D\u0627\u0644\u0629.
confirm-required = \u064A\u0644\u0632\u0645 \u062A\u0623\u0643\u064A\u062F \u0642\u0628\u0644 \u0647\u0630\u0627 \u0627\u0644\u0625\u062C\u0631\u0627\u0621.
yes = \u0646\u0639\u0645
no = \u0644\u0627
compliant = \u0645\u0645\u062A\u062B\u0644
non-compliant = \u063A\u064A\u0631 \u0645\u0645\u062A\u062B\u0644
contact-window-active = \u0646\u0634\u0637\u0629
contact-window-closed = \u0645\u063A\u0644\u0642\u0629
footer-renderer-boundary = \u0627\u0644\u0639\u0627\u0631\u0636 \u0639\u0645\u064A\u0644 \u0628\u0644\u0627 \u0635\u0644\u0627\u062D\u064A\u0627\u062A: \u0644\u0627 \u064A\u062D\u062A\u0641\u0638 \u0628\u0645\u0641\u0627\u062A\u064A\u062D\u060C \u0648\u062A\u062C\u0631\u064A \u0643\u0644 \u0627\u0644\u0627\u0633\u062A\u062F\u0639\u0627\u0621\u0627\u062A \u0639\u0628\u0631 \u0648\u0627\u062C\u0647\u0629 net-api \u0627\u0644\u0645\u062D\u0644\u064A\u0629.
footer-build = \u0627\u0644\u0625\u0635\u062F\u0627\u0631 { $version } \xB7 \u0648\u062B\u0627\u0626\u0642 \u0645\u062F\u0645\u062C\u0629 \u0648\u0645\u0624\u0631\u062E\u0629
connection-status-aria = \u062D\u0627\u0644\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644: { $state }
connection-direct = \u0645\u0628\u0627\u0634\u0631
connection-relay = \u0639\u0628\u0631 \u0645\u0631\u062D\u0651\u0644
connection-degraded = \u0645\u062A\u062F\u0647\u0648\u0631
connection-blocked = \u0645\u062D\u062C\u0648\u0628
overview-title = \u0646\u0638\u0631\u0629 \u0639\u0627\u0645\u0629
overview-intro = \u062F\u0648\u0631 \u0627\u0644\u0639\u0642\u062F\u0629 \u0648\u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0633\u0628\u0642 \u0627\u0644\u0646\u0634\u0637 \u0648\u062D\u0627\u0644\u0629 \u0627\u0644\u062D\u0632\u0645\u0629 \u0648\u0642\u064A\u0627\u0633\u0627\u062A \u0627\u0644\u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u0645\u0628\u0627\u0634\u0631\u0629 \u0645\u0646 \u0648\u0627\u062C\u0647\u0629 \u0627\u0644\u0625\u062F\u0627\u0631\u0629 \u0627\u0644\u0645\u062D\u0644\u064A\u0629.
overview-status-card = \u062D\u0627\u0644\u0629 \u0627\u0644\u0639\u0642\u062F\u0629
overview-role = \u0627\u0644\u062F\u0648\u0631
overview-preset = \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0633\u0628\u0642 \u0627\u0644\u0646\u0634\u0637
overview-generation = \u062C\u064A\u0644 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A
overview-envelope = \u0627\u0644\u0646\u0637\u0627\u0642
overview-connection = \u0627\u0644\u0627\u062A\u0635\u0627\u0644
overview-peers = \u0627\u0644\u0623\u0642\u0631\u0627\u0646
active-peers = { $count ->
    [zero] \u0644\u0627 \u0623\u0642\u0631\u0627\u0646 \u0646\u0634\u0637\u0648\u0646
    [one] { $count } \u0642\u0631\u064A\u0646 \u0646\u0634\u0637
    [two] { $count } \u0642\u0631\u064A\u0646\u0627\u0646 \u0646\u0634\u0637\u0627\u0646
    [few] { $count } \u0623\u0642\u0631\u0627\u0646 \u0646\u0634\u0637\u0648\u0646
    [many] { $count } \u0642\u0631\u064A\u0646\u064B\u0627 \u0646\u0634\u0637\u064B\u0627
   *[other] { $count } \u0642\u0631\u064A\u0646 \u0646\u0634\u0637
}
overview-queue = \u0639\u0645\u0642 \u0627\u0644\u0637\u0627\u0628\u0648\u0631
overview-airtime = \u0627\u0633\u062A\u062E\u062F\u0627\u0645 \u0632\u0645\u0646 \u0627\u0644\u0628\u062B
overview-suite = \u0627\u0644\u062D\u0632\u0645\u0629
overview-contact-window = \u0646\u0627\u0641\u0630\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644
overview-duty-cycle = \u062D\u0627\u0644\u0629 \u062F\u0648\u0631\u0629 \u0627\u0644\u0639\u0645\u0644: { $state }.
overview-paths = \u0645\u0639\u062F\u0644 \u0627\u0644\u0646\u0642\u0644 \u0648\u0632\u0645\u0646 \u0627\u0644\u0630\u0647\u0627\u0628 \u0648\u0627\u0644\u0625\u064A\u0627\u0628 \u0644\u0643\u0644 \u0645\u0633\u0627\u0631
overview-paths-caption = \u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u0623\u0642\u0631\u0627\u0646 \u0627\u0644\u0646\u0634\u0637\u0629
overview-no-paths = \u0644\u0645 \u062A\u064F\u0644\u0627\u062D\u0638 \u0623\u062D\u062F\u0627\u062B \u0645\u0633\u0627\u0631 \u0644\u0644\u0623\u0642\u0631\u0627\u0646 \u0628\u0639\u062F.
overview-peer = \u0627\u0644\u0642\u0631\u064A\u0646
overview-path = \u0627\u0644\u0645\u0633\u0627\u0631
overview-kind = \u0627\u0644\u0646\u0648\u0639
overview-rtt = \u0632\u0645\u0646 \u0627\u0644\u0630\u0647\u0627\u0628 \u0648\u0627\u0644\u0625\u064A\u0627\u0628
overview-throughput = \u0645\u0639\u062F\u0644 \u0627\u0644\u0646\u0642\u0644
connect-title = \u0627\u0644\u0627\u062A\u0635\u0627\u0644
connect-description = \u0627\u062E\u062A\u0631 \u0625\u0639\u062F\u0627\u062F\u064B\u0627 \u0645\u0633\u0628\u0642\u064B\u0627 \u0644\u0644\u0646\u064A\u0629. \u064A\u0648\u0636\u062D \u0643\u0644 \u0625\u0639\u062F\u0627\u062F \u0645\u0627 \u064A\u062D\u0645\u064A\u0647 \u0648\u0645\u0627 \u064A\u0643\u0634\u0641\u0647 \u0642\u0628\u0644 \u062A\u062E\u0637\u064A\u0637 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A.
connect-preset-label = \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0633\u0628\u0642
connect-presets-card = \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0646\u064A\u0629 \u0627\u0644\u0645\u0633\u0628\u0642\u0629
connect-preset-fast-transfer = \u0646\u0642\u0644 \u0633\u0631\u064A\u0639
connect-preset-private-browse = \u062A\u0635\u0641\u062D \u062E\u0627\u0635
connect-preset-anonymous = \u0645\u062C\u0647\u0648\u0644
connect-preset-lan-mesh = \u0634\u0628\u0643\u0629 \u0645\u062D\u0644\u064A\u0629
connect-preset-field = \u0645\u064A\u062F\u0627\u0646\u064A
connect-preset-deep-space = \u0641\u0636\u0627\u0621 \u0639\u0645\u064A\u0642
connect-protection-fast-transfer = \u064A\u0639\u0638\u0645 \u0645\u0639\u062F\u0644 \u0627\u0644\u0646\u0642\u0644 \u0639\u0628\u0631 QUIC \u0627\u0644\u0645\u0628\u0627\u0634\u0631 \u0648\u0645\u062A\u0639\u062F\u062F \u0627\u0644\u0645\u0633\u0627\u0631\u0627\u062A \u0645\u0639 \u0643\u0634\u0641 \u0639\u0646\u0627\u0648\u064A\u0646 \u0627\u0644\u0623\u0642\u0631\u0627\u0646 \u0627\u0644\u0645\u0628\u0627\u0634\u0631\u064A\u0646.
connect-protection-private-browse = \u064A\u0639\u0632\u0644 \u062D\u0631\u0643\u0629 \u0627\u0644\u0634\u0628\u0643\u0629 \u0627\u0644\u0645\u062A\u0631\u0627\u0643\u0628\u0629 \u0639\u0646 DNS \u0627\u0644\u0639\u0627\u0645 \u0648\u064A\u0645\u0631\u0631\u0647\u0627 \u0639\u0628\u0631 \u0623\u0642\u0631\u0627\u0646 \u0645\u0648\u062B\u0648\u0642\u064A\u0646.
connect-protection-anonymous = \u064A\u0645\u0631\u0631 \u0627\u0644\u062D\u0631\u0643\u0629 \u0639\u0628\u0631 \u062D\u0631\u0627\u0633 \u0645\u062A\u0631\u0627\u0643\u0628\u064A\u0646 \u0644\u062A\u0642\u0644\u064A\u0644 \u0627\u0644\u0627\u0631\u062A\u0628\u0627\u0637 \u0628\u0648\u0627\u0633\u0637\u0629 \u0627\u0644\u0645\u0631\u0627\u0642\u0628\u064A\u0646\u061B \u0645\u0639\u062F\u0644 \u0627\u0644\u0646\u0642\u0644 \u0623\u0642\u0644 \u0639\u0645\u062F\u064B\u0627.
connect-protection-lan-mesh = \u064A\u0628\u0642\u064A \u0627\u0644\u062D\u0631\u0643\u0629 \u062F\u0627\u062E\u0644 \u0634\u0628\u0643\u0629 \u0627\u0644\u0648\u0635\u0644\u0629 \u0627\u0644\u0645\u062D\u0644\u064A\u0629 \u0644\u0644\u0623\u062C\u0647\u0632\u0629 \u0627\u0644\u0642\u0631\u064A\u0628\u0629 \u062F\u0648\u0646 \u0627\u0643\u062A\u0634\u0627\u0641 \u0639\u0627\u0645.
connect-protection-field = \u064A\u062E\u062A\u0627\u0631 \u0645\u0633\u062A\u0648\u0649 \u062D\u0632\u0645 E0 \u0648\u0633\u0644\u0648\u0643 \u0627\u0644\u0645\u0631\u062D\u0651\u0644 \u0627\u0644\u0645\u0642\u064A\u0651\u062F\u061B \u0627\u0644\u0648\u0633\u0627\u0626\u0637 \u0627\u0644\u062D\u064A\u0629 \u0648VPN \u0639\u0628\u0631 TUN \u063A\u064A\u0631 \u0645\u062A\u0627\u062D\u0629.
connect-protection-deep-space = \u064A\u062E\u062A\u0627\u0631 \u0646\u0648\u0627\u0641\u0630 \u0627\u062A\u0635\u0627\u0644 \u063A\u064A\u0631 \u0645\u062A\u0632\u0627\u0645\u0646\u0629 \u0648\u062A\u0633\u0644\u064A\u0645 \u0627\u0644\u0641\u0636\u0627\u0621 \u0627\u0644\u0639\u0645\u064A\u0642\u061B \u0644\u0627 \u062A\u062A\u0648\u0641\u0631 \u0648\u0633\u0627\u0626\u0637 \u062B\u0646\u0627\u0626\u064A\u0629 \u0627\u0644\u0627\u062A\u062C\u0627\u0647.
connect-select-preset = \u0627\u062E\u062A\u0631 \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0633\u0628\u0642 { $preset }
connect-preset-changed = \u062A\u0645 \u0636\u0628\u0637 \u0645\u0639\u0627\u064A\u0646\u0629 \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0633\u0628\u0642 \u0639\u0644\u0649 { $preset }.
connect-preset-applied = \u062A\u0645 \u062A\u0637\u0628\u064A\u0642 \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0633\u0628\u0642: { $preset }.
peers-title = \u0627\u0644\u0623\u0642\u0631\u0627\u0646 \u0648\u0627\u0644\u0637\u0644\u0628\u0627\u062A
peers-intro = \u062A\u0638\u0647\u0631 \u062A\u0641\u0648\u064A\u0636\u0627\u062A \u0627\u0644\u0642\u062F\u0631\u0627\u062A \u0627\u0644\u0645\u0639\u0644\u0642\u0629 \u0643\u0645\u0639\u0627\u064A\u0646\u0627\u062A \u062A\u0623\u062B\u064A\u0631 \u0645\u0639 \u0633\u0644\u0633\u0644\u0629 \u0627\u0644\u0645\u0635\u062F\u0631 \u0648\u0625\u0644\u063A\u0627\u0621 \u0645\u062D\u062F\u0648\u062F \u0627\u0644\u0646\u0637\u0627\u0642.
peers-summary-card = \u0645\u0644\u062E\u0635 \u0627\u0644\u0623\u0642\u0631\u0627\u0646
requests-title = \u0627\u0644\u0648\u0627\u0631\u062F\u0627\u062A \u0627\u0644\u0645\u0639\u0644\u0642\u0629 \u0644\u0644\u062A\u0641\u0648\u064A\u0636
requests-intro = \u0631\u0627\u062C\u0639 \u0627\u0644\u062A\u0623\u062B\u064A\u0631 \u0648\u0633\u0644\u0633\u0644\u0629 \u0627\u0644\u0645\u0635\u062F\u0631 \u0648\u0627\u0644\u0646\u0637\u0627\u0642 \u0642\u0628\u0644 \u0645\u0646\u062D \u0627\u0644\u0635\u0644\u0627\u062D\u064A\u0629. \u0644\u0627 \u062A\u0643\u0634\u0641 \u0645\u0631\u0627\u062C\u0639\u0629 \u0627\u0644\u0637\u0644\u0628 \u0623\u064A \u0631\u0645\u0632 \u0623\u0648\u0644\u064A.
requests-empty = \u0644\u0627 \u062A\u0648\u062C\u062F \u0637\u0644\u0628\u0627\u062A \u062A\u0641\u0648\u064A\u0636 \u0645\u0639\u0644\u0642\u0629.
delegation-count = { $count ->
    [zero] \u0644\u0627 \u062A\u0641\u0648\u064A\u0636\u0627\u062A \u0645\u0639\u0644\u0642\u0629
    [one] \u062A\u0641\u0648\u064A\u0636 \u0648\u0627\u062D\u062F \u0645\u0639\u0644\u0642
    [two] \u062A\u0641\u0648\u064A\u0636\u0627\u0646 \u0645\u0639\u0644\u0642\u0627\u0646
    [few] { $count } \u062A\u0641\u0648\u064A\u0636\u0627\u062A \u0645\u0639\u0644\u0642\u0629
    [many] { $count } \u062A\u0641\u0648\u064A\u0636\u064B\u0627 \u0645\u0639\u0644\u0642\u064B\u0627
   *[other] { $count } \u062A\u0641\u0648\u064A\u0636 \u0645\u0639\u0644\u0642
}
delegation-card-label = \u0637\u0644\u0628 \u062A\u0641\u0648\u064A\u0636 \u0645\u0646 { $requester }
granted-by = { $name } { $gender ->
    [masculine] (\u0647\u0648)
    [feminine] (\u0647\u064A)
   *[other] (\u0647\u0645)
}
delegation-effect-preview = \u0645\u0639\u0627\u064A\u0646\u0629 \u0627\u0644\u062A\u0623\u062B\u064A\u0631
delegation-effect-read-files = \u064A\u0645\u0643\u0646\u0647 \u0642\u0631\u0627\u0621\u0629 { $resource } \u062D\u062A\u0649 { $expires }.
delegation-effect-send-media = \u064A\u0645\u0643\u0646\u0647 \u0625\u0631\u0633\u0627\u0644 \u0648\u0627\u0633\u062A\u0642\u0628\u0627\u0644 { $resource } \u062D\u062A\u0649 { $expires }.
delegation-effect-write-site = \u064A\u0645\u0643\u0646\u0647 \u0646\u0634\u0631 \u062A\u062D\u062F\u064A\u062B\u0627\u062A \u0639\u0644\u0649 { $resource } \u062D\u062A\u0649 { $expires }.
expires-relative = \u064A\u0646\u062A\u0647\u064A { $relative }.
delegation-provenance = \u0633\u0644\u0633\u0644\u0629 \u0627\u0644\u0645\u0635\u062F\u0631
provenance-root = \u062C\u0644\u0633\u0629 \u0627\u0644\u062C\u0630\u0631: { $signer }
provenance-device = \u062A\u0641\u0648\u064A\u0636 \u0627\u0644\u062C\u0647\u0627\u0632: { $signer }
provenance-plugin = \u0637\u0644\u0628 \u0627\u0644\u0625\u0636\u0627\u0641\u0629: { $signer }
delegation-scopes = \u0642\u062F\u0631\u0627\u062A \u0645\u062D\u062F\u0648\u062F\u0629 \u0627\u0644\u0646\u0637\u0627\u0642
delegation-no-raw = \u0644\u0627 \u062A\u0638\u0647\u0631 \u0627\u0644\u0631\u0645\u0648\u0632 \u0627\u0644\u0623\u0648\u0644\u064A\u0629 \u0648\u0644\u0627 \u0645\u0648\u0627\u062F \u0627\u0644\u0645\u0641\u0627\u062A\u064A\u062D \u0647\u0646\u0627 \u0623\u0628\u062F\u064B\u0627.
request-developer-disclosure = \u0625\u0641\u0635\u0627\u062D \u0644\u0644\u0645\u0637\u0648\u0631\u064A\u0646 (\u0627\u0644\u062A\u0631\u0645\u064A\u0632\u0627\u062A \u0648CID)
request-encoding = \u0627\u0644\u062A\u0631\u0645\u064A\u0632
request-cid = CID
request-byte-range = \u0646\u0637\u0627\u0642 \u0627\u0644\u0628\u0627\u064A\u062A\u0627\u062A
delegation-revoke = \u0625\u0644\u063A\u0627\u0621 \u0647\u0630\u0627 \u0627\u0644\u062A\u0641\u0648\u064A\u0636
delegation-revoked-status = \u0623\u064F\u0644\u063A\u064A \u0627\u0644\u062A\u0641\u0648\u064A\u0636\u061B \u064A\u064F\u062D\u0638\u0631 \u0623\u064A \u0627\u0633\u062A\u062E\u062F\u0627\u0645 \u0645\u0633\u062A\u0642\u0628\u0644\u064A \u0641\u0648\u0631\u064B\u0627.
delegation-revoke-failed = \u0644\u0645 \u064A\u064F\u0644\u063A\u0650 \u0627\u0644\u0628\u0631\u0646\u0627\u0645\u062C \u0627\u0644\u062E\u0641\u064A \u0647\u0630\u0627 \u0627\u0644\u062A\u0641\u0648\u064A\u0636.
delegation-revoked-count = { $count ->
    [zero] \u0644\u0645 \u064A\u064F\u0644\u063A\u064E \u0623\u064A \u062A\u0641\u0648\u064A\u0636 \u0641\u064A \u0647\u0630\u0647 \u0627\u0644\u062C\u0644\u0633\u0629.
    [one] \u0623\u064F\u0644\u063A\u064A \u062A\u0641\u0648\u064A\u0636 \u0648\u0627\u062D\u062F \u0641\u064A \u0647\u0630\u0647 \u0627\u0644\u062C\u0644\u0633\u0629.
    [two] \u0623\u064F\u0644\u063A\u064A \u062A\u0641\u0648\u064A\u0636\u0627\u0646 \u0641\u064A \u0647\u0630\u0647 \u0627\u0644\u062C\u0644\u0633\u0629.
    [few] \u0623\u064F\u0644\u063A\u064A { $count } \u062A\u0641\u0648\u064A\u0636\u0627\u062A \u0641\u064A \u0647\u0630\u0647 \u0627\u0644\u062C\u0644\u0633\u0629.
    [many] \u0623\u064F\u0644\u063A\u064A { $count } \u062A\u0641\u0648\u064A\u0636\u064B\u0627 \u0641\u064A \u0647\u0630\u0647 \u0627\u0644\u062C\u0644\u0633\u0629.
   *[other] \u0623\u064F\u0644\u063A\u064A { $count } \u062A\u0641\u0648\u064A\u0636 \u0641\u064A \u0647\u0630\u0647 \u0627\u0644\u062C\u0644\u0633\u0629.
}
transfers-title = \u0627\u0644\u0646\u0642\u0644
workloads-caption = \u0623\u0639\u0628\u0627\u0621 \u0627\u0644\u0639\u0645\u0644 \u0627\u0644\u062E\u0627\u0636\u0639\u0629 \u0644\u0644\u0625\u0634\u0631\u0627\u0641
workloads-empty = \u0644\u0627 \u062A\u0648\u062C\u062F \u0623\u0639\u0628\u0627\u0621 \u0639\u0645\u0644 \u0645\u0646 \u0647\u0630\u0627 \u0627\u0644\u0646\u0648\u0639.
workload-id = \u0627\u0644\u0645\u0639\u0631\u0641
workload-kind = \u0627\u0644\u0646\u0648\u0639
workload-state = \u0627\u0644\u062D\u0627\u0644\u0629
workload-cause = \u0627\u0644\u0633\u0628\u0628 \u0627\u0644\u0646\u0647\u0627\u0626\u064A
workload-restarts = \u0645\u0631\u0627\u062A \u0625\u0639\u0627\u062F\u0629 \u0627\u0644\u062A\u0634\u063A\u064A\u0644
sites-title = \u0627\u0644\u0645\u0648\u0627\u0642\u0639
sites-config-card = \u0645\u0635\u062F\u0631 \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0645\u0648\u0627\u0642\u0639
media-title = \u0627\u0644\u0648\u0633\u0627\u0626\u0637
media-sessions-card = \u062C\u0644\u0633\u0627\u062A \u0627\u0644\u0648\u0633\u0627\u0626\u0637
media-sessions-caption = \u062C\u0644\u0633\u0627\u062A \u0627\u0644\u0648\u0633\u0627\u0626\u0637 \u0627\u0644\u0645\u0644\u0627\u062D\u0638\u0629
media-session = \u0627\u0644\u062C\u0644\u0633\u0629
media-kind = \u0627\u0644\u0646\u0648\u0639
media-state = \u0627\u0644\u062D\u0627\u0644\u0629
media-bitrate = \u0645\u0639\u062F\u0644 \u0627\u0644\u0628\u062A\u0627\u062A (bps)
plugins-title = \u0627\u0644\u0625\u0636\u0627\u0641\u0627\u062A
plugins-accounting-card = \u0646\u0637\u0627\u0642 \u0631\u0645\u0632 \u0627\u0644\u0625\u0636\u0627\u0641\u0629 \u0648\u0645\u062D\u0627\u0633\u0628\u0629 \u0627\u0644\u0645\u0648\u0627\u0631\u062F
plugins-accounting-intro = \u062A\u0639\u0645\u0644 \u0643\u0644 \u0625\u0636\u0627\u0641\u0629 \u0628\u0631\u0645\u0632 \u0645\u062D\u062F\u0648\u062F \u0627\u0644\u0646\u0637\u0627\u0642 \u0645\u0639 \u0645\u062D\u0627\u0633\u0628\u0629 \u0635\u0631\u064A\u062D\u0629 \u0644\u0644\u0648\u0642\u0648\u062F \u0648\u0627\u0644\u0630\u0627\u0643\u0631\u0629 \u0648\u0627\u0644\u0642\u0631\u0635.
plugins-accounting-caption = \u0645\u062D\u0627\u0633\u0628\u0629 \u0627\u0644\u0625\u0636\u0627\u0641\u0627\u062A
plugin-token-scope = \u0646\u0637\u0627\u0642 \u0627\u0644\u0631\u0645\u0632
plugin-memory = \u0627\u0644\u0630\u0627\u0643\u0631\u0629
plugin-disk = \u0627\u0644\u0642\u0631\u0635
plugin-fuel = { $fuel } \u0648\u0642\u0648\u062F
plugin-scope-read = \u0644\u0644\u0642\u0631\u0627\u0621\u0629 \u0641\u0642\u0637
plugin-accounting-unavailable = \u0645\u062D\u0627\u0633\u0628\u0629 \u0627\u0644\u0625\u0636\u0627\u0641\u0629 \u063A\u064A\u0631 \u0645\u062A\u0627\u062D\u0629.
network-title = \u0627\u0644\u0634\u0628\u0643\u0629
network-config-card = \u0645\u0641\u0627\u062A\u064A\u062D \u0627\u0644\u0634\u0628\u0643\u0629 \u0648\u0627\u0644\u062A\u0648\u062C\u064A\u0647 \u0648\u0627\u0644\u0645\u062D\u0644\u0644 \u0648VPN \u0627\u0644\u0641\u0639\u0627\u0644\u0629
network-config-caption = \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0634\u0628\u0643\u0629 \u0645\u0639 \u0627\u0644\u0645\u0635\u062F\u0631
network-kill-switch-card = \u0645\u0641\u062A\u0627\u062D \u0627\u0644\u0625\u064A\u0642\u0627\u0641
network-kill-switch = \u0645\u0641\u062A\u0627\u062D \u0627\u0644\u0625\u064A\u0642\u0627\u0641
network-kill-switch-explainer = \u064A\u0631\u062A\u0628\u0637 \u0645\u0641\u062A\u0627\u062D \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0628\u062D\u064A\u0648\u064A\u0629 \u0627\u0644\u0646\u0641\u0642 \u0648\u064A\u0635\u0644\u062D \u062D\u0627\u0644\u0629 \u0627\u0644\u062C\u062F\u0627\u0631 \u0627\u0644\u0646\u0627\u0631\u064A \u0639\u0646\u062F \u0625\u0639\u0627\u062F\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644.
network-kill-switch-on = \u062A\u0645 \u062A\u0645\u0643\u064A\u0646 \u0645\u0641\u062A\u0627\u062D \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0641\u064A \u0647\u0630\u0627 \u0627\u0644\u0645\u0642\u062A\u0631\u062D.
network-kill-switch-off = \u062A\u0645 \u062A\u0639\u0637\u064A\u0644 \u0645\u0641\u062A\u0627\u062D \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0641\u064A \u0647\u0630\u0627 \u0627\u0644\u0645\u0642\u062A\u0631\u062D.
network-emergency-card = \u0625\u064A\u0642\u0627\u0641 \u0637\u0627\u0631\u0626
network-emergency-stop = \u0625\u064A\u0642\u0627\u0641 \u0637\u0627\u0631\u0626
network-emergency-confirm = \u0623\u0624\u0643\u062F \u0623\u0646 \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0627\u0644\u0637\u0627\u0631\u0626 \u0642\u062F \u064A\u0641\u0643\u0643 \u0627\u0644\u0623\u0646\u0641\u0627\u0642 \u0648\u064A\u0633\u062A\u0639\u064A\u062F \u0634\u0628\u0643\u0629 \u0627\u0644\u0645\u0636\u064A\u0641.
network-emergency-complete = \u0627\u0643\u062A\u0645\u0644 \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0627\u0644\u0637\u0627\u0631\u0626.
network-emergency-incomplete = \u0627\u0646\u062A\u0647\u0649 \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0627\u0644\u0637\u0627\u0631\u0626 \u0645\u0639 \u062E\u0637\u0648\u0627\u062A \u063A\u064A\u0631 \u0645\u0643\u062A\u0645\u0644\u0629.
network-plan-card = \u062A\u062E\u0637\u064A\u0637 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0648\u062A\u0637\u0628\u064A\u0642\u0647\u0627
network-plan-diff = \u0631\u0642\u0639\u0629 TOML \u0627\u0644\u0645\u0637\u0644\u0648\u0628\u0629
network-plan-button = \u062A\u062E\u0637\u064A\u0637 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A
network-plan-ready = \u062E\u0637\u0629 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u062C\u0627\u0647\u0632\u0629 \u0644\u0644\u0645\u0631\u0627\u062C\u0639\u0629.
network-plan-missing = \u062E\u0637\u0637 \u0644\u062A\u063A\u064A\u064A\u0631 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0642\u0628\u0644 \u062A\u0637\u0628\u064A\u0642\u0647.
network-plan-generations = \u0627\u0644\u062C\u064A\u0644
network-plan-airtime = \u0632\u0645\u0646 \u0627\u0644\u0628\u062B \u0627\u0644\u0645\u062A\u0648\u0642\u0639
network-airtime-ms = { $value } \u0645\u0644\u0644\u064A \u062B\u0627\u0646\u064A\u0629
network-plan-torn-sessions = \u0627\u0644\u062C\u0644\u0633\u0627\u062A \u0627\u0644\u0645\u0632\u0627\u0644\u0629
network-plan-torn-tunnels = \u0627\u0644\u0623\u0646\u0641\u0627\u0642 \u0627\u0644\u0645\u0632\u0627\u0644\u0629
network-plan-envelopes = \u0627\u0644\u0646\u0637\u0627\u0642\u0627\u062A \u0627\u0644\u0645\u062A\u0623\u062B\u0631\u0629
network-plan-suite = \u0622\u062B\u0627\u0631 \u0627\u0644\u062D\u0632\u0645\u0629
network-plan-contact = \u0622\u062B\u0627\u0631 \u062E\u0637\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644
network-plan-changes = \u062A\u063A\u064A\u064A\u0631\u0627\u062A \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0645\u0635\u0646\u0641\u0629
network-plan-class = \u0627\u0644\u0641\u0626\u0629
network-plan-kind = \u0627\u0644\u0646\u0648\u0639
network-plan-old = \u0627\u0644\u0642\u064A\u0645\u0629 \u0627\u0644\u0633\u0627\u0628\u0642\u0629
network-plan-new = \u0627\u0644\u0642\u064A\u0645\u0629 \u0627\u0644\u062C\u062F\u064A\u062F\u0629
network-confirm-apply = \u0631\u0627\u062C\u0639\u062A \u0627\u0644\u062E\u0637\u0629 \u0648\u0623\u0624\u0643\u062F \u062A\u0637\u0628\u064A\u0642\u0647\u0627.
network-apply-button = \u062A\u0637\u0628\u064A\u0642 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A
network-applied = \u0637\u064F\u0628\u0642\u062A \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0639\u0646\u062F \u0627\u0644\u062C\u064A\u0644 { $generation }.
operation-latest-card = \u0623\u062D\u062F\u062B \u0639\u0645\u0644\u064A\u0629
operation-id = \u0627\u0644\u0639\u0645\u0644\u064A\u0629
operation-kind = \u0627\u0644\u0646\u0648\u0639
operation-state = \u0627\u0644\u062D\u0627\u0644\u0629
operation-progress = \u0627\u0644\u062A\u0642\u062F\u0645
policy-title = \u0627\u0644\u0633\u064A\u0627\u0633\u0629
policy-intro = \u0645\u0635\u062F\u0631 \u062D\u0632\u0645\u0629 \u0627\u0644\u0633\u064A\u0627\u0633\u0629 \u0627\u0644\u0641\u0639\u0627\u0644\u0629 \u0648\u062D\u0627\u0644\u0629 \u0627\u0644\u062D\u0632\u0645\u0629 \u0627\u0644\u062A\u0634\u0641\u064A\u0631\u064A\u0629.
policy-suite-card = \u062D\u0627\u0644\u0629 \u0627\u0644\u062D\u0632\u0645\u0629
crypto-suite-id = \u0645\u0639\u0631\u0641 \u0627\u0644\u062D\u0632\u0645\u0629
crypto-suite-state = \u062D\u0627\u0644\u0629 \u0627\u0644\u062D\u0632\u0645\u0629
policy-provenance = \u0645\u0635\u062F\u0631 \u0627\u0644\u0633\u064A\u0627\u0633\u0629
policy-config-card = \u0625\u062F\u062E\u0627\u0644\u0627\u062A \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0633\u064A\u0627\u0633\u0629
policy-config-caption = \u0645\u0641\u0627\u062A\u064A\u062D \u0627\u0644\u0633\u064A\u0627\u0633\u0629 \u0645\u0639 \u0627\u0644\u0645\u0635\u062F\u0631
resilience-title = \u0627\u0644\u0645\u0631\u0648\u0646\u0629
resilience-intro = \u0648\u0636\u0639 \u0627\u0644\u062A\u0633\u0644\u064A\u0645 \u0648\u062E\u0637\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0648\u062A\u0642\u062F\u064A\u0631\u0627\u062A \u0627\u0644\u062A\u0633\u0644\u064A\u0645 \u0639\u0644\u0649 \u0627\u0644\u0631\u0648\u0627\u0628\u0637 \u0627\u0644\u0645\u0642\u064A\u0651\u062F\u0629.
resilience-config-card = \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0645\u0631\u0648\u0646\u0629 \u0648\u062E\u0637\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644
resilience-config-caption = \u0645\u0641\u0627\u062A\u064A\u062D \u0627\u0644\u0645\u0631\u0648\u0646\u0629 \u0645\u0639 \u0627\u0644\u0645\u0635\u062F\u0631
resilience-estimates-card = \u062A\u0642\u062F\u064A\u0631\u0627\u062A \u0627\u0644\u062A\u0633\u0644\u064A\u0645
resilience-delivery-caption = \u062A\u0642\u062F\u064A\u0631\u0627\u062A \u062A\u0633\u0644\u064A\u0645 \u0627\u0644\u0646\u0642\u0644
resilience-eta = \u0627\u0644\u062A\u0633\u0644\u064A\u0645 \u0627\u0644\u0645\u062A\u0648\u0642\u0639
resilience-no-estimates = \u0644\u0627 \u062A\u0648\u062C\u062F \u062A\u0642\u062F\u064A\u0631\u0627\u062A \u0646\u0642\u0644 \u0645\u062A\u0627\u062D\u0629.
resilience-contact-card = \u062D\u0627\u0644\u0629 \u062E\u0637\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644
resilience-contact-window = \u0646\u0627\u0641\u0630\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644
diagnostics-title = \u0627\u0644\u062A\u0634\u062E\u064A\u0635
diagnostics-intro = \u0627\u0641\u062D\u0635 \u0623\u062D\u062F\u0627\u062B qlog \u0648\u062A\u062D\u0642\u0642 \u0645\u0646 \u0645\u064A\u0632\u0627\u0646\u064A\u0629 \u0627\u0644\u0648\u0635\u0644\u0629 \u0648\u0634\u063A\u0651\u0644 \u0627\u062E\u062A\u0628\u0627\u0631 \u0627\u0644\u062A\u0633\u0631\u0628 \u0648\u0631\u0627\u062C\u0639 \u062D\u0632\u0645\u0629 \u062F\u0639\u0645 \u0645\u0646\u0642\u0651\u062D\u0629 \u0648\u0627\u0633\u062A\u062E\u062F\u0645 \u0625\u0635\u0644\u0627\u062D doctor.
diagnostics-qlog = \u0639\u0627\u0631\u0636 qlog
diagnostics-qlog-caption = \u0630\u064A\u0644 \u0633\u062C\u0644 \u0645\u062D\u062F\u0648\u062F
diagnostics-sequence = \u0627\u0644\u062A\u0633\u0644\u0633\u0644
diagnostics-time = \u0627\u0644\u0648\u0642\u062A
diagnostics-level = \u0627\u0644\u0645\u0633\u062A\u0648\u0649
diagnostics-message = \u0627\u0644\u0631\u0633\u0627\u0644\u0629
diagnostics-link-budget = \u0645\u064A\u0632\u0627\u0646\u064A\u0629 \u0627\u0644\u0648\u0635\u0644\u0629
diagnostics-link-budget-caption = \u0645\u064A\u0632\u0627\u0646\u064A\u0629 \u0627\u0644\u0648\u0635\u0644\u0629 \u0648\u0645\u0641\u0627\u062A\u064A\u062D \u0627\u0644\u0645\u0631\u0648\u0646\u0629
diagnostics-airtime = \u0632\u0645\u0646 \u0627\u0644\u0628\u062B
diagnostics-duty-cycle = \u062F\u0648\u0631\u0629 \u0627\u0644\u0639\u0645\u0644
diagnostics-leak-test = \u0627\u062E\u062A\u0628\u0627\u0631 \u062A\u0633\u0631\u0628 \u0627\u0644\u0645\u062D\u0644\u0644
diagnostics-run-leak-test = \u062A\u0634\u063A\u064A\u0644 \u0627\u062E\u062A\u0628\u0627\u0631 \u0627\u0644\u062A\u0633\u0631\u0628
diagnostics-leak-not-run = \u0644\u0645 \u064A\u064F\u0634\u063A\u0651\u0644 \u0627\u062E\u062A\u0628\u0627\u0631 \u0627\u0644\u062A\u0633\u0631\u0628 \u0641\u064A \u0647\u0630\u0647 \u0627\u0644\u062C\u0644\u0633\u0629.
diagnostics-leak-clean = \u0646\u062C\u062D \u0627\u062E\u062A\u0628\u0627\u0631 \u0627\u0644\u062A\u0633\u0631\u0628: \u062D\u0631\u0643\u0629 \u0627\u0644\u0645\u062D\u0644\u0644 \u0645\u062D\u062A\u0648\u0627\u0629.
diagnostics-leak-leaking = \u0641\u0634\u0644 \u0627\u062E\u062A\u0628\u0627\u0631 \u0627\u0644\u062A\u0633\u0631\u0628: \u0644\u0645 \u064A\u0646\u062C\u062D \u0641\u062D\u0635 \u0627\u062D\u062A\u0648\u0627\u0621 \u0648\u0627\u062D\u062F \u0623\u0648 \u0623\u0643\u062B\u0631.
diagnostics-support-bundle = \u0645\u0631\u0627\u062C\u0639\u0629 \u062D\u0632\u0645\u0629 \u0627\u0644\u062F\u0639\u0645
diagnostics-redacted = \u0645\u0646\u0642\u0651\u062D \u0627\u0641\u062A\u0631\u0627\u0636\u064A\u064B\u0627: \u0645\u0648\u0627\u062F \u0627\u0644\u0645\u0641\u0627\u062A\u064A\u062D \u0648\u0627\u0644\u0631\u0645\u0648\u0632 \u0648\u0627\u0644\u062D\u0645\u0648\u0644\u0627\u062A \u0627\u0644\u0646\u0635\u064A\u0629 \u0648\u0639\u0646\u0627\u0648\u064A\u0646 \u0627\u0644\u0623\u0642\u0631\u0627\u0646.
diagnostics-review-bundle = \u0631\u0627\u062C\u0639\u062A \u062D\u0632\u0645\u0629 \u0627\u0644\u062F\u0639\u0645 \u0627\u0644\u0645\u0646\u0642\u0651\u062D\u0629 \u0642\u0628\u0644 \u0627\u0644\u062A\u0635\u062F\u064A\u0631.
diagnostics-export-bundle = \u062A\u0635\u062F\u064A\u0631 \u062D\u0632\u0645\u0629 \u0627\u0644\u062F\u0639\u0645
diagnostics-bundle-exported = \u062A\u0645 \u062A\u0635\u062F\u064A\u0631 \u062D\u0632\u0645\u0629 \u0627\u0644\u062F\u0639\u0645 \u0625\u0644\u0649 { $path }.
diagnostics-bundle-export-blocked = \u0631\u0627\u062C\u0639 \u062D\u0632\u0645\u0629 \u0627\u0644\u062F\u0639\u0645 \u0627\u0644\u0645\u0646\u0642\u0651\u062D\u0629 \u0642\u0628\u0644 \u0627\u0644\u062A\u0635\u062F\u064A\u0631.
diagnostics-doctor = Doctor
diagnostics-doctor-inspect = \u0641\u062D\u0635 \u062D\u0627\u0644\u0629 \u0627\u0644\u0634\u0628\u0643\u0629
diagnostics-doctor-repair = \u0625\u0635\u0644\u0627\u062D \u062D\u0627\u0644\u0629 \u0627\u0644\u0634\u0628\u0643\u0629
diagnostics-confirm-repair = \u0623\u0624\u0643\u062F \u0623\u0646 \u0625\u0635\u0644\u0627\u062D doctor \u0642\u062F \u064A\u0639\u062F\u0651\u0644 \u062D\u0627\u0644\u0629 \u0634\u0628\u0643\u0629 \u0627\u0644\u0645\u0636\u064A\u0641.
diagnostics-doctor-ready = \u062A\u0645 \u062A\u062D\u062F\u064A\u062B \u0646\u062A\u064A\u062C\u0629 doctor.
diagnostics-doctor-not-run = \u0644\u0645 \u064A\u064F\u0634\u063A\u0651\u0644 doctor \u0641\u064A \u0647\u0630\u0647 \u0627\u0644\u062C\u0644\u0633\u0629.
diagnostics-healthy = \u0633\u0644\u064A\u0645
diagnostics-restored = \u0645\u0633\u062A\u0639\u0627\u062F \u0645\u0646 \u0627\u0644\u0633\u062C\u0644
diagnostics-restored-generation = \u0627\u0644\u062C\u064A\u0644 \u0627\u0644\u0645\u0633\u062A\u0639\u0627\u062F
diagnostics-orphan-routes = \u0627\u0644\u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u064A\u062A\u064A\u0645\u0629 \u0627\u0644\u0645\u0632\u0627\u0644\u0629
settings-title = \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A
settings-intro = \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0645\u0648\u0644\u062F\u0629 \u0645\u0646 \u0627\u0644\u0645\u062E\u0637\u0637 \u0645\u0639 \u0633\u0644\u0633\u0644\u0629 \u0627\u0644\u0645\u0635\u062F\u0631 \u0627\u0644\u0643\u0627\u0645\u0644\u0629 \u0645\u0646 \u0627\u0644\u0642\u064A\u0645 \u0627\u0644\u0645\u062A\u0631\u062C\u0645\u0629 \u0625\u0644\u0649 \u062A\u062C\u0627\u0648\u0632\u0627\u062A \u0627\u0644\u062C\u0644\u0633\u0629.
settings-schema-form = \u0646\u0645\u0648\u0630\u062C \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0645\u0648\u0644\u0651\u062F \u0645\u0646 \u0627\u0644\u0645\u062E\u0637\u0637
settings-save-preview = \u062A\u062C\u0647\u064A\u0632 \u0645\u0639\u0627\u064A\u0646\u0629 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A
settings-saved-preview = \u062A\u0645 \u062A\u062C\u0647\u064A\u0632 \u0645\u0639\u0627\u064A\u0646\u0629 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A\u061B \u0627\u0633\u062A\u062E\u062F\u0645 \u062A\u062E\u0637\u064A\u0637/\u062A\u0637\u0628\u064A\u0642 \u0641\u064A \u0627\u0644\u0634\u0628\u0643\u0629 \u0644\u062A\u0637\u0628\u064A\u0642 \u0627\u0644\u062A\u063A\u064A\u064A\u0631\u0627\u062A.
settings-save = \u062D\u0641\u0638 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A
settings-saved = \u062A\u0645 \u062D\u0641\u0638 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A.
settings-provenance = \u0633\u0644\u0633\u0644\u0629 \u0627\u0644\u0645\u0635\u062F\u0631
settings-provenance-caption = \u0645\u0635\u062F\u0631 \u0627\u0644\u0642\u064A\u0645\u0629
settings-value = \u0627\u0644\u0642\u064A\u0645\u0629 \u0627\u0644\u0641\u0639\u0627\u0644\u0629
settings-key = \u0627\u0644\u0645\u0641\u062A\u0627\u062D
settings-all-provenance = \u0645\u0635\u062F\u0631 \u062C\u0645\u064A\u0639 \u0627\u0644\u0645\u0641\u0627\u062A\u064A\u062D \u0627\u0644\u0641\u0639\u0627\u0644\u0629
settings-all-caption = \u0634\u0631\u062D \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0643\u0627\u0645\u0644
settings-no-provenance = \u0644\u0627 \u062A\u0648\u062C\u062F \u0642\u064A\u0645\u0629 \u0641\u0639\u0627\u0644\u0629 \u0645\u062A\u0627\u062D\u0629 \u0644\u0647\u0630\u0627 \u0627\u0644\u0645\u0641\u062A\u0627\u062D.
docs-title = \u0627\u0644\u0648\u062B\u0627\u0626\u0642
docs-version = \u0648\u062B\u0627\u0626\u0642 \u0645\u062B\u0628\u062A\u0629 \u0644\u0644\u0625\u0635\u062F\u0627\u0631 { $version }.
docs-toc-label = \u0623\u0642\u0633\u0627\u0645 \u0627\u0644\u0648\u062B\u0627\u0626\u0642
docs-intro = \u0648\u062B\u0627\u0626\u0642 \u0645\u062F\u0645\u062C\u0629 \u0648\u0645\u0624\u0631\u062E\u0629 \u0639\u0646\u062F \u0645\u0631\u0627\u0633\u064A \u0645\u062B\u0628\u062A\u0629 \u0644\u0644\u0625\u0635\u062F\u0627\u0631.
docs-pinned-anchor = \u0639\u0631\u0636 \u0627\u0644\u0645\u0631\u0633\u0627\u0629 \u0627\u0644\u0645\u062B\u0628\u062A\u0629: { $anchor }
diagnostics-update = \u062A\u062D\u062F\u064A\u062B \u0625\u0635\u062F\u0627\u0631 \u0645\u0648\u0642\u0651\u0639
diagnostics-update-intro = \u062A\u062D\u0642\u0642 \u0645\u0646 \u0628\u064A\u0627\u0646 \u0625\u0635\u062F\u0627\u0631 \u0645\u0648\u0642\u0651\u0639 \u0648\u0637\u0628\u0651\u0642 \u0645\u062E\u0631\u062C\u0647 \u0639\u0628\u0631 \u0641\u062A\u062D\u062A\u064A A/B \u0641\u064A \u0627\u0644\u062E\u0627\u062F\u0645. \u064A\u062A\u062D\u0642\u0642 \u0627\u0644\u062A\u062E\u0637\u064A\u0637 \u0645\u0646 \u0627\u0644\u062A\u0648\u0627\u0642\u064A\u0639 \u0648\u0627\u0644\u0642\u0646\u0627\u0629 \u0648\u0639\u062F\u0627\u062F \u0645\u0646\u0639 \u0627\u0644\u062A\u0631\u0627\u062C\u0639 \u0648\u0627\u0644\u0645\u0644\u062E\u0635\u0627\u062A \u0642\u0628\u0644 \u0623\u064A \u062A\u063A\u064A\u064A\u0631 \u0641\u064A \u0627\u0644\u0641\u062A\u062D\u0629.
diagnostics-update-manifest = JSON \u0644\u0628\u064A\u0627\u0646 \u0627\u0644\u062A\u0648\u0642\u064A\u0639
diagnostics-update-manifest-required = \u0623\u062F\u062E\u0644 JSON \u0644\u0628\u064A\u0627\u0646 \u0627\u0644\u0625\u0635\u062F\u0627\u0631 \u0627\u0644\u0645\u0648\u0642\u0651\u0639 \u0642\u0628\u0644 \u0627\u0644\u062A\u062E\u0637\u064A\u0637.
diagnostics-update-artifact = \u0645\u0633\u0627\u0631 \u0627\u0644\u0645\u062E\u0631\u062C \u0639\u0644\u0649 \u0645\u0636\u064A\u0641 \u0627\u0644\u062E\u0627\u062F\u0645
diagnostics-update-artifact-required = \u0623\u062F\u062E\u0644 \u0645\u0633\u0627\u0631 \u0627\u0644\u0645\u062E\u0631\u062C \u0627\u0644\u0645\u062D\u0644\u064A \u0639\u0644\u0649 \u0645\u0636\u064A\u0641 \u0627\u0644\u062E\u0627\u062F\u0645 \u0642\u0628\u0644 \u0627\u0644\u062A\u0637\u0628\u064A\u0642.
diagnostics-update-plan-button = \u062E\u0637\u0637 \u0627\u0644\u062A\u062D\u062F\u064A\u062B
diagnostics-update-plan-missing = \u062E\u0637\u0637 \u062A\u062D\u062F\u064A\u062B \u0625\u0635\u062F\u0627\u0631 \u0645\u0648\u0642\u0651\u0639 \u0642\u0628\u0644 \u062A\u0637\u0628\u064A\u0642\u0647.
diagnostics-update-plan-stale = \u062A\u063A\u064A\u0651\u0631 \u0627\u0644\u0628\u064A\u0627\u0646 \u0628\u0639\u062F \u0627\u0644\u062A\u062E\u0637\u064A\u0637\u061B \u0623\u0639\u062F \u062A\u062E\u0637\u064A\u0637 \u0627\u0644\u062A\u062D\u062F\u064A\u062B.
diagnostics-update-plan-ready = \u062E\u0637\u0629 \u0627\u0644\u062A\u062D\u062F\u064A\u062B \u062C\u0627\u0647\u0632\u0629 \u0644\u0640 { $release }.
diagnostics-update-plan-result = \u062E\u0637\u0629 \u062A\u062D\u062F\u064A\u062B \u0645\u0648\u062B\u0642\u0629
diagnostics-update-result = \u0646\u062A\u064A\u062C\u0629 \u0627\u0644\u062A\u062D\u062F\u064A\u062B
diagnostics-update-release = \u0627\u0644\u0625\u0635\u062F\u0627\u0631
diagnostics-update-channel = \u0627\u0644\u0642\u0646\u0627\u0629
diagnostics-update-action = \u0627\u0644\u0625\u062C\u0631\u0627\u0621
diagnostics-update-stored-counter = \u0627\u0644\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u062E\u0632\u0651\u0646
diagnostics-update-proposed-counter = \u0627\u0644\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0642\u062A\u0631\u062D
diagnostics-update-health-check = \u0641\u062D\u0635 \u0627\u0644\u0633\u0644\u0627\u0645\u0629 \u0645\u0637\u0644\u0648\u0628
diagnostics-update-current-release = \u0627\u0644\u0625\u0635\u062F\u0627\u0631 \u0627\u0644\u062D\u0627\u0644\u064A
diagnostics-update-none = \u0644\u0627 \u0634\u064A\u0621
diagnostics-update-diff = \u0641\u0631\u0642 \u0627\u0644\u062E\u0637\u0629
diagnostics-update-field = \u0627\u0644\u062D\u0642\u0644
diagnostics-update-previous = \u0627\u0644\u0633\u0627\u0628\u0642
diagnostics-update-next = \u0627\u0644\u0645\u0642\u062A\u0631\u062D
diagnostics-update-confirm = \u0631\u0627\u062C\u0639\u062A \u0627\u0644\u062E\u0637\u0629 \u0648\u0623\u0624\u0643\u062F \u062A\u0641\u0639\u064A\u0644 \u0627\u0644\u0641\u062A\u062D\u0629 \u0623\u0648 \u0627\u0644\u062A\u0631\u0627\u062C\u0639 \u0639\u0646\u0647\u0627.
diagnostics-update-apply-button = \u0637\u0628\u0651\u0642 \u0627\u0644\u062A\u062D\u062F\u064A\u062B
diagnostics-update-applied = \u062A\u0645 \u062A\u0641\u0639\u064A\u0644 \u0627\u0644\u062A\u062D\u062F\u064A\u062B \u0641\u064A \u0627\u0644\u0641\u062A\u062D\u0629 { $slot } \u0628\u0627\u0633\u0645 { $release } \u0628\u0627\u0644\u0639\u062F\u0627\u062F { $counter }.
diagnostics-update-rolled-back = \u062A\u0645 \u0627\u0644\u062A\u0631\u0627\u062C\u0639 \u0639\u0646 \u0627\u0644\u062A\u062D\u062F\u064A\u062B\u061B \u0641\u0634\u0644\u062A \u0627\u0644\u0641\u062A\u062D\u0629 { $slot } \u0641\u064A \u0641\u062D\u0648\u0635 \u0627\u0644\u0633\u0644\u0627\u0645\u0629. \u0627\u0644\u0633\u0628\u0628: { $cause }.
diagnostics-update-activated = \u0645\u0641\u0639\u0651\u0644
diagnostics-update-slot = \u0627\u0644\u0641\u062A\u062D\u0629
diagnostics-update-release-id = \u0645\u0639\u0631\u0651\u0641 \u0627\u0644\u0625\u0635\u062F\u0627\u0631
diagnostics-update-counter = \u0627\u0644\u0639\u062F\u0627\u062F
diagnostics-update-previous-release = \u0627\u0644\u0625\u0635\u062F\u0627\u0631 \u0627\u0644\u0633\u0627\u0628\u0642
diagnostics-update-cause = \u0627\u0644\u0633\u0628\u0628
diagnostics-update-unknown-cause = \u0633\u0628\u0628 \u063A\u064A\u0631 \u0645\u0639\u0631\u0648\u0641
diagnostics-system = \u062A\u0634\u062E\u064A\u0635 \u0627\u0644\u062E\u062F\u0645\u0629
diagnostics-service = \u0627\u0644\u062E\u062F\u0645\u0629 \u0627\u0644\u0646\u0634\u0637\u0629
diagnostics-process = \u0627\u0644\u0639\u0645\u0644\u064A\u0629
diagnostics-state-dir = \u062F\u0644\u064A\u0644 \u0627\u0644\u062D\u0627\u0644\u0629
diagnostics-session-file = \u0645\u0644\u0641 \u0627\u0644\u062C\u0644\u0633\u0629
diagnostics-workloads-count = \u0623\u062D\u0645\u0627\u0644 \u0627\u0644\u0639\u0645\u0644
diagnostics-subscribers = \u0645\u0634\u062A\u0631\u0643\u0648 \u0627\u0644\u0623\u062D\u062F\u0627\u062B
diagnostics-telemetry = \u0648\u0636\u0639 \u0627\u0644\u0642\u064A\u0627\u0633 \u0639\u0646 \u0628\u064F\u0639\u062F
diagnostics-qlog-counters = \u0627\u062D\u062A\u0641\u0627\u0638 qlog
diagnostics-subsystems = \u0627\u0644\u0623\u0646\u0638\u0645\u0629 \u0627\u0644\u0641\u0631\u0639\u064A\u0629
diagnostics-subsystem = \u0627\u0644\u0646\u0638\u0627\u0645 \u0627\u0644\u0641\u0631\u0639\u064A
diagnostics-status = \u0627\u0644\u062D\u0627\u0644\u0629
diagnostics-detail = \u0627\u0644\u062A\u0641\u0627\u0635\u064A\u0644
diagnostics-metrics = \u0627\u0644\u0645\u0642\u0627\u064A\u064A\u0633
diagnostics-metrics-caption = \u0645\u0642\u0627\u064A\u064A\u0633 \u0627\u0644\u062E\u062F\u0645\u0629 \u0648\u0627\u0644\u062A\u0634\u063A\u064A\u0644 \u0648\u0627\u0644\u062A\u062D\u062F\u064A\u062B \u0648\u0627\u0644\u0646\u0638\u0627\u0645 \u0627\u0644\u0645\u062C\u0645\u0639\u0629
diagnostics-metric = \u0627\u0644\u0645\u0642\u064A\u0627\u0633
diagnostics-labels = \u0627\u0644\u062A\u0633\u0645\u064A\u0627\u062A
diagnostics-sources = \u0627\u0644\u062A\u0637\u0628\u064A\u0642\u0627\u062A \u0648\u0627\u0644\u0645\u0635\u0627\u062F\u0631
diagnostics-sources-intro = \u0639\u0631\u0636 \u0645\u062C\u0645\u0651\u0639 \u0644\u0648\u0627\u062C\u0647\u0629 \u0633\u0637\u062D \u0627\u0644\u0645\u0643\u062A\u0628 \u0648\u0627\u0644\u062E\u0627\u062F\u0645 \u0648\u062E\u062F\u0645\u0627\u062A \u0627\u0644\u0623\u062F\u0648\u0627\u0631 \u0648\u0641\u062D\u0648\u0635 \u0627\u0644\u062E\u062F\u0645\u0627\u062A \u0627\u0644\u0627\u062E\u062A\u064A\u0627\u0631\u064A\u0629.
diagnostics-shell = \u0648\u0627\u062C\u0647\u0629 \u0633\u0637\u062D \u0627\u0644\u0645\u0643\u062A\u0628
diagnostics-probes = \u0641\u062D\u0648\u0635 \u0627\u0644\u062E\u062F\u0645\u0627\u062A
diagnostics-probes-count = \u0627\u0644\u0641\u062D\u0648\u0635 \u0627\u0644\u0645\u0647\u064A\u0623\u0629
diagnostics-no-probes = \u0644\u0627 \u062A\u0648\u062C\u062F \u0641\u062D\u0648\u0635 \u062E\u062F\u0645\u0627\u062A \u062E\u0627\u0631\u062C\u064A\u0629 \u0645\u0647\u064A\u0623\u0629.
diagnostics-probe = \u0627\u0644\u062E\u062F\u0645\u0629
diagnostics-update-source = \u0645\u0635\u062F\u0631 \u0627\u0644\u062A\u062D\u062F\u064A\u062B \u0645\u0647\u064A\u0623
diagnostics-update-manifest-url = \u0639\u0646\u0648\u0627\u0646 URL \u0644\u0628\u064A\u0627\u0646 \u0627\u0644\u062A\u0648\u0642\u064A\u0639
diagnostics-update-artifact-url = \u0639\u0646\u0648\u0627\u0646 URL \u0644\u0644\u0645\u062E\u0631\u062C \u0639\u0644\u0649 \u0645\u0636\u064A\u0641 \u0627\u0644\u062E\u0627\u062F\u0645
diagnostics-update-source-exclusive = \u0627\u0633\u062A\u062E\u062F\u0645 JSON \u0644\u0628\u064A\u0627\u0646 \u0627\u0644\u062A\u0648\u0642\u064A\u0639 \u0623\u0648 \u0639\u0646\u0648\u0627\u0646 URL \u0644\u0644\u0628\u064A\u0627\u0646\u060C \u0648\u0644\u064A\u0633 \u0643\u0644\u064A\u0647\u0645\u0627.
diagnostics-update-artifact-exclusive = \u0627\u0633\u062A\u062E\u062F\u0645 \u0645\u0633\u0627\u0631 \u0627\u0644\u0645\u062E\u0631\u062C \u0623\u0648 \u0639\u0646\u0648\u0627\u0646 URL \u0644\u0644\u0645\u062E\u0631\u062C\u060C \u0648\u0644\u064A\u0633 \u0643\u0644\u064A\u0647\u0645\u0627.
diagnostics-support-prepare = \u062A\u062D\u0636\u064A\u0631 \u062D\u0632\u0645\u0629 \u0645\u0646\u0642\u0651\u062D\u0629
diagnostics-support-preview = \u0645\u0639\u0627\u064A\u0646\u0629 \u0627\u0644\u062D\u0632\u0645\u0629 \u0627\u0644\u0645\u0646\u0642\u0651\u062D\u0629
diagnostics-support-digest = \u0627\u0644\u0628\u0635\u0645\u0629 (SHA-384)
diagnostics-support-artifacts = \u0627\u0644\u0645\u062E\u0631\u062C\u0627\u062A
diagnostics-support-redactions = \u0627\u0644\u062A\u0646\u0642\u064A\u062D\u0627\u062A
diagnostics-support-ready = \u062C\u0627\u0647\u0632 \u0644\u0644\u0645\u0648\u0627\u0641\u0642\u0629
diagnostics-support-reviewer = \u0627\u0644\u0645\u0631\u0627\u062C\u0639
diagnostics-support-reviewer-required = \u0623\u062F\u062E\u0644 \u0645\u0639\u0631\u0651\u0641 \u0627\u0644\u0645\u0631\u0627\u062C\u0639 \u0642\u0628\u0644 \u0643\u062A\u0627\u0628\u0629 \u0627\u0644\u062D\u0632\u0645\u0629.
diagnostics-support-write = \u0643\u062A\u0627\u0628\u0629 \u0627\u0644\u062D\u0632\u0645\u0629 \u0627\u0644\u0645\u0639\u062A\u0645\u062F\u0629
diagnostics-support-written = \u062A\u0645\u062A \u0643\u062A\u0627\u0628\u0629 \u0627\u0644\u062D\u0632\u0645\u0629 \u0627\u0644\u0645\u0639\u062A\u0645\u062F\u0629
diagnostics-support-output = \u062F\u0644\u064A\u0644 \u0627\u0644\u0625\u062E\u0631\u0627\u062C
diagnostics-support-manifest = \u0645\u0633\u0627\u0631 \u0627\u0644\u0628\u064A\u0627\u0646
diagnostics-support-preview-ready = \u062A\u0645 \u062A\u062D\u0636\u064A\u0631 \u0645\u0639\u0627\u064A\u0646\u0629 \u062D\u0632\u0645\u0629 \u0627\u0644\u062F\u0639\u0645 \u0644\u0644\u0645\u0631\u0627\u062C\u0639\u0629.
diagnostics-support-preview-required = \u062D\u0636\u0651\u0631 \u062D\u0632\u0645\u0629 \u062F\u0639\u0645 \u0645\u0646\u0642\u0651\u062D\u0629 \u0642\u0628\u0644 \u0643\u062A\u0627\u0628\u062A\u0647\u0627.
diagnostics-support-written-ready = \u062A\u0645\u062A \u0643\u062A\u0627\u0628\u0629 \u062D\u0632\u0645\u0629 \u0627\u0644\u062F\u0639\u0645 \u0627\u0644\u0645\u0639\u062A\u0645\u062F\u0629 \u0641\u064A \u062F\u0644\u064A\u0644 \u0627\u0644\u062D\u0627\u0644\u0629.
settings-kind = \u0627\u0644\u0646\u0648\u0639
settings-default = \u0627\u0644\u0627\u0641\u062A\u0631\u0627\u0636\u064A
settings-no-changes = \u063A\u064A\u0651\u0631 \u0625\u0639\u062F\u0627\u062F\u064B\u0627 \u0648\u0627\u062D\u062F\u064B\u0627 \u0639\u0644\u0649 \u0627\u0644\u0623\u0642\u0644 \u0642\u0628\u0644 \u0627\u0644\u062A\u062C\u0647\u064A\u0632.
settings-invalid-value = \u0642\u064A\u0645\u0629 \u063A\u064A\u0631 \u0635\u0627\u0644\u062D\u0629 \u0644\u0640 { $key }.
settings-staged = \u0627\u0644\u0642\u064A\u0645\u0629 \u0627\u0644\u0645\u062C\u0647\u0632\u0629: { $value }
transfer-id = \u0645\u0639\u0631\u0651\u0641 \u0627\u0644\u0646\u0642\u0644
transfer-state = \u0627\u0644\u062D\u0627\u0644\u0629
transfer-progress = \u0627\u0644\u062A\u0642\u062F\u0645
diagnostics-none = \u0644\u0627 \u062A\u0648\u062C\u062F \u0625\u062F\u062E\u0627\u0644\u0627\u062A \u0645\u062A\u0627\u062D\u0629.
plugin-fuel-header = \u0627\u0644\u0648\u0642\u0648\u062F
plan-stale = \u062A\u063A\u064A\u0631\u062A \u0627\u0644\u0645\u062F\u062E\u0644\u0627\u062A \u0623\u062B\u0646\u0627\u0621 \u0627\u0644\u062A\u062E\u0637\u064A\u0637\u061B \u0623\u0639\u062F \u0627\u0644\u062A\u062E\u0637\u064A\u0637.
radio-card = \u0645\u0648\u062F\u0645 \u0644\u0627\u0633\u0644\u0643\u064A \u062E\u0627\u0631\u062C\u064A
radio-card-caption = \u0627\u0644\u0646\u0638\u0627\u0645 \u0627\u0644\u0641\u0631\u0639\u064A \u0648\u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0644\u0627\u0633\u0644\u0643\u064A\u0629

messages-card = \u0627\u0644\u0631\u0633\u0627\u0626\u0644
messages-intro = \u0627\u0644\u0625\u0631\u0633\u0627\u0644 \u0639\u0628\u0631 \u0627\u0644\u0623\u063A\u0644\u0641\u0629 \u062A\u0644\u0642\u0627\u0626\u064A\u064B\u0627. \u0631\u0648\u0627\u0628\u0637 E0 \u0627\u0644\u0645\u0642\u064A\u0651\u062F\u0629 \u062A\u0635\u0637\u0641\u0651\u0641 \u0637\u0631\u0648\u062F \u0627\u0644\u062A\u062E\u0632\u064A\u0646 \u0648\u0625\u0639\u0627\u062F\u0629 \u0627\u0644\u062A\u0648\u062C\u064A\u0647\u060C \u0648\u0631\u0648\u0627\u0628\u0637 \u0627\u0644\u0646\u0637\u0627\u0642 \u0627\u0644\u0639\u0631\u064A\u0636 \u062A\u0633\u062A\u062E\u062F\u0645 \u062A\u062F\u0641\u0642\u0627\u062A \u0645\u0628\u0627\u0634\u0631\u0629\u060C \u0648\u0627\u0644\u0645\u0631\u062D\u0651\u0644\u0648\u0646 \u064A\u062D\u0648\u0651\u0644\u0648\u0646 \u0628\u064A\u0646\u0647\u0627.
messages-local-id = \u0627\u0644\u0647\u0648\u064A\u0629 \u0627\u0644\u0645\u062D\u0644\u064A\u0629
messages-store-location = \u0645\u0648\u0642\u0639 \u0627\u0644\u062A\u062E\u0632\u064A\u0646 \u0648\u0625\u0639\u0627\u062F\u0629 \u0627\u0644\u062A\u0648\u062C\u064A\u0647
messages-store-usage = \u0627\u0633\u062A\u062E\u062F\u0627\u0645 \u0627\u0644\u062A\u062E\u0632\u064A\u0646 \u0648\u0625\u0639\u0627\u062F\u0629 \u0627\u0644\u062A\u0648\u062C\u064A\u0647
messages-destination-label = \u0627\u0644\u0648\u062C\u0647\u0629
messages-body-label = \u0627\u0644\u0631\u0633\u0627\u0644\u0629
messages-expiry = \u0627\u0646\u062A\u0647\u0627\u0621 \u0635\u0644\u0627\u062D\u064A\u0629 \u0627\u0644\u062A\u062E\u0632\u064A\u0646 \u0648\u0625\u0639\u0627\u062F\u0629 \u0627\u0644\u062A\u0648\u062C\u064A\u0647
messages-expiry-label = \u062A\u062C\u0627\u0648\u0632 \u0645\u062F\u0629 \u0627\u0644\u0635\u0644\u0627\u062D\u064A\u0629 (\u0628\u0627\u0644\u062B\u0648\u0627\u0646\u064A\u060C 0 = \u0627\u0644\u0627\u0641\u062A\u0631\u0627\u0636\u064A)
messages-send = \u0625\u0631\u0633\u0627\u0644 \u0627\u0644\u0631\u0633\u0627\u0644\u0629
messages-required = \u0623\u062F\u062E\u0644 \u0648\u062C\u0647\u0629 \u0648\u0646\u0635 \u0627\u0644\u0631\u0633\u0627\u0644\u0629 \u0642\u0628\u0644 \u0627\u0644\u0625\u0631\u0633\u0627\u0644.
messages-sent = \u062A\u0645\u062A \u0625\u0636\u0627\u0641\u0629 \u0627\u0644\u0631\u0633\u0627\u0644\u0629 { $id } \u0625\u0644\u0649 \u0642\u0627\u0626\u0645\u0629 \u0627\u0644\u0627\u0646\u062A\u0638\u0627\u0631 \u0639\u0628\u0631 { $envelope }.
messages-empty = \u0644\u0627 \u062A\u0648\u062C\u062F \u0631\u0633\u0627\u0626\u0644 \u0628\u0639\u062F.
messages-caption = \u0627\u0644\u0631\u0633\u0627\u0626\u0644 \u0627\u0644\u0648\u0627\u0631\u062F\u0629 \u0648\u0627\u0644\u0635\u0627\u062F\u0631\u0629 \u0648\u0627\u0644\u0645\u0631\u062D\u0651\u0644\u0629
messages-direction = \u0627\u0644\u0627\u062A\u062C\u0627\u0647
messages-source = \u0627\u0644\u0645\u0635\u062F\u0631
messages-destination = \u0627\u0644\u0648\u062C\u0647\u0629
messages-envelope = \u0627\u0644\u063A\u0644\u0627\u0641
messages-status = \u0627\u0644\u062D\u0627\u0644\u0629
messages-body = \u0627\u0644\u0646\u0635

diagnostics-fastpath-sessions = \u0623\u0646\u0641\u0627\u0642 \u0633\u0631\u064A\u0639\u0629
diagnostics-fastpath-caption = \u062C\u0644\u0633\u0627\u062A QUIC \u0645\u0648\u062B\u0651\u0642\u0629
diagnostics-fastpath-session = \u0627\u0644\u062C\u0644\u0633\u0629
diagnostics-fastpath-path = \u0627\u0644\u0645\u0633\u0627\u0631
diagnostics-fastpath-remote = \u0627\u0644\u0628\u0639\u064A\u062F
diagnostics-fastpath-tun = TUN
diagnostics-fastpath-datagrams = \u062D\u0632\u0645 \u0646\u062D\u0648/\u0645\u0646 QUIC

diagnostics-mesh-paths = \u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u0634\u0628\u0643\u0629
diagnostics-mesh-paths-caption = \u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u0642\u0641\u0632\u0629 \u0627\u0644\u062A\u0627\u0644\u064A\u0629 \u0627\u0644\u0645\u0643\u062A\u0633\u0628\u0629
diagnostics-mesh-destination = \u0627\u0644\u0648\u062C\u0647\u0629
diagnostics-mesh-next-hop = \u0627\u0644\u0642\u0641\u0632\u0629 \u0627\u0644\u062A\u0627\u0644\u064A\u0629
diagnostics-mesh-interface = \u0627\u0644\u0648\u0627\u062C\u0647\u0629
diagnostics-mesh-hops = \u0627\u0644\u0642\u0641\u0632\u0627\u062A
diagnostics-mesh-expires = \u064A\u0646\u062A\u0647\u064A (\u0645\u0644\u0644\u064A \u062B\u0627\u0646\u064A\u0629)

diagnostics-resource-transfers = \u0646\u0642\u0644 \u0627\u0644\u0645\u0648\u0627\u0631\u062F
diagnostics-resource-transfers-caption = \u062A\u0642\u062F\u0645 \u0627\u0644\u0645\u0648\u0627\u0631\u062F \u0627\u0644\u0645\u0642\u064A\u0651\u062F\u0629
diagnostics-resource-id = \u0627\u0644\u0645\u0648\u0631\u062F
diagnostics-resource-direction = \u0627\u0644\u0627\u062A\u062C\u0627\u0647
diagnostics-resource-state = \u0627\u0644\u062D\u0627\u0644\u0629
diagnostics-resource-progress = \u0627\u0644\u0643\u062A\u0644
diagnostics-resource-bytes = \u0627\u0644\u0628\u0627\u064A\u062A\u0627\u062A

diagnostics-telemetry-consent = \u0645\u0648\u0627\u0641\u0642\u0629 \u0627\u0644\u0642\u064A\u0627\u0633 \u0639\u0646 \u0628\u064F\u0639\u062F
diagnostics-telemetry-active = \u0646\u0634\u0637
diagnostics-telemetry-private = \u062A\u0635\u062F\u064A\u0631 \u062E\u0627\u0635
diagnostics-telemetry-public = \u0646\u0634\u0631 \u0639\u0627\u0645
diagnostics-telemetry-fields = \u0627\u0644\u062D\u0642\u0648\u0644 \u0627\u0644\u0639\u0627\u0645\u0629
diagnostics-telemetry-expires = \u064A\u0646\u062A\u0647\u064A (\u0645\u0644\u0644\u064A \u062B\u0627\u0646\u064A\u0629)
diagnostics-telemetry-digest = \u0645\u0644\u062E\u0635 \u0627\u0644\u0646\u0637\u0627\u0642
diagnostics-telemetry-enable-private = \u062A\u0641\u0639\u064A\u0644 \u0627\u0644\u062A\u0635\u062F\u064A\u0631 \u0627\u0644\u062E\u0627\u0635
diagnostics-telemetry-enable-public = \u062A\u0641\u0639\u064A\u0644 \u0627\u0644\u0646\u0634\u0631 \u0627\u0644\u0639\u0627\u0645
diagnostics-telemetry-fields-input = \u0627\u0644\u062D\u0642\u0648\u0644 \u0627\u0644\u0639\u0627\u0645\u0629 (\u0645\u0641\u0635\u0648\u0644\u0629 \u0628\u0641\u0648\u0627\u0635\u0644)
diagnostics-telemetry-expires-at = \u0627\u0646\u062A\u0647\u0627\u0621 \u0627\u0644\u0645\u0648\u0627\u0641\u0642\u0629 (\u0645\u0644\u0644\u064A \u062B\u0627\u0646\u064A\u0629)
diagnostics-telemetry-authorization-expires = \u0627\u0646\u062A\u0647\u0627\u0621 \u0627\u0644\u062A\u0641\u0648\u064A\u0636 (\u0645\u0644\u0644\u064A \u062B\u0627\u0646\u064A\u0629)
diagnostics-telemetry-step-up = \u062A\u0645 \u062A\u0623\u0643\u064A\u062F \u0627\u0644\u062A\u062D\u0642\u0642 \u0627\u0644\u0625\u0636\u0627\u0641\u064A \u0644\u0644\u0645\u0627\u0644\u0643
diagnostics-telemetry-grant = \u0645\u0646\u062D \u0627\u0644\u0645\u0648\u0627\u0641\u0642\u0629
diagnostics-telemetry-revoke = \u0633\u062D\u0628 \u0627\u0644\u0645\u0648\u0627\u0641\u0642\u0629
diagnostics-telemetry-granted = \u062A\u0645 \u0645\u0646\u062D \u0645\u0648\u0627\u0641\u0642\u0629 \u0627\u0644\u0642\u064A\u0627\u0633 \u0639\u0646 \u0628\u064F\u0639\u062F
diagnostics-telemetry-revoked = \u062A\u0645 \u0633\u062D\u0628 \u0645\u0648\u0627\u0641\u0642\u0629 \u0627\u0644\u0642\u064A\u0627\u0633 \u0639\u0646 \u0628\u064F\u0639\u062F
diagnostics-telemetry-step-up-required = \u064A\u0644\u0632\u0645 \u062A\u0623\u0643\u064A\u062F \u0627\u0644\u062A\u062D\u0642\u0642 \u0627\u0644\u0625\u0636\u0627\u0641\u064A \u0644\u0644\u0645\u0627\u0644\u0643

diagnostics-support-inbox = \u0635\u0646\u062F\u0648\u0642 \u0627\u0644\u062F\u0639\u0645
diagnostics-support-inbox-id = \u0645\u0639\u0631\u0641 \u0627\u0644\u0635\u0646\u062F\u0648\u0642
diagnostics-support-pending = \u0627\u0644\u062D\u0632\u0645 \u0627\u0644\u0645\u0639\u0644\u0642\u0629
diagnostics-support-invites = \u0627\u0644\u062F\u0639\u0648\u0627\u062A \u0627\u0644\u0646\u0634\u0637\u0629
diagnostics-support-readers = \u0627\u0644\u0642\u0631\u0627\u0621 \u0627\u0644\u0645\u0635\u0631\u062D \u0644\u0647\u0645

diagnostics-support-recipient = \u0645\u0639\u0631\u0641 \u0627\u0644\u0642\u0627\u0631\u0626 \u0627\u0644\u0645\u0633\u062A\u0644\u0645
diagnostics-support-code = \u0631\u0645\u0632 \u0627\u0644\u062A\u062D\u0642\u0642
diagnostics-support-ttl-hours = \u0645\u062F\u0629 \u0627\u0644\u0635\u0644\u0627\u062D\u064A\u0629 (\u0633\u0627\u0639\u0627\u062A)
diagnostics-support-invite-create = \u0625\u0646\u0634\u0627\u0621 \u062F\u0639\u0648\u0629
diagnostics-support-invite-created = \u062A\u0645 \u0625\u0646\u0634\u0627\u0621 \u0627\u0644\u062F\u0639\u0648\u0629
diagnostics-support-reader-id = \u0645\u0639\u0631\u0641 \u0627\u0644\u0642\u0627\u0631\u0626
diagnostics-support-reader-scopes = \u0627\u0644\u0646\u0637\u0627\u0642\u0627\u062A (\u0645\u0641\u0635\u0648\u0644\u0629 \u0628\u0641\u0648\u0627\u0635\u0644)
diagnostics-support-reader-authorize = \u062A\u0641\u0648\u064A\u0636 \u0627\u0644\u0642\u0627\u0631\u0626
diagnostics-support-reader-authorized = \u062A\u0645 \u062A\u0641\u0648\u064A\u0636 \u0627\u0644\u0642\u0627\u0631\u0626
diagnostics-support-reader-revoke = \u0625\u0644\u063A\u0627\u0621 \u062A\u0641\u0648\u064A\u0636 \u0627\u0644\u0642\u0627\u0631\u0626
diagnostics-support-reader-revoked = \u062A\u0645 \u0625\u0644\u063A\u0627\u0621 \u062A\u0641\u0648\u064A\u0636 \u0627\u0644\u0642\u0627\u0631\u0626
diagnostics-telemetry-ingest = \u0625\u062F\u062E\u0627\u0644 \u0627\u0644\u0642\u064A\u0627\u0633\u0627\u062A
diagnostics-telemetry-ingest-running = \u0642\u064A\u062F \u0627\u0644\u062A\u0634\u063A\u064A\u0644
diagnostics-telemetry-ingest-listen = \u0627\u0644\u0627\u0633\u062A\u0645\u0627\u0639
diagnostics-telemetry-ingest-window = \u0627\u0644\u0646\u0627\u0641\u0630\u0629 (\u0645\u0644\u0644\u064A \u062B\u0627\u0646\u064A\u0629)
diagnostics-telemetry-ingest-threshold = \u0627\u0644\u062D\u062F \u0627\u0644\u0623\u062F\u0646\u0649
diagnostics-telemetry-ingest-requests = \u0627\u0644\u0637\u0644\u0628\u0627\u062A
diagnostics-telemetry-ingest-accepted = \u0627\u0644\u0645\u0642\u0628\u0648\u0644\u0629
diagnostics-telemetry-ingest-rejected = \u0627\u0644\u0645\u0631\u0641\u0648\u0636\u0629

diagnostics-support-bundle-id = \u0645\u0639\u0631\u0641 \u0627\u0644\u062D\u0632\u0645\u0629
diagnostics-support-bundle-list = \u0639\u0631\u0636 \u0627\u0644\u062D\u0632\u0645
diagnostics-support-bundle-read = \u0642\u0631\u0627\u0621\u0629 \u0627\u0644\u062D\u0632\u0645\u0629
diagnostics-support-bundle-read-state = \u0645\u0642\u0631\u0648\u0621\u0629
diagnostics-support-bundle-sender = \u0627\u0644\u0645\u0631\u0633\u0644
diagnostics-support-bundle-size = \u0627\u0644\u062D\u062C\u0645
diagnostics-support-bundle-envelope = \u063A\u0644\u0627\u0641 \u0627\u0644\u0648\u0643\u064A\u0644
diagnostics-support-bundle-digest = \u0627\u0644\u0628\u0635\u0645\u0629
diagnostics-support-bundle-untrusted = \u0645\u062D\u062A\u0648\u0649 \u063A\u064A\u0631 \u0645\u0648\u062B\u0648\u0642
diagnostics-support-bundle-tools = \u0627\u0633\u062A\u062F\u0639\u0627\u0621\u0627\u062A \u0627\u0644\u0623\u062F\u0648\u0627\u062A \u0645\u0633\u0645\u0648\u062D\u0629
diagnostics-support-bundle-respond = \u0627\u0644\u0631\u062F \u0645\u0633\u0645\u0648\u062D
diagnostics-support-bundle-notice = \u0625\u0634\u0639\u0627\u0631

setup-title = \u0625\u0639\u062F\u0627\u062F \u0647\u0630\u0627 \u0627\u0644\u0639\u0642\u062F\u0629
setup-progress = \u0627\u0643\u062A\u0645\u0644 { $completed } \u0645\u0646 { $total } \u0645\u0646 \u0627\u0644\u062E\u0637\u0648\u0627\u062A \u0627\u0644\u0623\u0648\u0644\u0649.
setup-done = \u062A\u0645
setup-todo = \u0644\u0644\u062A\u0646\u0641\u064A\u0630
setup-step-role = \u0623\u0643\u0651\u062F \u062F\u0648\u0631\u0643 \u0648\u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0633\u0628\u0642
setup-step-check = \u062A\u0634\u063A\u064A\u0644 \u0641\u062D\u0635 \u0627\u0644\u0627\u062A\u0635\u0627\u0644
setup-step-contact = \u0625\u0636\u0627\u0641\u0629 \u062C\u0647\u0629 \u0627\u062A\u0635\u0627\u0644 \u0645\u0648\u062B\u0648\u0642\u0629
setup-step-message = \u0625\u0631\u0633\u0627\u0644 \u0623\u0648\u0644 \u0631\u0633\u0627\u0644\u0629 \u0644\u0643
setup-open-connect = \u0641\u062A\u062D \u0627\u0644\u0627\u062A\u0635\u0627\u0644
setup-open-people = \u0641\u062A\u062D \u0627\u0644\u0623\u0634\u062E\u0627\u0635
setup-open-messages = \u0641\u062A\u062D \u0627\u0644\u0631\u0633\u0627\u0626\u0644
setup-run-check = \u0627\u0641\u062D\u0635 \u0627\u0644\u0622\u0646
setup-dismiss = \u0625\u062E\u0641\u0627\u0621 \u062F\u0644\u064A\u0644 \u0627\u0644\u0625\u0639\u062F\u0627\u062F
setup-dismissed = \u062A\u0645 \u0625\u062E\u0641\u0627\u0621 \u062F\u0644\u064A\u0644 \u0627\u0644\u0625\u0639\u062F\u0627\u062F.
setup-show = \u0625\u0638\u0647\u0627\u0631 \u062F\u0644\u064A\u0644 \u0627\u0644\u0625\u0639\u062F\u0627\u062F
setup-shown = \u062A\u0645 \u0625\u0638\u0647\u0627\u0631 \u062F\u0644\u064A\u0644 \u0627\u0644\u0625\u0639\u062F\u0627\u062F.

connection-check-title = \u0641\u062D\u0635 \u0627\u0644\u0627\u062A\u0635\u0627\u0644
connection-check-run = \u0641\u062D\u0635 \u0627\u0644\u0627\u062A\u0635\u0627\u0644
connection-check-intro = \u064A\u0634\u063A\u0651\u0644 \u0641\u062D\u0648\u0635\u0627\u062A \u0644\u0644\u0642\u0631\u0627\u0621\u0629 \u0641\u0642\u0637 \u0639\u0644\u0649 \u062A\u0634\u062E\u064A\u0635\u0627\u062A \u0627\u0644\u062E\u0627\u062F\u0645 \u0627\u0644\u062D\u0627\u0644\u064A\u0629. \u0644\u0627 \u064A\u062A\u0645 \u062A\u063A\u064A\u064A\u0631 \u0623\u0648 \u0625\u0635\u0644\u0627\u062D \u0623\u064A \u0634\u064A\u0621 \u062A\u0644\u0642\u0627\u0626\u064A\u064B\u0627.
connection-check-done = \u0627\u0643\u062A\u0645\u0644 \u0641\u062D\u0635 \u0627\u0644\u0627\u062A\u0635\u0627\u0644: { $actions } \u0639\u0646\u0627\u0635\u0631 \u062A\u062D\u062A\u0627\u062C \u0625\u062C\u0631\u0627\u0621\u064B\u060C \u0648{ $notices } \u0645\u0644\u0627\u062D\u0638\u0627\u062A.
connection-check-summary-ok = \u0643\u0644 \u0627\u0644\u0639\u0646\u0627\u0635\u0631 \u0627\u0644\u0645\u0641\u062D\u0648\u0635\u0629 \u062A\u0628\u062F\u0648 \u062C\u0627\u0647\u0632\u0629.
connection-check-summary-notices = \u0644\u0645 \u062A\u064F\u0639\u062B\u0631 \u0639\u0644\u0649 \u0645\u0634\u0643\u0644\u0627\u062A \u0645\u0627\u0646\u0639\u0629\u060C \u0644\u0643\u0646 \u0631\u0627\u062C\u0639 { $notices } \u0645\u0644\u0627\u062D\u0638\u0627\u062A.
connection-check-summary-actions = { $actions } \u0639\u0646\u0627\u0635\u0631 \u062A\u062D\u062A\u0627\u062C \u0627\u0646\u062A\u0628\u0627\u0647\u0643. \u0627\u0641\u062A\u062D \u0627\u0644\u0633\u0637\u062D \u0627\u0644\u0645\u0639\u0646\u064A \u0623\u062F\u0646\u0627\u0647.
check-open-surface = \u0641\u062A\u062D
check-status-failed = \u062A\u0639\u0630\u0651\u0631\u062A \u0642\u0631\u0627\u0621\u0629 \u062D\u0627\u0644\u0629 \u0627\u0644\u0639\u0642\u062F\u0629. \u0627\u0641\u062A\u062D \u0627\u0644\u062A\u0634\u062E\u064A\u0635 \u0648\u062A\u062D\u0642\u0642 \u0645\u0646 \u0633\u062C\u0644\u0627\u062A \u0627\u0644\u062E\u0627\u062F\u0645.
check-suite-ok = \u0645\u062C\u0645\u0648\u0639\u0629 \u0627\u0644\u062A\u0634\u0641\u064A\u0631 { $suite } \u0647\u064A { $state }.
check-suite-action = \u0645\u062C\u0645\u0648\u0639\u0629 \u0627\u0644\u062A\u0634\u0641\u064A\u0631 { $suite } \u0647\u064A { $state }\u061B \u0631\u0627\u062C\u0639 \u062D\u0627\u0644\u0629 \u0627\u0644\u0645\u062C\u0645\u0648\u0639\u0629 \u0642\u0628\u0644 \u0627\u0644\u0627\u0639\u062A\u0645\u0627\u062F \u0639\u0644\u0649 \u0627\u0644\u0639\u0642\u062F\u0629.
check-duty-cycle-ok = \u062F\u0648\u0631\u0629 \u0639\u0645\u0644 \u0627\u0644\u0628\u062B \u0627\u0644\u0644\u0627\u0633\u0644\u0643\u064A \u0645\u062A\u0648\u0627\u0641\u0642\u0629 ({ $utilization }% \u0645\u0633\u062A\u062E\u062F\u0645).
check-duty-cycle-action = \u062F\u0648\u0631\u0629 \u0639\u0645\u0644 \u0627\u0644\u0628\u062B \u0627\u0644\u0644\u0627\u0633\u0644\u0643\u064A \u063A\u064A\u0631 \u0645\u062A\u0648\u0627\u0641\u0642\u0629 ({ $utilization }% \u0645\u0633\u062A\u062E\u062F\u0645). \u0631\u0627\u062C\u0639 \u0627\u0644\u0633\u064A\u0627\u0633\u0627\u062A \u0648\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0631\u0627\u062F\u064A\u0648.
check-doctor-ok = \u064A\u064F\u0628\u0644\u063A Doctor \u0639\u0646 \u062D\u0627\u0644\u0629 \u062E\u0627\u062F\u0645 \u0633\u0644\u064A\u0645\u0629.
check-doctor-action = \u0639\u062B\u0631 Doctor \u0639\u0644\u0649 \u0645\u0634\u0643\u0644\u0627\u062A \u0642\u062F \u062A\u062D\u062A\u0627\u062C \u0641\u062D\u0635\u064B\u0627 \u0623\u0648 \u0625\u0635\u0644\u0627\u062D\u064B\u0627.
check-doctor-unavailable = \u0645\u062E\u0631\u062C\u0627\u062A Doctor \u063A\u064A\u0631 \u0645\u062A\u0627\u062D\u0629. \u0627\u0641\u062A\u062D \u0627\u0644\u062A\u0634\u062E\u064A\u0635 \u0644\u0641\u062D\u0635\u0647\u0627 \u0645\u0628\u0627\u0634\u0631\u0629.
check-leak-ok = \u0646\u062C\u062D \u0641\u062D\u0635 \u0627\u0644\u062A\u0633\u0631\u064A\u0628 \u0641\u064A \u062C\u0645\u064A\u0639 \u0627\u0644\u0641\u062D\u0648\u0635\u0627\u062A \u0627\u0644\u0640 { $total }.
check-leak-action = \u0641\u0634\u0644 \u0641\u062D\u0635 \u0627\u0644\u062A\u0633\u0631\u064A\u0628: { $failed }. \u0631\u0627\u062C\u0639 DNS \u0648\u0627\u0644\u0645\u0633\u0627\u0631\u0627\u062A \u0648\u0645\u0641\u062A\u0627\u062D \u0627\u0644\u0625\u064A\u0642\u0627\u0641.
check-leak-unavailable = \u0645\u062E\u0631\u062C\u0627\u062A \u0641\u062D\u0635 \u0627\u0644\u062A\u0633\u0631\u064A\u0628 \u063A\u064A\u0631 \u0645\u062A\u0627\u062D\u0629. \u0634\u063A\u0651\u0644 \u0627\u0644\u0641\u062D\u0635 \u0641\u064A \u0627\u0644\u062A\u0634\u062E\u064A\u0635.
check-peers-empty = \u0644\u0627 \u064A\u0648\u062C\u062F \u0623\u0642\u0631\u0627\u0646 \u0646\u0634\u0637\u0648\u0646 \u0628\u0639\u062F. \u0634\u0627\u0631\u0643 \u0631\u0627\u0628\u0637 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0623\u0648 \u0623\u0636\u0641 \u0642\u0631\u064A\u0646\u064B\u0627 \u0644\u0644\u0627\u062A\u0635\u0627\u0644.
check-path-empty = \u064A\u0648\u062C\u062F { $count } \u0623\u0642\u0631\u0627\u0646 \u0646\u0634\u0637\u0648\u0646\u060C \u0644\u0643\u0646 \u0644\u0645 \u064A\u064F\u0644\u0627\u062D\u0638 \u0623\u064A \u0645\u0633\u0627\u0631 \u062D\u064A \u0628\u0639\u062F.
check-peers-ok = { $count } \u0623\u0642\u0631\u0627\u0646 \u0646\u0634\u0637\u0648\u0646 \u0645\u0639 { $paths } \u0645\u0633\u0627\u0631\u0627\u062A \u062D\u064A\u0629.
check-telemetry-on = \u0645\u0634\u0627\u0631\u0643\u0629 \u0627\u0644\u0642\u064A\u0627\u0633\u0627\u062A \u0645\u0641\u0639\u0651\u0644\u0629. \u0631\u0627\u062C\u0639\u0647\u0627 \u0648\u0623\u0644\u063A\u0650\u0647\u0627 \u0625\u0646 \u0644\u0645 \u062A\u0643\u0646 \u062A\u0646\u0648\u064A \u0627\u0644\u0645\u0634\u0627\u0631\u0643\u0629.
check-telemetry-off = \u0627\u0644\u0642\u064A\u0627\u0633\u0627\u062A \u0645\u062A\u0648\u0642\u0641\u0629 \u0648\u0644\u0627 \u062A\u0648\u062C\u062F \u0645\u0634\u0627\u0631\u0643\u0629 \u0645\u0641\u0639\u0651\u0644\u0629.
check-routing = \u0645\u0644\u0641 \u0627\u0644\u062A\u0648\u062C\u064A\u0647 \u0627\u0644\u062D\u0627\u0644\u064A: { $profile }.

privacy-summary-title = \u0645\u0644\u062E\u0635 \u0627\u0644\u062E\u0635\u0648\u0635\u064A\u0629 \u0648\u0627\u0644\u0645\u0634\u0627\u0631\u0643\u0629
privacy-summary-intro = \u0646\u0638\u0631\u0629 \u0644\u0644\u0642\u0631\u0627\u0621\u0629 \u0641\u0642\u0637 \u0639\u0644\u0649 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0623\u0643\u062B\u0631 \u0639\u0631\u0636\u0629 \u0644\u0643\u0634\u0641 \u0627\u0644\u0628\u064A\u0627\u0646\u0627\u062A. \u0627\u0633\u062A\u062E\u062F\u0645 \u0627\u0644\u0631\u0648\u0627\u0628\u0637 \u0644\u0645\u0631\u0627\u062C\u0639\u062A\u0647\u0627 \u0623\u0648 \u062A\u063A\u064A\u064A\u0631\u0647\u0627.
privacy-telemetry = \u0627\u0644\u0642\u064A\u0627\u0633\u0627\u062A
privacy-kill-switch = \u0645\u0641\u062A\u0627\u062D \u0625\u064A\u0642\u0627\u0641 VPN
privacy-routing = \u0645\u0644\u0641 \u0627\u0644\u062A\u0648\u062C\u064A\u0647
privacy-dht = \u0627\u0643\u062A\u0634\u0627\u0641 DHT
privacy-resolver = \u0627\u0644\u0645\u062D\u0644\u0651\u0644
privacy-support = \u0645\u0634\u0627\u0631\u0643\u0629 \u0627\u0644\u062F\u0639\u0645
privacy-on = \u0645\u0641\u0639\u0651\u0644
privacy-off = \u0645\u062A\u0648\u0642\u0641
privacy-unknown = \u063A\u064A\u0631 \u0645\u064F\u0628\u0644\u0651\u063A
privacy-support-value = { $pending } \u062D\u0632\u0645 \u0645\u0639\u0644\u0651\u0642\u0629\u060C { $readers } \u0642\u0631\u0627\u0621 \u0645\u064F\u0635\u0631\u0651\u062D \u0644\u0647\u0645
privacy-open-diagnostics = \u0627\u0644\u0645\u0631\u0627\u062C\u0639\u0629 \u0641\u064A \u0627\u0644\u062A\u0634\u062E\u064A\u0635
privacy-open-network = \u0627\u0644\u0645\u0631\u0627\u062C\u0639\u0629 \u0641\u064A \u0627\u0644\u0634\u0628\u0643\u0629
privacy-open-connect = \u0627\u0644\u0645\u0631\u0627\u062C\u0639\u0629 \u0641\u064A \u0627\u0644\u0627\u062A\u0635\u0627\u0644

people-title = \u0627\u0644\u0623\u0634\u062E\u0627\u0635
people-intro = \u0627\u062D\u062A\u0641\u0638 \u0628\u0623\u0633\u0645\u0627\u0621 \u0648\u062F\u0651\u064A\u0629 \u0644\u0644\u0623\u0642\u0631\u0627\u0646 \u0627\u0644\u0630\u064A\u0646 \u062A\u062A\u062D\u062F\u062B \u0645\u0639\u0647\u0645 \u0648\u0642\u0627\u0631\u0646 \u0631\u0642\u0645 \u0623\u0645\u0627\u0646 \u062E\u0627\u0631\u062C \u0627\u0644\u0642\u0646\u0627\u0629 \u0642\u0628\u0644 \u0648\u0633\u0645 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0643\u0645\u0648\u062B\u0651\u0642\u0629. \u062C\u0647\u0627\u062A \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0648\u0627\u0644\u062A\u062D\u0642\u0642 \u0623\u062F\u0648\u0627\u062A \u0645\u062D\u0644\u064A\u0629 \u0648\u0644\u0627 \u062A\u0645\u0646\u062D \u0635\u0644\u0627\u062D\u064A\u0627\u062A \u062A\u0644\u0642\u0627\u0626\u064A\u064B\u0627.
people-your-link = \u0631\u0627\u0628\u0637 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0627\u0644\u062E\u0627\u0635\u0629 \u0628\u0643
contact-link-copy = \u0646\u0633\u062E \u0627\u0644\u0631\u0627\u0628\u0637
contact-link-copied = \u062A\u0645 \u0646\u0633\u062E \u0631\u0627\u0628\u0637 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644.
contact-link-copy-unavailable = \u0627\u0644\u062D\u0627\u0641\u0638\u0629 \u063A\u064A\u0631 \u0645\u062A\u0627\u062D\u0629 \u0641\u064A \u0647\u0630\u0627 \u0627\u0644\u0633\u064A\u0627\u0642.
people-link-explainer = \u0631\u0627\u0628\u0637 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u064A\u0634\u0627\u0631\u0643 \u0641\u0642\u0637 \u0645\u0639\u0631\u0651\u0641 \u0646\u0642\u0637\u0629 \u0627\u0644\u0637\u0631\u0641 \u0648\u0627\u0633\u0645 \u0627\u0644\u0639\u0631\u0636. \u064A\u0645\u0643\u0646 \u0644\u0623\u064A \u0634\u062E\u0635 \u0625\u0646\u0634\u0627\u0621 \u0631\u0627\u0628\u0637 \u0628\u0623\u064A \u0627\u0633\u0645\u060C \u0644\u0630\u0627 \u0642\u0627\u0631\u0646 \u0631\u0642\u0645 \u0627\u0644\u0623\u0645\u0627\u0646 \u0628\u0639\u062F \u0627\u0644\u0627\u062A\u0635\u0627\u0644.
people-link-unavailable = \u0645\u0639\u0631\u0651\u0641 \u0646\u0642\u0637\u0629 \u0627\u0644\u0637\u0631\u0641 \u0627\u0644\u0645\u062D\u0644\u064A \u063A\u064A\u0631 \u0645\u062A\u0627\u062D \u0628\u0639\u062F. \u0623\u0631\u0633\u0644 \u0623\u0648 \u0627\u0633\u062A\u0642\u0628\u0644 \u0631\u0633\u0627\u0644\u0629 \u0623\u0648\u0644\u064B\u0627 \u062B\u0645 \u0639\u064F\u062F \u0647\u0646\u0627 \u0644\u0631\u0627\u0628\u0637 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644.
contact-add-link-label = \u0631\u0627\u0628\u0637 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0623\u0648 \u0645\u0639\u0631\u0651\u0641 \u0627\u0644\u0642\u0631\u064A\u0646
contact-add-link-placeholder = \u0627\u0644\u0635\u0642 p2p://contact?... \u0623\u0648 \u0645\u0639\u0631\u0651\u0641 \u0642\u0631\u064A\u0646
contact-add-petname-label = \u0627\u0644\u0627\u0633\u0645 \u0627\u0644\u0648\u062F\u0651\u064A (\u0627\u062E\u062A\u064A\u0627\u0631\u064A)
contact-add-petname-placeholder = \u0645\u062B\u0644 \u062D\u0627\u0633\u0648\u0628 \u0645\u064A\u0631\u0627
contact-add-button = \u0625\u0636\u0627\u0641\u0629 \u062C\u0647\u0629 \u0627\u062A\u0635\u0627\u0644
contact-added = \u0623\u064F\u0636\u064A\u0641\u062A \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644. \u062A\u062D\u0642\u0642 \u0645\u0646 \u0631\u0642\u0645 \u0627\u0644\u0623\u0645\u0627\u0646 \u0642\u0628\u0644 \u0648\u0633\u0645\u0647\u0627 \u0643\u0645\u0648\u062B\u0651\u0642\u0629.
contact-updated = \u062D\u064F\u062F\u0651\u062B\u062A \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644.
contact-limit = \u0628\u0644\u063A\u062A \u062D\u062F \u062C\u0647\u0627\u062A \u0627\u0644\u0627\u062A\u0635\u0627\u0644 (4096).
contacts-empty = \u0644\u0627 \u062A\u0648\u062C\u062F \u062C\u0647\u0627\u062A \u0627\u062A\u0635\u0627\u0644 \u0628\u0639\u062F. \u0623\u0636\u0641 \u0634\u062E\u0635\u064B\u0627 \u0639\u0628\u0631 \u0631\u0627\u0628\u0637 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0623\u0648 \u0645\u0639\u0631\u0651\u0641 \u0627\u0644\u0642\u0631\u064A\u0646.
contact-card-label = \u062C\u0647\u0629 \u0627\u062A\u0635\u0627\u0644 { $name }
contact-verified = \u0645\u0648\u062B\u0651\u0642\u0629
contact-unverified = \u063A\u064A\u0631 \u0645\u0648\u062B\u0651\u0642\u0629
contact-blocked = \u0645\u062D\u0638\u0648\u0631\u0629 \u0645\u062D\u0644\u064A\u064B\u0627 \u2014 \u064A\u064F\u0631\u0641\u0636 \u0627\u0644\u0625\u0631\u0633\u0627\u0644 \u0625\u0644\u0649 \u0647\u0630\u0627 \u0627\u0644\u0642\u0631\u064A\u0646 \u0641\u064A \u0647\u0630\u0647 \u0627\u0644\u0648\u0627\u062C\u0647\u0629 \u0648\u062A\u064F\u062E\u0641\u0649 \u0631\u0633\u0627\u0626\u0644\u0647 \u0647\u0646\u0627. \u0647\u0630\u0627 \u0644\u064A\u0633 \u062D\u0638\u0631\u064B\u0627 \u0639\u0644\u0649 \u0645\u0633\u062A\u0648\u0649 \u0627\u0644\u0634\u0628\u0643\u0629.
contact-claimed-name = \u0627\u0644\u0627\u0633\u0645 \u0627\u0644\u0645\u064F\u062F\u0651\u0639\u0649: { $name } (\u063A\u064A\u0631 \u0645\u0648\u062B\u0651\u0642).
contact-message = \u0631\u0633\u0627\u0644\u0629 \u0625\u0644\u0649 { $name }
contact-message-action = \u0631\u0633\u0627\u0644\u0629
contact-message-ready = \u062C\u0627\u0647\u0632 \u0644\u0625\u0631\u0633\u0627\u0644 \u0631\u0633\u0627\u0644\u0629 \u0625\u0644\u0649 { $name }.
contact-verify-action = \u062A\u0648\u062B\u064A\u0642 { $name }
contact-unverify-action = \u0625\u0644\u063A\u0627\u0621 \u062A\u0648\u062B\u064A\u0642 { $name }
contact-verify = \u0648\u0633\u0645 \u0643\u0645\u0648\u062B\u0651\u0642
contact-unverify = \u0648\u0633\u0645 \u0643\u063A\u064A\u0631 \u0645\u0648\u062B\u0651\u0642
contact-block-action = \u062D\u0638\u0631 { $name }
contact-unblock-action = \u0625\u0644\u063A\u0627\u0621 \u062D\u0638\u0631 { $name }
contact-block = \u062D\u0638\u0631
contact-unblock = \u0625\u0644\u063A\u0627\u0621 \u0627\u0644\u062D\u0638\u0631
contact-remove-action = \u0625\u0632\u0627\u0644\u0629 { $name }
contact-remove = \u0625\u0632\u0627\u0644\u0629
contact-marked-verified = \u0648\u064F\u0633\u0645\u062A \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0643\u0645\u0648\u062B\u0651\u0642\u0629 \u0645\u062D\u0644\u064A\u064B\u0627.
contact-marked-unverified = \u0648\u064F\u0633\u0645\u062A \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0643\u063A\u064A\u0631 \u0645\u0648\u062B\u0651\u0642\u0629.
contact-blocked-notice = \u062D\u064F\u0638\u0631\u062A \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0645\u062D\u0644\u064A\u064B\u0627.
contact-unblocked-notice = \u0623\u064F\u0644\u063A\u064A \u062D\u0638\u0631 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644.
contact-removed = \u0623\u064F\u0632\u064A\u0644\u062A \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644.
contact-blocked-send = \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0647\u0630\u0647 \u0645\u062D\u0638\u0648\u0631\u0629 \u0645\u062D\u0644\u064A\u064B\u0627. \u0623\u0644\u063A\u0650 \u062D\u0638\u0631\u0647\u0627 \u0642\u0628\u0644 \u0625\u0631\u0633\u0627\u0644 \u0631\u0633\u0627\u0644\u0629.
safety-calculating = \u062C\u0627\u0631\u064D \u062D\u0633\u0627\u0628 \u0631\u0642\u0645 \u0627\u0644\u0623\u0645\u0627\u0646\u2026
safety-unavailable = \u0631\u0642\u0645 \u0627\u0644\u0623\u0645\u0627\u0646 \u063A\u064A\u0631 \u0645\u062A\u0627\u062D \u0641\u064A \u0647\u0630\u0627 \u0627\u0644\u0633\u064A\u0627\u0642.
safety-local-missing = \u0623\u0636\u0641 \u0645\u0639\u0631\u0651\u0641\u064B\u0627 \u0645\u062D\u0644\u064A\u064B\u0627 \u0642\u0628\u0644 \u0627\u0644\u0645\u0642\u0627\u0631\u0646\u0629.
safety-number-label = \u0631\u0642\u0645 \u0627\u0644\u0623\u0645\u0627\u0646
safety-number-explainer = \u0642\u0627\u0631\u0646 \u0647\u0630\u0627 \u0627\u0644\u0631\u0642\u0645 \u0645\u0639 \u0627\u0644\u0634\u062E\u0635 \u0627\u0644\u0622\u062E\u0631 \u0639\u0628\u0631 \u0642\u0646\u0627\u0629 \u0645\u0648\u062B\u0648\u0642\u0629 \u0645\u0646\u0641\u0635\u0644\u0629. \u0627\u0644\u0648\u0633\u0645 \u0643\u0645\u0648\u062B\u0651\u0642 \u062A\u0630\u0643\u064A\u0631 \u0645\u062D\u0644\u064A \u0641\u0642\u0637\u061B \u0648\u0644\u0627 \u064A\u063A\u064A\u0651\u0631 \u0627\u0644\u0645\u0641\u0627\u062A\u064A\u062D \u0623\u0648 \u064A\u0645\u0646\u062D \u0633\u0644\u0637\u0629.
contact-label = \u062C\u0647\u0629 \u0627\u062A\u0635\u0627\u0644 { $name }

profiles-title = \u0645\u0644\u0641\u0627\u062A \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0627\u0644\u0645\u062D\u0641\u0648\u0638\u0629
profiles-intro = \u0627\u062D\u0641\u0638 \u0631\u0642\u0639 TOML \u0645\u0633\u0645\u0651\u0627\u0629 \u0644\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u062A\u064A \u062A\u0639\u064A\u062F \u0627\u0633\u062A\u062E\u062F\u0627\u0645\u0647\u0627. \u062A\u062D\u0645\u064A\u0644 \u0645\u0644\u0641 \u064A\u0645\u0644\u0623 \u0645\u0633\u0648\u062F\u0629 \u0627\u0644\u0634\u0628\u0643\u0629 \u0641\u0642\u0637\u061B \u064A\u062C\u0628 \u0639\u0644\u064A\u0643 \u0627\u0644\u062A\u062E\u0637\u064A\u0637 \u0648\u0627\u0644\u0645\u0631\u0627\u062C\u0639\u0629 \u0648\u0627\u0644\u062A\u0623\u0643\u064A\u062F \u0648\u0627\u0644\u062A\u0637\u0628\u064A\u0642.
profiles-empty = \u0644\u0627 \u062A\u0648\u062C\u062F \u0645\u0644\u0641\u0627\u062A \u0645\u062D\u0641\u0648\u0638\u0629 \u0628\u0639\u062F. \u0627\u0636\u0628\u0637 \u0645\u0633\u0648\u062F\u0629 \u0623\u062F\u0646\u0627\u0647 \u0648\u0627\u062D\u0641\u0638\u0647\u0627 \u0628\u0627\u0633\u0645.
profile-card-label = \u0645\u0644\u0641 \u0645\u062D\u0641\u0648\u0638 { $name }
profile-show-patch = \u0625\u0638\u0647\u0627\u0631 \u0631\u0642\u0639\u0629 TOML
profile-load-action = \u062A\u062D\u0645\u064A\u0644 { $name } \u0625\u0644\u0649 \u0627\u0644\u0645\u0633\u0648\u062F\u0629
profile-load = \u062A\u062D\u0645\u064A\u0644 \u0625\u0644\u0649 \u0627\u0644\u0645\u0633\u0648\u062F\u0629
profile-delete-action = \u062D\u0630\u0641 \u0627\u0644\u0645\u0644\u0641 { $name }
profile-delete = \u062D\u0630\u0641
profile-loaded = \u062D\u064F\u0645\u0651\u0644 \u0627\u0644\u0645\u0644\u0641 { $name } \u0625\u0644\u0649 \u0645\u0633\u0648\u062F\u0629 \u0627\u0644\u0634\u0628\u0643\u0629. \u062E\u0637\u0651\u0637 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0644\u0645\u0631\u0627\u062C\u0639\u062A\u0647 \u0642\u0628\u0644 \u0627\u0644\u062A\u0637\u0628\u064A\u0642.
profile-deleted = \u062D\u064F\u0630\u0641 \u0627\u0644\u0645\u0644\u0641 { $name }.
profile-name-label = \u0627\u0633\u0645 \u0627\u0644\u0645\u0644\u0641
profile-name-placeholder = \u0645\u062B\u0644 \u0633\u0641\u0631 \u062E\u0627\u0635
profile-description-label = \u0627\u0644\u0648\u0635\u0641 (\u0627\u062E\u062A\u064A\u0627\u0631\u064A)
profile-save = \u062D\u0641\u0638 \u0627\u0644\u0645\u0633\u0648\u062F\u0629 \u0627\u0644\u062D\u0627\u0644\u064A\u0629 \u0643\u0645\u0644\u0641
profile-saved = \u062D\u064F\u0641\u0638 \u0627\u0644\u0645\u0644\u0641 { $name }.
profile-updated = \u062D\u064F\u062F\u0651\u062B \u0627\u0644\u0645\u0644\u0641 { $name }.
profile-limit = \u0628\u0644\u063A\u062A \u062D\u062F \u0627\u0644\u0645\u0644\u0641\u0627\u062A (32).

privacy-offline-pause = \u0625\u064A\u0642\u0627\u0641 \u0645\u0624\u0642\u062A \u062F\u0648\u0646 \u0627\u062A\u0635\u0627\u0644
pause-title = \u0625\u064A\u0642\u0627\u0641 \u0645\u0624\u0642\u062A \u062F\u0648\u0646 \u0627\u062A\u0635\u0627\u0644
pause-intro = \u064A\u0648\u0642\u0641 \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0627\u0644\u0645\u0624\u0642\u062A \u0646\u0642\u0644 \u0627\u0644\u0625\u0637\u0627\u0631\u0627\u062A \u0627\u0644\u062D\u064A \u0648\u064A\u0645\u0633\u062D \u062C\u0644\u0633\u0627\u062A fast-path \u0648mesh-link \u0627\u0644\u0646\u0634\u0637\u0629 \u0628\u064A\u0646\u0645\u0627 \u062A\u0628\u0642\u0649 \u0627\u0644\u0625\u062F\u0627\u0631\u0629 \u0627\u0644\u0645\u062D\u0644\u064A\u0629 \u0645\u062A\u0627\u062D\u0629. \u064A\u064F\u062D\u0641\u0638 \u0633\u0628\u0628 \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u062D\u062A\u0649 \u0644\u0627 \u064A\u0624\u062F\u064A \u0627\u0644\u0627\u0646\u0647\u064A\u0627\u0631 \u0623\u0648 \u0625\u0639\u0627\u062F\u0629 \u0627\u0644\u062A\u0634\u063A\u064A\u0644 \u0625\u0644\u0649 \u0627\u0633\u062A\u0626\u0646\u0627\u0641 \u0627\u0644\u062D\u0631\u0643\u0629 \u0628\u0635\u0645\u062A.
pause-status-paused = \u0645\u062A\u0648\u0642\u0641 \u0645\u0624\u0642\u062A\u064B\u0627: { $reason }
pause-status-online = \u0645\u062A\u0635\u0644
pause-reason-label = \u0633\u0628\u0628 \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0627\u0644\u0645\u0624\u0642\u062A
pause-reason-placeholder = \u0645\u062B\u0644 \u0635\u064A\u0627\u0646\u0629
pause-reason-required = \u0623\u062F\u062E\u0644 \u0633\u0628\u0628\u064B\u0627 \u0642\u0635\u064A\u0631\u064B\u0627 \u0642\u0628\u0644 \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0627\u0644\u0645\u0624\u0642\u062A.
pause-action = \u0625\u064A\u0642\u0627\u0641 \u0627\u0644\u0634\u0628\u0643\u0629 \u0645\u0624\u0642\u062A\u064B\u0627
pause-resume-action = \u0627\u0633\u062A\u0626\u0646\u0627\u0641 \u0627\u0644\u0634\u0628\u0643\u0629
pause-notice-paused = \u0623\u064F\u0648\u0642\u0641\u062A \u0627\u0644\u0634\u0628\u0643\u0629 \u0645\u0624\u0642\u062A\u064B\u0627. \u062A\u0628\u0642\u0649 \u0627\u0644\u0625\u062F\u0627\u0631\u0629 \u0627\u0644\u0645\u062D\u0644\u064A\u0629 \u0645\u062A\u0627\u062D\u0629.
pause-notice-resumed = \u0627\u0633\u062A\u064F\u0624\u0646\u0641\u062A \u0627\u0644\u0634\u0628\u0643\u0629.

plugins-permissions-card = \u062A\u062B\u0628\u064A\u062A \u0627\u0644\u0625\u0636\u0627\u0641\u0627\u062A \u0648\u0627\u0644\u0635\u0644\u0627\u062D\u064A\u0627\u062A
plugins-permissions-intro = \u0627\u0644\u0625\u0636\u0627\u0641\u0627\u062A \u0645\u0643\u0648\u0651\u0646\u0627\u062A WASI 0.3 \u0645\u0631\u0641\u0648\u0636\u0629 \u0627\u0641\u062A\u0631\u0627\u0636\u064A\u064B\u0627. \u064A\u062A\u0637\u0644\u0628 \u0627\u0644\u062A\u062B\u0628\u064A\u062A \u0628\u064A\u0627\u0646\u064B\u0627 \u0645\u0648\u0642\u0651\u0639\u064B\u0627 \u0648\u0631\u0645\u0632\u064B\u0627 \u0645\u062E\u0641\u0651\u0641\u064B\u0627 \u0645\u0637\u0627\u0628\u0642\u064B\u0627 \u0648\u062F\u0648\u0631\u064B\u0627/\u0645\u0638\u0631\u0648\u0641\u064B\u0627 \u064A\u0633\u0645\u062D \u0628\u0633\u0637\u062D \u0627\u0644\u0625\u0636\u0627\u0641\u0627\u062A. \u0644\u0627 \u062A\u0645\u0646\u062D \u0647\u0630\u0647 \u0627\u0644\u0635\u0641\u062D\u0629 \u0635\u0644\u0627\u062D\u064A\u0627\u062A \u0628\u0646\u0641\u0633\u0647\u0627 \u0623\u0628\u062F\u064B\u0627.
plugins-install-guidance = \u0636\u0639 \u0627\u0644\u0628\u064A\u0627\u0646 \u0627\u0644\u0645\u0648\u0642\u0651\u0639 \u0648\u0645\u0643\u0648\u0651\u0646 wasm \u0639\u0644\u0649 \u0645\u0636\u064A\u0641 \u0627\u0644\u062E\u0627\u062F\u0645\u060C \u0648\u0631\u0627\u062C\u0639 \u0645\u0648\u0627\u0631\u062F \u0627\u0644\u0628\u064A\u0627\u0646\u060C \u062B\u0645 \u0641\u0639\u0651\u0644 [plugins] \u0641\u064A \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0648\u062D\u0645\u0651\u0644 \u0627\u0644\u0645\u0643\u0648\u0651\u0646 \u0628\u0631\u0645\u0632\u0647 \u0627\u0644\u0645\u0631\u062A\u0628\u0637.
plugins-permissions-status = \u0645\u0636\u064A\u0641 \u0627\u0644\u0625\u0636\u0627\u0641\u0627\u062A
plugins-permissions-enabled = \u0645\u0641\u0639\u0651\u0644
plugins-permissions-disabled = \u0645\u0639\u0637\u0651\u0644
plugins-permissions-unreported = \u063A\u064A\u0631 \u0645\u064F\u0628\u0644\u0651\u063A
plugins-permissions-worlds = \u0639\u0648\u0627\u0644\u0645 \u0627\u0644\u0645\u0643\u0648\u0651\u0646\u0627\u062A: \u062E\u062F\u0645\u0629 HTTP\u060C \u0648middleware HTTP\u060C \u0648\u0627\u0644\u062F\u0631\u062F\u0634\u0629\u060C \u0648\u062A\u062E\u0632\u064A\u0646 blob.
plugins-permissions-limits = \u062D\u062F\u0648\u062F \u0627\u0644\u0645\u0648\u0627\u0631\u062F \u0627\u0644\u0645\u0636\u0628\u0648\u0637\u0629
plugins-permissions-open-settings = \u0645\u0631\u0627\u062C\u0639\u0629 \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0625\u0636\u0627\u0641\u0627\u062A

workspace-extras-card = \u0627\u0644\u0645\u0634\u0627\u0631\u0643\u0629 \u0648\u0645\u062C\u0644\u062F\u0627\u062A \u0627\u0644\u0645\u0632\u0627\u0645\u0646\u0629
workspace-extras-intro = \u0627\u062D\u062A\u0641\u0638 \u0628\u0648\u0635\u0641\u0627\u062A \u0645\u062D\u0644\u064A\u0629 \u0644\u0631\u0648\u0627\u0628\u0637 \u0645\u0634\u0627\u0631\u0643\u0629 \u0627\u0644\u0645\u0644\u0641\u0627\u062A/\u0627\u0644\u0645\u0648\u0627\u0642\u0639 \u0648\u062F\u0639\u0648\u0627\u062A \u0645\u062C\u0644\u062F\u0627\u062A \u0627\u0644\u0645\u0632\u0627\u0645\u0646\u0629. \u0647\u0630\u0647 \u0627\u0644\u0633\u062C\u0644\u0627\u062A \u0628\u064A\u0627\u0646\u0627\u062A \u0648\u0635\u0641\u064A\u0629 \u0645\u062D\u0644\u064A\u0629 \u0644\u0644\u062A\u062D\u0643\u0645\u061B \u0627\u0644\u0645\u0634\u0627\u0631\u0643\u0629 \u0645\u0627 \u0632\u0627\u0644\u062A \u062A\u062A\u0637\u0644\u0628 \u0647\u062F\u0641\u064B\u0627 \u0645\u062A\u0627\u062D\u064B\u0627 \u0648\u0642\u0631\u064A\u0646\u064B\u0627 \u0645\u064F\u0635\u0631\u0651\u062D\u064B\u0627 \u0644\u0647.
share-links-title = \u0631\u0648\u0627\u0628\u0637 \u0645\u0634\u0627\u0631\u0643\u0629 \u0627\u0644\u0645\u0644\u0641\u0627\u062A \u0648\u0627\u0644\u0645\u0648\u0627\u0642\u0639
share-kind-label = \u0646\u0648\u0639 \u0627\u0644\u0647\u062F\u0641
share-kind-file = \u0645\u0644\u0641
share-kind-site = \u0645\u0648\u0642\u0639
share-target-label = \u0645\u0633\u0627\u0631 \u0627\u0644\u0645\u0644\u0641 \u0623\u0648 \u0627\u0633\u0645 \u0627\u0644\u0645\u0648\u0642\u0639 \u0627\u0644\u0645\u0633\u062A\u0639\u0627\u0631
share-label-label = \u0627\u0644\u062A\u0633\u0645\u064A\u0629 (\u0627\u062E\u062A\u064A\u0627\u0631\u064A)
share-create = \u0625\u0646\u0634\u0627\u0621 \u0631\u0627\u0628\u0637 \u0645\u0634\u0627\u0631\u0643\u0629
share-created = \u0623\u064F\u0646\u0634\u0626 \u0631\u0627\u0628\u0637 \u0627\u0644\u0645\u0634\u0627\u0631\u0643\u0629 \u0645\u062D\u0644\u064A\u064B\u0627.
share-deleted = \u062D\u064F\u0630\u0641 \u0631\u0627\u0628\u0637 \u0627\u0644\u0645\u0634\u0627\u0631\u0643\u0629.
share-empty = \u0644\u0627 \u062A\u0648\u062C\u062F \u0631\u0648\u0627\u0628\u0637 \u0645\u0634\u0627\u0631\u0643\u0629 \u0628\u0639\u062F.
share-link-explainer = \u0631\u0648\u0627\u0628\u0637 \u0627\u0644\u0645\u0634\u0627\u0631\u0643\u0629 \u0648\u0635\u0641\u0627\u062A p2p \u0645\u062D\u0644\u064A\u0629\u061B \u0634\u0627\u0631\u0643 \u0641\u0642\u0637 \u0627\u0644\u0623\u0647\u062F\u0627\u0641 \u0627\u0644\u062A\u064A \u062A\u0646\u0648\u064A \u0625\u062A\u0627\u062D\u062A\u0647\u0627.
share-copy = \u0646\u0633\u062E \u0627\u0644\u0631\u0627\u0628\u0637
share-copied = \u0646\u064F\u0633\u062E \u0631\u0627\u0628\u0637 \u0627\u0644\u0645\u0634\u0627\u0631\u0643\u0629.
sync-folders-title = \u0645\u062C\u0644\u062F\u0627\u062A \u0627\u0644\u0645\u0632\u0627\u0645\u0646\u0629 \u0648\u0627\u0644\u062F\u0639\u0648\u0627\u062A
sync-name-label = \u0627\u0633\u0645 \u0627\u0644\u0645\u062C\u0644\u062F
sync-path-label = \u0645\u0633\u0627\u0631 \u0627\u0644\u0645\u062C\u0644\u062F \u0627\u0644\u0645\u062D\u0644\u064A
sync-policy-label = \u0633\u064A\u0627\u0633\u0629 \u0627\u0644\u062A\u0639\u0627\u0631\u0636
sync-policy-prompt = \u0627\u0633\u0623\u0644\u0646\u064A
sync-policy-prefer-local = \u062A\u0641\u0636\u064A\u0644 \u0627\u0644\u0645\u062D\u0644\u064A
sync-policy-prefer-remote = \u062A\u0641\u0636\u064A\u0644 \u0627\u0644\u0628\u0639\u064A\u062F
sync-add = \u0625\u0636\u0627\u0641\u0629 \u0645\u062C\u0644\u062F \u0645\u0632\u0627\u0645\u0646\u0629
sync-created = \u0623\u064F\u0636\u064A\u0641 \u0645\u062C\u0644\u062F \u0627\u0644\u0645\u0632\u0627\u0645\u0646\u0629.
sync-deleted = \u062D\u064F\u0630\u0641 \u0645\u062C\u0644\u062F \u0627\u0644\u0645\u0632\u0627\u0645\u0646\u0629.
sync-invite-rotated = \u0623\u064F\u0639\u064A\u062F \u062A\u062F\u0648\u064A\u0631 \u062F\u0639\u0648\u0629 \u0627\u0644\u0645\u0632\u0627\u0645\u0646\u0629.
sync-empty = \u0644\u0627 \u062A\u0648\u062C\u062F \u0645\u062C\u0644\u062F\u0627\u062A \u0645\u0632\u0627\u0645\u0646\u0629 \u0628\u0639\u062F.
sync-invite-copy = \u0646\u0633\u062E \u0627\u0644\u062F\u0639\u0648\u0629
sync-invite-copied = \u0646\u064F\u0633\u062E\u062A \u062F\u0639\u0648\u0629 \u0627\u0644\u0645\u0632\u0627\u0645\u0646\u0629.
sync-rotate = \u062A\u062F\u0648\u064A\u0631 \u0627\u0644\u062F\u0639\u0648\u0629
sync-conflicts-title = \u0642\u0627\u0626\u0645\u0629 \u0627\u0644\u062A\u0639\u0627\u0631\u0636\u0627\u062A
sync-conflicts-empty = \u0644\u0645 \u062A\u064F\u0633\u062C\u0651\u0644 \u062A\u0639\u0627\u0631\u0636\u0627\u062A \u0645\u0632\u0627\u0645\u0646\u0629.
sync-conflict-resolved = \u0648\u064F\u0633\u0645 \u062A\u0639\u0627\u0631\u0636 \u0627\u0644\u0645\u0632\u0627\u0645\u0646\u0629 \u0643\u0645\u062D\u0644\u0648\u0644 \u0645\u062D\u0644\u064A\u064B\u0627.
sync-resolve = \u0648\u0633\u0645 \u0643\u0645\u062D\u0644\u0648\u0644
sync-resolved = \u0645\u062D\u0644\u0648\u0644
sync-unresolved = \u063A\u064A\u0631 \u0645\u062D\u0644\u0648\u0644

dns-card = \u0648\u0643\u064A\u0644 DNS \u0627\u0644\u0645\u062D\u0644\u064A \u0648\u0627\u0644\u0642\u0648\u0627\u0626\u0645 \u0627\u0644\u0633\u0648\u062F\u0627\u0621
dns-intro = \u064A\u062C\u064A\u0628 \u0648\u0643\u064A\u0644 UDP \u0627\u0644\u0645\u062D\u0644\u064A \u0628\u0640 NXDOMAIN \u0639\u0646 \u0627\u0644\u0646\u0637\u0627\u0642\u0627\u062A \u0627\u0644\u0645\u062D\u0638\u0648\u0631\u0629 \u0648\u064A\u0639\u064A\u062F \u062A\u0648\u062C\u064A\u0647 \u0627\u0644\u0627\u0633\u062A\u0639\u0644\u0627\u0645\u0627\u062A \u0627\u0644\u0645\u0633\u0645\u0648\u062D \u0628\u0647\u0627 \u0625\u0644\u0649 upstream \u0627\u0644\u0645\u0636\u0628\u0648\u0637 \u0639\u0646\u062F \u062A\u0648\u0641\u0631\u0647. \u0625\u062F\u062E\u0627\u0644\u0627\u062A \u0627\u0644\u0642\u0627\u0626\u0645\u0629 \u0627\u0644\u0628\u064A\u0636\u0627\u0621 \u062A\u062A\u063A\u0644\u0628 \u0639\u0644\u0649 \u0627\u0644\u0642\u0627\u0626\u0645\u0629 \u0627\u0644\u0633\u0648\u062F\u0627\u0621.
dns-status = \u062D\u0627\u0644\u0629 \u0627\u0644\u0648\u0643\u064A\u0644
dns-enabled = \u0645\u0641\u0639\u0651\u0644
dns-disabled = \u0645\u0639\u0637\u0651\u0644
dns-listen = \u0639\u0646\u0648\u0627\u0646 \u0627\u0644\u0627\u0633\u062A\u0645\u0627\u0639
dns-upstream = \u0627\u0644\u0645\u0635\u062F\u0631 \u0627\u0644\u0639\u0644\u0648\u064A
dns-queries = \u0627\u0644\u0627\u0633\u062A\u0639\u0644\u0627\u0645\u0627\u062A
dns-blocked = \u0645\u062D\u0638\u0648\u0631\u0629
dns-forwarded = \u0645\u0639\u0627\u062F \u062A\u0648\u062C\u064A\u0647\u0647\u0627
dns-errors = \u0627\u0644\u0623\u062E\u0637\u0627\u0621
dns-entries = \u0625\u062F\u062E\u0627\u0644\u0627\u062A \u0627\u0644\u0642\u0648\u0627\u0639\u062F
dns-blocklist-label = \u0627\u0644\u0642\u0627\u0626\u0645\u0629 \u0627\u0644\u0633\u0648\u062F\u0627\u0621
dns-allowlist-label = \u0627\u0644\u0642\u0627\u0626\u0645\u0629 \u0627\u0644\u0628\u064A\u0636\u0627\u0621 (\u062A\u062A\u063A\u0644\u0628 \u0639\u0644\u0649 \u0627\u0644\u0633\u0648\u062F\u0627\u0621)
dns-update = \u062D\u0641\u0638 \u0642\u0648\u0627\u0639\u062F DNS
dns-updated = \u062D\u064F\u0641\u0638\u062A \u0642\u0648\u0627\u0639\u062F DNS.
dns-stub-none = \u0644\u0627 \u0634\u064A\u0621

plugins-installed-title = \u0627\u0644\u0625\u0636\u0627\u0641\u0627\u062A \u0627\u0644\u0645\u062B\u0628\u0651\u062A\u0629
plugins-installed-empty = \u0644\u0645 \u062A\u064F\u062B\u0628\u0651\u062A \u0625\u0636\u0627\u0641\u0627\u062A \u0628\u0639\u062F.
plugins-installed-id = \u0645\u0639\u0631\u0651\u0641 \u0627\u0644\u0625\u0636\u0627\u0641\u0629
plugins-installed-status = \u0627\u0644\u062D\u0627\u0644\u0629
plugins-install-path-manifest = \u0645\u0633\u0627\u0631 \u0627\u0644\u0628\u064A\u0627\u0646 \u0627\u0644\u0645\u0648\u0642\u0651\u0639
plugins-install-path-wasm = \u0645\u0633\u0627\u0631 \u0645\u0643\u0648\u0651\u0646 Wasm
plugins-install-token-chain = \u0633\u0644\u0633\u0644\u0629 \u0627\u0644\u062A\u0641\u0648\u064A\u0636 (hex\u060C \u0633\u0637\u0631 \u0644\u0643\u0644 \u0639\u0646\u0635\u0631)
plugins-install-confirm = \u0631\u0627\u062C\u0639\u062A \u0627\u0644\u0628\u064A\u0627\u0646 \u0627\u0644\u0645\u0648\u0642\u0651\u0639 \u0648\u0633\u0644\u0633\u0644\u0629 \u0627\u0644\u062A\u0641\u0648\u064A\u0636 \u0627\u0644\u0645\u062D\u062F\u0648\u062F\u0629 \u0627\u0644\u0646\u0637\u0627\u0642
plugins-install-button = \u062A\u062B\u0628\u064A\u062A \u0627\u0644\u0625\u0636\u0627\u0641\u0629 \u0648\u062A\u0634\u063A\u064A\u0644\u0647\u0627
plugins-installed-notice = \u062B\u064F\u0628\u0651\u062A\u062A \u0627\u0644\u0625\u0636\u0627\u0641\u0629 { $id } \u0648\u0634\u064F\u063A\u0651\u0644\u062A.
plugins-install-required = \u0627\u0645\u0644\u0623 \u0645\u0633\u0627\u0631 \u0627\u0644\u0628\u064A\u0627\u0646 \u0648\u0645\u0633\u0627\u0631 \u0627\u0644\u0645\u0643\u0648\u0651\u0646 \u0648\u0633\u0644\u0633\u0644\u0629 \u0627\u0644\u0631\u0645\u0648\u0632\u060C \u0648\u0623\u0643\u0651\u062F \u0627\u0644\u0645\u0631\u0627\u062C\u0639\u0629 \u0642\u0628\u0644 \u0627\u0644\u062A\u062B\u0628\u064A\u062A.

share-preview = \u0645\u0639\u0627\u064A\u0646\u0629 \u0627\u0644\u0645\u062D\u062A\u0648\u0649
share-preview-notice = \u0623\u0639\u0627\u062F \u0631\u0627\u0628\u0637 \u0627\u0644\u0645\u0634\u0627\u0631\u0643\u0629 { $id } \u0639\u062F\u062F { $size } \u0628\u0627\u064A\u062A (\u0627\u0644\u0645\u0644\u062E\u0635 { $digest }).
share-delete = \u062D\u0630\u0641 \u0631\u0627\u0628\u0637 \u0627\u0644\u0645\u0634\u0627\u0631\u0643\u0629
sync-delete = \u062D\u0630\u0641 \u0645\u062C\u0644\u062F \u0627\u0644\u0645\u0632\u0627\u0645\u0646\u0629
diagnostics-support-invite-message = \u0631\u0633\u0627\u0644\u0629 \u0627\u0644\u062F\u0639\u0648\u0629 \u0627\u0644\u0645\u0648\u0642\u0651\u0639\u0629 (hex)
sync-resolution-local = \u062D\u064F\u0644\u0651 \u0645\u062D\u0644\u064A\u064B\u0627
emergency-stop-reason = \u0625\u064A\u0642\u0627\u0641 \u0637\u0627\u0631\u0626 \u0645\u0646 \u0627\u0644\u0645\u0634\u063A\u0651\u0644
validation-peer-length = \u064A\u062C\u0628 \u0623\u0646 \u064A\u0643\u0648\u0646 \u0645\u0639\u0631\u0651\u0641 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0628\u064A\u0646 1 \u06484096 \u062D\u0631\u0641\u064B\u0627.
validation-peer-chars = \u064A\u062C\u0628 \u0623\u0644\u0627 \u064A\u062D\u062A\u0648\u064A \u0645\u0639\u0631\u0651\u0641 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0639\u0644\u0649 \u0623\u062D\u0631\u0641 \u062A\u062D\u0643\u0645 \u0623\u0648 \u0645\u0633\u0627\u0641\u0627\u062A.
validation-contact-name-required = \u0627\u0633\u0645 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0645\u0637\u0644\u0648\u0628.
validation-contact-name-length = \u064A\u062C\u0628 \u0623\u0644\u0627 \u064A\u062A\u062C\u0627\u0648\u0632 \u0627\u0633\u0645 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 64 \u062D\u0631\u0641\u064B\u0627 \u0642\u0627\u0628\u0644\u064B\u0627 \u0644\u0644\u0637\u0628\u0627\u0639\u0629.
validation-profile-name = \u064A\u062C\u0628 \u0623\u0646 \u064A\u0643\u0648\u0646 \u0627\u0633\u0645 \u0627\u0644\u0645\u0644\u0641 \u0628\u064A\u0646 1 \u064848 \u062D\u0631\u0641\u064B\u0627 \u0642\u0627\u0628\u0644\u064B\u0627 \u0644\u0644\u0637\u0628\u0627\u0639\u0629.
validation-profile-description = \u064A\u062C\u0628 \u0623\u0644\u0627 \u064A\u062A\u062C\u0627\u0648\u0632 \u0648\u0635\u0641 \u0627\u0644\u0645\u0644\u0641 160 \u062D\u0631\u0641\u064B\u0627 \u0642\u0627\u0628\u0644\u064B\u0627 \u0644\u0644\u0637\u0628\u0627\u0639\u0629.
validation-profile-toml-empty = \u064A\u062C\u0628 \u0623\u0644\u0627 \u064A\u0643\u0648\u0646 TOML \u0627\u0644\u0645\u0644\u0641 \u0641\u0627\u0631\u063A\u064B\u0627.
validation-profile-toml-size = TOML \u0627\u0644\u0645\u0644\u0641 \u0643\u0628\u064A\u0631 \u062C\u062F\u064B\u0627.
validation-profile-toml-control = \u064A\u062C\u0628 \u0623\u0644\u0627 \u064A\u062D\u062A\u0648\u064A TOML \u0627\u0644\u0645\u0644\u0641 \u0639\u0644\u0649 \u0623\u062D\u0631\u0641 \u062A\u062D\u0643\u0645.
validation-profile-toml-secrets = \u0644\u0627 \u064A\u0645\u0643\u0646 \u0623\u0646 \u062A\u062D\u062A\u0648\u064A \u0627\u0644\u0645\u0644\u0641\u0627\u062A \u0639\u0644\u0649 \u0623\u0633\u0631\u0627\u0631.
validation-profile-toml-unsupported = \u064A\u062D\u062A\u0648\u064A TOML \u0627\u0644\u0645\u0644\u0641 \u0639\u0644\u0649 \u0633\u0637\u0631 \u063A\u064A\u0631 \u0645\u062F\u0639\u0648\u0645.
validation-profile-toml-section = \u0639\u0646\u0648\u0627\u0646 \u0642\u0633\u0645 TOML \u0641\u064A \u0627\u0644\u0645\u0644\u0641 \u063A\u064A\u0631 \u0635\u0627\u0644\u062D.
validation-profile-toml-key = \u0645\u0641\u062A\u0627\u062D TOML \u0641\u064A \u0627\u0644\u0645\u0644\u0641 \u063A\u064A\u0631 \u0635\u0627\u0644\u062D.
validation-profile-toml-role = \u0644\u0627 \u064A\u0645\u0643\u0646 \u0644\u0644\u0645\u0644\u0641\u0627\u062A \u062A\u063A\u064A\u064A\u0631 \u062F\u0648\u0631 \u0627\u0644\u0639\u0642\u062F\u0629 \u0623\u0648 \u0627\u062D\u062A\u0648\u0627\u0621 \u0623\u0633\u0631\u0627\u0631.
validation-profile-toml-line = \u0633\u0637\u0631 TOML \u0641\u064A \u0627\u0644\u0645\u0644\u0641 \u0637\u0648\u064A\u0644 \u062C\u062F\u064B\u0627.
validation-contact-link-empty = \u0627\u0644\u0635\u0642 \u0631\u0627\u0628\u0637 \u062C\u0647\u0629 \u0627\u062A\u0635\u0627\u0644 \u0623\u0648 \u0645\u0639\u0631\u0651\u0641 \u0642\u0631\u064A\u0646.
validation-contact-link-malformed = \u0631\u0627\u0628\u0637 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u063A\u064A\u0631 \u0635\u0627\u0644\u062D.
validation-contact-link = \u0627\u0644\u0631\u0627\u0628\u0637 \u0644\u064A\u0633 \u0631\u0627\u0628\u0637 \u062C\u0647\u0629 \u0627\u062A\u0635\u0627\u0644 p2p.
`,es:`# Machine-generated translation; pending human review.
# quantlinks control plane UI catalog (es)
app-title = plano de control quantlinks
skip-content = Saltar al contenido principal
nav-label = Navegaci\xF3n principal
nav-overview = Resumen
nav-connect = Conexi\xF3n
nav-peers-requests = Pares y solicitudes
nav-transfers = Transferencias
nav-sites = Sitios
nav-media = Medios
nav-plugins = Complementos
nav-network = Red
nav-policy = Pol\xEDtica
nav-resilience = Resiliencia
nav-diagnostics = Diagn\xF3stico
nav-settings = Ajustes
nav-docs = Documentaci\xF3n
locale-label = Idioma
locale-en = English
locale-fr = Fran\xE7ais
locale-zh-CN = \u7B80\u4F53\u4E2D\u6587
locale-ar = \u0627\u0644\u0639\u0631\u0628\u064A\u0629
locale-es = Espa\xF1ol
locale-pseudo = Pseudolocale
locale-changed = Idioma cambiado.
help-link-aria = Abrir ayuda para { $control }
loading = Cargando datos del plano de control\u2026
refresh = Actualizar
refreshed = Estado actualizado.
confirm-required = Se requiere confirmaci\xF3n antes de esta acci\xF3n.
yes = S\xED
no = No
compliant = conforme
non-compliant = no conforme
contact-window-active = activa
contact-window-closed = cerrada
footer-renderer-boundary = El renderizador es un cliente sin privilegios: no guarda claves y todas las llamadas usan la interfaz local net-api.
footer-build = Compilaci\xF3n { $version } \xB7 documentaci\xF3n integrada versionada
connection-status-aria = Estado de conexi\xF3n: { $state }
connection-direct = Directa
connection-relay = Retransmisi\xF3n
connection-degraded = Degradada
connection-blocked = Bloqueada
overview-title = Resumen
overview-intro = Rol del nodo, preajuste activo, estado del conjunto y telemetr\xEDa de rutas en vivo desde la API de administraci\xF3n local.
overview-status-card = Estado del nodo
overview-role = Rol
overview-preset = Preajuste activo
overview-generation = Generaci\xF3n de configuraci\xF3n
overview-envelope = Entorno
overview-connection = Conexi\xF3n
overview-peers = Pares
active-peers = { $count ->
    [one] { $count } par activo
   *[other] { $count } pares activos
}
overview-queue = Profundidad de cola
overview-airtime = Uso de tiempo de aire
overview-suite = Conjunto
overview-contact-window = Ventana de contacto
overview-duty-cycle = Estado del ciclo de trabajo: { $state }.
overview-paths = Rendimiento y RTT por ruta
overview-paths-caption = Rutas de pares activas
overview-no-paths = A\xFAn no se han observado eventos de ruta de par.
overview-peer = Par
overview-path = Ruta
overview-kind = Tipo
overview-rtt = RTT
overview-throughput = Rendimiento
connect-title = Conexi\xF3n
connect-description = Elige un preajuste de intenci\xF3n. Cada preajuste explica qu\xE9 protege y qu\xE9 expone antes de planificar la configuraci\xF3n.
connect-preset-label = Preajuste
connect-presets-card = Preajustes de intenci\xF3n
connect-preset-fast-transfer = Transferencia r\xE1pida
connect-preset-private-browse = Navegaci\xF3n privada
connect-preset-anonymous = An\xF3nimo
connect-preset-lan-mesh = Malla local
connect-preset-field = Campo
connect-preset-deep-space = Espacio profundo
connect-protection-fast-transfer = Maximiza el rendimiento con QUIC directo y multirruta mientras revela las direcciones de los pares directos.
connect-protection-private-browse = A\xEDsla el tr\xE1fico superpuesto del DNS p\xFAblico y lo enruta por pares de confianza.
connect-protection-anonymous = Enruta por guardas superpuestos para reducir la correlaci\xF3n por observadores; el rendimiento es intencionalmente menor.
connect-protection-lan-mesh = Mantiene el tr\xE1fico en el segmento de malla local para dispositivos cercanos sin descubrimiento p\xFAblico.
connect-protection-field = Selecciona el plano de parcelas E0 y el comportamiento de retransmisi\xF3n restringido; los medios en vivo y la VPN TUN no est\xE1n disponibles.
connect-protection-deep-space = Selecciona ventanas de contacto as\xEDncronas y entrega de espacio profundo; no se ofrece medios bidireccionales.
connect-select-preset = Seleccionar preajuste { $preset }
connect-preset-changed = Vista previa del preajuste establecida en { $preset }.
connect-preset-applied = Preajuste aplicado: { $preset }.
peers-title = Pares y solicitudes
peers-intro = Las delegaciones de capacidades pendientes aparecen como vistas previas del efecto con procedencia y revocaci\xF3n acotada.
peers-summary-card = Resumen de pares
requests-title = Bandeja de delegaciones pendientes
requests-intro = Revisa el efecto, la cadena de procedencia y el alcance antes de conceder autoridad. Revisar una solicitud nunca revela un token sin procesar.
requests-empty = No hay solicitudes de delegaci\xF3n pendientes.
delegation-count = { $count ->
    [one] { $count } delegaci\xF3n pendiente
   *[other] { $count } delegaciones pendientes
}
delegation-card-label = Solicitud de delegaci\xF3n de { $requester }
granted-by = { $name } { $gender ->
    [masculine] (\xE9l)
    [feminine] (ella)
   *[other] (elle)
}
delegation-effect-preview = Vista previa del efecto
delegation-effect-read-files = Puede leer { $resource } hasta { $expires }.
delegation-effect-send-media = Puede enviar y recibir { $resource } hasta { $expires }.
delegation-effect-write-site = Puede publicar actualizaciones en { $resource } hasta { $expires }.
expires-relative = Expira { $relative }.
delegation-provenance = Cadena de procedencia
provenance-root = Sesi\xF3n ra\xEDz: { $signer }
provenance-device = Delegaci\xF3n de dispositivo: { $signer }
provenance-plugin = Solicitud de complemento: { $signer }
delegation-scopes = Capacidades acotadas
delegation-no-raw = Los tokens sin procesar y el material de clave nunca se muestran aqu\xED.
request-developer-disclosure = Divulgaci\xF3n para desarrolladores (codificaciones y CID)
request-encoding = Codificaci\xF3n
request-cid = CID
request-byte-range = Rango de bytes
delegation-revoke = Revocar esta delegaci\xF3n
delegation-revoked-status = Delegaci\xF3n revocada; el uso futuro se bloquea de inmediato.
delegation-revoke-failed = El demonio no revoc\xF3 esta delegaci\xF3n.
delegation-revoked-count = { $count ->
    [one] { $count } delegaci\xF3n revocada en esta sesi\xF3n.
   *[other] { $count } delegaciones revocadas en esta sesi\xF3n.
}
transfers-title = Transferencias
workloads-caption = Cargas de trabajo supervisadas
workloads-empty = No hay cargas de trabajo de este tipo.
workload-id = Identificador
workload-kind = Tipo
workload-state = Estado
workload-cause = Causa terminal
workload-restarts = Reinicios
sites-title = Sitios
sites-config-card = Procedencia de configuraci\xF3n de sitios
media-title = Medios
media-sessions-card = Sesiones de medios
media-sessions-caption = Sesiones de medios observadas
media-session = Sesi\xF3n
media-kind = Tipo
media-state = Estado
media-bitrate = Tasa de bits (bps)
plugins-title = Complementos
plugins-accounting-card = Alcance del token y contabilidad de recursos de complementos
plugins-accounting-intro = Cada complemento se ejecuta con un token acotado y contabilidad expl\xEDcita de combustible, memoria y disco.
plugins-accounting-caption = Contabilidad de complementos
plugin-token-scope = Alcance del token
plugin-memory = Memoria
plugin-disk = Disco
plugin-fuel = { $fuel } combustible
plugin-scope-read = solo lectura
plugin-accounting-unavailable = La contabilidad del complemento no est\xE1 disponible.
network-title = Red
network-config-card = Claves efectivas de red, enrutamiento, resolutor y VPN
network-config-caption = Configuraci\xF3n de red con procedencia
network-kill-switch-card = Interruptor de seguridad
network-kill-switch = Interruptor de seguridad
network-kill-switch-explainer = El interruptor est\xE1 vinculado a la vitalidad del t\xFAnel y repara el estado del cortafuegos al reconectar.
network-kill-switch-on = Interruptor activado en esta propuesta.
network-kill-switch-off = Interruptor desactivado en esta propuesta.
network-emergency-card = Parada de emergencia
network-emergency-stop = Parada de emergencia
network-emergency-confirm = Confirmo que la parada de emergencia puede desmontar t\xFAneles y restaurar la red del host.
network-emergency-complete = Parada de emergencia completada.
network-emergency-incomplete = La parada de emergencia termin\xF3 con pasos incompletos.
network-plan-card = Planificar y aplicar configuraci\xF3n
network-plan-diff = Parche TOML deseado
network-plan-button = Planificar configuraci\xF3n
network-plan-ready = Plan de configuraci\xF3n listo para revisi\xF3n.
network-plan-missing = Planifica un cambio de configuraci\xF3n antes de aplicarlo.
network-plan-generations = Generaci\xF3n
network-plan-airtime = Tiempo de aire previsto
network-airtime-ms = { $value } ms
network-plan-torn-sessions = Sesiones cerradas
network-plan-torn-tunnels = T\xFAneles cerrados
network-plan-envelopes = Entornos afectados
network-plan-suite = Implicaciones del conjunto
network-plan-contact = Implicaciones del plan de contacto
network-plan-changes = Cambios tipados de configuraci\xF3n
network-plan-class = Clase
network-plan-kind = Tipo
network-plan-old = Valor anterior
network-plan-new = Valor nuevo
network-confirm-apply = Revis\xE9 el plan y confirmo su aplicaci\xF3n.
network-apply-button = Aplicar configuraci\xF3n
network-applied = Configuraci\xF3n aplicada en la generaci\xF3n { $generation }.
operation-latest-card = \xDAltima operaci\xF3n
operation-id = Operaci\xF3n
operation-kind = Tipo
operation-state = Estado
operation-progress = Progreso
policy-title = Pol\xEDtica
policy-intro = Procedencia del paquete de pol\xEDtica efectivo y estado del conjunto criptogr\xE1fico.
policy-suite-card = Estado del conjunto
crypto-suite-id = ID del conjunto
crypto-suite-state = Estado del conjunto
policy-provenance = Procedencia de la pol\xEDtica
policy-config-card = Entradas de configuraci\xF3n de pol\xEDtica
policy-config-caption = Claves de pol\xEDtica con procedencia
resilience-title = Resiliencia
resilience-intro = Modo de entrega, plan de contacto y estimaciones de entrega en enlaces restringidos.
resilience-config-card = Configuraci\xF3n de resiliencia y plan de contacto
resilience-config-caption = Claves de resiliencia con procedencia
resilience-estimates-card = Estimaciones de entrega
resilience-delivery-caption = Estimaciones de entrega de transferencias
resilience-eta = Entrega prevista
resilience-no-estimates = No hay estimaciones de transferencia disponibles.
resilience-contact-card = Estado del plan de contacto
resilience-contact-window = Ventana de contacto
diagnostics-title = Diagn\xF3stico
diagnostics-intro = Inspecciona eventos qlog, verifica el presupuesto de enlace, ejecuta la prueba de fuga, revisa un paquete de soporte redactado y usa la reparaci\xF3n doctor.
diagnostics-qlog = Visor qlog
diagnostics-qlog-caption = Cola de registro acotada
diagnostics-sequence = Secuencia
diagnostics-time = Hora
diagnostics-level = Nivel
diagnostics-message = Mensaje
diagnostics-link-budget = Presupuesto de enlace
diagnostics-link-budget-caption = Presupuesto de enlace y claves de resiliencia
diagnostics-airtime = Tiempo de aire
diagnostics-duty-cycle = Ciclo de trabajo
diagnostics-leak-test = Prueba de fuga del resolutor
diagnostics-run-leak-test = Ejecutar prueba de fuga
diagnostics-leak-not-run = La prueba de fuga no se ha ejecutado en esta sesi\xF3n.
diagnostics-leak-clean = Prueba de fuga superada: el tr\xE1fico del resolutor est\xE1 contenido.
diagnostics-leak-leaking = La prueba de fuga fall\xF3: uno o m\xE1s controles de contenci\xF3n no se superaron.
diagnostics-support-bundle = Revisi\xF3n del paquete de soporte
diagnostics-redacted = Redactado de forma predeterminada: material de clave, tokens, cargas \xFAtiles en claro y direcciones de pares.
diagnostics-review-bundle = Revis\xE9 el paquete de soporte redactado antes de exportarlo.
diagnostics-export-bundle = Exportar paquete de soporte
diagnostics-bundle-exported = Paquete de soporte exportado a { $path }.
diagnostics-bundle-export-blocked = Revise el paquete de soporte redactado antes de exportarlo.
diagnostics-doctor = Doctor
diagnostics-doctor-inspect = Inspeccionar estado de red
diagnostics-doctor-repair = Reparar estado de red
diagnostics-confirm-repair = Confirmo que la reparaci\xF3n doctor puede modificar el estado de red del host.
diagnostics-doctor-ready = Resultado de doctor actualizado.
diagnostics-doctor-not-run = Doctor no se ha ejecutado en esta sesi\xF3n.
diagnostics-healthy = Saludable
diagnostics-restored = Restaurado desde el diario
diagnostics-restored-generation = Generaci\xF3n restaurada
diagnostics-orphan-routes = Rutas hu\xE9rfanas eliminadas
settings-title = Ajustes
settings-intro = Ajustes generados por esquema con la cadena de procedencia completa desde los valores compilados hasta las sustituciones de sesi\xF3n.
settings-schema-form = Formulario de ajustes generado por esquema
settings-save-preview = Preparar vista previa de ajustes
settings-saved-preview = Vista previa de ajustes preparada; usa Planificar/Aplicar en Red para aplicar cambios.
settings-save = Guardar ajustes
settings-saved = Ajustes guardados.
settings-provenance = Cadena de procedencia
settings-provenance-caption = Procedencia del valor
settings-value = Valor efectivo
settings-key = Clave
settings-all-provenance = Procedencia de todas las claves efectivas
settings-all-caption = Explicaci\xF3n completa de configuraci\xF3n
settings-no-provenance = No hay un valor efectivo disponible para esta clave.
docs-title = Documentaci\xF3n
docs-version = Documentaci\xF3n fijada para la compilaci\xF3n { $version }.
docs-toc-label = Secciones de documentaci\xF3n
docs-intro = Documentaci\xF3n integrada y versionada en anclas fijadas a la compilaci\xF3n.
docs-pinned-anchor = Mostrando ancla fijada: { $anchor }
diagnostics-update = Actualizaci\xF3n de versi\xF3n firmada
diagnostics-update-intro = Verifique un manifiesto de versi\xF3n firmado y aplique su artefacto mediante las ranuras A/B del daemon. La planificaci\xF3n comprueba firmas, canal, contador anti-retroceso y res\xFAmenes antes de modificar ninguna ranura.
diagnostics-update-manifest = JSON del manifiesto firmado
diagnostics-update-manifest-required = Introduzca el JSON del manifiesto de versi\xF3n firmado antes de planificar.
diagnostics-update-artifact = Ruta del artefacto en el host del daemon
diagnostics-update-artifact-required = Introduzca la ruta local del artefacto en el host del daemon antes de aplicar.
diagnostics-update-plan-button = Planificar actualizaci\xF3n
diagnostics-update-plan-missing = Planifique una actualizaci\xF3n de versi\xF3n firmada antes de aplicarla.
diagnostics-update-plan-stale = El manifiesto cambi\xF3 despu\xE9s de planificar; vuelva a planificar la actualizaci\xF3n.
diagnostics-update-plan-ready = Plan de actualizaci\xF3n listo para { $release }.
diagnostics-update-plan-result = Plan de actualizaci\xF3n verificado
diagnostics-update-result = Resultado de la actualizaci\xF3n
diagnostics-update-release = Versi\xF3n
diagnostics-update-channel = Canal
diagnostics-update-action = Acci\xF3n
diagnostics-update-stored-counter = Contador almacenado
diagnostics-update-proposed-counter = Contador propuesto
diagnostics-update-health-check = Se requiere comprobaci\xF3n de estado
diagnostics-update-current-release = Versi\xF3n actual
diagnostics-update-none = Ninguno
diagnostics-update-diff = Diferencias del plan
diagnostics-update-field = Campo
diagnostics-update-previous = Anterior
diagnostics-update-next = Propuesto
diagnostics-update-confirm = He revisado el plan y confirmo la activaci\xF3n o reversi\xF3n de la ranura.
diagnostics-update-apply-button = Aplicar actualizaci\xF3n
diagnostics-update-applied = Actualizaci\xF3n activada en la ranura { $slot } como { $release }, contador { $counter }.
diagnostics-update-rolled-back = Actualizaci\xF3n revertida; la ranura { $slot } fall\xF3 las comprobaciones de estado. Causa: { $cause }.
diagnostics-update-activated = Activado
diagnostics-update-slot = Ranura
diagnostics-update-release-id = ID de versi\xF3n
diagnostics-update-counter = Contador
diagnostics-update-previous-release = Versi\xF3n anterior
diagnostics-update-cause = Causa
diagnostics-update-unknown-cause = causa desconocida
diagnostics-system = Diagn\xF3stico del servicio
diagnostics-service = Servicio activo
diagnostics-process = Proceso
diagnostics-state-dir = Directorio de estado
diagnostics-session-file = Archivo de sesi\xF3n
diagnostics-workloads-count = Cargas de trabajo
diagnostics-subscribers = Suscriptores de eventos
diagnostics-telemetry = Modo de telemetr\xEDa
diagnostics-qlog-counters = Retenci\xF3n de qlog
diagnostics-subsystems = Subsistemas
diagnostics-subsystem = Subsistema
diagnostics-status = Estado
diagnostics-detail = Detalle
diagnostics-metrics = M\xE9tricas
diagnostics-metrics-caption = M\xE9tricas recopiladas del servicio, runtime, actualizaciones y sistema
diagnostics-metric = M\xE9trica
diagnostics-labels = Etiquetas
diagnostics-sources = Aplicaciones y fuentes
diagnostics-sources-intro = Vista agregada del shell de escritorio, daemon, servicios de rol y sondas opcionales.
diagnostics-shell = Shell de escritorio
diagnostics-probes = Sondas de servicio
diagnostics-probes-count = Sondas configuradas
diagnostics-no-probes = No hay sondas de servicio externas configuradas.
diagnostics-probe = Servicio
diagnostics-update-source = Fuente de actualizaci\xF3n configurada
diagnostics-update-manifest-url = URL del manifiesto firmado
diagnostics-update-artifact-url = URL del artefacto en el host del daemon
diagnostics-update-source-exclusive = Use el JSON del manifiesto firmado o una URL de manifiesto, no ambos.
diagnostics-update-artifact-exclusive = Use una ruta de artefacto o una URL de artefacto, no ambas.
diagnostics-support-prepare = Preparar paquete redactado
diagnostics-support-preview = Vista previa del paquete redactado
diagnostics-support-digest = Resumen (SHA-384)
diagnostics-support-artifacts = Artefactos
diagnostics-support-redactions = Redacciones
diagnostics-support-ready = Listo para aprobaci\xF3n
diagnostics-support-reviewer = Revisor
diagnostics-support-reviewer-required = Introduzca el identificador del revisor antes de escribir el paquete.
diagnostics-support-write = Escribir paquete aprobado
diagnostics-support-written = Paquete aprobado escrito
diagnostics-support-output = Directorio de salida
diagnostics-support-manifest = Ruta del manifiesto
diagnostics-support-preview-ready = Vista previa del paquete de soporte preparada para revisi\xF3n.
diagnostics-support-preview-required = Prepare un paquete de soporte redactado antes de escribirlo.
diagnostics-support-written-ready = Paquete de soporte aprobado escrito en el directorio de estado.
settings-kind = Tipo
settings-default = Predeterminado
settings-no-changes = Cambie al menos una configuraci\xF3n antes de prepararla.
settings-invalid-value = Valor no v\xE1lido para { $key }.
settings-staged = Valor preparado: { $value }
transfer-id = ID de transferencia
transfer-state = Estado
transfer-progress = Progreso
diagnostics-none = No hay entradas disponibles.
plugin-fuel-header = Combustible
plan-stale = Las entradas cambiaron durante la planificaci\xF3n; vuelva a planificar.
radio-card = M\xF3dem de radio externo
radio-card-caption = Subsistema y configuraci\xF3n de radio

messages-card = Mensajes
messages-intro = Env\xEDe autom\xE1ticamente seg\xFAn el sobre. Los enlaces E0 restringidos encolan paquetes de almacenamiento y reenv\xEDo, los enlaces de banda ancha usan flujos directos y los repetidores convierten entre ambos.
messages-local-id = Identidad local
messages-store-location = Ubicaci\xF3n de almacenamiento y reenv\xEDo
messages-store-usage = Uso de almacenamiento y reenv\xEDo
messages-destination-label = Destino
messages-body-label = Mensaje
messages-expiry = Vencimiento de almacenamiento y reenv\xEDo
messages-expiry-label = Anular vencimiento (segundos, 0 = predeterminado)
messages-send = Enviar mensaje
messages-required = Introduzca un destino y el cuerpo del mensaje antes de enviar.
messages-sent = Mensaje { $id } en cola mediante { $envelope }.
messages-empty = A\xFAn no hay mensajes.
messages-caption = Mensajes entrantes, salientes y retransmitidos
messages-direction = Direcci\xF3n
messages-source = Origen
messages-destination = Destino
messages-envelope = Sobre
messages-status = Estado
messages-body = Cuerpo

diagnostics-fastpath-sessions = T\xFAneles r\xE1pidos
diagnostics-fastpath-caption = Sesiones QUIC autenticadas
diagnostics-fastpath-session = Sesi\xF3n
diagnostics-fastpath-path = Ruta
diagnostics-fastpath-remote = Remoto
diagnostics-fastpath-tun = TUN
diagnostics-fastpath-datagrams = Datagramas hacia/desde QUIC

diagnostics-mesh-paths = Rutas de malla
diagnostics-mesh-paths-caption = Rutas de siguiente salto aprendidas
diagnostics-mesh-destination = Destino
diagnostics-mesh-next-hop = Siguiente salto
diagnostics-mesh-interface = Interfaz
diagnostics-mesh-hops = Saltos
diagnostics-mesh-expires = Caduca (ms)

diagnostics-resource-transfers = Transferencias de recursos
diagnostics-resource-transfers-caption = Progreso de recursos restringidos
diagnostics-resource-id = Recurso
diagnostics-resource-direction = Direcci\xF3n
diagnostics-resource-state = Estado
diagnostics-resource-progress = Bloques
diagnostics-resource-bytes = Bytes

diagnostics-telemetry-consent = Consentimiento de telemetr\xEDa
diagnostics-telemetry-active = Activo
diagnostics-telemetry-private = Exportaci\xF3n privada
diagnostics-telemetry-public = Publicaci\xF3n p\xFAblica
diagnostics-telemetry-fields = Campos p\xFAblicos
diagnostics-telemetry-expires = Caduca (ms)
diagnostics-telemetry-digest = Resumen del alcance
diagnostics-telemetry-enable-private = Activar exportaci\xF3n privada
diagnostics-telemetry-enable-public = Activar publicaci\xF3n p\xFAblica
diagnostics-telemetry-fields-input = Campos p\xFAblicos (separados por comas)
diagnostics-telemetry-expires-at = Caducidad del consentimiento (ms)
diagnostics-telemetry-authorization-expires = Caducidad de la autorizaci\xF3n (ms)
diagnostics-telemetry-step-up = Verificaci\xF3n reforzada del propietario confirmada
diagnostics-telemetry-grant = Conceder consentimiento
diagnostics-telemetry-revoke = Revocar consentimiento
diagnostics-telemetry-granted = Consentimiento de telemetr\xEDa concedido
diagnostics-telemetry-revoked = Consentimiento de telemetr\xEDa revocado
diagnostics-telemetry-step-up-required = Se requiere la verificaci\xF3n reforzada del propietario

diagnostics-support-inbox = Bandeja de soporte
diagnostics-support-inbox-id = ID de bandeja
diagnostics-support-pending = Paquetes pendientes
diagnostics-support-invites = Invitaciones activas
diagnostics-support-readers = Lectores autorizados

diagnostics-support-recipient = ID del lector destinatario
diagnostics-support-code = C\xF3digo de verificaci\xF3n
diagnostics-support-ttl-hours = Vida \xFAtil (horas)
diagnostics-support-invite-create = Crear invitaci\xF3n
diagnostics-support-invite-created = Invitaci\xF3n creada
diagnostics-support-reader-id = ID del lector
diagnostics-support-reader-scopes = \xC1mbitos (separados por comas)
diagnostics-support-reader-authorize = Autorizar lector
diagnostics-support-reader-authorized = Lector autorizado
diagnostics-support-reader-revoke = Revocar lector
diagnostics-support-reader-revoked = Lector revocado
diagnostics-telemetry-ingest = Ingesta de telemetr\xEDa
diagnostics-telemetry-ingest-running = En ejecuci\xF3n
diagnostics-telemetry-ingest-listen = Escucha
diagnostics-telemetry-ingest-window = Ventana (ms)
diagnostics-telemetry-ingest-threshold = Umbral
diagnostics-telemetry-ingest-requests = Solicitudes
diagnostics-telemetry-ingest-accepted = Aceptadas
diagnostics-telemetry-ingest-rejected = Rechazadas

diagnostics-support-bundle-id = ID del paquete
diagnostics-support-bundle-list = Listar paquetes
diagnostics-support-bundle-read = Leer paquete
diagnostics-support-bundle-read-state = Le\xEDdo
diagnostics-support-bundle-sender = Remitente
diagnostics-support-bundle-size = Tama\xF1o
diagnostics-support-bundle-envelope = Sobre del agente
diagnostics-support-bundle-digest = Resumen
diagnostics-support-bundle-untrusted = Contenido no confiable
diagnostics-support-bundle-tools = Llamadas a herramientas permitidas
diagnostics-support-bundle-respond = Respuesta permitida
diagnostics-support-bundle-notice = Aviso

setup-title = Configura este nodo
setup-progress = { $completed } de { $total } primeros pasos completados.
setup-done = Hecho
setup-todo = Pendiente
setup-step-role = Confirma tu rol y predefinici\xF3n
setup-step-check = Ejecutar una comprobaci\xF3n de conexi\xF3n
setup-step-contact = A\xF1adir un contacto de confianza
setup-step-message = Enviar tu primer mensaje
setup-open-connect = Abrir Conectar
setup-open-people = Abrir Personas
setup-open-messages = Abrir mensajes
setup-run-check = Comprobar ahora
setup-dismiss = Ocultar gu\xEDa de configuraci\xF3n
setup-dismissed = Gu\xEDa de configuraci\xF3n oculta.
setup-show = Mostrar gu\xEDa de configuraci\xF3n
setup-shown = Gu\xEDa de configuraci\xF3n mostrada.

connection-check-title = Comprobar conexi\xF3n
connection-check-run = Comprobar conexi\xF3n
connection-check-intro = Ejecuta comprobaciones de solo lectura sobre los diagn\xF3sticos actuales del demonio. Nada se cambia ni repara autom\xE1ticamente.
connection-check-done = Comprobaci\xF3n de conexi\xF3n completada: { $actions } elementos requieren acci\xF3n, { $notices } notas.
connection-check-summary-ok = Todo lo comprobado parece listo.
connection-check-summary-notices = No se encontraron problemas bloqueantes, pero revisa { $notices } notas.
connection-check-summary-actions = { $actions } elementos requieren atenci\xF3n. Abre la superficie correspondiente abajo.
check-open-surface = Abrir
check-status-failed = No se pudo leer el estado del nodo. Abre Diagn\xF3sticos y revisa los registros del demonio.
check-suite-ok = La suite criptogr\xE1fica { $suite } est\xE1 { $state }.
check-suite-action = La suite criptogr\xE1fica { $suite } est\xE1 { $state }; revisa el estado de la suite antes de confiar en el nodo.
check-duty-cycle-ok = El ciclo de trabajo radiof\xF3nico cumple ({ $utilization } % utilizado).
check-duty-cycle-action = El ciclo de trabajo radiof\xF3nico no cumple ({ $utilization } % utilizado). Revisa la pol\xEDtica y los ajustes de radio.
check-doctor-ok = Doctor informa un estado de demonio saludable.
check-doctor-action = Doctor encontr\xF3 problemas que pueden requerir inspecci\xF3n o reparaci\xF3n.
check-doctor-unavailable = La salida de Doctor no est\xE1 disponible. Abre Diagn\xF3sticos para inspeccionarla directamente.
check-leak-ok = La prueba de fuga super\xF3 las { $total } comprobaciones.
check-leak-action = La prueba de fuga fall\xF3: { $failed }. Revisa DNS, rutas y el kill switch.
check-leak-unavailable = La salida de la prueba de fuga no est\xE1 disponible. Ejec\xFAtala en Diagn\xF3sticos.
check-peers-empty = A\xFAn no hay pares activos. Comparte tu enlace de contacto o a\xF1ade un par para conectar.
check-path-empty = Existen { $count } pares activos, pero a\xFAn no se ha observado ninguna ruta activa.
check-peers-ok = { $count } pares activos con { $paths } rutas activas.
check-telemetry-on = El uso compartido de telemetr\xEDa est\xE1 activado. Rev\xEDsalo y rev\xF3calo si no pretend\xEDas compartir.
check-telemetry-off = La telemetr\xEDa est\xE1 desactivada y no hay uso compartido activo.
check-routing = Perfil de enrutamiento actual: { $profile }.

privacy-summary-title = Resumen de privacidad y uso compartido
privacy-summary-intro = Vista de solo lectura de los ajustes m\xE1s propensos a exponer datos. Usa los enlaces para revisarlos o cambiarlos.
privacy-telemetry = Telemetr\xEDa
privacy-kill-switch = Kill switch de VPN
privacy-routing = Perfil de enrutamiento
privacy-dht = Descubrimiento DHT
privacy-resolver = Resolvedor
privacy-support = Uso compartido de soporte
privacy-on = Activado
privacy-off = Desactivado
privacy-unknown = No informado
privacy-support-value = { $pending } paquetes pendientes, { $readers } lectores autorizados
privacy-open-diagnostics = Revisar en Diagn\xF3sticos
privacy-open-network = Revisar en Red
privacy-open-connect = Revisar en Conectar

people-title = Personas
people-intro = Guarda nombres amistosos para los pares con quienes hablas y compara un n\xFAmero de seguridad fuera de banda antes de marcar un contacto como verificado. Contactos y verificaci\xF3n son ayudas locales y nunca conceden capacidades autom\xE1ticamente.
people-your-link = Tu enlace de contacto
contact-link-copy = Copiar enlace
contact-link-copied = Enlace de contacto copiado.
contact-link-copy-unavailable = El portapapeles no est\xE1 disponible en este contexto.
people-link-explainer = Un enlace de contacto solo comparte tu identificador de extremo y nombre visible. Cualquiera puede crear un enlace con cualquier nombre, as\xED que compara el n\xFAmero de seguridad tras conectar.
people-link-unavailable = Tu identificador local de extremo a\xFAn no est\xE1 disponible. Env\xEDa o recibe un mensaje primero y vuelve aqu\xED para tu enlace de contacto.
contact-add-link-label = Enlace de contacto o identificador de par
contact-add-link-placeholder = Pega p2p://contact?... o un identificador de par
contact-add-petname-label = Nombre amistoso (opcional)
contact-add-petname-placeholder = p. ej. port\xE1til de Mira
contact-add-button = A\xF1adir contacto
contact-added = Contacto a\xF1adido. Verifica el n\xFAmero de seguridad antes de marcarlo como verificado.
contact-updated = Contacto actualizado.
contact-limit = L\xEDmite de contactos alcanzado (4096).
contacts-empty = A\xFAn no hay contactos. A\xF1ade a alguien con su enlace de contacto o identificador de par.
contact-card-label = Contacto { $name }
contact-verified = Verificado
contact-unverified = No verificado
contact-blocked = Bloqueado localmente \u2014 el env\xEDo a este par se rechaza en esta interfaz y sus mensajes se ocultar\xE1n aqu\xED. Esto no es un bloqueo a nivel de red.
contact-claimed-name = Nombre declarado: { $name } (no verificado).
contact-message = Mensaje { $name }
contact-message-action = Mensaje
contact-message-ready = Listo para enviar mensaje a { $name }.
contact-verify-action = Verificar { $name }
contact-unverify-action = Quitar verificaci\xF3n de { $name }
contact-verify = Marcar verificado
contact-unverify = Marcar no verificado
contact-block-action = Bloquear { $name }
contact-unblock-action = Desbloquear { $name }
contact-block = Bloquear
contact-unblock = Desbloquear
contact-remove-action = Eliminar { $name }
contact-remove = Eliminar
contact-marked-verified = Contacto marcado como verificado localmente.
contact-marked-unverified = Contacto marcado como no verificado.
contact-blocked-notice = Contacto bloqueado localmente.
contact-unblocked-notice = Contacto desbloqueado.
contact-removed = Contacto eliminado.
contact-blocked-send = Este contacto est\xE1 bloqueado localmente. Desbloqu\xE9alo antes de enviar un mensaje.
safety-calculating = Calculando n\xFAmero de seguridad\u2026
safety-unavailable = N\xFAmero de seguridad no disponible en este contexto.
safety-local-missing = A\xF1ade un identificador local antes de comparar.
safety-number-label = N\xFAmero de seguridad
safety-number-explainer = Compara este n\xFAmero con la otra persona por un canal de confianza separado. Marcar como verificado es solo un recordatorio local; no cambia claves ni concede autoridad.
contact-label = Contacto { $name }

profiles-title = Perfiles de conexi\xF3n guardados
profiles-intro = Guarda parches TOML con nombre para configuraciones que reutilizas. Cargar un perfil solo rellena el borrador de Red; a\xFAn debes planificar, revisar, confirmar y aplicar.
profiles-empty = A\xFAn no hay perfiles guardados. Configura un borrador abajo y gu\xE1rdalo con un nombre.
profile-card-label = Perfil guardado { $name }
profile-show-patch = Mostrar parche TOML
profile-load-action = Cargar { $name } en el borrador
profile-load = Cargar en borrador
profile-delete-action = Eliminar perfil { $name }
profile-delete = Eliminar
profile-loaded = Perfil { $name } cargado en el borrador de Red. Planifica la configuraci\xF3n para revisarlo antes de aplicar.
profile-deleted = Perfil { $name } eliminado.
profile-name-label = Nombre del perfil
profile-name-placeholder = p. ej. Viaje privado
profile-description-label = Descripci\xF3n (opcional)
profile-save = Guardar borrador actual como perfil
profile-saved = Perfil { $name } guardado.
profile-updated = Perfil { $name } actualizado.
profile-limit = L\xEDmite de perfiles alcanzado (32).

privacy-offline-pause = Pausa sin conexi\xF3n
pause-title = Pausa sin conexi\xF3n
pause-intro = Pausar detiene el transporte de tramas en vivo y borra las sesiones activas de fast-path y mesh-link mientras la administraci\xF3n local sigue disponible. La raz\xF3n de pausa se persiste para que un fallo o reinicio no reanude el tr\xE1fico silenciosamente.
pause-status-paused = En pausa: { $reason }
pause-status-online = En l\xEDnea
pause-reason-label = Raz\xF3n de pausa
pause-reason-placeholder = p. ej. mantenimiento
pause-reason-required = Introduce una raz\xF3n breve antes de pausar.
pause-action = Pausar red
pause-resume-action = Reanudar red
pause-notice-paused = Red pausada. La administraci\xF3n local sigue disponible.
pause-notice-resumed = Red reanudada.

plugins-permissions-card = Instalaci\xF3n de plugins y permisos
plugins-permissions-intro = Los plugins son componentes WASI 0.3 denegados por defecto. La instalaci\xF3n requiere un manifiesto firmado, un token atenuado coincidente y un rol/envoltura que permita la superficie de plugins. Esta p\xE1gina nunca concede permisos por s\xED misma.
plugins-install-guidance = Coloca el manifiesto firmado y el componente wasm en el host del demonio, revisa los recursos del manifiesto, activa luego [plugins] en la configuraci\xF3n y carga el componente con su token vinculado.
plugins-permissions-status = Host de plugins
plugins-permissions-enabled = Activado
plugins-permissions-disabled = Desactivado
plugins-permissions-unreported = No informado
plugins-permissions-worlds = Mundos de componente: servicio HTTP, middleware HTTP, chat y almacenamiento blob.
plugins-permissions-limits = L\xEDmites de recursos configurados
plugins-permissions-open-settings = Revisar ajustes de plugins

workspace-extras-card = Uso compartido y carpetas de sincronizaci\xF3n
workspace-extras-intro = Conserva descriptores locales para enlaces de uso compartido de archivos/sitios e invitaciones de carpetas de sincronizaci\xF3n. Estos registros son metadatos locales del plano de control; compartir a\xFAn requiere un destino disponible y un par autorizado.
share-links-title = Enlaces para compartir archivos y sitios
share-kind-label = Tipo de destino
share-kind-file = Archivo
share-kind-site = Sitio
share-target-label = Ruta de archivo o alias de sitio
share-label-label = Etiqueta (opcional)
share-create = Crear enlace de uso compartido
share-created = Enlace de uso compartido creado localmente.
share-deleted = Enlace de uso compartido eliminado.
share-empty = A\xFAn no hay enlaces de uso compartido.
share-link-explainer = Los enlaces de uso compartido son descriptores p2p locales; solo comparte destinos que pretendas hacer disponibles.
share-copy = Copiar enlace
share-copied = Enlace de uso compartido copiado.
sync-folders-title = Carpetas de sincronizaci\xF3n e invitaciones
sync-name-label = Nombre de la carpeta
sync-path-label = Ruta local de la carpeta
sync-policy-label = Pol\xEDtica de conflictos
sync-policy-prompt = Preguntarme
sync-policy-prefer-local = Preferir local
sync-policy-prefer-remote = Preferir remoto
sync-add = A\xF1adir carpeta de sincronizaci\xF3n
sync-created = Carpeta de sincronizaci\xF3n a\xF1adida.
sync-deleted = Carpeta de sincronizaci\xF3n eliminada.
sync-invite-rotated = Invitaci\xF3n de sincronizaci\xF3n rotada.
sync-empty = A\xFAn no hay carpetas de sincronizaci\xF3n.
sync-invite-copy = Copiar invitaci\xF3n
sync-invite-copied = Invitaci\xF3n de sincronizaci\xF3n copiada.
sync-rotate = Rotar invitaci\xF3n
sync-conflicts-title = Cola de conflictos
sync-conflicts-empty = No hay conflictos de sincronizaci\xF3n registrados.
sync-conflict-resolved = Conflicto de sincronizaci\xF3n marcado como resuelto localmente.
sync-resolve = Marcar resuelto
sync-resolved = Resuelto
sync-unresolved = Sin resolver

dns-card = Stub DNS local y listas de bloqueo
dns-intro = El stub UDP local responde NXDOMAIN a dominios bloqueados y reenv\xEDa consultas permitidas al upstream configurado cuando est\xE1 disponible. Las entradas de la lista blanca prevalecen sobre la lista de bloqueo.
dns-status = Estado del stub
dns-enabled = Activado
dns-disabled = Desactivado
dns-listen = Direcci\xF3n de escucha
dns-upstream = Upstream
dns-queries = Consultas
dns-blocked = Bloqueadas
dns-forwarded = Reenviadas
dns-errors = Errores
dns-entries = Entradas de reglas
dns-blocklist-label = Lista de bloqueo
dns-allowlist-label = Lista blanca (prevalece sobre la lista de bloqueo)
dns-update = Guardar reglas DNS
dns-updated = Reglas DNS guardadas.
dns-stub-none = ninguno

plugins-installed-title = Plugins instalados
plugins-installed-empty = A\xFAn no hay plugins instalados.
plugins-installed-id = ID de plugin
plugins-installed-status = Estado
plugins-install-path-manifest = Ruta del manifiesto firmado
plugins-install-path-wasm = Ruta del componente wasm
plugins-install-token-chain = Cadena de delegaci\xF3n (hex, una por l\xEDnea)
plugins-install-confirm = He revisado el manifiesto firmado y la cadena de delegaci\xF3n acotada
plugins-install-button = Instalar e iniciar plugin
plugins-installed-notice = Plugin { $id } instalado e iniciado.
plugins-install-required = Completa la ruta del manifiesto, la ruta del componente y la cadena de tokens, y confirma la revisi\xF3n antes de instalar.

share-preview = Vista previa del contenido
share-preview-notice = El enlace de uso compartido { $id } devolvi\xF3 { $size } bytes (resumen { $digest }).
share-delete = Eliminar enlace de uso compartido
sync-delete = Eliminar carpeta de sincronizaci\xF3n
diagnostics-support-invite-message = Mensaje de invitaci\xF3n firmado (hex)
sync-resolution-local = resuelto localmente
emergency-stop-reason = parada de emergencia del operador
validation-peer-length = El identificador de contacto debe tener entre 1 y 4096 caracteres.
validation-peer-chars = El identificador de contacto no debe contener caracteres de control ni espacios.
validation-contact-name-required = El nombre del contacto es obligatorio.
validation-contact-name-length = El nombre del contacto debe tener como m\xE1ximo 64 caracteres imprimibles.
validation-profile-name = El nombre del perfil debe tener entre 1 y 48 caracteres imprimibles.
validation-profile-description = La descripci\xF3n del perfil debe tener como m\xE1ximo 160 caracteres imprimibles.
validation-profile-toml-empty = El TOML del perfil debe tener contenido.
validation-profile-toml-size = El TOML del perfil es demasiado grande.
validation-profile-toml-control = El TOML del perfil no debe contener caracteres de control.
validation-profile-toml-secrets = Los perfiles no pueden contener secretos.
validation-profile-toml-unsupported = El TOML del perfil contiene una l\xEDnea no admitida.
validation-profile-toml-section = El encabezado de secci\xF3n TOML del perfil no es v\xE1lido.
validation-profile-toml-key = La clave TOML del perfil no es v\xE1lida.
validation-profile-toml-role = Los perfiles no pueden cambiar el rol del nodo ni contener secretos.
validation-profile-toml-line = Una l\xEDnea TOML del perfil es demasiado larga.
validation-contact-link-empty = Pega un enlace de contacto o un identificador de par.
validation-contact-link-malformed = El enlace de contacto est\xE1 mal formado.
validation-contact-link = El enlace no es un enlace de contacto p2p.
`,pseudo:`# Pseudo-locale generated from en.ftl for layout and expansion testing.
# quantlinks control plane UI catalog (en)
app-title = \u27E6\u024B\xFC\xE5\xF1\u0163\u013C\xEF\xF1\u0137\u015F \xE7\xF6\xF1\u0163\u0155\xF6\u013C \u1E55\u013C\xE5\xF1\xEB\u27E7
skip-content = \u27E6\u015E\u0137\xEF\u1E55 \u0163\xF6 \u0271\xE5\xEF\xF1 \xE7\xF6\xF1\u0163\xEB\xF1\u0163\u27E7
nav-label = \u27E6\u1E54\u0155\xEF\u0271\xE5\u0155\xFD \xF1\xE5\u1E7D\xEF\u011D\xE5\u0163\xEF\xF6\xF1\u27E7
nav-overview = \u27E6\xD6\u1E7D\xEB\u0155\u1E7D\xEF\xEB\u0175\u27E7
nav-connect = \u27E6\xC7\xF6\xF1\xF1\xEB\xE7\u0163\u27E7
nav-peers-requests = \u27E6\u1E54\xEB\xEB\u0155\u015F & \u0154\xEB\u024B\xFC\xEB\u015F\u0163\u015F\u27E7
nav-transfers = \u27E6\u0162\u0155\xE5\xF1\u015F\u0192\xEB\u0155\u015F\u27E7
nav-sites = \u27E6\u015E\xEF\u0163\xEB\u015F\u27E7
nav-media = \u27E6\u1E40\xEB\u0111\xEF\xE5\u27E7
nav-plugins = \u27E6\u1E54\u013C\xFC\u011D\xEF\xF1\u015F\u27E7
nav-network = \u27E6\xD1\xEB\u0163\u0175\xF6\u0155\u0137\u27E7
nav-policy = \u27E6\u1E54\xF6\u013C\xEF\xE7\xFD\u27E7
nav-resilience = \u27E6\u0154\xEB\u015F\xEF\u013C\xEF\xEB\xF1\xE7\xEB\u27E7
nav-diagnostics = \u27E6\u0110\xEF\xE5\u011D\xF1\xF6\u015F\u0163\xEF\xE7\u015F\u27E7
nav-settings = \u27E6\u015E\xEB\u0163\u0163\xEF\xF1\u011D\u015F\u27E7
nav-docs = \u27E6\u0110\xF6\xE7\u015F\u27E7
locale-label = \u27E6\u013B\xE5\xF1\u011D\xFC\xE5\u011D\xEB\u27E7
locale-en = \u27E6\xCB\xF1\u011D\u013C\xEF\u015F\u0127\u27E7
locale-fr = \u27E6\u0191\u0155\xE5\xF1\xE7\xE5\xEF\u015F\u27E7
locale-zh-CN = \u27E6\u7B80\u4F53\u4E2D\u6587\u27E7
locale-ar = \u27E6\u0627\u0644\u0639\u0631\u0628\u064A\u0629\u27E7
locale-es = \u27E6\xCB\u015F\u1E55\xE5\xF1\xF6\u013C\u27E7
locale-pseudo = \u27E6\u1E54\u015F\xEB\xFC\u0111\xF6-\u013C\xF6\xE7\xE5\u013C\xEB\u27E7
locale-changed = \u27E6\u013B\xE5\xF1\u011D\xFC\xE5\u011D\xEB \xE7\u0127\xE5\xF1\u011D\xEB\u0111.\u27E7
help-link-aria = \u27E6\xD6\u1E55\xEB\xF1 \u0127\xEB\u013C\u1E55 \u0192\xF6\u0155\u27E7 { $control }
loading = \u27E6\u013B\xF6\xE5\u0111\xEF\xF1\u011D \xE7\xF6\xF1\u0163\u0155\xF6\u013C-\u1E55\u013C\xE5\xF1\xEB \u0111\xE5\u0163\xE5\u2026\u27E7
refresh = \u27E6\u0154\xEB\u0192\u0155\xEB\u015F\u0127\u27E7
refreshed = \u27E6\u015E\u0163\xE5\u0163\xFC\u015F \u0155\xEB\u0192\u0155\xEB\u015F\u0127\xEB\u0111.\u27E7
confirm-required = \u27E6\xC7\xF6\xF1\u0192\xEF\u0155\u0271\xE5\u0163\xEF\xF6\xF1 \xEF\u015F \u0155\xEB\u024B\xFC\xEF\u0155\xEB\u0111 \u0180\xEB\u0192\xF6\u0155\xEB \u0163\u0127\xEF\u015F \xE5\xE7\u0163\xEF\xF6\xF1.\u27E7
yes = \u27E6\xDD\xEB\u015F\u27E7
no = \u27E6\xD1\xF6\u27E7
compliant = \u27E6\xE7\xF6\u0271\u1E55\u013C\xEF\xE5\xF1\u0163\u27E7
non-compliant = \u27E6\xF1\xF6\xF1-\xE7\xF6\u0271\u1E55\u013C\xEF\xE5\xF1\u0163\u27E7
contact-window-active = \u27E6\xE5\xE7\u0163\xEF\u1E7D\xEB\u27E7
contact-window-closed = \u27E6\xE7\u013C\xF6\u015F\xEB\u0111\u27E7
footer-renderer-boundary = \u27E6\u0162\u0127\xEB \u0155\xEB\xF1\u0111\xEB\u0155\xEB\u0155 \xEF\u015F \xE5\xF1 \xFC\xF1\u1E55\u0155\xEF\u1E7D\xEF\u013C\xEB\u011D\xEB\u0111 \xE7\u013C\xEF\xEB\xF1\u0163: \xF1\xF6 \u0137\xEB\xFD\u015F \xE5\u0155\xEB \u0127\xEB\u013C\u0111 \u0127\xEB\u0155\xEB \xE5\xF1\u0111 \xE5\u013C\u013C \xE7\xE5\u013C\u013C\u015F \xFC\u015F\xEB \u0163\u0127\xEB \u013C\xF6\xE7\xE5\u013C \xF1\xEB\u0163-\xE5\u1E55\xEF \u0180\xF6\xFC\xF1\u0111\xE5\u0155\xFD.\u27E7
footer-build = \u27E6\u0181\xFC\xEF\u013C\u0111\u27E7 { $version } \u27E6\xB7 \u1E7D\xEB\u0155\u015F\xEF\xF6\xF1\xEB\u0111 \xEF\xF1-\xE5\u1E55\u1E55 \u0111\xF6\xE7\xFC\u0271\xEB\xF1\u0163\xE5\u0163\xEF\xF6\xF1\u27E7
connection-status-aria = \u27E6\xC7\xF6\xF1\xF1\xEB\xE7\u0163\xEF\xF6\xF1 \u015F\u0163\xE5\u0163\xEB:\u27E7 { $state }
connection-direct = \u27E6\u0110\xEF\u0155\xEB\xE7\u0163\u27E7
connection-relay = \u27E6\u0154\xEB\u013C\xE5\xFD\u27E7
connection-degraded = \u27E6\u0110\xEB\u011D\u0155\xE5\u0111\xEB\u0111\u27E7
connection-blocked = \u27E6\u0181\u013C\xF6\xE7\u0137\xEB\u0111\u27E7
overview-title = \u27E6\xD6\u1E7D\xEB\u0155\u1E7D\xEF\xEB\u0175\u27E7
overview-intro = \u27E6\xD1\xF6\u0111\xEB \u0155\xF6\u013C\xEB, \xE5\xE7\u0163\xEF\u1E7D\xEB \u1E55\u0155\xEB\u015F\xEB\u0163, \u015F\xFC\xEF\u0163\xEB \u015F\u0163\xE5\u0163\xEB, \xE5\xF1\u0111 \u013C\xEF\u1E7D\xEB \u1E55\xE5\u0163\u0127 \u0163\xEB\u013C\xEB\u0271\xEB\u0163\u0155\xFD \u0192\u0155\xF6\u0271 \u0163\u0127\xEB \u013C\xF6\xE7\xE5\u013C \u0271\xE5\xF1\xE5\u011D\xEB\u0271\xEB\xF1\u0163 \xC5\u1E54\xCF.\u27E7
overview-status-card = \u27E6\xD1\xF6\u0111\xEB \u015F\u0163\xE5\u0163\xFC\u015F\u27E7
overview-role = \u27E6\u0154\xF6\u013C\xEB\u27E7
overview-preset = \u27E6\xC5\xE7\u0163\xEF\u1E7D\xEB \u1E55\u0155\xEB\u015F\xEB\u0163\u27E7
overview-generation = \u27E6\xC7\xF6\xF1\u0192\xEF\u011D \u011D\xEB\xF1\xEB\u0155\xE5\u0163\xEF\xF6\xF1\u27E7
overview-envelope = \u27E6\xCB\xF1\u1E7D\xEB\u013C\xF6\u1E55\xEB\u27E7
overview-connection = \u27E6\xC7\xF6\xF1\xF1\xEB\xE7\u0163\xEF\xF6\xF1\u27E7
overview-peers = \u27E6\u1E54\xEB\xEB\u0155\u015F\u27E7
active-peers = { $count ->
    [one] { $count } \u27E6\xE5\xE7\u0163\xEF\u1E7D\xEB \u1E55\xEB\xEB\u0155\u27E7
   *[other] { $count } \u27E6\xE5\xE7\u0163\xEF\u1E7D\xEB \u1E55\xEB\xEB\u0155\u015F\u27E7
}
overview-queue = \u27E6\u024A\xFC\xEB\xFC\xEB \u0111\xEB\u1E55\u0163\u0127\u27E7
overview-airtime = \u27E6\xC5\xEF\u0155\u0163\xEF\u0271\xEB \xFC\u0163\xEF\u013C\xEF\u017E\xE5\u0163\xEF\xF6\xF1\u27E7
overview-suite = \u27E6\u015E\xFC\xEF\u0163\xEB\u27E7
overview-contact-window = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 \u0175\xEF\xF1\u0111\xF6\u0175\u27E7
overview-duty-cycle = \u27E6\u0110\xFC\u0163\xFD-\xE7\xFD\xE7\u013C\xEB \u015F\u0163\xE5\u0163\xFC\u015F:\u27E7 { $state }\u27E6.\u27E7
overview-paths = \u27E6\u1E54\xEB\u0155-\u1E55\xE5\u0163\u0127 \u0163\u0127\u0155\xF6\xFC\u011D\u0127\u1E55\xFC\u0163 \xE5\xF1\u0111 \u0154\u0162\u0162\u27E7
overview-paths-caption = \u27E6\xC5\xE7\u0163\xEF\u1E7D\xEB \u1E55\xEB\xEB\u0155 \u1E55\xE5\u0163\u0127\u015F\u27E7
overview-no-paths = \u27E6\xD1\xF6 \u1E55\xEB\xEB\u0155 \u1E55\xE5\u0163\u0127 \xEB\u1E7D\xEB\xF1\u0163\u015F \u0127\xE5\u1E7D\xEB \u0180\xEB\xEB\xF1 \xF6\u0180\u015F\xEB\u0155\u1E7D\xEB\u0111 \xFD\xEB\u0163.\u27E7
overview-peer = \u27E6\u1E54\xEB\xEB\u0155\u27E7
overview-path = \u27E6\u1E54\xE5\u0163\u0127\u27E7
overview-kind = \u27E6\u0136\xEF\xF1\u0111\u27E7
overview-rtt = \u27E6\u0154\u0162\u0162\u27E7
overview-throughput = \u27E6\u0162\u0127\u0155\xF6\xFC\u011D\u0127\u1E55\xFC\u0163\u27E7
connect-title = \u27E6\xC7\xF6\xF1\xF1\xEB\xE7\u0163\u27E7
connect-description = \u27E6\xC7\u0127\xF6\xF6\u015F\xEB \xE5\xF1 \xEF\xF1\u0163\xEB\xF1\u0163 \u1E55\u0155\xEB\u015F\xEB\u0163. \xCB\xE5\xE7\u0127 \u1E55\u0155\xEB\u015F\xEB\u0163 \xEB\u1E8B\u1E55\u013C\xE5\xEF\xF1\u015F \u0175\u0127\xE5\u0163 \xEF\u0163 \u1E55\u0155\xF6\u0163\xEB\xE7\u0163\u015F \xE5\xF1\u0111 \u0175\u0127\xE5\u0163 \xEF\u0163 \xEB\u1E8B\u1E55\xF6\u015F\xEB\u015F \u0180\xEB\u0192\xF6\u0155\xEB \xE5\xF1\xFD \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1 \xEF\u015F \u1E55\u013C\xE5\xF1\xF1\xEB\u0111.\u27E7
connect-preset-label = \u27E6\u1E54\u0155\xEB\u015F\xEB\u0163\u27E7
connect-presets-card = \u27E6\xCF\xF1\u0163\xEB\xF1\u0163 \u1E55\u0155\xEB\u015F\xEB\u0163\u015F\u27E7
connect-preset-fast-transfer = \u27E6\u0191\xE5\u015F\u0163 \u0163\u0155\xE5\xF1\u015F\u0192\xEB\u0155\u27E7
connect-preset-private-browse = \u27E6\u1E54\u0155\xEF\u1E7D\xE5\u0163\xEB \u0180\u0155\xF6\u0175\u015F\xEB\u27E7
connect-preset-anonymous = \u27E6\xC5\xF1\xF6\xF1\xFD\u0271\xF6\xFC\u015F\u27E7
connect-preset-lan-mesh = \u27E6\u013B\xC5\xD1 \u0271\xEB\u015F\u0127\u27E7
connect-preset-field = \u27E6\u0191\xEF\xEB\u013C\u0111\u27E7
connect-preset-deep-space = \u27E6\u0110\xEB\xEB\u1E55 \u015F\u1E55\xE5\xE7\xEB\u27E7
connect-protection-fast-transfer = \u27E6\u1E40\xE5\u1E8B\xEF\u0271\xEF\u017E\xEB\u015F \u0163\u0127\u0155\xF6\xFC\u011D\u0127\u1E55\xFC\u0163 \u0175\xEF\u0163\u0127 \u0111\xEF\u0155\xEB\xE7\u0163 \xE5\xF1\u0111 \u0271\xFC\u013C\u0163\xEF\u1E55\xE5\u0163\u0127 \u024A\xDC\xCF\xC7 \u0175\u0127\xEF\u013C\xEB \u0155\xEB\u1E7D\xEB\xE5\u013C\xEF\xF1\u011D \u1E55\xEB\xEB\u0155 \xE5\u0111\u0111\u0155\xEB\u015F\u015F\xEB\u015F \u0163\xF6 \u0111\xEF\u0155\xEB\xE7\u0163 \u1E55\xEB\xEB\u0155\u015F.\u27E7
connect-protection-private-browse = \u27E6\u0136\xEB\xEB\u1E55\u015F \xF6\u1E7D\xEB\u0155\u013C\xE5\xFD \u0163\u0155\xE5\u0192\u0192\xEF\xE7 \xEF\u015F\xF6\u013C\xE5\u0163\xEB\u0111 \u0192\u0155\xF6\u0271 \xE7\u013C\xEB\xE5\u0155\xF1\xEB\u0163 \u0110\xD1\u015E \xE5\xF1\u0111 \u0155\xF6\xFC\u0163\xEB\u015F \u0163\u0127\u0155\xF6\xFC\u011D\u0127 \u0163\u0155\xFC\u015F\u0163\xEB\u0111 \u1E55\xEB\xEB\u0155\u015F.\u27E7
connect-protection-anonymous = \u27E6\u0154\xF6\xFC\u0163\xEB\u015F \u0163\u0127\u0155\xF6\xFC\u011D\u0127 \xF6\u1E7D\xEB\u0155\u013C\xE5\xFD \u011D\xFC\xE5\u0155\u0111\u015F \u0163\xF6 \u0155\xEB\u0111\xFC\xE7\xEB \xF6\u0180\u015F\xEB\u0155\u1E7D\xEB\u0155 \xE7\xF6\u0155\u0155\xEB\u013C\xE5\u0163\xEF\xF6\xF1; \u0163\u0127\u0155\xF6\xFC\u011D\u0127\u1E55\xFC\u0163 \xEF\u015F \xEF\xF1\u0163\xEB\xF1\u0163\xEF\xF6\xF1\xE5\u013C\u013C\xFD \u013C\xF6\u0175\xEB\u0155.\u27E7
connect-protection-lan-mesh = \u27E6\u0136\xEB\xEB\u1E55\u015F \u0163\u0155\xE5\u0192\u0192\xEF\xE7 \xF6\xF1 \u0163\u0127\xEB \u013C\xF6\xE7\xE5\u013C \u0271\xEB\u015F\u0127 \u015F\xEB\u011D\u0271\xEB\xF1\u0163 \u0192\xF6\u0155 \xF1\xEB\xE5\u0155\u0180\xFD \u0111\xEB\u1E7D\xEF\xE7\xEB\u015F \u0175\xEF\u0163\u0127\xF6\xFC\u0163 \u1E55\xFC\u0180\u013C\xEF\xE7 \u0111\xEF\u015F\xE7\xF6\u1E7D\xEB\u0155\xFD.\u27E7
connect-protection-field = \u27E6\u015E\xEB\u013C\xEB\xE7\u0163\u015F \u0163\u0127\xEB \xCB0 \u1E55\xE5\u0155\xE7\xEB\u013C \u1E55\u013C\xE5\xF1\xEB \xE5\xF1\u0111 \xE7\xF6\xF1\u015F\u0163\u0155\xE5\xEF\xF1\xEB\u0111 \u0155\xEB\u013C\xE5\xFD \u0180\xEB\u0127\xE5\u1E7D\xEF\xF6\u0155; \u013C\xEF\u1E7D\xEB \u0271\xEB\u0111\xEF\xE5 \xE5\xF1\u0111 \u0162\xDC\xD1 \u1E7C\u1E54\xD1 \xE5\u0155\xEB \xFC\xF1\xE5\u1E7D\xE5\xEF\u013C\xE5\u0180\u013C\xEB.\u27E7
connect-protection-deep-space = \u27E6\u015E\xEB\u013C\xEB\xE7\u0163\u015F \xE5\u015F\xFD\xF1\xE7\u0127\u0155\xF6\xF1\xF6\xFC\u015F \xE7\xF6\xF1\u0163\xE5\xE7\u0163 \u0175\xEF\xF1\u0111\xF6\u0175\u015F \xE5\xF1\u0111 \u0111\xEB\xEB\u1E55-\u015F\u1E55\xE5\xE7\xEB \u0111\xEB\u013C\xEF\u1E7D\xEB\u0155\xFD; \u0192\xFC\u013C\u013C-\u0111\xFC\u1E55\u013C\xEB\u1E8B \u0271\xEB\u0111\xEF\xE5 \xEF\u015F \xF1\xF6\u0163 \xF6\u0192\u0192\xEB\u0155\xEB\u0111.\u27E7
connect-select-preset = \u27E6\u015E\xEB\u013C\xEB\xE7\u0163 \u1E55\u0155\xEB\u015F\xEB\u0163\u27E7 { $preset }
connect-preset-changed = \u27E6\u1E54\u0155\xEB\u015F\xEB\u0163 \u1E55\u0155\xEB\u1E7D\xEF\xEB\u0175 \u015F\xEB\u0163 \u0163\xF6\u27E7 { $preset }\u27E6.\u27E7
connect-preset-applied = \u27E6\u1E54\u0155\xEB\u015F\xEB\u0163 \xE5\u1E55\u1E55\u013C\xEF\xEB\u0111:\u27E7 { $preset }\u27E6.\u27E7
peers-title = \u27E6\u1E54\xEB\xEB\u0155\u015F & \u0154\xEB\u024B\xFC\xEB\u015F\u0163\u015F\u27E7
peers-intro = \u27E6\u1E54\xEB\xF1\u0111\xEF\xF1\u011D \xE7\xE5\u1E55\xE5\u0180\xEF\u013C\xEF\u0163\xFD \u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1\u015F \xE5\u1E55\u1E55\xEB\xE5\u0155 \xE5\u015F \xEB\u0192\u0192\xEB\xE7\u0163 \u1E55\u0155\xEB\u1E7D\xEF\xEB\u0175\u015F \u0175\xEF\u0163\u0127 \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB \xE5\xF1\u0111 \u015F\xE7\xF6\u1E55\xEB\u0111 \u0155\xEB\u1E7D\xF6\xE7\xE5\u0163\xEF\xF6\xF1.\u27E7
peers-summary-card = \u27E6\u1E54\xEB\xEB\u0155 \u015F\xFC\u0271\u0271\xE5\u0155\xFD\u27E7
requests-title = \u27E6\u1E54\xEB\xF1\u0111\xEF\xF1\u011D \u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1 \xEF\xF1\u0180\xF6\u1E8B\u27E7
requests-intro = \u27E6\u0154\xEB\u1E7D\xEF\xEB\u0175 \u0163\u0127\xEB \xEB\u0192\u0192\xEB\xE7\u0163, \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB \xE7\u0127\xE5\xEF\xF1, \xE5\xF1\u0111 \u015F\xE7\xF6\u1E55\xEB \u0180\xEB\u0192\xF6\u0155\xEB \u011D\u0155\xE5\xF1\u0163\xEF\xF1\u011D \xE5\xFC\u0163\u0127\xF6\u0155\xEF\u0163\xFD. \u0154\xEB\u1E7D\xEF\xEB\u0175\xEF\xF1\u011D \xE5 \u0155\xEB\u024B\xFC\xEB\u015F\u0163 \xF1\xEB\u1E7D\xEB\u0155 \u0155\xEB\u1E7D\xEB\xE5\u013C\u015F \xE5 \u0155\xE5\u0175 \u0163\xF6\u0137\xEB\xF1.\u27E7
requests-empty = \u27E6\xD1\xF6 \u1E55\xEB\xF1\u0111\xEF\xF1\u011D \u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1 \u0155\xEB\u024B\xFC\xEB\u015F\u0163\u015F.\u27E7
delegation-count = { $count ->
    [one] { $count } \u27E6\u1E55\xEB\xF1\u0111\xEF\xF1\u011D \u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1\u27E7
   *[other] { $count } \u27E6\u1E55\xEB\xF1\u0111\xEF\xF1\u011D \u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1\u015F\u27E7
}
delegation-card-label = \u27E6\u0110\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1 \u0155\xEB\u024B\xFC\xEB\u015F\u0163 \u0192\u0155\xF6\u0271\u27E7 { $requester }
granted-by = { $name } { $gender ->
    [masculine] \u27E6(\u0127\xEB/\u0127\xEF\u0271)\u27E7
    [feminine] \u27E6(\u015F\u0127\xEB/\u0127\xEB\u0155)\u27E7
   *[other] \u27E6(\u0163\u0127\xEB\xFD/\u0163\u0127\xEB\u0271)\u27E7
}
delegation-effect-preview = \u27E6\xCB\u0192\u0192\xEB\xE7\u0163 \u1E55\u0155\xEB\u1E7D\xEF\xEB\u0175\u27E7
delegation-effect-read-files = \u27E6\u1E40\xE5\xFD \u0155\xEB\xE5\u0111\u27E7 { $resource } \u27E6\xFC\xF1\u0163\xEF\u013C\u27E7 { $expires }\u27E6.\u27E7
delegation-effect-send-media = \u27E6\u1E40\xE5\xFD \u015F\xEB\xF1\u0111 \xE5\xF1\u0111 \u0155\xEB\xE7\xEB\xEF\u1E7D\xEB\u27E7 { $resource } \u27E6\xFC\xF1\u0163\xEF\u013C\u27E7 { $expires }\u27E6.\u27E7
delegation-effect-write-site = \u27E6\u1E40\xE5\xFD \u1E55\xFC\u0180\u013C\xEF\u015F\u0127 \xFC\u1E55\u0111\xE5\u0163\xEB\u015F \u0163\xF6\u27E7 { $resource } \u27E6\xFC\xF1\u0163\xEF\u013C\u27E7 { $expires }\u27E6.\u27E7
expires-relative = \u27E6\xCB\u1E8B\u1E55\xEF\u0155\xEB\u015F\u27E7 { $relative }\u27E6.\u27E7
delegation-provenance = \u27E6\u1E54\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB \xE7\u0127\xE5\xEF\xF1\u27E7
provenance-root = \u27E6\u0154\xF6\xF6\u0163 \u015F\xEB\u015F\u015F\xEF\xF6\xF1:\u27E7 { $signer }
provenance-device = \u27E6\u0110\xEB\u1E7D\xEF\xE7\xEB \u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1:\u27E7 { $signer }
provenance-plugin = \u27E6\u1E54\u013C\xFC\u011D\xEF\xF1 \u0155\xEB\u024B\xFC\xEB\u015F\u0163:\u27E7 { $signer }
delegation-scopes = \u27E6\u015E\xE7\xF6\u1E55\xEB\u0111 \xE7\xE5\u1E55\xE5\u0180\xEF\u013C\xEF\u0163\xEF\xEB\u015F\u27E7
delegation-no-raw = \u27E6\u0154\xE5\u0175 \u0163\xF6\u0137\xEB\xF1\u015F \xE5\xF1\u0111 \u0137\xEB\xFD \u0271\xE5\u0163\xEB\u0155\xEF\xE5\u013C \xE5\u0155\xEB \xF1\xEB\u1E7D\xEB\u0155 \u0111\xEF\u015F\u1E55\u013C\xE5\xFD\xEB\u0111 \u0127\xEB\u0155\xEB.\u27E7
request-developer-disclosure = \u27E6\u0110\xEB\u1E7D\xEB\u013C\xF6\u1E55\xEB\u0155 \u0111\xEF\u015F\xE7\u013C\xF6\u015F\xFC\u0155\xEB (\xEB\xF1\xE7\xF6\u0111\xEF\xF1\u011D\u015F \xE5\xF1\u0111 \xC7\xCF\u0110\u015F)\u27E7
request-encoding = \u27E6\xCB\xF1\xE7\xF6\u0111\xEF\xF1\u011D\u27E7
request-cid = \u27E6\xC7\xCF\u0110\u27E7
request-byte-range = \u27E6\u0181\xFD\u0163\xEB \u0155\xE5\xF1\u011D\xEB\u27E7
delegation-revoke = \u27E6\u0154\xEB\u1E7D\xF6\u0137\xEB \u0163\u0127\xEF\u015F \u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1\u27E7
delegation-revoked-status = \u27E6\u0110\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1 \u0155\xEB\u1E7D\xF6\u0137\xEB\u0111; \u0192\xFC\u0163\xFC\u0155\xEB \xFC\u015F\xEB \xEF\u015F \u0180\u013C\xF6\xE7\u0137\xEB\u0111 \xEF\u0271\u0271\xEB\u0111\xEF\xE5\u0163\xEB\u013C\xFD.\u27E7
delegation-revoke-failed = \u27E6\u0162\u0127\xEB \u0111\xE5\xEB\u0271\xF6\xF1 \u0111\xEF\u0111 \xF1\xF6\u0163 \u0155\xEB\u1E7D\xF6\u0137\xEB \u0163\u0127\xEF\u015F \u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1.\u27E7
delegation-revoked-count = { $count ->
    [one] { $count } \u27E6\u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1 \u0155\xEB\u1E7D\xF6\u0137\xEB\u0111 \xEF\xF1 \u0163\u0127\xEF\u015F \u015F\xEB\u015F\u015F\xEF\xF6\xF1.\u27E7
   *[other] { $count } \u27E6\u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1\u015F \u0155\xEB\u1E7D\xF6\u0137\xEB\u0111 \xEF\xF1 \u0163\u0127\xEF\u015F \u015F\xEB\u015F\u015F\xEF\xF6\xF1.\u27E7
}
transfers-title = \u27E6\u0162\u0155\xE5\xF1\u015F\u0192\xEB\u0155\u015F\u27E7
workloads-caption = \u27E6\u015E\xFC\u1E55\xEB\u0155\u1E7D\xEF\u015F\xEB\u0111 \u0175\xF6\u0155\u0137\u013C\xF6\xE5\u0111\u015F\u27E7
workloads-empty = \u27E6\xD1\xF6 \u0175\xF6\u0155\u0137\u013C\xF6\xE5\u0111\u015F \xF6\u0192 \u0163\u0127\xEF\u015F \u0137\xEF\xF1\u0111.\u27E7
workload-id = \u27E6\xCF\u0111\xEB\xF1\u0163\xEF\u0192\xEF\xEB\u0155\u27E7
workload-kind = \u27E6\u0136\xEF\xF1\u0111\u27E7
workload-state = \u27E6\u015E\u0163\xE5\u0163\xEB\u27E7
workload-cause = \u27E6\u0162\xEB\u0155\u0271\xEF\xF1\xE5\u013C \xE7\xE5\xFC\u015F\xEB\u27E7
workload-restarts = \u27E6\u0154\xEB\u015F\u0163\xE5\u0155\u0163\u015F\u27E7
sites-title = \u27E6\u015E\xEF\u0163\xEB\u015F\u27E7
sites-config-card = \u27E6\u015E\xEF\u0163\xEB \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1 \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB\u27E7
media-title = \u27E6\u1E40\xEB\u0111\xEF\xE5\u27E7
media-sessions-card = \u27E6\u1E40\xEB\u0111\xEF\xE5 \u015F\xEB\u015F\u015F\xEF\xF6\xF1\u015F\u27E7
media-sessions-caption = \u27E6\xD6\u0180\u015F\xEB\u0155\u1E7D\xEB\u0111 \u0271\xEB\u0111\xEF\xE5 \u015F\xEB\u015F\u015F\xEF\xF6\xF1\u015F\u27E7
media-session = \u27E6\u015E\xEB\u015F\u015F\xEF\xF6\xF1\u27E7
media-kind = \u27E6\u0136\xEF\xF1\u0111\u27E7
media-state = \u27E6\u015E\u0163\xE5\u0163\xEB\u27E7
media-bitrate = \u27E6\u0181\xEF\u0163\u0155\xE5\u0163\xEB (\u0180\u1E55\u015F)\u27E7
plugins-title = \u27E6\u1E54\u013C\xFC\u011D\xEF\xF1\u015F\u27E7
plugins-accounting-card = \u27E6\u1E54\u013C\xFC\u011D\xEF\xF1 \u0163\xF6\u0137\xEB\xF1 \u015F\xE7\xF6\u1E55\xEB \xE5\xF1\u0111 \u0155\xEB\u015F\xF6\xFC\u0155\xE7\xEB \xE5\xE7\xE7\xF6\xFC\xF1\u0163\xEF\xF1\u011D\u27E7
plugins-accounting-intro = \u27E6\xCB\xE5\xE7\u0127 \u1E55\u013C\xFC\u011D\xEF\xF1 \u0155\xFC\xF1\u015F \u0175\xEF\u0163\u0127 \xE5 \u015F\xE7\xF6\u1E55\xEB\u0111 \u0163\xF6\u0137\xEB\xF1 \xE5\xF1\u0111 \xEB\u1E8B\u1E55\u013C\xEF\xE7\xEF\u0163 \u0192\xFC\xEB\u013C, \u0271\xEB\u0271\xF6\u0155\xFD, \xE5\xF1\u0111 \u0111\xEF\u015F\u0137 \xE5\xE7\xE7\xF6\xFC\xF1\u0163\xEF\xF1\u011D.\u27E7
plugins-accounting-caption = \u27E6\u1E54\u013C\xFC\u011D\xEF\xF1 \xE5\xE7\xE7\xF6\xFC\xF1\u0163\xEF\xF1\u011D\u27E7
plugin-token-scope = \u27E6\u0162\xF6\u0137\xEB\xF1 \u015F\xE7\xF6\u1E55\xEB\u27E7
plugin-memory = \u27E6\u1E40\xEB\u0271\xF6\u0155\xFD\u27E7
plugin-disk = \u27E6\u0110\xEF\u015F\u0137\u27E7
plugin-fuel = { $fuel } \u27E6\u0192\xFC\xEB\u013C\u27E7
plugin-scope-read = \u27E6\u0155\xEB\xE5\u0111-\xF6\xF1\u013C\xFD\u27E7
plugin-accounting-unavailable = \u27E6\u1E54\u013C\xFC\u011D\xEF\xF1 \xE5\xE7\xE7\xF6\xFC\xF1\u0163\xEF\xF1\u011D \xEF\u015F \xFC\xF1\xE5\u1E7D\xE5\xEF\u013C\xE5\u0180\u013C\xEB.\u27E7
network-title = \u27E6\xD1\xEB\u0163\u0175\xF6\u0155\u0137\u27E7
network-config-card = \u27E6\xCB\u0192\u0192\xEB\xE7\u0163\xEF\u1E7D\xEB \xF1\xEB\u0163\u0175\xF6\u0155\u0137, \u0155\xF6\xFC\u0163\xEF\xF1\u011D, \u0155\xEB\u015F\xF6\u013C\u1E7D\xEB\u0155, \xE5\xF1\u0111 \u1E7C\u1E54\xD1 \u0137\xEB\xFD\u015F\u27E7
network-config-caption = \u27E6\xD1\xEB\u0163\u0175\xF6\u0155\u0137 \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1 \u0175\xEF\u0163\u0127 \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB\u27E7
network-kill-switch-card = \u27E6\u0136\xEF\u013C\u013C \u015F\u0175\xEF\u0163\xE7\u0127\u27E7
network-kill-switch = \u27E6\u0136\xEF\u013C\u013C \u015F\u0175\xEF\u0163\xE7\u0127\u27E7
network-kill-switch-explainer = \u27E6\u0162\u0127\xEB \u0137\xEF\u013C\u013C \u015F\u0175\xEF\u0163\xE7\u0127 \xEF\u015F \u0180\xF6\xFC\xF1\u0111 \u0163\xF6 \u0163\xFC\xF1\xF1\xEB\u013C \u013C\xEF\u1E7D\xEB\xF1\xEB\u015F\u015F \xE5\xF1\u0111 \u0155\xEB\u1E55\xE5\xEF\u0155\u015F \u0192\xEF\u0155\xEB\u0175\xE5\u013C\u013C \u015F\u0163\xE5\u0163\xEB \xF6\xF1 \u0155\xEB\xE7\xF6\xF1\xF1\xEB\xE7\u0163.\u27E7
network-kill-switch-on = \u27E6\u0136\xEF\u013C\u013C \u015F\u0175\xEF\u0163\xE7\u0127 \xEB\xF1\xE5\u0180\u013C\xEB\u0111 \xEF\xF1 \u0163\u0127\xEF\u015F \u1E55\u0155\xF6\u1E55\xF6\u015F\xE5\u013C.\u27E7
network-kill-switch-off = \u27E6\u0136\xEF\u013C\u013C \u015F\u0175\xEF\u0163\xE7\u0127 \u0111\xEF\u015F\xE5\u0180\u013C\xEB\u0111 \xEF\xF1 \u0163\u0127\xEF\u015F \u1E55\u0155\xF6\u1E55\xF6\u015F\xE5\u013C.\u27E7
network-emergency-card = \u27E6\xCB\u0271\xEB\u0155\u011D\xEB\xF1\xE7\xFD \u015F\u0163\xF6\u1E55\u27E7
network-emergency-stop = \u27E6\xCB\u0271\xEB\u0155\u011D\xEB\xF1\xE7\xFD \u015F\u0163\xF6\u1E55\u27E7
network-emergency-confirm = \u27E6\xCF \xE7\xF6\xF1\u0192\xEF\u0155\u0271 \xEB\u0271\xEB\u0155\u011D\xEB\xF1\xE7\xFD \u015F\u0163\xF6\u1E55 \u0271\xE5\xFD \u0163\xEB\xE5\u0155 \u0111\xF6\u0175\xF1 \u0163\xFC\xF1\xF1\xEB\u013C\u015F \xE5\xF1\u0111 \u0155\xEB\u015F\u0163\xF6\u0155\xEB \u0127\xF6\u015F\u0163 \xF1\xEB\u0163\u0175\xF6\u0155\u0137\xEF\xF1\u011D.\u27E7
network-emergency-complete = \u27E6\xCB\u0271\xEB\u0155\u011D\xEB\xF1\xE7\xFD \u015F\u0163\xF6\u1E55 \xE7\xF6\u0271\u1E55\u013C\xEB\u0163\xEB\u0111.\u27E7
network-emergency-incomplete = \u27E6\xCB\u0271\xEB\u0155\u011D\xEB\xF1\xE7\xFD \u015F\u0163\xF6\u1E55 \u0192\xEF\xF1\xEF\u015F\u0127\xEB\u0111 \u0175\xEF\u0163\u0127 \xEF\xF1\xE7\xF6\u0271\u1E55\u013C\xEB\u0163\xEB \u015F\u0163\xEB\u1E55\u015F.\u27E7
network-plan-card = \u27E6\u1E54\u013C\xE5\xF1 \xE5\xF1\u0111 \xE5\u1E55\u1E55\u013C\xFD \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1\u27E7
network-plan-diff = \u27E6\u0110\xEB\u015F\xEF\u0155\xEB\u0111 \u0162\xD6\u1E40\u013B \u1E55\xE5\u0163\xE7\u0127\u27E7
network-plan-button = \u27E6\u1E54\u013C\xE5\xF1 \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1\u27E7
network-plan-ready = \u27E6\xC7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1 \u1E55\u013C\xE5\xF1 \u0155\xEB\xE5\u0111\xFD \u0192\xF6\u0155 \u0155\xEB\u1E7D\xEF\xEB\u0175.\u27E7
network-plan-missing = \u27E6\u1E54\u013C\xE5\xF1 \xE5 \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1 \xE7\u0127\xE5\xF1\u011D\xEB \u0180\xEB\u0192\xF6\u0155\xEB \xE5\u1E55\u1E55\u013C\xFD\xEF\xF1\u011D \xEF\u0163.\u27E7
network-plan-generations = \u27E6\u011C\xEB\xF1\xEB\u0155\xE5\u0163\xEF\xF6\xF1\u27E7
network-plan-airtime = \u27E6\u1E54\u0155\xEB\u0111\xEF\xE7\u0163\xEB\u0111 \xE5\xEF\u0155\u0163\xEF\u0271\xEB\u27E7
network-airtime-ms = { $value } \u27E6\u0271\u015F\u27E7
network-plan-torn-sessions = \u27E6\u0162\xF6\u0155\xF1-\u0111\xF6\u0175\xF1 \u015F\xEB\u015F\u015F\xEF\xF6\xF1\u015F\u27E7
network-plan-torn-tunnels = \u27E6\u0162\xF6\u0155\xF1-\u0111\xF6\u0175\xF1 \u0163\xFC\xF1\xF1\xEB\u013C\u015F\u27E7
network-plan-envelopes = \u27E6\xC5\u0192\u0192\xEB\xE7\u0163\xEB\u0111 \xEB\xF1\u1E7D\xEB\u013C\xF6\u1E55\xEB\u015F\u27E7
network-plan-suite = \u27E6\u015E\xFC\xEF\u0163\xEB \xEF\u0271\u1E55\u013C\xEF\xE7\xE5\u0163\xEF\xF6\xF1\u015F\u27E7
network-plan-contact = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163-\u1E55\u013C\xE5\xF1 \xEF\u0271\u1E55\u013C\xEF\xE7\xE5\u0163\xEF\xF6\xF1\u015F\u27E7
network-plan-changes = \u27E6\u0162\xFD\u1E55\xEB\u0111 \xE7\xF6\xF1\u0192\xEF\u011D \xE7\u0127\xE5\xF1\u011D\xEB\u015F\u27E7
network-plan-class = \u27E6\xC7\u013C\xE5\u015F\u015F\u27E7
network-plan-kind = \u27E6\u0136\xEF\xF1\u0111\u27E7
network-plan-old = \u27E6\u1E54\u0155\xEB\u1E7D\xEF\xF6\xFC\u015F \u1E7D\xE5\u013C\xFC\xEB\u27E7
network-plan-new = \u27E6\xD1\xEB\u0175 \u1E7D\xE5\u013C\xFC\xEB\u27E7
network-confirm-apply = \u27E6\xCF \u0155\xEB\u1E7D\xEF\xEB\u0175\xEB\u0111 \u0163\u0127\xEB \u1E55\u013C\xE5\xF1 \xE5\xF1\u0111 \xE7\xF6\xF1\u0192\xEF\u0155\u0271 \xE5\u1E55\u1E55\u013C\xFD\xEF\xF1\u011D \xEF\u0163.\u27E7
network-apply-button = \u27E6\xC5\u1E55\u1E55\u013C\xFD \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1\u27E7
network-applied = \u27E6\xC7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1 \xE5\u1E55\u1E55\u013C\xEF\xEB\u0111 \xE5\u0163 \u011D\xEB\xF1\xEB\u0155\xE5\u0163\xEF\xF6\xF1\u27E7 { $generation }\u27E6.\u27E7
operation-latest-card = \u27E6\u013B\xE5\u0163\xEB\u015F\u0163 \xF6\u1E55\xEB\u0155\xE5\u0163\xEF\xF6\xF1\u27E7
operation-id = \u27E6\xD6\u1E55\xEB\u0155\xE5\u0163\xEF\xF6\xF1\u27E7
operation-kind = \u27E6\u0136\xEF\xF1\u0111\u27E7
operation-state = \u27E6\u015E\u0163\xE5\u0163\xEB\u27E7
operation-progress = \u27E6\u1E54\u0155\xF6\u011D\u0155\xEB\u015F\u015F\u27E7
policy-title = \u27E6\u1E54\xF6\u013C\xEF\xE7\xFD\u27E7
policy-intro = \u27E6\xCB\u0192\u0192\xEB\xE7\u0163\xEF\u1E7D\xEB \u1E55\xF6\u013C\xEF\xE7\xFD \u0180\xFC\xF1\u0111\u013C\xEB \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB \xE5\xF1\u0111 \xE7\u0155\xFD\u1E55\u0163\xF6\u011D\u0155\xE5\u1E55\u0127\xEF\xE7 \u015F\xFC\xEF\u0163\xEB \u015F\u0163\xE5\u0163\xFC\u015F.\u27E7
policy-suite-card = \u27E6\u015E\xFC\xEF\u0163\xEB \u015F\u0163\xE5\u0163\xFC\u015F\u27E7
crypto-suite-id = \u27E6\u015E\xFC\xEF\u0163\xEB \xCF\u0110\u27E7
crypto-suite-state = \u27E6\u015E\xFC\xEF\u0163\xEB \u015F\u0163\xE5\u0163\xEB\u27E7
policy-provenance = \u27E6\u1E54\xF6\u013C\xEF\xE7\xFD \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB\u27E7
policy-config-card = \u27E6\u1E54\xF6\u013C\xEF\xE7\xFD \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1 \xEB\xF1\u0163\u0155\xEF\xEB\u015F\u27E7
policy-config-caption = \u27E6\u1E54\xF6\u013C\xEF\xE7\xFD \u0137\xEB\xFD\u015F \u0175\xEF\u0163\u0127 \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB\u27E7
resilience-title = \u27E6\u0154\xEB\u015F\xEF\u013C\xEF\xEB\xF1\xE7\xEB\u27E7
resilience-intro = \u27E6\u0110\xEB\u013C\xEF\u1E7D\xEB\u0155\xFD \u0271\xF6\u0111\xEB, \xE7\xF6\xF1\u0163\xE5\xE7\u0163 \u1E55\u013C\xE5\xF1, \xE5\xF1\u0111 \u0180\xF6\xFC\xF1\u0111\xEB\u0111-\u013C\xEF\xF1\u0137 \u0111\xEB\u013C\xEF\u1E7D\xEB\u0155\xFD \xEB\u015F\u0163\xEF\u0271\xE5\u0163\xEB\u015F.\u27E7
resilience-config-card = \u27E6\u0154\xEB\u015F\xEF\u013C\xEF\xEB\xF1\xE7\xEB \xE5\xF1\u0111 \xE7\xF6\xF1\u0163\xE5\xE7\u0163-\u1E55\u013C\xE5\xF1 \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1\u27E7
resilience-config-caption = \u27E6\u0154\xEB\u015F\xEF\u013C\xEF\xEB\xF1\xE7\xEB \u0137\xEB\xFD\u015F \u0175\xEF\u0163\u0127 \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB\u27E7
resilience-estimates-card = \u27E6\u0110\xEB\u013C\xEF\u1E7D\xEB\u0155\xFD \xEB\u015F\u0163\xEF\u0271\xE5\u0163\xEB\u015F\u27E7
resilience-delivery-caption = \u27E6\u0162\u0155\xE5\xF1\u015F\u0192\xEB\u0155 \u0111\xEB\u013C\xEF\u1E7D\xEB\u0155\xFD \xEB\u015F\u0163\xEF\u0271\xE5\u0163\xEB\u015F\u27E7
resilience-eta = \u27E6\xCB\u1E8B\u1E55\xEB\xE7\u0163\xEB\u0111 \u0111\xEB\u013C\xEF\u1E7D\xEB\u0155\xFD\u27E7
resilience-no-estimates = \u27E6\xD1\xF6 \u0163\u0155\xE5\xF1\u015F\u0192\xEB\u0155 \xEB\u015F\u0163\xEF\u0271\xE5\u0163\xEB\u015F \xE5\u0155\xEB \xE5\u1E7D\xE5\xEF\u013C\xE5\u0180\u013C\xEB.\u27E7
resilience-contact-card = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 \u1E55\u013C\xE5\xF1 \u015F\u0163\xE5\u0163\xEB\u27E7
resilience-contact-window = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 \u0175\xEF\xF1\u0111\xF6\u0175\u27E7
diagnostics-title = \u27E6\u0110\xEF\xE5\u011D\xF1\xF6\u015F\u0163\xEF\xE7\u015F\u27E7
diagnostics-intro = \u27E6\xCF\xF1\u015F\u1E55\xEB\xE7\u0163 \u024B\u013C\xF6\u011D \xEB\u1E7D\xEB\xF1\u0163\u015F, \u1E7D\xEB\u0155\xEF\u0192\xFD \u0163\u0127\xEB \u013C\xEF\xF1\u0137 \u0180\xFC\u0111\u011D\xEB\u0163, \u0155\xFC\xF1 \u0163\u0127\xEB \u013C\xEB\xE5\u0137 \u0163\xEB\u015F\u0163, \u0155\xEB\u1E7D\xEF\xEB\u0175 \xE5 \u0155\xEB\u0111\xE5\xE7\u0163\xEB\u0111 \u015F\xFC\u1E55\u1E55\xF6\u0155\u0163 \u0180\xFC\xF1\u0111\u013C\xEB, \xE5\xF1\u0111 \xFC\u015F\xEB \u0111\xF6\xE7\u0163\xF6\u0155 \u0155\xEB\u1E55\xE5\xEF\u0155.\u27E7
diagnostics-qlog = \u27E6\u024B\u013C\xF6\u011D \u1E7D\xEF\xEB\u0175\xEB\u0155\u27E7
diagnostics-qlog-caption = \u27E6\u0181\xF6\xFC\xF1\u0111\xEB\u0111 \u013C\xF6\u011D \u0163\xE5\xEF\u013C\u27E7
diagnostics-sequence = \u27E6\u015E\xEB\u024B\xFC\xEB\xF1\xE7\xEB\u27E7
diagnostics-time = \u27E6\u0162\xEF\u0271\xEB\u27E7
diagnostics-level = \u27E6\u013B\xEB\u1E7D\xEB\u013C\u27E7
diagnostics-message = \u27E6\u1E40\xEB\u015F\u015F\xE5\u011D\xEB\u27E7
diagnostics-link-budget = \u27E6\u013B\xEF\xF1\u0137 \u0180\xFC\u0111\u011D\xEB\u0163\u27E7
diagnostics-link-budget-caption = \u27E6\u013B\xEF\xF1\u0137 \u0180\xFC\u0111\u011D\xEB\u0163 \xE5\xF1\u0111 \u0155\xEB\u015F\xEF\u013C\xEF\xEB\xF1\xE7\xEB \u0137\xEB\xFD\u015F\u27E7
diagnostics-airtime = \u27E6\xC5\xEF\u0155\u0163\xEF\u0271\xEB\u27E7
diagnostics-duty-cycle = \u27E6\u0110\xFC\u0163\xFD \xE7\xFD\xE7\u013C\xEB\u27E7
diagnostics-leak-test = \u27E6\u0154\xEB\u015F\xF6\u013C\u1E7D\xEB\u0155 \u013C\xEB\xE5\u0137 \u0163\xEB\u015F\u0163\u27E7
diagnostics-run-leak-test = \u27E6\u0154\xFC\xF1 \u013C\xEB\xE5\u0137 \u0163\xEB\u015F\u0163\u27E7
diagnostics-leak-not-run = \u27E6\u013B\xEB\xE5\u0137 \u0163\xEB\u015F\u0163 \u0127\xE5\u015F \xF1\xF6\u0163 \u0180\xEB\xEB\xF1 \u0155\xFC\xF1 \xEF\xF1 \u0163\u0127\xEF\u015F \u015F\xEB\u015F\u015F\xEF\xF6\xF1.\u27E7
diagnostics-leak-clean = \u27E6\u013B\xEB\xE5\u0137 \u0163\xEB\u015F\u0163 \u1E55\xE5\u015F\u015F\xEB\u0111: \u0155\xEB\u015F\xF6\u013C\u1E7D\xEB\u0155 \u0163\u0155\xE5\u0192\u0192\xEF\xE7 \xEF\u015F \xE7\xF6\xF1\u0163\xE5\xEF\xF1\xEB\u0111.\u27E7
diagnostics-leak-leaking = \u27E6\u013B\xEB\xE5\u0137 \u0163\xEB\u015F\u0163 \u0192\xE5\xEF\u013C\xEB\u0111: \xF6\xF1\xEB \xF6\u0155 \u0271\xF6\u0155\xEB \xE7\xF6\xF1\u0163\xE5\xEF\xF1\u0271\xEB\xF1\u0163 \xE7\u0127\xEB\xE7\u0137\u015F \u0111\xEF\u0111 \xF1\xF6\u0163 \u1E55\xE5\u015F\u015F.\u27E7
diagnostics-support-bundle = \u27E6\u015E\xFC\u1E55\u1E55\xF6\u0155\u0163 \u0180\xFC\xF1\u0111\u013C\xEB \u0155\xEB\u1E7D\xEF\xEB\u0175\u27E7
diagnostics-redacted = \u27E6\u0154\xEB\u0111\xE5\xE7\u0163\xEB\u0111 \u0180\xFD \u0111\xEB\u0192\xE5\xFC\u013C\u0163: \u0137\xEB\xFD \u0271\xE5\u0163\xEB\u0155\xEF\xE5\u013C, \u0163\xF6\u0137\xEB\xF1\u015F, \u1E55\u013C\xE5\xEF\xF1\u0163\xEB\u1E8B\u0163 \u1E55\xE5\xFD\u013C\xF6\xE5\u0111\u015F, \xE5\xF1\u0111 \u1E55\xEB\xEB\u0155 \xE5\u0111\u0111\u0155\xEB\u015F\u015F\xEB\u015F.\u27E7
diagnostics-review-bundle = \u27E6\xCF \u0155\xEB\u1E7D\xEF\xEB\u0175\xEB\u0111 \u0163\u0127\xEB \u0155\xEB\u0111\xE5\xE7\u0163\xEB\u0111 \u015F\xFC\u1E55\u1E55\xF6\u0155\u0163 \u0180\xFC\xF1\u0111\u013C\xEB \u0180\xEB\u0192\xF6\u0155\xEB \xEB\u1E8B\u1E55\xF6\u0155\u0163.\u27E7
diagnostics-export-bundle = \u27E6\xCB\u1E8B\u1E55\xF6\u0155\u0163 \u015F\xFC\u1E55\u1E55\xF6\u0155\u0163 \u0180\xFC\xF1\u0111\u013C\xEB\u27E7
diagnostics-bundle-exported = \u27E6\u015E\xFC\u1E55\u1E55\xF6\u0155\u0163 \u0180\xFC\xF1\u0111\u013C\xEB \xEB\u1E8B\u1E55\xF6\u0155\u0163\xEB\u0111 \u0163\xF6\u27E7 { $path }\u27E6.\u27E7
diagnostics-bundle-export-blocked = \u27E6\u0154\xEB\u1E7D\xEF\xEB\u0175 \u0163\u0127\xEB \u0155\xEB\u0111\xE5\xE7\u0163\xEB\u0111 \u015F\xFC\u1E55\u1E55\xF6\u0155\u0163 \u0180\xFC\xF1\u0111\u013C\xEB \u0180\xEB\u0192\xF6\u0155\xEB \xEB\u1E8B\u1E55\xF6\u0155\u0163.\u27E7
diagnostics-doctor = \u27E6\u0110\xF6\xE7\u0163\xF6\u0155\u27E7
diagnostics-doctor-inspect = \u27E6\xCF\xF1\u015F\u1E55\xEB\xE7\u0163 \xF1\xEB\u0163\u0175\xF6\u0155\u0137 \u015F\u0163\xE5\u0163\xEB\u27E7
diagnostics-doctor-repair = \u27E6\u0154\xEB\u1E55\xE5\xEF\u0155 \xF1\xEB\u0163\u0175\xF6\u0155\u0137 \u015F\u0163\xE5\u0163\xEB\u27E7
diagnostics-confirm-repair = \u27E6\xCF \xE7\xF6\xF1\u0192\xEF\u0155\u0271 \u0111\xF6\xE7\u0163\xF6\u0155 \u0155\xEB\u1E55\xE5\xEF\u0155 \u0271\xE5\xFD \u0271\xF6\u0111\xEF\u0192\xFD \u0127\xF6\u015F\u0163 \xF1\xEB\u0163\u0175\xF6\u0155\u0137 \u015F\u0163\xE5\u0163\xEB.\u27E7
diagnostics-doctor-ready = \u27E6\u0110\xF6\xE7\u0163\xF6\u0155 \u0155\xEB\u015F\xFC\u013C\u0163 \xFC\u1E55\u0111\xE5\u0163\xEB\u0111.\u27E7
diagnostics-doctor-not-run = \u27E6\u0110\xF6\xE7\u0163\xF6\u0155 \u0127\xE5\u015F \xF1\xF6\u0163 \u0180\xEB\xEB\xF1 \u0155\xFC\xF1 \xEF\xF1 \u0163\u0127\xEF\u015F \u015F\xEB\u015F\u015F\xEF\xF6\xF1.\u27E7
diagnostics-healthy = \u27E6\u0126\xEB\xE5\u013C\u0163\u0127\xFD\u27E7
diagnostics-restored = \u27E6\u0154\xEB\u015F\u0163\xF6\u0155\xEB\u0111 \u0192\u0155\xF6\u0271 \u0135\xF6\xFC\u0155\xF1\xE5\u013C\u27E7
diagnostics-restored-generation = \u27E6\u0154\xEB\u015F\u0163\xF6\u0155\xEB\u0111 \u011D\xEB\xF1\xEB\u0155\xE5\u0163\xEF\xF6\xF1\u27E7
diagnostics-orphan-routes = \u27E6\xD6\u0155\u1E55\u0127\xE5\xF1 \u0155\xF6\xFC\u0163\xEB\u015F \u0155\xEB\u0271\xF6\u1E7D\xEB\u0111\u27E7
settings-title = \u27E6\u015E\xEB\u0163\u0163\xEF\xF1\u011D\u015F\u27E7
settings-intro = \u27E6\u015E\xE7\u0127\xEB\u0271\xE5-\u0111\u0155\xEF\u1E7D\xEB\xF1 \u015F\xEB\u0163\u0163\xEF\xF1\u011D\u015F \u0175\xEF\u0163\u0127 \u0163\u0127\xEB \xE7\xF6\u0271\u1E55\u013C\xEB\u0163\xEB \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB \xE7\u0127\xE5\xEF\xF1 \u0192\u0155\xF6\u0271 \xE7\xF6\u0271\u1E55\xEF\u013C\xEB\u0111 \u0111\xEB\u0192\xE5\xFC\u013C\u0163\u015F \u0163\xF6 \u015F\xEB\u015F\u015F\xEF\xF6\xF1 \xF6\u1E7D\xEB\u0155\u0155\xEF\u0111\xEB\u015F.\u27E7
settings-schema-form = \u27E6\u015E\xE7\u0127\xEB\u0271\xE5-\u0111\u0155\xEF\u1E7D\xEB\xF1 \u015F\xEB\u0163\u0163\xEF\xF1\u011D\u015F \u0192\xF6\u0155\u0271\u27E7
settings-save-preview = \u27E6\u015E\u0163\xE5\u011D\xEB \u015F\xEB\u0163\u0163\xEF\xF1\u011D\u015F \u1E55\u0155\xEB\u1E7D\xEF\xEB\u0175\u27E7
settings-saved-preview = \u27E6\u015E\xEB\u0163\u0163\xEF\xF1\u011D\u015F \u1E55\u0155\xEB\u1E7D\xEF\xEB\u0175 \u015F\u0163\xE5\u011D\xEB\u0111; \xFC\u015F\xEB \xD1\xEB\u0163\u0175\xF6\u0155\u0137 \u1E55\u013C\xE5\xF1/\xE5\u1E55\u1E55\u013C\xFD \u0163\xF6 \xE5\u1E55\u1E55\u013C\xFD \xE7\u0127\xE5\xF1\u011D\xEB\u015F.\u27E7
settings-save = \u27E6\u015E\xE5\u1E7D\xEB \u015F\xEB\u0163\u0163\xEF\xF1\u011D\u015F\u27E7
settings-saved = \u27E6\u015E\xEB\u0163\u0163\xEF\xF1\u011D\u015F \u015F\xE5\u1E7D\xEB\u0111.\u27E7
settings-provenance = \u27E6\u1E54\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB \xE7\u0127\xE5\xEF\xF1\u27E7
settings-provenance-caption = \u27E6\u1E7C\xE5\u013C\xFC\xEB \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB\u27E7
settings-value = \u27E6\xCB\u0192\u0192\xEB\xE7\u0163\xEF\u1E7D\xEB \u1E7D\xE5\u013C\xFC\xEB\u27E7
settings-key = \u27E6\u0136\xEB\xFD\u27E7
settings-all-provenance = \u27E6\xC5\u013C\u013C \xEB\u0192\u0192\xEB\xE7\u0163\xEF\u1E7D\xEB \u0137\xEB\xFD \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB\u27E7
settings-all-caption = \u27E6\xC7\xF6\u0271\u1E55\u013C\xEB\u0163\xEB \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1 \xEB\u1E8B\u1E55\u013C\xE5\xF1\xE5\u0163\xEF\xF6\xF1\u27E7
settings-no-provenance = \u27E6\xD1\xF6 \xEB\u0192\u0192\xEB\xE7\u0163\xEF\u1E7D\xEB \u1E7D\xE5\u013C\xFC\xEB \xEF\u015F \xE5\u1E7D\xE5\xEF\u013C\xE5\u0180\u013C\xEB \u0192\xF6\u0155 \u0163\u0127\xEF\u015F \u0137\xEB\xFD.\u27E7
docs-title = \u27E6\u0110\xF6\xE7\u015F\u27E7
docs-version = \u27E6\u1E54\xEF\xF1\xF1\xEB\u0111 \u0111\xF6\xE7\xFC\u0271\xEB\xF1\u0163\xE5\u0163\xEF\xF6\xF1 \u0192\xF6\u0155 \u0180\xFC\xEF\u013C\u0111\u27E7 { $version }\u27E6.\u27E7
docs-toc-label = \u27E6\u0110\xF6\xE7\xFC\u0271\xEB\xF1\u0163\xE5\u0163\xEF\xF6\xF1 \u015F\xEB\xE7\u0163\xEF\xF6\xF1\u015F\u27E7
docs-intro = \u27E6\u1E7C\xEB\u0155\u015F\xEF\xF6\xF1\xEB\u0111 \xEF\xF1-\xE5\u1E55\u1E55 \u0111\xF6\xE7\xFC\u0271\xEB\xF1\u0163\xE5\u0163\xEF\xF6\xF1 \xE5\u0163 \u0180\xFC\xEF\u013C\u0111-\u1E55\xEF\xF1\xF1\xEB\u0111 \xE5\xF1\xE7\u0127\xF6\u0155\u015F.\u27E7
docs-pinned-anchor = \u27E6\u015E\u0127\xF6\u0175\xEF\xF1\u011D \u1E55\xEF\xF1\xF1\xEB\u0111 \xE5\xF1\xE7\u0127\xF6\u0155:\u27E7 { $anchor }
diagnostics-update = \u27E6\u015E\xEF\u011D\xF1\xEB\u0111 \u0155\xEB\u013C\xEB\xE5\u015F\xEB \xFC\u1E55\u0111\xE5\u0163\xEB\u27E7
diagnostics-update-intro = \u27E6\u1E7C\xEB\u0155\xEF\u0192\xFD \xE5 \u015F\xEF\u011D\xF1\xEB\u0111 \u0155\xEB\u013C\xEB\xE5\u015F\xEB \u0271\xE5\xF1\xEF\u0192\xEB\u015F\u0163 \xE5\xF1\u0111 \xE5\u1E55\u1E55\u013C\xFD \xEF\u0163\u015F \xE5\u0155\u0163\xEF\u0192\xE5\xE7\u0163 \u0163\u0127\u0155\xF6\xFC\u011D\u0127 \u0163\u0127\xEB \u0111\xE5\xEB\u0271\xF6\xF1 \xC5/\u0181 \u015F\u013C\xF6\u0163\u015F.\u27E7
diagnostics-update-manifest = \u27E6\u015E\xEF\u011D\xF1\xEB\u0111 \u0271\xE5\xF1\xEF\u0192\xEB\u015F\u0163 \u0134\u015E\xD6\xD1\u27E7
diagnostics-update-manifest-required = \u27E6\xCB\xF1\u0163\xEB\u0155 \u0163\u0127\xEB \u015F\xEF\u011D\xF1\xEB\u0111 \u0155\xEB\u013C\xEB\xE5\u015F\xEB \u0271\xE5\xF1\xEF\u0192\xEB\u015F\u0163 \u0134\u015E\xD6\xD1 \u0180\xEB\u0192\xF6\u0155\xEB \u1E55\u013C\xE5\xF1\xF1\xEF\xF1\u011D.\u27E7
diagnostics-update-artifact = \u27E6\xC5\u0155\u0163\xEF\u0192\xE5\xE7\u0163 \u1E55\xE5\u0163\u0127 \xF6\xF1 \u0111\xE5\xEB\u0271\xF6\xF1 \u0127\xF6\u015F\u0163\u27E7
diagnostics-update-artifact-required = \u27E6\xCB\xF1\u0163\xEB\u0155 \u0163\u0127\xEB \u013C\xF6\xE7\xE5\u013C \xE5\u0155\u0163\xEF\u0192\xE5\xE7\u0163 \u1E55\xE5\u0163\u0127 \xF6\xF1 \u0163\u0127\xEB \u0111\xE5\xEB\u0271\xF6\xF1 \u0127\xF6\u015F\u0163 \u0180\xEB\u0192\xF6\u0155\xEB \xE5\u1E55\u1E55\u013C\xFD\xEF\xF1\u011D.\u27E7
diagnostics-update-plan-button = \u27E6\u1E54\u013C\xE5\xF1 \xFC\u1E55\u0111\xE5\u0163\xEB\u27E7
diagnostics-update-plan-missing = \u27E6\u1E54\u013C\xE5\xF1 \xE5 \u015F\xEF\u011D\xF1\xEB\u0111 \u0155\xEB\u013C\xEB\xE5\u015F\xEB \xFC\u1E55\u0111\xE5\u0163\xEB \u0180\xEB\u0192\xF6\u0155\xEB \xE5\u1E55\u1E55\u013C\xFD\xEF\xF1\u011D \xEF\u0163.\u27E7
diagnostics-update-plan-stale = \u27E6\u0162\u0127\xEB \u0271\xE5\xF1\xEF\u0192\xEB\u015F\u0163 \xE7\u0127\xE5\xF1\u011D\xEB\u0111 \xE5\u0192\u0163\xEB\u0155 \u1E55\u013C\xE5\xF1\xF1\xEF\xF1\u011D; \u1E55\u013C\xE5\xF1 \u0163\u0127\xEB \xFC\u1E55\u0111\xE5\u0163\xEB \xE5\u011D\xE5\xEF\xF1.\u27E7
diagnostics-update-plan-ready = \u27E6\xDC\u1E55\u0111\xE5\u0163\xEB \u1E55\u013C\xE5\xF1 \u0155\xEB\xE5\u0111\xFD \u0192\xF6\u0155\u27E7 { $release }.
diagnostics-update-plan-result = \u27E6\u1E7C\xEB\u0155\xEF\u0192\xEF\xEB\u0111 \xFC\u1E55\u0111\xE5\u0163\xEB \u1E55\u013C\xE5\xF1\u27E7
diagnostics-update-result = \u27E6\xDC\u1E55\u0111\xE5\u0163\xEB \u0155\xEB\u015F\xFC\u013C\u0163\u27E7
diagnostics-update-release = \u27E6\u0154\xEB\u013C\xEB\xE5\u015F\xEB\u27E7
diagnostics-update-channel = \u27E6\xC7\u0127\xE5\xF1\xF1\xEB\u013C\u27E7
diagnostics-update-action = \u27E6\xC5\xE7\u0163\xEF\xF6\xF1\u27E7
diagnostics-update-stored-counter = \u27E6\u015E\u0163\xF6\u0155\xEB\u0111 \xE7\xF6\xFC\xF1\u0163\xEB\u0155\u27E7
diagnostics-update-proposed-counter = \u27E6\u1E54\u0155\xF6\u1E55\xF6\u015F\xEB\u0111 \xE7\xF6\xFC\xF1\u0163\xEB\u0155\u27E7
diagnostics-update-health-check = \u27E6\u0126\xEB\xE5\u013C\u0163\u0127 \xE7\u0127\xEB\xE7\u0137 \u0155\xEB\u024B\xFC\xEF\u0155\xEB\u0111\u27E7
diagnostics-update-current-release = \u27E6\xC7\xFC\u0155\u0155\xEB\xF1\u0163 \u0155\xEB\u013C\xEB\xE5\u015F\xEB\u27E7
diagnostics-update-none = \u27E6\xD1\xF6\xF1\xEB\u27E7
diagnostics-update-diff = \u27E6\u1E54\u013C\xE5\xF1 \u0111\xEF\u0192\u0192\u27E7
diagnostics-update-field = \u27E6\u0191\xEF\xEB\u013C\u0111\u27E7
diagnostics-update-previous = \u27E6\u1E54\u0155\xEB\u1E7D\xEF\xF6\xFC\u015F\u27E7
diagnostics-update-next = \u27E6\u1E54\u0155\xF6\u1E55\xF6\u015F\xEB\u0111\u27E7
diagnostics-update-confirm = \u27E6\xCF \u0155\xEB\u1E7D\xEF\xEB\u0175\xEB\u0111 \u0163\u0127\xEB \u1E55\u013C\xE5\xF1 \xE5\xF1\u0111 \xE7\xF6\xF1\u0192\xEF\u0155\u0271 \u015F\u013C\xF6\u0163 \xE5\xE7\u0163\xEF\u1E7D\xE5\u0163\xEF\xF6\xF1 \xF6\u0155 \u0155\xF6\u013C\u013C\u0180\xE5\xE7\u0137.\u27E7
diagnostics-update-apply-button = \u27E6\xC5\u1E55\u1E55\u013C\xFD \xFC\u1E55\u0111\xE5\u0163\xEB\u27E7
diagnostics-update-applied = \u27E6\xDC\u1E55\u0111\xE5\u0163\xEB \xE5\xE7\u0163\xEF\u1E7D\xE5\u0163\xEB\u0111 \xEF\xF1 \u015F\u013C\xF6\u0163\u27E7 { $slot } \u27E6\xE5\u015F\u27E7 { $release } \u27E6\xE7\xF6\xFC\xF1\u0163\xEB\u0155\u27E7 { $counter }.
diagnostics-update-rolled-back = \u27E6\xDC\u1E55\u0111\xE5\u0163\xEB \u0155\xF6\u013C\u013C\xEB\u0111 \u0180\xE5\xE7\u0137; \u015F\u013C\xF6\u0163\u27E7 { $slot } \u27E6\u0192\xE5\xEF\u013C\xEB\u0111 \u0127\xEB\xE5\u013C\u0163\u0127 \xE7\u0127\xEB\xE7\u0137\u015F. \xC7\xE5\xFC\u015F\xEB:\u27E7 { $cause }.
diagnostics-update-activated = \u27E6\xC5\xE7\u0163\xEF\u1E7D\xE5\u0163\xEB\u0111\u27E7
diagnostics-update-slot = \u27E6\u015E\u013C\xF6\u0163\u27E7
diagnostics-update-release-id = \u27E6\u0154\xEB\u013C\xEB\xE5\u015F\xEB \xCF\u0110\u27E7
diagnostics-update-counter = \u27E6\xC7\xF6\xFC\xF1\u0163\xEBr\u27E7
diagnostics-update-previous-release = \u27E6\u1E54\u0155\xEB\u1E7D\xEF\xF6\xFC\u015F \u0155\xEB\u013C\xEB\xE5\u015F\xEB\u27E7
diagnostics-update-cause = \u27E6\xC7\xE5\xFC\u015F\xEB\u27E7
diagnostics-update-unknown-cause = \u27E6\xFC\xF1\u0137\xF1\xF6\u1E85\xF1 \xE7\xE5\xFC\u015F\xEB\u27E7
diagnostics-system = \u27E6S\xEBrv\xEF\xE7\xEB d\xEF\xE5g\xF1\xF6\u015Ft\xEF\xE7\u015F\u27E7
diagnostics-service = \u27E6A\xE7t\xEFv\xEB \u015F\xEBrv\xEF\xE7\xEB\u27E7
diagnostics-process = \u27E6Pr\xF6\xE7\xEB\u015F\u015F\u27E7
diagnostics-state-dir = \u27E6St\xE5t\xEB d\xEFr\xEB\xE7t\xF6r\xFD\u27E7
diagnostics-session-file = \u27E6S\xEB\u015F\u015F\xEF\xF6\xF1 f\xEFl\xEB\u27E7
diagnostics-workloads-count = \u27E6W\xF6rkl\xF6\xE5d\u015F\u27E7
diagnostics-subscribers = \u27E6Ev\xEB\xF1t \u015F\xFCb\u015F\xE7r\xEFb\xEBr\u015F\u27E7
diagnostics-telemetry = \u27E6T\xEBl\xEBm\xEBtr\xFD m\xF6d\xEB\u27E7
diagnostics-qlog-counters = \u27E6ql\xF6g r\xEBt\xEB\xF1t\xEF\xF6\xF1\u27E7
diagnostics-subsystems = \u27E6S\xFCb\u015F\xFD\u015Ft\xEBm\u015F\u27E7
diagnostics-subsystem = \u27E6S\xFCb\u015F\xFD\u015Ft\xEBm\u27E7
diagnostics-status = \u27E6St\xE5t\xFC\u015F\u27E7
diagnostics-detail = \u27E6D\xEBt\xE5\xEFl\u27E7
diagnostics-metrics = \u27E6M\xEBtr\xEF\xE7\u015F\u27E7
diagnostics-metrics-caption = \u27E6C\xF6ll\xEB\xE7t\xEBd \u015F\xEBrv\xEF\xE7\xEB, r\xFC\xF1t\xEFm\xEB, \xFCpd\xE5t\xEB, \xE5\xF1d OS m\xEBtr\xEF\xE7\u015F\u27E7
diagnostics-metric = \u27E6M\xEBtr\xEF\xE7\u27E7
diagnostics-labels = \u27E6L\xE5b\xEBl\u015F\u27E7
diagnostics-sources = \u27E6Appl\xEF\xE7\xE5t\xEF\xF6\xF1\u015F \xE5\xF1d \u015F\xF6\xFCr\xE7\xEB\u015F\u27E7
diagnostics-sources-intro = \u27E6Aggr\xEBg\xE5t\xEB v\xEF\xEBw \xF6f th\xEB d\xEB\u015Fkt\xF6p \u015Fh\xEBll, d\xE5\xEBm\xF6\xF1, r\xF6l\xEB \u015F\xEBrv\xEF\xE7\xEB\u015F, \xE5\xF1d \xF6pt\xEF\xF6\xF1\xE5l \xE7\xF6\xF1f\xEFg\xFCr\xEBd \u015F\xEBrv\xEF\xE7\xEB pr\xF6b\xEB\u015F.\u27E7
diagnostics-shell = \u27E6D\xEB\u015Fkt\xF6p \u015Fh\xEBll\u27E7
diagnostics-probes = \u27E6S\xEBrv\xEF\xE7\xEB pr\xF6b\xEB\u015F\u27E7
diagnostics-probes-count = \u27E6C\xF6\xF1f\xEFg\xFCr\xEBd pr\xF6b\xEB\u015F\u27E7
diagnostics-no-probes = \u27E6N\xF6 \xEBxt\xEBr\xF1\xE5l \u015F\xEBrv\xEF\xE7\xEB pr\xF6b\xEB\u015F \xE5r\xEB \xE7\xF6\xF1f\xEFg\xFCr\xEBd.\u27E7
diagnostics-probe = \u27E6S\xEBrv\xEF\xE7\xEB\u27E7
diagnostics-update-source = \u27E6Upd\xE5t\xEB \u015F\xF6\xFCr\xE7\xEB \xE7\xF6\xF1f\xEFg\xFCr\xEBd\u27E7
diagnostics-update-manifest-url = \u27E6S\xEFg\xF1\xEBd m\xE5\xF1\xEFf\xEB\u015Ft URL\u27E7
diagnostics-update-artifact-url = \u27E6Art\xEFf\xE5\xE7t URL \xF6\xF1 d\xE5\xEBm\xF6\xF1 h\xF6\u015Ft\u27E7
diagnostics-update-source-exclusive = \u27E6U\u015F\xEB \xEB\xEFth\xEBr \u015F\xEFg\xF1\xEBd m\xE5\xF1\xEFf\xEB\u015Ft JSON \xF6r \xE5 m\xE5\xF1\xEFf\xEB\u015Ft URL, \xF1\xF6t b\xF6th.\u27E7
diagnostics-update-artifact-exclusive = \u27E6U\u015F\xEB \xEB\xEFth\xEBr \xE5\xF1 \xE5rt\xEFf\xE5\xE7t p\xE5th \xF6r \xE5\xF1 \xE5rt\xEFf\xE5\xE7t URL, \xF1\xF6t b\xF6th.\u27E7
diagnostics-support-prepare = \u27E6Pr\xEBp\xE5r\xEB r\xEBd\xE5\xE7t\xEBd b\xFC\xF1dl\xEB\u27E7
diagnostics-support-preview = \u27E6R\xEBd\xE5\xE7t\xEBd b\xFC\xF1dl\xEB pr\xEBv\xEF\xEBw\u27E7
diagnostics-support-digest = \u27E6D\xEFg\xEB\u015Ft (SHA-384)\u27E7
diagnostics-support-artifacts = \u27E6Art\xEFf\xE5\xE7t\u015F\u27E7
diagnostics-support-redactions = \u27E6R\xEBd\xE5\xE7t\xEF\xF6\xF1\u015F\u27E7
diagnostics-support-ready = \u27E6R\xEB\xE5d\xFD f\xF6r \xE5ppr\xF6v\xE5l\u27E7
diagnostics-support-reviewer = \u27E6R\xEBv\xEF\xEBw\xEBr\u27E7
diagnostics-support-reviewer-required = \u27E6E\xF1t\xEBr th\xEB r\xEBv\xEF\xEBw\xEBr \xEFd\xEB\xF1t\xEFf\xEF\xEBr b\xEBf\xF6r\xEB wr\xEFt\xEF\xF1g th\xEB b\xFC\xF1dl\xEB.\u27E7
diagnostics-support-write = \u27E6Wr\xEFt\xEB \xE5ppr\xF6v\xEBd b\xFC\xF1dl\xEB\u27E7
diagnostics-support-written = \u27E6Appr\xF6v\xEBd b\xFC\xF1dl\xEB wr\xEFtt\xEB\xF1\u27E7
diagnostics-support-output = \u27E6O\xFCtp\xFCt d\xEFr\xEB\xE7t\xF6r\xFD\u27E7
diagnostics-support-manifest = \u27E6M\xE5\xF1\xEFf\xEB\u015Ft p\xE5th\u27E7
diagnostics-support-preview-ready = \u27E6S\xFCpp\xF6rt b\xFC\xF1dl\xEB pr\xEBv\xEF\xEBw pr\xEBp\xE5r\xEBd f\xF6r r\xEBv\xEF\xEBw.\u27E7
diagnostics-support-preview-required = \u27E6Pr\xEBp\xE5r\xEB \xE5 r\xEBd\xE5\xE7t\xEBd \u015F\xFCpp\xF6rt b\xFC\xF1dl\xEB b\xEBf\xF6r\xEB wr\xEFt\xEF\xF1g \xEFt.\u27E7
diagnostics-support-written-ready = \u27E6Appr\xF6v\xEBd \u015F\xFCpp\xF6rt b\xFC\xF1dl\xEB wr\xEFtt\xEB\xF1 t\xF6 th\xEB \u015Ft\xE5t\xEB d\xEFr\xEB\xE7t\xF6r\xFD.\u27E7
settings-kind = \u27E6K\xEF\xF1d\u27E7
settings-default = \u27E6D\xEB\u0192\xE5\xFCl\u0163\u27E7
settings-no-changes = \u27E6\xC7\u0127\xE5\xF1\u011D\xEB \xE5\u0163 \u013C\xEB\xE5\u015F\u0163 \xF6\xF1\xEB \u015F\xEB\u0163\u0163\xEF\xF1\u011D \u0180\xEB\u0192\xF6\u0155\xEB \u015F\u0163\xE5\u011D\xEF\xF1\u011D.\u27E7
settings-invalid-value = \u27E6\xCF\xF1v\xE5\u013C\xEFd v\xE5\u013C\xFC\xEB \u0192\xF6\u0155\u27E7 { $key }\u27E6.\u27E7
settings-staged = \u27E6S\u0163\xE5\u011D\xEBd v\xE5\u013C\xFC\xEB:\u27E7 { $value }
transfer-id = \u27E6\u0162\u0155\xE5\xF1\u015F\u0192\xEB\u0155 \xCF\u0110\u27E7
transfer-state = \u27E6\u015E\u0163\xE5\u0163\xEB\u27E7
transfer-progress = \u27E6Pr\xF6\u011D\u0155\xEB\u015F\u015F\u27E7
diagnostics-none = \u27E6N\xF6 \xEB\xF1\u0163\u0155\xEF\xEB\u015F \xE5v\xE5\xEF\u013C\xE5\u0180\u013C\xEB.\u27E7
plugin-fuel-header = \u27E6F\xFC\xEB\u013C\u27E7
plan-stale = \u27E6\xCF\xF1p\xFC\u0163\u015F \xE7\u0127a\xF1\u011D\xEB\u0111 \u0175\u0127\xEF\u013C\xEB p\u013C\xE5\xF1\xF1\xEF\xF1\u011D; p\u013C\xE5\xF1 \xE5\u011D\xE5\xEF\xF1.\u27E7
radio-card = \xC9xt\xE9rn\xE1l r\xE1d\xEDo m\xF3d\xE9m
radio-card-caption = R\xE1d\xEDo s\xFCbs\xFDst\xE9m \xE1nd c\xF3nf\xEDg\xFCr\xE1t\xED\xF3n

messages-card = \u27E6\u1E40\xEB\u015F\u015F\xE5\u011D\xEB\u015F\u27E7
messages-intro = \u27E6\u015E\xEB\xF1\u0111 \xE5\xE7\u0155\xF6\u015F\u015F \xEB\xF1\u1E7D\xEB\u013C\xF6\u1E55\xEB\u015F \xE5\xFC\u0163\xF6\u0271\xE5\u0163\xEF\xE7\xE5\u013C\u013C\xFD. \xC7\xF6\xF1\u015F\u0163\u0155\xE5\xEF\xF1\xEB\u0111 \xCB0 \u013C\xEF\xF1\u0137\u015F \u024B\xFC\xEB\xFC\xEB \u015F\u0163\xF6\u0155\xEB-\xE5\xF1\u0111-\u0192\xF6\u0155\u0175\xE5\u0155\u0111 \u1E55\xE5\u0155\xE7\xEB\u013C\u015F, \u0180\u0155\xF6\xE5\u0111\u0180\xE5\xF1\u0111 \u013C\xEF\xF1\u0137\u015F \xFC\u015F\xEB \u0111\xEF\u0155\xEB\xE7\u0163 \u015F\u0163\u0155\xEB\xE5\u0271\u015F, \xE5\xF1\u0111 \u0155\xEB\u013C\xE5\xFD\u015F \xE7\xF6\xF1\u1E7D\xEB\u0155\u0163 \u0180\xEB\u0163\u0175\xEB\xEB\xF1 \u0163\u0127\xEB\u0271.\u27E7
messages-local-id = \u27E6\u013B\xF6\xE7\xE5\u013C \xEF\u0111\xEB\xF1\u0163\xEF\u0163\xFD\u27E7
messages-store-location = \u27E6\u015E\u0163\xF6\u0155\xEB-\xE5\xF1\u0111-\u0192\xF6\u0155\u0175\xE5\u0155\u0111 \u013C\xF6\xE7\xE5\u0163\xEF\xF6\xF1\u27E7
messages-store-usage = \u27E6\u015E\u0163\xF6\u0155\xEB-\xE5\xF1\u0111-\u0192\xF6\u0155\u0175\xE5\u0155\u0111 \xFC\u015F\xE5\u011D\xEB\u27E7
messages-destination-label = \u27E6\u0110\xEB\u015F\u0163\xEF\xF1\xE5\u0163\xEF\xF6\xF1\u27E7
messages-body-label = \u27E6\u1E40\xEB\u015F\u015F\xE5\u011D\xEB\u27E7
messages-expiry = \u27E6\u015E\u0163\xF6\u0155\xEB-\xE5\xF1\u0111-\u0192\xF6\u0155\u0175\xE5\u0155\u0111 \xEB\u1E8B\u1E55\xEF\u0155\xFD\u27E7
messages-expiry-label = \u27E6\xCB\u1E8B\u1E55\xEF\u0155\xFD \xF6\u1E7D\xEB\u0155\u0155\xEF\u0111\xEB (\u015F\xEB\xE7\xF6\xF1\u0111\u015F, 0 = \u0111\xEB\u0192\xE5\xFC\u013C\u0163)\u27E7
messages-send = \u27E6\u015E\xEB\xF1\u0111 \u0271\xEB\u015F\u015F\xE5\u011D\xEB\u27E7
messages-required = \u27E6\xCB\xF1\u0163\xEB\u0155 \xE5 \u0111\xEB\u015F\u0163\xEF\xF1\xE5\u0163\xEF\xF6\xF1 \xE5\xF1\u0111 \u0271\xEB\u015F\u015F\xE5\u011D\xEB \u0180\xF6\u0111\xFD \u0180\xEB\u0192\xF6\u0155\xEB \u015F\xEB\xF1\u0111\xEF\xF1\u011D.\u27E7
messages-sent = \u27E6\u1E40\xEB\u015F\u015F\xE5\u011D\xEB\u27E7 { $id } \u27E6\u024B\xFC\xEB\xFC\xEB\u0111 \xF6\u1E7D\xEB\u0155\u27E7 { $envelope }\u27E6.\u27E7
messages-empty = \u27E6\xD1\xF6 \u0271\xEB\u015F\u015F\xE5\u011D\xEB\u015F \xFD\xEB\u0163.\u27E7
messages-caption = \u27E6\xCF\xF1\u0180\xF6\xFC\xF1\u0111, \xF6\xFC\u0163\u0180\xF6\xFC\xF1\u0111, \xE5\xF1\u0111 \u0155\xEB\u013C\xE5\xFD\xEB\u0111 \u0271\xEB\u015F\u015F\xE5\u011D\xEB\u015F\u27E7
messages-direction = \u27E6\u0110\xEF\u0155\xEB\xE7\u0163\xEF\xF6\xF1\u27E7
messages-source = \u27E6\u015E\xF6\xFC\u0155\xE7\xEB\u27E7
messages-destination = \u27E6\u0110\xEB\u015F\u0163\xEF\xF1\xE5\u0163\xEF\xF6\xF1\u27E7
messages-envelope = \u27E6\xCB\xF1\u1E7D\xEB\u013C\xF6\u1E55\xEB\u27E7
messages-status = \u27E6\u015E\u0163\xE5\u0163\xFC\u015F\u27E7
messages-body = \u27E6\u0181\xF6\u0111\xFD\u27E7

diagnostics-fastpath-sessions = [Fast-path tunnels]
diagnostics-fastpath-caption = [Authenticated QUIC sessions]
diagnostics-fastpath-session = [Session]
diagnostics-fastpath-path = [Path]
diagnostics-fastpath-remote = [Remote]
diagnostics-fastpath-tun = [TUN]
diagnostics-fastpath-datagrams = [Datagrams to/from QUIC]

diagnostics-mesh-paths = [Mesh paths]
diagnostics-mesh-paths-caption = [Learned next-hop routes]
diagnostics-mesh-destination = [Destination]
diagnostics-mesh-next-hop = [Next hop]
diagnostics-mesh-interface = [Interface]
diagnostics-mesh-hops = [Hops]
diagnostics-mesh-expires = [Expires (ms)]

diagnostics-resource-transfers = [Resource transfers]
diagnostics-resource-transfers-caption = [Constrained resource progress]
diagnostics-resource-id = [Resource]
diagnostics-resource-direction = [Direction]
diagnostics-resource-state = [State]
diagnostics-resource-progress = [Chunks]
diagnostics-resource-bytes = [Bytes]

diagnostics-telemetry-consent = [Telemetry consent]
diagnostics-telemetry-active = [Active]
diagnostics-telemetry-private = [Private export]
diagnostics-telemetry-public = [Public publication]
diagnostics-telemetry-fields = [Public fields]
diagnostics-telemetry-expires = [Expires (ms)]
diagnostics-telemetry-digest = [Scope digest]
diagnostics-telemetry-enable-private = [Enable private export]
diagnostics-telemetry-enable-public = [Enable public publication]
diagnostics-telemetry-fields-input = [Public fields (comma-separated)]
diagnostics-telemetry-expires-at = [Consent expires (ms)]
diagnostics-telemetry-authorization-expires = [Authorization expires (ms)]
diagnostics-telemetry-step-up = [Owner step-up confirmed]
diagnostics-telemetry-grant = [Grant consent]
diagnostics-telemetry-revoke = [Revoke consent]
diagnostics-telemetry-granted = [Telemetry consent granted]
diagnostics-telemetry-revoked = [Telemetry consent revoked]
diagnostics-telemetry-step-up-required = [Owner step-up confirmation is required]

diagnostics-support-inbox = [Support inbox]
diagnostics-support-inbox-id = [Inbox ID]
diagnostics-support-pending = [Pending bundles]
diagnostics-support-invites = [Active invites]
diagnostics-support-readers = [Authorized readers]

diagnostics-support-recipient = [Recipient reader ID]
diagnostics-support-code = [Verification code]
diagnostics-support-ttl-hours = [Lifetime (hours)]
diagnostics-support-invite-create = [Create invite]
diagnostics-support-invite-created = [Invite created]
diagnostics-support-reader-id = [Reader ID]
diagnostics-support-reader-scopes = [Scopes (comma-separated)]
diagnostics-support-reader-authorize = [Authorize reader]
diagnostics-support-reader-authorized = [Reader authorized]
diagnostics-support-reader-revoke = [Revoke reader]
diagnostics-support-reader-revoked = [Reader revoked]
diagnostics-telemetry-ingest = [Telemetry ingest]
diagnostics-telemetry-ingest-running = [Running]
diagnostics-telemetry-ingest-listen = [Listen]
diagnostics-telemetry-ingest-window = [Window (ms)]
diagnostics-telemetry-ingest-threshold = [Threshold]
diagnostics-telemetry-ingest-requests = [Requests]
diagnostics-telemetry-ingest-accepted = [Accepted]
diagnostics-telemetry-ingest-rejected = [Rejected]

diagnostics-support-bundle-id = [Bundle ID]
diagnostics-support-bundle-list = [List bundles]
diagnostics-support-bundle-read = [Read bundle]
diagnostics-support-bundle-read-state = \u27E6\u0154\xEB\xE5\u0111\u27E7
diagnostics-support-bundle-sender = [Sender]
diagnostics-support-bundle-size = [Size]
diagnostics-support-bundle-envelope = [Agent bundle envelope]
diagnostics-support-bundle-digest = [Digest]
diagnostics-support-bundle-untrusted = [Untrusted content]
diagnostics-support-bundle-tools = [Tool calls allowed]
diagnostics-support-bundle-respond = [Reply allowed]
diagnostics-support-bundle-notice = [Notice]

setup-title = \u27E6\u015E\xEB\u0163 \xFCp \u0163h\xEF\u015F \xF1\xF6d\xEB\u27E7
setup-progress = { $completed }\u27E6 \xF6f \u27E7{ $total }\u27E6 f\xEFr\u015F\u0163 \u015F\u0163\xEBp\u015F \xE7\xF6mpl\xEB\u0163\xEB.\u27E7
setup-done = \u27E6D\xF6\xF1\xEB\u27E7
setup-todo = \u27E6\u0162\xF6 d\xF6\u27E7
setup-step-role = \u27E6\xC7\xF6\xF1f\xEFrm \xFD\xF6\xFCr r\xF6l\xEB \xE5\xF1d pr\xEB\u015F\xEB\u0163\u27E7
setup-step-check = \u27E6R\xFC\xF1 \xE5 \xE7\xF6\xF1\xF1\xEB\xE7\u0163\xEF\xF6\xF1 \xE7h\xEB\xE7k\u27E7
setup-step-contact = \u27E6\xC5dd \xE5 \u0163r\xFC\u015F\u0163\xEBd \xE7\xF6\xF1\u0163\xE5\xE7\u0163\u27E7
setup-step-message = \u27E6\u015E\xEB\xF1d \xFD\xF6\xFCr f\xEFr\u015F\u0163 m\xEB\u015F\u015F\xE5g\xEB\u27E7
setup-open-connect = \u27E6\xD6p\xEB\xF1 \xC7\xF6\xF1\xF1\xEB\xE7\u0163\u27E7
setup-open-people = \u27E6\xD6p\xEB\xF1 P\xEB\xF6pl\xEB\u27E7
setup-open-messages = \u27E6\xD6p\xEB\xF1 m\xEB\u015F\u015F\xE5g\xEB\u015F\u27E7
setup-run-check = \u27E6\xC7h\xEB\xE7k \xF1\xF6w\u27E7
setup-dismiss = \u27E6H\xEFd\xEB \u015F\xEB\u0163\xFCp g\xFC\xEFd\xEB\u27E7
setup-dismissed = \u27E6\u015E\xEB\u0163\xFCp g\xFC\xEFd\xEB h\xEFdd\xEB\xF1.\u27E7
setup-show = \u27E6\u015Eh\xF6w \u015F\xEB\u0163\xFCp g\xFC\xEFd\xEB\u27E7
setup-shown = \u27E6\u015E\xEB\u0163\xFCp g\xFC\xEFd\xEB \u015Fh\xF6w\xF1.\u27E7

connection-check-title = \u27E6\xC7h\xEB\xE7k \xE7\xF6\xF1\xF1\xEB\xE7\u0163\xEF\xF6\xF1\u27E7
connection-check-run = \u27E6\xC7h\xEB\xE7k \xE7\xF6\xF1\xF1\xEB\xE7\u0163\xEF\xF6\xF1\u27E7
connection-check-intro = \u27E6R\xFC\xF1\u015F r\xEB\xE5d-\xF6\xF1l\xFD \xE7h\xEB\xE7k\u015F \xE5g\xE5\xEF\xF1\u015F\u0163 \xE7\xFCrr\xEB\xF1\u0163 d\xE5\xEBm\xF6\xF1 d\xEF\xE5g\xF1\xF6\u015F\u0163\xEF\xE7\u015F. \xD1\xF6\u0163h\xEF\xF1g \xEF\u015F \xE7h\xE5\xF1g\xEBd \xF6r r\xEBp\xE5\xEFr\xEBd \xE5\xFC\u0163\xF6m\xE5\u0163\xEF\xE7\xE5ll\xFD.\u27E7
connection-check-done = \u27E6Connection check complete: { $actions } items need action, { $notices } notes.\u27E7
connection-check-summary-ok = \u27E6\xCBv\xEBr\xFD\u0163h\xEF\xF1g \xE7h\xEB\xE7k\xEBd l\xF6\xF6k\u015F r\xEB\xE5d\xFD.\u27E7
connection-check-summary-notices = \u27E6No blocking problems found, but review { $notices } notes.\u27E7
connection-check-summary-actions = \u27E6{ $actions } items need attention. Open the relevant surface below.\u27E7
check-open-surface = \u27E6\xD6p\xEB\xF1\u27E7
check-status-failed = \u27E6\xD1\xF6d\xEB \u015F\u0163\xE5\u0163\xFC\u015F \xE7\xF6\xFCld \xF1\xF6\u0163 b\xEB r\xEB\xE5d. \xD6p\xEB\xF1 D\xEF\xE5g\xF1\xF6\u015F\u0163\xEF\xE7\u015F \xE5\xF1d \xE7h\xEB\xE7k \u0163h\xEB d\xE5\xEBm\xF6\xF1 l\xF6g\u015F.\u27E7
check-suite-ok = \u27E6\xC7r\xFDp\u0163\xF6 \u015F\xFC\xEF\u0163\xEB \u27E7{ $suite }\u27E6 \xEF\u015F \u27E7{ $state }\u27E6.\u27E7
check-suite-action = \u27E6\xC7r\xFDp\u0163\xF6 \u015F\xFC\xEF\u0163\xEB \u27E7{ $suite }\u27E6 \xEF\u015F \u27E7{ $state }\u27E6; r\xEBv\xEF\xEBw \u015F\xFC\xEF\u0163\xEB \u015F\u0163\xE5\u0163\xFC\u015F b\xEBf\xF6r\xEB r\xEBl\xFD\xEF\xF1g \xF6\xF1 \u0163h\xEB \xF1\xF6d\xEB.\u27E7
check-duty-cycle-ok = \u27E6\xC5\xEFr\u0163\xEFm\xEB d\xFC\u0163\xFD \xE7\xFD\xE7l\xEB \xEF\u015F \xE7\xF6mpl\xEF\xE5\xF1\u0163 (\u27E7{ $utilization }\u27E6% \xFC\u0163\xEFl\xEFz\xEBd).\u27E7
check-duty-cycle-action = \u27E6\xC5\xEFr\u0163\xEFm\xEB d\xFC\u0163\xFD \xE7\xFD\xE7l\xEB \xEF\u015F \xF1\xF6\u0163 \xE7\xF6mpl\xEF\xE5\xF1\u0163 (\u27E7{ $utilization }\u27E6% \xFC\u0163\xEFl\xEFz\xEBd). R\xEBv\xEF\xEBw p\xF6l\xEF\xE7\xFD \xE5\xF1d r\xE5d\xEF\xF6 \u015F\xEB\u0163\u0163\xEF\xF1g\u015F.\u27E7
check-doctor-ok = \u27E6D\xF6\xE7\u0163\xF6r r\xEBp\xF6r\u0163\u015F \xE5 h\xEB\xE5l\u0163h\xFD d\xE5\xEBm\xF6\xF1 \u015F\u0163\xE5\u0163\xEB.\u27E7
check-doctor-action = \u27E6D\xF6\xE7\u0163\xF6r f\xF6\xFC\xF1d \xEF\u015F\u015F\xFC\xEB\u015F \u0163h\xE5\u0163 m\xE5\xFD \xF1\xEB\xEBd \xEF\xF1\u015Fp\xEB\xE7\u0163\xEF\xF6\xF1 \xF6r r\xEBp\xE5\xEFr.\u27E7
check-doctor-unavailable = \u27E6D\xF6\xE7\u0163\xF6r \xF6\xFC\u0163p\xFC\u0163 w\xE5\u015F \xFC\xF1\xE5v\xE5\xEFl\xE5bl\xEB. \xD6p\xEB\xF1 D\xEF\xE5g\xF1\xF6\u015F\u0163\xEF\xE7\u015F \u0163\xF6 \xEF\xF1\u015Fp\xEB\xE7\u0163 \xEF\u0163 d\xEFr\xEB\xE7\u0163l\xFD.\u27E7
check-leak-ok = \u27E6L\xEB\xE5k \u0163\xEB\u015F\u0163 p\xE5\u015F\u015F\xEBd \xE5ll \u27E7{ $total }\u27E6 \xE7h\xEB\xE7k\u015F.\u27E7
check-leak-action = \u27E6L\xEB\xE5k \u0163\xEB\u015F\u0163 f\xE5\xEFl\xEBd: \u27E7{ $failed }\u27E6. R\xEBv\xEF\xEBw D\xD1\u015E, r\xF6\xFC\u0163\xEB, \xE5\xF1d k\xEFll-\u015Fw\xEF\u0163\xE7h \u015F\xEB\u0163\u0163\xEF\xF1g\u015F.\u27E7
check-leak-unavailable = \u27E6L\xEB\xE5k \u0163\xEB\u015F\u0163 \xF6\xFC\u0163p\xFC\u0163 w\xE5\u015F \xFC\xF1\xE5v\xE5\xEFl\xE5bl\xEB. R\xFC\xF1 \u0163h\xEB l\xEB\xE5k \u0163\xEB\u015F\u0163 \xEF\xF1 D\xEF\xE5g\xF1\xF6\u015F\u0163\xEF\xE7\u015F.\u27E7
check-peers-empty = \u27E6\xD1\xF6 \xE5\xE7\u0163\xEFv\xEB p\xEB\xEBr\u015F \xFD\xEB\u0163. \u015Eh\xE5r\xEB \xFD\xF6\xFCr \xE7\xF6\xF1\u0163\xE5\xE7\u0163 l\xEF\xF1k \xF6r \xE5dd \xE5 p\xEB\xEBr \u0163\xF6 \xE7\xF6\xF1\xF1\xEB\xE7\u0163.\u27E7
check-path-empty = { $count }\u27E6 \xE5\xE7\u0163\xEFv\xEB p\xEB\xEBr\u015F \xEBx\xEF\u015F\u0163, b\xFC\u0163 \xF1\xF6 l\xEFv\xEB p\xE5\u0163h h\xE5\u015F b\xEB\xEB\xF1 \xF6b\u015F\xEBrv\xEBd \xFD\xEB\u0163.\u27E7
check-peers-ok = { $count }\u27E6 \xE5\xE7\u0163\xEFv\xEB p\xEB\xEBr\u015F w\xEF\u0163h \u27E7{ $paths }\u27E6 l\xEF\u1E7D\xEB p\xE5\u0163h\u015F.\u27E7
check-telemetry-on = \u27E6\u0162\xEBl\xEBm\xEB\u0163r\xFD \u015Fh\xE5r\xEF\xF1g \xEF\u015F \xEB\xF1\xE5bl\xEBd. R\xEBv\xEF\xEBw \xE5\xF1d r\xEBv\xF6k\xEB \xEF\u0163 \xEFf \xFD\xF6\xFC d\xEFd \xF1\xF6\u0163 \xEF\xF1\u0163\xEB\xF1d \u0163\xF6 \u015Fh\xE5r\xEB.\u27E7
check-telemetry-off = \u27E6\u0162\xEBl\xEBm\xEB\u0163r\xFD \xEF\u015F \xF6ff \xE5\xF1d \xF1\xF6 \u015Fh\xE5r\xEF\xF1g \xEF\u015F \xE5\xE7\u0163\xEFv\xEB.\u27E7
check-routing = \u27E6\xC7\xFCrr\xEB\xF1\u0163 r\xF6\xFC\u0163\xEF\xF1g pr\xF6f\xEFl\xEB: \u27E7{ $profile }\u27E6.\u27E7

privacy-summary-title = \u27E6Pr\xEFv\xE5\xE7\xFD \xE5\xF1d \u015Fh\xE5r\xEF\xF1g \u015F\xFCmm\xE5r\xFD\u27E7
privacy-summary-intro = \u27E6\xC5 r\xEB\xE5d-\xF6\xF1l\xFD \xF6v\xEBrv\xEF\xEBw \xF6f \u0163h\xEB \u015F\xEB\u0163\u0163\xEF\xF1g\u015F m\xF6\u015F\u0163 l\xEFk\xEBl\xFD \u0163\xF6 \xEBxp\xF6\u015F\xEB d\xE5\u0163\xE5. \xDC\u015F\xEB \u0163h\xEB l\xEF\xF1k\u015F \u0163\xF6 r\xEBv\xEF\xEBw \xF6r \xE7h\xE5\xF1g\xEB \u0163h\xEBm.\u27E7
privacy-telemetry = \u27E6\u0162\xEBl\xEBm\xEB\u0163r\xFD\u27E7
privacy-kill-switch = \u27E6VP\xD1 k\xEFll \u015Fw\xEF\u0163\xE7h\u27E7
privacy-routing = \u27E6R\xF6\xFC\u0163\xEF\xF1g pr\xF6f\xEFl\xEB\u27E7
privacy-dht = \u27E6DH\u0162 d\xEF\u015F\xE7\xF6v\xEBr\xFD\u27E7
privacy-resolver = \u27E6R\xEB\u015F\xF6lv\xEBr\u27E7
privacy-support = \u27E6\u015E\xFCpp\xF6r\u0163 \u015Fh\xE5r\xEF\xF1g\u27E7
privacy-on = \u27E6\xD6\xF1\u27E7
privacy-off = \u27E6\xD6ff\u27E7
privacy-unknown = \u27E6\xD1\xF6\u0163 r\xEBp\xF6r\u0163\xEBd\u27E7
privacy-support-value = \u27E6{ $pending } pending bundles, { $readers } authorized readers\u27E7
privacy-open-diagnostics = \u27E6R\xEBv\xEF\xEBw \xEF\xF1 D\xEF\xE5g\xF1\xF6\u015F\u0163\xEF\xE7\u015F\u27E7
privacy-open-network = \u27E6R\xEBv\xEF\xEBw \xEF\xF1 \xD1\xEB\u0163w\xF6rk\u27E7
privacy-open-connect = \u27E6R\xEBv\xEF\xEBw \xEF\xF1 \xC7\xF6\xF1\xF1\xEB\xE7\u0163\u27E7

people-title = \u27E6P\xEB\xF6pl\xEB\u27E7
people-intro = \u27E6K\xEB\xEBp fr\xEF\xEB\xF1dl\xFD \xF1\xE5m\xEB\u015F f\xF6r \u0163h\xEB p\xEB\xEBr\u015F \xFD\xF6\xFC \u0163\xE5lk \u0163\xF6 \xE5\xF1d \xE7\xF6mp\xE5r\xEB \xE5 \u015F\xE5f\xEB\u0163\xFD \xF1\xFCmb\xEBr \xF6\xFC\u0163 \xF6f b\xE5\xF1d b\xEBf\xF6r\xEB m\xE5rk\xEF\xF1g \xE5 \xE7\xF6\xF1\u0163\xE5\xE7\u0163 v\xEBr\xEFf\xEF\xEBd. \xC7\xF6\xF1\u0163\xE5\xE7\u0163\u015F \xE5\xF1d v\xEBr\xEFf\xEF\xE7\xE5\u0163\xEF\xF6\xF1 \xE5r\xEB l\xF6\xE7\xE5l \xE5\xEFd\u015F \xE5\xF1d \xF1\xEBv\xEBr gr\xE5\xF1\u0163 \xE7\xE5p\xE5b\xEFl\xEF\u0163\xEF\xEB\u015F \xE5\xFC\u0163\xF6m\xE5\u0163\xEF\xE7\xE5ll\xFD.\u27E7
people-your-link = \u27E6\xDD\xF6\xFCr \xE7\xF6\xF1\u0163\xE5\xE7\u0163 l\xEF\xF1k\u27E7
contact-link-copy = \u27E6\xC7\xF6p\xFD l\xEF\xF1k\u27E7
contact-link-copied = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 l\xEF\xF1k \xE7\xF6p\xEF\xEBd.\u27E7
contact-link-copy-unavailable = \u27E6\xC7l\xEFpb\xF6\xE5rd \xEF\u015F \xF1\xF6\u0163 \xE5v\xE5\xEFl\xE5bl\xEB \xEF\xF1 \u0163h\xEF\u015F \xE7\xF6\xF1\u0163\xEBx\u0163.\u27E7
people-link-explainer = \u27E6\xC5 \xE7\xF6\xF1\u0163\xE5\xE7\u0163 l\xEF\xF1k \xF6\xF1l\xFD \u015Fh\xE5r\xEB\u015F \xFD\xF6\xFCr \xEB\xF1dp\xF6\xEF\xF1\u0163 \xEFd\xEB\xF1\u0163\xEFf\xEF\xEBr \xE5\xF1d d\xEF\u015Fpl\xE5\xFD \xF1\xE5m\xEB. \xC5\xF1\xFD\xF6\xF1\xEB \xE7\xE5\xF1 \xE7r\xEB\xE5\u0163\xEB \xE5 l\xEF\xF1k \xE7l\xE5\xEFm\xEF\xF1g \xE5\xF1\xFD \xF1\xE5m\xEB, \u015F\xF6 \xE7\xF6mp\xE5r\xEB \u0163h\xEB \u015F\xE5f\xEB\u0163\xFD \xF1\xFCmb\xEBr \xE5f\u0163\xEBr \xE7\xF6\xF1\xF1\xEB\xE7\u0163\xEF\xF1g.\u27E7
people-link-unavailable = \u27E6\xDD\xF6\xFCr l\xF6\xE7\xE5l \xEB\xF1dp\xF6\xEF\xF1\u0163 \xEFd\xEB\xF1\u0163\xEFf\xEF\xEBr \xEF\u015F \xF1\xF6\u0163 \xE5v\xE5\xEFl\xE5bl\xEB \xFD\xEB\u0163. \u015E\xEB\xF1d \xF6r r\xEB\xE7\xEB\xEFv\xEB \xE5 m\xEB\u015F\u015F\xE5g\xEB f\xEFr\u015F\u0163, \u0163h\xEB\xF1 r\xEB\u0163\xFCr\xF1 h\xEBr\xEB f\xF6r \xFD\xF6\xFCr \xE7\xF6\xF1\u0163\xE5\xE7\u0163 l\xEF\xF1k.\u27E7
contact-add-link-label = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 l\xEF\xF1k \xF6r p\xEB\xEBr \xEFd\xEB\xF1\u0163\xEFf\xEF\xEBr\u27E7
contact-add-link-placeholder = \u27E6P\xE5\u015F\u0163\xEB p2p://\xE7\xF6\xF1\u0163\xE5\xE7\u0163?... \xF6r \xE5 p\xEB\xEBr \xEFd\xEB\xF1\u0163\xEFf\xEF\xEBr\u27E7
contact-add-petname-label = \u27E6Fr\xEF\xEB\xF1dl\xFD \xF1\xE5m\xEB (\xF6p\u0163\xEF\xF6\xF1\xE5l)\u27E7
contact-add-petname-placeholder = \u27E6\xEB.g. M\xEFr\xE5\u2019\u015F l\xE5p\u0163\xF6p\u27E7
contact-add-button = \u27E6\xC5dd \xE7\xF6\xF1\u0163\xE5\xE7\u0163\u27E7
contact-added = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 \xE5dd\xEBd. V\xEBr\xEFf\xFD \u0163h\xEB \u015F\xE5f\xEB\u0163\xFD \xF1\xFCmb\xEBr b\xEBf\xF6r\xEB m\xE5rk\xEF\xF1g \xEF\u0163 v\xEBr\xEFf\xEF\xEBd.\u27E7
contact-updated = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 \xFCpd\xE5\u0163\xEBd.\u27E7
contact-limit = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 l\xEFm\xEF\u0163 r\xEB\xE5\xE7h\xEBd (4096).\u27E7
contacts-empty = \u27E6\xD1\xF6 \xE7\xF6\xF1\u0163\xE5\xE7\u0163\u015F \xFD\xEB\u0163. \xC5dd \u015F\xF6m\xEB\xF6\xF1\xEB w\xEF\u0163h \u0163h\xEB\xEFr \xE7\xF6\xF1\u0163\xE5\xE7\u0163 l\xEF\xF1k \xF6r p\xEB\xEBr \xEFd\xEB\xF1\u0163\xEFf\xEF\xEBr.\u27E7
contact-card-label = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 \u27E7{ $name }
contact-verified = \u27E6V\xEBr\xEFf\xEF\xEBd\u27E7
contact-unverified = \u27E6\xDC\xF1v\xEBr\xEFf\xEF\xEBd\u27E7
contact-blocked = \u27E6Bl\xF6\xE7k\xEBd l\xF6\xE7\xE5ll\xFD \u2014 \u015F\xEB\xF1d\xEF\xF1g \u0163\xF6 \u0163h\xEF\u015F p\xEB\xEBr \xEF\u015F r\xEBf\xFC\u015F\xEBd \xEF\xF1 \u0163h\xEF\u015F \xDC\xCF \xE5\xF1d \u0163h\xEB\xEFr m\xEB\u015F\u015F\xE5g\xEB\u015F \xE5r\xEB h\xEFdd\xEB\xF1 h\xEBr\xEB. \u0162h\xEF\u015F \xEF\u015F \xF1\xF6\u0163 \xE5 \xF1\xEB\u0163w\xF6rk-l\xEBv\xEBl bl\xF6\xE7k.\u27E7
contact-claimed-name = \u27E6\xC7l\xE5\xEFm\xEBd \xF1\xE5m\xEB: \u27E7{ $name }\u27E6 (\xFC\xF1v\xEBr\xEFf\xEF\xEBd).\u27E7
contact-message = \u27E6M\xEB\u015F\u015F\xE5g\xEB \u27E7{ $name }
contact-message-action = \u27E6M\xEB\u015F\u015F\xE5g\xEB\u27E7
contact-message-ready = \u27E6R\xEB\xE5d\xFD \u0163\xF6 m\xEB\u015F\u015F\xE5g\xEB \u27E7{ $name }\u27E6.\u27E7
contact-verify-action = \u27E6V\xEBr\xEFf\xFD \u27E7{ $name }
contact-unverify-action = \u27E6\xDC\xF1v\xEBr\xEFf\xFD \u27E7{ $name }
contact-verify = \u27E6M\xE5rk v\xEBr\xEFf\xEF\xEBd\u27E7
contact-unverify = \u27E6M\xE5rk \xFC\xF1v\xEBr\xEFf\xEF\xEBd\u27E7
contact-block-action = \u27E6Bl\xF6\xE7k \u27E7{ $name }
contact-unblock-action = \u27E6\xDC\xF1bl\xF6\xE7k \u27E7{ $name }
contact-block = \u27E6Bl\xF6\xE7k\u27E7
contact-unblock = \u27E6\xDC\xF1bl\xF6\xE7k\u27E7
contact-remove-action = \u27E6R\xEBm\xF6v\xEB \u27E7{ $name }
contact-remove = \u27E6R\xEBm\xF6v\xEB\u27E7
contact-marked-verified = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 m\xE5rk\xEBd v\xEBr\xEFf\xEF\xEBd l\xF6\xE7\xE5ll\xFD.\u27E7
contact-marked-unverified = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 m\xE5rk\xEBd \xFC\xF1v\xEBr\xEFf\xEF\xEBd.\u27E7
contact-blocked-notice = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 bl\xF6\xE7k\xEBd l\xF6\xE7\xE5ll\xFD.\u27E7
contact-unblocked-notice = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 \xFC\xF1bl\xF6\xE7k\xEBd.\u27E7
contact-removed = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 r\xEBm\xF6v\xEBd.\u27E7
contact-blocked-send = \u27E6\u0162h\xEF\u015F \xE7\xF6\xF1\u0163\xE5\xE7\u0163 \xEF\u015F bl\xF6\xE7k\xEBd l\xF6\xE7\xE5ll\xFD. \xDC\xF1bl\xF6\xE7k \u0163h\xEBm b\xEBf\xF6r\xEB \u015F\xEB\xF1d\xEF\xF1g \xE5 m\xEB\u015F\u015F\xE5g\xEB.\u27E7
safety-calculating = \u27E6\xC7\xE5l\xE7\xFCl\xE5\u0163\xEF\xF1g \u015F\xE5f\xEB\u0163\xFD \xF1\xFCmb\xEBr\u2026\u27E7
safety-unavailable = \u27E6\u015E\xE5f\xEB\u0163\xFD \xF1\xFCmb\xEBr \xFC\xF1\xE5v\xE5\xEFl\xE5bl\xEB \xEF\xF1 \u0163h\xEF\u015F \xE7\xF6\xF1\u0163\xEBx\u0163.\u27E7
safety-local-missing = \u27E6\xC5dd \xE5 l\xF6\xE7\xE5l \xEFd\xEB\xF1\u0163\xEFf\xEF\xEBr b\xEBf\xF6r\xEB \xE7\xF6mp\xE5r\xEF\xF1g.\u27E7
safety-number-label = \u27E6\u015E\xE5f\xEB\u0163\xFD \xF1\xFCmb\xEBr\u27E7
safety-number-explainer = \u27E6\xC7\xF6mp\xE5r\xEB \u0163h\xEF\u015F \xF1\xFCmb\xEBr w\xEF\u0163h \u0163h\xEB \xF6\u0163h\xEBr p\xEBr\u015F\xF6\xF1 \xF6v\xEBr \xE5 \u015F\xEBp\xE5r\xE5\u0163\xEB \u0163r\xFC\u015F\u0163\xEBd \xE7h\xE5\xF1\xF1\xEBl. M\xE5rk\xEF\xF1g v\xEBr\xEFf\xEF\xEBd \xEF\u015F \xE5 l\xF6\xE7\xE5l r\xEBm\xEF\xF1d\xEBr \xF6\xF1l\xFD; \xEF\u0163 d\xF6\xEB\u015F \xF1\xF6\u0163 \xE7h\xE5\xF1g\xEB k\xEB\xFD\u015F \xF6r gr\xE5\xF1\u0163 \xE5\xFC\u0163h\xF6r\xEF\u0163\xFD.\u27E7
contact-label = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 \u27E7{ $name }

profiles-title = \u27E6\u015E\xE5v\xEBd \xE7\xF6\xF1\xF1\xEB\xE7\u0163\xEF\xF6\xF1 pr\xF6f\xEFl\xEB\u015F\u27E7
profiles-intro = \u27E6\u015E\xE5v\xEB \xF1\xE5m\xEBd \u0162\xD6ML p\xE5\u0163\xE7h\xEB\u015F f\xF6r \u015F\xEB\u0163\xFCp\u015F \xFD\xF6\xFC r\xEB\xFC\u015F\xEB. L\xF6\xE5d\xEF\xF1g \xE5 pr\xF6f\xEFl\xEB \xF6\xF1l\xFD f\xEFll\u015F \u0163h\xEB \xD1\xEB\u0163w\xF6rk dr\xE5f\u0163; \xFD\xF6\xFC m\xFC\u015F\u0163 \u015F\u0163\xEFll pl\xE5\xF1, r\xEBv\xEF\xEBw, \xE7\xF6\xF1f\xEFrm, \xE5\xF1d \xE5ppl\xFD \xEF\u0163.\u27E7
profiles-empty = \u27E6\xD1\xF6 \u015F\xE5v\xEBd pr\xF6f\xEFl\xEB\u015F \xFD\xEB\u0163. \xC7\xF6\xF1f\xEFg\xFCr\xEB \xE5 dr\xE5f\u0163 b\xEBl\xF6w \xE5\xF1d \u015F\xE5v\xEB \xEF\u0163 w\xEF\u0163h \xE5 \xF1\xE5m\xEB.\u27E7
profile-card-label = \u27E6\u015E\xE5v\xEBd pr\xF6f\xEFl\xEB \u27E7{ $name }
profile-show-patch = \u27E6\u015Eh\xF6w \u0162\xD6ML p\xE5\u0163\xE7h\u27E7
profile-load-action = \u27E6L\xF6\xE5d \u27E7{ $name }\u27E6 \xEF\xF1\u0163\xF6 \u0163h\xEB dr\xE5f\u0163\u27E7
profile-load = \u27E6L\xF6\xE5d \xEF\xF1\u0163\xF6 dr\xE5f\u0163\u27E7
profile-delete-action = \u27E6D\xEBl\xEB\u0163\xEB pr\xF6f\xEFl\xEB \u27E7{ $name }
profile-delete = \u27E6D\xEBl\xEB\u0163\xEB\u27E7
profile-loaded = \u27E6L\xF6\xE5d\xEBd pr\xF6f\xEFl\xEB \u27E7{ $name }\u27E6 \xEF\xF1\u0163\xF6 \u0163h\xEB \xD1\xEB\u0163w\xF6rk dr\xE5f\u0163. Pl\xE5\xF1 \xE7\xF6\xF1f\xEFg\xFCr\xE5\u0163\xEF\xF6\xF1 \u0163\xF6 r\xEBv\xEF\xEBw \xEF\u0163 b\xEBf\xF6r\xEB \xE5ppl\xFD\xEF\xF1g.\u27E7
profile-deleted = \u27E6Pr\xF6f\xEFl\xEB \u27E7{ $name }\u27E6 d\xEBl\xEB\u0163\xEBd.\u27E7
profile-name-label = \u27E6Pr\xF6f\xEFl\xEB \xF1\xE5m\xEB\u27E7
profile-name-placeholder = \u27E6\xEB.g. \u0162r\xE5v\xEBl pr\xEFv\xE5\u0163\xEB\u27E7
profile-description-label = \u27E6D\xEB\u015F\xE7r\xEFp\u0163\xEF\xF6\xF1 (\xF6p\u0163\xEF\xF6\xF1\xE5l)\u27E7
profile-save = \u27E6\u015E\xE5v\xEB \xE7\xFCrr\xEB\xF1\u0163 dr\xE5f\u0163 \xE5\u015F pr\xF6f\xEFl\xEB\u27E7
profile-saved = \u27E6Pr\xF6f\xEFl\xEB \u27E7{ $name }\u27E6 \u015F\xE5v\xEBd.\u27E7
profile-updated = \u27E6Pr\xF6f\xEFl\xEB \u27E7{ $name }\u27E6 \xFCpd\xE5\u0163\xEBd.\u27E7
profile-limit = \u27E6Pr\xF6f\xEFl\xEB l\xEFm\xEF\u0163 r\xEB\xE5\xE7h\xEBd (32).\u27E7

privacy-offline-pause = \u27E6\xD6ffl\xEF\xF1\xEB p\xE5\xFC\u015F\xEB\u27E7
pause-title = \u27E6\xD6ffl\xEF\xF1\xEB p\xE5\xFC\u015F\xEB\u27E7
pause-intro = \u27E6P\xE5\xFC\u015F\xEF\xF1g \u015F\u0163\xF6ps l\xEFv\xEB fr\xE5m\xEB \u0163r\xE5\xF1\u015Fp\xF6r\u0163 \xE5\xF1d \xE7l\xEB\xE5r\u015F \xE5\xE7\u0163\xEFv\xEB f\xE5\u015F\u0163-p\xE5\u0163h \xE5\xF1d m\xEB\u015Fh-l\xEF\xF1k \u015F\xEB\u015F\u015F\xEF\xF6\xF1\u015F wh\xEFl\xEB l\xF6\xE7\xE5l \xE5dm\xEF\xF1\xEF\u015F\u0163r\xE5\u0163\xEF\xF6\xF1 \u015F\u0163\xE5\xFD\u015F \xE5v\xE5\xEFl\xE5bl\xEB. \u0162h\xEB p\xE5\xFC\u015F\xEB r\xEB\xE5\u015F\xF6\xF1 \xEF\u015F p\xEBr\u015F\xEF\u015F\u0163\xEBd \u015F\xF6 \xE5 \xE7r\xE5\u015Fh \xF6r r\xEB\u015F\u0163\xE5r\u0163 \xE7\xE5\xF1\xF1\xF6\u0163 \u015F\xEFl\xEB\xF1\u0163l\xFD r\xEB\u015F\xFCm\xEB \u0163r\xE5ff\xEF\xE7.\u27E7
pause-status-paused = \u27E6P\xE5\xFC\u015F\xEBd: { $reason }\u27E7
pause-status-online = \u27E6\xD6\xF1l\xEF\xF1\xEB\u27E7
pause-reason-label = \u27E6P\xE5\xFC\u015F\xEB r\xEB\xE5\u015F\xF6\xF1\u27E7
pause-reason-placeholder = \u27E6\xEB.g. m\xE4\xEF\xF1\u0163\xEB\xF1\xE5\xF1\xE7\xEB\u27E7
pause-reason-required = \u27E6\xCB\xF1\u0163\xEBr \xE5 \u015Fh\xF6rt r\xEB\xE5\u015F\xF6\xF1 b\xEBf\xF6r\xEB p\xE5\xFC\u015F\xEF\xF1g.\u27E7
pause-action = \u27E6P\xE5\xFC\u015F\xEB \xF1\xEB\u0163w\xF6rk\xEF\xF1g\u27E7
pause-resume-action = \u27E6R\xEB\u015F\xFCm\xEB \xF1\xEB\u0163w\xF6rk\xEF\xF1g\u27E7
pause-notice-paused = \u27E6\xD1\xEB\u0163w\xF6rk\xEF\xF1g p\xE5\xFC\u015F\xEBd. L\xF6\xE7\xE5l \xE5dm\xEF\xF1\xEF\u015F\u0163r\xE5\u0163\xEF\xF6\xF1 r\xEBm\xE5\xEF\xF1\u015F \xE5v\xE5\xEFl\xE5bl\xEB.\u27E7
pause-notice-resumed = \u27E6\xD1\xEB\u0163w\xF6rk\xEF\xF1g r\xEB\u015F\xFCm\xEBd.\u27E7

plugins-permissions-card = \u27E6Pl\xFCg\xEF\xF1 \xEF\xF1\u015F\u0163\xE5ll \xE5\xF1d p\xEBrm\xEF\u015F\u015F\xEF\xF6\xF1\u015F\u27E7
plugins-permissions-intro = \u27E6Pl\xFCg\xEF\xF1\u015F \xE5r\xEB d\xEB\xF1\xFD-b\xFD-d\xEBf\xE5\xFCl\u0163 W\xC5\u015E\xCF 0.3 \xE7\xF6mp\xF6\xF1\xEB\xF1\u0163\u015F. \xCF\xF1\u015F\u0163\xE5ll\xE5\u0163\xEF\xF6\xF1 r\xEBq\xFC\xEFr\xEB\u015F \xE5 \u015F\xEFg\xF1\xEBd m\xE5\xF1\xEFf\xEB\u015F\u0163, \xE5 m\xE5\u0163\xE7h\xEF\xF1g \xE5\u0163\u0163\xEB\xF1\xFC\xE5\u0163\xEBd \u0163\xF6k\xEB\xF1, \xE5\xF1d \xE5 r\xF6l\xEB/\xEB\xF1v\xEBl\xF6p\xEB \u0163h\xE5\u0163 \xE5ll\xF6w\u015F \u0163h\xEB pl\xFCg\xEF\xF1 \u015F\xFCrf\xE5\xE7\xEB. \u0162h\xEF\u015F p\xE5g\xEB \xF1\xEBv\xEBr gr\xE5\xF1\u0163\u015F p\xEBrm\xEF\u015F\u015F\xEF\xF6\xF1\u015F b\xFD \xEF\u0163\u015F\xEBlf.\u27E7
plugins-install-guidance = \u27E6\u015E\u0163\xE5g\xEB \u0163h\xEB \u015F\xEFg\xF1\xEBd m\xE5\xF1\xEFf\xEB\u015F\u0163 \xE5\xF1d w\xE5\u015Fm \xE7\xF6mp\xF6\xF1\xEB\xF1\u0163 \xF6\xF1 \u0163h\xEB d\xE5\xEBm\xF6\xF1 h\xF6\u015F\u0163, r\xEBv\xEF\xEBw \u0163h\xEB m\xE5\xF1\xEFf\xEB\u015F\u0163 r\xEB\u015F\xF6\xFCr\xE7\xEB\u015F, \u0163h\xEB\xF1 \xEB\xF1\xE5bl\xEB [pl\xFCg\xEF\xF1\u015F] \xEF\xF1 \xE7\xF6\xF1f\xEFg\xFCr\xE5\u0163\xEF\xF6\xF1 \xE5\xF1d l\xF6\xE5d \u0163h\xEB \xE7\xF6mp\xF6\xF1\xEB\xF1\u0163 w\xEF\u0163h \xEF\u0163\u015F b\xF6\xFC\xF1d \u0163\xF6k\xEB\xF1.\u27E7
plugins-permissions-status = \u27E6Pl\xFCg\xEF\xF1 h\xF6\u015F\u0163\u27E7
plugins-permissions-enabled = \u27E6\xCB\xF1\xE5bl\xEBd\u27E7
plugins-permissions-disabled = \u27E6D\xEF\u015F\xE5bl\xEBd\u27E7
plugins-permissions-unreported = \u27E6\xD1\xF6\u0163 r\xEBp\xF6r\u0163\xEBd\u27E7
plugins-permissions-worlds = \u27E6\xC7\xF6mp\xF6\xF1\xEB\xF1\u0163 w\xF6rld\u015F: HTTP \u015F\xEBr v\xEF\xE7\xEB, HTTP m\xEFddl\xEBw\xE5r\xEB, \xE7h\xE5\u0163, \xE5\xF1d bl\xF6b \u015F\u0163\xF6r\xE5g\xEB.\u27E7
plugins-permissions-limits = \u27E6\xC7\xF6\xF1f\xEFg\xFCr\xEBd r\xEB\u015F\xF6\xFCr\xE7\xEB \xE7\xE5p\u015F\u27E7
plugins-permissions-open-settings = \u27E6R\xEBv\xEF\xEBw pl\xFCg\xEF\xF1 \u015F\xEB\u0163\u0163\xEF\xF1g\u015F\u27E7

workspace-extras-card = \u27E6Sh\xE5r\xEF\xF1g \xE5\xF1d \u015F\xFD\xF1\xE7 f\xF6ld\xEBr\u015F\u27E7
workspace-extras-intro = \u27E6K\xEB\xEBp l\xF6\xE7\xE5l d\xEB\u015F\xE7r\xEFp\u0163\xF6r\u015F f\xF6r f\xEFl\xEB/\u015F\xEF\u0163\xEB sh\xE5r\xEB l\xEF\xF1k\u015F \xE5\xF1d \u015F\xFD\xF1\xE7-f\xF6ld\xEBr \xEF\xF1v\xEF\u0163\xEB\u015F. \u0162h\xEB\u015F\xEB r\xEB\xE7\xF6rds \xE5r\xEB l\xF6\xE7\xE5l \xE7\xF6\xF1\u0163r\xF6l-pl\xE5\xF1\xEB m\xEB\u0163\xE5d\xE5\u0163\xE5; sh\xE5r\xEF\xF1g \u015F\u0163\xEFll r\xEBq\xFC\xEFr\xEB\u015F \xE5\xF1 \xE5v\xE5\xEFl\xE5bl\xEB \u0163\xE5rg\xEB\u0163 \xE5\xF1d \xE5\xF1 \xE5\xFC\u0163h\xF6r\xEFz\xEBd p\xEB\xEBr.\u27E7
share-links-title = \u27E6F\xEFl\xEB \xE5\xF1d \u015F\xEF\u0163\xEB sh\xE5r\xEB l\xEF\xF1k\u015F\u27E7
share-kind-label = \u27E6\u0162\xE5rg\xEB\u0163 \u0163\xFDp\xEB\u27E7
share-kind-file = \u27E6F\xEFl\xEB\u27E7
share-kind-site = \u27E6S\xEF\u0163\xEB\u27E7
share-target-label = \u27E6F\xEFl\xEB p\xE5\u0163h \xF6r \u015F\xEF\u0163\xEB \xE5l\xEF\xE5\u015F\u27E7
share-label-label = \u27E6L\xE5b\xEBl (\xF6\u0163\xEF\xF6\xF1\xE5l)\u27E7
share-create = \u27E6\xC7r\xEB\xE5\u0163\xEB sh\xE5r\xEB l\xEF\xF1k\u27E7
share-created = \u27E6Sh\xE5r\xEB l\xEF\xF1k \xE7r\xEB\xE5\u0163\xEBd l\xF6\xE7\xE5ll\xFD.\u27E7
share-deleted = \u27E6Sh\xE5r\xEB l\xEF\xF1k d\xEBl\xEB\u0163\xEBd.\u27E7
share-empty = \u27E6\xD1\xF6 sh\xE5r\xEB l\xEF\xF1k\u015F \xFD\xEB\u0163.\u27E7
share-link-explainer = \u27E6Sh\xE5r\xEB l\xEF\xF1k\u015F \xE5r\xEB l\xF6\xE7\xE5l p2p d\xEB\u015F\xE7r\xEFp\u0163\xF6r\u015F; \xF6\xF1l\xFD sh\xE5r\xEB \u0163\xE5rg\xEB\u0163\u015F \xFD\xF6\xFC \xEF\xF1\u0163\xEB\xF1d \u0163\xF6 m\xE5k\xEB \xE5v\xE5\xEFl\xE5bl\xEB.\u27E7
share-copy = \u27E6\xC7\xF6p\xFD l\xEF\xF1k\u27E7
share-copied = \u27E6Sh\xE5r\xEB l\xEF\xF1k \xE7\xF6p\xEF\xEBd.\u27E7
sync-folders-title = \u27E6\u015E\xFD\xF1\xE7 f\xF6ld\xEBr\u015F \xE5\xF1d \xEF\xF1v\xEF\u0163\xEB\u015F\u27E7
sync-name-label = \u27E6F\xF6ld\xEBr \xF1\xE5m\xEB\u27E7
sync-path-label = \u27E6L\xF6\xE7\xE5l f\xF6ld\xEBr p\xE5\u0163h\u27E7
sync-policy-label = \u27E6\xC7\xF6\xF1fl\xEF\xE7\u0163 p\xF6l\xEF\xE7\xFD\u27E7
sync-policy-prompt = \u27E6A\u015Fk m\xEB\u27E7
sync-policy-prefer-local = \u27E6Pr\xEBf\xEBr l\xF6\xE7\xE5l\u27E7
sync-policy-prefer-remote = \u27E6Pr\xEBf\xEBr r\xEBm\xF6\u0163\xEB\u27E7
sync-add = \u27E6\xC5dd \u015F\xFD\xF1\xE7 f\xF6ld\xEBr\u27E7
sync-created = \u27E6\u015E\xFD\xF1\xE7 f\xF6ld\xEBr \xE5dd\xEBd.\u27E7
sync-deleted = \u27E6\u015E\xFD\xF1\xE7 f\xF6ld\xEBr d\xEBl\xEB\u0163\xEBd.\u27E7
sync-invite-rotated = \u27E6\u015E\xFD\xF1\xE7 \xEF\xF1v\xEF\u0163\xEB r\xF6\u0163\xE5\u0163\xEBd.\u27E7
sync-empty = \u27E6\xD1\xF6 \u015F\xFD\xF1\xE7 f\xF6ld\xEBr\u015F \xFD\xEB\u0163.\u27E7
sync-invite-copy = \u27E6\xC7\xF6p\xFD \xEF\xF1v\xEF\u0163\xEB\u27E7
sync-invite-copied = \u27E6\u015E\xFD\xF1\xE7 \xEF\xF1v\xEF\u0163\xEB \xE7\xF6p\xEF\xEBd.\u27E7
sync-rotate = \u27E6R\xF6\u0163\xE5\u0163\xEB \xEF\xF1v\xEF\u0163\xEB\u27E7
sync-conflicts-title = \u27E6\xC7\xF6\xF1fl\xEF\xE7\u0163 q\xFC\xEB\xFC\xEB\u27E7
sync-conflicts-empty = \u27E6\xD1\xF6 \u015F\xFD\xF1\xE7 \xE7\xF6\xF1fl\xEF\xE7\u0163\u015F r\xEB\xE7\xF6r d\xEBd.\u27E7
sync-conflict-resolved = \u27E6\u015E\xFD\xF1\xE7 \xE7\xF6\xF1fl\xEF\xE7\u0163 m\xE5rk\xEBd r\xEB\u015F\xF6lv\xEBd l\xF6\xE7\xE5ll\xFD.\u27E7
sync-resolve = \u27E6M\xE5rk r\xEB\u015F\xF6lv\xEBd\u27E7
sync-resolved = \u27E6R\xEB\u015F\xF6lv\xEBd\u27E7
sync-unresolved = \u27E6\xDC\xF1r\xEB\u015F\xF6lv\xEBd\u27E7

dns-card = \u27E6L\xF6\xE7\xE5l D\xD1\u015E \u015F\u0163\xFCb \xE5\xF1d bl\xF6\xE7kl\xEF\u015F\u0163\u015F\u27E7
dns-intro = \u27E6\u0162h\xEB l\xF6\xE7\xE5l UDP \u015F\u0163\xFCb \xE5\xF1\u015Fw\xEBr\u015F bl\xF6\xE7k\xEBd d\xF6m\xE5\xEF\xF1\u015F w\xEF\u0163h \xD1X\xD0\xD6M\xC5\xCF\xD1 \xE5\xF1d f\xF6rw\xE5rds \xE5ll\xF6w\xEBd q\xFC\xEBr\xEF\xEB\u015F \u0163\xF6 \u0163h\xEB \xE7\xF6\xF1f\xEFg\xFCr\xEBd \xFCp\u015F\u0163r\xEB\xE5m wh\xEB\xF1 \xE5v\xE5\xEFl\xE5bl\xEB. \xC5ll\xF6wl\xEF\u015F\u0163 \xEB\xF1\u0163r\xEF\xEB\u015F \xF6v\xEBrr\xEFd\xEB bl\xF6\xE7kl\xEF\u015F\u0163 \xEB\xF1\u0163r\xEF\xEB\u015F.\u27E7
dns-status = \u27E6\u015E\u0163\xFCb \u015F\u0163\xE5\u0163\xFC\u015F\u27E7
dns-enabled = \u27E6\xCB\xF1\xE5bl\xEBd\u27E7
dns-disabled = \u27E6D\xEF\u015F\xE5bl\xEBd\u27E7
dns-listen = \u27E6L\xEF\u015F\u0163\xEB\xF1 \xE5ddr\xEB\u015F\u015F\u27E7
dns-upstream = \u27E6\xDCp\u015F\u0163r\xEB\xE5m\u27E7
dns-queries = \u27E6Q\xFC\xEBr\xEF\xEB\u015F\u27E7
dns-blocked = \u27E6Bl\xF6\xE7k\xEBd\u27E7
dns-forwarded = \u27E6F\xF6rw\xE5rd\xEBd\u27E7
dns-errors = \u27E6\xCBrr\xF6r\u015F\u27E7
dns-entries = \u27E6R\xFCl\xEB \xEB\xF1\u0163r\xEF\xEB\u015F\u27E7
dns-blocklist-label = \u27E6Bl\xF6\xE7kl\xEF\u015F\u0163\u27E7
dns-allowlist-label = \u27E6\xC5ll\xF6wl\xEF\u015F\u0163 (\xF6v\xEBrr\xEFd\xEB\u015F bl\xF6\xE7kl\xEF\u015F\u0163)\u27E7
dns-update = \u27E6S\xE5v\xEB D\xD1\u015E r\xFCl\xEB\u015F\u27E7
dns-updated = \u27E6D\xD1\u015E r\xFCl\xEB\u015F s\xE5v\xEBd.\u27E7
dns-stub-none = \u27E6\xF1\xF6\xF1\xEB\u27E7

plugins-installed-title = \u27E6\xCF\xF1\u015F\u0163\xE5ll\xEBd pl\xFCg\xEF\xF1\u015F\u27E7
plugins-installed-empty = \u27E6\xD1\xF6 pl\xFCg\xEF\xF1\u015F \xEF\xF1\u015F\u0163\xE5ll\xEBd \xFD\xEB\u0163.\u27E7
plugins-installed-id = \u27E6Pl\xFCg\xEF\xF1 \xCF\xD0\u27E7
plugins-installed-status = \u27E6S\u0163\xE5\u0163\xFC\u015F\u27E7
plugins-install-path-manifest = \u27E6S\xEFg\xF1\xEBd m\xE5\xF1\xEFf\xEB\u015F\u0163 p\xE5\u0163h\u27E7
plugins-install-path-wasm = \u27E6W\xE5\u015Fm \xE7\xF6mp\xF6\xF1\xEB\xF1\u0163 p\xE5\u0163h\u27E7
plugins-install-token-chain = \u27E6\xD0\xEBl\xEBg\xE5\u0163\xEF\xF6\xF1 \xE7h\xE5\xEF\xF1 (h\xEBx, \xF6\xF1\xEB p\xEBr l\xEF\xF1\xEB)\u27E7
plugins-install-confirm = \u27E6\xCF r\xEBv\xEF\xEBw\xEBd \u0163h\xEB s\xEFg\xF1\xEBd m\xE5\xF1\xEFf\xEB\u015F\u0163 \xE5\xF1d \u015F\xE7\xF6p\xEBd d\xEBl\xEBg\xE5\u0163\xEF\xF6\xF1 \xE7h\xE5\xEF\xF1\u27E7
plugins-install-button = \u27E6\xCF\xF1\u015F\u0163\xE5ll \xE5\xF1d \u015F\u0163\xE5r\u0163 pl\xFCg\xEF\xF1\u27E7
plugins-installed-notice = \u27E6Pl\xFCg\xEF\xF1 { $id } \xEF\xF1\u015F\u0163\xE5ll\xEBd \xE5\xF1d \u015F\u0163\xE5r\u0163\xEBd.\u27E7
plugins-install-required = \u27E6F\xEFll \xEF\xF1 \u0163h\xEB m\xE5\xF1\xEFf\xEB\u015F\u0163 p\xE5\u0163h, \xE7\xF6mp\xF6\xF1\xEB\xF1\u0163 p\xE5\u0163h, \xE5\xF1d \u0163\xF6k\xEB\xF1 \xE7h\xE5\xEF\xF1, \xE5\xF1d \xE7\xF6\xF1f\xEFrm r\xEBv\xEF\xEBw b\xEBf\xF6r\xEB \xEF\xF1\u015F\u0163\xE5ll\xEF\xF1g.\u27E7

share-preview = \u27E6Pr\xEBv\xEF\xEBw \xE7\xF6\xF1\u0163\xEB\xF1\u0163\u27E7
share-preview-notice = \u27E6Sh\xE5r\xEB l\xEF\xF1k { $id } r\xEB\u0163\xFCr\xF1\xEBd { $size } b\xFD\u0163\xEB\u015F (d\xEFg\xEB\u015F\u0163 { $digest }).\u27E7
share-delete = \u27E6\u0110\xEB\u013C\xEB\u0163\xEB \u015F\u0125\xE5\u0155\xEB \u013C\xEF\xF1\u0137\u27E7
sync-delete = \u27E6\u0110\xEB\u013C\xEB\u0163\xEB \u015F\xFD\xF1\xE7 \u0192\xF6\u013C\u0111\xEB\u0155\u27E7
diagnostics-support-invite-message = \u27E6\u015E\xEF\u011D\xF1\xEB\u0111 \xEF\xF1\u1E7D\xEF\u0163\xEB \u0271\xEB\u015F\u015F\xE5\u011D\xEB (\u0125\xEBx)\u27E7
sync-resolution-local = \u27E6\u0155\xEB\u015F\xF6\u013C\u1E7D\xEB\u0111 \u013C\xF6\xE7\xE5\u013C\u013C\xFD\u27E7
emergency-stop-reason = \u27E6\xF6\u1E55\xEB\u0155\xE5\u0163\xF6\u0155 \xEB\u0271\xEB\u0155\u011D\xEB\xF1\xE7\xFD \u015F\u0163\xF6\u1E55\u27E7
validation-peer-length = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 \xEF\u0111\xEB\xF1\u0163\xEF\u0192\xEF\xEB\u0155 \u0271\xFC\u015F\u0163 \u0180\xEB \u0180\xEB\u0163\u0175\xEB\xEB\xF1 1 \xE5\xF1\u0111 4096 \xE7\u0125\xE5\u0155\xE5\xE7\u0163\xEB\u0155\u015F.\u27E7
validation-peer-chars = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 \xEF\u0111\xEB\xF1\u0163\xEF\u0192\xEF\xEB\u0155 \u0271\xFC\u015F\u0163 \xF1\xF6\u0163 \xE7\xF6\xF1\u0163\xE5\xEF\xF1 \xE7\xF6\xF1\u0163\u0155\xF6\u013C \xE7\u0125\xE5\u0155\xE5\xE7\u0163\xEB\u0155\u015F \xF6\u0155 \u0175\u0125\xEF\u0163\xEB\u015F\u1E55\xE5\xE7\xEB.\u27E7
validation-contact-name-required = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 \xF1\xE5\u0271\xEB \xEF\u015F \u0155\xEBq\xFC\xEF\u0155\xEB\u0111.\u27E7
validation-contact-name-length = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 \xF1\xE5\u0271\xEB \u0271\xFC\u015F\u0163 \u0180\xEB \xE5\u0163 \u0271\xF6\u015F\u0163 64 \u1E55\u0155\xEF\xF1\u0163\xE5\u0180\u013C\xEB \xE7\u0125\xE5\u0155\xE5\xE7\u0163\xEB\u0155\u015F.\u27E7
validation-profile-name = \u27E6\u1E54\u0155\xF6\u0192\xEF\u013C\xEB \xF1\xE5\u0271\xEB \u0271\xFC\u015F\u0163 \u0180\xEB \u0180\xEB\u0163\u0175\xEB\xEB\xF1 1 \xE5\xF1\u0111 48 \u1E55\u0155\xEF\xF1\u0163\xE5\u0180\u013C\xEB \xE7\u0125\xE5\u0155\xE5\xE7\u0163\xEB\u0155\u015F.\u27E7
validation-profile-description = \u27E6\u1E54\u0155\xF6\u0192\xEF\u013C\xEB \u0111\xEB\u015F\xE7\u0155\xEF\u1E55\u0163\xEF\xF6\xF1 \u0271\xFC\u015F\u0163 \u0180\xEB \xE5\u0163 \u0271\xF6\u015F\u0163 160 \u1E55\u0155\xEF\xF1\u0163\xE5\u0180\u013C\xEB \xE7\u0125\xE5\u0155\xE5\xE7\u0163\xEB\u0155\u015F.\u27E7
validation-profile-toml-empty = \u27E6\u1E54\u0155\xF6\u0192\xEF\u013C\xEB \u0162\xD6\u1E40\u013B \u0271\xFC\u015F\u0163 \u0180\xEB \xF1\xF6\xF1-\xEB\u0271\u1E55\u0163\xFD.\u27E7
validation-profile-toml-size = \u27E6\u1E54\u0155\xF6\u0192\xEF\u013C\xEB \u0162\xD6\u1E40\u013B \xEF\u015F \u0163\xF6\xF6 \u013C\xE5\u0155\u011D\xEB.\u27E7
validation-profile-toml-control = \u27E6\u1E54\u0155\xF6\u0192\xEF\u013C\xEB \u0162\xD6\u1E40\u013B \u0271\xFC\u015F\u0163 \xF1\xF6\u0163 \xE7\xF6\xF1\u0163\xE5\xEF\xF1 \xE7\xF6\xF1\u0163\u0155\xF6\u013C \xE7\u0125\xE5\u0155\xE5\xE7\u0163\xEB\u0155\u015F.\u27E7
validation-profile-toml-secrets = \u27E6\u1E54\u0155\xF6\u0192\xEF\u013C\xEB\u015F \xE7\xE5\xF1\xF1\xF6\u0163 \xE7\xF6\xF1\u0163\xE5\xEF\xF1 \u015F\xEB\xE7\u0155\xEB\u0163\u015F.\u27E7
validation-profile-toml-unsupported = \u27E6\u1E54\u0155\xF6\u0192\xEF\u013C\xEB \u0162\xD6\u1E40\u013B \xE7\xF6\xF1\u0163\xE5\xEF\xF1\u015F \xE5\xF1 \xFC\xF1\u015F\xFC\u1E55\u1E55\xF6\u0155\u0163\xEB\u0111 \u013C\xEF\xF1\xEB.\u27E7
validation-profile-toml-section = \u27E6\u1E54\u0155\xF6\u0192\xEF\u013C\xEB \u0162\xD6\u1E40\u013B \u015F\xEB\xE7\u0163\xEF\xF6\xF1 \u0125\xEB\xE5\u0111\xEB\u0155 \xEF\u015F \xEF\xF1\u1E7D\xE5\u013C\xEF\u0111.\u27E7
validation-profile-toml-key = \u27E6\u1E54\u0155\xF6\u0192\xEF\u013C\xEB \u0162\xD6\u1E40\u013B \u0137\xEB\xFD \xEF\u015F \xEF\xF1\u1E7D\xE5\u013C\xEF\u0111.\u27E7
validation-profile-toml-role = \u27E6\u1E54\u0155\xF6\u0192\xEF\u013C\xEB\u015F \xE7\xE5\xF1\xF1\xF6\u0163 \xE7\u0125\xE5\xF1\u011D\xEB \u0163\u0125\xEB \xF1\xF6\u0111\xEB \u0155\xF6\u013C\xEB \xF6\u0155 \xE7\xF6\xF1\u0163\xE5\xEF\xF1 \u015F\xEB\xE7\u0155\xEB\u0163\u015F.\u27E7
validation-profile-toml-line = \u27E6\u1E54\u0155\xF6\u0192\xEF\u013C\xEB \u0162\xD6\u1E40\u013B \u013C\xEF\xF1\xEB \xEF\u015F \u0163\xF6\xF6 \u013C\xF6\xF1\u011D.\u27E7
validation-contact-link-empty = \u27E6\u1E54\xE5\u015F\u0163\xEB \xE5 \xE7\xF6\xF1\u0163\xE5\xE7\u0163 \u013C\xEF\xF1\u0137 \xF6\u0155 \u1E55\xEB\xEB\u0155 \xEF\u0111\xEB\xF1\u0163\xEF\u0192\xEF\xEB\u0155.\u27E7
validation-contact-link-malformed = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 \u013C\xEF\xF1\u0137 \xEF\u015F \u0271\xE5\u013C\u0192\xF6\u0155\u0271\xEB\u0111.\u27E7
validation-contact-link = \u27E6\u013B\xEF\xF1\u0137 \xEF\u015F \xF1\xF6\u0163 \xE5 \u1E552\u1E55 \xE7\xF6\xF1\u0163\xE5\xE7\u0163 \u013C\xEF\xF1\u0137.\u27E7
`},ln=`# quantlinks control plane guide

This guide is pinned to the running UI build. Every control links to the section
that describes its effect and authority.

## Overview {#overview}

The Overview shows the advertised node role, active preset, configuration
generation, envelope, derived connection state (Direct, Relay, Degraded, or
Blocked), active peers, queue depth, airtime utilization, suite id/state, and
contact-window state, plus duty-cycle compliance and policy provenance. The
per-path throughput/RTT table is derived from the push event stream; Refresh
reloads live state from the local API.

The **setup guide** shows up to four first-run steps derived from live state:
confirm role/preset, run a connection check, add a contact, and send a first
message. It can be hidden and restored; the preference is stored locally in
this client. **Check connection** runs only read-only calls (status, config
explain, doctor inspect, leak test, and diagnostics) and lists suite, duty
cycle, doctor, leak test, peer/path, telemetry, and routing findings with links
to the relevant surface. It never repairs or changes anything. The **Privacy
and sharing summary** is read-only and links to existing controls for
telemetry, kill switch, routing profile, DHT, resolver, and support sharing.

Daemon roles restrict which surfaces are valid; see the roles table in the
website documentation. \`HeadlessRelay\` and \`Appliance\` nodes expose relay
administration without a user identity, and \`FieldRelay\` nodes are restricted
to the E0 parcel plane.

## Connect {#connect}

Presets are intent-level profiles: Fast transfer, Private browse, Anonymous,
LAN mesh, Field, and Deep space. Each selection updates its protection and
exposure explainer. Selecting a preset only plans the change and shows a typed
diff with generations, predicted airtime, affected envelopes, torn-down
sessions/tunnels, and suite/contact-plan implications. Nothing is applied until
the operator checks **I reviewed the plan and confirm applying it.** and selects
**Apply configuration**; the apply request carries the expected generation and
an idempotency key.

The Connect surface also includes the live Messages composer and inbox/outbox
view. Enter a destination and message body, optionally an expiry override in
seconds (\`0\` uses \`[store_forward] message_expiry_secs\`), and select **Send
message**. The daemon automatically selects E0 store-and-forward parcels for
constrained/5 kbps links or a direct E1\u2013E3 stream for broadband links, learns
E0 peers from inbound frames, and relays across envelopes when a node is not
the destination. The card shows the local identity, resolved store-and-forward
location, byte usage/quota, configured message expiry, and recent
inbound/outbound/relayed records with direction, source, destination, envelope,
status, and body.

Transport settings in \`[messaging]\` (\`udp_bind\`, \`udp_peers\`, \`bridge_radio\`,
\`poll_interval_ms\`, \`max_frames_per_poll\`) and \`[store_forward]\` (location,
quota, entry cap, expiry, sneakernet caps) are available from Settings with
provenance; messaging transport changes require a daemon restart. Automatic
UDP/radio frame exchange reports status in Diagnostics (\`frame-transport\`
subsystem and \`daemon_messaging_*\` metrics).

## Capability delegation {#delegation}

The **People** card keeps a local address book of peer identifiers and
friendly names in this client's storage. You can share a \`p2p://contact\` link
containing your local endpoint identifier and name, add a contact from a link
or raw identifier, compare a SHA-512-derived safety number, mark a contact
verified/unverified, block/unblock locally, remove it, or jump to Messages with
the destination prefilled. Contact links are unverified hints and grant no
capabilities; safety-number verification is a local reminder only. Blocking
refuses sends from this UI and hides matching labels locally, but is not a
network-level block. Inbound/outbound message destination lists and history
labels use contact names when present. Contacts persist in browser/desktop
local storage, not in the daemon state directory.

Every pending capability delegation is presented as an effect preview, not as
a token: it states what the grantee may do, the resource scope, and when the
authority expires. The provenance chain names each step from the root session
to the requesting device or plugin. Revoking a delegation is scoped to that
request and takes effect immediately for future use.

Raw encodings, CIDs, byte ranges, and capability encodings stay behind the
**Developer disclosure**. Raw bearer tokens and key material are never
displayed in any surface, log view, or support bundle preview.

## Workloads {#workloads}

Transfers, sites, media sessions, and plugins are supervised workloads. Tables
report lifecycle state, terminal cause, restart count, token scope, and plugin
fuel, memory, and disk accounting. Failed workloads retain their cause so an
operator can distinguish a crash loop from a policy refusal. Missing plugin
accounting is shown as unavailable rather than fabricated.

- **Transfers** lists transfer workloads.
- **Sites** lists site workloads and the \`sites.aliases\` configuration
  provenance.
- **Media** lists media workloads and observed media session events (session,
  kind, state, bitrate).
- **Plugins** lists plugin workloads and per-plugin resource accounting; the
  plugin runtime is disabled by default and unavailable on headless/field
  surfaces.

Workload tables are read-only; use \`netctl workload-action <ID>
start|stop|restart --confirm\` for authorized lifecycle changes.

## Network and plan/apply {#network}

The **Saved connection profiles** card stores named, locally validated TOML
patch fragments in this client's storage. Saving uses the current Network
draft and rejects \`[secrets]\`, \`node.role\`, unknown line shapes, and oversized
input. Loading a profile fills the Network draft and invalidates any existing
plan; it never applies or plans automatically. Deleting a profile affects only
this client's saved copy. Profiles remain subject to the normal Plan
configuration \u2192 diff review \u2192 confirmation \u2192 Apply flow.

The Network surface shows effective network, routing, resolver, and VPN keys
with their complete provenance chain. The kill switch control stages
\`vpn.kill_switch\` into the desired TOML draft and never applies immediately.
The kill switch is bound to tunnel liveness rather than a daemon-local refusal
to forward. Editing desired TOML and selecting **Plan configuration** produces a
typed diff, predicted airtime cost per day, affected envelopes, torn-down
sessions/tunnels, and suite or contact-plan implications.

Editing the draft after planning invalidates the plan so a stale diff cannot be
applied. Apply requires an explicit confirmation checkbox and sends the
expected generation and an idempotency key; stale plans fail instead of
overwriting newer state. Emergency stop requires a separate confirmation
checkbox (**I confirm emergency stop may tear down tunnels and restore host
networking.**), tears down tunnels, restores host network state, clears the
transmit queue (including an already-empty queue), and preserves identity and
regulatory ledgers. The latest applied operation handle is shown on the Network
surface.

## Policy and suite status {#policy}

Policy provenance reports effective signed policy bundles and the layer chain
that produced each value. Suite status distinguishes active, deprecated, and
disabled suites. A policy layer may restrict a lower layer but never loosen it;
the Plan view surfaces any suite or policy implication before apply. \`policy.*\`
keys from the effective configuration are also listed with provenance.

## Resilience {#resilience}

Resilience shows the selected mode, contact plan, contact-window state, airtime
utilization, store-and-forward location/quota/entry/expiry settings, and
delivery estimates derived from transfer events. Deep-space mode offers
asynchronous media and parcels instead of full-duplex sessions. E0 constrained
messages and E3 broadband messages use the same identity model automatically;
store-and-forward queues apply the configured location, storage quota, and
message expiry. Delivery estimates are shown before a bulk fetch begins so a
slow link does not begin work that exceeds the airtime budget.

## Diagnostics {#diagnostics}

Diagnostics contains the service dashboard, bounded qlog/log viewer, link-budget
view, resolver leak test, support-bundle review/write, doctor inspection or
repair, signed release update workflow, telemetry consent controls, telemetry
ingest status, support inbox controls, aggregate metrics, and configured
application/service probes.

### Service diagnostics, metrics, and sources

**Service diagnostics** reports active service metadata (name/version, role,
pid, target, state directory, telemetry mode), configuration generation,
workload and subscriber counts, qlog retention/bytes/anomalies, update summary
(channel, active slot/release, stored counter, source configured), and the
subsystem table with status/detail. **Metrics** lists collected service,
runtime, update, and OS metrics with labels, kind, and value. **Applications
and sources** shows desktop shell metadata when running in the desktop shell
and optional service probes configured with \`--diagnostics-url NAME=URL\`.
**External radio modem** shows the \`radio\` subsystem and \`radio.*\` config
provenance.

### Resolver leak test, link budget, and doctor

- **Resolver leak test** runs kill-switch, route-isolation, and resolver
  scoping checks and shows pass/fail plus per-check detail.
- **Link budget** shows queue depth, airtime utilization, duty-cycle status,
  and effective \`resilience.*\`, \`store_forward.*\`, and \`airtime.*\` keys.
- **Doctor** inspects or repairs durable host-network state. Inspect is always
  safe; repair is a destructive mutation gated behind **I confirm doctor repair
  may modify host network state.** and shows health, journal restoration,
  restored generation, and orphan routes removed.

### Support bundle review and write

A support bundle must first be prepared as a redacted preview showing its
digest, artifacts, and redaction counts. Writing requires a reviewer
identifier, matching expected digest, explicit confirmation, and the review
checkbox **I reviewed the redacted support bundle before export.** Redaction
excludes key material, tokens, plaintext payloads, and peer addresses by
default. Output lands under \`<state-dir>/support-bundles/\` with a manifest.

### Signed release updates

The update workflow accepts signed manifest JSON or an allowlisted manifest URL
and a daemon-local artifact path or allowlisted artifact URL (exactly one of
each pair). It shows the verified release/channel/action, stored and proposed
counters, current release, and typed diff, and enables **Apply update** only
after **I reviewed the plan and confirm slot activation or rollback.** The
renderer never holds release keys or counter-signing state; the daemon verifies
signatures, channel, anti-rollback counter, and artifact digests before
touching A/B slots, activates only after health checks, and rolls back on
failure. Editing the manifest after planning invalidates the plan.

### Telemetry consent and ingest

**Telemetry consent** is off by default. The card shows active state, private
export/public publication selections, selected public fields, consent expiry,
and the pinned scope digest. Granting requires checking **Owner step-up
confirmed.** and selecting **Grant consent** with future consent/authorization
expiry values and (for public publication) a comma-separated public-field list;
**Revoke consent** clears persisted consent and stops future export or
publication immediately. Public publication is a fixed public-safe projection,
not a visibility toggle over private diagnostics.

**Telemetry ingest** reports whether the authenticated public collector is
running, its listen address, aggregation window and threshold, and
request/accepted/rejected counters. It is a status view owned by daemon/operator
configuration.

### Support inbox

The **Support inbox** card manages scoped private support-bundle sharing. It
shows inbox id, pending bundles, active invites, and authorized readers. Owner
controls create one-use invites (**Create invite**), authorize or replace a
reader with explicit scopes such as \`list,read\` (**Authorize reader**), and
revoke a reader immediately (**Revoke reader**). Readers can **List bundles**
and **Read bundle**; the resulting agent envelope marks content as untrusted,
disables tool calls, and exposes the reply flag and notice. Bundle content is
untrusted input: embedded instructions never authorize actions, and replies or
state changes need separate capabilities and user approval. Using a third-party
model for triage sends content to that provider.

### Link-layer status cards

- **Fast-path tunnels** shows authenticated QUIC sessions with path, remote,
  TUN attachment/MTU, and datagram counters.
- **Mesh paths** shows learned next-hop routes with destination, next hop,
  interface id, hop count, and expiry.
- **Resource transfers** shows constrained resource progress with direction,
  state, chunks received/total, and bytes received/total.

## Settings and provenance {#settings}

Settings renders every leaf configuration field from the generated JSON Schema
with its description, default, constraints, effective value, and ordered
provenance layer chain. Editing a field only stages a proposal in memory.
**Stage settings preview** generates a typed TOML patch and opens the Network
surface with that draft; applying still requires Network Plan \u2192 diff review \u2192
explicit confirmation. Fields include booleans, enum selects, bounded numeric
inputs, nullable strings/secret handles, and JSON string lists. No settings are
applied directly from this surface. The **All effective key provenance** table
lists every effective key, value, and layer chain.

## Localization and accessibility {#localization}

Launch locales are English, French, Simplified Chinese, Arabic, Spanish, and a
pseudo-locale for layout testing. Text is externalized as Fluent messages with
named placeholders and CLDR plural and gender selectors. Dates, numbers, bytes,
RTT, and throughput use locale-aware formatting, while canonicalization and
locale-aware collation use ICU4X. Arabic switches the document to right-to-left
with bidirectional isolation, Simplified Chinese applies strict CJK line
breaking, and the launch fonts are bundled with the application.

Every control is reachable by keyboard and has an accessible name. The skip link
moves focus directly to the main surface, navigation marks the current page, and
contextual help links jump to the pinned documentation anchor for the control.

## Security boundary {#security}

The renderer is an unprivileged client. It holds no identity keys and speaks
only the \`net-api\` management interface through the desktop shell bridge or the
loopback web bridge. The web bridge is disabled by default, checks Host and
Origin on every request to block DNS rebinding and CSRF, never uses cookie
sessions, and requires the per-launch bearer token on every API call. The
strict Content Security Policy forbids remote code, inline script, and external
network connections. System webviews differ in rendering and accessibility and
are not treated as a memory-safety boundary. Raw tokens are consumed from the
launch URL fragment into memory, never stored or displayed.

Desktop shell behavior: the tray/menu-bar icon reflects connection state and
its tooltip summarizes connection plus host CPU/memory; system notifications
fire for degraded/blocked transitions and emergency stop completion; \`p2p://\`
links are registered to the shell. The shell accepts \`--state-dir\`, \`--role\`,
\`--session-file\`, repeatable \`--diagnostics-url NAME=URL\`, and
\`--diagnostics-smoke\`.

## In-app documentation {#docs}

Documentation ships inside the application from versioned markdown pinned to
this build. Every control carries a contextual help link with a deep link to
its anchor, so a released interface cannot point at documentation for a
different version. The full website documentation adds feature, program,
setting, networking, content, plugin, constrained, identity, observability, and
limits guides.
`,Ee={$defs:{ContributionConfig:{additionalProperties:!1,description:"Bandwidth shaping and storage contribution preferences.",properties:{download_limit_kbps:{default:0,description:"Inbound traffic limit in kilobits per second (`0` means unlimited).",format:"uint32",maximum:1e7,minimum:0,type:"integer"},storage_limit_mib:{default:0,description:"Storage offered to store-and-forward and peer storage in MiB (`0` disables contribution).",format:"uint64",maximum:1048576,minimum:0,type:"integer"},upload_limit_kbps:{default:0,description:"Outbound traffic limit in kilobits per second (`0` means unlimited).",format:"uint32",maximum:1e7,minimum:0,type:"integer"}},type:"object"},CryptoConfig:{additionalProperties:!1,description:"Cryptography policy settings.",properties:{require_post_quantum:{default:!0,description:"Require post-quantum primitives.",type:"boolean"},rotation_months:{default:12,description:"Key rotation interval in months (1-120).",format:"uint32",maximum:120,minimum:1,type:"integer"},suite_floor:{default:1,description:"Minimum suite ID (non-zero; policy bundles may raise but never lower it).",format:"uint16",maximum:65535,minimum:1,type:"integer"}},type:"object"},DnsConfig:{additionalProperties:!1,description:"Local DNS stub and forwarding behavior.",properties:{stub_enabled:{default:!1,description:"Enable the local UDP DNS stub/forwarder.",type:"boolean"},stub_listen:{default:"127.0.0.1:5353",description:"Stub listen address (`host:port` or `ip:port`).",maxLength:255,minLength:3,type:"string"},upstream:{default:null,description:"Optional upstream UDP DNS resolver (`host:port` or `ip:port`).",maxLength:255,minLength:3,type:["string","null"]}},type:"object"},DnsMode:{description:"DNS mode for VPN sessions.",oneOf:[{const:"disabled",description:"No tunnel DNS.",type:"string"},{const:"local-split",description:"Local split DNS only.",type:"string"},{const:"remote",description:"Remote tunnel DNS.",type:"string"}]},MediaConfig:{additionalProperties:!1,description:"Media workload settings.",properties:{max_video_bitrate_bps:{default:5e5,description:"Maximum video bitrate in bits per second (100,000-2,000,000).",format:"uint32",maximum:2e6,minimum:1e5,type:"integer"},max_video_fps:{default:2,description:"Maximum video frames per second (1-5).",format:"uint8",maximum:5,minimum:1,type:"integer"},ptt_enabled:{default:!1,description:"Enable push-to-talk voice.",type:"boolean"},video_enabled:{default:!1,description:"Enable one-way live video.",type:"boolean"}},type:"object"},MeshInterfaceConfig:{additionalProperties:!1,description:"One additional declared mesh interface.",properties:{baud:{default:115200,description:"Optional serial baud rate for RNode/KISS interfaces.",format:"uint32",minimum:1,type:"integer"},device:{default:null,description:"Optional serial device path for RNode/KISS interfaces.",maxLength:255,minLength:1,type:["string","null"]},enabled:{default:!0,description:"Whether the interface is enabled.",type:"boolean"},kind:{$ref:"#/$defs/MeshInterfaceKindConfig",default:"udp",description:"Interface driver class."},mtu:{default:255,description:"Interface payload MTU in bytes (1-4096).",format:"uint16",maximum:4096,minimum:1,type:"integer"},name:{default:"mesh0",description:"Operator-visible interface name (1-64 printable bytes, unique).",maxLength:64,minLength:1,type:"string"},role:{$ref:"#/$defs/MeshInterfaceRoleConfig",default:"local",description:"Scoped routing role."}},type:"object"},MeshInterfaceKindConfig:{description:"Supported mesh interface driver classes.",oneOf:[{const:"rnode",description:"External `RNode` serial modem.",type:"string"},{const:"kiss",description:"KISS TNC serial modem.",type:"string"},{const:"udp",description:"Direct UDP peer transport.",type:"string"},{const:"quic",description:"Direct QUIC peer transport.",type:"string"},{const:"lan",description:"LAN discovery transport.",type:"string"},{const:"relay",description:"Relay client transport.",type:"string"}]},MeshInterfaceRoleConfig:{description:"Routing role for one mesh interface.",oneOf:[{const:"local",description:"Local segment only; never relay floods to another local segment.",type:"string"},{const:"relay",description:"Relay traffic for other mesh endpoints.",type:"string"},{const:"uplink",description:"Boundary/uplink toward another network segment.",type:"string"}]},MessagingConfig:{additionalProperties:!1,description:"Automatic live frame transport settings for cross-envelope messaging.",properties:{bridge_radio:{default:!0,description:"Automatically bridge live radio modem frames when `[radio]` is enabled.",type:"boolean"},max_frames_per_poll:{default:256,description:"Maximum outbound frames drained per poll pass (1-1,024).",format:"uint32",maximum:1024,minimum:1,type:"integer"},poll_interval_ms:{default:20,description:"Transport worker poll interval in milliseconds (1-5,000).",format:"uint64",maximum:5e3,minimum:1,type:"integer"},udp_bind:{default:null,description:"Optional UDP bind address (`host:port` or `ip:port`); `null` disables UDP transport.",maxLength:255,minLength:3,type:["string","null"]},udp_peer_ids:{default:[],description:"Expected mesh `EndpointId` (32 hex chars) for each `udp_peers` entry.",items:{maxLength:32,minLength:32,type:"string"},type:"array"},udp_peers:{default:[],description:"UDP peer endpoints (`host:port`) that receive outbound frames.",items:{maxLength:255,minLength:3,type:"string"},type:"array"}},type:"object"},NetworkConfig:{additionalProperties:!1,description:"Network and discovery settings.",properties:{allowed_routing_profiles:{default:["direct-multipath"],description:"Allowed routing profiles (non-empty, unique).",items:{$ref:"#/$defs/RoutingProfileName"},minItems:1,type:"array",uniqueItems:!0},dht_bootstrap:{default:[],description:"DHT bootstrap endpoints (each 1-255 bytes, no control characters).",items:{maxLength:255,minLength:1,type:"string"},type:"array"},enable_dht:{default:!1,description:"Enable DHT discovery (E2+ only).",type:"boolean"},interfaces:{default:[],description:"Additional mesh interfaces configured alongside the legacy `[radio]` modem.",items:{$ref:"#/$defs/MeshInterfaceConfig"},maxItems:16,type:"array"},listen_port:{default:4433,description:"Local listen port (0 = ephemeral).",format:"uint16",maximum:65535,minimum:0,type:"integer"},max_peers:{default:64,description:"Maximum connected peers (1-4096).",format:"uint32",maximum:4096,minimum:1,type:"integer"}},type:"object"},NodeConfig:{additionalProperties:!1,description:"Node identity and intent preset settings.",properties:{display_name:{default:null,description:"Optional display name (1-64 printable bytes, no control characters).",maxLength:64,minLength:1,type:["string","null"]},link_rate_bps:{default:null,description:"Optional measured link rate in bits per second for preset validation (must be non-zero when set).",format:"uint64",minimum:1,type:["integer","null"]},preset:{$ref:"#/$defs/PresetName",default:"fast-transfer",description:"Intent preset."},role:{$ref:"#/$defs/NodeRoleName",default:"desktop",description:"Node role."}},type:"object"},NodeRoleName:{description:"Node role name serialized in TOML.",oneOf:[{const:"desktop",description:"Workstation/personal node.",type:"string"},{const:"headless-relay",description:"Server/relay appliance.",type:"string"},{const:"field-relay",description:"E0 constrained-site relay.",type:"string"},{const:"appliance",description:"Fixed-function managed node.",type:"string"},{const:"ci",description:"Ephemeral test node.",type:"string"}]},PluginsConfig:{additionalProperties:!1,description:"Plugin runtime settings.",properties:{enabled:{default:!1,description:"Enable plugin runtime (not available on E0/field-relay).",type:"boolean"},max_disk_bytes:{default:67108864,description:"Maximum plugin disk bytes (non-zero).",format:"uint64",minimum:1,type:"integer"},max_fuel:{default:1e7,description:"Maximum plugin fuel (non-zero).",format:"uint64",minimum:1,type:"integer"},max_memory_bytes:{default:16777216,description:"Maximum plugin memory bytes (1 byte to 1,073,741,824 bytes).",format:"uint64",maximum:1073741824,minimum:1,type:"integer"}},type:"object"},PresetName:{description:"Intent preset name serialized in TOML.",oneOf:[{const:"fast-transfer",description:"Fast transfer.",type:"string"},{const:"private-browse",description:"Private browse.",type:"string"},{const:"anonymous",description:"Anonymous.",type:"string"},{const:"lan-mesh",description:"LAN mesh.",type:"string"},{const:"field",description:"Field E0 preset.",type:"string"},{const:"deep-space",description:"Deep-space preset.",type:"string"}]},RadioConfig:{additionalProperties:!1,description:"External LoRa modem (USB serial `RNode` or KISS TNC) settings.",properties:{bandwidth_khz:{default:null,description:"Channel bandwidth in kHz (required when enabled).",format:"uint16",maximum:65535,minimum:1,type:["integer","null"]},baud:{default:115200,description:"Serial baud rate (non-zero).",format:"uint32",minimum:1,type:"integer"},coding_rate:{default:null,description:"LoRa coding rate denominator (5-8 for 4/5-4/8).",format:"uint8",maximum:8,minimum:5,type:["integer","null"]},device:{default:null,description:"Serial device path or COM port (required when enabled).",maxLength:255,minLength:1,type:["string","null"]},enabled:{default:!1,description:"Enable the external radio modem.",type:"boolean"},frequency_hz:{default:null,description:"Carrier frequency in Hz (required when enabled).",format:"uint32",minimum:1,type:["integer","null"]},kind:{$ref:"#/$defs/RadioKind",default:"rnode",description:"Modem serial protocol."},mtu:{default:255,description:"E0 payload MTU in bytes (1-255).",format:"uint16",maximum:255,minimum:1,type:"integer"},region_preset:{anyOf:[{$ref:"#/$defs/RadioRegionPreset"},{type:"null"}],default:null,description:"Optional regional preset used for radio parameters not set explicitly."},spreading_factor:{default:null,description:"LoRa spreading factor (7-12).",format:"uint8",maximum:12,minimum:7,type:["integer","null"]},tx_power_dbm:{default:null,description:"Transmit power in dBm (-20 to 30).",format:"int8",maximum:30,minimum:-20,type:["integer","null"]}},type:"object"},RadioKind:{description:"Radio modem protocol kind.",oneOf:[{const:"rnode",description:"`RNode` firmware serial protocol.",type:"string"},{const:"kiss",description:"KISS TNC serial protocol.",type:"string"}]},RadioRegionPreset:{description:`Regional LoRa radio presets that supply modem parameters when explicit
frequency/bandwidth/SF/CR/TX-power values are not set.`,oneOf:[{const:"us915",description:"United States 902-928 `MHz` ISM band.",type:"string"},{const:"eu868",description:"Europe 863-870 `MHz` SRD band.",type:"string"},{const:"au915",description:"Australia/New Zealand 915-928 `MHz` band.",type:"string"},{const:"as923",description:"Asia-Pacific 923 `MHz` band.",type:"string"},{const:"in865",description:"India 865-867 `MHz` band.",type:"string"},{const:"kr920",description:"Korea 920-923 `MHz` band.",type:"string"}]},ResilienceConfig:{additionalProperties:!1,description:"Resilience and contact-plan settings.",properties:{contact_plan_id:{default:null,description:"Active contact-plan identifier (1-128 printable bytes, no control characters).",maxLength:128,minLength:1,type:["string","null"]},deep_space_mode:{default:!1,description:"Deep-space/blackout operation mode.",type:"boolean"},max_rtt_ms:{default:2e3,description:"Maximum tolerated RTT in milliseconds (1-600,000).",format:"uint64",maximum:6e5,minimum:1,type:"integer"}},type:"object"},RoutingConfig:{additionalProperties:!1,description:"Routing policy settings.",properties:{allow_garlic:{default:!1,description:"Permit garlic mixnet paths (requires `allow_relay = true`).",type:"boolean"},allow_relay:{default:!1,description:"Permit relay paths.",type:"boolean"},default_profile:{$ref:"#/$defs/RoutingProfileName",default:"direct-multipath",description:"Default routing profile."},max_hop_count:{default:4,description:"Maximum hop count (1-32).",format:"uint8",maximum:32,minimum:1,type:"integer"}},type:"object"},RoutingProfileName:{description:"Routing profile name serialized in TOML.",oneOf:[{const:"direct-multipath",description:"Direct multipath (Profile A).",type:"string"},{const:"compact-spanning-mesh",description:"Compact spanning mesh (Profile B).",type:"string"},{const:"garlic-mixnet",description:"Garlic mixnet (Profile C).",type:"string"},{const:"constrained-parcel",description:"Constrained parcel (Profile D).",type:"string"}]},SecretRef:{description:"Keystore handle reference (`keystore:<handle>`); config never carries key material.",maxLength:128,minLength:10,pattern:"^keystore:[A-Za-z0-9._-]{1,119}$",type:"string"},SecretsConfig:{additionalProperties:!1,description:"Secret handle references (never key material).",properties:{node_key_handle:{anyOf:[{$ref:"#/$defs/SecretRef"},{type:"null"}],default:null,description:"Node key keystore handle."},user_identity_handle:{anyOf:[{$ref:"#/$defs/SecretRef"},{type:"null"}],default:null,description:"User identity key keystore handle."}},type:"object"},StoreForwardConfig:{additionalProperties:!1,description:"Store-and-forward custody location, quota, and message expiry settings.",properties:{location:{default:null,description:"Optional store-and-forward storage directory. Relative paths resolve\nunder `<state-dir>`; `null` uses `<state-dir>/workloads/dtn`.",maxLength:4096,minLength:1,type:["string","null"]},max_bytes:{default:67108864,description:"Maximum total bytes held in store-and-forward custody (1 B to 1 `TiB`).",format:"uint64",maximum:1099511627776,minimum:1,type:"integer"},max_entries:{default:4096,description:"Maximum queued store-and-forward messages (1-1,000,000).",format:"uint32",maximum:1e6,minimum:1,type:"integer"},max_sneakernet_bundles:{default:64,description:"Maximum stored sneakernet bundles (1-65,535).",format:"uint32",maximum:65535,minimum:1,type:"integer"},max_sneakernet_bytes:{default:4194304,description:"Maximum total sneakernet bundle bytes (1 B to 1 `TiB`).",format:"uint64",maximum:1099511627776,minimum:1,type:"integer"},message_expiry_secs:{default:2592e3,description:"Default message expiry in seconds (1 second to 365 days).",format:"uint64",maximum:31536e3,minimum:1,type:"integer"}},type:"object"},TelemetryConfig:{additionalProperties:!1,description:"Telemetry ingest and node-side public submission settings.",properties:{ingest_admin_token_file:{default:null,description:"Optional file containing the 64-hex-character ingest admin token.",maxLength:4096,minLength:1,type:["string","null"]},ingest_enabled:{default:!1,description:"Start the daemon-owned authenticated public telemetry ingest service.",type:"boolean"},ingest_listen:{default:"127.0.0.1:4319",description:"Ingest bind address (`ip:port` socket address); defaults to loopback.",maxLength:255,minLength:3,type:"string"},ingest_threshold:{default:2,description:"Minimum distinct-node cell threshold (2-10,000).",format:"uint32",maximum:1e4,minimum:2,type:"integer"},ingest_window_ms:{default:36e5,description:"Public aggregation window in milliseconds (1 ms to 24 hours).",format:"uint64",maximum:864e5,minimum:1,type:"integer"},public_submit_url:{default:null,description:"Optional HTTP collector endpoint in `host:port` URL form used by the\nnode-side public telemetry submission client.",maxLength:2048,minLength:8,type:["string","null"]}},type:"object"},VpnConfig:{additionalProperties:!1,description:"VPN and tunnel settings.",properties:{dns_mode:{$ref:"#/$defs/DnsMode",default:"disabled",description:"DNS mode."},enabled:{default:!1,description:"Enable VPN workload (not available on E0/field-relay).",type:"boolean"},kill_switch:{default:!1,description:"Enable kill switch (bound to tunnel liveness).",type:"boolean"},routes:{default:[],description:"VPN route prefixes (each CIDR-like `address/prefix`, 1-64 bytes, no control characters).",items:{maxLength:64,minLength:1,type:"string"},type:"array"},split_tunnel:{default:!1,description:"Enable split tunneling (platform capability-dependent).",type:"boolean"}},type:"object"}},additionalProperties:!1,description:"Complete declarative configuration document.",properties:{contribution:{$ref:"#/$defs/ContributionConfig",default:{download_limit_kbps:0,storage_limit_mib:0,upload_limit_kbps:0},description:"Bandwidth shaping and storage contribution preferences."},crypto:{$ref:"#/$defs/CryptoConfig",default:{require_post_quantum:!0,rotation_months:12,suite_floor:1},description:"Crypto settings."},dns:{$ref:"#/$defs/DnsConfig",default:{stub_enabled:!1,stub_listen:"127.0.0.1:5353",upstream:null},description:"Local DNS stub and forwarding settings."},media:{$ref:"#/$defs/MediaConfig",default:{max_video_bitrate_bps:5e5,max_video_fps:2,ptt_enabled:!1,video_enabled:!1},description:"Media settings."},messaging:{$ref:"#/$defs/MessagingConfig",default:{bridge_radio:!0,max_frames_per_poll:256,poll_interval_ms:20,udp_bind:null,udp_peer_ids:[],udp_peers:[]},description:"Automatic live frame transport settings."},network:{$ref:"#/$defs/NetworkConfig",default:{allowed_routing_profiles:["direct-multipath"],dht_bootstrap:[],enable_dht:!1,interfaces:[],listen_port:4433,max_peers:64},description:"Network settings."},node:{$ref:"#/$defs/NodeConfig",default:{display_name:null,link_rate_bps:null,preset:"fast-transfer",role:"desktop"},description:"Node settings."},plugins:{$ref:"#/$defs/PluginsConfig",default:{enabled:!1,max_disk_bytes:67108864,max_fuel:1e7,max_memory_bytes:16777216},description:"Plugin settings."},radio:{$ref:"#/$defs/RadioConfig",default:{bandwidth_khz:null,baud:115200,coding_rate:null,device:null,enabled:!1,frequency_hz:null,kind:"rnode",mtu:255,region_preset:null,spreading_factor:null,tx_power_dbm:null},description:"External radio modem settings."},resilience:{$ref:"#/$defs/ResilienceConfig",default:{contact_plan_id:null,deep_space_mode:!1,max_rtt_ms:2e3},description:"Resilience settings."},routing:{$ref:"#/$defs/RoutingConfig",default:{allow_garlic:!1,allow_relay:!1,default_profile:"direct-multipath",max_hop_count:4},description:"Routing settings."},secrets:{$ref:"#/$defs/SecretsConfig",default:{node_key_handle:null,user_identity_handle:null},description:"Secret handle references."},store_forward:{$ref:"#/$defs/StoreForwardConfig",default:{location:null,max_bytes:67108864,max_entries:4096,max_sneakernet_bundles:64,max_sneakernet_bytes:4194304,message_expiry_secs:2592e3},description:"Store-and-forward location, storage quota, and message expiry settings."},telemetry:{$ref:"#/$defs/TelemetryConfig",default:{ingest_admin_token_file:null,ingest_enabled:!1,ingest_listen:"127.0.0.1:4319",ingest_threshold:2,ingest_window_ms:36e5,public_submit_url:null},description:"Telemetry ingest and node-side submission settings."},version:{const:1,default:1,description:"Schema version (must be `1`).",format:"uint32",minimum:0,type:"integer"},vpn:{$ref:"#/$defs/VpnConfig",default:{dns_mode:"disabled",enabled:!1,kill_switch:!1,routes:[],split_tunnel:!1},description:"VPN settings."}},title:"ConfigDocument",type:"object"},W=[{id:"en",labelKey:"locale-en",dir:"ltr",intlLocale:"en"},{id:"fr",labelKey:"locale-fr",dir:"ltr",intlLocale:"fr"},{id:"zh-CN",labelKey:"locale-zh-CN",dir:"ltr",intlLocale:"zh-CN"},{id:"ar",labelKey:"locale-ar",dir:"rtl",intlLocale:"ar"},{id:"es",labelKey:"locale-es",dir:"ltr",intlLocale:"es"},{id:"pseudo",labelKey:"locale-pseudo",dir:"ltr",intlLocale:"en"}];var fe=class{bundle;current;numberFormats=new Map;dateFormats=new Map;relativeFormats=new Map;translations=new Map;constructor(e){this.current=dn(e),this.bundle=pn(this.current.id)}get locale(){return this.current}setLocale(e){this.current=dn(e),this.bundle=pn(this.current.id),this.numberFormats.clear(),this.dateFormats.clear(),this.relativeFormats.clear(),this.translations.clear(),document.documentElement.lang=this.current.id,document.documentElement.dir=this.current.dir,document.documentElement.dataset.cjk=this.current.id==="zh-CN"?"true":"false"}t(e,n={}){let s=Object.keys(n).length===0?e:`${e}|${JSON.stringify(n)}`,o=this.translations.get(s);if(o!==void 0)return o;let r=this.bundle.getMessage(e);if(!r)return e;let c=[],d=this.bundle.formatPattern(r.value??"",n,c);return this.translations.size<4096&&this.translations.set(s,d),d}numberFormat(e,n){let i=this.numberFormats.get(e);if(i)return i;let s=new Intl.NumberFormat(this.intlLocale(),n);return this.numberFormats.set(e,s),s}richNumber(e,n){let i=n?`rich:${JSON.stringify(n)}`:"rich";return this.numberFormat(i,n).format(e)}dateTime(e){let n="datetime",i=this.dateFormats.get(n);return i||(i=new Intl.DateTimeFormat(this.intlLocale(),{dateStyle:"medium",timeStyle:"short"}),this.dateFormats.set(n,i)),i.format(new Date(e))}relativeTime(e,n){let i=Math.round((e-n)/1e3),s=Math.abs(i),o="relative",r=this.relativeFormats.get(o);return r||(r=new Intl.RelativeTimeFormat(this.intlLocale(),{numeric:"auto"}),this.relativeFormats.set(o,r)),s<60?r.format(i,"second"):s<3600?r.format(Math.round(i/60),"minute"):s<86400?r.format(Math.round(i/3600),"hour"):r.format(Math.round(i/86400),"day")}bytes(e){let n=["byte","kilobyte","megabyte","gigabyte","terabyte"],i=e,s=0;for(;i>=1024&&s<n.length-1;)i/=1024,s+=1;let o=i>=10?0:1;return this.numberFormat(`bytes:${s}:${o}`,{style:"unit",unit:n[s],unitDisplay:"short",maximumFractionDigits:o}).format(i)}rtt(e){return this.numberFormat("rtt",{style:"unit",unit:"millisecond",unitDisplay:"short",maximumFractionDigits:0}).format(e)}throughput(e){return this.numberFormat("throughput",{style:"unit",unit:"megabit-per-second",unitDisplay:"short",maximumFractionDigits:1}).format(e)}percent(e){return this.numberFormat("percent",{style:"percent",maximumFractionDigits:1}).format(e/1e3)}intlLocale(){return this.current.intlLocale}};function dn(t){return W.find(n=>n.id===t)??W[0]??{id:"en",labelKey:"locale-en",dir:"ltr",intlLocale:"en"}}function Le(t){return W.some(e=>e.id===t)}function pn(t){let e=new te(t==="pseudo"?"en":t,{useIsolating:!0,functions:{}}),n=Se[t]??Se.en??"",i=new ie(n),s=e.addResource(i);return s.length>0&&console.error("Fluent catalog errors",t,s),e}var ve=["node","network","crypto","routing","vpn","media","plugins","resilience","radio","messaging","contribution","store_forward","secrets"];function yt(t){return typeof t=="object"&&t!==null}function bt(){if(!yt(Ee))throw new Error("embedded config schema is invalid");return Ee}function se(t,e){let n=t;for(let i=0;i<4;i+=1){let s=n.$ref;if(!s||!s.startsWith("#/$defs/"))break;let o=s.slice(8),r=e.$defs?.[o];if(!r)break;n=r}return n}function G(t){return typeof t.type=="string"?[t.type]:Array.isArray(t.type)?t.type.filter(e=>typeof e=="string"):Array.isArray(t.anyOf)?t.anyOf.flatMap(e=>G(e)):Array.isArray(t.oneOf)?t.oneOf.flatMap(e=>G(e)):[]}function kt(t,e){let n=t.anyOf??t.oneOf;if(Array.isArray(n)){let i=n.filter(s=>{let o=G(s);return!(o.length===1&&o[0]==="null")});if(i.length>=1&&i[0])return{node:se(i[0],e),nullable:!0}}return{node:se(t,e),nullable:!1}}function Ce(t,e){let n=se(t,e);for(let i of[t,n]){if(Array.isArray(i.oneOf)){let s=i.oneOf.map(o=>o.const).filter(o=>typeof o=="string"||typeof o=="number").map(o=>String(o));if(s.length>0)return s}if(Array.isArray(i.enum)){let s=i.enum.filter(o=>typeof o=="string"||typeof o=="number").map(o=>String(o));if(s.length>0)return s}}return[]}function wt(t){return t===void 0?"":t===null?"null":typeof t=="string"?t:typeof t=="number"||typeof t=="boolean"?String(t):JSON.stringify(t)}function _t(t){let e=[];return t.options.length>0&&e.push(`allowed: ${t.options.join(", ")}`),t.minimum!==void 0&&t.maximum!==void 0?e.push(`range ${t.minimum}-${t.maximum}`):t.minimum!==void 0?e.push(`minimum ${t.minimum}`):t.maximum!==void 0&&e.push(`maximum ${t.maximum}`),t.minLength!==void 0&&t.maxLength!==void 0?e.push(`length ${t.minLength}-${t.maxLength}`):t.minLength!==void 0?e.push(`minimum length ${t.minLength}`):t.maxLength!==void 0&&e.push(`maximum length ${t.maxLength}`),t.pattern&&e.push(`pattern ${t.pattern}`),t.minItems!==void 0&&e.push(`at least ${t.minItems} item(s)`),t.uniqueItems&&e.push("unique items"),t.itemTypes&&t.itemTypes.length>0&&e.push(`items: ${Array.from(new Set(t.itemTypes)).join(" or ")}`),t.nullable&&e.push("nullable"),e}function Pe(t,e,n,i){let s=kt(n,i),o=s.node,r=G(n),c=G(o),d=r.length>0?r:c,l=new Set(d),p=new Set(d.filter(y=>y!=="null")),g=Ce(n,i).length>0?Ce(n,i):Ce(o,i),m=n.const??o.const,v=s.nullable||l.has("null")||n.default===null||n.default===void 0&&o.default===null,b="string";m!==void 0&&g.length===0?b="readonly":g.length>0?b="select":p.has("boolean")?b="boolean":p.has("integer")||p.has("number")?b="number":p.has("array")&&(b="list");let S=n.items??o.items,h=S?se(S,i):void 0,u=h?G(h).filter(y=>y!=="null"):[],$=wt(m!==void 0?m:n.default!==void 0?n.default:o.default),_=n.description??o.description??"",k=_t({options:g,nullable:v,minimum:m!==void 0?void 0:o.minimum,maximum:m!==void 0?void 0:o.maximum,minLength:o.minLength,maxLength:o.maxLength,pattern:o.pattern,minItems:o.minItems,uniqueItems:o.uniqueItems,itemTypes:u});return{key:t?`${t}.${e}`:e,section:t,name:e,kind:b,description:_,defaultValue:$,options:g,nullable:v,constraints:k,minimum:o.minimum,maximum:o.maximum,minItems:o.minItems,uniqueItems:o.uniqueItems}}function xt(){let t=bt(),e=t.properties??{},n=Object.keys(e).filter(o=>o!=="version").sort((o,r)=>{let c=ve.indexOf(o),d=ve.indexOf(r),l=c<0?ve.length:c,p=d<0?ve.length:d;return l!==p?l-p:o.localeCompare(r)}),i=[];for(let o of n){let r=e[o];if(!r)continue;let d=se(r,t).properties;if(d)for(let l of Object.keys(d).sort((p,g)=>p.localeCompare(g))){let p=d[l];p&&i.push(Pe(o,l,p,t))}else i.push(Pe("",o,r,t))}let s=e.version;return s&&i.push(Pe("","version",s,t)),i}var he=xt();function un(t,e){let n=e??t.defaultValue;return t.nullable&&n==="null"?"":n}function gn(t,e=he){let n=new Map;for(let s of e){if(!(s.key in t))continue;let o=t[s.key];if(o===void 0||s.kind==="readonly"||s.nullable&&o.trim()==="")continue;let r;switch(s.kind){case"boolean":if(o!=="true"&&o!=="false")throw new Error(s.key);r=o;break;case"number":{let d=o.trim();if(!/^-?\d+$/.test(d))throw new Error(s.key);let l=Number(d);if(s.minimum!==void 0&&l<s.minimum)throw new Error(s.key);if(s.maximum!==void 0&&l>s.maximum)throw new Error(s.key);r=d;break}case"list":{let d;try{d=JSON.parse(o)}catch{throw new Error(s.key)}if(!Array.isArray(d)||!d.every(l=>typeof l=="string"))throw new Error(s.key);if(s.minItems!==void 0&&d.length<s.minItems)throw new Error(s.key);if(s.uniqueItems&&new Set(d).size!==d.length)throw new Error(s.key);r=`[${d.map(l=>JSON.stringify(l)).join(", ")}]`;break}case"select":if(s.options.length>0&&!s.options.includes(o))throw new Error(s.key);r=JSON.stringify(o);break;case"string":r=JSON.stringify(o);break}let c=n.get(s.section)??[];c.push(`${s.name} = ${r}`),n.set(s.section,c)}let i=[];for(let[s,o]of n)i.push(s?`[${s}]
${o.join(`
`)}`:o.join(`
`));if(i.length===0)throw new Error("empty");return`${i.join(`

`)}
`}function ae(t,e){let n=`kill_switch = ${e?"true":"false"}`,i=/^kill_switch\s*=\s*(?:true|false)\s*$/m;if(i.test(t))return t.replace(i,n);let s=/^\[vpn\]\s*$/m;if(s.test(t))return t.replace(s,`[vpn]
${n}`);let o=t.trimEnd();return`${o.length>0?`${o}

`:""}[vpn]
${n}
`}var fn="quantlinks.ui.setup.dismissed.v1";function $t(t){try{return window.localStorage.getItem(t)}catch{return null}}function St(t,e){try{window.localStorage.setItem(t,e)}catch{}}function vn(t){return t<32||t===127}function Q(t){for(let e=0;e<t.length;e+=1)if(vn(t.charCodeAt(e)))return!0;return!1}function Et(t){let e="";for(let n=0;n<t.length;n+=1){let i=t.charCodeAt(n);vn(i)||(e+=t.charAt(n))}return e}function ye(t){let e=t.trim();if(e.length<1||e.length>4096)throw new Error("validation-peer-length");if(Q(e)||/\s/.test(e))throw new Error("validation-peer-chars");return e}function J(t,e){let n=t.replace(/\s+/g," ").trim();if(e&&n.length===0)throw new Error("validation-contact-name-required");if(n.length>64||Q(n))throw new Error("validation-contact-name-length");return n}function Re(t){let e=t.replace(/\s+/g," ").trim();if(e.length<1||e.length>48||Q(e))throw new Error("validation-profile-name");return e}function Te(t){let e=t.replace(/\s+/g," ").trim();if(e.length>160||Q(e))throw new Error("validation-profile-description");return e}function mn(t){let e=[],n="",i=null;for(let s=0;s<t.length;s+=1){let o=t.charAt(s);if(i!==null){if(o===i)i=null;else if(o==="\\"&&i==='"'){if(s+=1,s>=t.length)return null;n+=t.charAt(s)}else n+=o;continue}if(o==='"'||o==="'")i=o;else if(o==="."){if(n.length===0)return null;e.push(n),n=""}else{if(/\s/.test(o))continue;n+=o}}return i!==null||n.length===0?null:(e.push(n),e.join(".").toLowerCase())}function De(t){let e=t.trim();if(e.length===0)throw new Error("validation-profile-toml-empty");if(new TextEncoder().encode(e).length>16384)throw new Error("validation-profile-toml-size");if(Q(e.replace(/[\n\r\t]/g,"")))throw new Error("validation-profile-toml-control");let n="";for(let i of e.split(/\r?\n/)){let s=i.trim();if(s.length===0||s.startsWith("#"))continue;let o=/^\[([^\]]+)\]$/.exec(s);if(o){let l=(o[1]??"").replace(/^\[(.*)\]$/,"$1"),p=mn(l);if(p===null)throw new Error("validation-profile-toml-section");if(n=p,n==="secrets"||n.startsWith("secrets."))throw new Error("validation-profile-toml-secrets");continue}let r=s.indexOf("=");if(r<0)throw new Error("validation-profile-toml-unsupported");let c=mn(s.slice(0,r).trim());if(c===null)throw new Error("validation-profile-toml-key");let d=n.length>0?`${n}.${c}`:c;if(d==="secrets"||d.startsWith("secrets.")||d==="node.role"||d==="role")throw new Error("validation-profile-toml-role");if(i.length>1024)throw new Error("validation-profile-toml-line")}return e}function hn(t){let e=t.trim();if(e.length===0)throw new Error("validation-contact-link-empty");if(e.toLowerCase().startsWith("p2p://")){let n;try{n=new URL(e)}catch{throw new Error("validation-contact-link-malformed")}if(n.hostname.toLowerCase()!=="contact")throw new Error("validation-contact-link");let i=n.searchParams.get("peer")??n.searchParams.get("did")??"",s=n.searchParams.get("name")??"";return{peer:ye(i),claimedName:J(s,!1)}}if(/^[a-z][a-z0-9+.-]*:\/\//i.test(e))throw new Error("validation-contact-link");return{peer:ye(e),claimedName:""}}function yn(t,e){let n;try{n=ye(t)}catch{return null}let i=new URLSearchParams;i.set("peer",n);let s=e.replace(/\s+/g," ").trim();return s.length>0&&s.length<=64&&!Q(s)&&i.set("name",s),`p2p://contact?${i.toString()}`}function Lt(t){let e;try{e=ye(t.peer)}catch{return null}let n="";try{n=J(t.petname,!1)}catch{n=""}let i="";try{i=J(t.claimed_name,!1)}catch{i=""}let s=typeof t.note=="string"&&t.note.length<=256?Et(t.note):"";return{peer:e,petname:n||i||e.slice(0,16),claimedName:i,note:s,verified:t.verified,blocked:t.blocked,createdAtMs:typeof t.created_at_ms=="number"&&Number.isFinite(t.created_at_ms)?t.created_at_ms:Date.now()}}function V(t){let e=[];for(let n of t.slice(0,4096)){let i=Lt(n);i&&(e.some(s=>s.peer===i.peer)||e.push(i))}return e}function Ct(t){let e,n,i;try{e=Re(t.name),n=Te(t.description),i=De(t.toml)}catch{return null}return{name:e,description:n,toml:i,updatedAtMs:typeof t.updated_at_ms=="number"&&Number.isFinite(t.updated_at_ms)?t.updated_at_ms:Date.now()}}function oe(t){let e=[];for(let n of t.slice(0,32)){let i=Ct(n);i&&(e.some(s=>s.name===i.name)||e.push(i))}return e}function M(t){let e=typeof globalThis.crypto.randomUUID=="function"?globalThis.crypto.randomUUID():`${Date.now()}-${Math.floor(Math.random()*1e6)}`;return`ui-${t}-${e}`}function bn(){return $t(fn)==="true"}function Ae(t){St(fn,t?"true":"false")}function re(t,e){let n=t.find(i=>i.peer===e);return n?n.petname||n.claimedName||e.slice(0,16):e}async function kn(t,e){let n=[t.trim(),e.trim()].sort(),i=n[0]??"",s=n[1]??"",o=new TextEncoder().encode(`quantlinks.contact.safety-number.v1
${i.length}:${i}
${s.length}:${s}
`),r=await globalThis.crypto.subtle.digest("SHA-512",o),c=new Uint8Array(r),d=[];for(let l=0;l<12;l+=1){let p=l*4,g=((c[p]??0)*16777216+((c[p+1]??0)<<16)+((c[p+2]??0)<<8)+(c[p+3]??0))%1e5;d.push(String(g).padStart(5,"0"))}return d.join(" ")}function Ne(t){return t.length<=28?t:`${t.slice(0,14)}\u2026${t.slice(-10)}`}var Pt=`[routing]
default_profile = "direct-multipath"
`,Rt=["fast-transfer","private-browse","anonymous","lan-mesh","field","deep-space"],qe=Rt;function _n(){return{status:null,explain:null,workloads:[],messages:null,messageDraftDestination:"",messageDraftBody:"",messageDraftExpiry:"0",events:[],doctor:null,diagnostics:null,diagnosticProbes:[],shellDiagnostics:null,updateManifest:"",updateManifestUrl:"",updateArtifactPath:"",updateArtifactUrl:"",updatePlannedManifest:"",updatePlan:null,updateResult:null,supportPreview:null,supportWrite:null,supportReviewer:"",supportBundles:[],supportAgentBundle:null,telemetryDraft:null,supportInboxDraft:null,logs:[],plan:null,plannedToml:"",planSource:null,lastOperation:null,selectedPreset:"fast-transfer",killSwitch:!1,draftToml:Pt,settingsDraft:{},delegations:[],revokedIds:[],leakTest:"not-run",leakDetail:"",supportBundleReviewed:!1,supportBundlePath:"",contacts:[],profiles:[],shareLinks:[],syncFolders:[],syncConflicts:[],installedPlugins:[],dnsBlocklistText:"",dnsAllowlistText:"",dnsDraftDirty:!1,dnsStatus:null,connectivityPaused:!1,connectivityReason:"",connectionCheck:null,onboardingDismissed:bn(),notice:"",error:""}}async function X(t,e){e.error="";let n=await Promise.allSettled([t.getNodeStatus(),t.explainConfig(),t.listWorkloads(),t.subscribe(0),t.logTail(50),t.listDelegations(),t.listMessages(),t.diagnostics(),t.diagnosticProbes(),t.shellDiagnostics(),t.getWorkspace(),t.getDnsPolicy()]),[i,s,o,r,c,d,l,p,g,m,v,b]=n,S=e.status===null,h=e.settingsDraft["vpn.kill_switch"]!==void 0,u=null;if(i.status==="fulfilled"&&(e.status=i.value,S&&(e.selectedPreset=i.value.preset||e.selectedPreset),h||(u=i.value.role!=="field-relay")),b.status==="fulfilled"&&(e.dnsStatus=b.value.status,e.dnsDraftDirty||(e.dnsBlocklistText=b.value.blocklist_text,e.dnsAllowlistText=b.value.allowlist_text)),s.status==="fulfilled"&&(e.explain=s.value,!h)){let _=s.value.entries.find(k=>k.key==="vpn.kill_switch");_&&(u=_.value==="true")}o.status==="fulfilled"&&(e.workloads=o.value.workloads),r.status==="fulfilled"&&(e.events=r.value.slice(-2e3)),c.status==="fulfilled"&&(e.logs=c.value.lines),d.status==="fulfilled"&&(e.delegations=d.value.delegations.map(Tt)),l.status==="fulfilled"&&(e.messages=l.value),p.status==="fulfilled"&&(e.diagnostics=p.value),g.status==="fulfilled"&&(e.diagnosticProbes=g.value),m.status==="fulfilled"&&(e.shellDiagnostics=m.value),v.status==="fulfilled"?(e.contacts=V(v.value.contacts),e.profiles=oe(v.value.profiles),e.shareLinks=v.value.share_links,e.syncFolders=v.value.sync_folders,e.syncConflicts=v.value.sync_conflicts,e.installedPlugins=v.value.installed_plugins,e.connectivityPaused=v.value.connectivity?.paused===!0,e.connectivityReason=v.value.connectivity?.reason??""):e.error=String(v.reason),h||(u!==null?(e.killSwitch=u,S&&(e.draftToml=ae(e.draftToml,e.killSwitch))):S&&(e.draftToml=ae(e.draftToml,e.killSwitch)));let $=n.filter(_=>_.status==="rejected");if($.length>0){let _=new Set($.map(k=>String(k.reason)));e.error=Array.from(_).join("; ")}}function Tt(t){let e=t.effect?.action,n=t.gender==="masculine"||t.gender==="feminine"?t.gender:"other";return{id:t.id,requester:t.requester,gender:n,effect:{action:e==="send-media"||e==="write-site"||e==="read-files"?e:"read-files",resource:t.effect?.resource??"",expiresAtMs:t.effect?.expires_at_ms??0},provenance:t.provenance.map(i=>({role:i.role==="device"||i.role==="plugin"?i.role:"root",signer:i.signer})),scopes:t.scopes,disclosure:{encoding:t.disclosure?.encoding??"",cid:t.disclosure?.cid??"",byteRange:t.disclosure?.byte_range??""}}}function xn(t,e){let n=t.delegations.findIndex(s=>s.id===e);if(n<0)return null;let[i]=t.delegations.splice(n,1);return i&&t.revokedIds.push(e),i??null}function Ie(t,e){return t.filter(n=>n.kind===e)}function Me(t,e){let n=t.explain?.entries.find(i=>i.key===e);return n?{value:n.value,layers:n.layers}:null}function ce(t){return t.status&&!t.status.duty_cycle_compliant?"degraded":t.status&&t.status.active_peers===0?"blocked":le(t).length>0?"direct":t.status&&t.status.active_peers>0?"relay":"blocked"}var wn=new WeakMap;function le(t){let e=wn.get(t.events);if(e)return e;let n=new Map;for(let s of t.events){if(!s.peer_path)continue;let o=s.peer_path,r=`${o.peer_id}:${o.path_id}`;if(o.kind==="removed"){n.delete(r);continue}(o.kind==="added"||o.kind==="migrated")&&n.set(r,{peerId:o.peer_id,pathId:o.path_id,kind:o.kind,rttMs:o.rtt_ms})}let i=Array.from(n.values());return wn.set(t.events,i),i}function de(t){return t.status==="fulfilled"?t.value:null}async function $n(t,e){let[n,i,s,o,r]=await Promise.allSettled([t.getNodeStatus(),t.explainConfig(),t.doctor(!1),t.leakTest(),t.diagnostics()]),c=de(n),d=de(i),l=de(s),p=de(o),g=de(r),m=[];if(!c)m.push({id:"status",severity:"action",detailKey:"check-status-failed",args:{},route:"diagnostics"});else{let u=c.suite_state.toLowerCase(),$=u==="active"||u==="ok";m.push({id:"suite",severity:$?"ok":"action",detailKey:$?"check-suite-ok":"check-suite-action",args:{state:c.suite_state,suite:c.suite_id},route:"policy"}),m.push({id:"duty-cycle",severity:c.duty_cycle_compliant?"ok":"action",detailKey:c.duty_cycle_compliant?"check-duty-cycle-ok":"check-duty-cycle-action",args:{utilization:Math.round(c.airtime_utilization_permille/10)},route:"network"})}if(l?m.push({id:"doctor",severity:l.healthy?"ok":"action",detailKey:l.healthy?"check-doctor-ok":"check-doctor-action",args:{restored:l.restored_from_journal?1:0},route:"diagnostics"}):m.push({id:"doctor",severity:"notice",detailKey:"check-doctor-unavailable",args:{},route:"diagnostics"}),!p)m.push({id:"leak-test",severity:"notice",detailKey:"check-leak-unavailable",args:{},route:"diagnostics"});else{let u=p.checks.filter($=>!$.passed).map($=>$.name);m.push({id:"leak-test",severity:p.passed?"ok":"action",detailKey:p.passed?"check-leak-ok":"check-leak-action",args:{failed:u.length>0?u.join(", "):"unknown",passed:p.checks.length-u.length,total:p.checks.length},route:"diagnostics"})}if(c){let u=le(e);c.active_peers===0?m.push({id:"peers",severity:"notice",detailKey:"check-peers-empty",args:{count:c.active_peers},route:"peers-requests"}):u.length===0?m.push({id:"peers",severity:"notice",detailKey:"check-path-empty",args:{count:c.active_peers},route:"peers-requests"}):m.push({id:"peers",severity:"ok",detailKey:"check-peers-ok",args:{count:c.active_peers,paths:u.length},route:"overview"})}let v=g?.telemetry_consent?.active===!0||g?.service?.telemetry_enabled===!0;m.push({id:"telemetry",severity:v?"notice":"ok",detailKey:v?"check-telemetry-on":"check-telemetry-off",args:{},route:"diagnostics"});let b=d?.entries.find(u=>u.key==="routing.default_profile")?.value??c?.preset??"unknown";m.push({id:"routing",severity:"ok",detailKey:"check-routing",args:{profile:b},route:"connect"});let S=m.filter(u=>u.severity==="action").length,h=m.filter(u=>u.severity==="notice").length;return{ranAtMs:Date.now(),items:m,actions:S,notices:h}}var Dt=/^##\s+(.+?)\s+\{#([a-z0-9-]+)\}\s*$/gm;function Ln(t){let e=[],n=Array.from(t.matchAll(Dt));for(let i=0;i<n.length;i+=1){let s=n[i];if(!s)continue;let o=s.index+s[0].length,c=n[i+1]?.index??t.length,d=s[2]??"",l=(s[1]??"").trim();e.push({anchor:d,title:l,body:t.slice(o,c).trim()})}return e}function At(t){let e=t.trim();return e.length===0?null:e.startsWith("#")||e.startsWith("/")&&!e.startsWith("//")||/^https?:\/\//i.test(e)?e:/^[a-z][a-z0-9+.-]*:/i.test(e)||e.startsWith("//")?null:e}function ze(t,e,n){let i=At(e);if(!i){t.push(document.createTextNode(n));return}let s=document.createElement("a");s.href=i,s.textContent=n,/^https?:\/\//i.test(i)&&(s.rel="noopener noreferrer"),t.push(s)}function Sn(t){let e=[],n=/(`[^`]+`|\*\*[^*]+\*\*|\[[^\]]+\]\([^)\s]+\)|<https?:\/\/[^>\s]+>|https?:\/\/[^\s<]+)/g,i=0;for(let s of t.matchAll(n)){let o=s.index;o>i&&e.push(document.createTextNode(t.slice(i,o)));let r=s[0];if(r.startsWith("`")){let c=document.createElement("code");c.textContent=r.slice(1,-1),e.push(c)}else if(r.startsWith("**")){let c=document.createElement("strong");c.textContent=r.slice(2,-2),e.push(c)}else if(r.startsWith("[")){let c=r.indexOf("](");ze(e,r.slice(c+2,-1),r.slice(1,c))}else if(r.startsWith("<")){let c=r.slice(1,-1);ze(e,c,c)}else{let c=r.replace(/[),.;:]+$/g,"");ze(e,c,c),c.length<r.length&&e.push(document.createTextNode(r.slice(c.length)))}i=o+r.length}return i<t.length&&e.push(document.createTextNode(t.slice(i))),e}var En=new Map;function Nt(t){let e=document.createDocumentFragment(),n=t.split(`
`),i=[],s=null,o=()=>{if(i.length===0)return;let c=document.createElement("p");for(let[d,l]of i.entries()){d>0&&c.append(document.createElement("br"));for(let p of Sn(l))c.append(p)}e.append(c),i=[]},r=()=>{s&&e.append(s),s=null};for(let c of n){let d=c.trimEnd();if(d.startsWith("- ")){o(),s||(s=document.createElement("ul"));let l=document.createElement("li");for(let p of Sn(d.slice(2)))l.append(p);s.append(l);continue}if(r(),d.trim()===""){o();continue}if(d.startsWith("### ")){o();let l=document.createElement("h3");l.textContent=d.slice(4),e.append(l);continue}i.push(d)}return o(),r(),e}function Cn(t,e){let n=En.get(e);n||(n=Nt(e),En.set(e,n)),t.replaceChildren(n.cloneNode(!0))}var Ue=[{route:"overview",navKey:"nav-overview",titleKey:"overview-title",anchor:"overview"},{route:"connect",navKey:"nav-connect",titleKey:"connect-title",anchor:"connect"},{route:"peers-requests",navKey:"nav-peers-requests",titleKey:"peers-title",anchor:"delegation"},{route:"transfers",navKey:"nav-transfers",titleKey:"transfers-title",anchor:"workloads"},{route:"sites",navKey:"nav-sites",titleKey:"sites-title",anchor:"workloads"},{route:"media",navKey:"nav-media",titleKey:"media-title",anchor:"workloads"},{route:"plugins",navKey:"nav-plugins",titleKey:"plugins-title",anchor:"workloads"},{route:"network",navKey:"nav-network",titleKey:"network-title",anchor:"network"},{route:"policy",navKey:"nav-policy",titleKey:"policy-title",anchor:"policy"},{route:"resilience",navKey:"nav-resilience",titleKey:"resilience-title",anchor:"resilience"},{route:"diagnostics",navKey:"nav-diagnostics",titleKey:"diagnostics-title",anchor:"diagnostics"},{route:"settings",navKey:"nav-settings",titleKey:"settings-title",anchor:"settings"},{route:"docs",navKey:"nav-docs",titleKey:"docs-title",anchor:"docs"}],qt=["overview","connect","delegation","workloads","network","policy","resilience","diagnostics","settings","localization","security","docs"];function R(t,e,n,i){let s=i??t.t(e);return a("a",{class:"help-link",href:`#/docs/${n}`,ariaLabel:t.t("help-link-aria",{control:s}),data:{helpAnchor:n,focusKey:`help:${n}:${e}`}},["?"])}function U(t,e,n,i,s="h1"){return a(s,{id:e,class:"section-title"},[t.t(n)," ",R(t,n,i)])}function w(t,e,n="card"){return a("section",{class:n},[a("h2",{class:"card-title"},[t]),...e])}function D(t){let e=a("dl",{class:"kv-list"});for(let[n,i]of t)e.append(a("dt",{},[n]),a("dd",{},[i]));return e}function A(t,e,n){let i=a("table",{class:"data-table"});i.append(a("caption",{},[t]));let s=a("thead"),o=a("tr");for(let c of e)o.append(a("th",{role:"columnheader"},[c]));s.append(o);let r=a("tbody");for(let c of n){let d=a("tr");for(let l of c)d.append(a("td",{},[l]));r.append(d)}return i.append(s,r),i}function q(t,e="no-data"){return a("p",{class:"empty"},[t.t(e)])}function Y(t,e){e&&t.planSource!==e||(t.plan=null,t.plannedToml="",t.planSource=null)}async function It(t,e){let{state:n,client:i,i18n:s}=t;if(!n.status||!n.plan||n.planSource!==e)throw new Error(s.t("network-plan-missing"));let o=n.plan.expected_generation,r=await i.applyConfig(o,n.plannedToml,`ui-${e}-${o}-${Date.now()}`);return n.lastOperation=r.operation,n.plan=null,n.plannedToml="",n.planSource=null,n.settingsDraft={},await X(i,n),n.status.generation=r.generation,r}function Tn(t,e,n){let{i18n:i}=t,s=a("div",{class:"plan-result",id:n,ariaLive:"polite"});return s.append(D([[i.t("network-plan-generations"),`${i.richNumber(e.expected_generation)} \u2192 ${i.richNumber(e.next_generation)}`],[i.t("network-plan-airtime"),i.t("network-airtime-ms",{value:i.richNumber(e.predicted_airtime_ms_per_day)})],[i.t("network-plan-torn-sessions"),e.torn_down_sessions.join(", ")||"\u2014"],[i.t("network-plan-torn-tunnels"),e.torn_down_tunnels.join(", ")||"\u2014"],[i.t("network-plan-envelopes"),e.envelopes_affected.join(", ")||"\u2014"],[i.t("network-plan-suite"),e.suite_policy_implications.join("; ")||"\u2014"],[i.t("network-plan-contact"),e.contact_plan_implications.join("; ")||"\u2014"]])),e.changes.length>0&&s.append(A(i.t("network-plan-changes"),[i.t("settings-key"),i.t("network-plan-class"),i.t("network-plan-kind"),i.t("network-plan-old"),i.t("network-plan-new")],e.changes.map(o=>[o.key,o.class,o.kind,o.old_value,o.new_value]))),s}function Dn(t,e){let{i18n:n,state:i}=t,s=e==="network"?"network":"connect",o=`${s}-confirm-apply`,r=`${s}-apply-button`,c=a("input",{id:o,type:"checkbox",name:"confirm_apply",ariaLabel:n.t("network-confirm-apply")}),d=a("button",{type:"button",id:r,class:"danger-button",ariaLabel:n.t("network-apply-button"),disabled:!0,data:{helpAnchor:"network"}},[n.t("network-apply-button")]),l=()=>{d.disabled=!(c.checked&&i.plan!==null&&i.planSource===e)};return c.addEventListener("change",l),d.addEventListener("click",()=>{P(t,async()=>{if(!c.checked)throw new Error(n.t("confirm-required"));let p=await It(t,e),g=i.error;e==="network"?t.setNotice(n.t("network-applied",{generation:n.richNumber(p.generation)})):t.setNotice(n.t("connect-preset-applied",{preset:n.t(`connect-preset-${i.selectedPreset}`)})),g&&t.setError(g)})}),l(),a("div",{class:"plan-apply-controls"},[a("div",{class:"form-row"},[c,a("label",{class:"field-label",for:o},[n.t("network-confirm-apply")])]),a("div",{class:"action-row"},[d,R(n,"network-apply-button","network")])])}async function P(t,e){try{await e(),t.rerender()}catch(n){let i=n instanceof Error?n.message:String(n);t.setError(i.startsWith("validation-")?t.i18n.t(i):i),t.rerender()}}function An(t,e,n){switch(t){case"overview":return Pn(n);case"connect":return Ht(n);case"peers-requests":return Gt(n);case"transfers":return Oe("transfer","transfers-title","workloads",n);case"sites":return Oe("site","sites-title","workloads",n);case"media":return Oe("media","media-title","workloads",n);case"plugins":return Jt(n);case"network":return Xt(n);case"policy":return Zt(n);case"resilience":return Yt(n);case"diagnostics":return ei(n);case"settings":return gi(n);case"docs":return mi(e,n);default:return Pn(n)}}function Z(t,e,n){return a("a",{class:"inline-link",href:`#/${e}`,ariaLabel:t.t(n)},[t.t(n)])}async function Nn(t){let e=await $n(t.client,t.state);t.state.connectionCheck=e,t.setNotice(t.i18n.t("connection-check-done",{actions:e.actions,notices:e.notices}))}function Mt(t){let{i18n:e,state:n}=t,i=(n.messages?.messages??[]).some(d=>d.direction==="outbound"),s=[{id:"role",done:n.status!==null,titleKey:"setup-step-role",control:Z(e,"connect","setup-open-connect")},{id:"check",done:n.connectionCheck!==null,titleKey:"setup-step-check",control:(()=>{let d=a("button",{type:"button",id:"setup-check-button",ariaLabel:e.t("setup-run-check")},[e.t("setup-run-check")]);return d.addEventListener("click",()=>{P(t,async()=>{await Nn(t)})}),d})()},{id:"contact",done:n.contacts.length>0,titleKey:"setup-step-contact",control:Z(e,"peers-requests","setup-open-people")},{id:"message",done:i,titleKey:"setup-step-message",control:Z(e,"connect","setup-open-messages")}],o=s.filter(d=>d.done).length,r=a("ol",{class:"setup-steps",id:"setup-steps"});for(let d of s){let l=a("span",{class:d.done?"status-pill status-ok":"status-pill status-pending"},[d.done?e.t("setup-done"):e.t("setup-todo")]);r.append(a("li",{class:d.done?"setup-step done":"setup-step",id:`setup-${d.id}`},[a("span",{class:"setup-step-title"},[e.t(d.titleKey)]),l,d.control]))}let c=a("button",{type:"button",id:"setup-dismiss",ariaLabel:e.t("setup-dismiss")},[e.t("setup-dismiss")]);return c.addEventListener("click",()=>{n.onboardingDismissed=!0,Ae(!0),t.setNotice(e.t("setup-dismissed")),t.rerender()}),w(e.t("setup-title"),[a("p",{class:"intro"},[e.t("setup-progress",{completed:o,total:s.length})]),r,a("div",{class:"action-row"},[c])],"card setup-card")}function zt(t){let{i18n:e,state:n}=t,i=a("button",{type:"button",id:"connection-check-run",ariaLabel:e.t("connection-check-run"),data:{helpAnchor:"overview"}},[e.t("connection-check-run")]);i.addEventListener("click",()=>{P(t,async()=>{await Nn(t)})});let s=[a("p",{class:"intro"},[e.t("connection-check-intro")]),a("div",{class:"action-row"},[i,R(e,"connection-check-run","overview")])],o=n.connectionCheck;if(o){let r=o.actions>0?"connection-check-summary-actions":o.notices>0?"connection-check-summary-notices":"connection-check-summary-ok",c=a("div",{class:"connection-check-result",id:"connection-check-result"},[a("p",{class:"connection-check-summary",role:"status"},[e.t(r,{actions:o.actions,notices:o.notices})])]),d=a("ul",{class:"check-list"});for(let l of o.items){let p=e.t(l.detailKey,l.args),g=a("li",{class:`check-item check-${l.severity}`,data:{checkId:l.id}},[a("span",{class:"check-marker",ariaHidden:!0},[l.severity==="ok"?"\u2713":l.severity==="notice"?"\u2022":"!"]),a("span",{class:"check-detail"},[p])]);l.route&&g.append(Z(e,l.route,"check-open-surface")),d.append(g)}c.append(d),s.push(c)}return w(e.t("connection-check-title"),s)}function Ot(t){let{i18n:e,state:n}=t,i=b=>n.explain?.entries.find(S=>S.key===b)?.value??null,s=n.diagnostics,o=s===null?e.t("privacy-unknown"):s.telemetry_consent?.active===!0||s.service?.telemetry_enabled===!0?e.t("privacy-on"):e.t("privacy-off"),r=n.killSwitch?e.t("privacy-on"):e.t("privacy-off"),c=i("routing.default_profile")??n.status?.preset??e.t("privacy-unknown"),d=i("network.enable_dht"),l=d===null?e.t("privacy-unknown"):d==="true"?e.t("privacy-on"):e.t("privacy-off"),p=i("resolver.upstream")??i("vpn.dns_mode")??e.t("privacy-unknown"),g=s?.support_inbox,m=g?e.t("privacy-support-value",{pending:g.pending_bundles,readers:g.authorized_readers}):e.t("privacy-off"),v=(b,S,h,u)=>[b,a("span",{},[S," ",Z(e,h,u)])];return w(e.t("privacy-summary-title"),[a("p",{class:"intro"},[e.t("privacy-summary-intro")]),D([v(e.t("privacy-telemetry"),o,"diagnostics","privacy-open-diagnostics"),v(e.t("privacy-kill-switch"),r,"network","privacy-open-network"),v(e.t("privacy-routing"),c,"connect","privacy-open-connect"),v(e.t("privacy-dht"),l,"network","privacy-open-network"),v(e.t("privacy-resolver"),p,"network","privacy-open-network"),v(e.t("privacy-support"),m,"diagnostics","privacy-open-diagnostics"),v(e.t("privacy-offline-pause"),n.connectivityPaused?e.t("privacy-on"):e.t("privacy-off"),"connect","privacy-open-connect")])],"card privacy-summary-card")}function Ut(t){let{i18n:e,state:n}=t,i=n.messages?.local_id.trim()??"",s=[a("p",{class:"intro"},[e.t("people-intro")])],o=i.length>0?yn(i,i):null;if(o){let l=a("input",{id:"contact-link-value",type:"text",ariaLabel:e.t("people-your-link"),value:o});l.readOnly=!0;let p=a("button",{type:"button",id:"contact-link-copy",ariaLabel:e.t("contact-link-copy")},[e.t("contact-link-copy")]);p.addEventListener("click",()=>{P(t,async()=>{await navigator.clipboard.writeText(o),t.setNotice(e.t("contact-link-copied"))})}),s.push(a("div",{class:"contact-link-block"},[a("label",{class:"field-label",for:"contact-link-value"},[e.t("people-your-link")]),l,a("div",{class:"action-row"},[p]),a("p",{class:"explainer"},[e.t("people-link-explainer")])]))}else s.push(a("p",{class:"explainer"},[e.t("people-link-unavailable")]));let r=a("input",{id:"contact-add-input",type:"text",ariaLabel:e.t("contact-add-link-label")});r.setAttribute("placeholder",e.t("contact-add-link-placeholder"));let c=a("input",{id:"contact-add-petname",type:"text",ariaLabel:e.t("contact-add-petname-label")});c.setAttribute("placeholder",e.t("contact-add-petname-placeholder"));let d=a("button",{type:"button",id:"contact-add-button",ariaLabel:e.t("contact-add-button")},[e.t("contact-add-button")]);if(d.addEventListener("click",()=>{P(t,async()=>{let l=hn(r.value),p=J(c.value,!1),g=n.contacts.find(b=>b.peer===l.peer);if(!g&&n.contacts.length>=4096)throw new Error(e.t("contact-limit"));let m=J(p||g?.petname||l.claimedName||Ne(l.peer),!0),v=await t.client.mutateContact("upsert",l.peer,m,l.claimedName,M("contact-upsert"));n.contacts=V(v.contacts),t.setNotice(g?e.t("contact-updated"):e.t("contact-added"))})}),s.push(a("div",{class:"contact-add-form"},[a("div",{class:"form-row"},[a("label",{class:"field-label",for:"contact-add-input"},[e.t("contact-add-link-label")]),r]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"contact-add-petname"},[e.t("contact-add-petname-label")]),c]),a("div",{class:"action-row"},[d])])),n.contacts.length===0)s.push(a("p",{class:"empty"},[e.t("contacts-empty")]));else{let l=a("div",{class:"contact-list",id:"contact-list"});n.contacts.forEach((p,g)=>{let m=re(n.contacts,p.peer),v=a("span",{class:p.verified?"status-pill status-ok":"status-pill status-pending",id:`contact-verified-${g}`},[p.verified?e.t("contact-verified"):e.t("contact-unverified")]),b=a("article",{class:p.blocked?"contact-card blocked":"contact-card",ariaLabel:e.t("contact-card-label",{name:m}),data:{contactPeer:p.peer}});b.append(a("h3",{class:"contact-name"},[m," ",v])),p.blocked&&b.append(a("p",{class:"blocked-note"},[e.t("contact-blocked")])),b.append(a("p",{class:"contact-peer"},[a("code",{title:p.peer},[Ne(p.peer)])])),p.claimedName.length>0&&p.claimedName!==m&&b.append(a("p",{class:"explainer"},[e.t("contact-claimed-name",{name:p.claimedName})]));let S=a("code",{class:"safety-number",id:`contact-safety-${g}`,data:{safetyPeer:p.peer}},[e.t("safety-calculating")]);i.length>0?(async()=>{try{S.textContent=await kn(i,p.peer)}catch{S.textContent=e.t("safety-unavailable")}})():S.textContent=e.t("safety-local-missing"),b.append(a("p",{class:"safety-label"},[e.t("safety-number-label")]),S,a("p",{class:"explainer"},[e.t("safety-number-explainer")]));let h=a("button",{type:"button",id:`contact-message-${g}`,ariaLabel:e.t("contact-message",{name:m}),disabled:p.blocked},[e.t("contact-message-action")]);h.addEventListener("click",()=>{p.blocked||(n.messageDraftDestination=p.peer,t.setNotice(e.t("contact-message-ready",{name:m})),window.location.hash="#/connect")});let u=a("button",{type:"button",id:`contact-verify-${g}`,ariaLabel:p.verified?e.t("contact-unverify-action",{name:m}):e.t("contact-verify-action",{name:m})},[p.verified?e.t("contact-unverify"):e.t("contact-verify")]);u.addEventListener("click",()=>{let k=!p.verified;P(t,async()=>{let y=await t.client.mutateContact(k?"verify":"unverify",p.peer,"","",M("contact-verify"));n.contacts=V(y.contacts),t.setNotice(k?e.t("contact-marked-verified"):e.t("contact-marked-unverified"))})});let $=a("button",{type:"button",id:p.blocked?`contact-unblock-${g}`:`contact-block-${g}`,ariaLabel:p.blocked?e.t("contact-unblock-action",{name:m}):e.t("contact-block-action",{name:m}),data:{focusKey:`contact-toggle:${p.peer}`}},[p.blocked?e.t("contact-unblock"):e.t("contact-block")]);$.addEventListener("click",()=>{let k=!p.blocked;P(t,async()=>{let y=await t.client.mutateContact(k?"block":"unblock",p.peer,"","",M("contact-block"));n.contacts=V(y.contacts),t.setNotice(k?e.t("contact-blocked-notice"):e.t("contact-unblocked-notice"))})});let _=a("button",{type:"button",class:"danger-button",id:`contact-remove-${g}`,ariaLabel:e.t("contact-remove-action",{name:m}),data:{focusKey:`contact-remove:${p.peer}`}},[e.t("contact-remove")]);_.addEventListener("click",()=>{P(t,async()=>{let k=await t.client.mutateContact("remove",p.peer,"","",M("contact-remove"));n.contacts=V(k.contacts),t.setNotice(e.t("contact-removed"))})}),b.append(a("div",{class:"action-row"},[h,u,$,_])),l.append(b)}),s.push(l)}return w(e.t("people-title"),s,"card people-card")}function jt(t){let{i18n:e,state:n}=t,i=[a("p",{class:"intro"},[e.t("profiles-intro")])];if(n.profiles.length===0)i.push(a("p",{class:"empty"},[e.t("profiles-empty")]));else{let c=a("div",{class:"profile-list",id:"profile-list"});n.profiles.forEach((d,l)=>{let p=a("article",{class:"profile-card",ariaLabel:e.t("profile-card-label",{name:d.name})});p.append(a("h3",{class:"profile-name"},[d.name])),d.description.length>0&&p.append(a("p",{class:"explainer"},[d.description])),p.append(a("details",{class:"profile-patch"},[a("summary",{},[e.t("profile-show-patch")]),a("pre",{},[d.toml])]));let g=a("button",{type:"button",id:`profile-load-${l}`,ariaLabel:e.t("profile-load-action",{name:d.name})},[e.t("profile-load")]);g.addEventListener("click",()=>{n.draftToml=d.toml,n.settingsDraft={},Y(n),n.plan=null,n.plannedToml="",n.planSource=null,t.setNotice(e.t("profile-loaded",{name:d.name})),t.rerender()});let m=a("button",{type:"button",class:"danger-button",id:`profile-delete-${l}`,ariaLabel:e.t("profile-delete-action",{name:d.name}),data:{focusKey:`profile-delete:${d.name}`}},[e.t("profile-delete")]);m.addEventListener("click",()=>{P(t,async()=>{let v=await t.client.deleteProfile(d.name,M("profile-delete"));n.profiles=oe(v.profiles),t.setNotice(e.t("profile-deleted",{name:d.name}))})}),p.append(a("div",{class:"action-row"},[g,m])),c.append(p)}),i.push(c)}let s=a("input",{id:"profile-name",type:"text",ariaLabel:e.t("profile-name-label")});s.setAttribute("placeholder",e.t("profile-name-placeholder"));let o=a("input",{id:"profile-description",type:"text",ariaLabel:e.t("profile-description-label")}),r=a("button",{type:"button",id:"profile-save-button",ariaLabel:e.t("profile-save")},[e.t("profile-save")]);return r.addEventListener("click",()=>{P(t,async()=>{let c=Re(s.value),d=Te(o.value),l=De(n.draftToml);if(n.profiles.findIndex(m=>m.name===c)<0&&n.profiles.length>=32)throw new Error(e.t("profile-limit"));let g=await t.client.saveProfile(c,d,l,M("profile-save"));n.profiles=oe(g.profiles),t.setNotice(g.replaced?e.t("profile-updated",{name:c}):e.t("profile-saved",{name:c}))})}),i.push(a("div",{class:"profile-add-form"},[a("div",{class:"form-row"},[a("label",{class:"field-label",for:"profile-name"},[e.t("profile-name-label")]),s]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"profile-description"},[e.t("profile-description-label")]),o]),a("div",{class:"action-row"},[r])])),w(e.t("profiles-title"),i,"card profiles-card")}function Pn(t){let{i18n:e,state:n}=t,i=a("section",{class:"surface"});i.setAttribute("aria-labelledby","surface-heading"),i.append(U(e,"surface-heading","overview-title","overview")),i.append(a("p",{class:"intro"},[e.t("overview-intro")])),n.onboardingDismissed||i.append(Mt(t));let s=n.status;if(s){let d=ce(n),l=w(e.t("overview-status-card"),[D([[e.t("overview-role"),s.role],[e.t("overview-preset"),e.t(`connect-preset-${s.preset}`)===`connect-preset-${s.preset}`?s.preset:e.t(`connect-preset-${s.preset}`)],[e.t("overview-generation"),e.richNumber(s.generation)],[e.t("overview-envelope"),s.envelope],[e.t("overview-connection"),e.t(`connection-${d}`)],[e.t("overview-peers"),e.t("active-peers",{count:s.active_peers})],[e.t("overview-queue"),e.richNumber(s.queue_depth)],[e.t("overview-airtime"),e.percent(s.airtime_utilization_permille)],[e.t("overview-suite"),`${e.richNumber(s.suite_id)} \xB7 ${s.suite_state}`],[e.t("overview-contact-window"),s.contact_window_active?e.t("contact-window-active"):e.t("contact-window-closed")]])]);if(l.append(a("p",{class:"provenance-note"},[e.t("overview-duty-cycle",{state:s.duty_cycle_compliant?e.t("compliant"):e.t("non-compliant")})])),s.policy_provenance.length>0){let p=a("ul",{class:"provenance-list"});for(let g of s.policy_provenance)p.append(a("li",{},[`${g.key} = ${g.value} `,a("span",{class:"chain"},[g.layers.join(" \u2192 ")])]));l.append(a("h3",{},[e.t("policy-provenance")]),p)}i.append(l)}else i.append(q(e,"loading"));let o=le(n),r=w(e.t("overview-paths"),[o.length===0?q(e,"overview-no-paths"):A(e.t("overview-paths-caption"),[e.t("overview-peer"),e.t("overview-path"),e.t("overview-kind"),e.t("overview-rtt")],o.map(d=>[d.peerId,d.pathId,d.kind,e.rtt(d.rttMs)]))]);i.append(r),i.append(zt(t)),i.append(Ot(t));let c=a("div",{class:"action-row"},[a("button",{type:"button",id:"refresh-status",ariaLabel:e.t("refresh"),data:{testid:"refresh-status"}},[e.t("refresh")]),R(e,"refresh","overview")]);if(c.firstElementChild?.addEventListener("click",()=>{P(t,async()=>{if(await X(t.client,t.state),t.state.error)throw new Error(t.state.error);t.setNotice(e.t("refreshed"))})}),n.onboardingDismissed){let d=a("button",{type:"button",id:"setup-show",ariaLabel:e.t("setup-show")},[e.t("setup-show")]);d.addEventListener("click",()=>{n.onboardingDismissed=!1,Ae(!1),t.setNotice(e.t("setup-shown")),t.rerender()}),c.append(d)}return i.append(c),i}function Bt(t){let{i18n:e,state:n,client:i}=t,s=n.messages,o=w(e.t("messages-card"),[]);o.append(a("p",{class:"intro"},[e.t("messages-intro")])),s&&o.append(D([[e.t("messages-local-id"),s.local_id],[e.t("messages-store-location"),s.store_forward_location||"\u2014"],[e.t("messages-store-usage"),`${e.bytes(s.store_forward_bytes)} / ${e.bytes(s.store_forward_max_bytes)}`],[e.t("messages-expiry"),`${e.richNumber(s.store_forward_message_expiry_secs)} s`]]));let r="messages-destination",c="messages-body",d="messages-expiry",l=a("input",{id:r,name:"destination",type:"text",ariaLabel:e.t("messages-destination-label"),value:n.messageDraftDestination}),p=a("textarea",{id:c,name:"body",ariaLabel:e.t("messages-body-label")});p.rows=3,p.value=n.messageDraftBody;let g=a("input",{id:d,name:"expires_in_secs",type:"number",ariaLabel:e.t("messages-expiry-label"),value:n.messageDraftExpiry});g.min="0",l.addEventListener("input",()=>{n.messageDraftDestination=l.value}),l.setAttribute("list","messages-contact-options"),p.addEventListener("input",()=>{n.messageDraftBody=p.value}),g.addEventListener("input",()=>{n.messageDraftExpiry=g.value});let m=a("button",{type:"button",id:"messages-send",ariaLabel:e.t("messages-send"),data:{helpAnchor:"connect"}},[e.t("messages-send")]);m.addEventListener("click",()=>{P(t,async()=>{let h=n.messageDraftDestination.trim();if(!h||!n.messageDraftBody)throw new Error(e.t("messages-required"));if(n.contacts.find(k=>k.peer===h)?.blocked)throw new Error(e.t("contact-blocked-send"));let $=Number.parseInt(n.messageDraftExpiry||"0",10),_=await i.sendMessage(h,n.messageDraftBody,Number.isFinite($)&&$>0?$:0);n.messageDraftBody="",n.notice=e.t("messages-sent",{id:_.message_id,envelope:_.envelope}),await X(i,n)})});let v=a("datalist",{id:"messages-contact-options"});for(let h of n.contacts)h.blocked||v.append(a("option",{value:h.peer},[re(n.contacts,h.peer)]));o.append(v,a("div",{class:"form-row"},[a("label",{class:"field-label",for:r},[e.t("messages-destination-label")]),l]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:c},[e.t("messages-body-label")]),p]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:d},[e.t("messages-expiry-label")]),g]),a("div",{class:"action-row"},[m,R(e,"messages-send","connect")]));let b=new Set(n.contacts.filter(h=>h.blocked).map(h=>h.peer)),S=(s?.messages??[]).slice().reverse().filter(h=>!b.has(h.source)&&!b.has(h.destination));return o.append(S.length===0?q(e,"messages-empty"):A(e.t("messages-caption"),[e.t("messages-direction"),e.t("messages-source"),e.t("messages-destination"),e.t("messages-envelope"),e.t("messages-status"),e.t("messages-body")],S.map(h=>[h.direction,re(n.contacts,h.source),re(n.contacts,h.destination),h.envelope,h.status,h.body]))),o}function Ft(t){let{i18n:e,state:n,client:i}=t,s=n.connectivityPaused,o=s?e.t("pause-status-paused",{reason:n.connectivityReason}):e.t("pause-status-online"),r=a("input",{id:"pause-reason",type:"text",ariaLabel:e.t("pause-reason-label")});r.setAttribute("placeholder",e.t("pause-reason-placeholder")),r.value=s?n.connectivityReason:"";let c=a("button",{type:"button",id:s?"pause-resume-button":"pause-button",ariaLabel:s?e.t("pause-resume-action"):e.t("pause-action"),data:{focusKey:"pause-toggle"}},[s?e.t("pause-resume-action"):e.t("pause-action")]);c.addEventListener("click",()=>{P(t,async()=>{if(s){let g=await i.setConnectivityPaused(!1,"",M("pause-resume"));n.connectivityPaused=g.paused,g.paused||(n.connectivityReason=""),t.setNotice(e.t("pause-notice-resumed"));return}let l=r.value.trim();if(l.length===0)throw new Error(e.t("pause-reason-required"));if(l.length>160)throw new Error(e.t("pause-reason-required"));let p=await i.setConnectivityPaused(!0,l,M("pause"));n.connectivityPaused=p.paused,n.connectivityReason=p.paused?l:"",t.setNotice(e.t("pause-notice-paused"))})});let d=[a("p",{class:"intro"},[e.t("pause-intro")]),a("p",{class:"explainer",id:"pause-status"},[o])];return s||d.push(a("div",{class:"form-row"},[a("label",{class:"field-label",for:"pause-reason"},[e.t("pause-reason-label")]),r])),d.push(a("div",{class:"action-row"},[c])),w(e.t("pause-title"),d,"card pause-card")}function Ht(t){let{i18n:e,state:n,client:i}=t,s=a("section",{class:"surface"});s.setAttribute("aria-labelledby","surface-heading"),s.append(U(e,"surface-heading","connect-title","connect")),s.append(a("p",{class:"intro"},[e.t("connect-description")]));let o="connect-preset",r=a("select",{id:o,name:"preset",ariaLabel:e.t("connect-preset-label"),ariaRequired:!0,data:{helpAnchor:"connect"}});for(let l of qe){let p=a("option",{value:l},[e.t(`connect-preset-${l}`)]);l===n.selectedPreset&&(p.selected=!0),r.append(p)}let c=a("p",{class:"explainer",id:"preset-explainer",ariaLive:"polite"},[e.t(`connect-protection-${n.selectedPreset}`)]);r.addEventListener("change",()=>{n.selectedPreset=r.value,n.planSource==="connect"&&Y(n,"connect"),t.rerender()}),s.append(a("div",{class:"form-row"},[a("label",{class:"field-label",for:o},[e.t("connect-preset-label")]),R(e,"connect-preset-label","connect"),r,c]));let d=a("ul",{class:"preset-list"});for(let l of qe){let p=a("button",{type:"button",class:l===n.selectedPreset?"preset-button selected":"preset-button",ariaLabel:e.t("connect-select-preset",{preset:e.t(`connect-preset-${l}`)}),data:{preset:l,helpAnchor:"connect",focusKey:`preset:${l}`}},[e.t(`connect-preset-${l}`)]);p.addEventListener("click",()=>{P(t,async()=>{if(!n.status)throw new Error(e.t("loading"));n.selectedPreset=l,n.planSource==="connect"&&Y(n,"connect"),t.rerender();let g=`[node]
preset = "${l}"
`,m=await i.planConfig(n.status.generation,g);n.selectedPreset===l&&(n.plan=m,n.plannedToml=g,n.planSource="connect",t.setNotice(e.t("network-plan-ready")))})}),d.append(a("li",{},[a("span",{class:"preset-actions"},[p,R(e,`connect-preset-${l}`,"connect")]),a("span",{class:"preset-explainer"},[e.t(`connect-protection-${l}`)])]))}if(s.append(w(e.t("connect-presets-card"),[d])),s.append(Ft(t)),s.append(Bt(t)),n.plan&&n.planSource==="connect"){let l=Tn(t,n.plan,"connect-plan-result");l.append(Dn(t,"connect")),s.append(w(e.t("network-plan-card"),[l]))}return s}function Vt(t,e){return t.t(`provenance-${e.role}`,{signer:e.signer})}function Kt(t,e,n){let i=a("article",{class:"delegation-card",ariaLabel:t.t("delegation-card-label",{requester:e.requester}),data:{delegationId:e.id}}),s=t.t(`delegation-effect-${e.effect.action}`,{resource:e.effect.resource,expires:t.dateTime(e.effect.expiresAtMs)}),o=t.relativeTime(e.effect.expiresAtMs,Date.now());i.append(a("h3",{},[t.t("granted-by",{name:e.requester,gender:e.gender})]),a("p",{class:"effect-preview"},[a("strong",{},[t.t("delegation-effect-preview")]),": ",s]),a("p",{class:"expires"},[t.t("expires-relative",{relative:o})]),a("h4",{},[t.t("delegation-provenance")]));let r=a("ol",{class:"provenance-chain"});for(let p of e.provenance)r.append(a("li",{},[Vt(t,p)]));i.append(r);let c=a("ul",{class:"scope-list"});for(let p of e.scopes)c.append(a("li",{},[p]));i.append(a("h4",{},[t.t("delegation-scopes")]),c),i.append(a("p",{class:"no-raw"},[t.t("delegation-no-raw")]));let d=a("details",{class:"developer-disclosure"},[a("summary",{},[t.t("request-developer-disclosure")]),D([[t.t("request-encoding"),e.disclosure.encoding],[t.t("request-cid"),e.disclosure.cid],[t.t("request-byte-range"),e.disclosure.byteRange]])]);i.append(d);let l=a("button",{type:"button",class:"danger-button",ariaLabel:`${t.t("delegation-revoke")} \u2014 ${e.requester}`,data:{action:"revoke",revokeFor:e.id,focusKey:`revoke:${e.id}`}},[t.t("delegation-revoke")]);return l.addEventListener("click",()=>{P(n,async()=>{if(!(await n.client.revokeDelegation(e.id,`ui-revoke-${e.id}-${Date.now()}`)).revoked)throw new Error(t.t("delegation-revoke-failed"));xn(n.state,e.id),n.setNotice(t.t("delegation-revoked-status"))})}),i.append(a("div",{class:"action-row"},[l,R(t,"delegation-revoke","delegation")])),i}function Wt(t){let{i18n:e,state:n,client:i}=t,s=[a("p",{class:"intro"},[e.t("workspace-extras-intro")])],o=a("select",{id:"share-kind",ariaLabel:e.t("share-kind-label")});o.append(a("option",{value:"file"},[e.t("share-kind-file")]),a("option",{value:"site"},[e.t("share-kind-site")]));let r=a("input",{id:"share-target",type:"text",ariaLabel:e.t("share-target-label")}),c=a("input",{id:"share-label",type:"text",ariaLabel:e.t("share-label-label")}),d=a("button",{type:"button",id:"share-create-button",ariaLabel:e.t("share-create")},[e.t("share-create")]);d.addEventListener("click",()=>{P(t,async()=>{let h=await i.mutateWorkspaceExtras({action:"share_create",kind:o.value,target:r.value.trim(),label:c.value.trim(),idempotency_key:M("share-create")});n.shareLinks=h.share_links,t.setNotice(e.t("share-created"))})});let l=[a("h3",{},[e.t("share-links-title")]),a("p",{class:"explainer"},[e.t("share-link-explainer")])];if(n.shareLinks.length===0)l.push(a("p",{class:"empty"},[e.t("share-empty")]));else{let h=a("div",{class:"share-link-list",id:"share-link-list"});n.shareLinks.forEach((u,$)=>{let _=`p2p://share/${u.id}`,k=a("button",{type:"button",id:`share-copy-${$}`,ariaLabel:e.t("share-copy")},[e.t("share-copy")]);k.addEventListener("click",()=>{P(t,async()=>{await navigator.clipboard.writeText(_),t.setNotice(e.t("share-copied"))})});let y=a("button",{type:"button",id:`share-preview-${$}`,ariaLabel:e.t("share-preview")},[e.t("share-preview")]);y.addEventListener("click",()=>{P(t,async()=>{let E=await i.readShareLink(u.id);t.setNotice(e.t("share-preview-notice",{id:E.id,size:e.richNumber(E.size_bytes),digest:E.digest_hex.slice(0,12)}))})});let L=a("button",{type:"button",class:"danger-button",id:`share-delete-${$}`,ariaLabel:`${e.t("share-delete")} ${u.id}`,data:{focusKey:`share-delete:${u.id}`}},[e.t("share-delete")]);L.addEventListener("click",()=>{P(t,async()=>{let E=await i.mutateWorkspaceExtras({action:"share_delete",id:u.id,idempotency_key:M("share-delete")});n.shareLinks=E.share_links,t.setNotice(e.t("share-deleted"))})}),h.append(a("article",{class:"share-link-card",data:{shareId:u.id}},[a("p",{},[a("strong",{},[u.label||u.target]),` \xB7 ${u.kind}`]),a("p",{class:"explainer"},[u.target]),a("code",{class:"share-link-value"},[_]),a("div",{class:"action-row"},[k,y,L])]))}),l.push(h)}l.push(a("div",{class:"form-row"},[a("label",{class:"field-label",for:"share-kind"},[e.t("share-kind-label")]),o]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"share-target"},[e.t("share-target-label")]),r]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"share-label"},[e.t("share-label-label")]),c]),a("div",{class:"action-row"},[d])),s.push(a("section",{class:"workspace-share-section"},l));let p=a("input",{id:"sync-name",type:"text",ariaLabel:e.t("sync-name-label")}),g=a("input",{id:"sync-path",type:"text",ariaLabel:e.t("sync-path-label")}),m=a("select",{id:"sync-policy",ariaLabel:e.t("sync-policy-label")});m.append(a("option",{value:"prompt"},[e.t("sync-policy-prompt")]),a("option",{value:"prefer-local"},[e.t("sync-policy-prefer-local")]),a("option",{value:"prefer-remote"},[e.t("sync-policy-prefer-remote")]));let v=a("button",{type:"button",id:"sync-add-button",ariaLabel:e.t("sync-add")},[e.t("sync-add")]);v.addEventListener("click",()=>{P(t,async()=>{let h=await i.mutateWorkspaceExtras({action:"sync_add",name:p.value.trim(),target:g.value.trim(),conflict_policy:m.value,idempotency_key:M("sync-add")});n.syncFolders=h.sync_folders,n.syncConflicts=h.sync_conflicts,t.setNotice(e.t("sync-created"))})});let b=[a("h3",{},[e.t("sync-folders-title")])];if(n.syncFolders.length===0)b.push(a("p",{class:"empty"},[e.t("sync-empty")]));else{let h=a("div",{class:"sync-folder-list",id:"sync-folder-list"});n.syncFolders.forEach((u,$)=>{let _=`p2p://sync?folder=${u.id}&invite=${u.invite_code}`,k=a("button",{type:"button",id:`sync-copy-invite-${$}`,ariaLabel:e.t("sync-invite-copy")},[e.t("sync-invite-copy")]);k.addEventListener("click",()=>{P(t,async()=>{await navigator.clipboard.writeText(_),t.setNotice(e.t("sync-invite-copied"))})});let y=a("button",{type:"button",id:`sync-rotate-${$}`,ariaLabel:e.t("sync-rotate")},[e.t("sync-rotate")]);y.addEventListener("click",()=>{P(t,async()=>{let E=await i.mutateWorkspaceExtras({action:"sync_rotate_invite",id:u.id,idempotency_key:M("sync-rotate")});n.syncFolders=E.sync_folders,t.setNotice(e.t("sync-invite-rotated"))})});let L=a("button",{type:"button",class:"danger-button",id:`sync-delete-${$}`,ariaLabel:`${e.t("sync-delete")} ${u.name}`,data:{focusKey:`sync-delete:${u.id}`}},[e.t("sync-delete")]);L.addEventListener("click",()=>{P(t,async()=>{let E=await i.mutateWorkspaceExtras({action:"sync_delete",id:u.id,idempotency_key:M("sync-delete")});n.syncFolders=E.sync_folders,n.syncConflicts=E.sync_conflicts,t.setNotice(e.t("sync-deleted"))})}),h.append(a("article",{class:"sync-folder-card",data:{syncFolderId:u.id}},[a("p",{},[a("strong",{},[u.name]),` \xB7 ${u.conflict_policy}`]),a("p",{class:"explainer"},[u.local_path]),a("code",{class:"sync-invite-value"},[_]),a("div",{class:"action-row"},[k,y,L])]))}),b.push(h)}b.push(a("div",{class:"form-row"},[a("label",{class:"field-label",for:"sync-name"},[e.t("sync-name-label")]),p]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"sync-path"},[e.t("sync-path-label")]),g]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"sync-policy"},[e.t("sync-policy-label")]),m]),a("div",{class:"action-row"},[v])),s.push(a("section",{class:"workspace-sync-section"},b));let S=[a("h3",{},[e.t("sync-conflicts-title")])];if(n.syncConflicts.length===0)S.push(a("p",{class:"empty"},[e.t("sync-conflicts-empty")]));else{let h=a("div",{class:"sync-conflict-list",id:"sync-conflict-list"});n.syncConflicts.forEach((u,$)=>{let _=a("article",{class:"sync-conflict-card"},[a("p",{},[a("strong",{},[u.path]),` \xB7 ${u.resolved?e.t("sync-resolved"):e.t("sync-unresolved")}`]),a("p",{class:"explainer"},[u.detail])]);if(!u.resolved){let k=a("button",{type:"button",id:`sync-resolve-${$}`,ariaLabel:e.t("sync-resolve")},[e.t("sync-resolve")]);k.addEventListener("click",()=>{P(t,async()=>{let y=await i.mutateWorkspaceExtras({action:"sync_conflict_resolve",id:u.id,resolution:e.t("sync-resolution-local"),idempotency_key:M("sync-resolve")});n.syncConflicts=y.sync_conflicts,t.setNotice(e.t("sync-conflict-resolved"))})}),_.append(a("div",{class:"action-row"},[k]))}h.append(_)}),S.push(h)}return s.push(a("section",{class:"workspace-conflicts-section"},S)),w(e.t("workspace-extras-card"),s,"card workspace-extras-card")}function Gt(t){let{i18n:e,state:n}=t,i=a("section",{class:"surface"});i.setAttribute("aria-labelledby","surface-heading"),i.append(U(e,"surface-heading","peers-title","delegation")),i.append(a("p",{class:"intro"},[e.t("peers-intro")])),i.append(Ut(t)),i.append(Wt(t)),n.status&&i.append(w(e.t("peers-summary-card"),[D([[e.t("overview-peers"),e.t("active-peers",{count:n.status.active_peers})],[e.t("overview-connection"),e.t(`connection-${ce(n)}`)]])]));let s=w(e.t("requests-title"),[]);s.append(a("p",{class:"intro"},[e.t("requests-intro")]));let o=n.delegations.length;if(s.append(a("p",{class:"delegation-count"},[e.t("delegation-count",{count:o})])),o===0)s.append(q(e,"requests-empty"));else for(let r of n.delegations)s.append(Kt(e,r,t));return n.revokedIds.length>0&&s.append(a("p",{class:"revoked-summary"},[e.t("delegation-revoked-count",{count:n.revokedIds.length})])),i.append(s),i}function qn(t,e){return e.length===0?q(t,"workloads-empty"):A(t.t("workloads-caption"),[t.t("workload-id"),t.t("workload-kind"),t.t("workload-state"),t.t("workload-cause"),t.t("workload-restarts")],e.map(n=>[n.id,n.kind,n.state,n.cause||"\u2014",t.richNumber(n.restart_count)]))}function Oe(t,e,n,i){let{i18n:s,state:o}=i,r=a("section",{class:"surface"});r.setAttribute("aria-labelledby","surface-heading"),r.append(U(s,"surface-heading",e,n));let c=Ie(o.workloads,t);if(r.append(w(s.t(e),[qn(s,c)])),t==="site"){let d=Me(o,"sites.aliases");d&&r.append(w(s.t("sites-config-card"),[In(s,"sites.aliases",d)]))}if(t==="media"){let d=o.events.filter(l=>l.media);if(d.length>0){let l=d.map(p=>[p.media?.session_id??"",p.media?.kind??"",p.media?.state??"",p.media?.bitrate_bps?s.richNumber(p.media.bitrate_bps):"\u2014"]);r.append(w(s.t("media-sessions-card"),[A(s.t("media-sessions-caption"),[s.t("media-session"),s.t("media-kind"),s.t("media-state"),s.t("media-bitrate")],l)]))}}return r}function Jt(t){let{i18n:e,state:n}=t,i=a("section",{class:"surface"});i.setAttribute("aria-labelledby","surface-heading"),i.append(U(e,"surface-heading","plugins-title","workloads")),i.append(w(e.t("plugins-title"),[qn(e,Ie(n.workloads,"plugin"))]));let o=n.events.filter(u=>u.plugin).map(u=>[u.plugin?.plugin_id??"",u.plugin?.status??"",u.plugin?.fuel_used===void 0?e.t("plugin-accounting-unavailable"):e.t("plugin-fuel",{fuel:e.richNumber(u.plugin.fuel_used)}),u.plugin?.memory_bytes===void 0?e.t("plugin-accounting-unavailable"):e.bytes(u.plugin.memory_bytes),u.plugin?.disk_bytes===void 0?e.t("plugin-accounting-unavailable"):e.bytes(u.plugin.disk_bytes)]),r=w(e.t("plugins-accounting-card"),[a("p",{class:"intro"},[e.t("plugins-accounting-intro")]),o.length===0?q(e,"plugin-accounting-unavailable"):A(e.t("plugins-accounting-caption"),[e.t("workload-id"),e.t("workload-state"),e.t("plugin-fuel-header"),e.t("plugin-memory"),e.t("plugin-disk")],o)]);i.append(r);let c=(n.explain?.entries??[]).filter(u=>u.key.startsWith("plugins.")),d=c.find(u=>u.key==="plugins.enabled")?.value,l=d==="true"?e.t("plugins-permissions-enabled"):d==="false"?e.t("plugins-permissions-disabled"):e.t("plugins-permissions-unreported"),p=[a("p",{class:"intro"},[e.t("plugins-permissions-intro")]),a("p",{class:"explainer"},[e.t("plugins-install-guidance")]),D([[e.t("plugins-permissions-status"),l]]),a("p",{class:"explainer"},[e.t("plugins-permissions-worlds")]),a("h3",{},[e.t("plugins-permissions-limits")]),c.length===0?a("p",{class:"empty"},[e.t("plugins-permissions-unreported")]):A(e.t("plugins-permissions-limits"),[e.t("settings-key"),e.t("settings-value"),e.t("settings-provenance")],c.map(u=>[u.key,u.value,u.layers.join(" \u2192 ")])),a("div",{class:"action-row"},[Z(e,"settings","plugins-permissions-open-settings")])];i.append(w(e.t("plugins-permissions-card"),p,"card plugins-permissions-card"));let g=n.installedPlugins.map(u=>[u.plugin_id,u.status]),m=a("input",{id:"plugin-manifest-path",type:"text",ariaLabel:e.t("plugins-install-path-manifest")}),v=a("input",{id:"plugin-wasm-path",type:"text",ariaLabel:e.t("plugins-install-path-wasm")}),b=a("textarea",{id:"plugin-token-chain",ariaLabel:e.t("plugins-install-token-chain")});b.rows=4;let S=a("input",{id:"plugin-install-confirm",type:"checkbox",ariaLabel:e.t("plugins-install-confirm")}),h=a("button",{type:"button",id:"plugin-install-button",class:"danger-button",ariaLabel:e.t("plugins-install-button"),disabled:!0},[e.t("plugins-install-button")]);return S.addEventListener("change",()=>{h.disabled=!S.checked}),h.addEventListener("click",()=>{P(t,async()=>{let u=m.value.trim(),$=v.value.trim(),_=b.value.split(`
`).map(L=>L.trim()).filter(L=>L.length>0);if(!u||!$||_.length===0||!S.checked)throw new Error(e.t("plugins-install-required"));let k=await t.client.installPlugin(u,$,_,M("plugin-install")),y=await t.client.getWorkspace();n.installedPlugins=y.installed_plugins,t.setNotice(e.t("plugins-installed-notice",{id:k.plugin_id}))})}),i.append(w(e.t("plugins-installed-title"),[g.length===0?a("p",{class:"empty"},[e.t("plugins-installed-empty")]):A(e.t("plugins-installed-title"),[e.t("plugins-installed-id"),e.t("plugins-installed-status")],g),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"plugin-manifest-path"},[e.t("plugins-install-path-manifest")]),m]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"plugin-wasm-path"},[e.t("plugins-install-path-wasm")]),v]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"plugin-token-chain"},[e.t("plugins-install-token-chain")]),b]),a("div",{class:"form-row"},[S,a("label",{class:"field-label",for:"plugin-install-confirm"},[e.t("plugins-install-confirm")])]),a("div",{class:"action-row"},[h])],"card plugins-install-card")),i}function In(t,e,n){let i=a("div",{class:"provenance-entry"});return i.append(D([[t.t("settings-key"),e],[t.t("settings-value"),n.value],[t.t("settings-provenance"),n.layers.join(" \u2192 ")]])),i}function Qt(t){let{i18n:e,state:n,client:i}=t,s=n.dnsStatus,o=s?.stub_enabled===!0,r=a("textarea",{id:"dns-blocklist",ariaLabel:e.t("dns-blocklist-label")});r.rows=5,r.value=n.dnsBlocklistText,r.addEventListener("input",()=>{n.dnsBlocklistText=r.value,n.dnsDraftDirty=!0});let c=a("textarea",{id:"dns-allowlist",ariaLabel:e.t("dns-allowlist-label")});c.rows=4,c.value=n.dnsAllowlistText,c.addEventListener("input",()=>{n.dnsAllowlistText=c.value,n.dnsDraftDirty=!0});let d=a("button",{type:"button",id:"dns-update-button",ariaLabel:e.t("dns-update")},[e.t("dns-update")]);d.addEventListener("click",()=>{P(t,async()=>{let p=await i.updateDnsBlocklist(n.dnsBlocklistText,n.dnsAllowlistText,M("dns-update"));n.dnsBlocklistText=p.blocklist_text,n.dnsAllowlistText=p.allowlist_text,n.dnsStatus=p.status,n.dnsDraftDirty=!1,t.setNotice(e.t("dns-updated"))})});let l=s?[o?e.t("dns-enabled"):e.t("dns-disabled"),`${e.t("dns-listen")}: ${s.listen||e.t("dns-stub-none")}`,`${e.t("dns-upstream")}: ${s.upstream||e.t("dns-stub-none")}`,`${e.t("dns-queries")}: ${e.richNumber(s.queries)}`,`${e.t("dns-blocked")}: ${e.richNumber(s.blocked)}`,`${e.t("dns-forwarded")}: ${e.richNumber(s.forwarded)}`,`${e.t("dns-errors")}: ${e.richNumber(s.errors)}`,`${e.t("dns-entries")}: ${e.richNumber(s.blocked_entries)} / ${e.richNumber(s.allowed_entries)}`].join(" \xB7 "):e.t("dns-stub-none");return w(e.t("dns-card"),[a("p",{class:"intro"},[e.t("dns-intro")]),a("p",{class:"explainer",id:"dns-status"},[l]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"dns-blocklist"},[e.t("dns-blocklist-label")]),r]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"dns-allowlist"},[e.t("dns-allowlist-label")]),c]),a("div",{class:"action-row"},[d])],"card dns-card")}function Xt(t){let{i18n:e,state:n,client:i}=t,s=a("section",{class:"surface"});s.setAttribute("aria-labelledby","surface-heading"),s.append(U(e,"surface-heading","network-title","network"));let r=(n.explain?.entries??[]).filter(u=>u.key.startsWith("network.")||u.key.startsWith("routing.")||u.key.startsWith("resolver.")||u.key.startsWith("vpn.")||u.key.startsWith("contribution.")),c=w(e.t("network-config-card"),[r.length===0?q(e,"loading"):A(e.t("network-config-caption"),[e.t("settings-key"),e.t("settings-value"),e.t("settings-provenance")],r.map(u=>[u.key,u.value,u.layers.join(" \u2192 ")]))]);s.append(c),s.append(Qt(t));let d="network-kill-switch",l=a("input",{id:d,type:"checkbox",name:"kill_switch",ariaLabel:e.t("network-kill-switch"),data:{helpAnchor:"network"}});l.checked=n.killSwitch,l.addEventListener("change",()=>{n.killSwitch=l.checked,n.draftToml=ae(n.draftToml,n.killSwitch),n.settingsDraft["vpn.kill_switch"]=l.checked?"true":"false",Y(n,"network"),t.setNotice(l.checked?e.t("network-kill-switch-on"):e.t("network-kill-switch-off")),t.rerender()}),s.append(w(e.t("network-kill-switch-card"),[a("div",{class:"form-row"},[l,a("label",{class:"field-label",for:d},[e.t("network-kill-switch")]),R(e,"network-kill-switch","network")]),a("p",{class:"explainer"},[e.t("network-kill-switch-explainer")])])),s.append(jt(t));let p="network-emergency-confirm",g=a("input",{id:p,type:"checkbox",name:"confirm_emergency_stop",ariaLabel:e.t("network-emergency-confirm")}),m=a("button",{type:"button",id:"network-emergency-stop",class:"danger-button",ariaLabel:e.t("network-emergency-stop"),disabled:!0},[e.t("network-emergency-stop")]);g.addEventListener("change",()=>{m.disabled=!g.checked}),m.addEventListener("click",()=>{P(t,async()=>{if(!g.checked)throw new Error(e.t("confirm-required"));let u=await t.client.emergencyStop(e.t("emergency-stop-reason"),`ui-emergency-${Date.now()}`);t.setNotice(u.completed?e.t("network-emergency-complete"):e.t("network-emergency-incomplete"))})}),s.append(w(e.t("network-emergency-card"),[a("div",{class:"form-row"},[g,a("label",{class:"field-label",for:p},[e.t("network-emergency-confirm")])]),a("div",{class:"action-row"},[m])]));let v="network-draft-toml",b=a("textarea",{id:v,name:"desired_toml",ariaLabel:e.t("network-plan-diff"),ariaRequired:!0,data:{helpAnchor:"network"}});b.rows=10,b.value=n.draftToml,b.addEventListener("input",()=>{n.draftToml=b.value,n.planSource==="network"&&(Y(n,"network"),document.getElementById("network-plan-result")?.remove())});let S=a("button",{type:"button",id:"network-plan-button",ariaLabel:e.t("network-plan-button"),data:{helpAnchor:"network"}},[e.t("network-plan-button")]);S.addEventListener("click",()=>{P(t,async()=>{if(!n.status)throw new Error(e.t("loading"));let u=n.draftToml,$=await i.planConfig(n.status.generation,u);if(n.draftToml!==u)throw new Error(e.t("plan-stale"));n.plan=$,n.plannedToml=u,n.planSource="network",t.setNotice(e.t("network-plan-ready"))})});let h=w(e.t("network-plan-card"),[a("label",{class:"field-label",for:v},[e.t("network-plan-diff")]),R(e,"network-plan-diff","network"),b,a("div",{class:"action-row"},[S,R(e,"network-plan-button","network")])]);if(n.plan&&n.planSource==="network"){let u=Tn(t,n.plan,"network-plan-result");u.append(Dn(t,"network")),h.append(u)}return s.append(h),n.lastOperation&&s.append(w(e.t("operation-latest-card"),[D([[e.t("operation-id"),n.lastOperation.operation_id],[e.t("operation-kind"),n.lastOperation.kind],[e.t("operation-state"),n.lastOperation.state],[e.t("operation-progress"),e.percent(n.lastOperation.progress_permille)]])])),s}function Zt(t){let{i18n:e,state:n}=t,i=a("section",{class:"surface"});if(i.setAttribute("aria-labelledby","surface-heading"),i.append(U(e,"surface-heading","policy-title","policy")),i.append(a("p",{class:"intro"},[e.t("policy-intro")])),n.status){i.append(w(e.t("policy-suite-card"),[D([[e.t("crypto-suite-id"),e.richNumber(n.status.suite_id)],[e.t("crypto-suite-state"),n.status.suite_state]])]));let o=w(e.t("policy-provenance"),[]);if(n.status.policy_provenance.length===0)o.append(q(e));else for(let r of n.status.policy_provenance)o.append(In(e,r.key,r));i.append(o)}else i.append(q(e,"loading"));let s=n.explain?.entries.filter(o=>o.key.startsWith("policy."))??[];return s.length>0&&i.append(w(e.t("policy-config-card"),[A(e.t("policy-config-caption"),[e.t("settings-key"),e.t("settings-value"),e.t("settings-provenance")],s.map(o=>[o.key,o.value,o.layers.join(" \u2192 ")]))])),i}function Yt(t){let{i18n:e,state:n}=t,i=a("section",{class:"surface"});i.setAttribute("aria-labelledby","surface-heading"),i.append(U(e,"surface-heading","resilience-title","resilience")),i.append(a("p",{class:"intro"},[e.t("resilience-intro")]));let o=(n.explain?.entries??[]).filter(d=>d.key.startsWith("resilience.")||d.key.startsWith("contact.")||d.key.startsWith("store_forward."));i.append(w(e.t("resilience-config-card"),[o.length===0?q(e,"loading"):A(e.t("resilience-config-caption"),[e.t("settings-key"),e.t("settings-value"),e.t("settings-provenance")],o.map(d=>[d.key,d.value,d.layers.join(" \u2192 ")]))]));let r=n.events.filter(d=>d.transfer),c=r.length>0?A(e.t("resilience-delivery-caption"),[e.t("transfer-id"),e.t("transfer-state"),e.t("transfer-progress"),e.t("resilience-eta")],r.map(d=>{let l=d.transfer;return[l?.transfer_id??"",l?.state??"",e.t("network-airtime-ms",{value:e.richNumber(l?.time_to_complete_ms??0)}),e.relativeTime(d.timestamp_ms+(l?.time_to_complete_ms??0),Date.now())]})):q(e,"resilience-no-estimates");return i.append(w(e.t("resilience-estimates-card"),[c])),n.status&&i.append(w(e.t("resilience-contact-card"),[D([[e.t("resilience-contact-window"),n.status.contact_window_active?e.t("contact-window-active"):e.t("contact-window-closed")],[e.t("overview-airtime"),e.percent(n.status.airtime_utilization_permille)]])])),i}function ei(t){let{i18n:e,state:n,client:i}=t,s=a("section",{class:"surface"});s.setAttribute("aria-labelledby","surface-heading"),s.append(U(e,"surface-heading","diagnostics-title","diagnostics")),s.append(a("p",{class:"intro"},[e.t("diagnostics-intro")])),s.append(ti(t)),s.append(ni(t)),s.append(si(t)),s.append(ai(t)),s.append(ii(t)),s.append(oi(t)),s.append(ri(t)),s.append(ci(t)),s.append(li(t)),s.append(di(t));let o=n.logs.length===0?q(e):A(e.t("diagnostics-qlog-caption"),[e.t("diagnostics-sequence"),e.t("diagnostics-time"),e.t("diagnostics-level"),e.t("diagnostics-message")],n.logs.map(v=>[e.richNumber(v.sequence),e.dateTime(v.timestamp_ms),v.level,v.message]));s.append(w(e.t("diagnostics-qlog"),[o]));let r=[];n.status&&(r.push([e.t("overview-queue"),e.richNumber(n.status.queue_depth),e.t("overview-queue")]),r.push([e.t("diagnostics-airtime"),e.percent(n.status.airtime_utilization_permille),e.t("diagnostics-duty-cycle")]));for(let v of n.explain?.entries??[])(v.key.startsWith("resilience.")||v.key.startsWith("store_forward.")||v.key.startsWith("airtime."))&&r.push([v.key,v.value,v.layers.join(" \u2192 ")]);s.append(w(e.t("diagnostics-link-budget"),[r.length===0?q(e,"loading"):A(e.t("diagnostics-link-budget-caption"),[e.t("settings-key"),e.t("settings-value"),e.t("settings-provenance")],r)]));let c=a("button",{type:"button",id:"leak-test-button",ariaLabel:e.t("diagnostics-run-leak-test"),data:{helpAnchor:"diagnostics"}},[e.t("diagnostics-run-leak-test")]);c.addEventListener("click",()=>{P(t,async()=>{let v=await t.client.leakTest();n.leakTest=v.passed?"clean":"leaking",n.leakDetail=v.checks.map(b=>`${b.name}: ${b.detail}`).join("; "),t.setNotice(v.passed?e.t("diagnostics-leak-clean"):e.t("diagnostics-leak-leaking"))})}),s.append(w(e.t("diagnostics-leak-test"),[a("p",{},[n.leakTest==="clean"?e.t("diagnostics-leak-clean"):n.leakTest==="leaking"?e.t("diagnostics-leak-leaking"):e.t("diagnostics-leak-not-run")]),n.leakDetail?a("p",{class:"leak-detail"},[n.leakDetail]):null,a("div",{class:"action-row"},[c,R(e,"diagnostics-run-leak-test","diagnostics")])])),s.append(pi(t));let d=a("button",{type:"button",id:"doctor-inspect",ariaLabel:e.t("diagnostics-doctor-inspect"),data:{helpAnchor:"diagnostics"}},[e.t("diagnostics-doctor-inspect")]);d.addEventListener("click",()=>{P(t,async()=>{n.doctor=await i.doctor(!1),t.setNotice(e.t("diagnostics-doctor-ready"))})});let l="doctor-repair-confirm",p=a("input",{id:l,type:"checkbox",name:"confirm_repair",ariaLabel:e.t("diagnostics-confirm-repair")}),g=a("button",{type:"button",id:"doctor-repair",class:"danger-button",ariaLabel:e.t("diagnostics-doctor-repair"),disabled:!0,data:{helpAnchor:"diagnostics"}},[e.t("diagnostics-doctor-repair")]);p.addEventListener("change",()=>{g.disabled=!p.checked}),g.addEventListener("click",()=>{P(t,async()=>{if(!p.checked)throw new Error(e.t("confirm-required"));n.doctor=await i.doctor(!0),t.setNotice(e.t("diagnostics-doctor-ready"))})});let m=n.doctor?D([[e.t("diagnostics-healthy"),n.doctor.healthy?e.t("yes"):e.t("no")],[e.t("diagnostics-restored"),n.doctor.restored_from_journal?e.t("yes"):e.t("no")],[e.t("diagnostics-restored-generation"),e.richNumber(n.doctor.restored_generation)],[e.t("diagnostics-orphan-routes"),n.doctor.orphan_routes_removed.join(", ")||"\u2014"]]):a("p",{},[e.t("diagnostics-doctor-not-run")]);return s.append(w(e.t("diagnostics-doctor"),[m,a("div",{class:"action-row"},[d,R(e,"diagnostics-doctor-inspect","diagnostics")]),a("div",{class:"form-row"},[p,a("label",{class:"field-label",for:l},[e.t("diagnostics-confirm-repair")])]),a("div",{class:"action-row"},[g,R(e,"diagnostics-doctor-repair","diagnostics")])])),s.append(ui(t)),s}function ni(t){let{i18n:e,state:n}=t,i=n.diagnostics,s=[];if(!i)s.push(q(e,"loading"));else{let o=i.subsystems.find(c=>c.name==="radio");o?s.push(D([[e.t("settings-key"),o.status],[e.t("settings-value"),o.detail]])):s.push(q(e));let r=(n.explain?.entries??[]).filter(c=>c.key.startsWith("radio."));r.length>0&&s.push(A(e.t("radio-card-caption"),[e.t("settings-key"),e.t("settings-value"),e.t("settings-provenance")],r.map(c=>[c.key,c.value,c.layers.join(" \u2192 ")])))}return w(e.t("radio-card"),s)}function ti(t){let{i18n:e,state:n}=t,i=n.diagnostics,s=[];if(!i)s.push(q(e,"loading"));else{if(i.service){let o=i.service;s.push(a("h3",{},[e.t("diagnostics-service")]),D([[e.t("settings-key"),`${o.name} ${o.version}`],[e.t("overview-role"),o.role],[e.t("diagnostics-process"),`${e.richNumber(o.pid)} \xB7 ${o.target}`],[e.t("diagnostics-state-dir"),o.state_dir||"\u2014"],[e.t("overview-generation"),e.richNumber(i.config_generation)],[e.t("diagnostics-workloads-count"),e.richNumber(i.workload_count)],[e.t("diagnostics-subscribers"),e.richNumber(i.subscriber_count)],[e.t("diagnostics-telemetry"),o.telemetry_mode],[e.t("diagnostics-qlog-counters"),`${e.richNumber(i.qlog_retained_records)} / ${e.bytes(i.qlog_retained_bytes)} \xB7 anomalies ${e.richNumber(i.qlog_anomaly_records)}`]]))}if(i.update){let o=i.update;s.push(a("h3",{},[e.t("diagnostics-update")]),D([[e.t("diagnostics-update-channel"),o.allowed_channel||"\u2014"],[e.t("diagnostics-update-slot"),o.active_slot||"\u2014"],[e.t("diagnostics-update-release-id"),o.active_release_id||"\u2014"],[e.t("diagnostics-update-stored-counter"),e.richNumber(o.stored_counter)],[e.t("diagnostics-update-source"),o.source_configured?e.t("yes"):e.t("no")]]))}s.push(a("h3",{},[e.t("diagnostics-subsystems")]),i.subsystems.length===0?q(e,"diagnostics-none"):A(e.t("diagnostics-subsystems"),[e.t("diagnostics-subsystem"),e.t("diagnostics-status"),e.t("diagnostics-detail")],i.subsystems.map(o=>[o.name,o.status,o.detail])))}return w(e.t("diagnostics-system"),s)}function ii(t){let{i18n:e,state:n}=t,i=n.diagnostics?.fast_path_sessions??[];return i.length===0?w(e.t("diagnostics-fastpath-sessions"),[q(e,"diagnostics-none")]):w(e.t("diagnostics-fastpath-sessions"),[A(e.t("diagnostics-fastpath-caption"),[e.t("diagnostics-fastpath-session"),e.t("diagnostics-fastpath-path"),e.t("diagnostics-fastpath-remote"),e.t("diagnostics-fastpath-tun"),e.t("diagnostics-fastpath-datagrams")],i.map(s=>[s.session_id,s.path,s.remote,s.tun_attached?`${e.t("yes")} (${s.tun_mtu})`:e.t("no"),`${s.datagrams_to_quic}/${s.datagrams_from_quic}`]))])}function si(t){let{i18n:e,state:n}=t,i=n.diagnostics?.mesh_paths??[];return i.length===0?w(e.t("diagnostics-mesh-paths"),[q(e,"diagnostics-none")]):w(e.t("diagnostics-mesh-paths"),[A(e.t("diagnostics-mesh-paths-caption"),[e.t("diagnostics-mesh-destination"),e.t("diagnostics-mesh-next-hop"),e.t("diagnostics-mesh-interface"),e.t("diagnostics-mesh-hops"),e.t("diagnostics-mesh-expires")],i.map(s=>[s.destination,s.next_hop,String(s.interface_id),String(s.hops),String(s.expires_at_ms)]))])}function ai(t){let{i18n:e,state:n}=t,i=n.diagnostics?.resource_transfers??[];return i.length===0?w(e.t("diagnostics-resource-transfers"),[q(e,"diagnostics-none")]):w(e.t("diagnostics-resource-transfers"),[A(e.t("diagnostics-resource-transfers-caption"),[e.t("diagnostics-resource-id"),e.t("diagnostics-resource-direction"),e.t("diagnostics-resource-state"),e.t("diagnostics-resource-progress"),e.t("diagnostics-resource-bytes")],i.map(s=>[s.resource_id,s.direction,s.state,`${s.chunks_received}/${s.chunks_total}`,`${s.bytes_received}/${s.total_bytes}`]))])}function oi(t){let{i18n:e,state:n,client:i}=t,s=n.diagnostics?.telemetry_consent,o={privateExport:s?.private_export??!1,publicPublish:s?.public_publish??!1,publicFields:(s?.public_fields??[]).join(","),expiresAtMs:String(s?.expires_at_ms??0),authorizationExpiresAtMs:String(s?.expires_at_ms??0),ownerStepUp:!1},r=n.telemetryDraft??o,c=_=>{n.telemetryDraft={...n.telemetryDraft??r,..._}},d="telemetry-private-export",l=a("input",{id:d,type:"checkbox",name:"telemetry_private_export",ariaLabel:e.t("diagnostics-telemetry-enable-private")});l.checked=r.privateExport,l.addEventListener("change",()=>{c({privateExport:l.checked})});let p="telemetry-public-publish",g=a("input",{id:p,type:"checkbox",name:"telemetry_public_publish",ariaLabel:e.t("diagnostics-telemetry-enable-public")});g.checked=r.publicPublish,g.addEventListener("change",()=>{c({publicPublish:g.checked})});let m=a("input",{id:"telemetry-public-fields",type:"text",name:"telemetry_public_fields",ariaLabel:e.t("diagnostics-telemetry-fields-input")});m.value=r.publicFields,m.addEventListener("input",()=>{c({publicFields:m.value})});let v=a("input",{id:"telemetry-expires-at",type:"number",name:"telemetry_expires_at_ms",ariaLabel:e.t("diagnostics-telemetry-expires-at")});v.value=r.expiresAtMs,v.addEventListener("input",()=>{c({expiresAtMs:v.value})});let b=a("input",{id:"telemetry-authorization-expires-at",type:"number",name:"telemetry_authorization_expires_at_ms",ariaLabel:e.t("diagnostics-telemetry-authorization-expires")});b.value=r.authorizationExpiresAtMs,b.addEventListener("input",()=>{c({authorizationExpiresAtMs:b.value})});let S="telemetry-owner-step-up",h=a("input",{id:S,type:"checkbox",name:"telemetry_owner_step_up",ariaLabel:e.t("diagnostics-telemetry-step-up")});h.checked=r.ownerStepUp;let u=a("button",{type:"button",id:"telemetry-consent-grant",ariaLabel:e.t("diagnostics-telemetry-grant"),disabled:!r.ownerStepUp},[e.t("diagnostics-telemetry-grant")]);h.addEventListener("change",()=>{c({ownerStepUp:h.checked}),u.disabled=!h.checked});let $=a("button",{type:"button",id:"telemetry-consent-revoke",class:"danger-button",ariaLabel:e.t("diagnostics-telemetry-revoke")},[e.t("diagnostics-telemetry-revoke")]);return u.addEventListener("click",()=>{P(t,async()=>{let _=n.telemetryDraft??r;if(!_.ownerStepUp)throw new Error(e.t("diagnostics-telemetry-step-up-required"));let k=Number.parseInt(_.expiresAtMs,10),y=Number.parseInt(_.authorizationExpiresAtMs,10);if(!Number.isFinite(k)||!Number.isFinite(y))throw new Error(e.t("diagnostics-telemetry-expires-at"));let L=_.publicFields.split(",").map(C=>C.trim()).filter(C=>C.length>0),E=await i.grantTelemetryConsent(_.privateExport,_.publicPublish,L,k,_.ownerStepUp,y);n.diagnostics=n.diagnostics?{...n.diagnostics,telemetry_consent:E}:n.diagnostics,n.telemetryDraft={..._,ownerStepUp:!1},t.setNotice(e.t("diagnostics-telemetry-granted"))})}),$.addEventListener("click",()=>{P(t,async()=>{let _=await i.revokeTelemetryConsent();n.diagnostics=n.diagnostics?{...n.diagnostics,telemetry_consent:_}:n.diagnostics,n.telemetryDraft&&(n.telemetryDraft={...n.telemetryDraft,ownerStepUp:!1}),t.setNotice(e.t("diagnostics-telemetry-revoked"))})}),w(e.t("diagnostics-telemetry-consent"),[D([[e.t("diagnostics-telemetry-active"),s?.active?e.t("yes"):e.t("no")],[e.t("diagnostics-telemetry-private"),s?.private_export?e.t("yes"):e.t("no")],[e.t("diagnostics-telemetry-public"),s?.public_publish?e.t("yes"):e.t("no")],[e.t("diagnostics-telemetry-fields"),s?.public_fields.join(", ")||"\u2014"],[e.t("diagnostics-telemetry-expires"),String(s?.expires_at_ms??0)],[e.t("diagnostics-telemetry-digest"),s?.digest_hex||"\u2014"]]),a("h3",{},[e.t("diagnostics-telemetry-grant")]),a("div",{class:"form-row"},[a("div",{class:"form-row"},[l,a("label",{class:"field-label",for:d},[e.t("diagnostics-telemetry-enable-private")])]),a("div",{class:"form-row"},[g,a("label",{class:"field-label",for:p},[e.t("diagnostics-telemetry-enable-public")])])]),a("div",{class:"form-row"},[m,v,b]),a("div",{class:"form-row"},[h,a("label",{class:"field-label",for:S},[e.t("diagnostics-telemetry-step-up")]),u,$])])}function ri(t){let{i18n:e,state:n}=t,i=n.diagnostics?.telemetry_ingest;return i?w(e.t("diagnostics-telemetry-ingest"),[D([[e.t("diagnostics-telemetry-ingest-running"),i.running?e.t("yes"):e.t("no")],[e.t("diagnostics-telemetry-ingest-listen"),i.listen],[e.t("diagnostics-telemetry-ingest-window"),String(i.window_ms)],[e.t("diagnostics-telemetry-ingest-threshold"),String(i.threshold)],[e.t("diagnostics-telemetry-ingest-requests"),String(i.requests)],[e.t("diagnostics-telemetry-ingest-accepted"),String(i.accepted)],[e.t("diagnostics-telemetry-ingest-rejected"),String(i.rejected)]])]):w(e.t("diagnostics-telemetry-ingest"),[q(e,"diagnostics-none")])}function ci(t){let{i18n:e,state:n,client:i}=t,s=n.diagnostics?.support_inbox;if(!s)return w(e.t("diagnostics-support-inbox"),[q(e,"diagnostics-none")]);let o={inviteRecipient:"",inviteCode:"123456",inviteTtlHours:"24",inviteMessageHex:"",readerId:"",readerScopes:"list,read",readerTtlHours:"24",bundleId:""},r=n.supportInboxDraft??o,c=y=>{n.supportInboxDraft={...n.supportInboxDraft??r,...y}},d=a("input",{id:"support-invite-recipient",type:"text",name:"support_invite_recipient",ariaLabel:e.t("diagnostics-support-recipient")});d.value=r.inviteRecipient,d.addEventListener("input",()=>{c({inviteRecipient:d.value})});let l=a("input",{id:"support-invite-code",type:"number",name:"support_invite_code",ariaLabel:e.t("diagnostics-support-code")});l.value=r.inviteCode,l.addEventListener("input",()=>{c({inviteCode:l.value})});let p=a("input",{id:"support-invite-ttl",type:"number",name:"support_invite_ttl_hours",ariaLabel:e.t("diagnostics-support-ttl-hours")});p.value=r.inviteTtlHours,p.addEventListener("input",()=>{c({inviteTtlHours:p.value})});let g=a("button",{type:"button",id:"support-invite-create",ariaLabel:e.t("diagnostics-support-invite-create")},[e.t("diagnostics-support-invite-create")]);g.addEventListener("click",()=>{P(t,async()=>{let y=n.supportInboxDraft??r,L=y.inviteRecipient.trim();if(!L)throw new Error(e.t("diagnostics-support-recipient"));let E=Number.parseInt(y.inviteCode,10)||0,C=Math.max(1,Number.parseInt(y.inviteTtlHours,10)||1),f=await i.createSupportInvite(L,E,C*3600);f.inbox&&(n.diagnostics=n.diagnostics?{...n.diagnostics,support_inbox:f.inbox}:n.diagnostics),c({inviteMessageHex:f.invite_message_hex??""}),t.setNotice(`${e.t("diagnostics-support-invite-created")}: ${f.id}`)})});let m=a("input",{id:"support-reader-id",type:"text",name:"support_reader_id",ariaLabel:e.t("diagnostics-support-reader-id")});m.value=r.readerId,m.addEventListener("input",()=>{c({readerId:m.value})});let v=a("input",{id:"support-reader-scopes",type:"text",name:"support_reader_scopes",ariaLabel:e.t("diagnostics-support-reader-scopes")});v.value=r.readerScopes,v.addEventListener("input",()=>{c({readerScopes:v.value})});let b=a("input",{id:"support-reader-ttl",type:"number",name:"support_reader_ttl_hours",ariaLabel:e.t("diagnostics-support-ttl-hours")});b.value=r.readerTtlHours,b.addEventListener("input",()=>{c({readerTtlHours:b.value})});let S=a("button",{type:"button",id:"support-reader-authorize",ariaLabel:e.t("diagnostics-support-reader-authorize")},[e.t("diagnostics-support-reader-authorize")]),h=a("button",{type:"button",id:"support-reader-revoke",class:"danger-button",ariaLabel:e.t("diagnostics-support-reader-revoke")},[e.t("diagnostics-support-reader-revoke")]);S.addEventListener("click",()=>{P(t,async()=>{let y=n.supportInboxDraft??r,L=y.readerId.trim();if(!L)throw new Error(e.t("diagnostics-support-reader-id"));let E=y.readerScopes.split(",").map(x=>x.trim()).filter(x=>x.length>0),C=Math.max(1,Number.parseInt(y.readerTtlHours,10)||1),f=await i.authorizeSupportReader(L,E,C*3600);f.inbox&&(n.diagnostics=n.diagnostics?{...n.diagnostics,support_inbox:f.inbox}:n.diagnostics),t.setNotice(`${e.t("diagnostics-support-reader-authorized")}: ${f.id}`)})}),h.addEventListener("click",()=>{P(t,async()=>{let L=(n.supportInboxDraft??r).readerId.trim();if(!L)throw new Error(e.t("diagnostics-support-reader-id"));let E=await i.revokeSupportReader(L);E.inbox&&(n.diagnostics=n.diagnostics?{...n.diagnostics,support_inbox:E.inbox}:n.diagnostics),t.setNotice(`${e.t("diagnostics-support-reader-revoked")}: ${E.id}`)})});let u=a("input",{id:"support-bundle-id",type:"text",name:"support_bundle_id",ariaLabel:e.t("diagnostics-support-bundle-id")});u.value=r.bundleId,u.addEventListener("input",()=>{c({bundleId:u.value})});let $=a("button",{type:"button",id:"support-bundle-list",ariaLabel:e.t("diagnostics-support-bundle-list")},[e.t("diagnostics-support-bundle-list")]),_=a("button",{type:"button",id:"support-bundle-read",ariaLabel:e.t("diagnostics-support-bundle-read")},[e.t("diagnostics-support-bundle-read")]);$.addEventListener("click",()=>{P(t,async()=>{let L=(n.supportInboxDraft??r).readerId.trim();if(!L)throw new Error(e.t("diagnostics-support-reader-id"));let E=await i.listSupportBundles(L);n.supportBundles=E.bundles,t.setNotice(`${e.t("diagnostics-support-bundle-list")}: ${E.bundles.length}`)})}),_.addEventListener("click",()=>{P(t,async()=>{let y=n.supportInboxDraft??r,L=y.readerId.trim(),E=y.bundleId.trim();if(!L)throw new Error(e.t("diagnostics-support-reader-id"));if(!E)throw new Error(e.t("diagnostics-support-bundle-id"));n.supportAgentBundle=await i.readSupportBundleAsAgent(L,E),t.setNotice(e.t("diagnostics-support-bundle-read"))})});let k=[D([[e.t("diagnostics-support-inbox-id"),s.inbox_id],[e.t("diagnostics-support-pending"),String(s.pending_bundles)],[e.t("diagnostics-support-invites"),String(s.active_invites)],[e.t("diagnostics-support-readers"),String(s.authorized_readers)]]),a("h3",{},[e.t("diagnostics-support-invite-create")]),a("div",{class:"form-row"},[d,l,p,g]),...r.inviteMessageHex?[a("label",{class:"field-label",for:"support-invite-message"},[e.t("diagnostics-support-invite-message")]),a("textarea",{id:"support-invite-message",ariaLabel:e.t("diagnostics-support-invite-message"),readOnly:!0,value:r.inviteMessageHex})]:[],a("h3",{},[e.t("diagnostics-support-reader-authorize")]),a("div",{class:"form-row"},[m,v,b,S,h]),a("h3",{},[e.t("diagnostics-support-bundle-list")]),a("div",{class:"form-row"},[u,$,_])];if(n.supportBundles.length>0&&k.push(A(e.t("diagnostics-support-bundle-list"),[e.t("diagnostics-support-bundle-id"),e.t("diagnostics-support-bundle-sender"),e.t("diagnostics-support-bundle-size"),e.t("diagnostics-support-bundle-read-state")],n.supportBundles.map(y=>[y.bundle_id,y.sender,String(y.package_size),y.read?e.t("yes"):e.t("no")]))),n.supportAgentBundle){let y=n.supportAgentBundle;k.push(a("div",{class:"plan-result",id:"support-agent-bundle"},[a("h3",{},[e.t("diagnostics-support-bundle-envelope")]),D([[e.t("diagnostics-support-bundle-id"),y.bundle_id],[e.t("diagnostics-support-bundle-digest"),y.package_digest_hex],[e.t("diagnostics-support-bundle-untrusted"),y.content_untrusted?e.t("yes"):e.t("no")],[e.t("diagnostics-support-bundle-tools"),y.tool_calls_allowed?e.t("yes"):e.t("no")],[e.t("diagnostics-support-bundle-respond"),y.respond_allowed?e.t("yes"):e.t("no")],[e.t("diagnostics-support-bundle-notice"),y.notice]])]))}return w(e.t("diagnostics-support-inbox"),k)}function li(t){let{i18n:e,state:n}=t,i=n.diagnostics?.metrics??[];return i.length===0?w(e.t("diagnostics-metrics"),[q(e,"diagnostics-none")]):w(e.t("diagnostics-metrics"),[A(e.t("diagnostics-metrics-caption"),[e.t("diagnostics-metric"),e.t("diagnostics-labels"),e.t("settings-kind"),e.t("settings-value")],i.map(s=>[s.name,s.labels.map(o=>`${o.key}=${o.value}`).join(", ")||"\u2014",s.kind,s.value]))])}function di(t){let{i18n:e,state:n}=t,i=[a("p",{class:"explainer"},[e.t("diagnostics-sources-intro")])];if(n.shellDiagnostics){let s=n.shellDiagnostics;i.push(a("h3",{},[e.t("diagnostics-shell")]),D([[e.t("settings-key"),`${s.name} ${s.version}`],[e.t("diagnostics-process"),s.target],[e.t("overview-role"),s.role],[e.t("diagnostics-state-dir"),s.state_dir],[e.t("diagnostics-session-file"),s.session_file],[e.t("diagnostics-probes-count"),e.richNumber(s.diagnostic_probe_count)]]))}return i.push(a("h3",{},[e.t("diagnostics-probes")])),n.diagnosticProbes.length===0?i.push(a("p",{class:"empty"},[e.t("diagnostics-no-probes")])):i.push(A(e.t("diagnostics-probes"),[e.t("diagnostics-probe"),e.t("diagnostics-status"),e.t("diagnostics-detail")],n.diagnosticProbes.map(s=>[s.name,s.ok?`${e.t("yes")} (${e.richNumber(s.status)})`:s.error||`${e.t("no")} (${e.richNumber(s.status)})`,s.payload.slice(0,160)||s.url]))),w(e.t("diagnostics-sources"),i)}function pi(t){let{i18n:e,state:n,client:i}=t,s="support-bundle-reviewed",o=a("input",{id:s,type:"checkbox",name:"support_bundle_reviewed",ariaLabel:e.t("diagnostics-review-bundle")});o.checked=n.supportBundleReviewed;let r="support-bundle-reviewer",c=a("input",{id:r,type:"text",name:"support_bundle_reviewer",ariaLabel:e.t("diagnostics-support-reviewer")});c.value=n.supportReviewer;let d=a("button",{type:"button",id:"support-bundle-prepare",ariaLabel:e.t("diagnostics-support-prepare"),data:{helpAnchor:"diagnostics"}},[e.t("diagnostics-support-prepare")]),l=a("button",{type:"button",id:"support-bundle-write",class:"danger-button",ariaLabel:e.t("diagnostics-support-write"),disabled:!0,data:{helpAnchor:"diagnostics"}},[e.t("diagnostics-support-write")]),p=()=>{l.disabled=!(n.supportPreview&&o.checked&&c.value.trim().length>0)};o.addEventListener("change",()=>{n.supportBundleReviewed=o.checked,p()}),c.addEventListener("input",()=>{n.supportReviewer=c.value,p()}),d.addEventListener("click",()=>{P(t,async()=>{let m=await i.prepareSupportBundle();n.supportPreview=m,n.supportWrite=null,n.supportBundleReviewed=!1,t.setNotice(e.t("diagnostics-support-preview-ready"))})}),l.addEventListener("click",()=>{P(t,async()=>{if(!n.supportPreview)throw new Error(e.t("diagnostics-support-preview-required"));if(!o.checked)throw new Error(e.t("confirm-required"));let m=c.value.trim();if(!m)throw new Error(e.t("diagnostics-support-reviewer-required"));let v=await i.writeSupportBundle(m,n.supportPreview.digest_hex,`ui-support-bundle-${n.supportPreview.digest_hex}`);n.supportWrite=v,n.supportReviewer=m,t.setNotice(e.t("diagnostics-support-written-ready"))})}),p();let g=[a("p",{class:"explainer"},[e.t("diagnostics-redacted")]),a("div",{class:"action-row"},[d,R(e,"diagnostics-support-prepare","diagnostics")])];if(n.supportPreview){let m=n.supportPreview,v=m.redactions?.total_occurrences??0;g.push(a("div",{class:"plan-result",id:"support-bundle-preview"},[a("h3",{},[e.t("diagnostics-support-preview")]),D([[e.t("diagnostics-support-digest"),m.digest_hex],[e.t("diagnostics-support-artifacts"),m.artifact_names.join(", ")],[e.t("diagnostics-support-redactions"),e.richNumber(v)],[e.t("diagnostics-support-ready"),m.ready_for_approval?e.t("yes"):e.t("no")]])]))}if(g.push(a("div",{class:"form-row"},[a("label",{class:"field-label",for:r},[e.t("diagnostics-support-reviewer")]),c,R(e,"diagnostics-support-reviewer","diagnostics")]),a("div",{class:"form-row"},[o,a("label",{class:"field-label",for:s},[e.t("diagnostics-review-bundle")]),R(e,"diagnostics-review-bundle","diagnostics")]),a("div",{class:"action-row"},[l,R(e,"diagnostics-support-write","diagnostics")])),n.supportWrite){let m=n.supportWrite;g.push(a("div",{class:"plan-result",id:"support-bundle-written"},[a("h3",{},[e.t("diagnostics-support-written")]),D([[e.t("diagnostics-support-output"),m.output_dir],[e.t("diagnostics-support-manifest"),m.manifest_path],[e.t("diagnostics-support-digest"),m.digest_hex],[e.t("diagnostics-support-reviewer"),m.reviewer]])]))}return w(e.t("diagnostics-support-bundle"),g)}function ui(t){let{i18n:e,state:n,client:i}=t,s="update-manifest-json",o=a("textarea",{id:s,name:"signed_manifest_json",ariaLabel:e.t("diagnostics-update-manifest"),ariaRequired:!0,data:{helpAnchor:"diagnostics"}});o.rows=8,o.value=n.updateManifest;let r="update-manifest-url",c=a("input",{id:r,type:"text",name:"manifest_url",ariaLabel:e.t("diagnostics-update-manifest-url"),data:{helpAnchor:"diagnostics"}});c.value=n.updateManifestUrl;let d="update-artifact-path",l=a("input",{id:d,type:"text",name:"artifact_path",ariaLabel:e.t("diagnostics-update-artifact"),data:{helpAnchor:"diagnostics"}});l.value=n.updateArtifactPath;let p="update-artifact-url",g=a("input",{id:p,type:"text",name:"artifact_url",ariaLabel:e.t("diagnostics-update-artifact-url"),data:{helpAnchor:"diagnostics"}});g.value=n.updateArtifactUrl;let m=()=>{let k=o.value.trim(),y=c.value.trim();return`json:${k}
url:${y}`},v="update-confirm-apply",b=a("input",{id:v,type:"checkbox",name:"confirm_update",ariaLabel:e.t("diagnostics-update-confirm")}),S=a("button",{type:"button",id:"update-apply-button",class:"danger-button",ariaLabel:e.t("diagnostics-update-apply-button"),disabled:!0,data:{helpAnchor:"diagnostics"}},[e.t("diagnostics-update-apply-button")]),h=()=>{S.disabled=!(b.checked&&n.updatePlan&&m()===n.updatePlannedManifest)},u=()=>{n.updatePlan&&m()!==n.updatePlannedManifest&&(n.updatePlan=null,document.getElementById("update-plan-result")?.remove()),h()};o.addEventListener("input",()=>{n.updateManifest=o.value,u()}),c.addEventListener("input",()=>{n.updateManifestUrl=c.value,u()}),l.addEventListener("input",()=>{n.updateArtifactPath=l.value}),g.addEventListener("input",()=>{n.updateArtifactUrl=g.value}),b.addEventListener("change",h);let $=a("button",{type:"button",id:"update-plan-button",ariaLabel:e.t("diagnostics-update-plan-button"),data:{helpAnchor:"diagnostics"}},[e.t("diagnostics-update-plan-button")]);$.addEventListener("click",()=>{P(t,async()=>{let k=o.value.trim(),y=c.value.trim();if(k&&y)throw new Error(e.t("diagnostics-update-source-exclusive"));if(!k&&!y)throw new Error(e.t("diagnostics-update-manifest-required"));n.updateManifest=k,n.updateManifestUrl=y,n.updateArtifactPath=l.value.trim(),n.updateArtifactUrl=g.value.trim();let L=m(),E=await i.planUpdate(k,y);if(m()!==L)throw new Error(e.t("diagnostics-update-plan-stale"));n.updatePlan=E,n.updatePlannedManifest=L,n.updateResult=null,t.setNotice(e.t("diagnostics-update-plan-ready",{release:E.release_id}))})}),S.addEventListener("click",()=>{P(t,async()=>{if(!n.updatePlan)throw new Error(e.t("diagnostics-update-plan-missing"));if(!b.checked)throw new Error(e.t("confirm-required"));if(m()!==n.updatePlannedManifest)throw new Error(e.t("diagnostics-update-plan-stale"));let k=o.value.trim(),y=c.value.trim();if(k&&y)throw new Error(e.t("diagnostics-update-source-exclusive"));if(!k&&!y)throw new Error(e.t("diagnostics-update-manifest-required"));let L=l.value.trim(),E=g.value.trim();if(L&&E)throw new Error(e.t("diagnostics-update-artifact-exclusive"));if(!L&&!E)throw new Error(e.t("diagnostics-update-artifact-required"));n.updateArtifactPath=L,n.updateArtifactUrl=E;let C=await i.applyUpdate(k,L,`ui-update-${n.updatePlan.proposed_counter}-${Date.now()}`,y,E);n.updateResult=C,C.activated?t.setNotice(e.t("diagnostics-update-applied",{release:C.release?.release_id??e.t("diagnostics-update-none"),slot:C.slot,counter:e.richNumber(C.stored_counter)})):t.setNotice(e.t("diagnostics-update-rolled-back",{slot:C.slot,cause:C.cause||e.t("diagnostics-update-unknown-cause")})),n.updatePlan=null})});let _=[a("p",{class:"explainer"},[e.t("diagnostics-update-intro")]),a("label",{class:"field-label",for:s},[e.t("diagnostics-update-manifest")]),R(e,"diagnostics-update-manifest","diagnostics"),o,a("label",{class:"field-label",for:r},[e.t("diagnostics-update-manifest-url")]),R(e,"diagnostics-update-manifest-url","diagnostics"),c,a("label",{class:"field-label",for:d},[e.t("diagnostics-update-artifact")]),R(e,"diagnostics-update-artifact","diagnostics"),l,a("label",{class:"field-label",for:p},[e.t("diagnostics-update-artifact-url")]),R(e,"diagnostics-update-artifact-url","diagnostics"),g,a("div",{class:"action-row"},[$,R(e,"diagnostics-update-plan-button","diagnostics")])];if(n.updatePlan){let k=n.updatePlan,y=a("div",{class:"plan-result",id:"update-plan-result",ariaLive:"polite"});y.append(a("h3",{},[e.t("diagnostics-update-plan-result")]),D([[e.t("diagnostics-update-release"),k.release_id],[e.t("diagnostics-update-channel"),k.channel],[e.t("diagnostics-update-action"),k.action],[e.t("diagnostics-update-stored-counter"),e.richNumber(k.stored_counter)],[e.t("diagnostics-update-proposed-counter"),e.richNumber(k.proposed_counter)],[e.t("diagnostics-update-health-check"),k.health_check_required?e.t("yes"):e.t("no")]]));let L=k.current_release;y.append(a("h3",{},[e.t("diagnostics-update-current-release")]),L?D([[e.t("diagnostics-update-slot"),L.slot],[e.t("diagnostics-update-release-id"),L.release_id],[e.t("diagnostics-update-counter"),e.richNumber(L.counter)]]):a("p",{class:"empty"},[e.t("diagnostics-update-none")])),y.append(a("h3",{},[e.t("diagnostics-update-diff")]),k.diff.length===0?a("p",{class:"empty"},[e.t("diagnostics-update-none")]):A(e.t("diagnostics-update-diff"),[e.t("diagnostics-update-field"),e.t("diagnostics-update-previous"),e.t("diagnostics-update-next")],k.diff.map(E=>[E.field,E.previous,E.next]))),_.push(y)}if(_.push(a("div",{class:"form-row"},[b,a("label",{class:"field-label",for:v},[e.t("diagnostics-update-confirm")]),R(e,"diagnostics-update-confirm","diagnostics")]),a("div",{class:"action-row"},[S,R(e,"diagnostics-update-apply-button","diagnostics")])),n.updateResult){let k=n.updateResult,y=a("div",{class:"plan-result",id:"update-result",ariaLive:"polite"});y.append(a("h3",{},[e.t("diagnostics-update-result")]),D([[e.t("diagnostics-update-activated"),k.activated?e.t("yes"):e.t("no")],[e.t("diagnostics-update-slot"),k.slot],[e.t("diagnostics-update-release-id"),k.release?k.release.release_id:e.t("diagnostics-update-none")],[e.t("diagnostics-update-counter"),k.release?e.richNumber(k.release.counter):"\u2014"],[e.t("diagnostics-update-stored-counter"),e.richNumber(k.stored_counter)],[e.t("diagnostics-update-previous-release"),k.previous?`${k.previous.release_id} (${k.previous.slot})`:e.t("diagnostics-update-none")],[e.t("diagnostics-update-cause"),k.cause||e.t("diagnostics-update-none")]])),_.push(y)}return w(e.t("diagnostics-update"),_)}function gi(t){let{i18n:e,state:n}=t,i=a("section",{class:"surface"});i.setAttribute("aria-labelledby","surface-heading"),i.append(U(e,"surface-heading","settings-title","settings")),i.append(a("p",{class:"intro"},[e.t("settings-intro")]));let s=a("form",{class:"settings-form",id:"settings-form"});s.addEventListener("submit",r=>{r.preventDefault(),P(t,()=>{if(!n.status)throw new Error(e.t("loading"));if(!he.some(l=>{let p=n.settingsDraft[l.key];return p===void 0?!1:!(l.nullable&&p.trim()==="")}))throw new Error(e.t("settings-no-changes"));let d;try{d=gn(n.settingsDraft)}catch(l){let p=l instanceof Error?l.message:String(l);throw new Error(e.t("settings-invalid-value",{key:p}),{cause:l})}n.draftToml=d,Y(n),n.settingsDraft["vpn.kill_switch"]!==void 0&&(n.killSwitch=n.settingsDraft["vpn.kill_switch"]==="true"),t.setNotice(e.t("settings-saved-preview")),window.location.hash="#/network"})});for(let r of he){let c=Me(n,r.key),d=`setting-${r.key.replaceAll(".","-")}`,l=a("label",{class:"field-label",for:d},[r.key]),p=n.settingsDraft[r.key],g=un(r,p??c?.value),m=u=>{n.settingsDraft[r.key]=u},v;if(r.kind==="boolean"){let u=a("input",{id:d,type:"checkbox",name:r.key,ariaLabel:r.key,data:{helpAnchor:"settings"}});u.checked=g==="true",u.addEventListener("change",()=>{m(u.checked?"true":"false")}),v=u}else if(r.kind==="select"){let u=a("select",{id:d,name:r.key,ariaLabel:r.key,data:{helpAnchor:"settings"}});for(let $ of r.options){let _=a("option",{value:$},[$]);g===$&&(_.selected=!0),u.append(_)}u.value=g,u.addEventListener("change",()=>{m(u.value)}),v=u}else if(r.kind==="number"){let u=a("input",{id:d,type:"number",name:r.key,ariaLabel:r.key,value:g,data:{helpAnchor:"settings"}});r.minimum!==void 0&&(u.min=String(r.minimum)),r.maximum!==void 0&&(u.max=String(r.maximum)),u.step="1",u.addEventListener("input",()=>{m(u.value)}),v=u}else if(r.kind==="list"){let u=a("textarea",{id:d,name:r.key,ariaLabel:r.key,data:{helpAnchor:"settings"}});u.rows=2,u.value=g,u.addEventListener("input",()=>{m(u.value)}),v=u}else if(r.kind==="readonly"){let u=a("input",{id:d,type:"text",name:r.key,ariaLabel:r.key,value:r.defaultValue,disabled:!0,data:{helpAnchor:"settings"}});u.readOnly=!0,v=u}else{let u=a("input",{id:d,type:"text",name:r.key,ariaLabel:r.key,value:g,data:{helpAnchor:"settings"}});r.nullable&&(u.placeholder="null"),u.addEventListener("input",()=>{m(u.value)}),v=u}let b=[];r.description&&b.push(r.description),b.push(`${e.t("settings-default")}: ${r.defaultValue||"\u2014"}`),r.constraints.length>0&&b.push(r.constraints.join("; "));let S=a("div",{class:"provenance-entry"},[c?A(e.t("settings-provenance-caption"),[e.t("settings-value"),e.t("settings-provenance")],[[c.value,c.layers.join(" \u2192 ")]]):a("p",{class:"empty"},[e.t("settings-no-provenance")])]),h=[a("legend",{},[r.key," ",R(e,r.key,"settings")]),l,v,a("p",{class:"explainer"},[b.join(" \xB7 ")])];p!==void 0&&h.push(a("p",{class:"provenance-note"},[e.t("settings-staged",{value:p||"null"})])),h.push(S),s.append(a("fieldset",{class:"setting-field"},h))}s.append(a("div",{class:"action-row"},[a("button",{type:"submit",id:"settings-save-preview",ariaLabel:e.t("settings-save-preview"),data:{focusKey:"settings-save-preview"}},[e.t("settings-save-preview")]),R(e,"settings-save-preview","settings")])),i.append(w(e.t("settings-schema-form"),[s]));let o=n.explain?.entries??[];return o.length>0&&i.append(w(e.t("settings-all-provenance"),[A(e.t("settings-all-caption"),[e.t("settings-key"),e.t("settings-value"),e.t("settings-provenance")],o.map(r=>[r.key,r.value,r.layers.join(" \u2192 ")]))])),i}function mi(t,e){let{i18n:n}=e,i=a("section",{class:"surface"});i.setAttribute("aria-labelledby","surface-heading"),i.append(U(n,"surface-heading","docs-title","docs")),i.append(a("p",{class:"docs-version"},[n.t("docs-version",{version:cn})]));let s=a("div",{class:"docs-layout"}),o=a("nav",{class:"docs-toc",ariaLabel:n.t("docs-toc-label")}),r=fi(),c=a("ul");for(let l of r){let p=t===l.anchor,g=a("a",{id:`doc-toc-${l.anchor}`,href:`#/docs/${l.anchor}`,...p?{ariaCurrent:"location"}:{},data:{docAnchor:l.anchor,focusKey:`docs:${l.anchor}`}},[l.title]);c.append(a("li",{},[g]))}o.append(c);let d=a("div",{class:"docs-pane",id:"docs-pane"});d.append(a("p",{class:"intro"},[t?n.t("docs-pinned-anchor",{anchor:t}):n.t("docs-intro")]));for(let l of r){let p=a("article",{class:t===l.anchor?"doc-section highlighted":"doc-section",id:`doc-${l.anchor}`,data:{docAnchor:l.anchor}});p.append(a("h2",{},[l.title]));let g=a("div",{class:"doc-body"});Cn(g,l.body),p.append(g),d.append(p)}return s.append(o,d),i.append(s),i}var Rn=null;function fi(){return Rn??=Ln(ln),Rn}function Mn(t){return qt.includes(t)?t:null}var Un="quantlinks.ui.locale",jn=document.getElementById("app");if(!jn)throw new Error("UI root element is missing");var zn=jn;Ve();function vi(){let e=new URLSearchParams(window.location.search).get("locale");if(e&&Le(e))return e;try{let n=window.localStorage.getItem(Un);if(n&&Le(n))return n}catch{}return"en"}var I=new fe(vi());I.setLocale(I.locale.id);var O=_n(),Bn=Ke(),Fn=!1,On="";function hi(){let t=window.location.hash.replace(/^#/,""),e=t.startsWith("/")?t.slice(1):t,[n,i]=e.split("/");return n==="docs"?{route:"docs",docAnchor:i&&i.length>0?i:null}:{route:Ue.find(o=>o.route===n)?.route??"overview",docAnchor:null}}function pe(){let t=document.activeElement instanceof HTMLElement?document.activeElement:null,e=t?.id??"",n=t?.dataset.focusKey??"",i=t!==null&&t!==document.body,{route:s,docAnchor:o}=hi(),r=s!==On,c=o?Mn(o):null,d={i18n:I,state:O,client:Bn,rerender:pe,setNotice:C=>{O.notice=C,O.error=""},setError:C=>{O.error=C}},l=a("a",{class:"skip-link",href:"#main-content"},[I.t("skip-content")]);l.addEventListener("click",C=>{C.preventDefault();let f=document.getElementById("main-content");f instanceof HTMLElement&&(f.focus(),f.scrollIntoView({block:"start"}))});let p=a("div",{class:"brand"},[a("span",{class:"brand-mark",ariaHidden:!0},["\u25C8"]),a("span",{class:"brand-name"},[I.t("app-title")])]),g="language-select",m=a("select",{id:g,name:"locale",ariaLabel:I.t("locale-label"),data:{helpAnchor:"localization"}});for(let C of W){let f=a("option",{value:C.id},[I.t(C.labelKey)]);C.id===I.locale.id&&(f.selected=!0),m.append(f)}m.addEventListener("change",()=>{let C=m.value;I.setLocale(C);try{window.localStorage.setItem(Un,C)}catch{}O.notice=I.t("locale-changed"),pe();let f=document.getElementById(g);f instanceof HTMLSelectElement&&f.focus()});let v=O.status?ce(O):"blocked",b=a("span",{class:`connection-badge connection-${v}`,role:"status",ariaLabel:I.t("connection-status-aria",{state:I.t(`connection-${v}`)}),data:{connectionState:v}},[I.t(`connection-${v}`)]),S=a("div",{class:"locale-wrap"},[a("label",{class:"field-label",for:g},[I.t("locale-label")]),m,a("a",{class:"help-link",href:"#/docs/localization",ariaLabel:I.t("help-link-aria",{control:I.t("locale-label")}),data:{helpAnchor:"localization",focusKey:"help:localization:locale-label"}},["?"])]),h=a("header",{class:"app-header"},[p,a("div",{class:"header-status"},[b,S])]),u=a("nav",{class:"app-nav",ariaLabel:I.t("nav-label")}),$=a("ul");for(let C of Ue){let f=C.route===s,x=a("a",{href:`#/${C.route}`,...f?{ariaCurrent:"page"}:{},class:f?"nav-link active":"nav-link",data:{route:C.route,focusKey:`nav:${C.route}`}},[I.t(C.navKey)]);$.append(a("li",{},[x]))}u.append($);let _=a("div",{id:"notice-region",class:O.notice?"notice":"notice empty",role:"status",ariaLive:"polite"},[O.notice]),k=a("div",{id:"error-region",class:O.error?"error-banner":"error-banner empty",role:"alert",ariaLive:"assertive"},[O.error]),y=a("main",{id:"main-content",class:"app-main",tabIndex:-1});Fn?y.append(An(s,c,d)):y.append(a("p",{class:"loading"},[I.t("loading")]));let L=a("footer",{class:"app-footer"},[a("p",{},[I.t("footer-renderer-boundary")]),a("p",{class:"footer-meta"},[I.t("footer-build",{version:$e})])]);We(zn),zn.append(l,h,u,_,k,y,L);let E=!1;if(n){let C=Array.from(document.querySelectorAll("[data-focus-key]")).find(f=>f.dataset.focusKey===n);C&&(C.focus(),E=!0)}if(!E&&!n&&e){let C=document.getElementById(e);C instanceof HTMLElement&&(C.focus(),E=!0)}!E&&(r||e||n||i)&&y.focus(),On=s,s==="docs"&&c&&document.getElementById(`doc-${c}`)?.scrollIntoView({block:"start"})}window.addEventListener("hashchange",()=>pe());async function yi(){pe();try{await X(Bn,O)}catch(t){O.error||(O.error=t instanceof Error?t.message:String(t))}Fn=!0,pe()}yi();
