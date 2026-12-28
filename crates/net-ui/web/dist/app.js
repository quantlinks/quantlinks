function yn(t){return typeof t=="object"&&t!==null}function _a(t){return!yn(t)||typeof t.ok!="boolean"?!1:t.error===void 0||typeof t.error=="string"}function Ea(t){return yn(t)&&typeof t.name=="string"&&typeof t.version=="string"&&typeof t.target=="string"&&typeof t.state_dir=="string"&&typeof t.role=="string"&&typeof t.session_file=="string"&&typeof t.diagnostic_probe_count=="number"}function Tt(t){return JSON.parse(t)}var Le=null,Nt=!1;function Pt(){try{let t=window.history.state;if(yn(t)){let e=t.quantlinksLaunchToken;if(typeof e=="string"&&e.length>0)return e}}catch{}return null}function jn(){if(!(!Le||window.__TAURI_INTERNALS__)&&Pt()!==Le)try{let t=window.history.state,e=yn(t)?{...t}:{};e.quantlinksLaunchToken=Le,window.history.replaceState(e,"",window.location.href)}catch{}}function qt(){let t=window.location.hash;if(t.startsWith("#token=")){let e=new URLSearchParams(t.slice(1));Le=e.get("token");let n=e.get("route");Nt=n!==null;let s=n??"/overview",i=`${window.location.pathname}${window.location.search}#/${s.replace(/^\/+/,"")}`;try{window.history.replaceState(null,"",i)}catch{window.location.hash=`/${s.replace(/^\/+/,"")}`}}Le||(Le=Pt()),jn()}function Mt(){return Nt}function It(){return window.__TAURI_INTERNALS__?Rt(Aa(window.__TAURI_INTERNALS__)):Rt($a(Le))}function Rt(t){return{readShareLink:(e,n=0)=>t("read_share_link",{id:e,max_bytes:n}),startResourceTransfer:(e,n)=>t("start_resource_transfer",{destination_hex:e,content_hex:n}),installPlugin:(e,n,s,i)=>t("install_plugin",{manifest_path:e,wasm_path:n,token_chain_hex:s,idempotency_key:i}),getDnsPolicy:()=>t("get_dns_policy"),updateDnsBlocklist:(e,n,s)=>t("update_dns_blocklist",{blocklist_text:e,allowlist_text:n,idempotency_key:s}),getWorkspace:()=>t("get_workspace"),mutateContact:(e,n,s,i,r)=>t("mutate_contact",{action:e,peer:n,petname:s,claimed_name:i,idempotency_key:r}),saveProfile:(e,n,s,i)=>t("save_profile",{name:e,description:n,toml:s,idempotency_key:i}),deleteProfile:(e,n)=>t("delete_profile",{name:e,idempotency_key:n}),setConnectivityPaused:(e,n,s)=>t("set_connectivity_paused",{paused:e,reason:n,idempotency_key:s}),mutateWorkspaceExtras:e=>t("mutate_workspace_extras",{...e}),getNodeStatus:()=>t("status"),explainConfig:()=>t("explain_config"),planConfig:(e,n)=>t("plan_config",{expected_generation:e,desired_toml:n}),applyConfig:(e,n,s)=>t("apply_config",{expected_generation:e,desired_toml:n,idempotency_key:s}),listWorkloads:()=>t("list_workloads"),workloadAction:(e,n,s)=>t("workload_action",{workload_id:e,action:n,idempotency_key:s}),getOperation:e=>t("get_operation",{operation_id:e}),emergencyStop:(e,n)=>t("emergency_stop",{reason:e,idempotency_key:n}),shutdown:()=>t("shutdown"),logTail:e=>t("log_tail",{max_lines:e}),subscribe:e=>t("subscribe",{after_sequence:e}),doctor:e=>t("doctor",{repair:e}),planUpdate:(e,n="")=>t("plan_update",{signed_manifest_json:e,manifest_url:n}),applyUpdate:(e,n,s,i="",r="")=>t("apply_update",{signed_manifest_json:e,manifest_url:i,artifact_path:n,artifact_url:r,idempotency_key:s}),listDelegations:()=>t("list_delegations"),revokeDelegation:(e,n)=>t("revoke_delegation",{delegation_id:e,idempotency_key:n}),leakTest:()=>t("leak_test"),sendMessage:(e,n,s=0)=>t("send_message",{destination:e,body:n,expires_in_secs:s}),listMessages:()=>t("list_messages"),transmitMessages:(e,n)=>t("transmit_messages",{now_ms:e,max_frames:n}),ingestMessageFrames:(e,n)=>t("ingest_message_frames",{frames:e,now_ms:n}),markMessagesRead:e=>t("mark_messages_read",{message_ids:e}),diagnostics:()=>t("diagnostics"),grantTelemetryConsent:(e,n,s,i,r,o)=>t("telemetry_consent_grant",{private_export:e,public_publish:n,public_fields:s,expires_at_ms:i,owner_step_up:r,authorization_expires_at_ms:o}),revokeTelemetryConsent:()=>t("telemetry_consent_revoke"),prepareSupportBundle:()=>t("support_bundle_prepare"),writeSupportBundle:(e,n,s)=>t("support_bundle_write",{reviewer:e,expected_digest_hex:n,idempotency_key:s}),createSupportInvite:(e,n,s)=>t("support_invite_create",{recipient_hex:e,verification_code:n,ttl_seconds:s}),authorizeSupportReader:(e,n,s)=>t("support_reader_authorize",{reader_hex:e,scopes:n,ttl_seconds:s}),revokeSupportReader:e=>t("support_reader_revoke",{reader_hex:e}),listSupportBundles:e=>t("support_bundle_list",{reader_hex:e}),readSupportBundleAsAgent:(e,n)=>t("support_bundle_read_agent",{reader_hex:e,bundle_id_hex:n}),diagnosticProbes:()=>t("diagnostic_probes"),shellDiagnostics:async()=>{if(!window.__TAURI_INTERNALS__)return null;let e=await window.__TAURI_INTERNALS__.invoke("shell_diagnostics"),n=typeof e=="string"?Tt(e):e;if(!Ea(n))throw new Error("shell diagnostics returned an invalid payload");return n},ownerAccess:async(e,n={})=>{if(!window.__TAURI_INTERNALS__)throw new Error("owner access signing is available in the desktop app");return window.__TAURI_INTERNALS__.invoke("owner_access_call",{method:e,params:n})}}}function $a(t){return async(e,n={})=>{if(!t)throw new Error("launch token is missing from this session");let s=await fetch(`/api/${e}`,{method:"POST",credentials:"omit",cache:"no-store",headers:{Authorization:`Bearer ${t}`,"Content-Type":"application/json"},body:JSON.stringify(n)}),i=null;try{let r=await s.json();i=_a(r)?r:null}catch{i=null}if(!s.ok)throw new Error(i?.error??`local API returned HTTP ${s.status}`);if(!i)throw new Error("local API returned an invalid JSON envelope");if(!i.ok)throw new Error(i.error??"local API call failed");return i.result}}function Aa(t){return async(e,n={})=>{let s=await t.invoke("net_api_call",{method:e,params:n});return typeof s=="string"?Tt(s):s}}function a(t,e={},n=[]){let s=document.createElement(t);if(e.id&&(s.id=e.id),e.for&&s instanceof HTMLLabelElement&&(s.htmlFor=e.for),e.class&&(s.className=e.class),e.title&&(s.title=e.title),e.alt&&s instanceof HTMLImageElement&&(s.alt=e.alt),e.dateTime&&s instanceof HTMLTimeElement&&(s.dateTime=e.dateTime),e.href&&(s instanceof HTMLAnchorElement||s instanceof HTMLAreaElement||s instanceof HTMLLinkElement)&&(s.href=e.href),e.type&&(s instanceof HTMLInputElement||s instanceof HTMLButtonElement)&&(s.type=e.type),e.name&&(s instanceof HTMLInputElement||s instanceof HTMLSelectElement||s instanceof HTMLTextAreaElement)&&(s.name=e.name),e.value!==void 0&&(s instanceof HTMLInputElement||s instanceof HTMLSelectElement||s instanceof HTMLTextAreaElement||s instanceof HTMLOptionElement||s instanceof HTMLButtonElement)&&(s.value=e.value),e.readOnly&&(s instanceof HTMLInputElement||s instanceof HTMLTextAreaElement)&&(s.readOnly=!0),e.disabled&&"disabled"in s&&(s instanceof HTMLButtonElement||s instanceof HTMLInputElement||s instanceof HTMLSelectElement||s instanceof HTMLTextAreaElement)&&(s.disabled=!0),e.hidden&&(s.hidden=!0),e.role&&s.setAttribute("role",e.role),e.ariaLabel&&s.setAttribute("aria-label",e.ariaLabel),e.ariaLabelledBy&&s.setAttribute("aria-labelledby",e.ariaLabelledBy),e.ariaDescribedBy&&s.setAttribute("aria-describedby",e.ariaDescribedBy),e.ariaErrorMessage&&s.setAttribute("aria-errormessage",e.ariaErrorMessage),e.ariaHidden!==void 0&&s.setAttribute("aria-hidden",String(e.ariaHidden)),e.ariaLive&&s.setAttribute("aria-live",e.ariaLive),e.tabIndex!==void 0&&(s.tabIndex=e.tabIndex),e.ariaCurrent&&s.setAttribute("aria-current",e.ariaCurrent),e.ariaExpanded!==void 0&&s.setAttribute("aria-expanded",String(e.ariaExpanded)),e.ariaControls&&s.setAttribute("aria-controls",e.ariaControls),e.ariaRequired!==void 0&&s.setAttribute("aria-required",String(e.ariaRequired)),e.ariaInvalid!==void 0&&s.setAttribute("aria-invalid",String(e.ariaInvalid)),e.scope&&s instanceof HTMLTableCellElement&&s.setAttribute("scope",e.scope),e.dir&&(s.dir=e.dir),e.lang&&(s.lang=e.lang),e.data)for(let[i,r]of Object.entries(e.data))s.dataset[i]=r;for(let i of n)i!=null&&s.append(typeof i=="string"?document.createTextNode(i):i);return s}function Je(t){for(;t.firstChild;)t.removeChild(t.firstChild)}var ye=class{constructor(e){this.value=e}valueOf(){return this.value}},B=class extends ye{constructor(e="???"){super(e)}toString(e){return`{${this.value}}`}},ae=class extends ye{constructor(e,n={}){super(e),this.opts=n}toString(e){if(e)try{return e.memoizeIntlObject(Intl.NumberFormat,this.opts).format(this.value)}catch(n){e.reportError(n)}return this.value.toString(10)}},be=class t extends ye{static supportsValue(e){if(typeof e=="number"||e instanceof Date)return!0;if(e instanceof ye)return t.supportsValue(e.valueOf());if("Temporal"in globalThis){let n=globalThis.Temporal;if(e instanceof n.Instant||e instanceof n.PlainDateTime||e instanceof n.PlainDate||e instanceof n.PlainMonthDay||e instanceof n.PlainTime||e instanceof n.PlainYearMonth)return!0}return!1}constructor(e,n={}){e instanceof t?(n={...e.opts,...n},e=e.value):e instanceof ye&&(e=e.valueOf()),typeof e=="object"&&"calendarId"in e&&n.calendar===void 0&&(n={...n,calendar:e.calendarId}),super(e),this.opts=n}[Symbol.toPrimitive](e){return e==="string"?this.toString():this.toNumber()}toNumber(){let e=this.value;if(typeof e=="number")return e;if(e instanceof Date)return e.getTime();if("epochMilliseconds"in e)return e.epochMilliseconds;if("toZonedDateTime"in e)return e.toZonedDateTime("UTC").epochMilliseconds;throw new TypeError("Unwrapping a non-number value as a number")}toString(e){if(e)try{return e.memoizeIntlObject(Intl.DateTimeFormat,this.opts).format(this.value)}catch(n){e.reportError(n)}return typeof this.value=="number"||this.value instanceof Date?new Date(this.value).toISOString():this.value.toString()}};var zt=100,Ca="\u2068",La="\u2069";function Da(t,e,n){if(n===e||n instanceof ae&&e instanceof ae&&n.value===e.value)return!0;if(e instanceof ae&&typeof n=="string"){let s=t.memoizeIntlObject(Intl.PluralRules,e.opts).select(e.value);if(n===s)return!0}return!1}function Ot(t,e,n){return e[n]?ze(t,e[n].value):(t.reportError(new RangeError("No default")),new B)}function Un(t,e){let n=[],s=Object.create(null);for(let i of e)i.type==="narg"?s[i.name]=Ye(t,i.value):n.push(Ye(t,i));return{positional:n,named:s}}function Ye(t,e){switch(e.type){case"str":return e.value;case"num":return new ae(e.value,{minimumFractionDigits:e.precision});case"var":return Ra(t,e);case"mesg":return Ta(t,e);case"term":return Na(t,e);case"func":return Pa(t,e);case"select":return qa(t,e);default:return new B}}function Ra(t,{name:e}){let n;if(t.params)if(Object.prototype.hasOwnProperty.call(t.params,e))n=t.params[e];else return new B(`$${e}`);else if(t.args&&Object.prototype.hasOwnProperty.call(t.args,e))n=t.args[e];else return t.reportError(new ReferenceError(`Unknown variable: $${e}`)),new B(`$${e}`);if(n instanceof ye)return n;switch(typeof n){case"string":return n;case"number":return new ae(n);case"object":if(be.supportsValue(n))return new be(n);default:return t.reportError(new TypeError(`Variable type not supported: $${e}, ${typeof n}`)),new B(`$${e}`)}}function Ta(t,{name:e,attr:n}){let s=t.bundle._messages.get(e);if(!s)return t.reportError(new ReferenceError(`Unknown message: ${e}`)),new B(e);if(n){let i=s.attributes[n];return i?ze(t,i):(t.reportError(new ReferenceError(`Unknown attribute: ${n}`)),new B(`${e}.${n}`))}return s.value?ze(t,s.value):(t.reportError(new ReferenceError(`No value: ${e}`)),new B(e))}function Na(t,{name:e,attr:n,args:s}){let i=`-${e}`,r=t.bundle._terms.get(i);if(!r)return t.reportError(new ReferenceError(`Unknown term: ${i}`)),new B(i);if(n){let c=r.attributes[n];if(c){t.params=Un(t,s).named;let l=ze(t,c);return t.params=null,l}return t.reportError(new ReferenceError(`Unknown attribute: ${n}`)),new B(`${i}.${n}`)}t.params=Un(t,s).named;let o=ze(t,r.value);return t.params=null,o}function Pa(t,{name:e,args:n}){let s=t.bundle._functions[e];if(!s)return t.reportError(new ReferenceError(`Unknown function: ${e}()`)),new B(`${e}()`);if(typeof s!="function")return t.reportError(new TypeError(`Function ${e}() is not callable`)),new B(`${e}()`);try{let i=Un(t,n);return s(i.positional,i.named)}catch(i){return t.reportError(i),new B(`${e}()`)}}function qa(t,{selector:e,variants:n,star:s}){let i=Ye(t,e);if(i instanceof B)return Ot(t,n,s);for(let r of n){let o=Ye(t,r.key);if(Da(t,i,o))return ze(t,r.value)}return Ot(t,n,s)}function Bn(t,e){if(t.dirty.has(e))return t.reportError(new RangeError("Cyclic reference")),new B;t.dirty.add(e);let n=[],s=t.bundle._useIsolating&&e.length>1;for(let i of e){if(typeof i=="string"){n.push(t.bundle._transform(i));continue}if(t.placeables++,t.placeables>zt)throw t.dirty.delete(e),new RangeError(`Too many placeables expanded: ${t.placeables}, max allowed is ${zt}`);s&&n.push(Ca),n.push(Ye(t,i).toString(t)),s&&n.push(La)}return t.dirty.delete(e),n.join("")}function ze(t,e){return typeof e=="string"?t.bundle._transform(e):Bn(t,e)}var bn=class{constructor(e,n,s){this.dirty=new WeakSet,this.params=null,this.placeables=0,this.bundle=e,this.errors=n,this.args=s}reportError(e){if(!this.errors||!(e instanceof Error))throw e;this.errors.push(e)}memoizeIntlObject(e,n){let s=this.bundle._intls.get(e);s||(s={},this.bundle._intls.set(e,s));let i=JSON.stringify(n);return s[i]||(s[i]=new e(this.bundle.locales,n)),s[i]}};function Hn(t,e){let n=Object.create(null);for(let[s,i]of Object.entries(t))e.includes(s)&&(n[s]=i.valueOf());return n}var Vt=["unitDisplay","currencyDisplay","useGrouping","minimumIntegerDigits","minimumFractionDigits","maximumFractionDigits","minimumSignificantDigits","maximumSignificantDigits"];function jt(t,e){let n=t[0];if(n instanceof B)return new B(`NUMBER(${n.valueOf()})`);if(n instanceof ae)return new ae(n.valueOf(),{...n.opts,...Hn(e,Vt)});if(n instanceof be)return new ae(n.toNumber(),{...Hn(e,Vt)});throw new TypeError("Invalid argument to NUMBER")}var Ma=["dateStyle","timeStyle","fractionalSecondDigits","dayPeriod","hour12","weekday","era","year","month","day","hour","minute","second","timeZoneName"];function Ut(t,e){let n=t[0];if(n instanceof B)return new B(`DATETIME(${n.valueOf()})`);if(n instanceof be||n instanceof ae)return new be(n,Hn(e,Ma));throw new TypeError("Invalid argument to DATETIME")}var Bt=new Map;function Ht(t){let e=Array.isArray(t)?t.join(" "):t,n=Bt.get(e);return n===void 0&&(n=new Map,Bt.set(e,n)),n}var Xe=class{constructor(e,{functions:n,useIsolating:s=!0,transform:i=r=>r}={}){this._terms=new Map,this._messages=new Map,this.locales=Array.isArray(e)?e:[e],this._functions={NUMBER:jt,DATETIME:Ut,...n},this._useIsolating=s,this._transform=i,this._intls=Ht(e)}hasMessage(e){return this._messages.has(e)}getMessage(e){return this._messages.get(e)}addResource(e,{allowOverrides:n=!1}={}){let s=[];for(let i=0;i<e.body.length;i++){let r=e.body[i];if(r.id.startsWith("-")){if(n===!1&&this._terms.has(r.id)){s.push(new Error(`Attempt to override an existing term: "${r.id}"`));continue}this._terms.set(r.id,r)}else{if(n===!1&&this._messages.has(r.id)){s.push(new Error(`Attempt to override an existing message: "${r.id}"`));continue}this._messages.set(r.id,r)}}return s}formatPattern(e,n=null,s=null){if(typeof e=="string")return this._transform(e);let i=new bn(this,s,n);try{return Bn(i,e).toString(i)}catch(r){if(i.errors&&r instanceof Error)return i.errors.push(r),new B().toString(i);throw r}}};var Fn=/^(-?[a-zA-Z][\w-]*) *= */gm,Ft=/\.([a-zA-Z][\w-]*) *= */y,Ia=/\*?\[/y,Kn=/(-?[0-9]+(?:\.([0-9]+))?)/y,za=/([a-zA-Z][\w-]*)/y,Kt=/([$-])?([a-zA-Z][\w-]*)(?:\.([a-zA-Z][\w-]*))?/y,Oa=/^[A-Z][A-Z0-9_-]*$/,wn=/([^{}\n\r]+)/y,Va=/([^\\"\n\r]*)/y,Wt=/\\([\\"])/y,Gt=/\\u([a-fA-F0-9]{4})|\\U([a-fA-F0-9]{6})/y,ja=/^\n+/,Qt=/ +$/,Ua=/ *\r?\n/g,Ba=/( *)$/,Ha=/{\s*/y,Jt=/\s*}/y,Fa=/\[\s*/y,Ka=/\s*] */y,Wa=/\s*\(\s*/y,Ga=/\s*->\s*/y,Qa=/\s*:\s*/y,Ja=/\s*,?\s*/y,Ya=/\s+/y,Ze=class{constructor(e){this.body=[],Fn.lastIndex=0;let n=0;for(;;){let S=Fn.exec(e);if(S===null)break;n=Fn.lastIndex;try{this.body.push(l(S[1]))}catch(_){if(_ instanceof SyntaxError)continue;throw _}}function s(S){return S.lastIndex=n,S.test(e)}function i(S,_){if(e[n]===S)return n++,!0;if(_)throw new _(`Expected ${S}`);return!1}function r(S,_){if(s(S))return n=S.lastIndex,!0;if(_)throw new _(`Expected ${S.toString()}`);return!1}function o(S){S.lastIndex=n;let _=S.exec(e);if(_===null)throw new SyntaxError(`Expected ${S.toString()}`);return n=S.lastIndex,_}function c(S){return o(S)[1]}function l(S){let _=p(),$=d();if(_===null&&Object.keys($).length===0)throw new SyntaxError("Expected message value or attributes");return{id:S,value:_,attributes:$}}function d(){let S=Object.create(null);for(;s(Ft);){let _=c(Ft),$=p();if($===null)throw new SyntaxError("Expected attribute value");S[_]=$}return S}function p(){let S;if(s(wn)&&(S=c(wn)),e[n]==="{"||e[n]==="}")return u(S?[S]:[],1/0);let _=E();return _?S?u([S,_],_.length):(_.value=C(_.value,ja),u([_],_.length)):S?C(S,Qt):null}function u(S=[],_){for(;;){if(s(wn)){S.push(c(wn));continue}if(e[n]==="{"){S.push(m());continue}if(e[n]==="}")throw new SyntaxError("Unbalanced closing brace");let U=E();if(U){S.push(U),_=Math.min(_,U.length);continue}break}let $=S.length-1,L=S[$];typeof L=="string"&&(S[$]=C(L,Qt));let K=[];for(let U of S)U instanceof kn&&(U=U.value.slice(0,U.value.length-_)),U&&K.push(U);return K}function m(){r(Ha,SyntaxError);let S=g();if(r(Jt))return S;if(r(Ga)){let _=y();return r(Jt,SyntaxError),{type:"select",selector:S,..._}}throw new SyntaxError("Unclosed placeable")}function g(){if(e[n]==="{")return m();if(s(Kt)){let[,S,_,$=null]=o(Kt);if(S==="$")return{type:"var",name:_};if(r(Wa)){let L=h();if(S==="-")return{type:"term",name:_,attr:$,args:L};if(Oa.test(_))return{type:"func",name:_,args:L};throw new SyntaxError("Function names must be all upper-case")}return S==="-"?{type:"term",name:_,attr:$,args:[]}:{type:"mesg",name:_,attr:$}}return w()}function h(){let S=[];for(;;){switch(e[n]){case")":return n++,S;case void 0:throw new SyntaxError("Unclosed argument list")}S.push(v()),r(Ja)}}function v(){let S=g();return S.type!=="mesg"?S:r(Qa)?{type:"narg",name:S.name,value:w()}:S}function y(){let S=[],_=0,$;for(;s(Ia);){i("*")&&($=_);let L=f(),K=p();if(K===null)throw new SyntaxError("Expected variant value");S[_++]={key:L,value:K}}if(_===0)return null;if($===void 0)throw new SyntaxError("Expected default variant");return{variants:S,star:$}}function f(){r(Fa,SyntaxError);let S;return s(Kn)?S=x():S={type:"str",value:c(za)},r(Ka,SyntaxError),S}function w(){if(s(Kn))return x();if(e[n]==='"')return b();throw new SyntaxError("Invalid expression")}function x(){let[,S,_=""]=o(Kn),$=_.length;return{type:"num",value:parseFloat(S),precision:$}}function b(){i('"',SyntaxError);let S="";for(;;){if(S+=c(Va),e[n]==="\\"){S+=k();continue}if(i('"'))return{type:"str",value:S};throw new SyntaxError("Unclosed string literal")}}function k(){if(s(Wt))return c(Wt);if(s(Gt)){let[,S,_]=o(Gt),$=parseInt(S||_,16);return $<=55295||57344<=$?String.fromCodePoint($):"\uFFFD"}throw new SyntaxError("Unknown escape sequence")}function E(){let S=n;switch(r(Ya),e[n]){case".":case"[":case"*":case"}":case void 0:return!1;case"{":return z(e.slice(S,n))}return e[n-1]===" "?z(e.slice(S,n)):!1}function C(S,_){return S.replace(_,"")}function z(S){let _=S.replace(Ua,`
`),$=Ba.exec(S)[1].length;return new kn(_,$)}}},kn=class{constructor(e,n){this.value=e,this.length=n}};var Wn="1.4.1",Yt=Wn,Gn={en:`# quantlinks control plane UI catalog (en)
app-title = Quantlinks
skip-content = Skip to main content
nav-label = Primary navigation
nav-overview = Overview
nav-connect = Connect
nav-peers-requests = Contacts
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
notice-dismiss = Dismiss message
help-link-aria = Open help for { $control }
loading = Loading\u2026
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
overview-intro = See whether you are connected, add contacts, and check the node at a glance.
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
connect-description = Choose an intent preset. Each preset explains what it protects and what it exposes and applies directly when selected.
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
peers-title = Contacts
peers-intro = Add people from a pairing link or QR code. App permission requests appear below when another node asks for access.
peers-summary-card = Peer summary
requests-title = Pending delegation inbox
requests-intro = Review the effect, provenance chain, and scope before granting authority. Reviewing a request never reveals a raw token.
requests-empty = No app permission requests.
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
network-kill-switch-on = Kill switch enabled.
network-kill-switch-off = Kill switch disabled.
network-emergency-card = Emergency stop
network-emergency-stop = Emergency stop
network-emergency-confirm = I confirm emergency stop may tear down tunnels and restore host networking.
network-emergency-complete = Emergency stop completed.
network-emergency-incomplete = Emergency stop finished with incomplete steps.
network-plan-card = Plan and apply configuration
network-plan-diff = Configuration TOML patch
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
messages-sent = Message queued. It will send when you are connected.
messages-empty = No messages yet. Add a contact, then send a first message.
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
setup-step-role = Finish guided setup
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
people-link-unavailable = Your pairing link is not ready yet. Wait for the node to finish starting, then copy the link or scan the QR code.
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
contact-profile-label = Contact profile for { $name }
contact-profile-title = Profile
contact-profile-peer-label = Peer identifier
contact-services-title = Signed services
contact-services-empty = No signed service descriptors announced yet.
contact-services-refresh = Refresh services
contact-services-refresh-action = Refresh services for { $name }
contact-services-refreshed = Service descriptors refreshed for { $name }.
contact-services-none = No signed service descriptors were found for { $name }.
contact-service-signed = Verified signature \xB7 seq { $sequence }
contact-service-expires = Expires { $date }
contact-service-verified = Verified
service-kind-chat = Chat
service-kind-file-transfer = File transfer
service-kind-site = Site
service-kind-media = Media
service-kind-vpn = VPN
service-kind-plugin = Plugin
service-kind-gateway = Gateway
service-kind-other = Service
safety-calculating = Calculating safety number\u2026
safety-unavailable = Safety number unavailable in this context.
safety-local-missing = Add a local identifier before comparing.
safety-number-label = Safety number
safety-your-number-label = Your safety number
safety-your-number-explainer = Share this number out of band so a contact can compare it with the safety number shown on their contact card for you. It is derived from your mesh endpoint identifier and is a local verification aid only.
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
profile-loaded = Loaded profile { $name } into the Network draft. Apply configuration to use it.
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
plugins-install-required = Fill in the manifest path, component path, and token chain before installing.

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

nav-setup = Setup
setup-wizard-title = Guided setup
setup-wizard-intro = Create your node identity, pick smart defaults, and connect in a few short steps. Nothing is applied until you review the plan.
setup-progress-step = Step { $step } of { $total }
setup-step-identity = Node identity
setup-step-storage = Storage and network
setup-step-vpn = VPN and protection
setup-step-review = Review and connect
setup-step-done = You are ready
setup-identity-intro = Your daemon creates and custodies its post-quantum identity automatically in the OS keystore or its protected fallback. This wizard only chooses a display name; private keys never enter the UI or configuration files.
setup-identity-pending = Waiting for the daemon to report a local identity
setup-key-status = Encryption readiness
setup-key-ready = Post-quantum suite active
setup-key-pending = Checking suite
setup-display-name = Display name
setup-display-name-hint = Shown to contacts you choose to share your pairing link with.
setup-node-key-handle = Node key handle
setup-user-key-handle = User identity handle
setup-key-handle-hint = A keystore reference such as keystore:node-identity. Raw keys are rejected.
setup-generate-keys = Generate fresh key handles
setup-keys-generated = Fresh key handles generated. They take effect when you apply the setup plan.
setup-key-custody-note = These keystore references are resolved by the daemon. The renderer never receives key material.
setup-next = Next
setup-back = Back
setup-storage-intro = Choose where store-and-forward messages live. The node state directory stays under the daemon\u2019s control.
setup-storage-location = Storage path
setup-storage-hint = A writable directory for queued messages and file metadata.
setup-state-dir = Node state directory
setup-state-dir-unknown = Not reported by diagnostics
setup-smart-defaults = Smart defaults
setup-smart-defaults-value = 10 Gbps fiber transfer, automatic NAT traversal, and peer discovery enabled
setup-preset-hint = Fast transfer is tuned for 10 Gbps fiber with direct multipath QUIC.
setup-nat = Automatic NAT traversal
setup-nat-hint = Relay-assisted paths help peers behind routers connect without port forwarding.
setup-discovery = Peer discovery
setup-discovery-hint = Find reachable peers using the overlay discovery service on broadband links.
setup-vpn-intro = Turn on the overlay tunnel if you want to route traffic privately. Split tunnel keeps local traffic direct; full tunnel routes everything through the overlay.
setup-routing-hint = Split tunnel routes only selected ranges; full tunnel sends all traffic when VPN is enabled.
setup-review-intro = Review the generated configuration and its typed diff. Applying uses the expected generation and requires explicit confirmation.
setup-review-summary = Setup summary
setup-review-toml = Generated configuration patch
setup-plan = Plan setup
setup-plan-ready = Setup plan ready for review.
setup-confirm = I reviewed the setup plan and want to apply it.
setup-apply = Apply and connect
setup-applied = Setup applied at generation { $generation }. Your node is ready.
setup-done-intro = Your identity, storage, network, and VPN preferences are saved. Share your pairing link or open chat to send your first message and file.
setup-invite-title = Share your pairing link
setup-invite-intro = One click copies a p2p:// contact link; the QR code lets another device add you without typing keys or endpoints.
setup-invite-link = Your pairing link
setup-invite-qr-alt = QR code containing your p2p pairing link
setup-invite-qr-unavailable = This pairing link is too long for the built-in QR code. Copy the link instead.
setup-copy-failed = Clipboard access is unavailable. Select the link and copy it manually.
setup-open-chat = Open chat
setup-open-dashboard = Open dashboard
setup-restart = Run setup again
setup-restarted = Setup draft reset to smart defaults.
setup-open-wizard = Start guided setup
setup-validation-name = Enter a display name between 1 and 64 printable characters.
setup-validation-node-key = Node key handle must look like keystore:node-identity.
setup-validation-user-key = User identity handle must look like keystore:user-identity.
setup-validation-storage = Enter a printable storage path without control characters.
contact-link-qr-alt = QR code containing your p2p contact link
contact-link-qr-unavailable = This contact link is too long for a QR code; copy the link instead.
dashboard-title = Connection dashboard
dashboard-intro = Live connection state, peer count, latency, throughput, and encryption health from the local management API.
dashboard-connection = Connection
dashboard-peers = Active peers
dashboard-peers-detail = Peers with live sessions
dashboard-latency = Latency
dashboard-idle = Idle
dashboard-no-paths = No live paths measured yet
dashboard-best-rtt = Best { $value }
dashboard-throughput = Live throughput
dashboard-throughput-estimated = Estimated from the active transfer
dashboard-throughput-live = Sampled from path metrics
dashboard-encryption = Encryption health
dashboard-healthy = Healthy
dashboard-attention = Needs attention
dashboard-suite-detail = Suite { $suite } \xB7 { $state }
dashboard-tunnel = VPN tunnel
dashboard-tunnel-none = No tunnels open
dashboard-tunnel-value = { $attached } of { $total } attached
dashboard-kill-switch-on = Kill switch on
dashboard-kill-switch-off = Kill switch off
dashboard-tunnel-healthy = Tunnel attached
dashboard-tunnel-idle = Tunnel standby
dashboard-post-quantum = Post-quantum encryption
dashboard-vpn-on = VPN on
dashboard-vpn-off = VPN off
dashboard-vpn-title = VPN and overlay controls
dashboard-vpn-intro = Toggle the overlay tunnel and choose how traffic is routed. Changes are planned and require confirmation before apply.
dashboard-vpn-enable = Overlay VPN enabled
dashboard-vpn-enable-hint = Routes supported traffic through the encrypted peer overlay.
dashboard-vpn-routing-mode = Routing mode
dashboard-vpn-split = Split tunnel
dashboard-vpn-full = Full tunnel
dashboard-vpn-exit-node = Exit node
dashboard-vpn-exit-auto = Automatic (best path)
dashboard-vpn-exit-note = Choose a contact with a known mesh endpoint as the VPN exit node, or leave Auto to let the daemon choose.
dashboard-vpn-dns-mode = DNS mode
dashboard-vpn-dns-disabled = Tunnel DNS disabled
dashboard-vpn-dns-local = Local split DNS
dashboard-vpn-dns-remote = Remote tunnel DNS
dashboard-vpn-dns-disabled-note = Tunnel DNS is disabled, so DNS queries can bypass the VPN. Choose local or remote tunnel DNS.
dashboard-vpn-kill-switch = Kill switch / firewall block
dashboard-vpn-firewall-note = Blocks non-tunnel traffic while the tunnel is down.
dashboard-vpn-routes = Allowed routes
dashboard-vpn-routes-placeholder = CIDRs separated by commas, e.g. 10.0.0.0/8
dashboard-vpn-routes-note = Overlay or split prefixes only. Default routes like 0.0.0.0/0 or ::/0 are not allowed; use full tunnel instead.
dashboard-vpn-routes-default-route = Default route { $route } is not allowed in allowed routes. Use full tunnel instead.
dashboard-vpn-plan = Plan VPN changes
dashboard-planning = Planning\u2026
dashboard-applying = Applying\u2026
dashboard-vpn-apply = Apply VPN settings
dashboard-vpn-applied = VPN settings applied at generation { $generation }.
dashboard-plan-summary = Generation { $from } \u2192 { $to }
dashboard-plan-empty = No configuration changes would be made.
dashboard-plan-tunnels = Tunnels torn down: { $tunnels }.
dashboard-plan-ready = VPN plan ready for review.
dashboard-open-network = Open full network settings
dashboard-diagnostics-title = Network diagnostics
dashboard-diagnostics-unavailable = Diagnostics are not available yet. Refresh the node status.
dashboard-port-status = Listen port
dashboard-port-listening = Listening on { $address }
dashboard-port-unbound = No UDP transport is bound
dashboard-udp-peers = { $count } UDP peers
dashboard-nat-status = NAT traversal
dashboard-nat-direct = Working directly with { $count } live paths
dashboard-nat-relay = Using relay paths for { $count } peers
dashboard-nat-waiting = Waiting for a peer to connect
dashboard-reachability = Peer reachability
dashboard-reachability-no-contacts = No contacts yet. Copy your pairing link or add a contact to start.
dashboard-reachability-peers = { $peers } peers reachable across { $paths } paths
dashboard-reachability-empty = No reachable peers right now
dashboard-open-diagnostics = Open diagnostics
dashboard-open-setup = Open setup wizard
chat-presence-online = { $count } peers online
chat-presence-offline = No peers online
chat-typing-self = Drafting a message to { $destination }\u2026
chat-your-peer = your peer
chat-search-label = Search conversation history
chat-search-placeholder = Search messages, contacts, or links
chat-search-clear = Clear search
chat-search-empty = No messages match your search.
chat-conversations = Conversations
chat-conversations-all = All conversations
chat-open-conversation = Open conversation with { $name }
chat-log-label = Message history
chat-you = You
chat-message-label = Message from { $sender }
chat-reply = Reply
chat-reply-aria = Reply to { $sender }
chat-reply-cancel = Cancel reply
chat-replying-to = Replying to: { $text }
chat-message-fallback = earlier message
chat-status-queued = Queued
chat-status-sent = Sent
chat-status-delivered = Delivered
chat-status-read = Read
chat-status-received = Received
chat-status-failed = Failed
chat-composer-title = New message
chat-file-pick = Attach files
chat-dropzone = Drag and drop files here, or press Enter to choose files
chat-attachment-limit = You can attach up to 8 files at a time.
chat-file-too-large = This file exceeds the { $max } attachment limit.
chat-uploading = Uploading { $progress }%
chat-upload-progress = Upload progress for { $name }
chat-upload-failed = File sharing failed. Check the daemon connection and try again.
chat-share-failed = The daemon did not return a share link.
chat-file-shared = { $name } is ready to share.
chat-attachment-remove = Remove { $name }
chat-attachment-remove-label = Remove
chat-copy-link = Copy share link for { $name }
chat-shared-files-title = Shared files
chat-image-alt = Preview of { $name }
chat-unnamed-file = Unnamed file
error-daemon-unreachable = Cannot reach the local quantlinks daemon. Start netd for this state directory, then retry.
error-session-rejected = The local session was rejected. Reopen the launch link or restart netd to get a fresh session.
error-api-mismatch = The daemon does not expose this action. Update the app and daemon to matching versions.
error-timeout = The request timed out. Check that the daemon is responsive, then try again.
error-bad-response = The daemon returned an unreadable response. Run diagnostics to check the service version.
error-permission = Permission denied. Check the state directory ownership and keystore access.
error-generic = Something went wrong while talking to the daemon. Open diagnostics for a health check and recent logs.
chat-status-transmitted = Transmitted
chat-status-relay-queued = Relay queued
chat-status-expired = Expired
deep-link-contact-loaded = Pairing link loaded. Review the name and add the contact.
deep-link-invalid-contact = This pairing link is invalid or malformed.
deep-link-share-loaded = Share link loaded for { $id }.
validation-contact-endpoint = Pairing link endpoint must be a 32-character lowercase hex mesh identifier.
chat-file-endpoint-missing = This contact has no mesh endpoint yet. Add the contact from a fresh pairing link or QR code that includes the endpoint, then send the file.
chat-transfer-progress = Transferring { $progress }%
chat-file-ready = Ready to send
chat-file-link-label = Shared file { $name }
chat-file-preview-loading = Loading file preview\u2026
chat-file-preview-failed = The file could not be loaded from this node.
chat-file-preview-retry = Retry
chat-file-preview-unavailable = No inline preview for this file type. Download it instead.
chat-file-download = Download { $name }
setup-step-network = Network and protection
setup-network-mode = Network mode
setup-network-mode-internet = Online \u2014 NAT traversal and peer discovery
setup-network-mode-lan = LAN only \u2014 local mesh, no public discovery
setup-network-mode-constrained = Constrained \u2014 field/radio defaults
setup-network-mode-hint = Choose a starting profile. Preset, NAT traversal, and discovery update together and remain editable.
setup-review-toml-hint = The exact configuration patch is available for review. Nothing changes until you plan and confirm.
dashboard-throughput-sampled = Sampled from daemon byte counters
dashboard-throughput-measuring = Measuring\u2026
dashboard-throughput-measuring-detail = Waiting for a second counter sample
dashboard-throughput-unavailable = Throughput unavailable
dashboard-vpn-applied-state = Applied
dashboard-vpn-unknown = Unknown
dashboard-vpn-pending-state = Pending changes \u2014 apply to save them.
dashboard-vpn-clean-state = No pending VPN changes.
dashboard-port-hint = UDP messaging transport is bound and ready for peer frames.
dashboard-port-unbound-hint = Bind a messaging UDP transport in Settings or check the transport configuration.
dashboard-nat-hint = If peers cannot connect directly, review NAT traversal and peer discovery in Setup.
dashboard-reachability-hint = Share a pairing link or add a contact in Contacts to reach a peer.
chat-contact-online = Online
chat-contact-offline = Offline
chat-contact-unknown = Presence unknown
chat-transfer-complete = Transfer complete
pairing-accept-title = Pairing link ready
pairing-accept-intro = Review this identity hint before adding. Pairing links are unverified hints and grant no capabilities.
pairing-claimed-name = Claimed name
pairing-peer = Peer identifier
pairing-endpoint = Mesh endpoint
pairing-endpoint-present = Included
pairing-endpoint-missing = Not included \u2014 request a fresh link before sharing files
pairing-accept-button = Add contact
pairing-dismiss = Dismiss
pairing-dismissed = Pairing link dismissed.

nav-more = More
setup-advanced = Advanced
setup-network-simple-intro = Choose how this node should connect. Storage, presets, and VPN details stay under Advanced.
overview-technical-details = Technical details
network-plan-technical = Technical impact
connection-direct-help = A direct path to a peer is up.
connection-relay-help = Traffic is using a relay because a direct path is not available.
connection-degraded-help = The node is reachable, but some paths or checks need attention.
connection-blocked-help = The node cannot reach peers. Open Diagnostics or check that the app is running.

nav-messages = Messages
messages-title = Messages
messages-description = Read and send encrypted messages, files, and receipts with each contact.
chat-unread-count = { $count } unread
chat-no-preview = No messages yet
chat-byte-count = { $used } / { $max } bytes
chat-enter-hint = Enter sends. Shift+Enter adds a new line.
chat-advanced = Advanced
chat-details = Conversation details
chat-details-all = Select a conversation to see peer, path, and mesh details.
chat-peer-name = Peer
chat-peer-id = Peer identifier
chat-peer-verified = Verified contact
chat-peer-unverified = Unverified or unknown peer
chat-contact-presence = Presence
chat-path-rtt = Live path RTT { $value } ms
chat-path-none = No live path RTT yet
chat-mesh-hops = Mesh path { $hops } hops via { $next }
chat-mesh-none = No mesh path recorded yet
chat-open-contact = Open contact
chat-queue-depth = Queue { $count }
chat-airtime = Airtime { $value }\u2030
chat-duty-cycle-ok = Duty cycle OK
chat-duty-cycle-blocked = Duty cycle exceeded
chat-radio-status = Radio
chat-settings-link = Open radio and messaging settings
diagnostics-radio-attached = Radio attached
diagnostics-radio-tx = Radio TX frames
diagnostics-radio-rx = Radio RX frames
diagnostics-radio-tx-errors = Radio TX errors
diagnostics-radio-rx-dropped = Radio RX dropped
messages-too-long = This message exceeds the 64 KiB limit.

shutdown-button = Shutdown and exit
shutdown-button-aria = Shut down all Quantlinks apps and close this tab
shutdown-button-hint = Stop every running Quantlinks app, restore host network state, and close this tab after shutdown completes.
shutdown-progress = Shutting down all Quantlinks apps\u2026
shutdown-incomplete = Not all Quantlinks apps could be stopped.
shutdown-timeout = Timed out waiting for Quantlinks apps to stop.
shutdown-complete = All Quantlinks apps are shut down.
shutdown-complete-hint = You can close this tab now.
shutdown-complete-title = Quantlinks shut down
diagnostics-telemetry-fields-required = Enter at least one public field when public publication is enabled.

connection-state-explain = Why this status
connection-state-source = Derived from active peers, live paths, duty-cycle compliance, and tunnel settings. Change routing in Connect or Network.
dashboard-port-bind-default = Use default UDP transport
dashboard-port-bind-staged = Default UDP transport staged; review and apply it in Network (transport changes require a netd restart).
privacy-open-settings = Review in Settings
resolver-card = Resolver and DNS
resolver-intro = Configure the tunnel DNS mode, local DNS stub, and upstream resolver.
resolver-vpn-dns-mode = Tunnel DNS mode
resolver-stub-enabled = Enable local DNS stub
resolver-stub-listen = Stub listen address
resolver-upstream = Upstream resolver
diagnostics-confirm-repair-required = Check "I confirm doctor repair may modify host network state" before repairing.
diagnostics-doctor-repaired = Network repair completed.
nav-workloads = Workloads
nav-policy-resilience = Policy & Resilience
section-status-desc = Current state reported by the daemon.
section-controls-desc = Primary controls for this task.
section-config-desc = Effective configuration values and where they came from.
section-sharing-desc = Optional sharing and sync tools, collapsed until you need them.
section-advanced-desc = Lower-frequency and expert options, collapsed until opened.
section-advanced-danger-title = Advanced and destructive actions
section-danger-desc = Changes here can interrupt connectivity or undo host network state. Review carefully.
section-workloads-desc = Supervised transfer, site, media, and plugin workloads with lifecycle state and accounting.
relay-section-title = Routing, relay, and VPN
relay-section-desc = Understand why relay paths are used and change routing or saved profiles.
relay-explanation = Relay mode forwards encrypted traffic through another reachable peer when a direct path is unavailable. Allow relay paths in routing settings if you want this node to relay for others; choose the Anonymous preset or enable garlic routing for privacy routing. Existing active peers without a direct path show Relay until a direct path appears.
relay-open-settings = Open relay settings
relay-controls-title = Relay routing controls
relay-controls-desc = Change relay and routing profile settings here; changes apply directly when selected.
relay-profile-label = Default routing profile
relay-profile-hint = Direct multipath prefers direct paths; compact spanning mesh uses relays; garlic mixnet adds privacy hops; constrained parcel serves E0 links.
relay-allow-label = Allow relay paths
relay-allow-hint = Lets traffic use relay peers when a direct path is not available and lets this node forward relay traffic.
relay-garlic-label = Allow garlic mixnet
relay-garlic-hint = Enables privacy-routed garlic paths. Requires Allow relay paths.
relay-staged = Relay routing applied.
relay-current-state = Current connection: { $state }
relay-state-reason = Why: { $reason }
connection-reason-direct = a direct peer path or live tunnel is available.
connection-reason-relay = no direct path is available, so traffic uses relay paths or an active tunnel.
connection-reason-degraded = duty-cycle compliance or a subsystem check needs attention.
connection-reason-blocked = no active peer, path, or tunnel is available.
connection-why-title = Why this connection state
diagnostics-connectivity-title = Connectivity diagnostics
diagnostics-connectivity-desc = Radio modem, mesh paths, constrained transfers, and fast-path tunnel counters.
diagnostics-privacy-title = Privacy and telemetry
diagnostics-privacy-desc = Review telemetry consent and whether public ingest is running. Consent is off by default and persists until revoked.
diagnostics-support-title = Support, leak test, and repair
diagnostics-support-desc = Run containment checks, inspect or repair host networking, and exchange scoped support bundles.
diagnostics-advanced-title = Advanced: logs, metrics, and updates
diagnostics-advanced-desc = Bounded logs, link budgets, aggregate metrics, probes, and signed release updates.
connect-intent-title = Current connection intent
connect-intent-desc = The daemon's active preset and derived connection state before you choose a change.
connect-routing-card = Routing capabilities
connect-routing-desc = Routing profile and relay capabilities implied by the selected preset. Review them in Network before applying.
connect-routing-link = Open network routing controls
messages-inbox-title = Inbox and conversation
messages-inbox-desc = Pick a conversation, read its thread, and search message history.
messages-composer-desc = Write a message and attach files for the selected destination.
messages-details-desc = Contact verification and presence for the selected conversation. Network and radio details stay on Diagnostics.
messages-shared-files-desc = Files sent in this session with their transfer state and share links.
chat-shared-files-empty = No shared files in this session yet.
settings-section-identity-title = Identity and node
settings-section-identity-desc = Node role, display name, and intent preset.
settings-section-network-title = Network and messaging transport
settings-section-network-desc = Listener ports, peer limits, discovery, UDP/radio transport, and contribution limits.
settings-section-dns-title = DNS and resolver
settings-section-dns-desc = Tunnel DNS mode, local DNS stub, upstream resolver, and DNS blocklists.
settings-section-routing-title = Routing, VPN, and security
settings-section-routing-desc = Path selection, relay and mixnet capability, VPN tunnel behavior, kill switch, and routes.
settings-section-advanced-title = Advanced: storage, radio, plugins, telemetry, crypto, and secrets
settings-section-advanced-desc = Lower-frequency settings such as storage, radio hardware, plugins, telemetry ingest, cryptography, and key handles.
settings-staged-title = Apply staged changes
settings-staged-desc = Edits stay staged here until you apply them.
settings-staged-none = No staged settings changes. Edit a setting above, then apply.
settings-staged-count = { $count } staged changes
settings-staged-change = { $key }: { $old } \u2192 { $new }
settings-staged-plan = Plan staged changes
settings-staged-apply = Apply staged changes
settings-staged-discard = Discard staged changes
settings-staged-discarded = Staged settings changes discarded.
settings-staged-open = Review in Network
settings-staged-plan-ready = Staged settings plan ready. Confirm the plan before applying.
settings-restart-required = Requires a daemon restart
settings-restart-hint = This change takes effect after the daemon restarts.
settings-staged-plan-missing = Stage at least one setting before planning.
settings-staged-confirm = I reviewed the staged plan and confirm applying it.
docs-group-start = Getting started
docs-group-day-to-day = Everyday tasks
docs-group-network = Network and routing
docs-group-operations = Operations
docs-group-reference = Controls and reference
routing-profile-direct-multipath = Direct multipath (Profile A)
routing-profile-compact-spanning-mesh = Compact spanning mesh (Profile B)
routing-profile-garlic-mixnet = Garlic mixnet (Profile C)
routing-profile-constrained-parcel = Constrained parcel (Profile D)
workloads-title = Workloads
policy-resilience-title = Policy & Resilience
github-link-label = GitHub repository
github-link-aria = Open the quantlinks repository on GitHub
workload-actions = Actions
workload-action-start = Start
workload-action-stop = Stop
workload-action-restart = Restart
workload-action-confirm = I confirm start, stop, and restart actions for this workload section.
workload-action-aria-start = Start workload { $id }
workload-action-aria-stop = Stop workload { $id }
workload-action-aria-restart = Restart workload { $id }
workload-action-required = Confirm workload lifecycle actions before continuing.
workload-action-done = Workload { $id }: { $action } requested ({ $state }).
workloads-other-title = Other supervised workloads
workloads-other-desc = Tunnel, request, and other supervised workloads with lifecycle controls.
transfer-start-title = Start a transfer
transfer-start-desc = Send a verified resumable resource to a contact's mesh endpoint and track it here.
transfer-destination-label = Destination mesh endpoint
transfer-destination-placeholder = 32-character lowercase hex endpoint id
transfer-payload-label = Text payload
transfer-file-label = Or choose a file
transfer-start-button = Start transfer
transfer-start-required = Enter a valid 32-character destination endpoint and a payload or file.
transfer-started = Transfer { $id } started for { $bytes } bytes.
transfer-current-title = Active resource transfers
transfer-current-empty = No resource transfers are active.
site-host-title = Host and share a site
site-host-desc = Publish a p2p:// site descriptor and share it through the local gateway at /p2p/<site>/.
site-host-target-label = Site path or alias
site-host-target-placeholder = e.g. notes or /srv/site
site-host-label-label = Display label (optional)
site-host-expiry-label = Share expiry in seconds (0 = never)
site-host-button = Host and create share link
site-host-required = Enter a site target before hosting.
site-hosted = Site share link created: p2p://share/{ $id }
site-links-title = Hosted site links
site-links-empty = No site share links yet.
site-gateway-link = Gateway URL: { $url }
media-control-title = Media and call controls
media-control-desc = Enable push-to-talk or one-way video and apply the media configuration.
media-ptt-label = Enable push-to-talk voice
media-video-label = Enable one-way live video
media-fps-label = Maximum video FPS
media-bitrate-label = Maximum video bitrate (bps)
media-stage-button = Apply media settings
media-settings-staged = Media settings staged; review and apply the configuration in Network.
media-invalid = Check the media FPS and bitrate values.
chat-transport-title = Manual transport exchange
chat-transport-desc = Drain queued frames or ingest supplied transport frames when automatic exchange is unavailable.
chat-transport-max-label = Maximum frames to drain
chat-transport-transmit = Transmit queued frames
chat-transport-transmitted = Drained { $frames } frame(s); { $remaining } remaining.
chat-transport-frames-label = Inbound frames JSON
chat-transport-frames-placeholder = [{"message_id":"msg-1","source":"alpha","destination":"beta","envelope":"e3","bytes":[]}]
chat-transport-ingest = Ingest frames
chat-transport-ingested = Accepted { $accepted }, received { $received }, relayed { $relayed }, rejected { $rejected }.
chat-transport-invalid = Enter a JSON array of message frames.
media-stage-help = Media controls stage a configuration proposal; nothing changes until the plan is confirmed and applied in Network.
workload-actions-help = Start, stop, and restart actions require the section confirmation checkbox and call the daemon workload supervisor.
transfer-start-help = Outbound resource transfers are chunked and resumable on constrained links and appear in Diagnostics resource transfers.
site-host-help = Site share links are local p2p:// descriptors; serve site manifests through the local gateway and control the site workload here.
github-link-help = The GitHub repository link opens the project source, issues, discussions, and releases in your browser.
network-apply-card = Apply configuration
media-settings-applied = Media settings applied.

owner-access-title = Owner approval and services
owner-access-intro = Applies owner-signed pairing approvals, revocations, service key enrollment, and remote invitations. The owner private key stays in the protected keystore and unlocks only with the entered passphrase.
owner-access-passphrase = Owner key passphrase
owner-access-grant = Grant (capability:kind[:resource])
owner-access-days = Grant lifetime in days
owner-access-revoke-id = Grant identifier to revoke
owner-access-mailbox = Service mailbox
owner-access-endpoint = Remote listen or invitation endpoint
owner-access-refresh = Refresh status
owner-access-pending = Pending pairing requests
owner-access-pending-loaded = Pending requests refreshed
owner-access-approve = Approve pairing
owner-access-deny = Deny
owner-access-services = List service keys
owner-access-remote-status = Remote listener status
owner-access-revoke = Revoke grant
owner-access-enroll-service = Enroll service key
owner-access-invite = Create remote invitation
owner-access-enable-remote = Enable remote listener
owner-access-disable-remote = Disable remote listener
`,fr:`# Machine-generated translation; pending human review.
# quantlinks control plane UI catalog (fr)
app-title = Quantlinks
skip-content = Aller au contenu principal
nav-label = Navigation principale
nav-overview = Vue d\u2019ensemble
nav-connect = Connexion
nav-peers-requests = Contacts locaux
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
notice-dismiss = Fermer le message
help-link-aria = Ouvrir l\u2019aide pour { $control }
loading = Chargement\u2026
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
overview-intro = V\xE9rifiez la connexion, ajoutez des contacts et consultez le n\u0153ud en un coup d\u2019\u0153il.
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
peers-title = Contacts locaux
peers-intro = Ajoutez des personnes avec un lien d\u2019appairage ou un QR code. Les demandes d\u2019autorisation d\u2019application apparaissent ci-dessous lorsqu\u2019un autre n\u0153ud demande l\u2019acc\xE8s.
peers-summary-card = R\xE9sum\xE9 des pairs
requests-title = Bo\xEEte de r\xE9ception des d\xE9l\xE9gations
requests-intro = Examinez l\u2019effet, la cha\xEEne de provenance et la port\xE9e avant d\u2019accorder l\u2019autorit\xE9. L\u2019examen d\u2019une demande ne r\xE9v\xE8le jamais de jeton brut.
requests-empty = Aucune demande d\u2019autorisation d\u2019application.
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
network-kill-switch-on = Coupe-circuit activ\xE9.
network-kill-switch-off = Coupe-circuit d\xE9sactiv\xE9.
network-emergency-card = Arr\xEAt d\u2019urgence
network-emergency-stop = Arr\xEAt d\u2019urgence
network-emergency-confirm = Je confirme que l\u2019arr\xEAt d\u2019urgence peut d\xE9monter les tunnels et restaurer le r\xE9seau h\xF4te.
network-emergency-complete = Arr\xEAt d\u2019urgence termin\xE9.
network-emergency-incomplete = Arr\xEAt d\u2019urgence termin\xE9 avec des \xE9tapes incompl\xE8tes.
network-plan-card = Planifier et appliquer la configuration
network-plan-diff = Correctif TOML de configuration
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
messages-sent = Message mis en file. Il sera envoy\xE9 d\xE8s que vous serez connect\xE9.
messages-empty = Aucun message pour le moment. Ajoutez un contact, puis envoyez un premier message.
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
setup-step-role = Terminer la configuration guid\xE9e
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
people-link-unavailable = Votre lien d\u2019appairage n\u2019est pas encore pr\xEAt. Attendez la fin du d\xE9marrage du n\u0153ud, puis copiez le lien ou scannez le QR code.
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
contact-profile-label = Profil de contact pour { $name }
contact-profile-title = Profil
contact-profile-peer-label = Identifiant du pair
contact-services-title = Services sign\xE9s
contact-services-empty = Aucun descripteur de service sign\xE9 annonc\xE9 pour l\u2019instant.
contact-services-refresh = Actualiser les services
contact-services-refresh-action = Actualiser les services pour { $name }
contact-services-refreshed = Descripteurs de service actualis\xE9s pour { $name }.
contact-services-none = Aucun descripteur de service sign\xE9 trouv\xE9 pour { $name }.
contact-service-signed = Signature v\xE9rifi\xE9e \xB7 s\xE9q. { $sequence }
contact-service-expires = Expire le { $date }
contact-service-verified = V\xE9rifi\xE9
service-kind-chat = Discussion
service-kind-file-transfer = Transfert de fichiers
service-kind-site = Site web
service-kind-media = M\xE9dia
service-kind-vpn = R\xE9seau priv\xE9
service-kind-plugin = Module
service-kind-gateway = Passerelle
service-kind-other = Service r\xE9seau
safety-calculating = Calcul du num\xE9ro de s\xE9curit\xE9\u2026
safety-unavailable = Num\xE9ro de s\xE9curit\xE9 indisponible dans ce contexte.
safety-local-missing = Ajoutez un identifiant local avant de comparer.
safety-number-label = Num\xE9ro de s\xE9curit\xE9
safety-your-number-label = Votre num\xE9ro de s\xE9curit\xE9
safety-your-number-explainer = Partagez ce num\xE9ro par un canal s\xE9par\xE9 pour qu\u2019un contact puisse le comparer au num\xE9ro de s\xE9curit\xE9 affich\xE9 sur sa fiche de contact pour vous. Il est d\xE9riv\xE9 de votre identifiant de point de terminaison de maillage et n\u2019est qu\u2019une aide locale \xE0 la v\xE9rification.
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

nav-setup = Configuration
setup-wizard-title = Configuration guid\xE9e
setup-wizard-intro = Cr\xE9ez l\u2019identit\xE9 de votre n\u0153ud, choisissez des valeurs par d\xE9faut intelligentes et connectez-vous en quelques \xE9tapes. Rien n\u2019est appliqu\xE9 avant la validation du plan.
setup-progress-step = \xC9tape { $step } sur { $total }
setup-step-identity = Identit\xE9 du n\u0153ud
setup-step-storage = Stockage et r\xE9seau
setup-step-vpn = VPN et protection
setup-step-review = V\xE9rifier et connecter
setup-step-done = Vous \xEAtes pr\xEAt
setup-identity-intro = Votre d\xE9mon cr\xE9e et conserve automatiquement son identit\xE9 post-quantique dans le magasin de cl\xE9s du syst\xE8me ou son stockage de secours prot\xE9g\xE9. Cet assistant choisit uniquement un nom d\u2019affichage ; les cl\xE9s priv\xE9es n\u2019entrent jamais dans l\u2019interface ni dans les fichiers de configuration.
setup-identity-pending = En attente de l\u2019identit\xE9 locale signal\xE9e par le d\xE9mon
setup-key-status = \xC9tat du chiffrement
setup-key-ready = Suite post-quantique active
setup-key-pending = V\xE9rification de la suite
setup-display-name = Nom d\u2019affichage
setup-display-name-hint = Visible par les contacts avec qui vous partagez votre lien d\u2019appairage.
setup-node-key-handle = R\xE9f\xE9rence de cl\xE9 du n\u0153ud
setup-user-key-handle = R\xE9f\xE9rence d\u2019identit\xE9 utilisateur
setup-key-handle-hint = Une r\xE9f\xE9rence de magasin de cl\xE9s comme keystore:node-identity. Les cl\xE9s brutes sont refus\xE9es.
setup-generate-keys = G\xE9n\xE9rer de nouvelles r\xE9f\xE9rences de cl\xE9s
setup-keys-generated = Nouvelles r\xE9f\xE9rences de cl\xE9s g\xE9n\xE9r\xE9es. Elles prennent effet \xE0 l\u2019application du plan.
setup-key-custody-note = Ces r\xE9f\xE9rences de magasin de cl\xE9s sont r\xE9solues par le d\xE9mon. L\u2019interface ne re\xE7oit jamais de mat\xE9riel de cl\xE9.
setup-next = Suivant
setup-back = Retour
setup-storage-intro = Choisissez l\u2019emplacement des messages en d\xE9p\xF4t-relais. Le r\xE9pertoire d\u2019\xE9tat du n\u0153ud reste sous le contr\xF4le du d\xE9mon.
setup-storage-location = Chemin de stockage
setup-storage-hint = Un r\xE9pertoire inscriptible pour les messages en attente et les m\xE9tadonn\xE9es de fichiers.
setup-state-dir = R\xE9pertoire d\u2019\xE9tat du n\u0153ud
setup-state-dir-unknown = Non signal\xE9 par les diagnostics
setup-smart-defaults = Valeurs par d\xE9faut intelligentes
setup-smart-defaults-value = Transfert fibre 10 Gbps, travers\xE9e NAT automatique et d\xE9couverte des pairs activ\xE9es
setup-preset-hint = Transfert rapide est optimis\xE9 pour la fibre 10 Gbps avec QUIC multipath direct.
setup-nat = Travers\xE9e NAT automatique
setup-nat-hint = Les chemins assist\xE9s par relais aident les pairs derri\xE8re un routeur \xE0 se connecter sans redirection de port.
setup-discovery = D\xE9couverte des pairs
setup-discovery-hint = Trouver des pairs joignables via le service de d\xE9couverte superpos\xE9 sur les liens haut d\xE9bit.
setup-vpn-intro = Activez le tunnel superpos\xE9 pour acheminer le trafic en priv\xE9. Le tunnel fractionn\xE9 garde le trafic local direct ; le tunnel complet fait tout passer par le r\xE9seau superpos\xE9.
setup-routing-hint = Le tunnel fractionn\xE9 n\u2019achemine que les plages choisies ; le tunnel complet envoie tout le trafic lorsque le VPN est activ\xE9.
setup-review-intro = V\xE9rifiez la configuration g\xE9n\xE9r\xE9e et son diff typ\xE9. L\u2019application utilise la g\xE9n\xE9ration attendue et exige une confirmation explicite.
setup-review-summary = R\xE9sum\xE9 de la configuration
setup-review-toml = Correctif de configuration g\xE9n\xE9r\xE9
setup-plan = Planifier la configuration
setup-plan-ready = Plan de configuration pr\xEAt \xE0 v\xE9rifier.
setup-confirm = J\u2019ai v\xE9rifi\xE9 le plan de configuration et je veux l\u2019appliquer.
setup-apply = Appliquer et connecter
setup-applied = Configuration appliqu\xE9e \xE0 la g\xE9n\xE9ration { $generation }. Votre n\u0153ud est pr\xEAt.
setup-done-intro = Votre identit\xE9, votre stockage, votre r\xE9seau et vos pr\xE9f\xE9rences VPN sont enregistr\xE9s. Partagez votre lien d\u2019appairage ou ouvrez la discussion pour envoyer votre premier message et fichier.
setup-invite-title = Partagez votre lien d\u2019appairage
setup-invite-intro = Un clic copie un lien de contact p2p:// ; le code QR permet \xE0 un autre appareil de vous ajouter sans saisir de cl\xE9s ni de points de terminaison.
setup-invite-link = Votre lien d\u2019appairage
setup-invite-qr-alt = Code QR contenant votre lien d\u2019appairage p2p
setup-invite-qr-unavailable = Ce lien d\u2019appairage est trop long pour le code QR int\xE9gr\xE9. Copiez plut\xF4t le lien.
setup-copy-failed = L\u2019acc\xE8s au presse-papiers est indisponible. S\xE9lectionnez le lien et copiez-le manuellement.
setup-open-chat = Ouvrir la discussion
setup-open-dashboard = Ouvrir le tableau de bord
setup-restart = Relancer la configuration
setup-restarted = Brouillon de configuration r\xE9initialis\xE9 aux valeurs par d\xE9faut.
setup-open-wizard = D\xE9marrer la configuration guid\xE9e
setup-validation-name = Saisissez un nom d\u2019affichage de 1 \xE0 64 caract\xE8res imprimables.
setup-validation-node-key = La r\xE9f\xE9rence de cl\xE9 du n\u0153ud doit ressembler \xE0 keystore:node-identity.
setup-validation-user-key = La r\xE9f\xE9rence d\u2019identit\xE9 utilisateur doit ressembler \xE0 keystore:user-identity.
setup-validation-storage = Saisissez un chemin de stockage imprimable sans caract\xE8res de contr\xF4le.
contact-link-qr-alt = Code QR contenant votre lien de contact p2p
contact-link-qr-unavailable = Ce lien de contact est trop long pour un code QR ; copiez le lien \xE0 la place.
dashboard-title = Tableau de bord de connexion
dashboard-intro = \xC9tat de connexion en direct, nombre de pairs, latence, d\xE9bit et sant\xE9 du chiffrement depuis l\u2019API de gestion locale.
dashboard-connection = Connexion
dashboard-peers = Pairs actifs
dashboard-peers-detail = Pairs avec sessions actives
dashboard-latency = Latence
dashboard-idle = Inactif
dashboard-no-paths = Aucun chemin actif mesur\xE9
dashboard-best-rtt = Meilleur { $value }
dashboard-throughput = D\xE9bit en direct
dashboard-throughput-estimated = Estim\xE9 \xE0 partir du transfert actif
dashboard-throughput-live = \xC9chantillonn\xE9 depuis les m\xE9triques de chemin
dashboard-encryption = Sant\xE9 du chiffrement
dashboard-healthy = Sain
dashboard-attention = \xC0 v\xE9rifier
dashboard-suite-detail = Suite { $suite } \xB7 \xE9tat { $state }
dashboard-tunnel = Tunnel VPN
dashboard-tunnel-none = Aucun tunnel ouvert
dashboard-tunnel-value = { $attached } sur { $total } attach\xE9s
dashboard-kill-switch-on = Coupure d\u2019urgence activ\xE9e
dashboard-kill-switch-off = Coupure d\u2019urgence d\xE9sactiv\xE9e
dashboard-tunnel-healthy = Tunnel attach\xE9
dashboard-tunnel-idle = Tunnel en veille
dashboard-post-quantum = Chiffrement post-quantique
dashboard-vpn-on = VPN activ\xE9
dashboard-vpn-off = VPN d\xE9sactiv\xE9
dashboard-vpn-title = Contr\xF4les VPN et superpos\xE9s
dashboard-vpn-intro = Activez le tunnel superpos\xE9 et choisissez le routage du trafic. Les modifications sont planifi\xE9es et exigent une confirmation avant application.
dashboard-vpn-enable = VPN superpos\xE9 activ\xE9
dashboard-vpn-enable-hint = Achemine le trafic pris en charge via la superposition chiffr\xE9e de pairs.
dashboard-vpn-routing-mode = Mode de routage
dashboard-vpn-split = Tunnel fractionn\xE9
dashboard-vpn-full = Tunnel complet
dashboard-vpn-exit-node = N\u0153ud de sortie
dashboard-vpn-exit-auto = Automatique (meilleur chemin)
dashboard-vpn-exit-note = Choisissez un contact dont le point de terminaison de maillage est connu comme n\u0153ud de sortie VPN, ou laissez Auto pour que le d\xE9mon choisisse.
dashboard-vpn-dns-mode = Mode DNS
dashboard-vpn-dns-disabled = DNS du tunnel d\xE9sactiv\xE9
dashboard-vpn-dns-local = DNS local fractionn\xE9
dashboard-vpn-dns-remote = DNS distant du tunnel
dashboard-vpn-dns-disabled-note = Le DNS du tunnel est d\xE9sactiv\xE9 ; les requ\xEAtes DNS peuvent contourner le VPN. Choisissez un DNS de tunnel local ou distant.
dashboard-vpn-kill-switch = Coupure d\u2019urgence / blocage pare-feu
dashboard-vpn-firewall-note = Bloque le trafic hors tunnel lorsque le tunnel est coup\xE9.
dashboard-vpn-routes = Routes autoris\xE9es
dashboard-vpn-routes-placeholder = CIDR s\xE9par\xE9s par des virgules, p. ex. 10.0.0.0/8
dashboard-vpn-routes-note = Pr\xE9fixes de superposition ou de tunnel fractionn\xE9 uniquement. Les routes par d\xE9faut comme 0.0.0.0/0 ou ::/0 ne sont pas autoris\xE9es ; utilisez le tunnel complet.
dashboard-vpn-routes-default-route = La route par d\xE9faut { $route } n\u2019est pas autoris\xE9e dans les routes autoris\xE9es. Utilisez le tunnel complet.
dashboard-vpn-plan = Planifier les changements VPN
dashboard-planning = Planification\u2026
dashboard-applying = Application\u2026
dashboard-vpn-apply = Appliquer les param\xE8tres VPN
dashboard-vpn-applied = Param\xE8tres VPN appliqu\xE9s \xE0 la g\xE9n\xE9ration { $generation }.
dashboard-plan-summary = G\xE9n\xE9ration { $from } \u2192 { $to }
dashboard-plan-empty = Aucune modification de configuration ne serait effectu\xE9e.
dashboard-plan-tunnels = Tunnels coup\xE9s : { $tunnels }.
dashboard-plan-ready = Plan VPN pr\xEAt \xE0 v\xE9rifier.
dashboard-open-network = Ouvrir tous les param\xE8tres r\xE9seau
dashboard-diagnostics-title = Diagnostics r\xE9seau
dashboard-diagnostics-unavailable = Les diagnostics ne sont pas encore disponibles. Actualisez l\u2019\xE9tat du n\u0153ud.
dashboard-port-status = Port d\u2019\xE9coute
dashboard-port-listening = \xC9coute sur { $address }
dashboard-port-unbound = Aucun transport UDP li\xE9
dashboard-udp-peers = { $count } pairs UDP
dashboard-nat-status = Travers\xE9e NAT
dashboard-nat-direct = Fonctionne directement avec { $count } chemins actifs
dashboard-nat-relay = Utilise des chemins relais pour { $count } pairs
dashboard-nat-waiting = En attente d\u2019un pair
dashboard-reachability = Joignabilit\xE9 des pairs
dashboard-reachability-no-contacts = Aucun contact pour le moment. Copiez votre lien d\u2019appairage ou ajoutez un contact pour commencer.
dashboard-reachability-peers = { $peers } pairs joignables via { $paths } chemins
dashboard-reachability-empty = Aucun pair joignable pour le moment
dashboard-open-diagnostics = Ouvrir les diagnostics
dashboard-open-setup = Ouvrir l\u2019assistant de configuration
chat-presence-online = { $count } pairs en ligne
chat-presence-offline = Aucun pair en ligne
chat-typing-self = R\xE9daction d\u2019un message pour { $destination }\u2026
chat-your-peer = votre pair
chat-search-label = Rechercher dans l\u2019historique
chat-search-placeholder = Rechercher messages, contacts ou liens
chat-search-clear = Effacer la recherche
chat-search-empty = Aucun message ne correspond \xE0 votre recherche.
chat-conversations = Discussions
chat-conversations-all = Toutes les conversations
chat-open-conversation = Ouvrir la conversation avec { $name }
chat-log-label = Historique des messages
chat-you = Vous
chat-message-label = Message de { $sender }
chat-reply = R\xE9pondre
chat-reply-aria = R\xE9pondre \xE0 { $sender }
chat-reply-cancel = Annuler la r\xE9ponse
chat-replying-to = R\xE9ponse \xE0 : { $text }
chat-message-fallback = message pr\xE9c\xE9dent
chat-status-queued = En file
chat-status-sent = Envoy\xE9
chat-status-delivered = Remis
chat-status-read = Lu
chat-status-received = Re\xE7u
chat-status-failed = \xC9chec
chat-composer-title = Nouveau message
chat-file-pick = Joindre des fichiers
chat-dropzone = Glissez-d\xE9posez des fichiers ici ou appuyez sur Entr\xE9e pour les choisir
chat-attachment-limit = Vous pouvez joindre jusqu\u2019\xE0 8 fichiers \xE0 la fois.
chat-file-too-large = Ce fichier d\xE9passe la limite de { $max } pour les pi\xE8ces jointes.
chat-uploading = Envoi { $progress } %
chat-upload-progress = Progression de l\u2019envoi de { $name }
chat-upload-failed = Le partage de fichier a \xE9chou\xE9. V\xE9rifiez la connexion au d\xE9mon et r\xE9essayez.
chat-share-failed = Le d\xE9mon n\u2019a pas renvoy\xE9 de lien de partage.
chat-file-shared = { $name } est pr\xEAt \xE0 \xEAtre partag\xE9.
chat-attachment-remove = Retirer { $name }
chat-attachment-remove-label = Retirer
chat-copy-link = Copier le lien de partage de { $name }
chat-shared-files-title = Fichiers partag\xE9s
chat-image-alt = Aper\xE7u de { $name }
chat-unnamed-file = Fichier sans nom
error-daemon-unreachable = Impossible de joindre le d\xE9mon quantlinks local. D\xE9marrez netd pour ce r\xE9pertoire d\u2019\xE9tat, puis r\xE9essayez.
error-session-rejected = La session locale a \xE9t\xE9 refus\xE9e. Rouvrez le lien de lancement ou red\xE9marrez netd pour obtenir une nouvelle session.
error-api-mismatch = Le d\xE9mon n\u2019expose pas cette action. Mettez l\u2019application et le d\xE9mon \xE0 jour vers des versions compatibles.
error-timeout = La requ\xEAte a expir\xE9. V\xE9rifiez que le d\xE9mon r\xE9pond, puis r\xE9essayez.
error-bad-response = Le d\xE9mon a renvoy\xE9 une r\xE9ponse illisible. Lancez les diagnostics pour v\xE9rifier la version du service.
error-permission = Permission refus\xE9e. V\xE9rifiez le propri\xE9taire du r\xE9pertoire d\u2019\xE9tat et l\u2019acc\xE8s au magasin de cl\xE9s.
error-generic = Une erreur est survenue lors de l\u2019\xE9change avec le d\xE9mon. Ouvrez les diagnostics pour un contr\xF4le et les journaux r\xE9cents.
chat-status-transmitted = Transmis
chat-status-relay-queued = En file de relais
chat-status-expired = Expir\xE9
deep-link-contact-loaded = Lien d\u2019appairage charg\xE9. V\xE9rifiez le nom et ajoutez le contact.
deep-link-invalid-contact = Ce lien d\u2019appairage est invalide ou mal form\xE9.
deep-link-share-loaded = Lien de partage charg\xE9 pour { $id }.
validation-contact-endpoint = Le point de terminaison du lien d\u2019appairage doit \xEAtre un identifiant de maillage hexad\xE9cimal minuscule de 32 caract\xE8res.
chat-file-endpoint-missing = Ce contact n\u2019a pas encore de point de terminaison de maillage. Ajoutez-le \xE0 partir d\u2019un lien d\u2019appairage r\xE9cent ou d\u2019un code QR incluant le point de terminaison, puis envoyez le fichier.
chat-transfer-progress = Transfert { $progress } %
chat-file-ready = Pr\xEAt \xE0 envoyer
chat-file-link-label = Fichier partag\xE9 { $name }
chat-file-preview-loading = Chargement de l\u2019aper\xE7u du fichier\u2026
chat-file-preview-failed = Impossible de charger le fichier depuis ce n\u0153ud.
chat-file-preview-retry = R\xE9essayer
chat-file-preview-unavailable = Aucun aper\xE7u int\xE9gr\xE9 pour ce type de fichier. T\xE9l\xE9chargez-le \xE0 la place.
chat-file-download = T\xE9l\xE9charger { $name }
setup-step-network = R\xE9seau et protection
setup-network-mode = Mode r\xE9seau
setup-network-mode-internet = En ligne \u2014 travers\xE9e NAT et d\xE9couverte de pairs
setup-network-mode-lan = LAN uniquement \u2014 maillage local, sans d\xE9couverte publique
setup-network-mode-constrained = Contraint \u2014 valeurs par d\xE9faut terrain/radio
setup-network-mode-hint = Choisissez un profil de d\xE9part. Le pr\xE9r\xE9glage, la travers\xE9e NAT et la d\xE9couverte sont mis \xE0 jour ensemble et restent modifiables.
setup-review-toml-hint = Le correctif de configuration exact est disponible pour examen. Rien ne change avant la planification et la confirmation.
dashboard-throughput-sampled = \xC9chantillonn\xE9 depuis les compteurs d\u2019octets du d\xE9mon
dashboard-throughput-measuring = Mesure\u2026
dashboard-throughput-measuring-detail = En attente d\u2019un second \xE9chantillon de compteur
dashboard-throughput-unavailable = D\xE9bit indisponible
dashboard-vpn-applied-state = Appliqu\xE9
dashboard-vpn-unknown = Inconnu
dashboard-vpn-pending-state = Changements en attente \u2014 appliquez pour enregistrer.
dashboard-vpn-clean-state = Aucune modification VPN en attente.
dashboard-port-hint = Le transport UDP de messagerie est li\xE9 et pr\xEAt pour les trames des pairs.
dashboard-port-unbound-hint = Liez un transport UDP de messagerie dans Param\xE8tres ou v\xE9rifiez la configuration du transport.
dashboard-nat-hint = Si les pairs ne peuvent pas se connecter directement, v\xE9rifiez la travers\xE9e NAT et la d\xE9couverte de pairs dans Configuration.
dashboard-reachability-hint = Partagez un lien d\u2019appairage ou ajoutez un contact dans Contacts pour joindre un pair.
chat-contact-online = En ligne
chat-contact-offline = Hors ligne
chat-contact-unknown = Pr\xE9sence inconnue
chat-transfer-complete = Transfert termin\xE9
pairing-accept-title = Lien d\u2019appairage pr\xEAt
pairing-accept-intro = V\xE9rifiez cet indice d\u2019identit\xE9 avant de l\u2019ajouter. Les liens d\u2019appairage sont des indices non v\xE9rifi\xE9s et n\u2019accordent aucune capacit\xE9.
pairing-claimed-name = Nom d\xE9clar\xE9
pairing-peer = Identifiant de pair
pairing-endpoint = Point de terminaison maill\xE9
pairing-endpoint-present = Inclus
pairing-endpoint-missing = Non inclus \u2014 demandez un nouveau lien avant de partager des fichiers
pairing-accept-button = Ajouter le contact
pairing-dismiss = Ignorer
pairing-dismissed = Lien d\u2019appairage ignor\xE9.

nav-more = Plus
setup-advanced = Avanc\xE9
setup-network-simple-intro = Choisissez comment ce n\u0153ud doit se connecter. Le stockage, les pr\xE9r\xE9glages, le NAT et les d\xE9tails VPN restent sous Avanc\xE9.
overview-technical-details = D\xE9tails techniques
network-plan-technical = Impact technique
connection-direct-help = Un chemin direct vers un pair est \xE9tabli.
connection-relay-help = Le trafic passe par un relais, car aucun chemin direct n\u2019est disponible.
connection-degraded-help = Le n\u0153ud est joignable, mais certains chemins ou contr\xF4les demandent votre attention.
connection-blocked-help = Le n\u0153ud ne peut pas joindre de pairs. Ouvrez Diagnostics ou v\xE9rifiez que l\u2019application est en cours d\u2019ex\xE9cution.

nav-messages = Messages
messages-title = Messages
messages-description = Lisez et envoyez des messages chiffr\xE9s, des fichiers et des accus\xE9s avec chaque contact.
chat-unread-count = { $count } non lus
chat-no-preview = Aucun message pour le moment
chat-byte-count = { $used } / { $max } octets
chat-enter-hint = Entr\xE9e envoie. Maj+Entr\xE9e ajoute une nouvelle ligne.
chat-advanced = Avanc\xE9
chat-details = D\xE9tails de la conversation
chat-details-all = S\xE9lectionnez une conversation pour voir le pair, le chemin et le maillage.
chat-peer-name = Pair
chat-peer-id = Identifiant du pair
chat-peer-verified = Contact v\xE9rifi\xE9
chat-peer-unverified = Pair non v\xE9rifi\xE9 ou inconnu
chat-contact-presence = Pr\xE9sence
chat-path-rtt = RTT du chemin actif { $value } ms
chat-path-none = Aucun RTT de chemin actif pour le moment
chat-mesh-hops = Chemin mesh { $hops } sauts via { $next }
chat-mesh-none = Aucun chemin mesh enregistr\xE9
chat-open-contact = Ouvrir le contact
chat-queue-depth = File { $count }
chat-airtime = Temps d\u2019antenne { $value }\u2030
chat-duty-cycle-ok = Cycle de service OK
chat-duty-cycle-blocked = Cycle de service d\xE9pass\xE9
chat-radio-status = Radio
chat-settings-link = Ouvrir les param\xE8tres radio et messagerie
diagnostics-radio-attached = Radio attach\xE9e
diagnostics-radio-tx = Trames TX radio
diagnostics-radio-rx = Trames RX radio
diagnostics-radio-tx-errors = Erreurs TX radio
diagnostics-radio-rx-dropped = RX radio abandonn\xE9s
messages-too-long = Ce message d\xE9passe la limite de 64 Kio.

shutdown-button = Arr\xEAter et quitter
shutdown-button-aria = Arr\xEAter toutes les applications Quantlinks et fermer cet onglet
shutdown-button-hint = Arr\xEAte toutes les applications Quantlinks en cours d\u2019ex\xE9cution, restaure l\u2019\xE9tat r\xE9seau de l\u2019h\xF4te et ferme cet onglet une fois l\u2019arr\xEAt termin\xE9.
shutdown-progress = Arr\xEAt de toutes les applications Quantlinks\u2026
shutdown-incomplete = Toutes les applications Quantlinks n\u2019ont pas pu \xEAtre arr\xEAt\xE9es.
shutdown-timeout = D\xE9lai d\xE9pass\xE9 en attendant l\u2019arr\xEAt des applications Quantlinks.
shutdown-complete = Toutes les applications Quantlinks sont arr\xEAt\xE9es.
shutdown-complete-hint = Vous pouvez fermer cet onglet maintenant.
shutdown-complete-title = Quantlinks arr\xEAt\xE9
diagnostics-telemetry-fields-required = Saisissez au moins un champ public lorsque la publication publique est activ\xE9e.

connection-state-explain = Pourquoi cet \xE9tat
connection-state-source = D\xE9riv\xE9 des pairs actifs, des chemins actifs, de la conformit\xE9 du cycle de service et des param\xE8tres de tunnel. Modifiez le routage dans Connexion ou R\xE9seau.
dashboard-port-bind-default = Utiliser le transport UDP par d\xE9faut
dashboard-port-bind-staged = Transport UDP par d\xE9faut pr\xE9par\xE9 ; v\xE9rifiez et appliquez-le dans R\xE9seau (les modifications de transport n\xE9cessitent un red\xE9marrage de netd).
privacy-open-settings = V\xE9rifier dans Param\xE8tres
resolver-card = R\xE9solveur et DNS
resolver-intro = Configurez le mode DNS du tunnel, le stub DNS local et le r\xE9solveur amont.
resolver-vpn-dns-mode = Mode DNS du tunnel
resolver-stub-enabled = Activer le stub DNS local
resolver-stub-listen = Adresse d\u2019\xE9coute du stub
resolver-upstream = R\xE9solveur amont
diagnostics-confirm-repair-required = Cochez \xAB Je confirme que la r\xE9paration du docteur peut modifier l\u2019\xE9tat r\xE9seau de l\u2019h\xF4te \xBB avant de r\xE9parer.
diagnostics-doctor-repaired = R\xE9paration du r\xE9seau termin\xE9e.
nav-workloads = Charges de travail
nav-policy-resilience = Politique et r\xE9silience
section-status-desc = \xC9tat actuel signal\xE9 par le d\xE9mon.
section-controls-desc = Commandes principales pour cette t\xE2che.
section-config-desc = Valeurs de configuration effectives et leur origine.
section-sharing-desc = Outils facultatifs de partage et de synchronisation, repli\xE9s jusqu\u2019\xE0 leur ouverture.
section-advanced-desc = Options expertes et peu fr\xE9quentes, repli\xE9es jusqu\u2019\xE0 leur ouverture.
section-advanced-danger-title = Actions avanc\xE9es et destructrices
section-danger-desc = Les changements ici peuvent interrompre la connectivit\xE9 ou r\xE9tablir l\u2019\xE9tat r\xE9seau de l\u2019h\xF4te. V\xE9rifiez attentivement.
section-workloads-desc = Charges supervis\xE9es de transfert, site, m\xE9dia et greffon avec \xE9tat et comptabilit\xE9.
relay-section-title = Routage, relais et VPN
relay-section-desc = Comprendre l\u2019usage des chemins relais et modifier le routage ou les profils enregistr\xE9s.
relay-explanation = Le mode relais transmet le trafic chiffr\xE9 via un autre pair joignable lorsqu\u2019aucun chemin direct n\u2019est disponible. Autorisez les chemins relais dans les param\xE8tres de routage si ce n\u0153ud doit relayer pour d\u2019autres ; choisissez le pr\xE9r\xE9glage Anonyme ou le routage garlic pour un routage priv\xE9. Les pairs actifs sans chemin direct affichent Relais jusqu\u2019\xE0 l\u2019apparition d\u2019un chemin direct.
relay-open-settings = Ouvrir les param\xE8tres de relais
relay-controls-title = Contr\xF4les du routage relais
relay-controls-desc = Pr\xE9parez les changements de relais et de profil de routage, puis planifiez et appliquez-les avec le reste de la configuration.
relay-profile-label = Profil de routage par d\xE9faut
relay-profile-hint = Le multipath direct privil\xE9gie les chemins directs ; le maillage compact utilise les relais ; le garlic mixnet ajoute des sauts priv\xE9s ; la parcelle contrainte sert les liens E0.
relay-allow-label = Autoriser les chemins relais
relay-allow-hint = Permet au trafic d\u2019utiliser des pairs relais sans chemin direct et \xE0 ce n\u0153ud de relayer le trafic.
relay-garlic-label = Autoriser le garlic mixnet
relay-garlic-hint = Active les chemins garlic priv\xE9s. N\xE9cessite d\u2019autoriser les chemins relais.
relay-staged = Routage relais pr\xE9par\xE9. Planifiez et appliquez la configuration pour l\u2019activer.
relay-current-state = Connexion actuelle : { $state }
relay-state-reason = Motif : { $reason }
connection-reason-direct = un chemin pair direct ou un tunnel actif est disponible.
connection-reason-relay = aucun chemin direct n\u2019est disponible, le trafic utilise donc les relais ou un tunnel actif.
connection-reason-degraded = le respect du cycle de service ou une v\xE9rification de sous-syst\xE8me demande attention.
connection-reason-blocked = aucun pair actif, chemin ou tunnel n\u2019est disponible.
connection-why-title = Pourquoi cet \xE9tat de connexion
diagnostics-connectivity-title = Diagnostics de connectivit\xE9
diagnostics-connectivity-desc = Modem radio, chemins maill\xE9s, transferts contraints et compteurs de tunnels rapides.
diagnostics-privacy-title = Confidentialit\xE9 et t\xE9l\xE9m\xE9trie
diagnostics-privacy-desc = V\xE9rifiez le consentement t\xE9l\xE9m\xE9trie et l\u2019\xE9tat de l\u2019ingestion publique. Le consentement est d\xE9sactiv\xE9 par d\xE9faut et persiste jusqu\u2019\xE0 sa r\xE9vocation.
diagnostics-support-title = Assistance, test de fuite et r\xE9paration
diagnostics-support-desc = Ex\xE9cutez les contr\xF4les de confinement, inspectez ou r\xE9parez le r\xE9seau h\xF4te et \xE9changez des paquets d\u2019assistance limit\xE9s.
diagnostics-advanced-title = Avanc\xE9 : journaux, m\xE9triques et mises \xE0 jour
diagnostics-advanced-desc = Journaux born\xE9s, budgets de liaison, m\xE9triques agr\xE9g\xE9es, sondes et mises \xE0 jour sign\xE9es.
connect-intent-title = Intention de connexion actuelle
connect-intent-desc = Pr\xE9r\xE9glage actif du d\xE9mon et \xE9tat de connexion d\xE9riv\xE9 avant tout changement.
connect-routing-card = Capacit\xE9s de routage
connect-routing-desc = Profil de routage et capacit\xE9s relais du pr\xE9r\xE9glage s\xE9lectionn\xE9. V\xE9rifiez-les dans R\xE9seau avant d\u2019appliquer.
connect-routing-link = Ouvrir les contr\xF4les de routage r\xE9seau
messages-inbox-title = Bo\xEEte de r\xE9ception et conversation
messages-inbox-desc = Choisissez une conversation, lisez son fil et recherchez dans l\u2019historique.
messages-composer-desc = R\xE9digez un message et joignez des fichiers pour la destination s\xE9lectionn\xE9e.
messages-details-desc = V\xE9rification et pr\xE9sence du contact pour la conversation s\xE9lectionn\xE9e. Les d\xE9tails r\xE9seau et radio restent dans Diagnostics.
messages-shared-files-desc = Fichiers envoy\xE9s dans cette session avec leur \xE9tat de transfert et liens de partage.
chat-shared-files-empty = Aucun fichier partag\xE9 dans cette session.
settings-section-identity-title = Identit\xE9 et n\u0153ud
settings-section-identity-desc = R\xF4le du n\u0153ud, nom d\u2019affichage et pr\xE9r\xE9glage d\u2019intention.
settings-section-network-title = R\xE9seau et transport de messagerie
settings-section-network-desc = Ports d\u2019\xE9coute, limites de pairs, d\xE9couverte, transport UDP/radio et limites de contribution.
settings-section-dns-title = DNS et r\xE9solveur
settings-section-dns-desc = Mode DNS du tunnel, stub DNS local, r\xE9solveur amont et listes de blocage DNS.
settings-section-routing-title = Routage, VPN et s\xE9curit\xE9
settings-section-routing-desc = S\xE9lection de chemin, relais et mixnet, comportement du tunnel VPN, coupe-circuit et routes.
settings-section-advanced-title = Avanc\xE9 : stockage, radio, greffons, t\xE9l\xE9m\xE9trie, crypto et secrets
settings-section-advanced-desc = Param\xE8tres peu fr\xE9quents comme le stockage, le mat\xE9riel radio, les greffons, l\u2019ingestion t\xE9l\xE9m\xE9trie, la cryptographie et les identifiants de cl\xE9s.
settings-staged-title = Appliquer les changements pr\xE9par\xE9s
settings-staged-desc = Les modifications restent pr\xE9par\xE9es ici jusqu\u2019\xE0 leur application.
settings-staged-none = Aucun changement pr\xE9par\xE9. Modifiez un param\xE8tre ci-dessus, puis planifiez et appliquez.
settings-staged-count = { $count } changements pr\xE9par\xE9s
settings-staged-change = { $key } : { $old } \u2192 { $new }
settings-staged-plan = Planifier les changements pr\xE9par\xE9s
settings-staged-apply = Appliquer les changements pr\xE9par\xE9s
settings-staged-discard = Abandonner les changements pr\xE9par\xE9s
settings-staged-discarded = Changements de param\xE8tres abandonn\xE9s.
settings-staged-open = V\xE9rifier dans R\xE9seau
settings-staged-plan-ready = Plan des changements pr\xE9par\xE9s pr\xEAt. Confirmez avant d\u2019appliquer.
settings-restart-required = Red\xE9marrage du d\xE9mon requis
settings-restart-hint = Ce changement prend effet apr\xE8s le red\xE9marrage du d\xE9mon.
settings-staged-plan-missing = Pr\xE9parez au moins un param\xE8tre avant de planifier.
settings-staged-confirm = J\u2019ai v\xE9rifi\xE9 le plan pr\xE9par\xE9 et je confirme son application.
docs-group-start = Premiers pas
docs-group-day-to-day = T\xE2ches courantes
docs-group-network = R\xE9seau et routage
docs-group-operations = Exploitation
docs-group-reference = Contr\xF4les et r\xE9f\xE9rence
routing-profile-direct-multipath = Multipath direct (profil A)
routing-profile-compact-spanning-mesh = Maillage compact (profil B)
routing-profile-garlic-mixnet = R\xE9seau garlic (profil C)
routing-profile-constrained-parcel = Parcelle contrainte (profil D)
workloads-title = Charges de travail
policy-resilience-title = Politique et r\xE9silience
github-link-label = D\xE9p\xF4t GitHub
github-link-aria = Ouvrir le d\xE9p\xF4t quantlinks sur GitHub
workload-actions = Op\xE9rations
workload-action-start = D\xE9marrer
workload-action-stop = Arr\xEAter
workload-action-restart = Red\xE9marrer
workload-action-confirm = Je confirme les actions d\xE9marrer, arr\xEAter et red\xE9marrer pour cette section de charges.
workload-action-aria-start = D\xE9marrer la charge { $id }
workload-action-aria-stop = Arr\xEAter la charge { $id }
workload-action-aria-restart = Red\xE9marrer la charge { $id }
workload-action-required = Confirmez les actions de cycle de vie avant de continuer.
workload-action-done = Charge { $id } : action { $action } demand\xE9e ({ $state }).
workloads-other-title = Autres charges supervis\xE9es
workloads-other-desc = Charges tunnel, requ\xEAte et autres charges supervis\xE9es avec contr\xF4les de cycle de vie.
transfer-start-title = D\xE9marrer un transfert
transfer-start-desc = Envoyez une ressource v\xE9rifi\xE9e et reprenable vers le point de terminaison maill\xE9 d\u2019un contact et suivez-la ici.
transfer-destination-label = Point de terminaison maill\xE9 de destination
transfer-destination-placeholder = Identifiant hexad\xE9cimal de point de terminaison sur 32 caract\xE8res
transfer-payload-label = Charge utile texte
transfer-file-label = Ou choisir un fichier
transfer-start-button = D\xE9marrer le transfert
transfer-start-required = Saisissez un point de terminaison destination valide de 32 caract\xE8res et une charge ou un fichier.
transfer-started = Transfert { $id } d\xE9marr\xE9 pour { $bytes } octets.
transfer-current-title = Transferts de ressources actifs
transfer-current-empty = Aucun transfert de ressource actif.
site-host-title = H\xE9berger et partager un site
site-host-desc = Publiez un descripteur de site p2p:// et partagez-le via la passerelle locale \xE0 /p2p/<site>/.
site-host-target-label = Chemin ou alias du site
site-host-target-placeholder = ex. notes ou /srv/site
site-host-label-label = \xC9tiquette d\u2019affichage (facultatif)
site-host-expiry-label = Expiration du partage en secondes (0 = jamais)
site-host-button = H\xE9berger et cr\xE9er le lien de partage
site-host-required = Saisissez une cible de site avant l\u2019h\xE9bergement.
site-hosted = Lien de partage de site cr\xE9\xE9 : p2p://share/{ $id }
site-links-title = Liens de sites h\xE9berg\xE9s
site-links-empty = Aucun lien de partage de site.
site-gateway-link = URL de passerelle : { $url }
media-control-title = Contr\xF4les m\xE9dias et appels
media-control-desc = Activez le push-to-talk ou la vid\xE9o unidirectionnelle et appliquez la configuration m\xE9dia.
media-ptt-label = Activer la voix push-to-talk
media-video-label = Activer la vid\xE9o en direct unidirectionnelle
media-fps-label = Images par seconde vid\xE9o maximales
media-bitrate-label = D\xE9bit vid\xE9o maximal (bps)
media-stage-button = Pr\xE9parer les param\xE8tres m\xE9dia pour r\xE9vision
media-settings-staged = Param\xE8tres m\xE9dia pr\xE9par\xE9s ; v\xE9rifiez et appliquez la configuration dans R\xE9seau.
media-invalid = V\xE9rifiez les valeurs FPS et d\xE9bit vid\xE9o.
chat-transport-title = \xC9change manuel de transport
chat-transport-desc = Videz les trames en file ou ing\xE9rez des trames de transport fournies quand l\u2019\xE9change automatique est indisponible.
chat-transport-max-label = Nombre maximal de trames \xE0 vider
chat-transport-transmit = Transmettre les trames en file
chat-transport-transmitted = { $frames } trame(s) vid\xE9e(s) ; { $remaining } restante(s).
chat-transport-frames-label = JSON des trames entrantes
chat-transport-frames-placeholder = [{"message_id":"msg-exemple","source":"alpha","destination":"beta","envelope":"e3","bytes":[]}]
chat-transport-ingest = Ing\xE9rer les trames
chat-transport-ingested = Accept\xE9es { $accepted }, re\xE7ues { $received }, relay\xE9es { $relayed }, rejet\xE9es { $rejected }.
chat-transport-invalid = Saisissez un tableau JSON de trames de message.
media-stage-help = Les contr\xF4les m\xE9dia pr\xE9parent une proposition de configuration ; rien ne change avant la confirmation et l\u2019application du plan dans R\xE9seau.
workload-actions-help = Les actions d\xE9marrer, arr\xEAter et red\xE9marrer n\xE9cessitent la case de confirmation de la section et appellent le superviseur de charges du d\xE9mon.
transfer-start-help = Les transferts de ressources sortants sont fragment\xE9s et reprenables sur les liens contraints et apparaissent dans les transferts de ressources des Diagnostics.
site-host-help = Les liens de partage de site sont des descripteurs locaux p2p:// ; servez les manifestes via la passerelle locale et contr\xF4lez la charge du site ici.
github-link-help = Le lien du d\xE9p\xF4t GitHub ouvre le code source, les probl\xE8mes, discussions et versions du projet dans votre navigateur.
network-apply-card = Appliquer la configuration
media-settings-applied = Param\xE8tres m\xE9dia appliqu\xE9s.

owner-access-title = Approbation du propri\xE9taire et services
owner-access-intro = Applique les approbations d\u2019appairage, r\xE9vocations, enr\xF4lements de cl\xE9s de service et invitations distantes sign\xE9s par le propri\xE9taire. La cl\xE9 priv\xE9e reste dans le magasin prot\xE9g\xE9 et ne se d\xE9verrouille qu\u2019avec la phrase secr\xE8te saisie.
owner-access-passphrase = Phrase secr\xE8te de la cl\xE9 propri\xE9taire
owner-access-grant = Autorisation (capacit\xE9:type[:ressource])
owner-access-days = Dur\xE9e de l\u2019autorisation en jours
owner-access-revoke-id = Identifiant d\u2019autorisation \xE0 r\xE9voquer
owner-access-mailbox = Bo\xEEte de service
owner-access-endpoint = Adresse distante ou point de terminaison d\u2019invitation
owner-access-refresh = Actualiser l\u2019\xE9tat
owner-access-pending = Demandes d\u2019appairage en attente
owner-access-pending-loaded = Demandes en attente actualis\xE9es
owner-access-approve = Approuver l\u2019appairage
owner-access-deny = Refuser
owner-access-services = Lister les cl\xE9s de service
owner-access-remote-status = \xC9tat de l\u2019\xE9couteur distant
owner-access-revoke = R\xE9voquer l\u2019autorisation
owner-access-enroll-service = Enr\xF4ler une cl\xE9 de service
owner-access-invite = Cr\xE9er une invitation distante
owner-access-enable-remote = Activer l\u2019\xE9couteur distant
owner-access-disable-remote = D\xE9sactiver l\u2019\xE9couteur distant
`,"zh-CN":`# Machine-generated translation; pending human review.
# quantlinks control plane UI catalog (zh-CN)
app-title = Quantlinks
skip-content = \u8DF3\u5230\u4E3B\u8981\u5185\u5BB9
nav-label = \u4E3B\u5BFC\u822A
nav-overview = \u6982\u89C8
nav-connect = \u8FDE\u63A5
nav-peers-requests = \u8054\u7CFB\u4EBA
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
notice-dismiss = \u5173\u95ED\u6D88\u606F
help-link-aria = \u6253\u5F00 { $control } \u7684\u5E2E\u52A9
loading = \u6B63\u5728\u52A0\u8F7D\u2026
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
overview-intro = \u67E5\u770B\u662F\u5426\u5DF2\u8FDE\u63A5\u3001\u6DFB\u52A0\u8054\u7CFB\u4EBA\uFF0C\u5E76\u5FEB\u901F\u4E86\u89E3\u8282\u70B9\u72B6\u6001\u3002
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
peers-title = \u8054\u7CFB\u4EBA
peers-intro = \u901A\u8FC7\u914D\u5BF9\u94FE\u63A5\u6216\u4E8C\u7EF4\u7801\u6DFB\u52A0\u8054\u7CFB\u4EBA\u3002\u5F53\u5176\u4ED6\u8282\u70B9\u8BF7\u6C42\u8BBF\u95EE\u65F6\uFF0C\u5E94\u7528\u6743\u9650\u8BF7\u6C42\u4F1A\u663E\u793A\u5728\u4E0B\u65B9\u3002
peers-summary-card = \u5BF9\u7B49\u8282\u70B9\u6458\u8981
requests-title = \u5F85\u5904\u7406\u59D4\u6D3E\u6536\u4EF6\u7BB1
requests-intro = \u5728\u6388\u4E88\u6743\u9650\u4E4B\u524D\u5BA1\u67E5\u5F71\u54CD\u3001\u6765\u6E90\u94FE\u548C\u8303\u56F4\u3002\u5BA1\u67E5\u8BF7\u6C42\u7EDD\u4E0D\u4F1A\u663E\u793A\u539F\u59CB\u4EE4\u724C\u3002
requests-empty = \u6CA1\u6709\u5E94\u7528\u6743\u9650\u8BF7\u6C42\u3002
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
network-kill-switch-on = Kill switch \u5DF2\u542F\u7528\u3002
network-kill-switch-off = Kill switch \u5DF2\u7981\u7528\u3002
network-emergency-card = \u7D27\u6025\u505C\u6B62
network-emergency-stop = \u7D27\u6025\u505C\u6B62
network-emergency-confirm = \u6211\u786E\u8BA4\u7D27\u6025\u505C\u6B62\u53EF\u80FD\u4F1A\u62C6\u9664\u96A7\u9053\u5E76\u6062\u590D\u4E3B\u673A\u7F51\u7EDC\u3002
network-emergency-complete = \u7D27\u6025\u505C\u6B62\u5DF2\u5B8C\u6210\u3002
network-emergency-incomplete = \u7D27\u6025\u505C\u6B62\u5DF2\u7ED3\u675F\uFF0C\u4F46\u4ECD\u6709\u672A\u5B8C\u6210\u6B65\u9AA4\u3002
network-plan-card = \u89C4\u5212\u5E76\u5E94\u7528\u914D\u7F6E
network-plan-diff = \u914D\u7F6E TOML \u8865\u4E01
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
messages-sent = \u6D88\u606F\u5DF2\u6392\u961F\u3002\u8FDE\u63A5\u540E\u5C06\u4F1A\u53D1\u9001\u3002
messages-empty = \u6682\u65E0\u6D88\u606F\u3002\u8BF7\u5148\u6DFB\u52A0\u8054\u7CFB\u4EBA\uFF0C\u7136\u540E\u53D1\u9001\u7B2C\u4E00\u6761\u6D88\u606F\u3002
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
setup-step-role = \u5B8C\u6210\u5F15\u5BFC\u8BBE\u7F6E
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
people-link-unavailable = \u914D\u5BF9\u94FE\u63A5\u5C1A\u672A\u5C31\u7EEA\u3002\u8BF7\u7B49\u5F85\u8282\u70B9\u5B8C\u6210\u542F\u52A8\uFF0C\u7136\u540E\u590D\u5236\u94FE\u63A5\u6216\u626B\u63CF\u4E8C\u7EF4\u7801\u3002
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
contact-profile-label = { $name } \u7684\u8054\u7CFB\u4EBA\u8D44\u6599
contact-profile-title = \u8D44\u6599
contact-profile-peer-label = \u5BF9\u7B49\u8282\u70B9\u6807\u8BC6
contact-services-title = \u5DF2\u7B7E\u540D\u670D\u52A1
contact-services-empty = \u5C1A\u672A\u53D1\u5E03\u5DF2\u7B7E\u540D\u670D\u52A1\u63CF\u8FF0\u7B26\u3002
contact-services-refresh = \u5237\u65B0\u670D\u52A1
contact-services-refresh-action = \u5237\u65B0 { $name } \u7684\u670D\u52A1
contact-services-refreshed = \u5DF2\u5237\u65B0 { $name } \u7684\u670D\u52A1\u63CF\u8FF0\u7B26\u3002
contact-services-none = \u672A\u627E\u5230 { $name } \u7684\u5DF2\u7B7E\u540D\u670D\u52A1\u63CF\u8FF0\u7B26\u3002
contact-service-signed = \u7B7E\u540D\u5DF2\u9A8C\u8BC1 \xB7 \u5E8F\u53F7 { $sequence }
contact-service-expires = \u5230\u671F\u4E8E { $date }
contact-service-verified = \u5DF2\u9A8C\u8BC1
service-kind-chat = \u804A\u5929
service-kind-file-transfer = \u6587\u4EF6\u4F20\u8F93
service-kind-site = \u7AD9\u70B9
service-kind-media = \u5A92\u4F53
service-kind-vpn = \u865A\u62DF\u4E13\u7528\u7F51
service-kind-plugin = \u63D2\u4EF6
service-kind-gateway = \u7F51\u5173
service-kind-other = \u670D\u52A1
safety-calculating = \u6B63\u5728\u8BA1\u7B97\u5B89\u5168\u53F7\u7801\u2026
safety-unavailable = \u6B64\u73AF\u5883\u4E2D\u5B89\u5168\u53F7\u7801\u4E0D\u53EF\u7528\u3002
safety-local-missing = \u6BD4\u8F83\u524D\u8BF7\u6DFB\u52A0\u672C\u673A\u6807\u8BC6\u7B26\u3002
safety-number-label = \u5B89\u5168\u53F7\u7801
safety-your-number-label = \u60A8\u7684\u5B89\u5168\u53F7\u7801
safety-your-number-explainer = \u8BF7\u901A\u8FC7\u5355\u72EC\u6E20\u9053\u5206\u4EAB\u6B64\u53F7\u7801\uFF0C\u4EE5\u4FBF\u8054\u7CFB\u4EBA\u5C06\u5176\u4E0E\u5176\u8054\u7CFB\u4EBA\u5361\u7247\u4E0A\u663E\u793A\u7684\u60A8\u7684\u5B89\u5168\u53F7\u7801\u8FDB\u884C\u6838\u5BF9\u3002\u5B83\u7531\u60A8\u7684\u7F51\u72B6\u7F51\u7EDC\u7AEF\u70B9\u6807\u8BC6\u7B26\u6D3E\u751F\uFF0C\u4EC5\u4F5C\u4E3A\u672C\u5730\u9A8C\u8BC1\u8F85\u52A9\u3002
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

nav-setup = \u8BBE\u7F6E
setup-wizard-title = \u5F15\u5BFC\u5F0F\u8BBE\u7F6E
setup-wizard-intro = \u521B\u5EFA\u8282\u70B9\u8EAB\u4EFD\u3001\u9009\u62E9\u667A\u80FD\u9ED8\u8BA4\u503C\uFF0C\u53EA\u9700\u51E0\u4E2A\u7B80\u77ED\u6B65\u9AA4\u5373\u53EF\u8FDE\u63A5\u3002\u5BA1\u9605\u8BA1\u5212\u524D\u4E0D\u4F1A\u5E94\u7528\u4EFB\u4F55\u66F4\u6539\u3002
setup-progress-step = \u7B2C { $step } \u6B65\uFF0C\u5171 { $total } \u6B65
setup-step-identity = \u8282\u70B9\u8EAB\u4EFD
setup-step-storage = \u5B58\u50A8\u4E0E\u7F51\u7EDC
setup-step-vpn = VPN \u4E0E\u4FDD\u62A4
setup-step-review = \u68C0\u67E5\u5E76\u8FDE\u63A5
setup-step-done = \u51C6\u5907\u5C31\u7EEA
setup-identity-intro = \u5B88\u62A4\u8FDB\u7A0B\u4F1A\u81EA\u52A8\u5728\u7CFB\u7EDF\u5BC6\u94A5\u5E93\u6216\u5176\u53D7\u4FDD\u62A4\u7684\u5907\u7528\u5B58\u50A8\u4E2D\u521B\u5EFA\u5E76\u4FDD\u7BA1\u540E\u91CF\u5B50\u8EAB\u4EFD\u3002\u6B64\u5411\u5BFC\u4EC5\u9009\u62E9\u663E\u793A\u540D\u79F0\uFF1B\u79C1\u94A5\u7EDD\u4E0D\u4F1A\u8FDB\u5165\u754C\u9762\u6216\u914D\u7F6E\u6587\u4EF6\u3002
setup-identity-pending = \u7B49\u5F85\u540E\u7AEF\u62A5\u544A\u672C\u5730\u8EAB\u4EFD
setup-key-status = \u52A0\u5BC6\u5C31\u7EEA\u72B6\u6001
setup-key-ready = \u540E\u91CF\u5B50\u5957\u4EF6\u5DF2\u542F\u7528
setup-key-pending = \u6B63\u5728\u68C0\u67E5\u5957\u4EF6
setup-display-name = \u663E\u793A\u540D\u79F0
setup-display-name-hint = \u4F1A\u663E\u793A\u7ED9\u4F60\u5206\u4EAB\u914D\u5BF9\u94FE\u63A5\u7684\u8054\u7CFB\u4EBA\u3002
setup-node-key-handle = \u8282\u70B9\u5BC6\u94A5\u53E5\u67C4
setup-user-key-handle = \u7528\u6237\u8EAB\u4EFD\u53E5\u67C4
setup-key-handle-hint = \u5BC6\u94A5\u5E93\u5F15\u7528\uFF0C\u4F8B\u5982 keystore:node-identity\u3002\u539F\u59CB\u5BC6\u94A5\u4F1A\u88AB\u62D2\u7EDD\u3002
setup-generate-keys = \u751F\u6210\u65B0\u7684\u5BC6\u94A5\u53E5\u67C4
setup-keys-generated = \u5DF2\u751F\u6210\u65B0\u7684\u5BC6\u94A5\u53E5\u67C4\uFF0C\u5E94\u7528\u8BBE\u7F6E\u8BA1\u5212\u540E\u751F\u6548\u3002
setup-key-custody-note = \u8FD9\u4E9B\u5BC6\u94A5\u5E93\u5F15\u7528\u7531\u5B88\u62A4\u8FDB\u7A0B\u89E3\u6790\u3002\u6E32\u67D3\u5668\u6C38\u8FDC\u4E0D\u4F1A\u63A5\u6536\u5BC6\u94A5\u6750\u6599\u3002
setup-next = \u4E0B\u4E00\u6B65
setup-back = \u4E0A\u4E00\u6B65
setup-storage-intro = \u9009\u62E9\u5B58\u50A8\u8F6C\u53D1\u6D88\u606F\u7684\u4F4D\u7F6E\u3002\u8282\u70B9\u72B6\u6001\u76EE\u5F55\u4ECD\u7531\u540E\u7AEF\u7BA1\u7406\u3002
setup-storage-location = \u5B58\u50A8\u8DEF\u5F84
setup-storage-hint = \u7528\u4E8E\u6392\u961F\u6D88\u606F\u548C\u6587\u4EF6\u5143\u6570\u636E\u7684\u53EF\u5199\u76EE\u5F55\u3002
setup-state-dir = \u8282\u70B9\u72B6\u6001\u76EE\u5F55
setup-state-dir-unknown = \u8BCA\u65AD\u672A\u62A5\u544A
setup-smart-defaults = \u667A\u80FD\u9ED8\u8BA4\u503C
setup-smart-defaults-value = 10 Gbps \u5149\u7EA4\u4F20\u8F93\uFF0C\u81EA\u52A8 NAT \u7A7F\u900F\u4E0E\u5BF9\u7B49\u53D1\u73B0\u5DF2\u542F\u7528
setup-preset-hint = \u5FEB\u901F\u4F20\u8F93\u9488\u5BF9 10 Gbps \u5149\u7EA4\u548C\u76F4\u63A5\u591A\u8DEF\u5F84 QUIC \u4F18\u5316\u3002
setup-nat = \u81EA\u52A8 NAT \u7A7F\u900F
setup-nat-hint = \u4E2D\u7EE7\u8F85\u52A9\u8DEF\u5F84\u5E2E\u52A9\u8DEF\u7531\u5668\u540E\u7684\u5BF9\u7B49\u8282\u70B9\u65E0\u9700\u7AEF\u53E3\u8F6C\u53D1\u5373\u53EF\u8FDE\u63A5\u3002
setup-discovery = \u5BF9\u7B49\u53D1\u73B0
setup-discovery-hint = \u5728\u5BBD\u5E26\u4E0A\u901A\u8FC7\u53E0\u52A0\u53D1\u73B0\u670D\u52A1\u67E5\u627E\u53EF\u8FBE\u5BF9\u7B49\u8282\u70B9\u3002
setup-vpn-intro = \u542F\u7528\u53E0\u52A0\u96A7\u9053\u53EF\u79C1\u5BC6\u8DEF\u7531\u6D41\u91CF\u3002\u62C6\u5206\u96A7\u9053\u4FDD\u7559\u672C\u5730\u6D41\u91CF\u76F4\u8FDE\uFF0C\u5B8C\u6574\u96A7\u9053\u901A\u8FC7\u53E0\u52A0\u7F51\u7EDC\u8F6C\u53D1\u5168\u90E8\u6D41\u91CF\u3002
setup-routing-hint = \u62C6\u5206\u96A7\u9053\u4EC5\u8DEF\u7531\u9009\u5B9A\u8303\u56F4\uFF1B\u542F\u7528 VPN \u65F6\u5B8C\u6574\u96A7\u9053\u4F1A\u8F6C\u53D1\u5168\u90E8\u6D41\u91CF\u3002
setup-review-intro = \u68C0\u67E5\u751F\u6210\u7684\u914D\u7F6E\u53CA\u5176\u7C7B\u578B\u5316\u5DEE\u5F02\u3002\u5E94\u7528\u65F6\u4F1A\u6821\u9A8C\u671F\u671B\u4EE3\u6B21\u5E76\u8981\u6C42\u660E\u786E\u786E\u8BA4\u3002
setup-review-summary = \u8BBE\u7F6E\u6458\u8981
setup-review-toml = \u751F\u6210\u7684\u914D\u7F6E\u8865\u4E01
setup-plan = \u89C4\u5212\u8BBE\u7F6E
setup-plan-ready = \u8BBE\u7F6E\u8BA1\u5212\u5DF2\u53EF\u4F9B\u5BA1\u9605\u3002
setup-confirm = \u6211\u5DF2\u5BA1\u9605\u8BBE\u7F6E\u8BA1\u5212\u5E76\u786E\u8BA4\u5E94\u7528\u3002
setup-apply = \u5E94\u7528\u5E76\u8FDE\u63A5
setup-applied = \u8BBE\u7F6E\u5DF2\u5728\u4EE3\u6B21 { $generation } \u5E94\u7528\uFF0C\u8282\u70B9\u5DF2\u5C31\u7EEA\u3002
setup-done-intro = \u8EAB\u4EFD\u3001\u5B58\u50A8\u3001\u7F51\u7EDC\u548C VPN \u504F\u597D\u5DF2\u4FDD\u5B58\u3002\u5206\u4EAB\u914D\u5BF9\u94FE\u63A5\u6216\u6253\u5F00\u804A\u5929\u5373\u53EF\u53D1\u9001\u9996\u6761\u6D88\u606F\u548C\u6587\u4EF6\u3002
setup-invite-title = \u5206\u4EAB\u914D\u5BF9\u94FE\u63A5
setup-invite-intro = \u4E00\u952E\u590D\u5236 p2p:// \u8054\u7CFB\u4EBA\u94FE\u63A5\uFF1B\u4E8C\u7EF4\u7801\u53EF\u8BA9\u53E6\u4E00\u53F0\u8BBE\u5907\u65E0\u9700\u8F93\u5165\u5BC6\u94A5\u6216\u7AEF\u70B9\u5373\u53EF\u6DFB\u52A0\u4F60\u3002
setup-invite-link = \u4F60\u7684\u914D\u5BF9\u94FE\u63A5
setup-invite-qr-alt = \u5305\u542B p2p \u914D\u5BF9\u94FE\u63A5\u7684\u4E8C\u7EF4\u7801
setup-invite-qr-unavailable = \u6B64\u914D\u5BF9\u94FE\u63A5\u8FC7\u957F\uFF0C\u65E0\u6CD5\u751F\u6210\u5185\u7F6E\u4E8C\u7EF4\u7801\uFF0C\u8BF7\u590D\u5236\u94FE\u63A5\u3002
setup-copy-failed = \u526A\u8D34\u677F\u4E0D\u53EF\u7528\uFF0C\u8BF7\u9009\u62E9\u94FE\u63A5\u624B\u52A8\u590D\u5236\u3002
setup-open-chat = \u6253\u5F00\u804A\u5929
setup-open-dashboard = \u6253\u5F00\u4EEA\u8868\u677F
setup-restart = \u91CD\u65B0\u8FD0\u884C\u8BBE\u7F6E
setup-restarted = \u8BBE\u7F6E\u8349\u7A3F\u5DF2\u91CD\u7F6E\u4E3A\u667A\u80FD\u9ED8\u8BA4\u503C\u3002
setup-open-wizard = \u5F00\u59CB\u5F15\u5BFC\u5F0F\u8BBE\u7F6E
setup-validation-name = \u8BF7\u8F93\u5165 1 \u5230 64 \u4E2A\u53EF\u6253\u5370\u5B57\u7B26\u7684\u663E\u793A\u540D\u79F0\u3002
setup-validation-node-key = \u8282\u70B9\u5BC6\u94A5\u53E5\u67C4\u683C\u5F0F\u5E94\u7C7B\u4F3C keystore:node-identity\u3002
setup-validation-user-key = \u7528\u6237\u8EAB\u4EFD\u53E5\u67C4\u683C\u5F0F\u5E94\u7C7B\u4F3C keystore:user-identity\u3002
setup-validation-storage = \u8BF7\u8F93\u5165\u4E0D\u542B\u63A7\u5236\u5B57\u7B26\u7684\u53EF\u6253\u5370\u5B58\u50A8\u8DEF\u5F84\u3002
contact-link-qr-alt = \u5305\u542B p2p \u8054\u7CFB\u4EBA\u94FE\u63A5\u7684\u4E8C\u7EF4\u7801
contact-link-qr-unavailable = \u6B64\u8054\u7CFB\u4EBA\u94FE\u63A5\u8FC7\u957F\uFF0C\u65E0\u6CD5\u751F\u6210\u4E8C\u7EF4\u7801\uFF0C\u8BF7\u590D\u5236\u94FE\u63A5\u3002
dashboard-title = \u8FDE\u63A5\u4EEA\u8868\u677F
dashboard-intro = \u6765\u81EA\u672C\u5730\u7BA1\u7406 API \u7684\u5B9E\u65F6\u8FDE\u63A5\u72B6\u6001\u3001\u5BF9\u7B49\u8282\u70B9\u6570\u3001\u5EF6\u8FDF\u3001\u541E\u5410\u91CF\u548C\u52A0\u5BC6\u5065\u5EB7\u72B6\u51B5\u3002
dashboard-connection = \u8FDE\u63A5
dashboard-peers = \u6D3B\u52A8\u5BF9\u7B49\u8282\u70B9
dashboard-peers-detail = \u5177\u6709\u6D3B\u52A8\u4F1A\u8BDD\u7684\u5BF9\u7B49\u8282\u70B9
dashboard-latency = \u5EF6\u8FDF
dashboard-idle = \u7A7A\u95F2
dashboard-no-paths = \u5C1A\u672A\u6D4B\u5230\u6D3B\u52A8\u8DEF\u5F84
dashboard-best-rtt = \u6700\u4F73 { $value }
dashboard-throughput = \u5B9E\u65F6\u541E\u5410\u91CF
dashboard-throughput-estimated = \u6839\u636E\u5F53\u524D\u4F20\u8F93\u4F30\u7B97
dashboard-throughput-live = \u91C7\u6837\u81EA\u8DEF\u5F84\u6307\u6807
dashboard-encryption = \u52A0\u5BC6\u5065\u5EB7\u72B6\u51B5
dashboard-healthy = \u6B63\u5E38
dashboard-attention = \u9700\u8981\u5173\u6CE8
dashboard-suite-detail = \u5957\u4EF6 { $suite } \xB7 { $state }
dashboard-tunnel = VPN \u96A7\u9053
dashboard-tunnel-none = \u672A\u6253\u5F00\u96A7\u9053
dashboard-tunnel-value = { $total } \u4E2A\u4E2D\u5DF2\u8FDE\u63A5 { $attached } \u4E2A
dashboard-kill-switch-on = \u65AD\u7F51\u5F00\u5173\u5DF2\u5F00\u542F
dashboard-kill-switch-off = \u65AD\u7F51\u5F00\u5173\u5DF2\u5173\u95ED
dashboard-tunnel-healthy = \u96A7\u9053\u5DF2\u8FDE\u63A5
dashboard-tunnel-idle = \u96A7\u9053\u5F85\u673A
dashboard-post-quantum = \u540E\u91CF\u5B50\u52A0\u5BC6
dashboard-vpn-on = VPN \u5DF2\u5F00\u542F
dashboard-vpn-off = VPN \u5DF2\u5173\u95ED
dashboard-vpn-title = VPN \u4E0E\u53E0\u52A0\u7F51\u7EDC\u63A7\u5236
dashboard-vpn-intro = \u5F00\u5173\u53E0\u52A0\u96A7\u9053\u5E76\u9009\u62E9\u6D41\u91CF\u8DEF\u7531\u65B9\u5F0F\u3002\u66F4\u6539\u4F1A\u5148\u751F\u6210\u8BA1\u5212\uFF0C\u5E94\u7528\u524D\u9700\u786E\u8BA4\u3002
dashboard-vpn-enable = \u542F\u7528\u53E0\u52A0 VPN
dashboard-vpn-enable-hint = \u901A\u8FC7\u52A0\u5BC6\u5BF9\u7B49\u53E0\u52A0\u7F51\u7EDC\u8DEF\u7531\u53D7\u652F\u6301\u7684\u6D41\u91CF\u3002
dashboard-vpn-routing-mode = \u8DEF\u7531\u6A21\u5F0F
dashboard-vpn-split = \u62C6\u5206\u96A7\u9053
dashboard-vpn-full = \u5B8C\u6574\u96A7\u9053
dashboard-vpn-exit-node = \u51FA\u53E3\u8282\u70B9
dashboard-vpn-exit-auto = \u81EA\u52A8\uFF08\u6700\u4F73\u8DEF\u5F84\uFF09
dashboard-vpn-exit-note = \u9009\u62E9\u5177\u6709\u5DF2\u77E5\u7F51\u683C\u7AEF\u70B9\u7684\u8054\u7CFB\u4EBA\u4F5C\u4E3A VPN \u51FA\u53E3\u8282\u70B9\uFF0C\u6216\u4FDD\u7559\u201C\u81EA\u52A8\u201D\u8BA9\u5B88\u62A4\u8FDB\u7A0B\u9009\u62E9\u3002
dashboard-vpn-dns-mode = DNS \u6A21\u5F0F
dashboard-vpn-dns-disabled = \u96A7\u9053 DNS \u5DF2\u7981\u7528
dashboard-vpn-dns-local = \u672C\u5730\u62C6\u5206 DNS
dashboard-vpn-dns-remote = \u8FDC\u7A0B\u96A7\u9053 DNS
dashboard-vpn-dns-disabled-note = \u96A7\u9053 DNS \u5DF2\u7981\u7528\uFF0C\u56E0\u6B64 DNS \u67E5\u8BE2\u53EF\u80FD\u7ED5\u8FC7 VPN\u3002\u8BF7\u9009\u62E9\u672C\u5730\u6216\u8FDC\u7A0B\u96A7\u9053 DNS\u3002
dashboard-vpn-kill-switch = \u65AD\u7F51\u5F00\u5173 / \u9632\u706B\u5899\u62E6\u622A
dashboard-vpn-firewall-note = \u96A7\u9053\u65AD\u5F00\u65F6\u62E6\u622A\u975E\u96A7\u9053\u6D41\u91CF\u3002
dashboard-vpn-routes = \u5141\u8BB8\u7684\u8DEF\u7531
dashboard-vpn-routes-placeholder = \u4EE5\u9017\u53F7\u5206\u9694\u7684 CIDR\uFF0C\u4F8B\u5982 10.0.0.0/8
dashboard-vpn-routes-note = \u4EC5\u9650\u8986\u76D6\u7F51\u7EDC\u6216\u62C6\u5206\u96A7\u9053\u524D\u7F00\u3002\u4E0D\u5141\u8BB8 0.0.0.0/0 \u6216 ::/0 \u7B49\u9ED8\u8BA4\u8DEF\u7531\uFF1B\u8BF7\u6539\u7528\u5B8C\u6574\u96A7\u9053\u3002
dashboard-vpn-routes-default-route = \u5141\u8BB8\u7684\u8DEF\u7531\u4E2D\u4E0D\u5141\u8BB8\u9ED8\u8BA4\u8DEF\u7531 { $route }\u3002\u8BF7\u6539\u7528\u5B8C\u6574\u96A7\u9053\u3002
dashboard-vpn-plan = \u89C4\u5212 VPN \u66F4\u6539
dashboard-planning = \u6B63\u5728\u89C4\u5212\u2026
dashboard-applying = \u6B63\u5728\u5E94\u7528\u2026
dashboard-vpn-apply = \u5E94\u7528 VPN \u8BBE\u7F6E
dashboard-vpn-applied = VPN \u8BBE\u7F6E\u5DF2\u5728\u4EE3\u6B21 { $generation } \u5E94\u7528\u3002
dashboard-plan-summary = \u4EE3\u6B21 { $from } \u2192 { $to }
dashboard-plan-empty = \u4E0D\u4F1A\u4EA7\u751F\u914D\u7F6E\u66F4\u6539\u3002
dashboard-plan-tunnels = \u5C06\u65AD\u5F00\u96A7\u9053\uFF1A{ $tunnels }\u3002
dashboard-plan-ready = VPN \u8BA1\u5212\u5DF2\u53EF\u4F9B\u5BA1\u9605\u3002
dashboard-open-network = \u6253\u5F00\u5B8C\u6574\u7F51\u7EDC\u8BBE\u7F6E
dashboard-diagnostics-title = \u7F51\u7EDC\u8BCA\u65AD
dashboard-diagnostics-unavailable = \u8BCA\u65AD\u5C1A\u4E0D\u53EF\u7528\uFF0C\u8BF7\u5237\u65B0\u8282\u70B9\u72B6\u6001\u3002
dashboard-port-status = \u76D1\u542C\u7AEF\u53E3
dashboard-port-listening = \u6B63\u5728\u76D1\u542C { $address }
dashboard-port-unbound = \u672A\u7ED1\u5B9A UDP \u4F20\u8F93
dashboard-udp-peers = { $count } \u4E2A UDP \u5BF9\u7B49\u8282\u70B9
dashboard-nat-status = NAT \u7A7F\u900F
dashboard-nat-direct = \u901A\u8FC7 { $count } \u6761\u6D3B\u52A8\u8DEF\u5F84\u76F4\u8FDE
dashboard-nat-relay = \u4E3A { $count } \u4E2A\u5BF9\u7B49\u8282\u70B9\u4F7F\u7528\u4E2D\u7EE7\u8DEF\u5F84
dashboard-nat-waiting = \u7B49\u5F85\u5BF9\u7B49\u8282\u70B9\u8FDE\u63A5
dashboard-reachability = \u5BF9\u7B49\u8282\u70B9\u53EF\u8FBE\u6027
dashboard-reachability-no-contacts = \u6682\u65E0\u8054\u7CFB\u4EBA\u3002\u8BF7\u590D\u5236\u914D\u5BF9\u94FE\u63A5\u6216\u6DFB\u52A0\u8054\u7CFB\u4EBA\u4EE5\u5F00\u59CB\u3002
dashboard-reachability-peers = \u901A\u8FC7 { $paths } \u6761\u8DEF\u5F84\u53EF\u8FBE { $peers } \u4E2A\u5BF9\u7B49\u8282\u70B9
dashboard-reachability-empty = \u5F53\u524D\u6CA1\u6709\u53EF\u8FBE\u7684\u5BF9\u7B49\u8282\u70B9
dashboard-open-diagnostics = \u6253\u5F00\u8BCA\u65AD
dashboard-open-setup = \u6253\u5F00\u8BBE\u7F6E\u5411\u5BFC
chat-presence-online = { $count } \u4E2A\u5BF9\u7B49\u8282\u70B9\u5728\u7EBF
chat-presence-offline = \u6CA1\u6709\u5BF9\u7B49\u8282\u70B9\u5728\u7EBF
chat-typing-self = \u6B63\u5728\u8D77\u8349\u53D1\u7ED9 { $destination } \u7684\u6D88\u606F\u2026
chat-your-peer = \u5BF9\u7B49\u8282\u70B9
chat-search-label = \u641C\u7D22\u4F1A\u8BDD\u5386\u53F2
chat-search-placeholder = \u641C\u7D22\u6D88\u606F\u3001\u8054\u7CFB\u4EBA\u6216\u94FE\u63A5
chat-search-clear = \u6E05\u9664\u641C\u7D22
chat-search-empty = \u6CA1\u6709\u5339\u914D\u641C\u7D22\u7684\u6D88\u606F\u3002
chat-conversations = \u4F1A\u8BDD
chat-conversations-all = \u5168\u90E8\u4F1A\u8BDD
chat-open-conversation = \u6253\u5F00\u4E0E { $name } \u7684\u4F1A\u8BDD
chat-log-label = \u6D88\u606F\u5386\u53F2
chat-you = \u4F60
chat-message-label = \u6765\u81EA { $sender } \u7684\u6D88\u606F
chat-reply = \u56DE\u590D
chat-reply-aria = \u56DE\u590D { $sender }
chat-reply-cancel = \u53D6\u6D88\u56DE\u590D
chat-replying-to = \u56DE\u590D\uFF1A{ $text }
chat-message-fallback = \u6B64\u524D\u7684\u6D88\u606F
chat-status-queued = \u6392\u961F\u4E2D
chat-status-sent = \u5DF2\u53D1\u9001
chat-status-delivered = \u5DF2\u9001\u8FBE
chat-status-read = \u5DF2\u8BFB
chat-status-received = \u5DF2\u63A5\u6536
chat-status-failed = \u5931\u8D25
chat-composer-title = \u65B0\u6D88\u606F
chat-file-pick = \u6DFB\u52A0\u6587\u4EF6
chat-dropzone = \u5C06\u6587\u4EF6\u62D6\u653E\u5230\u6B64\u5904\uFF0C\u6216\u6309 Enter \u9009\u62E9\u6587\u4EF6
chat-attachment-limit = \u4E00\u6B21\u6700\u591A\u53EF\u9644\u52A0 8 \u4E2A\u6587\u4EF6\u3002
chat-file-too-large = \u6B64\u6587\u4EF6\u8D85\u8FC7\u9644\u4EF6\u4E0A\u9650 { $max }\u3002
chat-uploading = \u6B63\u5728\u4E0A\u4F20 { $progress }%
chat-upload-progress = { $name } \u7684\u4E0A\u4F20\u8FDB\u5EA6
chat-upload-failed = \u6587\u4EF6\u5206\u4EAB\u5931\u8D25\uFF0C\u8BF7\u68C0\u67E5\u540E\u7AEF\u8FDE\u63A5\u540E\u91CD\u8BD5\u3002
chat-share-failed = \u540E\u7AEF\u672A\u8FD4\u56DE\u5206\u4EAB\u94FE\u63A5\u3002
chat-file-shared = { $name } \u5DF2\u51C6\u5907\u597D\u5206\u4EAB\u3002
chat-attachment-remove = \u79FB\u9664 { $name }
chat-attachment-remove-label = \u79FB\u9664
chat-copy-link = \u590D\u5236 { $name } \u7684\u5206\u4EAB\u94FE\u63A5
chat-shared-files-title = \u5DF2\u5206\u4EAB\u6587\u4EF6
chat-image-alt = { $name } \u7684\u9884\u89C8
chat-unnamed-file = \u672A\u547D\u540D\u6587\u4EF6
error-daemon-unreachable = \u65E0\u6CD5\u8FDE\u63A5\u672C\u5730 quantlinks \u540E\u7AEF\u3002\u8BF7\u4E3A\u8BE5\u72B6\u6001\u76EE\u5F55\u542F\u52A8 netd \u540E\u91CD\u8BD5\u3002
error-session-rejected = \u672C\u5730\u4F1A\u8BDD\u88AB\u62D2\u7EDD\u3002\u8BF7\u91CD\u65B0\u6253\u5F00\u542F\u52A8\u94FE\u63A5\u6216\u91CD\u542F netd \u83B7\u53D6\u65B0\u4F1A\u8BDD\u3002
error-api-mismatch = \u540E\u7AEF\u672A\u63D0\u4F9B\u6B64\u64CD\u4F5C\u3002\u8BF7\u5C06\u5E94\u7528\u4E0E\u540E\u7AEF\u66F4\u65B0\u5230\u5339\u914D\u7248\u672C\u3002
error-timeout = \u8BF7\u6C42\u8D85\u65F6\u3002\u8BF7\u68C0\u67E5\u540E\u7AEF\u662F\u5426\u54CD\u5E94\u540E\u91CD\u8BD5\u3002
error-bad-response = \u540E\u7AEF\u8FD4\u56DE\u4E86\u65E0\u6CD5\u89E3\u6790\u7684\u54CD\u5E94\u3002\u8BF7\u8FD0\u884C\u8BCA\u65AD\u68C0\u67E5\u670D\u52A1\u7248\u672C\u3002
error-permission = \u6743\u9650\u88AB\u62D2\u7EDD\u3002\u8BF7\u68C0\u67E5\u72B6\u6001\u76EE\u5F55\u6240\u6709\u6743\u548C\u5BC6\u94A5\u5E93\u8BBF\u95EE\u6743\u9650\u3002
error-generic = \u4E0E\u540E\u7AEF\u901A\u4FE1\u65F6\u51FA\u9519\u3002\u8BF7\u6253\u5F00\u8BCA\u65AD\u67E5\u770B\u5065\u5EB7\u68C0\u67E5\u4E0E\u6700\u8FD1\u65E5\u5FD7\u3002
chat-status-transmitted = \u5DF2\u4F20\u8F93
chat-status-relay-queued = \u7B49\u5F85\u4E2D\u7EE7
chat-status-expired = \u5DF2\u8FC7\u671F
deep-link-contact-loaded = \u5DF2\u52A0\u8F7D\u914D\u5BF9\u94FE\u63A5\u3002\u8BF7\u68C0\u67E5\u540D\u79F0\u5E76\u6DFB\u52A0\u8054\u7CFB\u4EBA\u3002
deep-link-invalid-contact = \u6B64\u914D\u5BF9\u94FE\u63A5\u65E0\u6548\u6216\u683C\u5F0F\u9519\u8BEF\u3002
deep-link-share-loaded = \u5DF2\u4E3A { $id } \u52A0\u8F7D\u5171\u4EAB\u94FE\u63A5\u3002
validation-contact-endpoint = \u914D\u5BF9\u94FE\u63A5\u7684\u7AEF\u70B9\u5FC5\u987B\u662F 32 \u4E2A\u5C0F\u5199\u5341\u516D\u8FDB\u5236\u5B57\u7B26\u7EC4\u6210\u7684\u7F51\u683C\u6807\u8BC6\u7B26\u3002
chat-file-endpoint-missing = \u6B64\u8054\u7CFB\u4EBA\u8FD8\u6CA1\u6709\u7F51\u683C\u7AEF\u70B9\u3002\u8BF7\u901A\u8FC7\u5305\u542B\u8BE5\u7AEF\u70B9\u7684\u65B0\u914D\u5BF9\u94FE\u63A5\u6216\u4E8C\u7EF4\u7801\u6DFB\u52A0\u8054\u7CFB\u4EBA\uFF0C\u7136\u540E\u53D1\u9001\u6587\u4EF6\u3002
chat-transfer-progress = \u6B63\u5728\u4F20\u8F93 { $progress }%
chat-file-ready = \u51C6\u5907\u53D1\u9001
chat-file-link-label = \u5171\u4EAB\u6587\u4EF6 { $name }
chat-file-preview-loading = \u6B63\u5728\u52A0\u8F7D\u6587\u4EF6\u9884\u89C8\u2026
chat-file-preview-failed = \u65E0\u6CD5\u4ECE\u8BE5\u8282\u70B9\u52A0\u8F7D\u6587\u4EF6\u3002
chat-file-preview-retry = \u91CD\u8BD5
chat-file-preview-unavailable = \u6B64\u6587\u4EF6\u7C7B\u578B\u4E0D\u652F\u6301\u5185\u8054\u9884\u89C8\u3002\u8BF7\u6539\u4E3A\u4E0B\u8F7D\u3002
chat-file-download = \u4E0B\u8F7D { $name }
setup-step-network = \u7F51\u7EDC\u4E0E\u4FDD\u62A4
setup-network-mode = \u7F51\u7EDC\u6A21\u5F0F
setup-network-mode-internet = \u5728\u7EBF \u2014 NAT \u7A7F\u900F\u4E0E\u8282\u70B9\u53D1\u73B0
setup-network-mode-lan = \u4EC5\u5C40\u57DF\u7F51 \u2014 \u672C\u5730\u7F51\u683C\uFF0C\u65E0\u516C\u7F51\u53D1\u73B0
setup-network-mode-constrained = \u53D7\u9650 \u2014 \u73B0\u573A/\u65E0\u7EBF\u7535\u9ED8\u8BA4\u503C
setup-network-mode-hint = \u9009\u62E9\u8D77\u59CB\u914D\u7F6E\u3002\u9884\u8BBE\u3001NAT \u7A7F\u900F\u548C\u53D1\u73B0\u4F1A\u4E00\u8D77\u66F4\u65B0\uFF0C\u4E4B\u540E\u4ECD\u53EF\u4FEE\u6539\u3002
setup-review-toml-hint = \u53EF\u67E5\u770B\u786E\u5207\u7684\u914D\u7F6E\u8865\u4E01\u3002\u5728\u89C4\u5212\u5E76\u786E\u8BA4\u524D\u4E0D\u4F1A\u66F4\u6539\u4EFB\u4F55\u5185\u5BB9\u3002
dashboard-throughput-sampled = \u4ECE\u5B88\u62A4\u8FDB\u7A0B\u5B57\u8282\u8BA1\u6570\u5668\u91C7\u6837
dashboard-throughput-measuring = \u6D4B\u91CF\u4E2D\u2026
dashboard-throughput-measuring-detail = \u7B49\u5F85\u7B2C\u4E8C\u6B21\u8BA1\u6570\u5668\u91C7\u6837
dashboard-throughput-unavailable = \u541E\u5410\u91CF\u4E0D\u53EF\u7528
dashboard-vpn-applied-state = \u5DF2\u5E94\u7528
dashboard-vpn-unknown = \u672A\u77E5
dashboard-vpn-pending-state = \u6709\u5F85\u5904\u7406\u7684\u66F4\u6539\u2014\u2014\u5E94\u7528\u4EE5\u4FDD\u5B58\u3002
dashboard-vpn-clean-state = \u6CA1\u6709\u5F85\u5904\u7406\u7684 VPN \u66F4\u6539\u3002
dashboard-port-hint = \u6D88\u606F UDP \u4F20\u8F93\u5DF2\u7ED1\u5B9A\uFF0C\u53EF\u63A5\u6536\u8282\u70B9\u5E27\u3002
dashboard-port-unbound-hint = \u8BF7\u5728\u8BBE\u7F6E\u4E2D\u7ED1\u5B9A\u6D88\u606F UDP \u4F20\u8F93\u6216\u68C0\u67E5\u4F20\u8F93\u914D\u7F6E\u3002
dashboard-nat-hint = \u5982\u679C\u8282\u70B9\u65E0\u6CD5\u76F4\u8FDE\uFF0C\u8BF7\u5728\u8BBE\u7F6E\u4E2D\u68C0\u67E5 NAT \u7A7F\u900F\u548C\u8282\u70B9\u53D1\u73B0\u3002
dashboard-reachability-hint = \u5206\u4EAB\u914D\u5BF9\u94FE\u63A5\uFF0C\u6216\u5728\u8054\u7CFB\u4EBA\u4E2D\u6DFB\u52A0\u8054\u7CFB\u4EBA\u4EE5\u8FDE\u63A5\u5BF9\u65B9\u3002
chat-contact-online = \u5728\u7EBF
chat-contact-offline = \u79BB\u7EBF
chat-contact-unknown = \u5728\u7EBF\u72B6\u6001\u672A\u77E5
chat-transfer-complete = \u4F20\u8F93\u5B8C\u6210
pairing-accept-title = \u914D\u5BF9\u94FE\u63A5\u5DF2\u5C31\u7EEA
pairing-accept-intro = \u6DFB\u52A0\u524D\u8BF7\u5BA1\u6838\u6B64\u8EAB\u4EFD\u63D0\u793A\u3002\u914D\u5BF9\u94FE\u63A5\u662F\u672A\u7ECF\u9A8C\u8BC1\u7684\u63D0\u793A\uFF0C\u4E0D\u4F1A\u6388\u4E88\u4EFB\u4F55\u6743\u9650\u3002
pairing-claimed-name = \u58F0\u79F0\u7684\u540D\u79F0
pairing-peer = \u8282\u70B9\u6807\u8BC6\u7B26
pairing-endpoint = \u7F51\u683C\u7AEF\u70B9
pairing-endpoint-present = \u5DF2\u5305\u542B
pairing-endpoint-missing = \u672A\u5305\u542B \u2014 \u5206\u4EAB\u6587\u4EF6\u524D\u8BF7\u83B7\u53D6\u65B0\u94FE\u63A5
pairing-accept-button = \u6DFB\u52A0\u8054\u7CFB\u4EBA
pairing-dismiss = \u5FFD\u7565
pairing-dismissed = \u5DF2\u5FFD\u7565\u914D\u5BF9\u94FE\u63A5\u3002

nav-more = \u66F4\u591A
setup-advanced = \u9AD8\u7EA7
setup-network-simple-intro = \u9009\u62E9\u6B64\u8282\u70B9\u7684\u8FDE\u63A5\u65B9\u5F0F\u3002\u5B58\u50A8\u3001\u9884\u8BBE\u3001NAT \u548C VPN \u8BE6\u60C5\u4F4D\u4E8E\u201C\u9AD8\u7EA7\u201D\u4E2D\u3002
overview-technical-details = \u6280\u672F\u8BE6\u60C5
network-plan-technical = \u6280\u672F\u5F71\u54CD
connection-direct-help = \u5DF2\u5EFA\u7ACB\u5230\u5BF9\u7AEF\u7684\u76F4\u8FDE\u8DEF\u5F84\u3002
connection-relay-help = \u7531\u4E8E\u6CA1\u6709\u76F4\u8FDE\u8DEF\u5F84\uFF0C\u6D41\u91CF\u6B63\u5728\u4F7F\u7528\u4E2D\u7EE7\u3002
connection-degraded-help = \u8282\u70B9\u53EF\u4EE5\u8BBF\u95EE\uFF0C\u4F46\u90E8\u5206\u8DEF\u5F84\u6216\u68C0\u67E5\u9700\u8981\u5904\u7406\u3002
connection-blocked-help = \u8282\u70B9\u65E0\u6CD5\u8FDE\u63A5\u5230\u5BF9\u7AEF\u3002\u8BF7\u6253\u5F00\u8BCA\u65AD\uFF0C\u6216\u786E\u8BA4\u5E94\u7528\u6B63\u5728\u8FD0\u884C\u3002

nav-messages = \u6D88\u606F
messages-title = \u6D88\u606F
messages-description = \u4E0E\u6BCF\u4F4D\u8054\u7CFB\u4EBA\u9605\u8BFB\u548C\u53D1\u9001\u52A0\u5BC6\u6D88\u606F\u3001\u6587\u4EF6\u4E0E\u56DE\u6267\u3002
chat-unread-count = { $count } \u6761\u672A\u8BFB
chat-no-preview = \u6682\u65E0\u6D88\u606F
chat-byte-count = { $used } / { $max } \u5B57\u8282
chat-enter-hint = Enter \u53D1\u9001\u3002Shift+Enter \u6362\u884C\u3002
chat-advanced = \u9AD8\u7EA7
chat-details = \u4F1A\u8BDD\u8BE6\u60C5
chat-details-all = \u9009\u62E9\u4E00\u4E2A\u4F1A\u8BDD\u4EE5\u67E5\u770B\u5BF9\u7AEF\u3001\u8DEF\u5F84\u548C\u7F51\u683C\u8BE6\u60C5\u3002
chat-peer-name = \u5BF9\u7AEF
chat-peer-id = \u5BF9\u7AEF\u6807\u8BC6
chat-peer-verified = \u5DF2\u9A8C\u8BC1\u8054\u7CFB\u4EBA
chat-peer-unverified = \u672A\u9A8C\u8BC1\u6216\u672A\u77E5\u5BF9\u7AEF
chat-contact-presence = \u5728\u7EBF\u72B6\u6001
chat-path-rtt = \u5B9E\u65F6\u8DEF\u5F84 RTT { $value } \u6BEB\u79D2
chat-path-none = \u5C1A\u65E0\u5B9E\u65F6\u8DEF\u5F84 RTT
chat-mesh-hops = \u7F51\u683C\u8DEF\u5F84 { $hops } \u8DF3\uFF0C\u7ECF\u7531 { $next }
chat-mesh-none = \u5C1A\u65E0\u7F51\u683C\u8DEF\u5F84\u8BB0\u5F55
chat-open-contact = \u6253\u5F00\u8054\u7CFB\u4EBA
chat-queue-depth = \u961F\u5217 { $count }
chat-airtime = \u7A7A\u53E3\u5360\u7528 { $value }\u2030
chat-duty-cycle-ok = \u5360\u7A7A\u6BD4\u6B63\u5E38
chat-duty-cycle-blocked = \u5360\u7A7A\u6BD4\u8D85\u9650
chat-radio-status = \u65E0\u7EBF\u7535
chat-settings-link = \u6253\u5F00\u65E0\u7EBF\u7535\u548C\u6D88\u606F\u8BBE\u7F6E
diagnostics-radio-attached = \u65E0\u7EBF\u7535\u5DF2\u8FDE\u63A5
diagnostics-radio-tx = \u65E0\u7EBF\u7535\u53D1\u9001\u5E27
diagnostics-radio-rx = \u65E0\u7EBF\u7535\u63A5\u6536\u5E27
diagnostics-radio-tx-errors = \u65E0\u7EBF\u7535\u53D1\u9001\u9519\u8BEF
diagnostics-radio-rx-dropped = \u65E0\u7EBF\u7535\u63A5\u6536\u4E22\u5F03
messages-too-long = \u6B64\u6D88\u606F\u8D85\u8FC7 64 KiB \u4E0A\u9650\u3002

shutdown-button = \u5173\u95ED\u5E76\u9000\u51FA
shutdown-button-aria = \u5173\u95ED\u6240\u6709 Quantlinks \u5E94\u7528\u5E76\u5173\u95ED\u6B64\u6807\u7B7E\u9875
shutdown-button-hint = \u505C\u6B62\u6240\u6709\u6B63\u5728\u8FD0\u884C\u7684 Quantlinks \u5E94\u7528\uFF0C\u6062\u590D\u4E3B\u673A\u7F51\u7EDC\u72B6\u6001\uFF0C\u5E76\u5728\u5173\u95ED\u5B8C\u6210\u540E\u5173\u95ED\u6B64\u6807\u7B7E\u9875\u3002
shutdown-progress = \u6B63\u5728\u5173\u95ED\u6240\u6709 Quantlinks \u5E94\u7528\u2026
shutdown-incomplete = \u65E0\u6CD5\u505C\u6B62\u6240\u6709 Quantlinks \u5E94\u7528\u3002
shutdown-timeout = \u7B49\u5F85 Quantlinks \u5E94\u7528\u505C\u6B62\u8D85\u65F6\u3002
shutdown-complete = \u6240\u6709 Quantlinks \u5E94\u7528\u5747\u5DF2\u5173\u95ED\u3002
shutdown-complete-hint = \u73B0\u5728\u53EF\u4EE5\u5173\u95ED\u6B64\u6807\u7B7E\u9875\u3002
shutdown-complete-title = Quantlinks \u5DF2\u5173\u95ED
diagnostics-telemetry-fields-required = \u542F\u7528\u516C\u5F00\u53D1\u5E03\u65F6\uFF0C\u8BF7\u81F3\u5C11\u8F93\u5165\u4E00\u4E2A\u516C\u5F00\u5B57\u6BB5\u3002

connection-state-explain = \u72B6\u6001\u539F\u56E0
connection-state-source = \u6839\u636E\u6D3B\u52A8\u5BF9\u7B49\u8282\u70B9\u3001\u6D3B\u52A8\u8DEF\u5F84\u3001\u5360\u7A7A\u6BD4\u5408\u89C4\u6027\u548C\u96A7\u9053\u8BBE\u7F6E\u5F97\u51FA\u3002\u8BF7\u5728\u201C\u8FDE\u63A5\u201D\u6216\u201C\u7F51\u7EDC\u201D\u4E2D\u66F4\u6539\u8DEF\u7531\u3002
dashboard-port-bind-default = \u4F7F\u7528\u9ED8\u8BA4 UDP \u4F20\u8F93
dashboard-port-bind-staged = \u5DF2\u6682\u5B58\u9ED8\u8BA4 UDP \u4F20\u8F93\uFF1B\u8BF7\u5728\u201C\u7F51\u7EDC\u201D\u4E2D\u67E5\u770B\u5E76\u5E94\u7528\uFF08\u4F20\u8F93\u66F4\u6539\u9700\u8981\u91CD\u542F netd\uFF09\u3002
privacy-open-settings = \u5728\u8BBE\u7F6E\u4E2D\u67E5\u770B
resolver-card = \u89E3\u6790\u5668\u548C DNS
resolver-intro = \u914D\u7F6E\u96A7\u9053 DNS \u6A21\u5F0F\u3001\u672C\u5730 DNS \u5B58\u6839\u548C\u4E0A\u6E38\u89E3\u6790\u5668\u3002
resolver-vpn-dns-mode = \u96A7\u9053 DNS \u6A21\u5F0F
resolver-stub-enabled = \u542F\u7528\u672C\u5730 DNS \u5B58\u6839
resolver-stub-listen = \u5B58\u6839\u76D1\u542C\u5730\u5740
resolver-upstream = \u4E0A\u6E38\u89E3\u6790\u5668
diagnostics-confirm-repair-required = \u4FEE\u590D\u524D\u8BF7\u52FE\u9009\u201C\u6211\u786E\u8BA4 Doctor \u4FEE\u590D\u53EF\u80FD\u4F1A\u4FEE\u6539\u4E3B\u673A\u7F51\u7EDC\u72B6\u6001\u201D\u3002
diagnostics-doctor-repaired = \u7F51\u7EDC\u4FEE\u590D\u5DF2\u5B8C\u6210\u3002
nav-workloads = \u5DE5\u4F5C\u8D1F\u8F7D
nav-policy-resilience = \u7B56\u7565\u4E0E\u97E7\u6027
section-status-desc = \u5B88\u62A4\u8FDB\u7A0B\u62A5\u544A\u7684\u5F53\u524D\u72B6\u6001\u3002
section-controls-desc = \u6B64\u4EFB\u52A1\u7684\u4E3B\u8981\u63A7\u5236\u9879\u3002
section-config-desc = \u751F\u6548\u7684\u914D\u7F6E\u503C\u53CA\u5176\u6765\u6E90\u3002
section-sharing-desc = \u53EF\u9009\u7684\u5171\u4EAB\u548C\u540C\u6B65\u5DE5\u5177\uFF0C\u5C55\u5F00\u540E\u4F7F\u7528\u3002
section-advanced-desc = \u8F83\u5C11\u4F7F\u7528\u548C\u4E13\u5BB6\u9009\u9879\uFF0C\u5C55\u5F00\u540E\u67E5\u770B\u3002
section-advanced-danger-title = \u9AD8\u7EA7\u4E0E\u7834\u574F\u6027\u64CD\u4F5C
section-danger-desc = \u6B64\u5904\u66F4\u6539\u53EF\u80FD\u4E2D\u65AD\u8FDE\u63A5\u6216\u8FD8\u539F\u4E3B\u673A\u7F51\u7EDC\u72B6\u6001\uFF0C\u8BF7\u4ED4\u7EC6\u68C0\u67E5\u3002
section-workloads-desc = \u53D7\u76D1\u7763\u7684\u4F20\u8F93\u3001\u7AD9\u70B9\u3001\u5A92\u4F53\u548C\u63D2\u4EF6\u5DE5\u4F5C\u8D1F\u8F7D\uFF0C\u542B\u751F\u547D\u5468\u671F\u72B6\u6001\u4E0E\u8D44\u6E90\u6838\u7B97\u3002
relay-section-title = \u8DEF\u7531\u3001\u4E2D\u7EE7\u4E0E VPN
relay-section-desc = \u4E86\u89E3\u4E3A\u4F55\u4F7F\u7528\u4E2D\u7EE7\u8DEF\u5F84\uFF0C\u5E76\u66F4\u6539\u8DEF\u7531\u6216\u5DF2\u4FDD\u5B58\u914D\u7F6E\u3002
relay-explanation = \u5F53\u6CA1\u6709\u76F4\u8FDE\u8DEF\u5F84\u65F6\uFF0C\u4E2D\u7EE7\u6A21\u5F0F\u901A\u8FC7\u53E6\u4E00\u4E2A\u53EF\u8FBE\u5BF9\u7B49\u8282\u70B9\u8F6C\u53D1\u52A0\u5BC6\u6D41\u91CF\u3002\u5982\u9700\u8BA9\u6B64\u8282\u70B9\u4E3A\u4ED6\u4EBA\u4E2D\u7EE7\uFF0C\u8BF7\u5728\u8DEF\u7531\u8BBE\u7F6E\u4E2D\u5141\u8BB8\u4E2D\u7EE7\u8DEF\u5F84\uFF1B\u5982\u9700\u9690\u79C1\u8DEF\u7531\uFF0C\u8BF7\u9009\u62E9\u533F\u540D\u9884\u8BBE\u6216\u542F\u7528 garlic \u8DEF\u7531\u3002\u6CA1\u6709\u76F4\u8FDE\u8DEF\u5F84\u7684\u6D3B\u8DC3\u5BF9\u7B49\u8282\u70B9\u4F1A\u663E\u793A\u4E3A\u4E2D\u7EE7\uFF0C\u76F4\u5230\u51FA\u73B0\u76F4\u8FDE\u8DEF\u5F84\u3002
relay-open-settings = \u6253\u5F00\u4E2D\u7EE7\u8BBE\u7F6E
relay-controls-title = \u4E2D\u7EE7\u8DEF\u7531\u63A7\u5236
relay-controls-desc = \u6682\u5B58\u4E2D\u7EE7\u548C\u8DEF\u7531\u914D\u7F6E\u66F4\u6539\uFF0C\u7136\u540E\u4E0E\u5176\u4ED6\u914D\u7F6E\u4E00\u8D77\u89C4\u5212\u5E76\u5E94\u7528\u3002
relay-profile-label = \u9ED8\u8BA4\u8DEF\u7531\u914D\u7F6E
relay-profile-hint = \u76F4\u8FDE\u591A\u8DEF\u5F84\u4F18\u5148\u76F4\u8FDE\uFF1B\u7D27\u51D1\u751F\u6210\u7F51\u72B6\u4F7F\u7528\u4E2D\u7EE7\uFF1Bgarlic mixnet \u589E\u52A0\u9690\u79C1\u8DF3\u6570\uFF1B\u53D7\u9650\u5305\u88F9\u670D\u52A1 E0 \u94FE\u8DEF\u3002
relay-allow-label = \u5141\u8BB8\u4E2D\u7EE7\u8DEF\u5F84
relay-allow-hint = \u5141\u8BB8\u6D41\u91CF\u5728\u6CA1\u6709\u76F4\u8FDE\u8DEF\u5F84\u65F6\u4F7F\u7528\u4E2D\u7EE7\u5BF9\u7B49\u8282\u70B9\uFF0C\u5E76\u5141\u8BB8\u6B64\u8282\u70B9\u8F6C\u53D1\u4E2D\u7EE7\u6D41\u91CF\u3002
relay-garlic-label = \u5141\u8BB8 garlic mixnet
relay-garlic-hint = \u542F\u7528\u9690\u79C1 garlic \u8DEF\u5F84\u3002\u9700\u8981\u5141\u8BB8\u4E2D\u7EE7\u8DEF\u5F84\u3002
relay-staged = \u4E2D\u7EE7\u8DEF\u7531\u5DF2\u6682\u5B58\u3002\u8BF7\u89C4\u5212\u5E76\u5E94\u7528\u914D\u7F6E\u4EE5\u6FC0\u6D3B\u3002
relay-current-state = \u5F53\u524D\u8FDE\u63A5\uFF1A{ $state }
relay-state-reason = \u539F\u56E0\uFF1A{ $reason }
connection-reason-direct = \u5B58\u5728\u76F4\u8FDE\u5BF9\u7B49\u8DEF\u5F84\u6216\u6D3B\u52A8\u96A7\u9053\u3002
connection-reason-relay = \u6CA1\u6709\u53EF\u7528\u76F4\u8FDE\u8DEF\u5F84\uFF0C\u56E0\u6B64\u6D41\u91CF\u4F7F\u7528\u4E2D\u7EE7\u8DEF\u5F84\u6216\u6D3B\u52A8\u96A7\u9053\u3002
connection-reason-degraded = \u5360\u7A7A\u6BD4\u5408\u89C4\u6027\u6216\u5B50\u7CFB\u7EDF\u68C0\u67E5\u9700\u8981\u6CE8\u610F\u3002
connection-reason-blocked = \u6CA1\u6709\u6D3B\u52A8\u7684\u5BF9\u7B49\u8282\u70B9\u3001\u8DEF\u5F84\u6216\u96A7\u9053\u3002
connection-why-title = \u4E3A\u4F55\u5904\u4E8E\u6B64\u8FDE\u63A5\u72B6\u6001
diagnostics-connectivity-title = \u8FDE\u63A5\u8BCA\u65AD
diagnostics-connectivity-desc = \u65E0\u7EBF\u7535\u8C03\u5236\u89E3\u8C03\u5668\u3001\u7F51\u72B6\u8DEF\u5F84\u3001\u53D7\u9650\u4F20\u8F93\u548C\u5FEB\u901F\u8DEF\u5F84\u96A7\u9053\u8BA1\u6570\u5668\u3002
diagnostics-privacy-title = \u9690\u79C1\u4E0E\u9065\u6D4B
diagnostics-privacy-desc = \u67E5\u770B\u9065\u6D4B\u540C\u610F\u72B6\u6001\u4EE5\u53CA\u516C\u5171\u63A5\u6536\u662F\u5426\u8FD0\u884C\u3002\u540C\u610F\u9ED8\u8BA4\u5173\u95ED\uFF0C\u5E76\u5728\u64A4\u9500\u524D\u6301\u7EED\u6709\u6548\u3002
diagnostics-support-title = \u652F\u6301\u3001\u6CC4\u6F0F\u6D4B\u8BD5\u4E0E\u4FEE\u590D
diagnostics-support-desc = \u8FD0\u884C\u9694\u79BB\u68C0\u67E5\u3001\u68C0\u67E5\u6216\u4FEE\u590D\u4E3B\u673A\u7F51\u7EDC\uFF0C\u5E76\u4EA4\u6362\u53D7\u9650\u652F\u6301\u5305\u3002
diagnostics-advanced-title = \u9AD8\u7EA7\uFF1A\u65E5\u5FD7\u3001\u6307\u6807\u4E0E\u66F4\u65B0
diagnostics-advanced-desc = \u6709\u754C\u65E5\u5FD7\u3001\u94FE\u8DEF\u9884\u7B97\u3001\u805A\u5408\u6307\u6807\u3001\u63A2\u9488\u548C\u7B7E\u540D\u7248\u672C\u66F4\u65B0\u3002
connect-intent-title = \u5F53\u524D\u8FDE\u63A5\u610F\u56FE
connect-intent-desc = \u9009\u62E9\u66F4\u6539\u524D\u5B88\u62A4\u8FDB\u7A0B\u7684\u6D3B\u52A8\u9884\u8BBE\u548C\u6D3E\u751F\u8FDE\u63A5\u72B6\u6001\u3002
connect-routing-card = \u8DEF\u7531\u80FD\u529B
connect-routing-desc = \u6240\u9009\u9884\u8BBE\u5BF9\u5E94\u7684\u8DEF\u7531\u914D\u7F6E\u548C\u4E2D\u7EE7\u80FD\u529B\u3002\u5E94\u7528\u524D\u8BF7\u5728\u7F51\u7EDC\u4E2D\u68C0\u67E5\u3002
connect-routing-link = \u6253\u5F00\u7F51\u7EDC\u8DEF\u7531\u63A7\u5236
messages-inbox-title = \u6536\u4EF6\u7BB1\u4E0E\u4F1A\u8BDD
messages-inbox-desc = \u9009\u62E9\u4F1A\u8BDD\u3001\u9605\u8BFB\u6D88\u606F\u7EBF\u5E76\u641C\u7D22\u5386\u53F2\u8BB0\u5F55\u3002
messages-composer-desc = \u4E3A\u6240\u9009\u76EE\u6807\u64B0\u5199\u6D88\u606F\u5E76\u9644\u52A0\u6587\u4EF6\u3002
messages-details-desc = \u6240\u9009\u4F1A\u8BDD\u7684\u8054\u7CFB\u4EBA\u9A8C\u8BC1\u4E0E\u5728\u7EBF\u72B6\u6001\u3002\u7F51\u7EDC\u548C\u65E0\u7EBF\u7535\u8BE6\u60C5\u4FDD\u7559\u5728\u8BCA\u65AD\u4E2D\u3002
messages-shared-files-desc = \u672C\u6B21\u4F1A\u8BDD\u53D1\u9001\u7684\u6587\u4EF6\u53CA\u5176\u4F20\u8F93\u72B6\u6001\u548C\u5171\u4EAB\u94FE\u63A5\u3002
chat-shared-files-empty = \u672C\u6B21\u4F1A\u8BDD\u5C1A\u65E0\u5171\u4EAB\u6587\u4EF6\u3002
settings-section-identity-title = \u8EAB\u4EFD\u4E0E\u8282\u70B9
settings-section-identity-desc = \u8282\u70B9\u89D2\u8272\u3001\u663E\u793A\u540D\u79F0\u548C\u610F\u56FE\u9884\u8BBE\u3002
settings-section-network-title = \u7F51\u7EDC\u4E0E\u6D88\u606F\u4F20\u8F93
settings-section-network-desc = \u76D1\u542C\u7AEF\u53E3\u3001\u5BF9\u7B49\u8282\u70B9\u9650\u5236\u3001\u53D1\u73B0\u3001UDP/\u65E0\u7EBF\u7535\u4F20\u8F93\u548C\u8D21\u732E\u9650\u5236\u3002
settings-section-dns-title = DNS \u4E0E\u89E3\u6790\u5668
settings-section-dns-desc = \u96A7\u9053 DNS \u6A21\u5F0F\u3001\u672C\u5730 DNS \u6869\u3001\u4E0A\u6E38\u89E3\u6790\u5668\u548C DNS \u963B\u6B62\u5217\u8868\u3002
settings-section-routing-title = \u8DEF\u7531\u3001VPN \u4E0E\u5B89\u5168
settings-section-routing-desc = \u8DEF\u5F84\u9009\u62E9\u3001\u4E2D\u7EE7\u548C mixnet \u80FD\u529B\u3001VPN \u96A7\u9053\u884C\u4E3A\u3001kill switch \u548C\u8DEF\u7531\u3002
settings-section-advanced-title = \u9AD8\u7EA7\uFF1A\u5B58\u50A8\u3001\u65E0\u7EBF\u7535\u3001\u63D2\u4EF6\u3001\u9065\u6D4B\u3001\u52A0\u5BC6\u4E0E\u5BC6\u94A5
settings-section-advanced-desc = \u8F83\u5C11\u4F7F\u7528\u7684\u8BBE\u7F6E\uFF0C\u5982\u5B58\u50A8\u3001\u65E0\u7EBF\u7535\u786C\u4EF6\u3001\u63D2\u4EF6\u3001\u9065\u6D4B\u63A5\u6536\u3001\u52A0\u5BC6\u548C\u5BC6\u94A5\u53E5\u67C4\u3002
settings-staged-title = \u5E94\u7528\u6682\u5B58\u66F4\u6539
settings-staged-desc = \u7F16\u8F91\u4F1A\u4FDD\u7559\u5728\u6B64\u6682\u5B58\uFF0C\u76F4\u5230\u4F60\u5E94\u7528\u3002
settings-staged-none = \u6CA1\u6709\u6682\u5B58\u7684\u8BBE\u7F6E\u66F4\u6539\u3002\u8BF7\u5728\u4E0A\u65B9\u7F16\u8F91\u8BBE\u7F6E\uFF0C\u7136\u540E\u89C4\u5212\u5E76\u5E94\u7528\u3002
settings-staged-count = { $count } \u9879\u6682\u5B58\u66F4\u6539
settings-staged-change = { $key }\uFF1A{ $old } \u2192 { $new }
settings-staged-plan = \u89C4\u5212\u6682\u5B58\u66F4\u6539
settings-staged-apply = \u5E94\u7528\u6682\u5B58\u66F4\u6539
settings-staged-discard = \u653E\u5F03\u6682\u5B58\u66F4\u6539
settings-staged-discarded = \u5DF2\u653E\u5F03\u6682\u5B58\u7684\u8BBE\u7F6E\u66F4\u6539\u3002
settings-staged-open = \u5728\u7F51\u7EDC\u4E2D\u68C0\u67E5
settings-staged-plan-ready = \u6682\u5B58\u8BBE\u7F6E\u8BA1\u5212\u5DF2\u5C31\u7EEA\u3002\u5E94\u7528\u524D\u8BF7\u786E\u8BA4\u8BA1\u5212\u3002
settings-restart-required = \u9700\u8981\u91CD\u542F\u5B88\u62A4\u8FDB\u7A0B
settings-restart-hint = \u6B64\u66F4\u6539\u5728\u5B88\u62A4\u8FDB\u7A0B\u91CD\u542F\u540E\u751F\u6548\u3002
settings-staged-plan-missing = \u89C4\u5212\u524D\u8BF7\u5148\u6682\u5B58\u81F3\u5C11\u4E00\u9879\u8BBE\u7F6E\u3002
settings-staged-confirm = \u6211\u5DF2\u68C0\u67E5\u6682\u5B58\u8BA1\u5212\u5E76\u786E\u8BA4\u5E94\u7528\u3002
docs-group-start = \u5165\u95E8
docs-group-day-to-day = \u65E5\u5E38\u4EFB\u52A1
docs-group-network = \u7F51\u7EDC\u4E0E\u8DEF\u7531
docs-group-operations = \u8FD0\u7EF4
docs-group-reference = \u63A7\u5236\u4E0E\u53C2\u8003
routing-profile-direct-multipath = \u76F4\u8FDE\u591A\u8DEF\u5F84\uFF08\u914D\u7F6E A\uFF09
routing-profile-compact-spanning-mesh = \u7D27\u51D1\u751F\u6210\u7F51\u72B6\uFF08\u914D\u7F6E B\uFF09
routing-profile-garlic-mixnet = Garlic mixnet\uFF08\u914D\u7F6E C\uFF09
routing-profile-constrained-parcel = \u53D7\u9650\u5305\u88F9\uFF08\u914D\u7F6E D\uFF09
workloads-title = \u5DE5\u4F5C\u8D1F\u8F7D
policy-resilience-title = \u7B56\u7565\u4E0E\u97E7\u6027
github-link-label = GitHub \u4ED3\u5E93
github-link-aria = \u5728 GitHub \u4E0A\u6253\u5F00 quantlinks \u4ED3\u5E93
workload-actions = \u64CD\u4F5C
workload-action-start = \u542F\u52A8
workload-action-stop = \u505C\u6B62
workload-action-restart = \u91CD\u542F
workload-action-confirm = \u6211\u786E\u8BA4\u5BF9\u6B64\u5DE5\u4F5C\u8D1F\u8F7D\u5206\u533A\u6267\u884C\u542F\u52A8\u3001\u505C\u6B62\u548C\u91CD\u542F\u64CD\u4F5C\u3002
workload-action-aria-start = \u542F\u52A8\u5DE5\u4F5C\u8D1F\u8F7D { $id }
workload-action-aria-stop = \u505C\u6B62\u5DE5\u4F5C\u8D1F\u8F7D { $id }
workload-action-aria-restart = \u91CD\u542F\u5DE5\u4F5C\u8D1F\u8F7D { $id }
workload-action-required = \u7EE7\u7EED\u524D\u8BF7\u786E\u8BA4\u5DE5\u4F5C\u8D1F\u8F7D\u751F\u547D\u5468\u671F\u64CD\u4F5C\u3002
workload-action-done = \u5DE5\u4F5C\u8D1F\u8F7D { $id }\uFF1A\u5DF2\u8BF7\u6C42 { $action }\uFF08{ $state }\uFF09\u3002
workloads-other-title = \u5176\u4ED6\u53D7\u76D1\u7763\u5DE5\u4F5C\u8D1F\u8F7D
workloads-other-desc = \u96A7\u9053\u3001\u8BF7\u6C42\u53CA\u5176\u4ED6\u53D7\u76D1\u7763\u5DE5\u4F5C\u8D1F\u8F7D\u53CA\u5176\u751F\u547D\u5468\u671F\u63A7\u5236\u3002
transfer-start-title = \u542F\u52A8\u4F20\u8F93
transfer-start-desc = \u5411\u8054\u7CFB\u4EBA\u7684\u7F51\u72B6\u7AEF\u70B9\u53D1\u9001\u7ECF\u6821\u9A8C\u4E14\u53EF\u6062\u590D\u7684\u8D44\u6E90\uFF0C\u5E76\u5728\u6B64\u8DDF\u8E2A\u3002
transfer-destination-label = \u76EE\u6807\u7F51\u72B6\u7AEF\u70B9
transfer-destination-placeholder = 32 \u4F4D\u5C0F\u5199\u5341\u516D\u8FDB\u5236\u7AEF\u70B9 ID
transfer-payload-label = \u6587\u672C\u8D1F\u8F7D
transfer-file-label = \u6216\u9009\u62E9\u6587\u4EF6
transfer-start-button = \u542F\u52A8\u4F20\u8F93
transfer-start-required = \u8BF7\u8F93\u5165\u6709\u6548\u7684 32 \u4F4D\u76EE\u6807\u7AEF\u70B9\u4EE5\u53CA\u8D1F\u8F7D\u6216\u6587\u4EF6\u3002
transfer-started = \u4F20\u8F93 { $id } \u5DF2\u542F\u52A8\uFF0C\u5171 { $bytes } \u5B57\u8282\u3002
transfer-current-title = \u6D3B\u52A8\u8D44\u6E90\u4F20\u8F93
transfer-current-empty = \u5F53\u524D\u6CA1\u6709\u6D3B\u52A8\u7684\u8D44\u6E90\u4F20\u8F93\u3002
site-host-title = \u6258\u7BA1\u5E76\u5171\u4EAB\u7AD9\u70B9
site-host-desc = \u53D1\u5E03 p2p:// \u7AD9\u70B9\u63CF\u8FF0\u7B26\u5E76\u901A\u8FC7\u672C\u5730\u7F51\u5173 /p2p/<site>/ \u5171\u4EAB\u3002
site-host-target-label = \u7AD9\u70B9\u8DEF\u5F84\u6216\u522B\u540D
site-host-target-placeholder = \u4F8B\u5982 notes \u6216 /srv/site
site-host-label-label = \u663E\u793A\u6807\u7B7E\uFF08\u53EF\u9009\uFF09
site-host-expiry-label = \u5171\u4EAB\u8FC7\u671F\u79D2\u6570\uFF080 = \u6C38\u4E0D\u8FC7\u671F\uFF09
site-host-button = \u6258\u7BA1\u5E76\u521B\u5EFA\u5171\u4EAB\u94FE\u63A5
site-host-required = \u6258\u7BA1\u524D\u8BF7\u8F93\u5165\u7AD9\u70B9\u76EE\u6807\u3002
site-hosted = \u7AD9\u70B9\u5171\u4EAB\u94FE\u63A5\u5DF2\u521B\u5EFA\uFF1Ap2p://share/{ $id }
site-links-title = \u5DF2\u6258\u7BA1\u7AD9\u70B9\u94FE\u63A5
site-links-empty = \u5C1A\u65E0\u7AD9\u70B9\u5171\u4EAB\u94FE\u63A5\u3002
site-gateway-link = \u7F51\u5173 URL\uFF1A{ $url }
media-control-title = \u5A92\u4F53\u4E0E\u901A\u8BDD\u63A7\u5236
media-control-desc = \u542F\u7528\u4E00\u952E\u901A\u8BDD\u6216\u5355\u5411\u89C6\u9891\u5E76\u5E94\u7528\u5A92\u4F53\u914D\u7F6E\u3002
media-ptt-label = \u542F\u7528\u4E00\u952E\u901A\u8BDD\u8BED\u97F3
media-video-label = \u542F\u7528\u5355\u5411\u5B9E\u65F6\u89C6\u9891
media-fps-label = \u6700\u5927\u89C6\u9891\u5E27\u7387
media-bitrate-label = \u6700\u5927\u89C6\u9891\u6BD4\u7279\u7387\uFF08bps\uFF09
media-stage-button = \u6682\u5B58\u5A92\u4F53\u8BBE\u7F6E\u4EE5\u4F9B\u68C0\u67E5
media-settings-staged = \u5A92\u4F53\u8BBE\u7F6E\u5DF2\u6682\u5B58\uFF1B\u8BF7\u5728\u7F51\u7EDC\u4E2D\u68C0\u67E5\u5E76\u5E94\u7528\u914D\u7F6E\u3002
media-invalid = \u8BF7\u68C0\u67E5\u5A92\u4F53\u5E27\u7387\u548C\u6BD4\u7279\u7387\u503C\u3002
chat-transport-title = \u624B\u52A8\u4F20\u8F93\u4EA4\u6362
chat-transport-desc = \u81EA\u52A8\u4EA4\u6362\u4E0D\u53EF\u7528\u65F6\uFF0C\u6392\u7A7A\u6392\u961F\u5E27\u6216\u63A5\u6536\u63D0\u4F9B\u7684\u4F20\u8F93\u5E27\u3002
chat-transport-max-label = \u6700\u591A\u6392\u7A7A\u5E27\u6570
chat-transport-transmit = \u53D1\u9001\u6392\u961F\u5E27
chat-transport-transmitted = \u5DF2\u6392\u7A7A { $frames } \u5E27\uFF1B\u5269\u4F59 { $remaining } \u5E27\u3002
chat-transport-frames-label = \u5165\u7AD9\u5E27 JSON
chat-transport-frames-placeholder = [{"message_id":"msg-example","source":"alpha","destination":"beta","envelope":"e3","bytes":[]}]
chat-transport-ingest = \u63A5\u6536\u5E27
chat-transport-ingested = \u5DF2\u63A5\u53D7 { $accepted }\uFF0C\u5DF2\u63A5\u6536 { $received }\uFF0C\u5DF2\u4E2D\u7EE7 { $relayed }\uFF0C\u5DF2\u62D2\u7EDD { $rejected }\u3002
chat-transport-invalid = \u8BF7\u8F93\u5165\u6D88\u606F\u5E27\u7684 JSON \u6570\u7EC4\u3002
media-stage-help = \u5A92\u4F53\u63A7\u5236\u4F1A\u6682\u5B58\u914D\u7F6E\u65B9\u6848\uFF1B\u5728\u7F51\u7EDC\u4E2D\u786E\u8BA4\u5E76\u5E94\u7528\u8BA1\u5212\u524D\u4E0D\u4F1A\u66F4\u6539\u4EFB\u4F55\u5185\u5BB9\u3002
workload-actions-help = \u542F\u52A8\u3001\u505C\u6B62\u548C\u91CD\u542F\u64CD\u4F5C\u9700\u8981\u52FE\u9009\u5206\u533A\u786E\u8BA4\u6846\uFF0C\u5E76\u8C03\u7528\u5B88\u62A4\u8FDB\u7A0B\u5DE5\u4F5C\u8D1F\u8F7D\u76D1\u7763\u5668\u3002
transfer-start-help = \u51FA\u7AD9\u8D44\u6E90\u4F20\u8F93\u5728\u53D7\u9650\u94FE\u8DEF\u4E0A\u5206\u5757\u4E14\u53EF\u6062\u590D\uFF0C\u5E76\u663E\u793A\u5728\u8BCA\u65AD\u7684\u8D44\u6E90\u4F20\u8F93\u4E2D\u3002
site-host-help = \u7AD9\u70B9\u5171\u4EAB\u94FE\u63A5\u662F\u672C\u5730 p2p:// \u63CF\u8FF0\u7B26\uFF1B\u901A\u8FC7\u672C\u5730\u7F51\u5173\u63D0\u4F9B\u7AD9\u70B9\u6E05\u5355\u5E76\u5728\u6B64\u63A7\u5236\u7AD9\u70B9\u5DE5\u4F5C\u8D1F\u8F7D\u3002
github-link-help = GitHub \u4ED3\u5E93\u94FE\u63A5\u4F1A\u5728\u6D4F\u89C8\u5668\u4E2D\u6253\u5F00\u9879\u76EE\u6E90\u7801\u3001\u95EE\u9898\u3001\u8BA8\u8BBA\u548C\u53D1\u5E03\u7248\u672C\u3002
network-apply-card = \u5E94\u7528\u914D\u7F6E
media-settings-applied = \u5A92\u4F53\u8BBE\u7F6E\u5DF2\u5E94\u7528\u3002

owner-access-title = \u6240\u6709\u8005\u5BA1\u6279\u4E0E\u670D\u52A1
owner-access-intro = \u5E94\u7528\u7531\u6240\u6709\u8005\u7B7E\u540D\u7684\u914D\u5BF9\u5BA1\u6279\u3001\u64A4\u9500\u3001\u670D\u52A1\u5BC6\u94A5\u6CE8\u518C\u548C\u8FDC\u7A0B\u9080\u8BF7\u3002\u6240\u6709\u8005\u79C1\u94A5\u4FDD\u7559\u5728\u53D7\u4FDD\u62A4\u7684\u5BC6\u94A5\u5E93\u4E2D\uFF0C\u4EC5\u5728\u4F7F\u7528\u8F93\u5165\u7684\u5BC6\u7801\u77ED\u8BED\u65F6\u89E3\u9501\u3002
owner-access-passphrase = \u6240\u6709\u8005\u5BC6\u94A5\u5BC6\u7801\u77ED\u8BED
owner-access-grant = \u6388\u6743\uFF08\u80FD\u529B:\u7C7B\u578B[:\u8D44\u6E90]\uFF09
owner-access-days = \u6388\u6743\u6709\u6548\u671F\uFF08\u5929\uFF09
owner-access-revoke-id = \u8981\u64A4\u9500\u7684\u6388\u6743\u6807\u8BC6\u7B26
owner-access-mailbox = \u670D\u52A1\u90AE\u7BB1
owner-access-endpoint = \u8FDC\u7A0B\u76D1\u542C\u6216\u9080\u8BF7\u7AEF\u70B9
owner-access-refresh = \u5237\u65B0\u72B6\u6001
owner-access-pending = \u5F85\u5904\u7406\u7684\u914D\u5BF9\u8BF7\u6C42
owner-access-pending-loaded = \u5F85\u5904\u7406\u8BF7\u6C42\u5DF2\u5237\u65B0
owner-access-approve = \u6279\u51C6\u914D\u5BF9
owner-access-deny = \u62D2\u7EDD
owner-access-services = \u5217\u51FA\u670D\u52A1\u5BC6\u94A5
owner-access-remote-status = \u8FDC\u7A0B\u76D1\u542C\u72B6\u6001
owner-access-revoke = \u64A4\u9500\u6388\u6743
owner-access-enroll-service = \u6CE8\u518C\u670D\u52A1\u5BC6\u94A5
owner-access-invite = \u521B\u5EFA\u8FDC\u7A0B\u9080\u8BF7
owner-access-enable-remote = \u542F\u7528\u8FDC\u7A0B\u76D1\u542C
owner-access-disable-remote = \u7981\u7528\u8FDC\u7A0B\u76D1\u542C
`,ar:`# Machine-generated translation; pending human review.
# quantlinks control plane UI catalog (ar)
app-title = Quantlinks
skip-content = \u0627\u0646\u062A\u0642\u0644 \u0625\u0644\u0649 \u0627\u0644\u0645\u062D\u062A\u0648\u0649 \u0627\u0644\u0631\u0626\u064A\u0633\u064A
nav-label = \u0627\u0644\u062A\u0646\u0642\u0644 \u0627\u0644\u0631\u0626\u064A\u0633\u064A
nav-overview = \u0646\u0638\u0631\u0629 \u0639\u0627\u0645\u0629
nav-connect = \u0627\u0644\u0627\u062A\u0635\u0627\u0644
nav-peers-requests = \u062C\u0647\u0627\u062A \u0627\u0644\u0627\u062A\u0635\u0627\u0644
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
notice-dismiss = \u0625\u063A\u0644\u0627\u0642 \u0627\u0644\u0631\u0633\u0627\u0644\u0629
help-link-aria = \u0627\u0641\u062A\u062D \u0627\u0644\u0645\u0633\u0627\u0639\u062F\u0629 \u0644\u0640 { $control }
loading = \u062C\u0627\u0631\u064D \u0627\u0644\u062A\u062D\u0645\u064A\u0644\u2026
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
overview-intro = \u062A\u062D\u0642\u0642 \u0645\u0645\u0627 \u0625\u0630\u0627 \u0643\u0646\u062A \u0645\u062A\u0635\u0644\u064B\u0627\u060C \u0648\u0623\u0636\u0641 \u062C\u0647\u0627\u062A \u0627\u062A\u0635\u0627\u0644\u060C \u0648\u0627\u0637\u0651\u0644\u0639 \u0639\u0644\u0649 \u062D\u0627\u0644\u0629 \u0627\u0644\u0639\u0642\u062F\u0629 \u0628\u0633\u0631\u0639\u0629.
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
peers-title = \u062C\u0647\u0627\u062A \u0627\u0644\u0627\u062A\u0635\u0627\u0644
peers-intro = \u0623\u0636\u0641 \u0623\u0634\u062E\u0627\u0635\u064B\u0627 \u0639\u0628\u0631 \u0631\u0627\u0628\u0637 \u0627\u0642\u062A\u0631\u0627\u0646 \u0623\u0648 \u0631\u0645\u0632 QR. \u062A\u0638\u0647\u0631 \u0637\u0644\u0628\u0627\u062A \u0623\u0630\u0648\u0646\u0627\u062A \u0627\u0644\u062A\u0637\u0628\u064A\u0642 \u0623\u062F\u0646\u0627\u0647 \u0639\u0646\u062F\u0645\u0627 \u062A\u0637\u0644\u0628 \u0639\u0642\u062F\u0629 \u0623\u062E\u0631\u0649 \u0627\u0644\u0648\u0635\u0648\u0644.
peers-summary-card = \u0645\u0644\u062E\u0635 \u0627\u0644\u0623\u0642\u0631\u0627\u0646
requests-title = \u0627\u0644\u0648\u0627\u0631\u062F\u0627\u062A \u0627\u0644\u0645\u0639\u0644\u0642\u0629 \u0644\u0644\u062A\u0641\u0648\u064A\u0636
requests-intro = \u0631\u0627\u062C\u0639 \u0627\u0644\u062A\u0623\u062B\u064A\u0631 \u0648\u0633\u0644\u0633\u0644\u0629 \u0627\u0644\u0645\u0635\u062F\u0631 \u0648\u0627\u0644\u0646\u0637\u0627\u0642 \u0642\u0628\u0644 \u0645\u0646\u062D \u0627\u0644\u0635\u0644\u0627\u062D\u064A\u0629. \u0644\u0627 \u062A\u0643\u0634\u0641 \u0645\u0631\u0627\u062C\u0639\u0629 \u0627\u0644\u0637\u0644\u0628 \u0623\u064A \u0631\u0645\u0632 \u0623\u0648\u0644\u064A.
requests-empty = \u0644\u0627 \u062A\u0648\u062C\u062F \u0637\u0644\u0628\u0627\u062A \u0623\u0630\u0648\u0646\u0627\u062A \u0644\u0644\u062A\u0637\u0628\u064A\u0642.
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
network-kill-switch-on = \u062A\u0645 \u062A\u0641\u0639\u064A\u0644 \u0645\u0641\u062A\u0627\u062D \u0627\u0644\u0625\u064A\u0642\u0627\u0641.
network-kill-switch-off = \u062A\u0645 \u062A\u0639\u0637\u064A\u0644 \u0645\u0641\u062A\u0627\u062D \u0627\u0644\u0625\u064A\u0642\u0627\u0641.
network-emergency-card = \u0625\u064A\u0642\u0627\u0641 \u0637\u0627\u0631\u0626
network-emergency-stop = \u0625\u064A\u0642\u0627\u0641 \u0637\u0627\u0631\u0626
network-emergency-confirm = \u0623\u0624\u0643\u062F \u0623\u0646 \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0627\u0644\u0637\u0627\u0631\u0626 \u0642\u062F \u064A\u0641\u0643\u0643 \u0627\u0644\u0623\u0646\u0641\u0627\u0642 \u0648\u064A\u0633\u062A\u0639\u064A\u062F \u0634\u0628\u0643\u0629 \u0627\u0644\u0645\u0636\u064A\u0641.
network-emergency-complete = \u0627\u0643\u062A\u0645\u0644 \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0627\u0644\u0637\u0627\u0631\u0626.
network-emergency-incomplete = \u0627\u0646\u062A\u0647\u0649 \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0627\u0644\u0637\u0627\u0631\u0626 \u0645\u0639 \u062E\u0637\u0648\u0627\u062A \u063A\u064A\u0631 \u0645\u0643\u062A\u0645\u0644\u0629.
network-plan-card = \u062A\u062E\u0637\u064A\u0637 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0648\u062A\u0637\u0628\u064A\u0642\u0647\u0627
network-plan-diff = \u0631\u0642\u0639\u0629 TOML \u0644\u0644\u062A\u0643\u0648\u064A\u0646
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
messages-sent = \u0627\u0644\u0631\u0633\u0627\u0644\u0629 \u0641\u064A \u0642\u0627\u0626\u0645\u0629 \u0627\u0644\u0627\u0646\u062A\u0638\u0627\u0631. \u0633\u062A\u064F\u0631\u0633\u0644 \u0639\u0646\u062F \u0627\u0644\u0627\u062A\u0635\u0627\u0644.
messages-empty = \u0644\u0627 \u062A\u0648\u062C\u062F \u0631\u0633\u0627\u0626\u0644 \u0628\u0639\u062F. \u0623\u0636\u0641 \u062C\u0647\u0629 \u0627\u062A\u0635\u0627\u0644 \u062B\u0645 \u0623\u0631\u0633\u0644 \u0627\u0644\u0631\u0633\u0627\u0644\u0629 \u0627\u0644\u0623\u0648\u0644\u0649.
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
setup-step-role = \u0625\u0646\u0647\u0627\u0621 \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0648\u062C\u0651\u064E\u0647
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
people-link-unavailable = \u0631\u0627\u0628\u0637 \u0627\u0644\u0627\u0642\u062A\u0631\u0627\u0646 \u063A\u064A\u0631 \u062C\u0627\u0647\u0632 \u0628\u0639\u062F. \u0627\u0646\u062A\u0638\u0631 \u062D\u062A\u0649 \u062A\u0646\u062A\u0647\u064A \u0627\u0644\u0639\u0642\u062F\u0629 \u0645\u0646 \u0627\u0644\u062A\u0634\u063A\u064A\u0644\u060C \u062B\u0645 \u0627\u0646\u0633\u062E \u0627\u0644\u0631\u0627\u0628\u0637 \u0623\u0648 \u0627\u0645\u0633\u062D \u0631\u0645\u0632 QR.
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
contact-profile-label = \u0645\u0644\u0641 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 { $name }
contact-profile-title = \u0627\u0644\u0645\u0644\u0641 \u0627\u0644\u0634\u062E\u0635\u064A
contact-profile-peer-label = \u0645\u0639\u0631\u0651\u0641 \u0627\u0644\u0646\u0638\u064A\u0631
contact-services-title = \u0627\u0644\u062E\u062F\u0645\u0627\u062A \u0627\u0644\u0645\u0648\u0642\u0651\u0639\u0629
contact-services-empty = \u0644\u0645 \u064A\u062A\u0645 \u0627\u0644\u0625\u0639\u0644\u0627\u0646 \u0639\u0646 \u0623\u064A \u0648\u0635\u0641 \u062E\u062F\u0645\u0629 \u0645\u0648\u0642\u0651\u0639 \u0628\u0639\u062F.
contact-services-refresh = \u062A\u062D\u062F\u064A\u062B \u0627\u0644\u062E\u062F\u0645\u0627\u062A
contact-services-refresh-action = \u062A\u062D\u062F\u064A\u062B \u062E\u062F\u0645\u0627\u062A { $name }
contact-services-refreshed = \u062A\u0645 \u062A\u062D\u062F\u064A\u062B \u0623\u0648\u0635\u0627\u0641 \u062E\u062F\u0645\u0627\u062A { $name }.
contact-services-none = \u0644\u0645 \u064A\u062A\u0645 \u0627\u0644\u0639\u062B\u0648\u0631 \u0639\u0644\u0649 \u0623\u0648\u0635\u0627\u0641 \u062E\u062F\u0645\u0627\u062A \u0645\u0648\u0642\u0651\u0639\u0629 \u0644\u0640 { $name }.
contact-service-signed = \u062A\u0645 \u0627\u0644\u062A\u062D\u0642\u0642 \u0645\u0646 \u0627\u0644\u062A\u0648\u0642\u064A\u0639 \xB7 \u0627\u0644\u062A\u0633\u0644\u0633\u0644 { $sequence }
contact-service-expires = \u064A\u0646\u062A\u0647\u064A \u0641\u064A { $date }
contact-service-verified = \u0645\u0648\u062B\u0651\u0642
service-kind-chat = \u0645\u062D\u0627\u062F\u062B\u0629
service-kind-file-transfer = \u0646\u0642\u0644 \u0627\u0644\u0645\u0644\u0641\u0627\u062A
service-kind-site = \u0645\u0648\u0642\u0639
service-kind-media = \u0648\u0633\u0627\u0626\u0637
service-kind-vpn = \u0634\u0628\u0643\u0629 \u062E\u0627\u0635\u0629
service-kind-plugin = \u0625\u0636\u0627\u0641\u0629
service-kind-gateway = \u0628\u0648\u0627\u0628\u0629
service-kind-other = \u062E\u062F\u0645\u0629
safety-calculating = \u062C\u0627\u0631\u064D \u062D\u0633\u0627\u0628 \u0631\u0642\u0645 \u0627\u0644\u0623\u0645\u0627\u0646\u2026
safety-unavailable = \u0631\u0642\u0645 \u0627\u0644\u0623\u0645\u0627\u0646 \u063A\u064A\u0631 \u0645\u062A\u0627\u062D \u0641\u064A \u0647\u0630\u0627 \u0627\u0644\u0633\u064A\u0627\u0642.
safety-local-missing = \u0623\u0636\u0641 \u0645\u0639\u0631\u0651\u0641\u064B\u0627 \u0645\u062D\u0644\u064A\u064B\u0627 \u0642\u0628\u0644 \u0627\u0644\u0645\u0642\u0627\u0631\u0646\u0629.
safety-number-label = \u0631\u0642\u0645 \u0627\u0644\u0623\u0645\u0627\u0646
safety-your-number-label = \u0631\u0642\u0645 \u0627\u0644\u0623\u0645\u0627\u0646 \u0627\u0644\u062E\u0627\u0635 \u0628\u0643
safety-your-number-explainer = \u0634\u0627\u0631\u0643 \u0647\u0630\u0627 \u0627\u0644\u0631\u0642\u0645 \u0639\u0628\u0631 \u0642\u0646\u0627\u0629 \u0645\u0646\u0641\u0635\u0644\u0629 \u0644\u064A\u062A\u0645\u0643\u0646 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0645\u0646 \u0645\u0642\u0627\u0631\u0646\u062A\u0647 \u0628\u0631\u0642\u0645 \u0627\u0644\u0623\u0645\u0627\u0646 \u0627\u0644\u0645\u0639\u0631\u0648\u0636 \u0639\u0644\u0649 \u0628\u0637\u0627\u0642\u0629 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0627\u0644\u062E\u0627\u0635\u0629 \u0628\u0647 \u0644\u0643. \u064A\u064F\u0634\u062A\u0642 \u0645\u0646 \u0645\u0639\u0631\u0651\u0641 \u0646\u0642\u0637\u0629 \u0646\u0647\u0627\u064A\u0629 \u0627\u0644\u0634\u0628\u0643\u0629 \u0627\u0644\u0645\u0634\u0631\u0651\u0643\u0629 \u0648\u0647\u0648 \u0648\u0633\u064A\u0644\u0629 \u062A\u062D\u0642\u0642 \u0645\u062D\u0644\u064A\u0629 \u0641\u0642\u0637.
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

nav-setup = \u0627\u0644\u0625\u0639\u062F\u0627\u062F
setup-wizard-title = \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0648\u062C\u0651\u0647
setup-wizard-intro = \u0623\u0646\u0634\u0626 \u0647\u0648\u064A\u0629 \u0627\u0644\u0639\u0642\u062F\u0629 \u0648\u0627\u062E\u062A\u0631 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0627\u0641\u062A\u0631\u0627\u0636\u064A\u0629 \u0627\u0644\u0630\u0643\u064A\u0629 \u0648\u0627\u062A\u0635\u0644 \u0641\u064A \u062E\u0637\u0648\u0627\u062A \u0642\u0635\u064A\u0631\u0629. \u0644\u0627 \u064A\u064F\u0637\u0628\u0651\u064E\u0642 \u0623\u064A \u0634\u064A\u0621 \u0642\u0628\u0644 \u0645\u0631\u0627\u062C\u0639\u0629 \u0627\u0644\u062E\u0637\u0629.
setup-progress-step = \u0627\u0644\u062E\u0637\u0648\u0629 { $step } \u0645\u0646 { $total }
setup-step-identity = \u0647\u0648\u064A\u0629 \u0627\u0644\u0639\u0642\u062F\u0629
setup-step-storage = \u0627\u0644\u062A\u062E\u0632\u064A\u0646 \u0648\u0627\u0644\u0634\u0628\u0643\u0629
setup-step-vpn = VPN \u0648\u0627\u0644\u062D\u0645\u0627\u064A\u0629
setup-step-review = \u0627\u0644\u0645\u0631\u0627\u062C\u0639\u0629 \u0648\u0627\u0644\u0627\u062A\u0635\u0627\u0644
setup-step-done = \u0623\u0646\u062A \u062C\u0627\u0647\u0632
setup-identity-intro = \u064A\u0646\u0634\u0626 \u0627\u0644\u062E\u0627\u062F\u0645 \u0647\u0648\u064A\u062A\u0647 \u0644\u0645\u0627 \u0628\u0639\u062F \u0627\u0644\u0643\u0645 \u0648\u064A\u062D\u0641\u0638\u0647\u0627 \u062A\u0644\u0642\u0627\u0626\u064A\u064B\u0627 \u0641\u064A \u0645\u062E\u0632\u0646 \u0645\u0641\u0627\u062A\u064A\u062D \u0627\u0644\u0646\u0638\u0627\u0645 \u0623\u0648 \u0641\u064A \u0645\u062E\u0632\u0646\u0647 \u0627\u0644\u0627\u062D\u062A\u064A\u0627\u0637\u064A \u0627\u0644\u0645\u062D\u0645\u064A. \u064A\u062E\u062A\u0627\u0631 \u0647\u0630\u0627 \u0627\u0644\u0645\u0639\u0627\u0644\u062C \u0627\u0633\u0645 \u0627\u0644\u0639\u0631\u0636 \u0641\u0642\u0637\u061B \u0648\u0644\u0627 \u062A\u062F\u062E\u0644 \u0627\u0644\u0645\u0641\u0627\u062A\u064A\u062D \u0627\u0644\u062E\u0627\u0635\u0629 \u0625\u0644\u0649 \u0627\u0644\u0648\u0627\u062C\u0647\u0629 \u0623\u0648 \u0645\u0644\u0641\u0627\u062A \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0623\u0628\u062F\u064B\u0627.
setup-identity-pending = \u0628\u0627\u0646\u062A\u0638\u0627\u0631 \u0623\u0646 \u062A\u0628\u0644\u063A \u0627\u0644\u062E\u062F\u0645\u0629 \u0639\u0646 \u0647\u0648\u064A\u0629 \u0645\u062D\u0644\u064A\u0629
setup-key-status = \u062C\u0627\u0647\u0632\u064A\u0629 \u0627\u0644\u062A\u0634\u0641\u064A\u0631
setup-key-ready = \u0645\u062C\u0645\u0648\u0639\u0629 \u0645\u0627 \u0628\u0639\u062F \u0627\u0644\u0643\u0645\u0648\u0645\u064A\u0629 \u0646\u0634\u0637\u0629
setup-key-pending = \u062C\u0627\u0631\u064D \u0627\u0644\u062A\u062D\u0642\u0642 \u0645\u0646 \u0627\u0644\u0645\u062C\u0645\u0648\u0639\u0629
setup-display-name = \u0627\u0644\u0627\u0633\u0645 \u0627\u0644\u0645\u0639\u0631\u0648\u0636
setup-display-name-hint = \u064A\u0638\u0647\u0631 \u0644\u0644\u0645\u062C\u0647\u0627\u062A \u0627\u0644\u062A\u064A \u062A\u0634\u0627\u0631\u0643 \u0645\u0639\u0647\u0627 \u0631\u0627\u0628\u0637 \u0627\u0644\u0627\u0642\u062A\u0631\u0627\u0646.
setup-node-key-handle = \u0645\u0631\u062C\u0639 \u0645\u0641\u062A\u0627\u062D \u0627\u0644\u0639\u0642\u062F\u0629
setup-user-key-handle = \u0645\u0631\u062C\u0639 \u0647\u0648\u064A\u0629 \u0627\u0644\u0645\u0633\u062A\u062E\u062F\u0645
setup-key-handle-hint = \u0645\u0631\u062C\u0639 \u0645\u062E\u0632\u0646 \u0645\u0641\u0627\u062A\u064A\u062D \u0645\u062B\u0644 keystore:node-identity. \u062A\u064F\u0631\u0641\u0636 \u0627\u0644\u0645\u0641\u0627\u062A\u064A\u062D \u0627\u0644\u062E\u0627\u0645.
setup-generate-keys = \u0625\u0646\u0634\u0627\u0621 \u0645\u0631\u0627\u062C\u0639 \u0645\u0641\u0627\u062A\u064A\u062D \u062C\u062F\u064A\u062F\u0629
setup-keys-generated = \u062A\u0645 \u0625\u0646\u0634\u0627\u0621 \u0645\u0631\u0627\u062C\u0639 \u0645\u0641\u0627\u062A\u064A\u062D \u062C\u062F\u064A\u062F\u0629\u060C \u0648\u062A\u064F\u0637\u0628\u0651\u064E\u0642 \u0639\u0646\u062F \u062A\u0623\u0643\u064A\u062F \u062E\u0637\u0629 \u0627\u0644\u0625\u0639\u062F\u0627\u062F.
setup-key-custody-note = \u064A\u062D\u0644\u0651 \u0627\u0644\u062E\u0627\u062F\u0645 \u0645\u0631\u0627\u062C\u0639 \u0645\u062E\u0632\u0646 \u0627\u0644\u0645\u0641\u0627\u062A\u064A\u062D \u0647\u0630\u0647. \u0648\u0644\u0627 \u062A\u062A\u0644\u0642\u0649 \u0627\u0644\u0648\u0627\u062C\u0647\u0629 \u0623\u064A \u0645\u0648\u0627\u062F \u0645\u0641\u0627\u062A\u064A\u062D.
setup-next = \u0627\u0644\u062A\u0627\u0644\u064A
setup-back = \u0627\u0644\u0633\u0627\u0628\u0642
setup-storage-intro = \u0627\u062E\u062A\u0631 \u0645\u0643\u0627\u0646 \u0631\u0633\u0627\u0626\u0644 \u0627\u0644\u062A\u062E\u0632\u064A\u0646 \u0648\u0627\u0644\u062A\u0648\u062C\u064A\u0647. \u064A\u0628\u0642\u0649 \u062F\u0644\u064A\u0644 \u062D\u0627\u0644\u0629 \u0627\u0644\u0639\u0642\u062F\u0629 \u062A\u062D\u062A \u0633\u064A\u0637\u0631\u0629 \u0627\u0644\u062E\u062F\u0645\u0629.
setup-storage-location = \u0645\u0633\u0627\u0631 \u0627\u0644\u062A\u062E\u0632\u064A\u0646
setup-storage-hint = \u062F\u0644\u064A\u0644 \u0642\u0627\u0628\u0644 \u0644\u0644\u0643\u062A\u0627\u0628\u0629 \u0644\u0644\u0631\u0633\u0627\u0626\u0644 \u0627\u0644\u0645\u0646\u062A\u0638\u0631\u0629 \u0648\u0628\u064A\u0627\u0646\u0627\u062A \u0627\u0644\u0645\u0644\u0641\u0627\u062A.
setup-state-dir = \u062F\u0644\u064A\u0644 \u062D\u0627\u0644\u0629 \u0627\u0644\u0639\u0642\u062F\u0629
setup-state-dir-unknown = \u0644\u0645 \u064A\u0634\u0650\u0631 \u0625\u0644\u064A\u0647 \u0627\u0644\u062A\u0634\u062E\u064A\u0635
setup-smart-defaults = \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0627\u0641\u062A\u0631\u0627\u0636\u064A\u0629 \u0627\u0644\u0630\u0643\u064A\u0629
setup-smart-defaults-value = \u0646\u0642\u0644 \u0639\u0628\u0631 \u0623\u0644\u064A\u0627\u0641 10 \u062C\u064A\u062C\u0627\u0628\u062A \u0645\u0639 \u0627\u062E\u062A\u0631\u0627\u0642 NAT \u062A\u0644\u0642\u0627\u0626\u064A \u0648\u0627\u0643\u062A\u0634\u0627\u0641 \u0627\u0644\u0623\u0642\u0631\u0627\u0646 \u0645\u0641\u0639\u0651\u0644
setup-preset-hint = \u0627\u0644\u0646\u0642\u0644 \u0627\u0644\u0633\u0631\u064A\u0639 \u0645\u0647\u064A\u0623 \u0644\u0623\u0644\u064A\u0627\u0641 10 \u062C\u064A\u062C\u0627\u0628\u062A \u0645\u0639 QUIC \u0645\u062A\u0639\u062F\u062F \u0627\u0644\u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u0645\u0628\u0627\u0634\u0631.
setup-nat = \u0627\u062E\u062A\u0631\u0627\u0642 NAT \u062A\u0644\u0642\u0627\u0626\u064A
setup-nat-hint = \u062A\u0633\u0627\u0639\u062F \u0627\u0644\u0645\u0633\u0627\u0631\u0627\u062A \u0639\u0628\u0631 \u0627\u0644\u0645\u0631\u062D\u0651\u0644 \u0627\u0644\u0623\u0642\u0631\u0627\u0646 \u062E\u0644\u0641 \u0627\u0644\u0645\u0648\u062C\u0647\u0627\u062A \u0639\u0644\u0649 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u062F\u0648\u0646 \u062A\u062D\u0648\u064A\u0644 \u0627\u0644\u0645\u0646\u0627\u0641\u0630.
setup-discovery = \u0627\u0643\u062A\u0634\u0627\u0641 \u0627\u0644\u0623\u0642\u0631\u0627\u0646
setup-discovery-hint = \u0627\u0639\u062B\u0631 \u0639\u0644\u0649 \u0627\u0644\u0623\u0642\u0631\u0627\u0646 \u0627\u0644\u0645\u062A\u0627\u062D\u064A\u0646 \u0639\u0628\u0631 \u062E\u062F\u0645\u0629 \u0627\u0644\u0627\u0643\u062A\u0634\u0627\u0641 \u0627\u0644\u0645\u062A\u0631\u0627\u0643\u0628\u0629 \u0639\u0644\u0649 \u0627\u0644\u0648\u0635\u0644\u0627\u062A \u0639\u0631\u064A\u0636\u0629 \u0627\u0644\u0646\u0637\u0627\u0642.
setup-vpn-intro = \u0641\u0639\u0651\u0644 \u0627\u0644\u0646\u0641\u0642 \u0627\u0644\u0645\u062A\u0631\u0627\u0643\u0628 \u0644\u062A\u0648\u062C\u064A\u0647 \u0627\u0644\u062D\u0631\u0643\u0629 \u0628\u0634\u0643\u0644 \u062E\u0627\u0635. \u064A\u0628\u0642\u064A \u0627\u0644\u0646\u0641\u0642 \u0627\u0644\u0645\u0646\u0641\u0635\u0644 \u0627\u0644\u062D\u0631\u0643\u0629 \u0627\u0644\u0645\u062D\u0644\u064A\u0629 \u0645\u0628\u0627\u0634\u0631\u0629\u060C \u0648\u064A\u0645\u0631\u0651\u0631 \u0627\u0644\u0646\u0641\u0642 \u0627\u0644\u0643\u0627\u0645\u0644 \u0643\u0644 \u0634\u064A\u0621 \u0639\u0628\u0631 \u0627\u0644\u0634\u0628\u0643\u0629 \u0627\u0644\u0645\u062A\u0631\u0627\u0643\u0628\u0629.
setup-routing-hint = \u064A\u0648\u062C\u0651\u0647 \u0627\u0644\u0646\u0641\u0642 \u0627\u0644\u0645\u0646\u0641\u0635\u0644 \u0627\u0644\u0646\u0637\u0627\u0642\u0627\u062A \u0627\u0644\u0645\u062D\u062F\u062F\u0629 \u0641\u0642\u0637\u060C \u0648\u064A\u0631\u0633\u0644 \u0627\u0644\u0646\u0641\u0642 \u0627\u0644\u0643\u0627\u0645\u0644 \u0643\u0644 \u0627\u0644\u062D\u0631\u0643\u0629 \u0639\u0646\u062F \u062A\u0641\u0639\u064A\u0644 VPN.
setup-review-intro = \u0631\u0627\u062C\u0639 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0645\u064F\u0646\u0634\u0623\u0629 \u0648\u0641\u0631\u0642\u0647\u0627 \u0627\u0644\u0645\u064F\u0635\u0646\u0651\u0641. \u064A\u062A\u0637\u0644\u0628 \u0627\u0644\u062A\u0637\u0628\u064A\u0642 \u062C\u064A\u0644\u064B\u0627 \u0645\u062A\u0648\u0642\u0639\u064B\u0627 \u0648\u062A\u0623\u0643\u064A\u062F\u064B\u0627 \u0635\u0631\u064A\u062D\u064B\u0627.
setup-review-summary = \u0645\u0644\u062E\u0635 \u0627\u0644\u0625\u0639\u062F\u0627\u062F
setup-review-toml = \u0631\u062E\u0635\u0629 \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0645\u064F\u0646\u0634\u0623\u0629
setup-plan = \u062A\u062E\u0637\u064A\u0637 \u0627\u0644\u0625\u0639\u062F\u0627\u062F
setup-plan-ready = \u062E\u0637\u0629 \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u062C\u0627\u0647\u0632\u0629 \u0644\u0644\u0645\u0631\u0627\u062C\u0639\u0629.
setup-confirm = \u0631\u0627\u062C\u0639\u062A \u062E\u0637\u0629 \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0648\u0623\u0631\u064A\u062F \u062A\u0637\u0628\u064A\u0642\u0647\u0627.
setup-apply = \u0627\u0644\u062A\u0637\u0628\u064A\u0642 \u0648\u0627\u0644\u0627\u062A\u0635\u0627\u0644
setup-applied = \u062A\u0645 \u062A\u0637\u0628\u064A\u0642 \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0641\u064A \u0627\u0644\u062C\u064A\u0644 { $generation }. \u0639\u0642\u062F\u062A\u0643 \u062C\u0627\u0647\u0632\u0629.
setup-done-intro = \u062A\u0645 \u062D\u0641\u0638 \u0647\u0648\u064A\u062A\u0643 \u0648\u0627\u0644\u062A\u062E\u0632\u064A\u0646 \u0648\u0627\u0644\u0634\u0628\u0643\u0629 \u0648\u062A\u0641\u0636\u064A\u0644\u0627\u062A VPN. \u0634\u0627\u0631\u0643 \u0631\u0627\u0628\u0637 \u0627\u0644\u0627\u0642\u062A\u0631\u0627\u0646 \u0623\u0648 \u0627\u0641\u062A\u062D \u0627\u0644\u0645\u062D\u0627\u062F\u062B\u0629 \u0644\u0625\u0631\u0633\u0627\u0644 \u0623\u0648\u0644 \u0631\u0633\u0627\u0644\u0629 \u0648\u0645\u0644\u0641.
setup-invite-title = \u0634\u0627\u0631\u0643 \u0631\u0627\u0628\u0637 \u0627\u0644\u0627\u0642\u062A\u0631\u0627\u0646
setup-invite-intro = \u0646\u0642\u0631\u0629 \u0648\u0627\u062D\u062F\u0629 \u062A\u0646\u0633\u062E \u0631\u0627\u0628\u0637 \u062C\u0647\u0629 \u0627\u062A\u0635\u0627\u0644 p2p://\u060C \u0648\u0631\u0645\u0632 QR \u064A\u062A\u064A\u062D \u0644\u062C\u0647\u0627\u0632 \u0622\u062E\u0631 \u0625\u0636\u0627\u0641\u062A\u0643 \u062F\u0648\u0646 \u0643\u062A\u0627\u0628\u0629 \u0645\u0641\u0627\u062A\u064A\u062D \u0623\u0648 \u0639\u0646\u0627\u0648\u064A\u0646.
setup-invite-link = \u0631\u0627\u0628\u0637 \u0627\u0644\u0627\u0642\u062A\u0631\u0627\u0646 \u0627\u0644\u062E\u0627\u0635 \u0628\u0643
setup-invite-qr-alt = \u0631\u0645\u0632 QR \u064A\u062D\u062A\u0648\u064A \u0631\u0627\u0628\u0637 \u0627\u0644\u0627\u0642\u062A\u0631\u0627\u0646 p2p
setup-invite-qr-unavailable = \u0631\u0627\u0628\u0637 \u0627\u0644\u0627\u0642\u062A\u0631\u0627\u0646 \u0623\u0637\u0648\u0644 \u0645\u0646 \u0623\u0646 \u064A\u062A\u0633\u0639 \u0644\u0631\u0645\u0632 QR \u0627\u0644\u0645\u062F\u0645\u062C. \u0627\u0646\u0633\u062E \u0627\u0644\u0631\u0627\u0628\u0637 \u0628\u062F\u0644\u064B\u0627 \u0645\u0646 \u0630\u0644\u0643.
setup-copy-failed = \u0627\u0644\u0648\u0635\u0648\u0644 \u0625\u0644\u0649 \u0627\u0644\u062D\u0627\u0641\u0638\u0629 \u063A\u064A\u0631 \u0645\u062A\u0627\u062D. \u062D\u062F\u0651\u062F \u0627\u0644\u0631\u0627\u0628\u0637 \u0648\u0627\u0646\u0633\u062E\u0647 \u064A\u062F\u0648\u064A\u064B\u0627.
setup-open-chat = \u0627\u0641\u062A\u062D \u0627\u0644\u0645\u062D\u0627\u062F\u062B\u0629
setup-open-dashboard = \u0627\u0641\u062A\u062D \u0627\u0644\u0644\u0648\u062D\u0629
setup-restart = \u0623\u0639\u062F \u0627\u0644\u0625\u0639\u062F\u0627\u062F
setup-restarted = \u0623\u064F\u0639\u064A\u062F \u062A\u0639\u064A\u064A\u0646 \u0645\u0633\u0648\u062F\u0629 \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0625\u0644\u0649 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0627\u0641\u062A\u0631\u0627\u0636\u064A\u0629.
setup-open-wizard = \u0627\u0628\u062F\u0623 \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0648\u062C\u0651\u0647
setup-validation-name = \u0623\u062F\u062E\u0644 \u0627\u0633\u0645\u064B\u0627 \u0645\u0639\u0631\u0648\u0636\u064B\u0627 \u0645\u0646 1 \u0625\u0644\u0649 64 \u062D\u0631\u0641\u064B\u0627 \u0645\u0637\u0628\u0648\u0639\u064B\u0627.
setup-validation-node-key = \u064A\u062C\u0628 \u0623\u0646 \u064A\u0643\u0648\u0646 \u0645\u0631\u062C\u0639 \u0645\u0641\u062A\u0627\u062D \u0627\u0644\u0639\u0642\u062F\u0629 \u0645\u062B\u0644 keystore:node-identity.
setup-validation-user-key = \u064A\u062C\u0628 \u0623\u0646 \u064A\u0643\u0648\u0646 \u0645\u0631\u062C\u0639 \u0647\u0648\u064A\u0629 \u0627\u0644\u0645\u0633\u062A\u062E\u062F\u0645 \u0645\u062B\u0644 keystore:user-identity.
setup-validation-storage = \u0623\u062F\u062E\u0644 \u0645\u0633\u0627\u0631 \u062A\u062E\u0632\u064A\u0646 \u0645\u0637\u0628\u0648\u0639\u064B\u0627 \u0628\u0644\u0627 \u0623\u062D\u0631\u0641 \u062A\u062D\u0643\u0645.
contact-link-qr-alt = \u0631\u0645\u0632 QR \u064A\u062D\u062A\u0648\u064A \u0631\u0627\u0628\u0637 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 p2p
contact-link-qr-unavailable = \u0631\u0627\u0628\u0637 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0623\u0637\u0648\u0644 \u0645\u0646 \u0623\u0646 \u064A\u062A\u0633\u0639 \u0644\u0631\u0645\u0632 QR\u061B \u0627\u0646\u0633\u062E \u0627\u0644\u0631\u0627\u0628\u0637 \u0628\u062F\u0644\u064B\u0627 \u0645\u0646 \u0630\u0644\u0643.
dashboard-title = \u0644\u0648\u062D\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644
dashboard-intro = \u062D\u0627\u0644\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0627\u0644\u0645\u0628\u0627\u0634\u0631\u0629 \u0648\u0639\u062F\u062F \u0627\u0644\u0623\u0642\u0631\u0627\u0646 \u0648\u0627\u0644\u0643\u0645\u0648\u0646 \u0648\u0627\u0644\u0625\u0646\u062A\u0627\u062C\u064A\u0629 \u0648\u0635\u062D\u0629 \u0627\u0644\u062A\u0634\u0641\u064A\u0631 \u0645\u0646 \u0648\u0627\u062C\u0647\u0629 \u0627\u0644\u0625\u062F\u0627\u0631\u0629 \u0627\u0644\u0645\u062D\u0644\u064A\u0629.
dashboard-connection = \u0627\u0644\u0627\u062A\u0635\u0627\u0644
dashboard-peers = \u0627\u0644\u0623\u0642\u0631\u0627\u0646 \u0627\u0644\u0646\u0634\u0637\u0648\u0646
dashboard-peers-detail = \u0623\u0642\u0631\u0627\u0646 \u0628\u062C\u0644\u0633\u0627\u062A \u0646\u0634\u0637\u0629
dashboard-latency = \u0627\u0644\u0643\u0645\u0648\u0646
dashboard-idle = \u062E\u0627\u0645\u0644
dashboard-no-paths = \u0644\u0645 \u062A\u064F\u0642\u0633 \u0645\u0633\u0627\u0631\u0627\u062A \u0646\u0634\u0637\u0629 \u0628\u0639\u062F
dashboard-best-rtt = \u0627\u0644\u0623\u0641\u0636\u0644 { $value }
dashboard-throughput = \u0627\u0644\u0625\u0646\u062A\u0627\u062C\u064A\u0629 \u0627\u0644\u0645\u0628\u0627\u0634\u0631\u0629
dashboard-throughput-estimated = \u0645\u0642\u062F\u0651\u0631\u0629 \u0645\u0646 \u0627\u0644\u0646\u0642\u0644 \u0627\u0644\u0646\u0634\u0637
dashboard-throughput-live = \u0645\u0623\u062E\u0648\u0630\u0629 \u0645\u0646 \u0645\u0642\u0627\u064A\u064A\u0633 \u0627\u0644\u0645\u0633\u0627\u0631
dashboard-encryption = \u0635\u062D\u0629 \u0627\u0644\u062A\u0634\u0641\u064A\u0631
dashboard-healthy = \u0633\u0644\u064A\u0645
dashboard-attention = \u064A\u062D\u062A\u0627\u062C \u0627\u0646\u062A\u0628\u0627\u0647\u064B\u0627
dashboard-suite-detail = \u0627\u0644\u0645\u062C\u0645\u0648\u0639\u0629 { $suite } \xB7 { $state }
dashboard-tunnel = \u0646\u0641\u0642 VPN
dashboard-tunnel-none = \u0644\u0627 \u0623\u0646\u0641\u0627\u0642 \u0645\u0641\u062A\u0648\u062D\u0629
dashboard-tunnel-value = { $attached } \u0645\u0646 { $total } \u0645\u062A\u0635\u0644\u0629
dashboard-kill-switch-on = \u0645\u0641\u062A\u0627\u062D \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0645\u0641\u0639\u0651\u0644
dashboard-kill-switch-off = \u0645\u0641\u062A\u0627\u062D \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0645\u0639\u0637\u0651\u0644
dashboard-tunnel-healthy = \u0627\u0644\u0646\u0641\u0642 \u0645\u062A\u0635\u0644
dashboard-tunnel-idle = \u0627\u0644\u0646\u0641\u0642 \u0641\u064A \u0627\u0644\u0627\u0633\u062A\u0639\u062F\u0627\u062F
dashboard-post-quantum = \u062A\u0634\u0641\u064A\u0631 \u0645\u0627 \u0628\u0639\u062F \u0627\u0644\u0643\u0645\u0648\u0645\u064A
dashboard-vpn-on = VPN \u0645\u0641\u0639\u0651\u0644
dashboard-vpn-off = VPN \u0645\u0639\u0637\u0651\u0644
dashboard-vpn-title = \u0639\u0646\u0627\u0635\u0631 \u062A\u062D\u0643\u0645 VPN \u0648\u0627\u0644\u0634\u0628\u0643\u0629 \u0627\u0644\u0645\u062A\u0631\u0627\u0643\u0628\u0629
dashboard-vpn-intro = \u0641\u0639\u0651\u0644 \u0627\u0644\u0646\u0641\u0642 \u0627\u0644\u0645\u062A\u0631\u0627\u0643\u0628 \u0648\u0627\u062E\u062A\u0631 \u0643\u064A\u0641\u064A\u0629 \u062A\u0648\u062C\u064A\u0647 \u0627\u0644\u062D\u0631\u0643\u0629. \u062A\u064F\u062E\u0637\u0651\u064E\u0637 \u0627\u0644\u062A\u063A\u064A\u064A\u0631\u0627\u062A \u0648\u062A\u062A\u0637\u0644\u0628 \u062A\u0623\u0643\u064A\u062F\u064B\u0627 \u0642\u0628\u0644 \u0627\u0644\u062A\u0637\u0628\u064A\u0642.
dashboard-vpn-enable = VPN \u0627\u0644\u0645\u062A\u0631\u0627\u0643\u0628 \u0645\u0641\u0639\u0651\u0644
dashboard-vpn-enable-hint = \u064A\u0648\u062C\u0651\u0647 \u0627\u0644\u062D\u0631\u0643\u0629 \u0627\u0644\u0645\u062F\u0639\u0648\u0645\u0629 \u0639\u0628\u0631 \u0627\u0644\u0634\u0628\u0643\u0629 \u0627\u0644\u0645\u062A\u0631\u0627\u0643\u0628\u0629 \u0627\u0644\u0645\u0634\u0641\u0651\u0631\u0629 \u0644\u0644\u0623\u0642\u0631\u0627\u0646.
dashboard-vpn-routing-mode = \u0648\u0636\u0639 \u0627\u0644\u062A\u0648\u062C\u064A\u0647
dashboard-vpn-split = \u0646\u0641\u0642 \u0645\u0646\u0641\u0635\u0644
dashboard-vpn-full = \u0646\u0641\u0642 \u0643\u0627\u0645\u0644
dashboard-vpn-exit-node = \u0639\u0642\u062F\u0629 \u0627\u0644\u062E\u0631\u0648\u062C
dashboard-vpn-exit-auto = \u062A\u0644\u0642\u0627\u0626\u064A (\u0623\u0641\u0636\u0644 \u0645\u0633\u0627\u0631)
dashboard-vpn-exit-note = \u0627\u062E\u062A\u0631 \u062C\u0647\u0629 \u0627\u062A\u0635\u0627\u0644 \u0644\u0647\u0627 \u0646\u0642\u0637\u0629 \u0646\u0647\u0627\u064A\u0629 \u0634\u0628\u0643\u0629 \u0645\u0639\u0631\u0648\u0641\u0629 \u0644\u062A\u0643\u0648\u0646 \u0639\u0642\u062F\u0629 \u062E\u0631\u0648\u062C VPN\u060C \u0623\u0648 \u0627\u062A\u0631\u0643 \xAB\u062A\u0644\u0642\u0627\u0626\u064A\xBB \u0644\u064A\u062E\u062A\u0627\u0631 \u0627\u0644\u062E\u0627\u062F\u0645.
dashboard-vpn-dns-mode = \u0648\u0636\u0639 DNS
dashboard-vpn-dns-disabled = DNS \u0627\u0644\u0646\u0641\u0642 \u0645\u0639\u0637\u0651\u0644
dashboard-vpn-dns-local = DNS \u0645\u062D\u0644\u064A \u0645\u0646\u0641\u0635\u0644
dashboard-vpn-dns-remote = DNS \u0627\u0644\u0646\u0641\u0642 \u0627\u0644\u0628\u0639\u064A\u062F
dashboard-vpn-dns-disabled-note = DNS \u0627\u0644\u0646\u0641\u0642 \u0645\u0639\u0637\u0651\u0644\u060C \u0644\u0630\u0627 \u0642\u062F \u062A\u062A\u062C\u0627\u0648\u0632 \u0627\u0633\u062A\u0639\u0644\u0627\u0645\u0627\u062A DNS \u0627\u062A\u0635\u0627\u0644 VPN. \u0627\u062E\u062A\u0631 DNS \u0645\u062D\u0644\u064A\u064B\u0627 \u0623\u0648 \u0628\u0639\u064A\u062F\u064B\u0627 \u0644\u0644\u0646\u0641\u0642.
dashboard-vpn-kill-switch = \u0645\u0641\u062A\u0627\u062D \u0627\u0644\u0625\u064A\u0642\u0627\u0641 / \u062D\u062C\u0628 \u0627\u0644\u062C\u062F\u0627\u0631 \u0627\u0644\u0646\u0627\u0631\u064A
dashboard-vpn-firewall-note = \u064A\u062D\u062C\u0628 \u0627\u0644\u062D\u0631\u0643\u0629 \u062E\u0627\u0631\u062C \u0627\u0644\u0646\u0641\u0642 \u062D\u064A\u0646 \u064A\u062A\u0648\u0642\u0641 \u0627\u0644\u0646\u0641\u0642.
dashboard-vpn-routes = \u0627\u0644\u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u0645\u0633\u0645\u0648\u062D\u0629
dashboard-vpn-routes-placeholder = CIDR \u0645\u0641\u0635\u0648\u0644\u0629 \u0628\u0641\u0648\u0627\u0635\u0644\u060C \u0645\u062B\u0644 10.0.0.0/8
dashboard-vpn-routes-note = \u0628\u0627\u062F\u0626\u0627\u062A \u0627\u0644\u0634\u0628\u0643\u0629 \u0627\u0644\u062A\u0631\u0627\u0643\u0628\u064A\u0629 \u0623\u0648 \u0627\u0644\u0646\u0641\u0642 \u0627\u0644\u0645\u0646\u0641\u0635\u0644 \u0641\u0642\u0637. \u0644\u0627 \u064A\u064F\u0633\u0645\u062D \u0628\u0627\u0644\u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u0627\u0641\u062A\u0631\u0627\u0636\u064A\u0629 \u0645\u062B\u0644 0.0.0.0/0 \u0623\u0648 ::/0\u061B \u0627\u0633\u062A\u062E\u062F\u0645 \u0627\u0644\u0646\u0641\u0642 \u0627\u0644\u0643\u0627\u0645\u0644 \u0628\u062F\u0644\u0627\u064B \u0645\u0646 \u0630\u0644\u0643.
dashboard-vpn-routes-default-route = \u0627\u0644\u0645\u0633\u0627\u0631 \u0627\u0644\u0627\u0641\u062A\u0631\u0627\u0636\u064A { $route } \u063A\u064A\u0631 \u0645\u0633\u0645\u0648\u062D \u0628\u0647 \u0641\u064A \u0627\u0644\u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u0645\u0633\u0645\u0648\u062D\u0629. \u0627\u0633\u062A\u062E\u062F\u0645 \u0627\u0644\u0646\u0641\u0642 \u0627\u0644\u0643\u0627\u0645\u0644 \u0628\u062F\u0644\u0627\u064B \u0645\u0646 \u0630\u0644\u0643.
dashboard-vpn-plan = \u062A\u062E\u0637\u064A\u0637 \u062A\u063A\u064A\u064A\u0631\u0627\u062A VPN
dashboard-planning = \u062C\u0627\u0631\u064D \u0627\u0644\u062A\u062E\u0637\u064A\u0637\u2026
dashboard-applying = \u062C\u0627\u0631\u064D \u0627\u0644\u062A\u0637\u0628\u064A\u0642\u2026
dashboard-vpn-apply = \u062A\u0637\u0628\u064A\u0642 \u0625\u0639\u062F\u0627\u062F\u0627\u062A VPN
dashboard-vpn-applied = \u0637\u064F\u0628\u0651\u0642\u062A \u0625\u0639\u062F\u0627\u062F\u0627\u062A VPN \u0641\u064A \u0627\u0644\u062C\u064A\u0644 { $generation }.
dashboard-plan-summary = \u0627\u0644\u062C\u064A\u0644 { $from } \u2192 { $to }
dashboard-plan-empty = \u0644\u0646 \u062A\u064F\u062C\u0631\u0649 \u062A\u063A\u064A\u064A\u0631\u0627\u062A \u0641\u064A \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A.
dashboard-plan-tunnels = \u0627\u0644\u0623\u0646\u0641\u0627\u0642 \u0627\u0644\u0645\u063A\u0644\u0642\u0629: { $tunnels }.
dashboard-plan-ready = \u062E\u0637\u0629 VPN \u062C\u0627\u0647\u0632\u0629 \u0644\u0644\u0645\u0631\u0627\u062C\u0639\u0629.
dashboard-open-network = \u0627\u0641\u062A\u062D \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0634\u0628\u0643\u0629 \u0627\u0644\u0643\u0627\u0645\u0644\u0629
dashboard-diagnostics-title = \u062A\u0634\u062E\u064A\u0635 \u0627\u0644\u0634\u0628\u0643\u0629
dashboard-diagnostics-unavailable = \u0627\u0644\u062A\u0634\u062E\u064A\u0635 \u063A\u064A\u0631 \u0645\u062A\u0627\u062D \u0628\u0639\u062F. \u062D\u062F\u0651\u062B \u062D\u0627\u0644\u0629 \u0627\u0644\u0639\u0642\u062F\u0629.
dashboard-port-status = \u0645\u0646\u0641\u0630 \u0627\u0644\u0627\u0633\u062A\u0645\u0627\u0639
dashboard-port-listening = \u064A\u0633\u062A\u0645\u0639 \u0639\u0644\u0649 { $address }
dashboard-port-unbound = \u0644\u0627 \u064A\u0648\u062C\u062F \u0646\u0642\u0644 UDP \u0645\u0631\u062A\u0628\u0637
dashboard-udp-peers = { $count } \u0623\u0642\u0631\u0627\u0646 UDP
dashboard-nat-status = \u0627\u062E\u062A\u0631\u0627\u0642 NAT
dashboard-nat-direct = \u064A\u0639\u0645\u0644 \u0645\u0628\u0627\u0634\u0631\u0629 \u0639\u0628\u0631 { $count } \u0645\u0633\u0627\u0631\u0627\u062A \u0646\u0634\u0637\u0629
dashboard-nat-relay = \u064A\u0633\u062A\u062E\u062F\u0645 \u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u0645\u0631\u062D\u0651\u0644 \u0644\u0640 { $count } \u0623\u0642\u0631\u0627\u0646
dashboard-nat-waiting = \u0628\u0627\u0646\u062A\u0638\u0627\u0631 \u0627\u062A\u0635\u0627\u0644 \u0642\u0631\u064A\u0646
dashboard-reachability = \u0625\u0645\u0643\u0627\u0646\u064A\u0629 \u0627\u0644\u0648\u0635\u0648\u0644 \u0625\u0644\u0649 \u0627\u0644\u0623\u0642\u0631\u0627\u0646
dashboard-reachability-no-contacts = \u0644\u0627 \u062A\u0648\u062C\u062F \u062C\u0647\u0627\u062A \u0627\u062A\u0635\u0627\u0644 \u0628\u0639\u062F. \u0627\u0646\u0633\u062E \u0631\u0627\u0628\u0637 \u0627\u0644\u0627\u0642\u062A\u0631\u0627\u0646 \u0623\u0648 \u0623\u0636\u0641 \u062C\u0647\u0629 \u0627\u062A\u0635\u0627\u0644 \u0644\u0644\u0628\u062F\u0621.
dashboard-reachability-peers = { $peers } \u0623\u0642\u0631\u0627\u0646 \u064A\u0645\u0643\u0646 \u0627\u0644\u0648\u0635\u0648\u0644 \u0625\u0644\u064A\u0647\u0645 \u0639\u0628\u0631 { $paths } \u0645\u0633\u0627\u0631\u0627\u062A
dashboard-reachability-empty = \u0644\u0627 \u0623\u0642\u0631\u0627\u0646 \u064A\u0645\u0643\u0646 \u0627\u0644\u0648\u0635\u0648\u0644 \u0625\u0644\u064A\u0647\u0645 \u0627\u0644\u0622\u0646
dashboard-open-diagnostics = \u0627\u0641\u062A\u062D \u0627\u0644\u062A\u0634\u062E\u064A\u0635
dashboard-open-setup = \u0627\u0641\u062A\u062D \u0645\u0639\u0627\u0644\u062C \u0627\u0644\u0625\u0639\u062F\u0627\u062F
chat-presence-online = { $count } \u0623\u0642\u0631\u0627\u0646 \u0645\u062A\u0635\u0644\u0648\u0646
chat-presence-offline = \u0644\u0627 \u0623\u0642\u0631\u0627\u0646 \u0645\u062A\u0635\u0644\u0648\u0646
chat-typing-self = \u0643\u062A\u0627\u0628\u0629 \u0631\u0633\u0627\u0644\u0629 \u0625\u0644\u0649 { $destination }\u2026
chat-your-peer = \u0642\u0631\u064A\u0646\u0643
chat-search-label = \u0627\u0628\u062D\u062B \u0641\u064A \u0633\u062C\u0644 \u0627\u0644\u0645\u062D\u0627\u062F\u062B\u0629
chat-search-placeholder = \u0627\u0628\u062D\u062B \u0641\u064A \u0627\u0644\u0631\u0633\u0627\u0626\u0644 \u0623\u0648 \u062C\u0647\u0627\u062A \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0623\u0648 \u0627\u0644\u0631\u0648\u0627\u0628\u0637
chat-search-clear = \u0645\u0633\u062D \u0627\u0644\u0628\u062D\u062B
chat-search-empty = \u0644\u0627 \u0631\u0633\u0627\u0626\u0644 \u062A\u0637\u0627\u0628\u0642 \u0628\u062D\u062B\u0643.
chat-conversations = \u0627\u0644\u0645\u062D\u0627\u062F\u062B\u0627\u062A
chat-conversations-all = \u0643\u0644 \u0627\u0644\u0645\u062D\u0627\u062F\u062B\u0627\u062A
chat-open-conversation = \u0627\u0641\u062A\u062D \u0627\u0644\u0645\u062D\u0627\u062F\u062B\u0629 \u0645\u0639 { $name }
chat-log-label = \u0633\u062C\u0644 \u0627\u0644\u0631\u0633\u0627\u0626\u0644
chat-you = \u0623\u0646\u062A
chat-message-label = \u0631\u0633\u0627\u0644\u0629 \u0645\u0646 { $sender }
chat-reply = \u0631\u062F
chat-reply-aria = \u0627\u0644\u0631\u062F \u0639\u0644\u0649 { $sender }
chat-reply-cancel = \u0625\u0644\u063A\u0627\u0621 \u0627\u0644\u0631\u062F
chat-replying-to = \u0627\u0644\u0631\u062F \u0639\u0644\u0649: { $text }
chat-message-fallback = \u0631\u0633\u0627\u0644\u0629 \u0633\u0627\u0628\u0642\u0629
chat-status-queued = \u0641\u064A \u0627\u0644\u0627\u0646\u062A\u0638\u0627\u0631
chat-status-sent = \u0623\u064F\u0631\u0633\u0644\u062A
chat-status-delivered = \u0633\u064F\u0644\u0651\u0645\u062A
chat-status-read = \u0642\u064F\u0631\u0626\u062A
chat-status-received = \u0645\u0633\u062A\u0644\u0645\u0629
chat-status-failed = \u0641\u0634\u0644\u062A
chat-composer-title = \u0631\u0633\u0627\u0644\u0629 \u062C\u062F\u064A\u062F\u0629
chat-file-pick = \u0623\u0631\u0641\u0642 \u0645\u0644\u0641\u0627\u062A
chat-dropzone = \u0627\u0633\u062D\u0628 \u0627\u0644\u0645\u0644\u0641\u0627\u062A \u0648\u0623\u0641\u0644\u062A\u0647\u0627 \u0647\u0646\u0627 \u0623\u0648 \u0627\u0636\u063A\u0637 Enter \u0644\u0627\u062E\u062A\u064A\u0627\u0631\u0647\u0627
chat-attachment-limit = \u064A\u0645\u0643\u0646\u0643 \u0625\u0631\u0641\u0627\u0642 \u062D\u062A\u0649 8 \u0645\u0644\u0641\u0627\u062A \u0641\u064A \u0627\u0644\u0645\u0631\u0629.
chat-file-too-large = \u064A\u062A\u062C\u0627\u0648\u0632 \u0647\u0630\u0627 \u0627\u0644\u0645\u0644\u0641 \u062D\u062F \u0627\u0644\u0645\u0631\u0641\u0642\u0627\u062A { $max }.
chat-uploading = \u062C\u0627\u0631\u064D \u0627\u0644\u0631\u0641\u0639 { $progress }%
chat-upload-progress = \u062A\u0642\u062F\u0645 \u0631\u0641\u0639 { $name }
chat-upload-failed = \u0641\u0634\u0644\u062A \u0645\u0634\u0627\u0631\u0643\u0629 \u0627\u0644\u0645\u0644\u0641. \u062A\u062D\u0642\u0642 \u0645\u0646 \u0627\u062A\u0635\u0627\u0644 \u0627\u0644\u062E\u062F\u0645\u0629 \u0648\u0623\u0639\u062F \u0627\u0644\u0645\u062D\u0627\u0648\u0644\u0629.
chat-share-failed = \u0644\u0645 \u062A\u064F\u0631\u062C\u0639 \u0627\u0644\u062E\u062F\u0645\u0629 \u0631\u0627\u0628\u0637 \u0645\u0634\u0627\u0631\u0643\u0629.
chat-file-shared = { $name } \u062C\u0627\u0647\u0632 \u0644\u0644\u0645\u0634\u0627\u0631\u0643\u0629.
chat-attachment-remove = \u0625\u0632\u0627\u0644\u0629 { $name }
chat-attachment-remove-label = \u0625\u0632\u0627\u0644\u0629
chat-copy-link = \u0627\u0646\u0633\u062E \u0631\u0627\u0628\u0637 \u0645\u0634\u0627\u0631\u0643\u0629 { $name }
chat-shared-files-title = \u0627\u0644\u0645\u0644\u0641\u0627\u062A \u0627\u0644\u0645\u0634\u0627\u0631\u0643\u0629
chat-image-alt = \u0645\u0639\u0627\u064A\u0646\u0629 { $name }
chat-unnamed-file = \u0645\u0644\u0641 \u0628\u0644\u0627 \u0627\u0633\u0645
error-daemon-unreachable = \u062A\u0639\u0630\u0651\u0631 \u0627\u0644\u0648\u0635\u0648\u0644 \u0625\u0644\u0649 \u062E\u062F\u0645\u0629 quantlinks \u0627\u0644\u0645\u062D\u0644\u064A\u0629. \u0627\u0628\u062F\u0623 netd \u0644\u062F\u0644\u064A\u0644 \u0627\u0644\u062D\u0627\u0644\u0629 \u0647\u0630\u0627 \u062B\u0645 \u0623\u0639\u062F \u0627\u0644\u0645\u062D\u0627\u0648\u0644\u0629.
error-session-rejected = \u0631\u064F\u0641\u0636\u062A \u0627\u0644\u062C\u0644\u0633\u0629 \u0627\u0644\u0645\u062D\u0644\u064A\u0629. \u0623\u0639\u062F \u0641\u062A\u062D \u0631\u0627\u0628\u0637 \u0627\u0644\u062A\u0634\u063A\u064A\u0644 \u0623\u0648 \u0623\u0639\u062F \u062A\u0634\u063A\u064A\u0644 netd \u0644\u0644\u062D\u0635\u0648\u0644 \u0639\u0644\u0649 \u062C\u0644\u0633\u0629 \u062C\u062F\u064A\u062F\u0629.
error-api-mismatch = \u0644\u0627 \u062A\u0648\u0641\u0651\u0631 \u0627\u0644\u062E\u062F\u0645\u0629 \u0647\u0630\u0627 \u0627\u0644\u0625\u062C\u0631\u0627\u0621. \u062D\u062F\u0651\u062B \u0627\u0644\u062A\u0637\u0628\u064A\u0642 \u0648\u0627\u0644\u062E\u062F\u0645\u0629 \u0625\u0644\u0649 \u0625\u0635\u062F\u0627\u0631\u064A\u0646 \u0645\u062A\u0648\u0627\u0641\u0642\u064A\u0646.
error-timeout = \u0627\u0646\u062A\u0647\u062A \u0645\u0647\u0644\u0629 \u0627\u0644\u0637\u0644\u0628. \u062A\u062D\u0642\u0642 \u0645\u0646 \u0627\u0633\u062A\u062C\u0627\u0628\u0629 \u0627\u0644\u062E\u062F\u0645\u0629 \u062B\u0645 \u0623\u0639\u062F \u0627\u0644\u0645\u062D\u0627\u0648\u0644\u0629.
error-bad-response = \u0623\u0631\u062C\u0639\u062A \u0627\u0644\u062E\u062F\u0645\u0629 \u0627\u0633\u062A\u062C\u0627\u0628\u0629 \u063A\u064A\u0631 \u0645\u0642\u0631\u0648\u0621\u0629. \u0634\u063A\u0651\u0644 \u0627\u0644\u062A\u0634\u062E\u064A\u0635 \u0644\u0641\u062D\u0635 \u0625\u0635\u062F\u0627\u0631 \u0627\u0644\u062E\u062F\u0645\u0629.
error-permission = \u062A\u0645 \u0631\u0641\u0636 \u0627\u0644\u0625\u0630\u0646. \u062A\u062D\u0642\u0642 \u0645\u0646 \u0645\u0644\u0643\u064A\u0629 \u062F\u0644\u064A\u0644 \u0627\u0644\u062D\u0627\u0644\u0629 \u0648\u0627\u0644\u0648\u0635\u0648\u0644 \u0625\u0644\u0649 \u0645\u062E\u0632\u0646 \u0627\u0644\u0645\u0641\u0627\u062A\u064A\u062D.
error-generic = \u062D\u062F\u062B \u062E\u0637\u0623 \u0623\u062B\u0646\u0627\u0621 \u0627\u0644\u062A\u0648\u0627\u0635\u0644 \u0645\u0639 \u0627\u0644\u062E\u062F\u0645\u0629. \u0627\u0641\u062A\u062D \u0627\u0644\u062A\u0634\u062E\u064A\u0635 \u0644\u0641\u062D\u0635 \u0627\u0644\u0633\u0644\u0627\u0645\u0629 \u0648\u0627\u0644\u0633\u062C\u0644\u0627\u062A \u0627\u0644\u0623\u062E\u064A\u0631\u0629.
chat-status-transmitted = \u062A\u0645 \u0627\u0644\u0625\u0631\u0633\u0627\u0644
chat-status-relay-queued = \u0641\u064A \u0642\u0627\u0626\u0645\u0629 \u0627\u0644\u0645\u0631\u062D\u0651\u0644
chat-status-expired = \u0645\u0646\u062A\u0647\u064A\u0629 \u0627\u0644\u0635\u0644\u0627\u062D\u064A\u0629
deep-link-contact-loaded = \u062A\u0645 \u062A\u062D\u0645\u064A\u0644 \u0631\u0627\u0628\u0637 \u0627\u0644\u0627\u0642\u062A\u0631\u0627\u0646. \u0631\u0627\u062C\u0639 \u0627\u0644\u0627\u0633\u0645 \u0648\u0623\u0636\u0641 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644.
deep-link-invalid-contact = \u0631\u0627\u0628\u0637 \u0627\u0644\u0627\u0642\u062A\u0631\u0627\u0646 \u0647\u0630\u0627 \u063A\u064A\u0631 \u0635\u0627\u0644\u062D \u0623\u0648 \u0645\u0634\u0648\u0651\u0647.
deep-link-share-loaded = \u062A\u0645 \u062A\u062D\u0645\u064A\u0644 \u0631\u0627\u0628\u0637 \u0627\u0644\u0645\u0634\u0627\u0631\u0643\u0629 \u0644\u0640 { $id }.
validation-contact-endpoint = \u064A\u062C\u0628 \u0623\u0646 \u062A\u0643\u0648\u0646 \u0646\u0642\u0637\u0629 \u0646\u0647\u0627\u064A\u0629 \u0631\u0627\u0628\u0637 \u0627\u0644\u0627\u0642\u062A\u0631\u0627\u0646 \u0645\u0639\u0631\u0651\u0641 \u0634\u0628\u0643\u0629 \u0633\u062F\u0627\u0633\u064A\u064B\u0627 \u0639\u0634\u0631\u064A\u064B\u0627 \u0635\u063A\u064A\u0631\u064B\u0627 \u0645\u0646 32 \u062D\u0631\u0641\u064B\u0627.
chat-file-endpoint-missing = \u0644\u0627 \u062A\u062D\u062A\u0648\u064A \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0647\u0630\u0647 \u0639\u0644\u0649 \u0646\u0642\u0637\u0629 \u0646\u0647\u0627\u064A\u0629 \u0634\u0628\u0643\u0629 \u0628\u0639\u062F. \u0623\u0636\u0641 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0645\u0646 \u0631\u0627\u0628\u0637 \u0627\u0642\u062A\u0631\u0627\u0646 \u062D\u062F\u064A\u062B \u0623\u0648 \u0631\u0645\u0632 QR \u064A\u062A\u0636\u0645\u0646 \u0646\u0642\u0637\u0629 \u0627\u0644\u0646\u0647\u0627\u064A\u0629\u060C \u062B\u0645 \u0623\u0631\u0633\u0644 \u0627\u0644\u0645\u0644\u0641.
chat-transfer-progress = \u062C\u0627\u0631\u064D \u0627\u0644\u0646\u0642\u0644 { $progress }\u066A
chat-file-ready = \u062C\u0627\u0647\u0632 \u0644\u0644\u0625\u0631\u0633\u0627\u0644
chat-file-link-label = \u0627\u0644\u0645\u0644\u0641 \u0627\u0644\u0645\u0634\u062A\u0631\u0643 { $name }
chat-file-preview-loading = \u062C\u0627\u0631\u064D \u062A\u062D\u0645\u064A\u0644 \u0645\u0639\u0627\u064A\u0646\u0629 \u0627\u0644\u0645\u0644\u0641\u2026
chat-file-preview-failed = \u062A\u0639\u0630\u0631 \u062A\u062D\u0645\u064A\u0644 \u0627\u0644\u0645\u0644\u0641 \u0645\u0646 \u0647\u0630\u0647 \u0627\u0644\u0639\u0642\u062F\u0629.
chat-file-preview-retry = \u0625\u0639\u0627\u062F\u0629 \u0627\u0644\u0645\u062D\u0627\u0648\u0644\u0629
chat-file-preview-unavailable = \u0644\u0627 \u062A\u062A\u0648\u0641\u0631 \u0645\u0639\u0627\u064A\u0646\u0629 \u0645\u0636\u0645\u0651\u0646\u0629 \u0644\u0647\u0630\u0627 \u0627\u0644\u0646\u0648\u0639 \u0645\u0646 \u0627\u0644\u0645\u0644\u0641\u0627\u062A. \u0646\u0632\u0651\u0644\u0647 \u0628\u062F\u0644\u0627\u064B \u0645\u0646 \u0630\u0644\u0643.
chat-file-download = \u062A\u0646\u0632\u064A\u0644 { $name }
setup-step-network = \u0627\u0644\u0634\u0628\u0643\u0629 \u0648\u0627\u0644\u062D\u0645\u0627\u064A\u0629
setup-network-mode = \u0648\u0636\u0639 \u0627\u0644\u0634\u0628\u0643\u0629
setup-network-mode-internet = \u0645\u062A\u0635\u0644 \u2014 \u0627\u062C\u062A\u064A\u0627\u0632 NAT \u0648\u0627\u0643\u062A\u0634\u0627\u0641 \u0627\u0644\u0623\u0642\u0631\u0627\u0646
setup-network-mode-lan = \u0634\u0628\u0643\u0629 \u0645\u062D\u0644\u064A\u0629 \u0641\u0642\u0637 \u2014 \u0634\u0628\u0643\u0629 \u0645\u062D\u0644\u064A\u0629 \u0628\u0644\u0627 \u0627\u0643\u062A\u0634\u0627\u0641 \u0639\u0627\u0645
setup-network-mode-constrained = \u0645\u0642\u064A\u0651\u062F \u2014 \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0645\u064A\u062F\u0627\u0646\u064A\u0629/\u0644\u0627\u0633\u0644\u0643\u064A\u0629
setup-network-mode-hint = \u0627\u062E\u062A\u0631 \u0645\u0644\u0641\u064B\u0627 \u0623\u0648\u0644\u064A\u064B\u0627. \u064A\u062A\u063A\u064A\u0631 \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0633\u0628\u0642 \u0648\u0627\u062C\u062A\u064A\u0627\u0632 NAT \u0648\u0627\u0644\u0627\u0643\u062A\u0634\u0627\u0641 \u0645\u0639\u064B\u0627 \u0648\u062A\u0628\u0642\u0649 \u0642\u0627\u0628\u0644\u0629 \u0644\u0644\u062A\u0639\u062F\u064A\u0644.
setup-review-toml-hint = \u0631\u064F\u0642\u0639\u0629 \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u062F\u0642\u064A\u0642\u0629 \u0645\u062A\u0627\u062D\u0629 \u0644\u0644\u0645\u0631\u0627\u062C\u0639\u0629. \u0644\u0627 \u064A\u062A\u063A\u064A\u0631 \u0634\u064A\u0621 \u062D\u062A\u0649 \u062A\u062E\u0637\u0637 \u0648\u062A\u0624\u0643\u062F.
dashboard-throughput-sampled = \u0645\u064F\u0639\u064A\u0651\u0646 \u0645\u0646 \u0639\u062F\u0627\u062F\u0627\u062A \u0628\u0627\u064A\u062A\u0627\u062A \u0627\u0644\u062E\u062F\u0645\u0629
dashboard-throughput-measuring = \u062C\u0627\u0631\u064D \u0627\u0644\u0642\u064A\u0627\u0633\u2026
dashboard-throughput-measuring-detail = \u0628\u0627\u0646\u062A\u0638\u0627\u0631 \u0639\u064A\u0646\u0629 \u0639\u062F\u0627\u062F \u062B\u0627\u0646\u064A\u0629
dashboard-throughput-unavailable = \u0627\u0644\u0625\u0646\u062A\u0627\u062C\u064A\u0629 \u063A\u064A\u0631 \u0645\u062A\u0627\u062D\u0629
dashboard-vpn-applied-state = \u0645\u0637\u0628\u0651\u0642
dashboard-vpn-unknown = \u063A\u064A\u0631 \u0645\u0639\u0631\u0648\u0641
dashboard-vpn-pending-state = \u062A\u063A\u064A\u064A\u0631\u0627\u062A \u0645\u0639\u0644\u0651\u0642\u0629 \u2014 \u0637\u0628\u0651\u0642\u0647\u0627 \u0644\u0644\u062D\u0641\u0638.
dashboard-vpn-clean-state = \u0644\u0627 \u062A\u0648\u062C\u062F \u062A\u063A\u064A\u064A\u0631\u0627\u062A VPN \u0645\u0639\u0644\u0642\u0629.
dashboard-port-hint = \u0646\u0642\u0644 \u0631\u0633\u0627\u0626\u0644 UDP \u0645\u0631\u062A\u0628\u0637 \u0648\u062C\u0627\u0647\u0632 \u0644\u0625\u0637\u0627\u0631\u0627\u062A \u0627\u0644\u0623\u0642\u0631\u0627\u0646.
dashboard-port-unbound-hint = \u0627\u0631\u0628\u0637 \u0646\u0642\u0644 \u0631\u0633\u0627\u0626\u0644 UDP \u0641\u064A \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0623\u0648 \u062A\u062D\u0642\u0642 \u0645\u0646 \u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0646\u0642\u0644.
dashboard-nat-hint = \u0625\u0630\u0627 \u062A\u0639\u0630\u0631 \u0639\u0644\u0649 \u0627\u0644\u0623\u0642\u0631\u0627\u0646 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0645\u0628\u0627\u0634\u0631\u0629\u060C \u0631\u0627\u062C\u0639 \u0627\u062C\u062A\u064A\u0627\u0632 NAT \u0648\u0627\u0643\u062A\u0634\u0627\u0641 \u0627\u0644\u0623\u0642\u0631\u0627\u0646 \u0641\u064A \u0627\u0644\u0625\u0639\u062F\u0627\u062F.
dashboard-reachability-hint = \u0634\u0627\u0631\u0643 \u0631\u0627\u0628\u0637 \u0627\u0642\u062A\u0631\u0627\u0646 \u0623\u0648 \u0623\u0636\u0641 \u062C\u0647\u0629 \u0627\u062A\u0635\u0627\u0644 \u0641\u064A \u062C\u0647\u0627\u062A \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0644\u0644\u0648\u0635\u0648\u0644 \u0625\u0644\u0649 \u0642\u0631\u064A\u0646.
chat-contact-online = \u0645\u062A\u0635\u0644
chat-contact-offline = \u063A\u064A\u0631 \u0645\u062A\u0635\u0644
chat-contact-unknown = \u0627\u0644\u062D\u0636\u0648\u0631 \u063A\u064A\u0631 \u0645\u0639\u0631\u0648\u0641
chat-transfer-complete = \u0627\u0643\u062A\u0645\u0644 \u0627\u0644\u0646\u0642\u0644
pairing-accept-title = \u0631\u0627\u0628\u0637 \u0627\u0644\u0627\u0642\u062A\u0631\u0627\u0646 \u062C\u0627\u0647\u0632
pairing-accept-intro = \u0631\u0627\u062C\u0639 \u062A\u0644\u0645\u064A\u062D \u0627\u0644\u0647\u0648\u064A\u0629 \u0647\u0630\u0627 \u0642\u0628\u0644 \u0627\u0644\u0625\u0636\u0627\u0641\u0629. \u0631\u0648\u0627\u0628\u0637 \u0627\u0644\u0627\u0642\u062A\u0631\u0627\u0646 \u062A\u0644\u0645\u064A\u062D\u0627\u062A \u063A\u064A\u0631 \u0645\u0648\u062B\u0642\u0629 \u0648\u0644\u0627 \u062A\u0645\u0646\u062D \u0623\u064A \u0635\u0644\u0627\u062D\u064A\u0627\u062A.
pairing-claimed-name = \u0627\u0644\u0627\u0633\u0645 \u0627\u0644\u0645\u064F\u062F\u0651\u0639\u0649
pairing-peer = \u0645\u0639\u0631\u0651\u0641 \u0627\u0644\u0642\u0631\u064A\u0646
pairing-endpoint = \u0646\u0642\u0637\u0629 \u0646\u0647\u0627\u064A\u0629 \u0627\u0644\u0634\u0628\u0643\u0629
pairing-endpoint-present = \u0645\u0636\u0645\u0651\u0646
pairing-endpoint-missing = \u063A\u064A\u0631 \u0645\u0636\u0645\u0651\u0646 \u2014 \u0627\u0637\u0644\u0628 \u0631\u0627\u0628\u0637\u064B\u0627 \u062C\u062F\u064A\u062F\u064B\u0627 \u0642\u0628\u0644 \u0645\u0634\u0627\u0631\u0643\u0629 \u0627\u0644\u0645\u0644\u0641\u0627\u062A
pairing-accept-button = \u0625\u0636\u0627\u0641\u0629 \u062C\u0647\u0629 \u0627\u062A\u0635\u0627\u0644
pairing-dismiss = \u062A\u062C\u0627\u0647\u0644
pairing-dismissed = \u062A\u0645 \u062A\u062C\u0627\u0647\u0644 \u0631\u0627\u0628\u0637 \u0627\u0644\u0627\u0642\u062A\u0631\u0627\u0646.

nav-more = \u0627\u0644\u0645\u0632\u064A\u062F
setup-advanced = \u0645\u062A\u0642\u062F\u0645
setup-network-simple-intro = \u0627\u062E\u062A\u0631 \u0637\u0631\u064A\u0642\u0629 \u0627\u062A\u0635\u0627\u0644 \u0647\u0630\u0647 \u0627\u0644\u0639\u0642\u062F\u0629. \u062A\u0628\u0642\u0649 \u062A\u0641\u0627\u0635\u064A\u0644 \u0627\u0644\u062A\u062E\u0632\u064A\u0646 \u0648\u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0645\u0633\u0628\u0642\u0629 \u0648NAT \u0648VPN \u0636\u0645\u0646 \u0645\u062A\u0642\u062F\u0645.
overview-technical-details = \u062A\u0641\u0627\u0635\u064A\u0644 \u062A\u0642\u0646\u064A\u0629
network-plan-technical = \u0627\u0644\u0623\u062B\u0631 \u0627\u0644\u062A\u0642\u0646\u064A
connection-direct-help = \u064A\u0648\u062C\u062F \u0645\u0633\u0627\u0631 \u0645\u0628\u0627\u0634\u0631 \u0625\u0644\u0649 \u0642\u0631\u064A\u0646.
connection-relay-help = \u062A\u0633\u062A\u062E\u062F\u0645 \u0627\u0644\u062D\u0631\u0643\u0629 \u0645\u0631\u062D\u0651\u0644\u064B\u0627 \u0644\u0639\u062F\u0645 \u062A\u0648\u0641\u0631 \u0645\u0633\u0627\u0631 \u0645\u0628\u0627\u0634\u0631.
connection-degraded-help = \u064A\u0645\u0643\u0646 \u0627\u0644\u0648\u0635\u0648\u0644 \u0625\u0644\u0649 \u0627\u0644\u0639\u0642\u062F\u0629\u060C \u0644\u0643\u0646 \u0628\u0639\u0636 \u0627\u0644\u0645\u0633\u0627\u0631\u0627\u062A \u0623\u0648 \u0627\u0644\u0641\u062D\u0648\u0635\u0627\u062A \u062A\u062D\u062A\u0627\u062C \u0625\u0644\u0649 \u0645\u0631\u0627\u062C\u0639\u0629.
connection-blocked-help = \u0644\u0627 \u062A\u0633\u062A\u0637\u064A\u0639 \u0627\u0644\u0639\u0642\u062F\u0629 \u0627\u0644\u0648\u0635\u0648\u0644 \u0625\u0644\u0649 \u0627\u0644\u0623\u0642\u0631\u0627\u0646. \u0627\u0641\u062A\u062D \u0627\u0644\u062A\u0634\u062E\u064A\u0635 \u0623\u0648 \u062A\u062D\u0642\u0642 \u0645\u0646 \u0623\u0646 \u0627\u0644\u062A\u0637\u0628\u064A\u0642 \u064A\u0639\u0645\u0644.

nav-messages = \u0627\u0644\u0631\u0633\u0627\u0626\u0644
messages-title = \u0627\u0644\u0631\u0633\u0627\u0626\u0644
messages-description = \u0627\u0642\u0631\u0623 \u0648\u0623\u0631\u0633\u0644 \u0627\u0644\u0631\u0633\u0627\u0626\u0644 \u0627\u0644\u0645\u0634\u0641\u0631\u0629 \u0648\u0627\u0644\u0645\u0644\u0641\u0627\u062A \u0648\u0625\u064A\u0635\u0627\u0644\u0627\u062A \u0627\u0644\u062A\u0633\u0644\u064A\u0645 \u0645\u0639 \u0643\u0644 \u062C\u0647\u0629 \u0627\u062A\u0635\u0627\u0644.
chat-unread-count = { $count } \u063A\u064A\u0631 \u0645\u0642\u0631\u0648\u0621\u0629
chat-no-preview = \u0644\u0627 \u062A\u0648\u062C\u062F \u0631\u0633\u0627\u0626\u0644 \u0628\u0639\u062F
chat-byte-count = { $used } / { $max } \u0628\u0627\u064A\u062A
chat-enter-hint = Enter \u064A\u0631\u0633\u0644. Shift+Enter \u064A\u0636\u064A\u0641 \u0633\u0637\u0631\u064B\u0627 \u062C\u062F\u064A\u062F\u064B\u0627.
chat-advanced = \u0645\u062A\u0642\u062F\u0645
chat-details = \u062A\u0641\u0627\u0635\u064A\u0644 \u0627\u0644\u0645\u062D\u0627\u062F\u062B\u0629
chat-details-all = \u0627\u062E\u062A\u0631 \u0645\u062D\u0627\u062F\u062B\u0629 \u0644\u0639\u0631\u0636 \u0627\u0644\u0646\u0638\u064A\u0631 \u0648\u0627\u0644\u0645\u0633\u0627\u0631 \u0648\u0627\u0644\u0634\u0628\u0643\u0629.
chat-peer-name = \u0627\u0644\u0646\u0638\u064A\u0631
chat-peer-id = \u0645\u0639\u0631\u0651\u0641 \u0627\u0644\u0646\u0638\u064A\u0631
chat-peer-verified = \u062C\u0647\u0629 \u0627\u062A\u0635\u0627\u0644 \u0645\u0648\u062B\u0651\u0642\u0629
chat-peer-unverified = \u0646\u0638\u064A\u0631 \u063A\u064A\u0631 \u0645\u0648\u062B\u0651\u0642 \u0623\u0648 \u063A\u064A\u0631 \u0645\u0639\u0631\u0648\u0641
chat-contact-presence = \u0627\u0644\u062D\u0636\u0648\u0631
chat-path-rtt = \u0632\u0645\u0646 \u0627\u0644\u0631\u062D\u0644\u0629 \u0644\u0644\u0645\u0633\u0627\u0631 \u0627\u0644\u062D\u064A { $value } \u0645\u0644\u0644\u064A \u062B\u0627\u0646\u064A\u0629
chat-path-none = \u0644\u0627 \u064A\u0648\u062C\u062F \u0632\u0645\u0646 \u0631\u062D\u0644\u0629 \u0644\u0645\u0633\u0627\u0631 \u062D\u064A \u0628\u0639\u062F
chat-mesh-hops = \u0645\u0633\u0627\u0631 \u0627\u0644\u0634\u0628\u0643\u0629 { $hops } \u0642\u0641\u0632\u0627\u062A \u0639\u0628\u0631 { $next }
chat-mesh-none = \u0644\u0627 \u064A\u0648\u062C\u062F \u0645\u0633\u0627\u0631 \u0634\u0628\u0643\u0629 \u0645\u0633\u062C\u0651\u0644 \u0628\u0639\u062F
chat-open-contact = \u0641\u062A\u062D \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644
chat-queue-depth = \u0627\u0644\u0637\u0627\u0628\u0648\u0631 { $count }
chat-airtime = \u0632\u0645\u0646 \u0627\u0644\u0628\u062B { $value }\u2030
chat-duty-cycle-ok = \u062F\u0648\u0631\u0629 \u0627\u0644\u062A\u0634\u063A\u064A\u0644 \u0636\u0645\u0646 \u0627\u0644\u062D\u062F
chat-duty-cycle-blocked = \u062A\u0645 \u062A\u062C\u0627\u0648\u0632 \u062F\u0648\u0631\u0629 \u0627\u0644\u062A\u0634\u063A\u064A\u0644
chat-radio-status = \u0627\u0644\u0631\u0627\u062F\u064A\u0648
chat-settings-link = \u0641\u062A\u062D \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0631\u0627\u062F\u064A\u0648 \u0648\u0627\u0644\u0645\u0631\u0627\u0633\u0644\u0629
diagnostics-radio-attached = \u0627\u0644\u0631\u0627\u062F\u064A\u0648 \u0645\u062A\u0635\u0644
diagnostics-radio-tx = \u0625\u0637\u0627\u0631\u0627\u062A \u0625\u0631\u0633\u0627\u0644 \u0627\u0644\u0631\u0627\u062F\u064A\u0648
diagnostics-radio-rx = \u0625\u0637\u0627\u0631\u0627\u062A \u0627\u0633\u062A\u0642\u0628\u0627\u0644 \u0627\u0644\u0631\u0627\u062F\u064A\u0648
diagnostics-radio-tx-errors = \u0623\u062E\u0637\u0627\u0621 \u0625\u0631\u0633\u0627\u0644 \u0627\u0644\u0631\u0627\u062F\u064A\u0648
diagnostics-radio-rx-dropped = \u0627\u0633\u062A\u0642\u0628\u0627\u0644 \u0627\u0644\u0631\u0627\u062F\u064A\u0648 \u0627\u0644\u0645\u0633\u0642\u0637
messages-too-long = \u062A\u062A\u062C\u0627\u0648\u0632 \u0647\u0630\u0647 \u0627\u0644\u0631\u0633\u0627\u0644\u0629 \u062D\u062F 64 \u0643\u064A\u0628\u064A\u0628\u0627\u064A\u062A.

shutdown-button = \u0625\u064A\u0642\u0627\u0641 \u0627\u0644\u062A\u0634\u063A\u064A\u0644 \u0648\u0627\u0644\u062E\u0631\u0648\u062C
shutdown-button-aria = \u0625\u064A\u0642\u0627\u0641 \u062C\u0645\u064A\u0639 \u062A\u0637\u0628\u064A\u0642\u0627\u062A Quantlinks \u0648\u0625\u063A\u0644\u0627\u0642 \u0639\u0644\u0627\u0645\u0629 \u0627\u0644\u062A\u0628\u0648\u064A\u0628 \u0647\u0630\u0647
shutdown-button-hint = \u064A\u0648\u0642\u0641 \u0643\u0644 \u062A\u0637\u0628\u064A\u0642\u0627\u062A Quantlinks \u0642\u064A\u062F \u0627\u0644\u062A\u0634\u063A\u064A\u0644\u060C \u0648\u064A\u0633\u062A\u0639\u064A\u062F \u062D\u0627\u0644\u0629 \u0634\u0628\u0643\u0629 \u0627\u0644\u0645\u0636\u064A\u0641\u060C \u0648\u064A\u063A\u0644\u0642 \u0639\u0644\u0627\u0645\u0629 \u0627\u0644\u062A\u0628\u0648\u064A\u0628 \u0647\u0630\u0647 \u0628\u0639\u062F \u0627\u0643\u062A\u0645\u0627\u0644 \u0627\u0644\u0625\u064A\u0642\u0627\u0641.
shutdown-progress = \u062C\u0627\u0631\u064D \u0625\u064A\u0642\u0627\u0641 \u062C\u0645\u064A\u0639 \u062A\u0637\u0628\u064A\u0642\u0627\u062A Quantlinks\u2026
shutdown-incomplete = \u062A\u0639\u0630\u0651\u0631 \u0625\u064A\u0642\u0627\u0641 \u062C\u0645\u064A\u0639 \u062A\u0637\u0628\u064A\u0642\u0627\u062A Quantlinks.
shutdown-timeout = \u0627\u0646\u062A\u0647\u062A \u0645\u0647\u0644\u0629 \u0627\u0644\u0627\u0646\u062A\u0638\u0627\u0631 \u0644\u0625\u064A\u0642\u0627\u0641 \u062A\u0637\u0628\u064A\u0642\u0627\u062A Quantlinks.
shutdown-complete = \u062A\u0645 \u0625\u064A\u0642\u0627\u0641 \u062C\u0645\u064A\u0639 \u062A\u0637\u0628\u064A\u0642\u0627\u062A Quantlinks.
shutdown-complete-hint = \u064A\u0645\u0643\u0646\u0643 \u0625\u063A\u0644\u0627\u0642 \u0639\u0644\u0627\u0645\u0629 \u0627\u0644\u062A\u0628\u0648\u064A\u0628 \u0647\u0630\u0647 \u0627\u0644\u0622\u0646.
shutdown-complete-title = \u062A\u0645 \u0625\u064A\u0642\u0627\u0641 Quantlinks
diagnostics-telemetry-fields-required = \u0623\u062F\u062E\u0644 \u062D\u0642\u0644\u0627\u064B \u0639\u0627\u0645\u0627\u064B \u0648\u0627\u062D\u062F\u0627\u064B \u0639\u0644\u0649 \u0627\u0644\u0623\u0642\u0644 \u0639\u0646\u062F \u062A\u0641\u0639\u064A\u0644 \u0627\u0644\u0646\u0634\u0631 \u0627\u0644\u0639\u0627\u0645.

connection-state-explain = \u0633\u0628\u0628 \u0647\u0630\u0647 \u0627\u0644\u062D\u0627\u0644\u0629
connection-state-source = \u0645\u0634\u062A\u0642\u0629 \u0645\u0646 \u0627\u0644\u0623\u0642\u0631\u0627\u0646 \u0627\u0644\u0646\u0634\u0637\u064A\u0646 \u0648\u0627\u0644\u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u0646\u0634\u0637\u0629 \u0648\u0627\u0644\u0627\u0645\u062A\u062B\u0627\u0644 \u0644\u062F\u0648\u0631\u0629 \u0627\u0644\u0639\u0645\u0644 \u0648\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0646\u0641\u0642. \u063A\u064A\u0651\u0631 \u0627\u0644\u062A\u0648\u062C\u064A\u0647 \u0641\u064A \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0623\u0648 \u0627\u0644\u0634\u0628\u0643\u0629.
dashboard-port-bind-default = \u0627\u0633\u062A\u062E\u062F\u0627\u0645 \u0646\u0642\u0644 UDP \u0627\u0644\u0627\u0641\u062A\u0631\u0627\u0636\u064A
dashboard-port-bind-staged = \u062A\u0645 \u062A\u062C\u0647\u064A\u0632 \u0646\u0642\u0644 UDP \u0627\u0644\u0627\u0641\u062A\u0631\u0627\u0636\u064A\u061B \u0631\u0627\u062C\u0639\u0647 \u0648\u0637\u0628\u0651\u0642\u0647 \u0641\u064A \u0627\u0644\u0634\u0628\u0643\u0629 (\u062A\u062A\u0637\u0644\u0628 \u062A\u063A\u064A\u064A\u0631\u0627\u062A \u0627\u0644\u0646\u0642\u0644 \u0625\u0639\u0627\u062F\u0629 \u062A\u0634\u063A\u064A\u0644 netd).
privacy-open-settings = \u0631\u0627\u062C\u0639 \u0641\u064A \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A
resolver-card = \u0627\u0644\u0645\u062D\u0644\u0644 \u0648 DNS
resolver-intro = \u0627\u0636\u0628\u0637 \u0648\u0636\u0639 DNS \u0644\u0644\u0646\u0641\u0642 \u0648stub DNS \u0627\u0644\u0645\u062D\u0644\u064A \u0648\u0627\u0644\u0645\u062D\u0644\u0644 \u0627\u0644\u0623\u0639\u0644\u0649.
resolver-vpn-dns-mode = \u0648\u0636\u0639 DNS \u0644\u0644\u0646\u0641\u0642
resolver-stub-enabled = \u062A\u0641\u0639\u064A\u0644 stub DNS \u0627\u0644\u0645\u062D\u0644\u064A
resolver-stub-listen = \u0639\u0646\u0648\u0627\u0646 \u0627\u0633\u062A\u0645\u0627\u0639 stub
resolver-upstream = \u0627\u0644\u0645\u062D\u0644\u0644 \u0627\u0644\u0623\u0639\u0644\u0649
diagnostics-confirm-repair-required = \u062D\u062F\u062F "\u0623\u0624\u0643\u062F \u0623\u0646 \u0625\u0635\u0644\u0627\u062D \u0627\u0644\u0637\u0628\u064A\u0628 \u0642\u062F \u064A\u0639\u062F\u0651\u0644 \u062D\u0627\u0644\u0629 \u0634\u0628\u0643\u0629 \u0627\u0644\u0645\u0636\u064A\u0641" \u0642\u0628\u0644 \u0627\u0644\u0625\u0635\u0644\u0627\u062D.
diagnostics-doctor-repaired = \u0627\u0643\u062A\u0645\u0644 \u0625\u0635\u0644\u0627\u062D \u0627\u0644\u0634\u0628\u0643\u0629.
nav-workloads = \u0645\u0647\u0627\u0645 \u0627\u0644\u0639\u0645\u0644
nav-policy-resilience = \u0627\u0644\u0633\u064A\u0627\u0633\u0629 \u0648\u0627\u0644\u0645\u0631\u0648\u0646\u0629
section-status-desc = \u0627\u0644\u062D\u0627\u0644\u0629 \u0627\u0644\u062D\u0627\u0644\u064A\u0629 \u0627\u0644\u062A\u064A \u064A\u0628\u0644\u063A \u0639\u0646\u0647\u0627 \u0627\u0644\u062E\u0627\u062F\u0645.
section-controls-desc = \u0639\u0646\u0627\u0635\u0631 \u0627\u0644\u062A\u062D\u0643\u0645 \u0627\u0644\u0623\u0633\u0627\u0633\u064A\u0629 \u0644\u0647\u0630\u0647 \u0627\u0644\u0645\u0647\u0645\u0629.
section-config-desc = \u0642\u064A\u0645 \u0627\u0644\u062A\u0643\u0648\u064A\u0646 \u0627\u0644\u0641\u0639\u0651\u0627\u0644\u0629 \u0648\u0645\u0635\u062F\u0631\u0647\u0627.
section-sharing-desc = \u0623\u062F\u0648\u0627\u062A \u0645\u0634\u0627\u0631\u0643\u0629 \u0648\u0645\u0632\u0627\u0645\u0646\u0629 \u0627\u062E\u062A\u064A\u0627\u0631\u064A\u0629\u060C \u0645\u0637\u0648\u064A\u0629 \u062D\u062A\u0649 \u062A\u062D\u062A\u0627\u062C \u0625\u0644\u064A\u0647\u0627.
section-advanced-desc = \u062E\u064A\u0627\u0631\u0627\u062A \u0627\u0644\u062E\u0628\u0631\u0627\u0621 \u0648\u0627\u0644\u0623\u0642\u0644 \u0627\u0633\u062A\u062E\u062F\u0627\u0645\u0627\u064B\u060C \u0645\u0637\u0648\u064A\u0629 \u062D\u062A\u0649 \u062A\u064F\u0641\u062A\u062D.
section-advanced-danger-title = \u0625\u062C\u0631\u0627\u0621\u0627\u062A \u0645\u062A\u0642\u062F\u0645\u0629 \u0648\u062A\u062F\u0645\u064A\u0631\u064A\u0629
section-danger-desc = \u0642\u062F \u062A\u0642\u0637\u0639 \u0627\u0644\u062A\u063A\u064A\u064A\u0631\u0627\u062A \u0647\u0646\u0627 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0623\u0648 \u062A\u0639\u064A\u062F \u062D\u0627\u0644\u0629 \u0634\u0628\u0643\u0629 \u0627\u0644\u0645\u0636\u064A\u0641. \u0631\u0627\u062C\u0639\u0647\u0627 \u0628\u0639\u0646\u0627\u064A\u0629.
section-workloads-desc = \u0645\u0647\u0627\u0645 \u0627\u0644\u0646\u0642\u0644 \u0648\u0627\u0644\u0645\u0648\u0627\u0642\u0639 \u0648\u0627\u0644\u0648\u0633\u0627\u0626\u0637 \u0648\u0627\u0644\u0625\u0636\u0627\u0641\u0627\u062A \u0627\u0644\u062E\u0627\u0636\u0639\u0629 \u0644\u0644\u0625\u0634\u0631\u0627\u0641 \u0645\u0639 \u062D\u0627\u0644\u062A\u0647\u0627 \u0648\u0645\u062D\u0627\u0633\u0628\u062A\u0647\u0627.
relay-section-title = \u0627\u0644\u062A\u0648\u062C\u064A\u0647 \u0648\u0627\u0644\u062A\u062A\u0627\u0628\u0639 \u0648VPN
relay-section-desc = \u0627\u0641\u0647\u0645 \u0633\u0628\u0628 \u0627\u0633\u062A\u062E\u062F\u0627\u0645 \u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u062A\u062A\u0627\u0628\u0639 \u0648\u063A\u064A\u0651\u0631 \u0627\u0644\u062A\u0648\u062C\u064A\u0647 \u0623\u0648 \u0627\u0644\u0645\u0644\u0641\u0627\u062A \u0627\u0644\u0645\u062D\u0641\u0648\u0638\u0629.
relay-explanation = \u064A\u0639\u064A\u062F \u0648\u0636\u0639 \u0627\u0644\u062A\u062A\u0627\u0628\u0639 \u062A\u0648\u062C\u064A\u0647 \u062D\u0631\u0643\u0629 \u0627\u0644\u0645\u0631\u0648\u0631 \u0627\u0644\u0645\u0634\u0641\u0631\u0629 \u0639\u0628\u0631 \u0646\u0638\u064A\u0631 \u0622\u062E\u0631 \u064A\u0645\u0643\u0646 \u0627\u0644\u0648\u0635\u0648\u0644 \u0625\u0644\u064A\u0647 \u0639\u0646\u062F\u0645\u0627 \u0644\u0627 \u064A\u062A\u0648\u0641\u0631 \u0645\u0633\u0627\u0631 \u0645\u0628\u0627\u0634\u0631. \u0627\u0633\u0645\u062D \u0628\u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u062A\u062A\u0627\u0628\u0639 \u0641\u064A \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u062A\u0648\u062C\u064A\u0647 \u0625\u0630\u0627 \u0623\u0631\u062F\u062A \u0644\u0647\u0630\u0647 \u0627\u0644\u0639\u0642\u062F\u0629 \u0623\u0646 \u062A\u062A\u062A\u0627\u0628\u0639 \u0644\u063A\u064A\u0631\u0647\u0627\u061B \u0648\u0627\u062E\u062A\u0631 \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0633\u0628\u0642 \u0627\u0644\u0645\u062C\u0647\u0648\u0644 \u0623\u0648 \u0641\u0639\u0651\u0644 \u062A\u0648\u062C\u064A\u0647 \u0627\u0644\u062B\u0648\u0645 \u0644\u0644\u062A\u0648\u062C\u064A\u0647 \u0627\u0644\u062E\u0627\u0635. \u062A\u0638\u0647\u0631 \u0627\u0644\u0623\u0642\u0631\u0627\u0646 \u0627\u0644\u0646\u0634\u0637\u0629 \u062F\u0648\u0646 \u0645\u0633\u0627\u0631 \u0645\u0628\u0627\u0634\u0631 \u0643\u062A\u062A\u0627\u0628\u0639 \u062D\u062A\u0649 \u064A\u0638\u0647\u0631 \u0645\u0633\u0627\u0631 \u0645\u0628\u0627\u0634\u0631.
relay-open-settings = \u0641\u062A\u062D \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u062A\u062A\u0627\u0628\u0639
relay-controls-title = \u0639\u0646\u0627\u0635\u0631 \u062A\u062D\u0643\u0645 \u062A\u0648\u062C\u064A\u0647 \u0627\u0644\u062A\u062A\u0627\u0628\u0639
relay-controls-desc = \u062C\u0647\u0651\u0632 \u062A\u063A\u064A\u064A\u0631\u0627\u062A \u0627\u0644\u062A\u062A\u0627\u0628\u0639 \u0648\u0645\u0644\u0641 \u0627\u0644\u062A\u0648\u062C\u064A\u0647 \u062B\u0645 \u062E\u0637\u0637\u0647\u0627 \u0648\u0637\u0628\u0651\u0642\u0647\u0627 \u0645\u0639 \u0628\u0642\u064A\u0629 \u0627\u0644\u062A\u0643\u0648\u064A\u0646.
relay-profile-label = \u0645\u0644\u0641 \u0627\u0644\u062A\u0648\u062C\u064A\u0647 \u0627\u0644\u0627\u0641\u062A\u0631\u0627\u0636\u064A
relay-profile-hint = \u0627\u0644\u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u0645\u062A\u0639\u062F\u062F\u0629 \u0627\u0644\u0645\u0628\u0627\u0634\u0631\u0629 \u062A\u0641\u0636\u0651\u0644 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0627\u0644\u0645\u0628\u0627\u0634\u0631\u061B \u0648\u0627\u0644\u0634\u0628\u0643\u0629 \u0627\u0644\u0645\u062A\u0631\u0627\u0628\u0637\u0629 \u062A\u0633\u062A\u062E\u062F\u0645 \u0627\u0644\u062A\u062A\u0627\u0628\u0639\u061B \u0648garlic mixnet \u064A\u0636\u064A\u0641 \u0642\u0641\u0632\u0627\u062A \u062E\u0635\u0648\u0635\u064A\u0629\u061B \u0648\u0627\u0644\u062D\u0632\u0645\u0629 \u0627\u0644\u0645\u0642\u064A\u0651\u062F\u0629 \u062A\u062E\u062F\u0645 \u0631\u0648\u0627\u0628\u0637 E0.
relay-allow-label = \u0627\u0644\u0633\u0645\u0627\u062D \u0628\u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u062A\u062A\u0627\u0628\u0639
relay-allow-hint = \u064A\u0633\u0645\u062D \u0644\u062D\u0631\u0643\u0629 \u0627\u0644\u0645\u0631\u0648\u0631 \u0628\u0627\u0633\u062A\u062E\u062F\u0627\u0645 \u0623\u0642\u0631\u0627\u0646 \u0627\u0644\u062A\u062A\u0627\u0628\u0639 \u0639\u0646\u062F \u063A\u064A\u0627\u0628 \u0645\u0633\u0627\u0631 \u0645\u0628\u0627\u0634\u0631\u060C \u0648\u064A\u0633\u0645\u062D \u0644\u0647\u0630\u0647 \u0627\u0644\u0639\u0642\u062F\u0629 \u0628\u062A\u0645\u0631\u064A\u0631 \u062D\u0631\u0643\u0629 \u0627\u0644\u062A\u062A\u0627\u0628\u0639.
relay-garlic-label = \u0627\u0644\u0633\u0645\u0627\u062D \u0628\u0640 garlic mixnet
relay-garlic-hint = \u064A\u0641\u0639\u0651\u0644 \u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u062B\u0648\u0645 \u0627\u0644\u062E\u0627\u0635\u0629. \u064A\u062A\u0637\u0644\u0628 \u0627\u0644\u0633\u0645\u0627\u062D \u0628\u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u062A\u062A\u0627\u0628\u0639.
relay-staged = \u062A\u0645 \u062A\u062C\u0647\u064A\u0632 \u062A\u0648\u062C\u064A\u0647 \u0627\u0644\u062A\u062A\u0627\u0628\u0639. \u062E\u0637\u0637 \u0627\u0644\u062A\u0643\u0648\u064A\u0646 \u0648\u0637\u0628\u0651\u0642\u0647 \u0644\u062A\u0646\u0634\u064A\u0637\u0647.
relay-current-state = \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0627\u0644\u062D\u0627\u0644\u064A: { $state }
relay-state-reason = \u0627\u0644\u0633\u0628\u0628: { $reason }
connection-reason-direct = \u064A\u062A\u0648\u0641\u0631 \u0645\u0633\u0627\u0631 \u0646\u0638\u064A\u0631 \u0645\u0628\u0627\u0634\u0631 \u0623\u0648 \u0646\u0641\u0642 \u0646\u0634\u0637.
connection-reason-relay = \u0644\u0627 \u064A\u062A\u0648\u0641\u0631 \u0645\u0633\u0627\u0631 \u0645\u0628\u0627\u0634\u0631\u060C \u0644\u0630\u0627 \u062A\u0633\u062A\u062E\u062F\u0645 \u0627\u0644\u062D\u0631\u0643\u0629 \u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u062A\u062A\u0627\u0628\u0639 \u0623\u0648 \u0646\u0641\u0642\u0627\u064B \u0646\u0634\u0637\u0627\u064B.
connection-reason-degraded = \u0627\u0644\u0627\u0645\u062A\u062B\u0627\u0644 \u0644\u062F\u0648\u0631\u0629 \u0627\u0644\u062A\u0634\u063A\u064A\u0644 \u0623\u0648 \u0641\u062D\u0635 \u0646\u0638\u0627\u0645 \u0641\u0631\u0639\u064A \u064A\u062D\u062A\u0627\u062C \u0625\u0644\u0649 \u0627\u0646\u062A\u0628\u0627\u0647.
connection-reason-blocked = \u0644\u0627 \u064A\u062A\u0648\u0641\u0631 \u0646\u0638\u064A\u0631 \u0623\u0648 \u0645\u0633\u0627\u0631 \u0623\u0648 \u0646\u0641\u0642 \u0646\u0634\u0637.
connection-why-title = \u0633\u0628\u0628 \u062D\u0627\u0644\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0647\u0630\u0647
diagnostics-connectivity-title = \u062A\u0634\u062E\u064A\u0635\u0627\u062A \u0627\u0644\u0627\u062A\u0635\u0627\u0644
diagnostics-connectivity-desc = \u0645\u0648\u062F\u0645 \u0627\u0644\u0631\u0627\u062F\u064A\u0648 \u0648\u0645\u0633\u0627\u0631\u0627\u062A \u0627\u0644\u0634\u0628\u0643\u0629 \u0648\u0627\u0644\u0646\u0642\u0644 \u0627\u0644\u0645\u0642\u064A\u0651\u062F \u0648\u0639\u062F\u0627\u062F\u0627\u062A \u0623\u0646\u0641\u0627\u0642 \u0627\u0644\u0645\u0633\u0627\u0631 \u0627\u0644\u0633\u0631\u064A\u0639.
diagnostics-privacy-title = \u0627\u0644\u062E\u0635\u0648\u0635\u064A\u0629 \u0648\u0627\u0644\u0642\u064A\u0627\u0633 \u0639\u0646 \u0628\u064F\u0639\u062F
diagnostics-privacy-desc = \u0631\u0627\u062C\u0639 \u0645\u0648\u0627\u0641\u0642\u0629 \u0627\u0644\u0642\u064A\u0627\u0633 \u0639\u0646 \u0628\u064F\u0639\u062F \u0648\u0645\u0627 \u0625\u0630\u0627 \u0643\u0627\u0646 \u0627\u0644\u0627\u0633\u062A\u0642\u0628\u0627\u0644 \u0627\u0644\u0639\u0627\u0645 \u064A\u0639\u0645\u0644. \u0627\u0644\u0645\u0648\u0627\u0641\u0642\u0629 \u0645\u062A\u0648\u0642\u0641\u0629 \u0627\u0641\u062A\u0631\u0627\u0636\u064A\u0627\u064B \u0648\u062A\u0628\u0642\u0649 \u062D\u062A\u0649 \u0633\u062D\u0628\u0647\u0627.
diagnostics-support-title = \u0627\u0644\u062F\u0639\u0645 \u0648\u0627\u062E\u062A\u0628\u0627\u0631 \u0627\u0644\u062A\u0633\u0631\u0628 \u0648\u0627\u0644\u0625\u0635\u0644\u0627\u062D
diagnostics-support-desc = \u0634\u063A\u0651\u0644 \u0641\u062D\u0648\u0635 \u0627\u0644\u0627\u062D\u062A\u0648\u0627\u0621 \u0648\u0627\u0641\u062D\u0635 \u0634\u0628\u0643\u0629 \u0627\u0644\u0645\u0636\u064A\u0641 \u0623\u0648 \u0623\u0635\u0644\u062D\u0647\u0627 \u0648\u062A\u0628\u0627\u062F\u0644 \u062D\u0632\u0645 \u0627\u0644\u062F\u0639\u0645 \u0627\u0644\u0645\u0642\u064A\u0651\u062F\u0629.
diagnostics-advanced-title = \u0645\u062A\u0642\u062F\u0645: \u0627\u0644\u0633\u062C\u0644\u0627\u062A \u0648\u0627\u0644\u0645\u0642\u0627\u064A\u064A\u0633 \u0648\u0627\u0644\u062A\u062D\u062F\u064A\u062B\u0627\u062A
diagnostics-advanced-desc = \u0633\u062C\u0644\u0627\u062A \u0645\u062D\u062F\u0648\u062F\u0629 \u0648\u0645\u064A\u0632\u0627\u0646\u064A\u0627\u062A \u0631\u0648\u0627\u0628\u0637 \u0648\u0645\u0642\u0627\u064A\u064A\u0633 \u0645\u062C\u0645\u0651\u0639\u0629 \u0648\u0641\u062D\u0648\u0635 \u0648\u062A\u062D\u062F\u064A\u062B\u0627\u062A \u0645\u0648\u0642\u0651\u0639\u0629.
connect-intent-title = \u0646\u064A\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0627\u0644\u062D\u0627\u0644\u064A\u0629
connect-intent-desc = \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0633\u0628\u0642 \u0627\u0644\u0646\u0634\u0637 \u0644\u0644\u062E\u0627\u062F\u0645 \u0648\u062D\u0627\u0644\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0627\u0644\u0645\u0634\u062A\u0642\u0629 \u0642\u0628\u0644 \u0627\u062E\u062A\u064A\u0627\u0631 \u062A\u063A\u064A\u064A\u0631.
connect-routing-card = \u0642\u062F\u0631\u0627\u062A \u0627\u0644\u062A\u0648\u062C\u064A\u0647
connect-routing-desc = \u0645\u0644\u0641 \u0627\u0644\u062A\u0648\u062C\u064A\u0647 \u0648\u0642\u062F\u0631\u0627\u062A \u0627\u0644\u062A\u062A\u0627\u0628\u0639 \u0627\u0644\u0646\u0627\u062A\u062C\u0629 \u0639\u0646 \u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0633\u0628\u0642 \u0627\u0644\u0645\u062E\u062A\u0627\u0631. \u0631\u0627\u062C\u0639\u0647\u0627 \u0641\u064A \u0627\u0644\u0634\u0628\u0643\u0629 \u0642\u0628\u0644 \u0627\u0644\u062A\u0637\u0628\u064A\u0642.
connect-routing-link = \u0641\u062A\u062D \u0639\u0646\u0627\u0635\u0631 \u062A\u062D\u0643\u0645 \u062A\u0648\u062C\u064A\u0647 \u0627\u0644\u0634\u0628\u0643\u0629
messages-inbox-title = \u0627\u0644\u0648\u0627\u0631\u062F \u0648\u0627\u0644\u0645\u062D\u0627\u062F\u062B\u0629
messages-inbox-desc = \u0627\u062E\u062A\u0631 \u0645\u062D\u0627\u062F\u062B\u0629 \u0648\u0627\u0642\u0631\u0623 \u0633\u0644\u0633\u0644\u062A\u0647\u0627 \u0648\u0627\u0628\u062D\u062B \u0641\u064A \u0633\u062C\u0644 \u0627\u0644\u0631\u0633\u0627\u0626\u0644.
messages-composer-desc = \u0627\u0643\u062A\u0628 \u0631\u0633\u0627\u0644\u0629 \u0648\u0623\u0631\u0641\u0642 \u0645\u0644\u0641\u0627\u062A \u0644\u0644\u0648\u062C\u0647\u0629 \u0627\u0644\u0645\u062E\u062A\u0627\u0631\u0629.
messages-details-desc = \u062A\u062D\u0642\u0642 \u062C\u0647\u0629 \u0627\u0644\u0627\u062A\u0635\u0627\u0644 \u0648\u062D\u0636\u0648\u0631\u0647\u0627 \u0644\u0644\u0645\u062D\u0627\u062F\u062B\u0629 \u0627\u0644\u0645\u062E\u062A\u0627\u0631\u0629. \u062A\u0628\u0642\u0649 \u062A\u0641\u0627\u0635\u064A\u0644 \u0627\u0644\u0634\u0628\u0643\u0629 \u0648\u0627\u0644\u0631\u0627\u062F\u064A\u0648 \u0641\u064A \u0627\u0644\u062A\u0634\u062E\u064A\u0635\u0627\u062A.
messages-shared-files-desc = \u0627\u0644\u0645\u0644\u0641\u0627\u062A \u0627\u0644\u0645\u0631\u0633\u0644\u0629 \u0641\u064A \u0647\u0630\u0647 \u0627\u0644\u062C\u0644\u0633\u0629 \u0645\u0639 \u062D\u0627\u0644\u0629 \u0646\u0642\u0644\u0647\u0627 \u0648\u0631\u0648\u0627\u0628\u0637 \u0645\u0634\u0627\u0631\u0643\u062A\u0647\u0627.
chat-shared-files-empty = \u0644\u0627 \u062A\u0648\u062C\u062F \u0645\u0644\u0641\u0627\u062A \u0645\u0634\u062A\u0631\u0643\u0629 \u0641\u064A \u0647\u0630\u0647 \u0627\u0644\u062C\u0644\u0633\u0629 \u0628\u0639\u062F.
settings-section-identity-title = \u0627\u0644\u0647\u0648\u064A\u0629 \u0648\u0627\u0644\u0639\u0642\u062F\u0629
settings-section-identity-desc = \u062F\u0648\u0631 \u0627\u0644\u0639\u0642\u062F\u0629 \u0648\u0627\u0633\u0645 \u0627\u0644\u0639\u0631\u0636 \u0648\u0627\u0644\u0625\u0639\u062F\u0627\u062F \u0627\u0644\u0645\u0633\u0628\u0642 \u0644\u0644\u0646\u064A\u0629.
settings-section-network-title = \u0627\u0644\u0634\u0628\u0643\u0629 \u0648\u0646\u0642\u0644 \u0627\u0644\u0631\u0633\u0627\u0626\u0644
settings-section-network-desc = \u0645\u0646\u0627\u0641\u0630 \u0627\u0644\u0627\u0633\u062A\u0645\u0627\u0639 \u0648\u062D\u062F\u0648\u062F \u0627\u0644\u0623\u0642\u0631\u0627\u0646 \u0648\u0627\u0644\u0627\u0643\u062A\u0634\u0627\u0641 \u0648\u0646\u0642\u0644 UDP/\u0627\u0644\u0631\u0627\u062F\u064A\u0648 \u0648\u062D\u062F\u0648\u062F \u0627\u0644\u0645\u0633\u0627\u0647\u0645\u0629.
settings-section-dns-title = DNS \u0648\u0627\u0644\u0645\u062D\u0644\u0644
settings-section-dns-desc = \u0648\u0636\u0639 DNS \u0644\u0644\u0646\u0641\u0642 \u0648\u0648\u0643\u064A\u0644 DNS \u0627\u0644\u0645\u062D\u0644\u064A \u0648\u0627\u0644\u0645\u062D\u0644\u0644 \u0627\u0644\u0639\u0644\u0648\u064A \u0648\u0642\u0648\u0627\u0626\u0645 \u062D\u0638\u0631 DNS.
settings-section-routing-title = \u0627\u0644\u062A\u0648\u062C\u064A\u0647 \u0648VPN \u0648\u0627\u0644\u0623\u0645\u0627\u0646
settings-section-routing-desc = \u0627\u062E\u062A\u064A\u0627\u0631 \u0627\u0644\u0645\u0633\u0627\u0631 \u0648\u0642\u062F\u0631\u0627\u062A \u0627\u0644\u062A\u062A\u0627\u0628\u0639 \u0648\u0627\u0644\u0634\u0628\u0643\u0629 \u0627\u0644\u0645\u062E\u0641\u064A\u0629 \u0648\u0633\u0644\u0648\u0643 \u0646\u0641\u0642 VPN \u0648\u0645\u0641\u062A\u0627\u062D \u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0648\u0627\u0644\u0645\u0633\u0627\u0631\u0627\u062A.
settings-section-advanced-title = \u0645\u062A\u0642\u062F\u0645: \u0627\u0644\u062A\u062E\u0632\u064A\u0646 \u0648\u0627\u0644\u0631\u0627\u062F\u064A\u0648 \u0648\u0627\u0644\u0625\u0636\u0627\u0641\u0627\u062A \u0648\u0627\u0644\u0642\u064A\u0627\u0633 \u0648\u0627\u0644\u062A\u0634\u0641\u064A\u0631 \u0648\u0627\u0644\u0623\u0633\u0631\u0627\u0631
settings-section-advanced-desc = \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0623\u0642\u0644 \u0627\u0633\u062A\u062E\u062F\u0627\u0645\u0627\u064B \u0645\u062B\u0644 \u0627\u0644\u062A\u062E\u0632\u064A\u0646 \u0648\u0639\u062A\u0627\u062F \u0627\u0644\u0631\u0627\u062F\u064A\u0648 \u0648\u0627\u0644\u0625\u0636\u0627\u0641\u0627\u062A \u0648\u0627\u0633\u062A\u0642\u0628\u0627\u0644 \u0627\u0644\u0642\u064A\u0627\u0633 \u0648\u0627\u0644\u062A\u0634\u0641\u064A\u0631 \u0648\u0645\u0639\u0631\u0651\u0641\u0627\u062A \u0627\u0644\u0645\u0641\u0627\u062A\u064A\u062D.
settings-staged-title = \u062A\u0637\u0628\u064A\u0642 \u0627\u0644\u062A\u063A\u064A\u064A\u0631\u0627\u062A \u0627\u0644\u0645\u062C\u0647\u0632\u0629
settings-staged-desc = \u062A\u0628\u0642\u0649 \u0627\u0644\u062A\u0639\u062F\u064A\u0644\u0627\u062A \u0645\u062C\u0647\u0632\u0629 \u0647\u0646\u0627 \u062D\u062A\u0649 \u062A\u0637\u0628\u0651\u0642\u0647\u0627.
settings-staged-none = \u0644\u0627 \u062A\u0648\u062C\u062F \u062A\u063A\u064A\u064A\u0631\u0627\u062A \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0645\u062C\u0647\u0632\u0629. \u0639\u062F\u0651\u0644 \u0625\u0639\u062F\u0627\u062F\u0627\u064B \u0623\u0639\u0644\u0627\u0647 \u062B\u0645 \u062E\u0637\u0637 \u0648\u0637\u0628\u0651\u0642.
settings-staged-count = { $count } \u062A\u063A\u064A\u064A\u0631\u0627\u062A \u0645\u062C\u0647\u0632\u0629
settings-staged-change = { $key }: { $old } \u2190 { $new }
settings-staged-plan = \u062A\u062E\u0637\u064A\u0637 \u0627\u0644\u062A\u063A\u064A\u064A\u0631\u0627\u062A \u0627\u0644\u0645\u062C\u0647\u0632\u0629
settings-staged-apply = \u062A\u0637\u0628\u064A\u0642 \u0627\u0644\u062A\u063A\u064A\u064A\u0631\u0627\u062A \u0627\u0644\u0645\u062C\u0647\u0632\u0629
settings-staged-discard = \u062A\u062C\u0627\u0647\u0644 \u0627\u0644\u062A\u063A\u064A\u064A\u0631\u0627\u062A \u0627\u0644\u0645\u062C\u0647\u0632\u0629
settings-staged-discarded = \u062A\u0645 \u062A\u062C\u0627\u0647\u0644 \u062A\u063A\u064A\u064A\u0631\u0627\u062A \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0645\u062C\u0647\u0632\u0629.
settings-staged-open = \u0627\u0644\u0645\u0631\u0627\u062C\u0639\u0629 \u0641\u064A \u0627\u0644\u0634\u0628\u0643\u0629
settings-staged-plan-ready = \u062E\u0637\u0629 \u0627\u0644\u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0645\u062C\u0647\u0632\u0629 \u062C\u0627\u0647\u0632\u0629. \u0623\u0643\u0651\u062F \u0627\u0644\u062E\u0637\u0629 \u0642\u0628\u0644 \u0627\u0644\u062A\u0637\u0628\u064A\u0642.
settings-restart-required = \u064A\u062A\u0637\u0644\u0628 \u0625\u0639\u0627\u062F\u0629 \u062A\u0634\u063A\u064A\u0644 \u0627\u0644\u062E\u0627\u062F\u0645
settings-restart-hint = \u064A\u0633\u0631\u064A \u0647\u0630\u0627 \u0627\u0644\u062A\u063A\u064A\u064A\u0631 \u0628\u0639\u062F \u0625\u0639\u0627\u062F\u0629 \u062A\u0634\u063A\u064A\u0644 \u0627\u0644\u062E\u0627\u062F\u0645.
settings-staged-plan-missing = \u062C\u0647\u0651\u0632 \u0625\u0639\u062F\u0627\u062F\u0627\u064B \u0648\u0627\u062D\u062F\u0627\u064B \u0639\u0644\u0649 \u0627\u0644\u0623\u0642\u0644 \u0642\u0628\u0644 \u0627\u0644\u062A\u062E\u0637\u064A\u0637.
settings-staged-confirm = \u0631\u0627\u062C\u0639\u062A \u0627\u0644\u062E\u0637\u0629 \u0627\u0644\u0645\u062C\u0647\u0632\u0629 \u0648\u0623\u0624\u0643\u062F \u062A\u0637\u0628\u064A\u0642\u0647\u0627.
docs-group-start = \u0627\u0644\u0628\u062F\u0627\u064A\u0629
docs-group-day-to-day = \u0627\u0644\u0645\u0647\u0627\u0645 \u0627\u0644\u064A\u0648\u0645\u064A\u0629
docs-group-network = \u0627\u0644\u0634\u0628\u0643\u0629 \u0648\u0627\u0644\u062A\u0648\u062C\u064A\u0647
docs-group-operations = \u0627\u0644\u062A\u0634\u063A\u064A\u0644
docs-group-reference = \u0639\u0646\u0627\u0635\u0631 \u0627\u0644\u062A\u062D\u0643\u0645 \u0648\u0627\u0644\u0645\u0631\u0627\u062C\u0639
routing-profile-direct-multipath = \u0645\u0633\u0627\u0631\u0627\u062A \u0645\u062A\u0639\u062F\u062F\u0629 \u0645\u0628\u0627\u0634\u0631\u0629 (\u0645\u0644\u0641 A)
routing-profile-compact-spanning-mesh = \u0634\u0628\u0643\u0629 \u0645\u062A\u0631\u0627\u0628\u0637\u0629 \u0645\u0636\u063A\u0648\u0637\u0629 (\u0645\u0644\u0641 B)
routing-profile-garlic-mixnet = \u0634\u0628\u0643\u0629 \u0627\u0644\u062B\u0648\u0645 (\u0645\u0644\u0641 C)
routing-profile-constrained-parcel = \u062D\u0632\u0645\u0629 \u0645\u0642\u064A\u0651\u062F\u0629 (\u0645\u0644\u0641 D)
workloads-title = \u0645\u0647\u0627\u0645 \u0627\u0644\u0639\u0645\u0644
policy-resilience-title = \u0627\u0644\u0633\u064A\u0627\u0633\u0629 \u0648\u0627\u0644\u0645\u0631\u0648\u0646\u0629
github-link-label = \u0645\u0633\u062A\u0648\u062F\u0639 GitHub
github-link-aria = \u0641\u062A\u062D \u0645\u0633\u062A\u0648\u062F\u0639 quantlinks \u0639\u0644\u0649 GitHub
workload-actions = \u0627\u0644\u0625\u062C\u0631\u0627\u0621\u0627\u062A
workload-action-start = \u062A\u0634\u063A\u064A\u0644
workload-action-stop = \u0625\u064A\u0642\u0627\u0641
workload-action-restart = \u0625\u0639\u0627\u062F\u0629 \u062A\u0634\u063A\u064A\u0644
workload-action-confirm = \u0623\u0624\u0643\u062F \u0625\u062C\u0631\u0627\u0621\u0627\u062A \u0627\u0644\u062A\u0634\u063A\u064A\u0644 \u0648\u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0648\u0625\u0639\u0627\u062F\u0629 \u0627\u0644\u062A\u0634\u063A\u064A\u0644 \u0644\u0642\u0633\u0645 \u0645\u0647\u0627\u0645 \u0627\u0644\u0639\u0645\u0644 \u0647\u0630\u0627.
workload-action-aria-start = \u062A\u0634\u063A\u064A\u0644 \u0645\u0647\u0645\u0629 \u0627\u0644\u0639\u0645\u0644 { $id }
workload-action-aria-stop = \u0625\u064A\u0642\u0627\u0641 \u0645\u0647\u0645\u0629 \u0627\u0644\u0639\u0645\u0644 { $id }
workload-action-aria-restart = \u0625\u0639\u0627\u062F\u0629 \u062A\u0634\u063A\u064A\u0644 \u0645\u0647\u0645\u0629 \u0627\u0644\u0639\u0645\u0644 { $id }
workload-action-required = \u0623\u0643\u0651\u062F \u0625\u062C\u0631\u0627\u0621\u0627\u062A \u062F\u0648\u0631\u0629 \u062D\u064A\u0627\u0629 \u0645\u0647\u0627\u0645 \u0627\u0644\u0639\u0645\u0644 \u0642\u0628\u0644 \u0627\u0644\u0645\u062A\u0627\u0628\u0639\u0629.
workload-action-done = \u0645\u0647\u0645\u0629 \u0627\u0644\u0639\u0645\u0644 { $id }: \u062A\u0645 \u0637\u0644\u0628 { $action } ({ $state }).
workloads-other-title = \u0645\u0647\u0627\u0645 \u0639\u0645\u0644 \u0623\u062E\u0631\u0649 \u062E\u0627\u0636\u0639\u0629 \u0644\u0644\u0625\u0634\u0631\u0627\u0641
workloads-other-desc = \u0645\u0647\u0627\u0645 \u0627\u0644\u0646\u0641\u0642 \u0648\u0627\u0644\u0637\u0644\u0628\u0627\u062A \u0648\u063A\u064A\u0631\u0647\u0627 \u0627\u0644\u062E\u0627\u0636\u0639\u0629 \u0644\u0644\u0625\u0634\u0631\u0627\u0641 \u0645\u0639 \u0639\u0646\u0627\u0635\u0631 \u062A\u062D\u0643\u0645 \u062F\u0648\u0631\u0629 \u0627\u0644\u062D\u064A\u0627\u0629.
transfer-start-title = \u0628\u062F\u0621 \u0646\u0642\u0644
transfer-start-desc = \u0623\u0631\u0633\u0644 \u0645\u0648\u0631\u062F\u0627\u064B \u0645\u0648\u062B\u0642\u0627\u064B \u0642\u0627\u0628\u0644\u0627\u064B \u0644\u0644\u0627\u0633\u062A\u0626\u0646\u0627\u0641 \u0625\u0644\u0649 \u0646\u0642\u0637\u0629 \u0646\u0647\u0627\u064A\u0629 \u0634\u0628\u0643\u064A\u0629 \u0644\u062C\u0647\u0629 \u0627\u062A\u0635\u0627\u0644 \u0648\u062A\u062A\u0628\u0639\u0647 \u0647\u0646\u0627.
transfer-destination-label = \u0646\u0642\u0637\u0629 \u0646\u0647\u0627\u064A\u0629 \u0627\u0644\u0634\u0628\u0643\u0629 \u0627\u0644\u0648\u062C\u0647\u0629
transfer-destination-placeholder = \u0645\u0639\u0631\u0651\u0641 \u0646\u0642\u0637\u0629 \u0646\u0647\u0627\u064A\u0629 \u0633\u062F\u0627\u0633\u064A \u0639\u0634\u0631\u064A \u0645\u0646 32 \u062D\u0631\u0641\u0627\u064B
transfer-payload-label = \u062D\u0645\u0648\u0644\u0629 \u0646\u0635\u064A\u0629
transfer-file-label = \u0623\u0648 \u0627\u062E\u062A\u0631 \u0645\u0644\u0641\u0627\u064B
transfer-start-button = \u0628\u062F\u0621 \u0627\u0644\u0646\u0642\u0644
transfer-start-required = \u0623\u062F\u062E\u0644 \u0646\u0642\u0637\u0629 \u0646\u0647\u0627\u064A\u0629 \u0648\u062C\u0647\u0629 \u0635\u0627\u0644\u062D\u0629 \u0645\u0646 32 \u062D\u0631\u0641\u0627\u064B \u0648\u062D\u0645\u0648\u0644\u0629 \u0623\u0648 \u0645\u0644\u0641\u0627\u064B.
transfer-started = \u0628\u062F\u0623 \u0627\u0644\u0646\u0642\u0644 { $id } \u0628\u062D\u062C\u0645 { $bytes } \u0628\u0627\u064A\u062A.
transfer-current-title = \u0639\u0645\u0644\u064A\u0627\u062A \u0646\u0642\u0644 \u0627\u0644\u0645\u0648\u0627\u0631\u062F \u0627\u0644\u0646\u0634\u0637\u0629
transfer-current-empty = \u0644\u0627 \u062A\u0648\u062C\u062F \u0639\u0645\u0644\u064A\u0627\u062A \u0646\u0642\u0644 \u0645\u0648\u0627\u0631\u062F \u0646\u0634\u0637\u0629.
site-host-title = \u0627\u0633\u062A\u0636\u0627\u0641\u0629 \u0645\u0648\u0642\u0639 \u0648\u0645\u0634\u0627\u0631\u0643\u062A\u0647
site-host-desc = \u0627\u0646\u0634\u0631 \u0648\u0627\u0635\u0641 \u0645\u0648\u0642\u0639 p2p:// \u0648\u0634\u0627\u0631\u0643\u0647 \u0639\u0628\u0631 \u0627\u0644\u0628\u0648\u0627\u0628\u0629 \u0627\u0644\u0645\u062D\u0644\u064A\u0629 \u0639\u0644\u0649 /p2p/<site>/.
site-host-target-label = \u0645\u0633\u0627\u0631 \u0627\u0644\u0645\u0648\u0642\u0639 \u0623\u0648 \u0627\u0633\u0645\u0647 \u0627\u0644\u0645\u0633\u062A\u0639\u0627\u0631
site-host-target-placeholder = \u0645\u062B\u0644 notes \u0623\u0648 /srv/site
site-host-label-label = \u062A\u0633\u0645\u064A\u0629 \u0627\u0644\u0639\u0631\u0636 (\u0627\u062E\u062A\u064A\u0627\u0631\u064A)
site-host-expiry-label = \u0627\u0646\u062A\u0647\u0627\u0621 \u0627\u0644\u0645\u0634\u0627\u0631\u0643\u0629 \u0628\u0627\u0644\u062B\u0648\u0627\u0646\u064A (0 = \u0623\u0628\u062F\u0627\u064B)
site-host-button = \u0627\u0633\u062A\u0636\u0627\u0641\u0629 \u0648\u0625\u0646\u0634\u0627\u0621 \u0631\u0627\u0628\u0637 \u0645\u0634\u0627\u0631\u0643\u0629
site-host-required = \u0623\u062F\u062E\u0644 \u0647\u062F\u0641 \u0627\u0644\u0645\u0648\u0642\u0639 \u0642\u0628\u0644 \u0627\u0644\u0627\u0633\u062A\u0636\u0627\u0641\u0629.
site-hosted = \u062A\u0645 \u0625\u0646\u0634\u0627\u0621 \u0631\u0627\u0628\u0637 \u0645\u0634\u0627\u0631\u0643\u0629 \u0627\u0644\u0645\u0648\u0642\u0639: p2p://share/{ $id }
site-links-title = \u0631\u0648\u0627\u0628\u0637 \u0627\u0644\u0645\u0648\u0627\u0642\u0639 \u0627\u0644\u0645\u0633\u062A\u0636\u0627\u0641\u0629
site-links-empty = \u0644\u0627 \u062A\u0648\u062C\u062F \u0631\u0648\u0627\u0628\u0637 \u0645\u0634\u0627\u0631\u0643\u0629 \u0645\u0648\u0627\u0642\u0639 \u0628\u0639\u062F.
site-gateway-link = \u0639\u0646\u0648\u0627\u0646 URL \u0644\u0644\u0628\u0648\u0627\u0628\u0629: { $url }
media-control-title = \u0639\u0646\u0627\u0635\u0631 \u062A\u062D\u0643\u0645 \u0627\u0644\u0648\u0633\u0627\u0626\u0637 \u0648\u0627\u0644\u0645\u0643\u0627\u0644\u0645\u0627\u062A
media-control-desc = \u0641\u0639\u0651\u0644 \u0627\u0644\u0636\u063A\u0637 \u0644\u0644\u062A\u062D\u062F\u062B \u0623\u0648 \u0627\u0644\u0641\u064A\u062F\u064A\u0648 \u0623\u062D\u0627\u062F\u064A \u0627\u0644\u0627\u062A\u062C\u0627\u0647 \u0648\u0637\u0628\u0651\u0642 \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0648\u0633\u0627\u0626\u0637.
media-ptt-label = \u062A\u0641\u0639\u064A\u0644 \u0635\u0648\u062A \u0627\u0644\u0636\u063A\u0637 \u0644\u0644\u062A\u062D\u062F\u062B
media-video-label = \u062A\u0641\u0639\u064A\u0644 \u0627\u0644\u0641\u064A\u062F\u064A\u0648 \u0627\u0644\u0645\u0628\u0627\u0634\u0631 \u0623\u062D\u0627\u062F\u064A \u0627\u0644\u0627\u062A\u062C\u0627\u0647
media-fps-label = \u0623\u0642\u0635\u0649 \u0625\u0637\u0627\u0631\u0627\u062A \u0641\u064A\u062F\u064A\u0648 \u0641\u064A \u0627\u0644\u062B\u0627\u0646\u064A\u0629
media-bitrate-label = \u0623\u0642\u0635\u0649 \u0645\u0639\u062F\u0644 \u0628\u062A \u0644\u0644\u0641\u064A\u062F\u064A\u0648 (bps)
media-stage-button = \u062A\u062C\u0647\u064A\u0632 \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0648\u0633\u0627\u0626\u0637 \u0644\u0644\u0645\u0631\u0627\u062C\u0639\u0629
media-settings-staged = \u062A\u0645 \u062A\u062C\u0647\u064A\u0632 \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0648\u0633\u0627\u0626\u0637\u061B \u0631\u0627\u062C\u0639 \u0627\u0644\u062A\u0643\u0648\u064A\u0646 \u0648\u0637\u0628\u0651\u0642\u0647 \u0641\u064A \u0627\u0644\u0634\u0628\u0643\u0629.
media-invalid = \u062A\u062D\u0642\u0642 \u0645\u0646 \u0642\u064A\u0645 \u0645\u0639\u062F\u0644 \u0627\u0644\u0625\u0637\u0627\u0631\u0627\u062A \u0648\u0645\u0639\u062F\u0644 \u0627\u0644\u0628\u062A.
chat-transport-title = \u062A\u0628\u0627\u062F\u0644 \u0627\u0644\u0646\u0642\u0644 \u0627\u0644\u064A\u062F\u0648\u064A
chat-transport-desc = \u0623\u0641\u0631\u063A \u0627\u0644\u0625\u0637\u0627\u0631\u0627\u062A \u0627\u0644\u0645\u0635\u0637\u0641\u0651\u0629 \u0623\u0648 \u0627\u0633\u062A\u0642\u0628\u0644 \u0625\u0637\u0627\u0631\u0627\u062A \u0627\u0644\u0646\u0642\u0644 \u0627\u0644\u0645\u0642\u062F\u0645\u0629 \u0639\u0646\u062F \u0639\u062F\u0645 \u062A\u0648\u0641\u0631 \u0627\u0644\u062A\u0628\u0627\u062F\u0644 \u0627\u0644\u062A\u0644\u0642\u0627\u0626\u064A.
chat-transport-max-label = \u0623\u0642\u0635\u0649 \u0639\u062F\u062F \u0625\u0637\u0627\u0631\u0627\u062A \u0644\u0644\u0625\u0641\u0631\u0627\u063A
chat-transport-transmit = \u0625\u0631\u0633\u0627\u0644 \u0627\u0644\u0625\u0637\u0627\u0631\u0627\u062A \u0627\u0644\u0645\u0635\u0637\u0641\u0651\u0629
chat-transport-transmitted = \u062A\u0645 \u0625\u0641\u0631\u0627\u063A { $frames } \u0625\u0637\u0627\u0631\u0627\u064B\u061B \u0628\u0642\u064A { $remaining }.
chat-transport-frames-label = JSON \u0625\u0637\u0627\u0631\u0627\u062A \u0648\u0627\u0631\u062F\u0629
chat-transport-frames-placeholder = [{"message_id":"msg-example-ar","source":"alpha","destination":"beta","envelope":"e3","bytes":[]}]
chat-transport-ingest = \u0627\u0633\u062A\u0642\u0628\u0627\u0644 \u0627\u0644\u0625\u0637\u0627\u0631\u0627\u062A
chat-transport-ingested = \u0645\u0642\u0628\u0648\u0644 { $accepted }\u060C \u0645\u0633\u062A\u0644\u0645 { $received }\u060C \u0645\u0639\u0627\u062F \u062A\u0648\u062C\u064A\u0647\u0647 { $relayed }\u060C \u0645\u0631\u0641\u0648\u0636 { $rejected }.
chat-transport-invalid = \u0623\u062F\u062E\u0644 \u0645\u0635\u0641\u0648\u0641\u0629 JSON \u0645\u0646 \u0625\u0637\u0627\u0631\u0627\u062A \u0627\u0644\u0631\u0633\u0627\u0626\u0644.
media-stage-help = \u0639\u0646\u0627\u0635\u0631 \u062A\u062D\u0643\u0645 \u0627\u0644\u0648\u0633\u0627\u0626\u0637 \u062A\u062C\u0647\u0632 \u0627\u0642\u062A\u0631\u0627\u062D \u062A\u0643\u0648\u064A\u0646\u061B \u0644\u0627 \u064A\u062A\u063A\u064A\u0631 \u0634\u064A\u0621 \u062D\u062A\u0649 \u062A\u0623\u0643\u064A\u062F \u0627\u0644\u062E\u0637\u0629 \u0648\u062A\u0637\u0628\u064A\u0642\u0647\u0627 \u0641\u064A \u0627\u0644\u0634\u0628\u0643\u0629.
workload-actions-help = \u062A\u062A\u0637\u0644\u0628 \u0625\u062C\u0631\u0627\u0621\u0627\u062A \u0627\u0644\u062A\u0634\u063A\u064A\u0644 \u0648\u0627\u0644\u0625\u064A\u0642\u0627\u0641 \u0648\u0625\u0639\u0627\u062F\u0629 \u0627\u0644\u062A\u0634\u063A\u064A\u0644 \u0645\u0631\u0628\u0639 \u0627\u0644\u062A\u0623\u0643\u064A\u062F \u0641\u064A \u0627\u0644\u0642\u0633\u0645 \u0648\u062A\u0633\u062A\u062F\u0639\u064A \u0645\u0634\u0631\u0641 \u0645\u0647\u0627\u0645 \u0627\u0644\u0639\u0645\u0644 \u0641\u064A \u0627\u0644\u062E\u0627\u062F\u0645.
transfer-start-help = \u062A\u064F\u0642\u0633\u0651\u0645 \u0639\u0645\u0644\u064A\u0627\u062A \u0646\u0642\u0644 \u0627\u0644\u0645\u0648\u0627\u0631\u062F \u0627\u0644\u0635\u0627\u062F\u0631\u0629 \u0648\u062A\u064F\u0633\u062A\u0623\u0646\u0641 \u0639\u0644\u0649 \u0627\u0644\u0631\u0648\u0627\u0628\u0637 \u0627\u0644\u0645\u0642\u064A\u0651\u062F\u0629 \u0648\u062A\u0638\u0647\u0631 \u0641\u064A \u062A\u0634\u062E\u064A\u0635\u0627\u062A \u0646\u0642\u0644 \u0627\u0644\u0645\u0648\u0627\u0631\u062F.
site-host-help = \u0631\u0648\u0627\u0628\u0637 \u0645\u0634\u0627\u0631\u0643\u0629 \u0627\u0644\u0645\u0648\u0627\u0642\u0639 \u0647\u064A \u0648\u0627\u0635\u0641\u0627\u062A p2p:// \u0645\u062D\u0644\u064A\u0629\u061B \u0642\u062F\u0651\u0645 \u0628\u064A\u0627\u0646\u0627\u062A \u0627\u0644\u0645\u0648\u0642\u0639 \u0639\u0628\u0631 \u0627\u0644\u0628\u0648\u0627\u0628\u0629 \u0627\u0644\u0645\u062D\u0644\u064A\u0629 \u0648\u062A\u062D\u0643\u0645 \u0641\u064A \u0645\u0647\u0645\u0629 \u0627\u0644\u0645\u0648\u0642\u0639 \u0647\u0646\u0627.
github-link-help = \u064A\u0641\u062A\u062D \u0631\u0627\u0628\u0637 \u0645\u0633\u062A\u0648\u062F\u0639 GitHub \u0634\u0641\u0631\u0629 \u0627\u0644\u0645\u0634\u0631\u0648\u0639 \u0648\u0627\u0644\u0645\u0634\u0643\u0644\u0627\u062A \u0648\u0627\u0644\u0646\u0642\u0627\u0634\u0627\u062A \u0648\u0627\u0644\u0625\u0635\u062F\u0627\u0631\u0627\u062A \u0641\u064A \u0627\u0644\u0645\u062A\u0635\u0641\u062D.
network-apply-card = \u062A\u0637\u0628\u064A\u0642 \u0627\u0644\u062A\u0643\u0648\u064A\u0646
media-settings-applied = \u062A\u0645 \u062A\u0637\u0628\u064A\u0642 \u0625\u0639\u062F\u0627\u062F\u0627\u062A \u0627\u0644\u0648\u0633\u0627\u0626\u0637.

owner-access-title = \u0645\u0648\u0627\u0641\u0642\u0629 \u0627\u0644\u0645\u0627\u0644\u0643 \u0648\u0627\u0644\u062E\u062F\u0645\u0627\u062A
owner-access-intro = \u064A\u0637\u0628\u0642 \u0645\u0648\u0627\u0641\u0642\u0627\u062A \u0627\u0644\u0627\u0642\u062A\u0631\u0627\u0646 \u0648\u0627\u0644\u0625\u0644\u063A\u0627\u0621\u0627\u062A \u0648\u062A\u0633\u062C\u064A\u0644 \u0645\u0641\u0627\u062A\u064A\u062D \u0627\u0644\u062E\u062F\u0645\u0629 \u0648\u0627\u0644\u062F\u0639\u0648\u0627\u062A \u0627\u0644\u0628\u0639\u064A\u062F\u0629 \u0627\u0644\u0645\u0648\u0642\u0639\u0629 \u0645\u0646 \u0627\u0644\u0645\u0627\u0644\u0643. \u064A\u0628\u0642\u0649 \u0627\u0644\u0645\u0641\u062A\u0627\u062D \u0627\u0644\u062E\u0627\u0635 \u0641\u064A \u0645\u062E\u0632\u0646 \u0627\u0644\u0645\u0641\u0627\u062A\u064A\u062D \u0627\u0644\u0645\u062D\u0645\u064A \u0648\u0644\u0627 \u064A\u064F\u0641\u062A\u062D \u0625\u0644\u0627 \u0628\u0639\u0628\u0627\u0631\u0629 \u0627\u0644\u0645\u0631\u0648\u0631 \u0627\u0644\u0645\u062F\u062E\u0644\u0629.
owner-access-passphrase = \u0639\u0628\u0627\u0631\u0629 \u0645\u0631\u0648\u0631 \u0645\u0641\u062A\u0627\u062D \u0627\u0644\u0645\u0627\u0644\u0643
owner-access-grant = \u0627\u0644\u062A\u0641\u0648\u064A\u0636 (\u0627\u0644\u0642\u062F\u0631\u0629:\u0627\u0644\u0646\u0648\u0639[:\u0627\u0644\u0645\u0648\u0631\u062F])
owner-access-days = \u0645\u062F\u0629 \u0627\u0644\u062A\u0641\u0648\u064A\u0636 \u0628\u0627\u0644\u0623\u064A\u0627\u0645
owner-access-revoke-id = \u0645\u0639\u0631\u0651\u0641 \u0627\u0644\u062A\u0641\u0648\u064A\u0636 \u0627\u0644\u0645\u0637\u0644\u0648\u0628 \u0625\u0644\u063A\u0627\u0624\u0647
owner-access-mailbox = \u0635\u0646\u062F\u0648\u0642 \u0627\u0644\u062E\u062F\u0645\u0629
owner-access-endpoint = \u0639\u0646\u0648\u0627\u0646 \u0627\u0644\u0627\u0633\u062A\u0645\u0627\u0639 \u0627\u0644\u0628\u0639\u064A\u062F \u0623\u0648 \u0646\u0642\u0637\u0629 \u062F\u0639\u0648\u0629
owner-access-refresh = \u062A\u062D\u062F\u064A\u062B \u0627\u0644\u062D\u0627\u0644\u0629
owner-access-pending = \u0637\u0644\u0628\u0627\u062A \u0627\u0644\u0627\u0642\u062A\u0631\u0627\u0646 \u0627\u0644\u0645\u0639\u0644\u0642\u0629
owner-access-pending-loaded = \u062A\u0645 \u062A\u062D\u062F\u064A\u062B \u0627\u0644\u0637\u0644\u0628\u0627\u062A \u0627\u0644\u0645\u0639\u0644\u0642\u0629
owner-access-approve = \u0627\u0644\u0645\u0648\u0627\u0641\u0642\u0629 \u0639\u0644\u0649 \u0627\u0644\u0627\u0642\u062A\u0631\u0627\u0646
owner-access-deny = \u0631\u0641\u0636
owner-access-services = \u0639\u0631\u0636 \u0645\u0641\u0627\u062A\u064A\u062D \u0627\u0644\u062E\u062F\u0645\u0629
owner-access-remote-status = \u062D\u0627\u0644\u0629 \u0627\u0644\u0645\u0633\u062A\u0645\u0639 \u0627\u0644\u0628\u0639\u064A\u062F
owner-access-revoke = \u0625\u0644\u063A\u0627\u0621 \u0627\u0644\u062A\u0641\u0648\u064A\u0636
owner-access-enroll-service = \u062A\u0633\u062C\u064A\u0644 \u0645\u0641\u062A\u0627\u062D \u062E\u062F\u0645\u0629
owner-access-invite = \u0625\u0646\u0634\u0627\u0621 \u062F\u0639\u0648\u0629 \u0628\u0639\u064A\u062F\u0629
owner-access-enable-remote = \u062A\u0645\u0643\u064A\u0646 \u0627\u0644\u0645\u0633\u062A\u0645\u0639 \u0627\u0644\u0628\u0639\u064A\u062F
owner-access-disable-remote = \u062A\u0639\u0637\u064A\u0644 \u0627\u0644\u0645\u0633\u062A\u0645\u0639 \u0627\u0644\u0628\u0639\u064A\u062F
`,es:`# Machine-generated translation; pending human review.
# quantlinks control plane UI catalog (es)
app-title = Quantlinks
skip-content = Saltar al contenido principal
nav-label = Navegaci\xF3n principal
nav-overview = Resumen
nav-connect = Conexi\xF3n
nav-peers-requests = Contactos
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
notice-dismiss = Descartar mensaje
help-link-aria = Abrir ayuda para { $control }
loading = Cargando\u2026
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
overview-intro = Comprueba si est\xE1s conectado, a\xF1ade contactos y revisa el nodo de un vistazo.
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
peers-title = Contactos
peers-intro = A\xF1ade personas con un enlace de emparejamiento o un c\xF3digo QR. Las solicitudes de permiso de la aplicaci\xF3n aparecen abajo cuando otro nodo pide acceso.
peers-summary-card = Resumen de pares
requests-title = Bandeja de delegaciones pendientes
requests-intro = Revisa el efecto, la cadena de procedencia y el alcance antes de conceder autoridad. Revisar una solicitud nunca revela un token sin procesar.
requests-empty = No hay solicitudes de permiso de la aplicaci\xF3n.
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
network-kill-switch-on = Kill switch activado.
network-kill-switch-off = Kill switch desactivado.
network-emergency-card = Parada de emergencia
network-emergency-stop = Parada de emergencia
network-emergency-confirm = Confirmo que la parada de emergencia puede desmontar t\xFAneles y restaurar la red del host.
network-emergency-complete = Parada de emergencia completada.
network-emergency-incomplete = La parada de emergencia termin\xF3 con pasos incompletos.
network-plan-card = Planificar y aplicar configuraci\xF3n
network-plan-diff = Parche TOML de configuraci\xF3n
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
messages-sent = Mensaje en cola. Se enviar\xE1 cuando est\xE9s conectado.
messages-empty = A\xFAn no hay mensajes. A\xF1ade un contacto y env\xEDa el primero.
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
setup-step-role = Terminar la configuraci\xF3n guiada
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
people-link-unavailable = Tu enlace de emparejamiento a\xFAn no est\xE1 listo. Espera a que el nodo termine de arrancar y luego copia el enlace o escanea el c\xF3digo QR.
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
contact-profile-label = Perfil de contacto de { $name }
contact-profile-title = Perfil
contact-profile-peer-label = Identificador del par
contact-services-title = Servicios firmados
contact-services-empty = A\xFAn no se han anunciado descriptores de servicio firmados.
contact-services-refresh = Actualizar servicios
contact-services-refresh-action = Actualizar servicios de { $name }
contact-services-refreshed = Descriptores de servicio actualizados para { $name }.
contact-services-none = No se encontraron descriptores de servicio firmados para { $name }.
contact-service-signed = Firma verificada \xB7 sec. { $sequence }
contact-service-expires = Caduca el { $date }
contact-service-verified = Verificado
service-kind-chat = Charla
service-kind-file-transfer = Transferencia de archivos
service-kind-site = Sitio
service-kind-media = Medios
service-kind-vpn = Red privada
service-kind-plugin = Complemento
service-kind-gateway = Puerta de enlace
service-kind-other = Servicio
safety-calculating = Calculando n\xFAmero de seguridad\u2026
safety-unavailable = N\xFAmero de seguridad no disponible en este contexto.
safety-local-missing = A\xF1ade un identificador local antes de comparar.
safety-number-label = N\xFAmero de seguridad
safety-your-number-label = Tu n\xFAmero de seguridad
safety-your-number-explainer = Comparte este n\xFAmero por un canal separado para que un contacto pueda compararlo con el n\xFAmero de seguridad que muestra su ficha de contacto para ti. Se deriva de tu identificador de extremo de malla y es solo una ayuda local de verificaci\xF3n.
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

nav-setup = Configuraci\xF3n
setup-wizard-title = Configuraci\xF3n guiada
setup-wizard-intro = Crea la identidad de tu nodo, elige valores predeterminados inteligentes y con\xE9ctate en unos pocos pasos. Nada se aplica hasta revisar el plan.
setup-progress-step = Paso { $step } de { $total }
setup-step-identity = Identidad del nodo
setup-step-storage = Almacenamiento y red
setup-step-vpn = VPN y protecci\xF3n
setup-step-review = Revisar y conectar
setup-step-done = Ya est\xE1 listo
setup-identity-intro = Tu daemon crea y custodia autom\xE1ticamente su identidad postcu\xE1ntica en el almac\xE9n de claves del sistema o en su respaldo protegido. Este asistente solo elige un nombre visible; las claves privadas nunca entran en la interfaz ni en los archivos de configuraci\xF3n.
setup-identity-pending = Esperando la identidad local del demonio
setup-key-status = Estado del cifrado
setup-key-ready = Suite poscu\xE1ntica activa
setup-key-pending = Verificando la suite
setup-display-name = Nombre visible
setup-display-name-hint = Se muestra a los contactos con quienes compartes tu enlace de emparejamiento.
setup-node-key-handle = Referencia de clave del nodo
setup-user-key-handle = Referencia de identidad de usuario
setup-key-handle-hint = Una referencia del almac\xE9n de claves como keystore:node-identity. Las claves sin procesar se rechazan.
setup-generate-keys = Generar referencias de clave nuevas
setup-keys-generated = Se generaron referencias de clave nuevas. Se aplicar\xE1n al confirmar el plan.
setup-key-custody-note = Estas referencias del almac\xE9n de claves las resuelve el daemon. La interfaz nunca recibe material de claves.
setup-next = Siguiente
setup-back = Atr\xE1s
setup-storage-intro = Elige d\xF3nde se guardan los mensajes de almacenamiento y reenv\xEDo. El directorio de estado sigue bajo control del demonio.
setup-storage-location = Ruta de almacenamiento
setup-storage-hint = Un directorio escribible para mensajes en cola y metadatos de archivos.
setup-state-dir = Directorio de estado del nodo
setup-state-dir-unknown = No informado por el diagn\xF3stico
setup-smart-defaults = Valores predeterminados inteligentes
setup-smart-defaults-value = Transferencia de fibra de 10 Gbps, NAT autom\xE1tico y descubrimiento de pares activado
setup-preset-hint = Transferencia r\xE1pida est\xE1 optimizada para fibra de 10 Gbps con QUIC multipruta directo.
setup-nat = NAT autom\xE1tico
setup-nat-hint = Las rutas asistidas por retransmisor ayudan a pares tras un router sin abrir puertos.
setup-discovery = Descubrimiento de pares
setup-discovery-hint = Encuentra pares accesibles mediante el servicio de descubrimiento superpuesto en enlaces de banda ancha.
setup-vpn-intro = Activa el t\xFAnel superpuesto para enrutar el tr\xE1fico de forma privada. El t\xFAnel dividido mantiene directo el tr\xE1fico local; el t\xFAnel completo env\xEDa todo por la red superpuesta.
setup-routing-hint = El t\xFAnel dividido solo enruta rangos seleccionados; el t\xFAnel completo env\xEDa todo el tr\xE1fico cuando la VPN est\xE1 activa.
setup-review-intro = Revisa la configuraci\xF3n generada y su diff tipado. Aplicar usa la generaci\xF3n esperada y requiere confirmaci\xF3n expl\xEDcita.
setup-review-summary = Resumen de configuraci\xF3n
setup-review-toml = Parche de configuraci\xF3n generado
setup-plan = Planificar configuraci\xF3n
setup-plan-ready = Plan de configuraci\xF3n listo para revisar.
setup-confirm = Revis\xE9 el plan de configuraci\xF3n y quiero aplicarlo.
setup-apply = Aplicar y conectar
setup-applied = Configuraci\xF3n aplicada en la generaci\xF3n { $generation }. Tu nodo est\xE1 listo.
setup-done-intro = Tu identidad, almacenamiento, red y preferencias de VPN est\xE1n guardados. Comparte tu enlace de emparejamiento o abre el chat para enviar tu primer mensaje y archivo.
setup-invite-title = Comparte tu enlace de emparejamiento
setup-invite-intro = Un clic copia un enlace de contacto p2p://; el c\xF3digo QR permite que otro dispositivo te a\xF1ada sin escribir claves ni extremos.
setup-invite-link = Tu enlace de emparejamiento
setup-invite-qr-alt = C\xF3digo QR con tu enlace de emparejamiento p2p
setup-invite-qr-unavailable = Este enlace de emparejamiento es demasiado largo para el c\xF3digo QR integrado. Copia el enlace.
setup-copy-failed = El portapapeles no est\xE1 disponible. Selecciona el enlace y c\xF3pialo manualmente.
setup-open-chat = Abrir chat
setup-open-dashboard = Abrir panel
setup-restart = Ejecutar configuraci\xF3n de nuevo
setup-restarted = Borrador de configuraci\xF3n restablecido a los valores predeterminados.
setup-open-wizard = Iniciar configuraci\xF3n guiada
setup-validation-name = Introduce un nombre visible de 1 a 64 caracteres imprimibles.
setup-validation-node-key = La referencia de clave del nodo debe ser como keystore:node-identity.
setup-validation-user-key = La referencia de identidad de usuario debe ser como keystore:user-identity.
setup-validation-storage = Introduce una ruta de almacenamiento imprimible sin caracteres de control.
contact-link-qr-alt = C\xF3digo QR con tu enlace de contacto p2p
contact-link-qr-unavailable = Este enlace de contacto es demasiado largo para un c\xF3digo QR; copia el enlace.
dashboard-title = Panel de conexi\xF3n
dashboard-intro = Estado de conexi\xF3n en vivo, n\xFAmero de pares, latencia, rendimiento y salud del cifrado desde la API de gesti\xF3n local.
dashboard-connection = Conexi\xF3n
dashboard-peers = Pares activos
dashboard-peers-detail = Pares con sesiones activas
dashboard-latency = Latencia
dashboard-idle = Inactivo
dashboard-no-paths = A\xFAn no hay rutas activas medidas
dashboard-best-rtt = Mejor { $value }
dashboard-throughput = Rendimiento en vivo
dashboard-throughput-estimated = Estimado desde la transferencia activa
dashboard-throughput-live = Muestreado de m\xE9tricas de ruta
dashboard-encryption = Salud del cifrado
dashboard-healthy = Saludable
dashboard-attention = Requiere atenci\xF3n
dashboard-suite-detail = Suite { $suite } \xB7 estado { $state }
dashboard-tunnel = T\xFAnel VPN
dashboard-tunnel-none = Sin t\xFAneles abiertos
dashboard-tunnel-value = { $attached } de { $total } conectados
dashboard-kill-switch-on = Interruptor de seguridad activado
dashboard-kill-switch-off = Interruptor de seguridad desactivado
dashboard-tunnel-healthy = T\xFAnel conectado
dashboard-tunnel-idle = T\xFAnel en espera
dashboard-post-quantum = Cifrado poscu\xE1ntico
dashboard-vpn-on = VPN activada
dashboard-vpn-off = VPN desactivada
dashboard-vpn-title = Controles de VPN y superposici\xF3n
dashboard-vpn-intro = Activa el t\xFAnel superpuesto y elige c\xF3mo se enruta el tr\xE1fico. Los cambios se planifican y requieren confirmaci\xF3n antes de aplicarse.
dashboard-vpn-enable = VPN superpuesta activada
dashboard-vpn-enable-hint = Enruta el tr\xE1fico compatible a trav\xE9s de la superposici\xF3n cifrada de pares.
dashboard-vpn-routing-mode = Modo de enrutamiento
dashboard-vpn-split = T\xFAnel dividido
dashboard-vpn-full = T\xFAnel completo
dashboard-vpn-exit-node = Nodo de salida
dashboard-vpn-exit-auto = Autom\xE1tico (mejor ruta)
dashboard-vpn-exit-note = Elige un contacto con un extremo de malla conocido como nodo de salida de la VPN, o deja Autom\xE1tico para que el daemon elija.
dashboard-vpn-dns-mode = Modo DNS
dashboard-vpn-dns-disabled = DNS del t\xFAnel desactivado
dashboard-vpn-dns-local = DNS local dividido
dashboard-vpn-dns-remote = DNS remoto del t\xFAnel
dashboard-vpn-dns-disabled-note = El DNS del t\xFAnel est\xE1 desactivado, por lo que las consultas DNS pueden omitir la VPN. Elige DNS local o remoto del t\xFAnel.
dashboard-vpn-kill-switch = Interruptor de seguridad / bloqueo de cortafuegos
dashboard-vpn-firewall-note = Bloquea el tr\xE1fico fuera del t\xFAnel mientras est\xE1 ca\xEDdo.
dashboard-vpn-routes = Rutas permitidas
dashboard-vpn-routes-placeholder = CIDR separados por comas, p. ej. 10.0.0.0/8
dashboard-vpn-routes-note = Solo prefijos de superposici\xF3n o t\xFAnel dividido. No se permiten rutas predeterminadas como 0.0.0.0/0 o ::/0; usa el t\xFAnel completo.
dashboard-vpn-routes-default-route = La ruta predeterminada { $route } no est\xE1 permitida en las rutas permitidas. Usa el t\xFAnel completo.
dashboard-vpn-plan = Planificar cambios de VPN
dashboard-planning = Planificando\u2026
dashboard-applying = Aplicando\u2026
dashboard-vpn-apply = Aplicar ajustes de VPN
dashboard-vpn-applied = Ajustes de VPN aplicados en la generaci\xF3n { $generation }.
dashboard-plan-summary = Generaci\xF3n { $from } \u2192 { $to }
dashboard-plan-empty = No se realizar\xEDan cambios de configuraci\xF3n.
dashboard-plan-tunnels = T\xFAneles cerrados: { $tunnels }.
dashboard-plan-ready = Plan de VPN listo para revisar.
dashboard-open-network = Abrir ajustes de red completos
dashboard-diagnostics-title = Diagn\xF3stico de red
dashboard-diagnostics-unavailable = El diagn\xF3stico a\xFAn no est\xE1 disponible. Actualiza el estado del nodo.
dashboard-port-status = Puerto de escucha
dashboard-port-listening = Escuchando en { $address }
dashboard-port-unbound = No hay transporte UDP enlazado
dashboard-udp-peers = { $count } pares UDP
dashboard-nat-status = NAT
dashboard-nat-direct = Funciona directamente con { $count } rutas activas
dashboard-nat-relay = Usa rutas de retransmisi\xF3n para { $count } pares
dashboard-nat-waiting = Esperando a que se conecte un par
dashboard-reachability = Alcance de pares
dashboard-reachability-no-contacts = A\xFAn no hay contactos. Copia tu enlace de emparejamiento o a\xF1ade un contacto para empezar.
dashboard-reachability-peers = { $peers } pares accesibles por { $paths } rutas
dashboard-reachability-empty = No hay pares accesibles ahora
dashboard-open-diagnostics = Abrir diagn\xF3stico
dashboard-open-setup = Abrir asistente de configuraci\xF3n
chat-presence-online = { $count } pares en l\xEDnea
chat-presence-offline = Ning\xFAn par en l\xEDnea
chat-typing-self = Redactando un mensaje para { $destination }\u2026
chat-your-peer = tu par
chat-search-label = Buscar en el historial
chat-search-placeholder = Buscar mensajes, contactos o enlaces
chat-search-clear = Borrar b\xFAsqueda
chat-search-empty = Ning\xFAn mensaje coincide con la b\xFAsqueda.
chat-conversations = Conversaciones
chat-conversations-all = Todas las conversaciones
chat-open-conversation = Abrir conversaci\xF3n con { $name }
chat-log-label = Historial de mensajes
chat-you = T\xFA
chat-message-label = Mensaje de { $sender }
chat-reply = Responder
chat-reply-aria = Responder a { $sender }
chat-reply-cancel = Cancelar respuesta
chat-replying-to = Respondiendo a: { $text }
chat-message-fallback = mensaje anterior
chat-status-queued = En cola
chat-status-sent = Enviado
chat-status-delivered = Entregado
chat-status-read = Le\xEDdo
chat-status-received = Recibido
chat-status-failed = Fallido
chat-composer-title = Nuevo mensaje
chat-file-pick = Adjuntar archivos
chat-dropzone = Arrastra archivos aqu\xED o pulsa Enter para elegirlos
chat-attachment-limit = Puedes adjuntar hasta 8 archivos a la vez.
chat-file-too-large = Este archivo supera el l\xEDmite de { $max } para adjuntos.
chat-uploading = Subiendo { $progress } %
chat-upload-progress = Progreso de subida de { $name }
chat-upload-failed = Error al compartir el archivo. Revisa la conexi\xF3n con el demonio e int\xE9ntalo de nuevo.
chat-share-failed = El demonio no devolvi\xF3 un enlace para compartir.
chat-file-shared = { $name } est\xE1 listo para compartir.
chat-attachment-remove = Quitar { $name }
chat-attachment-remove-label = Quitar
chat-copy-link = Copiar enlace para compartir { $name }
chat-shared-files-title = Archivos compartidos
chat-image-alt = Vista previa de { $name }
chat-unnamed-file = Archivo sin nombre
error-daemon-unreachable = No se puede contactar con el demonio local de quantlinks. Inicia netd para este directorio de estado y reintenta.
error-session-rejected = Se rechaz\xF3 la sesi\xF3n local. Vuelve a abrir el enlace de inicio o reinicia netd para obtener una sesi\xF3n nueva.
error-api-mismatch = El demonio no ofrece esta acci\xF3n. Actualiza la app y el demonio a versiones compatibles.
error-timeout = La solicitud agot\xF3 el tiempo. Comprueba que el demonio responde e int\xE9ntalo de nuevo.
error-bad-response = El demonio devolvi\xF3 una respuesta ilegible. Ejecuta el diagn\xF3stico para comprobar la versi\xF3n del servicio.
error-permission = Permiso denegado. Comprueba la propiedad del directorio de estado y el acceso al almac\xE9n de claves.
error-generic = Algo sali\xF3 mal al comunicarse con el demonio. Abre diagn\xF3stico para una comprobaci\xF3n y los registros recientes.
chat-status-transmitted = Transmitido
chat-status-relay-queued = En cola de relay
chat-status-expired = Caducado
deep-link-contact-loaded = Enlace de emparejamiento cargado. Revisa el nombre y a\xF1ade el contacto.
deep-link-invalid-contact = Este enlace de emparejamiento no es v\xE1lido o est\xE1 mal formado.
deep-link-share-loaded = Enlace para compartir cargado para { $id }.
validation-contact-endpoint = El extremo del enlace de emparejamiento debe ser un identificador de malla hexadecimal en min\xFAsculas de 32 caracteres.
chat-file-endpoint-missing = Este contacto a\xFAn no tiene un extremo de malla. A\xF1\xE1delo desde un enlace de emparejamiento reciente o un c\xF3digo QR que incluya el extremo y luego env\xEDa el archivo.
chat-transfer-progress = Transfiriendo { $progress } %
chat-file-ready = Listo para enviar
chat-file-link-label = Archivo compartido { $name }
chat-file-preview-loading = Cargando vista previa del archivo\u2026
chat-file-preview-failed = No se pudo cargar el archivo desde este nodo.
chat-file-preview-retry = Reintentar
chat-file-preview-unavailable = No hay vista previa integrada para este tipo de archivo. Desc\xE1rgalo en su lugar.
chat-file-download = Descargar { $name }
setup-step-network = Red y protecci\xF3n
setup-network-mode = Modo de red
setup-network-mode-internet = En l\xEDnea \u2014 NAT traversal y descubrimiento de pares
setup-network-mode-lan = Solo LAN \u2014 malla local, sin descubrimiento p\xFAblico
setup-network-mode-constrained = Restringido \u2014 valores de campo/radio
setup-network-mode-hint = Elija un perfil inicial. El preajuste, NAT traversal y el descubrimiento cambian juntos y siguen siendo editables.
setup-review-toml-hint = El parche exacto de configuraci\xF3n est\xE1 disponible para revisi\xF3n. Nada cambia hasta planificar y confirmar.
dashboard-throughput-sampled = Muestreado de contadores de bytes del daemon
dashboard-throughput-measuring = Midiendo\u2026
dashboard-throughput-measuring-detail = Esperando una segunda muestra del contador
dashboard-throughput-unavailable = Rendimiento no disponible
dashboard-vpn-applied-state = Aplicado
dashboard-vpn-unknown = Desconocido
dashboard-vpn-pending-state = Cambios pendientes: aplica para guardarlos.
dashboard-vpn-clean-state = No hay cambios VPN pendientes.
dashboard-port-hint = El transporte UDP de mensajer\xEDa est\xE1 enlazado y listo para tramas de pares.
dashboard-port-unbound-hint = Enlace un transporte UDP de mensajer\xEDa en Ajustes o revise la configuraci\xF3n del transporte.
dashboard-nat-hint = Si los pares no pueden conectarse directamente, revise NAT traversal y descubrimiento de pares en Configuraci\xF3n.
dashboard-reachability-hint = Comparte un enlace de emparejamiento o a\xF1ade un contacto en Contactos para alcanzar un par.
chat-contact-online = En l\xEDnea
chat-contact-offline = Desconectado
chat-contact-unknown = Presencia desconocida
chat-transfer-complete = Transferencia completa
pairing-accept-title = Enlace de emparejamiento listo
pairing-accept-intro = Revise esta pista de identidad antes de a\xF1adirla. Los enlaces de emparejamiento son pistas no verificadas y no otorgan capacidades.
pairing-claimed-name = Nombre declarado
pairing-peer = Identificador de par
pairing-endpoint = Extremo de malla
pairing-endpoint-present = Incluido
pairing-endpoint-missing = No incluido \u2014 solicite un enlace nuevo antes de compartir archivos
pairing-accept-button = A\xF1adir contacto
pairing-dismiss = Descartar
pairing-dismissed = Enlace de emparejamiento descartado.

nav-more = M\xE1s
setup-advanced = Avanzado
setup-network-simple-intro = Elige c\xF3mo debe conectarse este nodo. El almacenamiento, los preajustes, NAT y los detalles de VPN quedan en Avanzado.
overview-technical-details = Detalles t\xE9cnicos
network-plan-technical = Impacto t\xE9cnico
connection-direct-help = Hay una ruta directa hacia un par.
connection-relay-help = El tr\xE1fico usa un rel\xE9 porque no hay una ruta directa.
connection-degraded-help = El nodo es alcanzable, pero algunas rutas o comprobaciones necesitan atenci\xF3n.
connection-blocked-help = El nodo no puede alcanzar pares. Abre Diagn\xF3sticos o comprueba que la aplicaci\xF3n est\xE9 en ejecuci\xF3n.

nav-messages = Mensajes
messages-title = Mensajes
messages-description = Lee y env\xEDa mensajes cifrados, archivos y acuses con cada contacto.
chat-unread-count = { $count } sin leer
chat-no-preview = A\xFAn no hay mensajes
chat-byte-count = { $used } / { $max } bytes
chat-enter-hint = Intro env\xEDa. May\xFAs+Intro a\xF1ade una l\xEDnea nueva.
chat-advanced = Avanzado
chat-details = Detalles de la conversaci\xF3n
chat-details-all = Selecciona una conversaci\xF3n para ver el par, la ruta y la malla.
chat-peer-name = Par
chat-peer-id = Identificador del par
chat-peer-verified = Contacto verificado
chat-peer-unverified = Par no verificado o desconocido
chat-contact-presence = Presencia
chat-path-rtt = RTT de la ruta activa { $value } ms
chat-path-none = A\xFAn no hay RTT de ruta activa
chat-mesh-hops = Ruta de malla { $hops } saltos v\xEDa { $next }
chat-mesh-none = A\xFAn no hay ruta de malla registrada
chat-open-contact = Abrir contacto
chat-queue-depth = Cola { $count }
chat-airtime = Tiempo de aire { $value }\u2030
chat-duty-cycle-ok = Ciclo de trabajo correcto
chat-duty-cycle-blocked = Ciclo de trabajo superado
chat-radio-status = Radio
chat-settings-link = Abrir ajustes de radio y mensajer\xEDa
diagnostics-radio-attached = Radio conectada
diagnostics-radio-tx = Tramas TX de radio
diagnostics-radio-rx = Tramas RX de radio
diagnostics-radio-tx-errors = Errores TX de radio
diagnostics-radio-rx-dropped = RX de radio descartados
messages-too-long = Este mensaje supera el l\xEDmite de 64 KiB.

shutdown-button = Apagar y salir
shutdown-button-aria = Apagar todas las aplicaciones de Quantlinks y cerrar esta pesta\xF1a
shutdown-button-hint = Detiene todas las aplicaciones de Quantlinks en ejecuci\xF3n, restaura el estado de red del host y cierra esta pesta\xF1a cuando finalice el apagado.
shutdown-progress = Apagando todas las aplicaciones de Quantlinks\u2026
shutdown-incomplete = No se pudieron detener todas las aplicaciones de Quantlinks.
shutdown-timeout = Se agot\xF3 el tiempo de espera para detener las aplicaciones de Quantlinks.
shutdown-complete = Todas las aplicaciones de Quantlinks est\xE1n apagadas.
shutdown-complete-hint = Ya puede cerrar esta pesta\xF1a.
shutdown-complete-title = Quantlinks apagado
diagnostics-telemetry-fields-required = Introduce al menos un campo p\xFAblico cuando la publicaci\xF3n p\xFAblica est\xE1 activada.

connection-state-explain = Por qu\xE9 este estado
connection-state-source = Se deriva de los pares activos, las rutas activas, el cumplimiento del ciclo de trabajo y los ajustes de t\xFAnel. Cambie el enrutamiento en Conectar o Red.
dashboard-port-bind-default = Usar transporte UDP predeterminado
dashboard-port-bind-staged = Transporte UDP predeterminado preparado; rev\xEDselo y apl\xEDquelo en Red (los cambios de transporte requieren reiniciar netd).
privacy-open-settings = Revisar en Ajustes
resolver-card = Resolvedor y DNS
resolver-intro = Configure el modo DNS del t\xFAnel, el stub DNS local y el resolvedor ascendente.
resolver-vpn-dns-mode = Modo DNS del t\xFAnel
resolver-stub-enabled = Habilitar stub DNS local
resolver-stub-listen = Direcci\xF3n de escucha del stub
resolver-upstream = Resolvedor ascendente
diagnostics-confirm-repair-required = Marque "Confirmo que la reparaci\xF3n del doctor puede modificar el estado de red del host" antes de reparar.
diagnostics-doctor-repaired = Reparaci\xF3n de red completada.
nav-workloads = Cargas de trabajo
nav-policy-resilience = Pol\xEDtica y resiliencia
section-status-desc = Estado actual informado por el demonio.
section-controls-desc = Controles principales para esta tarea.
section-config-desc = Valores de configuraci\xF3n efectivos y su procedencia.
section-sharing-desc = Herramientas opcionales de uso compartido y sincronizaci\xF3n, plegadas hasta que las necesites.
section-advanced-desc = Opciones avanzadas y poco frecuentes, plegadas hasta que se abran.
section-advanced-danger-title = Acciones avanzadas y destructivas
section-danger-desc = Los cambios aqu\xED pueden interrumpir la conectividad o revertir el estado de red del host. Rev\xEDsalos con cuidado.
section-workloads-desc = Cargas supervisadas de transferencia, sitio, medios y complementos con estado y contabilidad.
relay-section-title = Enrutamiento, retransmisi\xF3n y VPN
relay-section-desc = Entiende por qu\xE9 se usan rutas de retransmisi\xF3n y cambia el enrutamiento o los perfiles guardados.
relay-explanation = El modo de retransmisi\xF3n reenv\xEDa tr\xE1fico cifrado a trav\xE9s de otro par alcanzable cuando no hay una ruta directa. Permite rutas de retransmisi\xF3n en los ajustes de enrutamiento si quieres que este nodo retransmita para otros; elige el preajuste An\xF3nimo o activa garlic para enrutamiento privado. Los pares activos sin ruta directa muestran Retransmisi\xF3n hasta que aparece una ruta directa.
relay-open-settings = Abrir ajustes de retransmisi\xF3n
relay-controls-title = Controles de enrutamiento de retransmisi\xF3n
relay-controls-desc = Prepara los cambios de retransmisi\xF3n y perfil de enrutamiento y luego planif\xEDcalos y apl\xEDcalos con el resto de la configuraci\xF3n.
relay-profile-label = Perfil de enrutamiento predeterminado
relay-profile-hint = El multipath directo prefiere rutas directas; la malla compacta usa retransmisi\xF3n; garlic mixnet a\xF1ade saltos privados; la parcela restringida sirve enlaces E0.
relay-allow-label = Permitir rutas de retransmisi\xF3n
relay-allow-hint = Permite que el tr\xE1fico use pares de retransmisi\xF3n cuando no hay ruta directa y que este nodo reenv\xEDe tr\xE1fico de retransmisi\xF3n.
relay-garlic-label = Permitir garlic mixnet
relay-garlic-hint = Habilita rutas garlic privadas. Requiere permitir rutas de retransmisi\xF3n.
relay-staged = Enrutamiento de retransmisi\xF3n preparado. Planifica y aplica la configuraci\xF3n para activarlo.
relay-current-state = Conexi\xF3n actual: { $state }
relay-state-reason = Motivo: { $reason }
connection-reason-direct = hay una ruta directa entre pares o un t\xFAnel activo disponible.
connection-reason-relay = no hay una ruta directa disponible, as\xED que el tr\xE1fico usa retransmisi\xF3n o un t\xFAnel activo.
connection-reason-degraded = el cumplimiento del ciclo de trabajo o una comprobaci\xF3n de subsistema requiere atenci\xF3n.
connection-reason-blocked = no hay ning\xFAn par, ruta o t\xFAnel activo disponible.
connection-why-title = Por qu\xE9 este estado de conexi\xF3n
diagnostics-connectivity-title = Diagn\xF3stico de conectividad
diagnostics-connectivity-desc = M\xF3dem de radio, rutas de malla, transferencias restringidas y contadores de t\xFAneles r\xE1pidos.
diagnostics-privacy-title = Privacidad y telemetr\xEDa
diagnostics-privacy-desc = Revisa el consentimiento de telemetr\xEDa y si la ingesta p\xFAblica est\xE1 activa. El consentimiento est\xE1 desactivado por defecto y persiste hasta revocarlo.
diagnostics-support-title = Soporte, prueba de fugas y reparaci\xF3n
diagnostics-support-desc = Ejecuta comprobaciones de contenci\xF3n, inspecciona o repara la red del host e intercambia paquetes de soporte limitados.
diagnostics-advanced-title = Avanzado: registros, m\xE9tricas y actualizaciones
diagnostics-advanced-desc = Registros acotados, presupuestos de enlace, m\xE9tricas agregadas, sondas y actualizaciones firmadas.
connect-intent-title = Intenci\xF3n de conexi\xF3n actual
connect-intent-desc = Preajuste activo del demonio y estado de conexi\xF3n derivado antes de elegir un cambio.
connect-routing-card = Capacidades de enrutamiento
connect-routing-desc = Perfil de enrutamiento y capacidades de retransmisi\xF3n del preajuste seleccionado. Rev\xEDsalos en Red antes de aplicar.
connect-routing-link = Abrir controles de enrutamiento de red
messages-inbox-title = Bandeja de entrada y conversaci\xF3n
messages-inbox-desc = Elige una conversaci\xF3n, lee su hilo y busca en el historial de mensajes.
messages-composer-desc = Redacta un mensaje y adjunta archivos para el destino seleccionado.
messages-details-desc = Verificaci\xF3n y presencia del contacto para la conversaci\xF3n seleccionada. Los detalles de red y radio est\xE1n en Diagn\xF3stico.
messages-shared-files-desc = Archivos enviados en esta sesi\xF3n con su estado de transferencia y enlaces para compartir.
chat-shared-files-empty = A\xFAn no hay archivos compartidos en esta sesi\xF3n.
settings-section-identity-title = Identidad y nodo
settings-section-identity-desc = Rol del nodo, nombre visible y preajuste de intenci\xF3n.
settings-section-network-title = Red y transporte de mensajer\xEDa
settings-section-network-desc = Puertos de escucha, l\xEDmites de pares, descubrimiento, transporte UDP/radio y l\xEDmites de contribuci\xF3n.
settings-section-dns-title = DNS y resolvedor
settings-section-dns-desc = Modo DNS del t\xFAnel, stub DNS local, resolvedor ascendente y listas de bloqueo DNS.
settings-section-routing-title = Enrutamiento, VPN y seguridad
settings-section-routing-desc = Selecci\xF3n de ruta, capacidades de retransmisi\xF3n y mixnet, comportamiento del t\xFAnel VPN, kill switch y rutas.
settings-section-advanced-title = Avanzado: almacenamiento, radio, complementos, telemetr\xEDa, cripto y secretos
settings-section-advanced-desc = Ajustes menos frecuentes como almacenamiento, hardware de radio, complementos, ingesta de telemetr\xEDa, criptograf\xEDa y referencias de claves.
settings-staged-title = Aplicar cambios preparados
settings-staged-desc = Las ediciones permanecen preparadas aqu\xED hasta que las apliques.
settings-staged-none = No hay cambios de ajustes preparados. Edita un ajuste arriba y luego planifica y aplica.
settings-staged-count = { $count } cambios preparados
settings-staged-change = Cambiar { $key }: { $old } \u2192 { $new }
settings-staged-plan = Planificar cambios preparados
settings-staged-apply = Aplicar cambios preparados
settings-staged-discard = Descartar cambios preparados
settings-staged-discarded = Cambios de ajustes preparados descartados.
settings-staged-open = Revisar en Red
settings-staged-plan-ready = Plan de ajustes preparados listo. Confirma el plan antes de aplicar.
settings-restart-required = Requiere reiniciar el demonio
settings-restart-hint = Este cambio surte efecto despu\xE9s de reiniciar el demonio.
settings-staged-plan-missing = Prepara al menos un ajuste antes de planificar.
settings-staged-confirm = He revisado el plan preparado y confirmo que quiero aplicarlo.
docs-group-start = Primeros pasos
docs-group-day-to-day = Tareas diarias
docs-group-network = Red y enrutamiento
docs-group-operations = Operaciones
docs-group-reference = Controles y referencia
routing-profile-direct-multipath = Multipath directo (perfil A)
routing-profile-compact-spanning-mesh = Malla compacta (perfil B)
routing-profile-garlic-mixnet = Red garlic (perfil C)
routing-profile-constrained-parcel = Paquete restringido (perfil D)
workloads-title = Cargas de trabajo
policy-resilience-title = Pol\xEDtica y resiliencia
github-link-label = Repositorio de GitHub
github-link-aria = Abrir el repositorio de quantlinks en GitHub
workload-actions = Acciones
workload-action-start = Iniciar
workload-action-stop = Detener
workload-action-restart = Reiniciar
workload-action-confirm = Confirmo las acciones de iniciar, detener y reiniciar para esta secci\xF3n de cargas.
workload-action-aria-start = Iniciar carga { $id }
workload-action-aria-stop = Detener carga { $id }
workload-action-aria-restart = Reiniciar carga { $id }
workload-action-required = Confirma las acciones del ciclo de vida antes de continuar.
workload-action-done = Carga { $id }: se solicit\xF3 { $action } ({ $state }).
workloads-other-title = Otras cargas supervisadas
workloads-other-desc = Cargas de t\xFAnel, solicitud y otras supervisadas con controles de ciclo de vida.
transfer-start-title = Iniciar una transferencia
transfer-start-desc = Env\xEDa un recurso verificado y reanudable al extremo de malla de un contacto y s\xEDguelo aqu\xED.
transfer-destination-label = Extremo de malla de destino
transfer-destination-placeholder = Id de extremo hexadecimal de 32 caracteres
transfer-payload-label = Carga \xFAtil de texto
transfer-file-label = O elige un archivo
transfer-start-button = Iniciar transferencia
transfer-start-required = Introduce un extremo de destino v\xE1lido de 32 caracteres y una carga o archivo.
transfer-started = Transferencia { $id } iniciada para { $bytes } bytes.
transfer-current-title = Transferencias de recursos activas
transfer-current-empty = No hay transferencias de recursos activas.
site-host-title = Alojar y compartir un sitio
site-host-desc = Publica un descriptor de sitio p2p:// y comp\xE1rtelo mediante la puerta de enlace local en /p2p/<site>/.
site-host-target-label = Ruta o alias del sitio
site-host-target-placeholder = p. ej. notes o /srv/site
site-host-label-label = Etiqueta visible (opcional)
site-host-expiry-label = Caducidad de uso compartido en segundos (0 = nunca)
site-host-button = Alojar y crear enlace para compartir
site-host-required = Introduce un destino del sitio antes de alojarlo.
site-hosted = Enlace de sitio creado: p2p://share/{ $id }
site-links-title = Enlaces de sitios alojados
site-links-empty = A\xFAn no hay enlaces de sitios.
site-gateway-link = URL de puerta de enlace: { $url }
media-control-title = Controles de medios y llamadas
media-control-desc = Activa push-to-talk o v\xEDdeo unidireccional y aplica la configuraci\xF3n de medios.
media-ptt-label = Activar voz push-to-talk
media-video-label = Activar v\xEDdeo en directo unidireccional
media-fps-label = FPS m\xE1ximos de v\xEDdeo
media-bitrate-label = Tasa de bits m\xE1xima de v\xEDdeo (bps)
media-stage-button = Preparar ajustes de medios para revisi\xF3n
media-settings-staged = Ajustes de medios preparados; revisa y aplica la configuraci\xF3n en Red.
media-invalid = Revisa los valores de FPS y tasa de bits.
chat-transport-title = Intercambio manual de transporte
chat-transport-desc = Vac\xEDa tramas en cola o ingiere tramas de transporte suministradas cuando el intercambio autom\xE1tico no est\xE9 disponible.
chat-transport-max-label = M\xE1ximo de tramas a vaciar
chat-transport-transmit = Transmitir tramas en cola
chat-transport-transmitted = Se vaciaron { $frames } trama(s); quedan { $remaining }.
chat-transport-frames-label = JSON de tramas entrantes
chat-transport-frames-placeholder = [{"message_id":"msg-ejemplo","source":"alpha","destination":"beta","envelope":"e3","bytes":[]}]
chat-transport-ingest = Ingerir tramas
chat-transport-ingested = Aceptadas { $accepted }, recibidas { $received }, retransmitidas { $relayed }, rechazadas { $rejected }.
chat-transport-invalid = Introduce una matriz JSON de tramas de mensaje.
media-stage-help = Los controles de medios preparan una propuesta de configuraci\xF3n; nada cambia hasta confirmar y aplicar el plan en Red.
workload-actions-help = Las acciones de iniciar, detener y reiniciar requieren la casilla de confirmaci\xF3n de la secci\xF3n y llaman al supervisor de cargas del demonio.
transfer-start-help = Las transferencias de recursos salientes se fragmentan y reanudan en enlaces restringidos y aparecen en el diagn\xF3stico de transferencias de recursos.
site-host-help = Los enlaces de sitios son descriptores locales p2p://; sirve los manifiestos por la pasarela local y controla la carga del sitio aqu\xED.
github-link-help = El enlace del repositorio de GitHub abre el c\xF3digo fuente, incidencias, debates y versiones del proyecto en tu navegador.
network-apply-card = Aplicar configuraci\xF3n
media-settings-applied = Ajustes de medios aplicados.

owner-access-title = Aprobaci\xF3n del propietario y servicios
owner-access-intro = Aplica aprobaciones de emparejamiento, revocaciones, inscripci\xF3n de claves de servicio e invitaciones remotas firmadas por el propietario. La clave privada permanece en el almac\xE9n protegido y solo se desbloquea con la frase de contrase\xF1a.
owner-access-passphrase = Frase de contrase\xF1a de la clave del propietario
owner-access-grant = Concesi\xF3n (capacidad:tipo[:recurso])
owner-access-days = Duraci\xF3n de la concesi\xF3n en d\xEDas
owner-access-revoke-id = Identificador de concesi\xF3n a revocar
owner-access-mailbox = Buz\xF3n de servicio
owner-access-endpoint = Direcci\xF3n remota o extremo de invitaci\xF3n
owner-access-refresh = Actualizar estado
owner-access-pending = Solicitudes de emparejamiento pendientes
owner-access-pending-loaded = Solicitudes pendientes actualizadas
owner-access-approve = Aprobar emparejamiento
owner-access-deny = Denegar
owner-access-services = Listar claves de servicio
owner-access-remote-status = Estado del receptor remoto
owner-access-revoke = Revocar concesi\xF3n
owner-access-enroll-service = Inscribir clave de servicio
owner-access-invite = Crear invitaci\xF3n remota
owner-access-enable-remote = Habilitar receptor remoto
owner-access-disable-remote = Deshabilitar receptor remoto
`,pseudo:`# Pseudo-locale generated from en.ftl for layout and expansion testing.
# quantlinks control plane UI catalog (en)
app-title = \u27E6\uA756\xFC\xE5\xF1\u0163\u013C\xEF\xF1\u0137\u015F\u27E7
skip-content = \u27E6\u015E\u0137\xEF\u1E55 \u0163\xF6 \u0271\xE5\xEF\xF1 \xE7\xF6\xF1\u0163\xEB\xF1\u0163\u27E7
nav-label = \u27E6\u1E54\u0155\xEF\u0271\xE5\u0155\xFD \xF1\xE5\u1E7D\xEF\u011D\xE5\u0163\xEF\xF6\xF1\u27E7
nav-overview = \u27E6\xD6\u1E7D\xEB\u0155\u1E7D\xEF\xEB\u0175\u27E7
nav-connect = \u27E6\xC7\xF6\xF1\xF1\xEB\xE7\u0163\u27E7
nav-peers-requests = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163\u015F\u27E7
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
notice-dismiss = \u27E6D\xEF\u015Fm\xEF\u015F\u015F \u0271\xEB\u015F\u015F\xE5\u011D\xEB\u27E7
help-link-aria = \u27E6\xD6\u1E55\xEB\xF1 \u0127\xEB\u013C\u1E55 \u0192\xF6\u0155\u27E7 { $control }
loading = \u27E6\u013B\xF6\xE5\u0111\xEF\xF1\u011D\u2026\u27E7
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
overview-intro = \u27E6\u015E\xEB\xEB \u0175\u0127\xEB\u0163\u0127\xEB\u0155 \xFD\xF6\xFC \xE5\u0155\xEB \xE7\xF6\xF1\xF1\xEB\xE7\u0163\xEB\u0111, \xE5\u0111\u0111 \xE7\xF6\xF1\u0163\xE5\xE7\u0163\u015F, \xE5\xF1\u0111 \xE7\u0127\xEB\xE7\u0137 \u0163\u0127\xEB \xF1\xF6\u0111\xEB \xE5\u0163 \xE5 \u011D\u013C\xE5\xF1\xE7\xEB.\u27E7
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
peers-title = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163\u015F\u27E7
peers-intro = \u27E6\xC5\u0111\u0111 \u1E55\xEB\xF6\u1E55\u013C\xEB \u0192\u0155\xF6\u0271 \xE5 \u1E55\xE5\xEF\u0155\xEF\xF1\u011D \u013C\xEF\xF1\u0137 \xF6\u0155 \uA756\u0154 \xE7\xF6\u0111\xEB. \xC5\u1E55\u1E55 \u1E55\xEB\u0155\u0271\xEF\u015F\u015F\xEF\xF6\xF1 \u0155\xEB\u024B\xFC\xEB\u015F\u0163\u015F \xE5\u1E55\u1E55\xEB\xE5\u0155 \u0180\xEB\u013C\xF6\u0175 \u0175\u0127\xEB\xF1 \xE5\xF1\xF6\u0163\u0127\xEB\u0155 \xF1\xF6\u0111\xEB \xE5\u015F\u0137\u015F \u0192\xF6\u0155 \xE5\xE7\xE7\xEB\u015F\u015F.\u27E7
peers-summary-card = \u27E6\u1E54\xEB\xEB\u0155 \u015F\xFC\u0271\u0271\xE5\u0155\xFD\u27E7
requests-title = \u27E6\u1E54\xEB\xF1\u0111\xEF\xF1\u011D \u0111\xEB\u013C\xEB\u011D\xE5\u0163\xEF\xF6\xF1 \xEF\xF1\u0180\xF6\u1E8B\u27E7
requests-intro = \u27E6\u0154\xEB\u1E7D\xEF\xEB\u0175 \u0163\u0127\xEB \xEB\u0192\u0192\xEB\xE7\u0163, \u1E55\u0155\xF6\u1E7D\xEB\xF1\xE5\xF1\xE7\xEB \xE7\u0127\xE5\xEF\xF1, \xE5\xF1\u0111 \u015F\xE7\xF6\u1E55\xEB \u0180\xEB\u0192\xF6\u0155\xEB \u011D\u0155\xE5\xF1\u0163\xEF\xF1\u011D \xE5\xFC\u0163\u0127\xF6\u0155\xEF\u0163\xFD. \u0154\xEB\u1E7D\xEF\xEB\u0175\xEF\xF1\u011D \xE5 \u0155\xEB\u024B\xFC\xEB\u015F\u0163 \xF1\xEB\u1E7D\xEB\u0155 \u0155\xEB\u1E7D\xEB\xE5\u013C\u015F \xE5 \u0155\xE5\u0175 \u0163\xF6\u0137\xEB\xF1.\u27E7
requests-empty = \u27E6\xD1\xF6 \xE5\u1E55\u1E55 \u1E55\xEB\u0155\u0271\xEF\u015F\u015F\xEF\xF6\xF1 \u0155\xEB\u024B\xFC\xEB\u015F\u0163\u015F.\u27E7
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
network-kill-switch-on = [Kill switch enabled.]
network-kill-switch-off = [Kill switch disabled.]
network-emergency-card = \u27E6\xCB\u0271\xEB\u0155\u011D\xEB\xF1\xE7\xFD \u015F\u0163\xF6\u1E55\u27E7
network-emergency-stop = \u27E6\xCB\u0271\xEB\u0155\u011D\xEB\xF1\xE7\xFD \u015F\u0163\xF6\u1E55\u27E7
network-emergency-confirm = \u27E6\xCF \xE7\xF6\xF1\u0192\xEF\u0155\u0271 \xEB\u0271\xEB\u0155\u011D\xEB\xF1\xE7\xFD \u015F\u0163\xF6\u1E55 \u0271\xE5\xFD \u0163\xEB\xE5\u0155 \u0111\xF6\u0175\xF1 \u0163\xFC\xF1\xF1\xEB\u013C\u015F \xE5\xF1\u0111 \u0155\xEB\u015F\u0163\xF6\u0155\xEB \u0127\xF6\u015F\u0163 \xF1\xEB\u0163\u0175\xF6\u0155\u0137\xEF\xF1\u011D.\u27E7
network-emergency-complete = \u27E6\xCB\u0271\xEB\u0155\u011D\xEB\xF1\xE7\xFD \u015F\u0163\xF6\u1E55 \xE7\xF6\u0271\u1E55\u013C\xEB\u0163\xEB\u0111.\u27E7
network-emergency-incomplete = \u27E6\xCB\u0271\xEB\u0155\u011D\xEB\xF1\xE7\xFD \u015F\u0163\xF6\u1E55 \u0192\xEF\xF1\xEF\u015F\u0127\xEB\u0111 \u0175\xEF\u0163\u0127 \xEF\xF1\xE7\xF6\u0271\u1E55\u013C\xEB\u0163\xEB \u015F\u0163\xEB\u1E55\u015F.\u27E7
network-plan-card = \u27E6\u1E54\u013C\xE5\xF1 \xE5\xF1\u0111 \xE5\u1E55\u1E55\u013C\xFD \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1\u27E7
network-plan-diff = [Configuration TOML patch]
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
messages-sent = \u27E6\u1E40\xEB\u015F\u015F\xE5\u011D\xEB \u024B\xFC\xEB\xFC\xEB\u0111. \xCF\u0163 \u0175\xEF\u013C\u013C \u015F\xEB\xF1\u0111 \u0175\u0127\xEB\xF1 \xFD\xF6\xFC \xE5\u0155\xEB \xE7\xF6\xF1\xF1\xEB\xE7\u0163\xEB\u0111.\u27E7
messages-empty = \u27E6\xD1\xF6 \u0271\xEB\u015F\u015F\xE5\u011D\xEB\u015F \xFD\xEB\u0163. \xC5\u0111\u0111 \xE5 \xE7\xF6\xF1\u0163\xE5\xE7\u0163, \u0163\u0127\xEB\xF1 \u015F\xEB\xF1\u0111 \xE5 \u0192\xEF\u0155\u015F\u0163 \u0271\xEB\u015F\u015F\xE5\u011D\xEB.\u27E7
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
setup-step-role = \u27E6\u0191\xEF\xF1\xEF\u015F\u0127 \u011D\xFC\xEF\u0111\xEB\u0111 \u015F\xEB\u0163\xFC\u1E55\u27E7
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
people-link-unavailable = \u27E6\xDD\xF6\xFC\u0155 \u1E55\xE5\xEF\u0155\xEF\xF1\u011D \u013C\xEF\xF1\u0137 \xEF\u015F \xF1\xF6\u0163 \u0155\xEB\xE5\u0111\xFD \xFD\xEB\u0163. \u0174\xE5\xEF\u0163 \u0192\xF6\u0155 \u0163\u0127\xEB \xF1\xF6\u0111\xEB \u0163\xF6 \u0192\xEF\xF1\xEF\u015F\u0127 \u015F\u0163\xE5\u0155\u0163\xEF\xF1\u011D, \u0163\u0127\xEB\xF1 \xE7\xF6\u1E55\xFD \u0163\u0127\xEB \u013C\xEF\xF1\u0137 \xF6\u0155 \u015F\xE7\xE5\xF1 \u0163\u0127\xEB \uA756\u0154 \xE7\xF6\u0111\xEB.\u27E7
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
contact-profile-label = \u27E6\xC7\xF6\xF1\u0163\xE5\xE7\u0163 pr\xF6f\xEFl\xEB f\xF6r \u27E7{ $name }
contact-profile-title = \u27E6Pr\xF6f\xEFl\xEB\u27E7
contact-profile-peer-label = \u27E6P\xEB\xEBr \xEFd\xEB\xF1\u0163\xEFf\xEF\xEBr\u27E7
contact-services-title = \u27E6S\xEFg\xF1\xEBd s\xEBrv\xEF\xE7\xEB\u015F\u27E7
contact-services-empty = \u27E6\xD1\xF6 s\xEFg\xF1\xEBd s\xEBrv\xEF\xE7\xEB d\xEB\u015F\xE7r\xEFp\u0163\xF6r\u015F \xE5\xF1\xF1\xF6\xFC\xF1\xE7\xEBd \xFD\xEB\u0163.\u27E7
contact-services-refresh = \u27E6R\xEBfr\xEB\u015Fh s\xEBrv\xEF\xE7\xEB\u015F\u27E7
contact-services-refresh-action = \u27E6R\xEBfr\xEB\u015Fh s\xEBrv\xEF\xE7\xEB\u015F f\xF6r \u27E7{ $name }
contact-services-refreshed = \u27E6S\xEBrv\xEF\xE7\xEB d\xEB\u015F\xE7r\xEFp\u0163\xF6r\u015F r\xEBfr\xEB\u015Fh\xEBd f\xF6r \u27E7{ $name }\u27E6.\u27E7
contact-services-none = \u27E6\xD1\xF6 s\xEFg\xF1\xEBd s\xEBrv\xEF\xE7\xEB d\xEB\u015F\xE7r\xEFp\u0163\xF6r\u015F w\xEBr\xEB f\xF6\xFC\xF1d f\xF6r \u27E7{ $name }\u27E6.\u27E7
contact-service-signed = \u27E6V\xEBr\xEFf\xEF\xEBd s\xEFg\xF1\xE5\u0163\xFCr\xEB \xB7 \u015F\xEBq \u27E7{ $sequence }
contact-service-expires = \u27E6\xCBxp\xEFr\xEB\u015F \u27E7{ $date }
contact-service-verified = \u27E6V\xEBr\xEFf\xEF\xEBd\u27E7
service-kind-chat = \u27E6\xC7h\xE5\u0163\u27E7
service-kind-file-transfer = \u27E6F\xEFl\xEB \u0163r\xE5\xF1\u015Ff\xEBr\u27E7
service-kind-site = \u27E6S\xEF\u0163\xEB\u27E7
service-kind-media = \u27E6M\xEBd\xEF\xE5\u27E7
service-kind-vpn = \u27E6VPN\u27E7
service-kind-plugin = \u27E6Pl\xFCg\xEF\xF1\u27E7
service-kind-gateway = \u27E6G\xE5\u0163\xEBw\xE5\xFD\u27E7
service-kind-other = \u27E6S\xEBrv\xEF\xE7\xEB\u27E7
safety-calculating = \u27E6\xC7\xE5l\xE7\xFCl\xE5\u0163\xEF\xF1g \u015F\xE5f\xEB\u0163\xFD \xF1\xFCmb\xEBr\u2026\u27E7
safety-unavailable = \u27E6\u015E\xE5f\xEB\u0163\xFD \xF1\xFCmb\xEBr \xFC\xF1\xE5v\xE5\xEFl\xE5bl\xEB \xEF\xF1 \u0163h\xEF\u015F \xE7\xF6\xF1\u0163\xEBx\u0163.\u27E7
safety-local-missing = \u27E6\xC5dd \xE5 l\xF6\xE7\xE5l \xEFd\xEB\xF1\u0163\xEFf\xEF\xEBr b\xEBf\xF6r\xEB \xE7\xF6mp\xE5r\xEF\xF1g.\u27E7
safety-number-label = \u27E6\u015E\xE5f\xEB\u0163\xFD \xF1\xFCmb\xEBr\u27E7
safety-your-number-label = \u27E6\xDD\xF6\xFCr \u015F\xE5f\xEB\u0163\xFD \xF1\xFCmb\xEBr\u27E7
safety-your-number-explainer = \u27E6\u015Eh\xE5r\xEB \u0163h\xEF\u015F \xF1\xFCmb\xEBr \xF6\xFC\u0163 \xF6\u0192 \u0180\xE5\xF1\u0111 \u015F\xF6 \xE5 \xE7\xF6\xF1\u0163\xE5\xE7\u0163 \xE7\xE5\xF1 \xE7\xF6mp\xE5r\xEB \xEF\u0163 w\xEF\u0163h \u0163h\xEB \u015F\xE5f\xEB\u0163\xFD \xF1\xFCmb\xEBr \u015Fh\xF6w\xF1 \xF6\xF1 \u0163h\xEB\xEF\u0155 \xE7\xF6\xF1\u0163\xE5\xE7\u0163 \xE7\xE5\u0155\u0111 \u0192\xF6\u0155 \xFD\xF6\xFC. \xCF\u0163 \xEF\u015F \u0111\xEB\u0155\xEF\u1E7D\xEB\u0111 \u0192\u0155\xF6\u1E3F \xFD\xF6\xFC\u0155 \u0271\xEB\u015Fh \xEB\xF1dp\xF6\xEF\xF1\u0163 \xEF\u0111\xEB\xF1\u0163\xEF\u0192\xEF\xEB\u0155 \xE5\xF1\u0111 \xEF\u015F \xE5 l\xF6\xE7\xE5l \u1E7D\xEB\u0155\xEF\u0192\xEF\xE7\xE5\u0163\xEF\xF6\xF1 \xE5\xEF\u0111 \xF6\xF1l\xFD.\u27E7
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

nav-setup = \u27E6\u015E\xEB\u0163\xFC\u1E55\u27E7
setup-wizard-title = \u27E6\u011C\xFC\xEF\u0111\xEB\u0111 \u015F\xEB\u0163\xFC\u1E55\u27E7
setup-wizard-intro = \u27E6\xC7\u0155\xEB\xE5\u0163\xEB \xFD\xF6\xFC\u0155 \xF1\xF6\u0111\xEB \xEF\u0111\xEB\xF1\u0163\xEF\u0163\xFD, \u1E55\xEF\xE7\u0137 \u015F\u0271\xE5\u0155\u0163 \u0111\xEB\u0192\xE5\xFC\u013C\u0163\u015F, \xE5\xF1\u0111 \xE7\xF6\xF1\xF1\xEB\xE7\u0163 \xEF\xF1 \xE5 \u0192\xEB\u0175 \u015F\u0127\xF6\u0155\u0163 \u015F\u0163\xEB\u1E55\u015F. \xD1\xF6\u0163\u0127\xEF\xF1\u011D \xEF\u015F \xE5\u1E55\u1E55\u013C\xEF\xEB\u0111 \xFC\xF1\u0163\xEF\u013C \xFD\xF6\xFC \u0155\xEB\u1E7D\xEF\xEB\u0175 \u0163\u0127\xEB \u1E55\u013C\xE5\xF1.\u27E7
setup-progress-step = \u27E6\u015E\u0163\xEB\u1E55 { $step } \xF6\u0192 { $total }\u27E7
setup-step-identity = \u27E6\xD1\xF6\u0111\xEB \xEF\u0111\xEB\xF1\u0163\xEF\u0163\xFD\u27E7
setup-step-storage = \u27E6\u015E\u0163\xF6\u0155\xE5\u011D\xEB \xE5\xF1\u0111 \xF1\xEB\u0163\u0175\xF6\u0155\u0137\u27E7
setup-step-vpn = \u27E6\u1E7C\u1E54\xD1 \xE5\xF1\u0111 \u1E55\u0155\xF6\u0163\xEB\xE7\u0163\xEF\xF6\xF1\u27E7
setup-step-review = \u27E6\u0154\xEB\u1E7D\xEF\xEB\u0175 \xE5\xF1\u0111 \xE7\xF6\xF1\xF1\xEB\xE7\u0163\u27E7
setup-step-done = \u27E6\xDD\xF6\xFC \xE5\u0155\xEB \u0155\xEB\xE5\u0111\xFD\u27E7
setup-identity-intro = \u27E6\xDD\xF6\xFCr d\xE5\xEBm\xF6\xF1 \xE7r\xEB\xE5t\xEB\u015F \xE5\xF1d \xE7\xFC\u015Ft\xF6d\xEF\xEB\u015F \xEFt\u015F p\xF6\u015Ft-q\xFC\xE5\xF1t\xFCm \xEFd\xEB\xF1t\xEFt\xFD \xE5\xFCt\xF6m\xE5t\xEF\xE7\xE5ll\xFD \xEF\xF1 th\xEB \xD6\u015E k\xEB\xFD\u015Ft\xF6r\xEB \xF6r \xEFt\u015F pr\xF6t\xEB\xE7t\xEBd f\xE5llb\xE5\xE7k. Th\xEF\u015F w\xEFz\xE5rd \xF6\xF1l\xFD \xE7h\xF6\xF6\u015F\xEB\u015F \xE5 d\xEF\u015Fpl\xE5\xFD \xF1\xE5m\xEB; pr\xEFv\xE5t\xEB k\xEB\xFD\u015F \xF1\xEBv\xEBr \xEB\xF1t\xEBr th\xEB \xDC\xCF \xF6r \xE7\xF6\xF1f\xEFg\xFCr\xE5t\xEF\xF6\xF1 f\xEFl\xEB\u015F.\u27E7
setup-identity-pending = \u27E6\u0174\xE5\xEF\u0163\xEF\xF1\u011D \u0192\xF6\u0155 \u0163\u0127\xEB \u0111\xE5\xEB\u0271\xF6\xF1 \u0163\xF6 \u0155\xEB\u1E55\xF6\u0155\u0163 \xE5 \u013C\xF6\xE7\xE5\u013C \xEF\u0111\xEB\xF1\u0163\xEF\u0163\xFD\u27E7
setup-key-status = \u27E6\xCB\xF1\xE7\u0155\xFD\u1E55\u0163\xEF\xF6\xF1 \u0155\xEB\xE5\u0111\xEF\xF1\xEB\u015F\u015F\u27E7
setup-key-ready = \u27E6\u1E54\xF6\u015F\u0163-\u024B\xFC\xE5\xF1\u0163\xFC\u0271 \u015F\xFC\xEF\u0163\xEB \xE5\xE7\u0163\xEF\u1E7D\xEB\u27E7
setup-key-pending = \u27E6\xC7\u0127\xEB\xE7\u0137\xEF\xF1\u011D \u015F\xFC\xEF\u0163\xEB\u27E7
setup-display-name = \u27E6\u0110\xEF\u015F\u1E55\u013C\xE5\xFD \xF1\xE5\u0271\xEB\u27E7
setup-display-name-hint = \u27E6\u015E\u0127\xF6\u0175\xF1 \u0163\xF6 \xE7\xF6\xF1\u0163\xE5\xE7\u0163\u015F \xFD\xF6\xFC \xE7\u0127\xF6\xF6\u015F\xEB \u0163\xF6 \u015F\u0127\xE5\u0155\xEB \xFD\xF6\xFC\u0155 \u1E55\xE5\xEF\u0155\xEF\xF1\u011D \u013C\xEF\xF1\u0137 \u0175\xEF\u0163\u0127.\u27E7
setup-node-key-handle = \u27E6\xD1\xF6\u0111\xEB \u0137\xEB\xFD \u0127\xE5\xF1\u0111\u013C\xEB\u27E7
setup-user-key-handle = \u27E6\xDC\u015F\xEB\u0155 \xEF\u0111\xEB\xF1\u0163\xEF\u0163\xFD \u0127\xE5\xF1\u0111\u013C\xEB\u27E7
setup-key-handle-hint = \u27E6\xC5 \u0137\xEB\xFD\u015F\u0163\xF6\u0155\xEB \u0155\xEB\u0192\xEB\u0155\xEB\xF1\xE7\xEB \u015F\xFC\xE7\u0127 \xE5\u015F \u0137\xEB\xFD\u015F\u0163\xF6\u0155\xEB:\xF1\xF6\u0111\xEB-\xEF\u0111\xEB\xF1\u0163\xEF\u0163\xFD. \u0154\xE5\u0175 \u0137\xEB\xFD\u015F \xE5\u0155\xEB \u0155\xEB\u0135\xEB\xE7\u0163\xEB\u0111.\u27E7
setup-generate-keys = \u27E6\u011C\xEB\xF1\xEB\u0155\xE5\u0163\xEB \u0192\u0155\xEB\u015F\u0127 \u0137\xEB\xFD \u0127\xE5\xF1\u0111\u013C\xEB\u015F\u27E7
setup-keys-generated = \u27E6\u0191\u0155\xEB\u015F\u0127 \u0137\xEB\xFD \u0127\xE5\xF1\u0111\u013C\xEB\u015F \u011D\xEB\xF1\xEB\u0155\xE5\u0163\xEB\u0111. \u0162\u0127\xEB\xFD \u0163\xE5\u0137\xEB \xEB\u0192\u0192\xEB\xE7\u0163 \u0175\u0127\xEB\xF1 \xFD\xF6\xFC \xE5\u1E55\u1E55\u013C\xFD \u0163\u0127\xEB \u015F\xEB\u0163\xFC\u1E55 \u1E55\u013C\xE5\xF1.\u27E7
setup-key-custody-note = \u27E6Th\xEB\u015F\xEB k\xEB\xFD\u015Ft\xF6r\xEB r\xEBf\xEBr\xEB\xF1\xE7\xEB\u015F \xE5r\xEB r\xEB\u015F\xF6lv\xEBd b\xFD th\xEB d\xE5\xEBm\xF6\xF1. Th\xEB r\xEB\xF1d\xEBr\xEBr \xF1\xEBv\xEBr r\xEB\xE7\xEB\xEFv\xEB\u015F k\xEB\xFD m\xE5t\xEBr\xEF\xE5l.\u27E7
setup-next = \u27E6\xD1\xEB\u1E8B\u0163\u27E7
setup-back = \u27E6\u0181\xE5\xE7\u0137\u27E7
setup-storage-intro = \u27E6\xC7\u0127\xF6\xF6\u015F\xEB \u0175\u0127\xEB\u0155\xEB \u015F\u0163\xF6\u0155\xEB-\xE5\xF1\u0111-\u0192\xF6\u0155\u0175\xE5\u0155\u0111 \u0271\xEB\u015F\u015F\xE5\u011D\xEB\u015F \u013C\xEF\u1E7D\xEB. \u0162\u0127\xEB \xF1\xF6\u0111\xEB \u015F\u0163\xE5\u0163\xEB \u0111\xEF\u0155\xEB\xE7\u0163\xF6\u0155\xFD \u015F\u0163\xE5\xFD\u015F \xFC\xF1\u0111\xEB\u0155 \u0163\u0127\xEB \u0111\xE5\xEB\u0271\xF6\xF1\u2019\u015F \xE7\xF6\xF1\u0163\u0155\xF6\u013C.\u27E7
setup-storage-location = \u27E6\u015E\u0163\xF6\u0155\xE5\u011D\xEB \u1E55\xE5\u0163\u0127\u27E7
setup-storage-hint = \u27E6\xC5 \u0175\u0155\xEF\u0163\xE5\u0180\u013C\xEB \u0111\xEF\u0155\xEB\xE7\u0163\xF6\u0155\xFD \u0192\xF6\u0155 \u024B\xFC\xEB\xFC\xEB\u0111 \u0271\xEB\u015F\u015F\xE5\u011D\xEB\u015F \xE5\xF1\u0111 \u0192\xEF\u013C\xEB \u0271\xEB\u0163\xE5\u0111\xE5\u0163\xE5.\u27E7
setup-state-dir = \u27E6\xD1\xF6\u0111\xEB \u015F\u0163\xE5\u0163\xEB \u0111\xEF\u0155\xEB\xE7\u0163\xF6\u0155\xFD\u27E7
setup-state-dir-unknown = \u27E6\xD1\xF6\u0163 \u0155\xEB\u1E55\xF6\u0155\u0163\xEB\u0111 \u0180\xFD \u0111\xEF\xE5\u011D\xF1\xF6\u015F\u0163\xEF\xE7\u015F\u27E7
setup-smart-defaults = \u27E6\u015E\u0271\xE5\u0155\u0163 \u0111\xEB\u0192\xE5\xFC\u013C\u0163\u015F\u27E7
setup-smart-defaults-value = \u27E610 \u011C\u0180\u1E55\u015F \u0192\xEF\u0180\xEB\u0155 \u0163\u0155\xE5\xF1\u015F\u0192\xEB\u0155, \xE5\xFC\u0163\xF6\u0271\xE5\u0163\xEF\xE7 \xD1\xC5\u0162 \u0163\u0155\xE5\u1E7D\xEB\u0155\u015F\xE5\u013C, \xE5\xF1\u0111 \u1E55\xEB\xEB\u0155 \u0111\xEF\u015F\xE7\xF6\u1E7D\xEB\u0155\xFD \xEB\xF1\xE5\u0180\u013C\xEB\u0111\u27E7
setup-preset-hint = \u27E6\u0191\xE5\u015F\u0163 \u0163\u0155\xE5\xF1\u015F\u0192\xEB\u0155 \xEF\u015F \u0163\xFC\xF1\xEB\u0111 \u0192\xF6\u0155 10 \u011C\u0180\u1E55\u015F \u0192\xEF\u0180\xEB\u0155 \u0175\xEF\u0163\u0127 \u0111\xEF\u0155\xEB\xE7\u0163 \u0271\xFC\u013C\u0163\xEF\u1E55\xE5\u0163\u0127 \u024A\xDC\xCF\xC7.\u27E7
setup-nat = \u27E6\xC5\xFC\u0163\xF6\u0271\xE5\u0163\xEF\xE7 \xD1\xC5\u0162 \u0163\u0155\xE5\u1E7D\xEB\u0155\u015F\xE5\u013C\u27E7
setup-nat-hint = \u27E6\u0154\xEB\u013C\xE5\xFD-\xE5\u015F\u015F\xEF\u015F\u0163\xEB\u0111 \u1E55\xE5\u0163\u0127\u015F \u0127\xEB\u013C\u1E55 \u1E55\xEB\xEB\u0155\u015F \u0180\xEB\u0127\xEF\xF1\u0111 \u0155\xF6\xFC\u0163\xEB\u0155\u015F \xE7\xF6\xF1\xF1\xEB\xE7\u0163 \u0175\xEF\u0163\u0127\xF6\xFC\u0163 \u1E55\xF6\u0155\u0163 \u0192\xF6\u0155\u0175\xE5\u0155\u0111\xEF\xF1\u011D.\u27E7
setup-discovery = \u27E6\u1E54\xEB\xEB\u0155 \u0111\xEF\u015F\xE7\xF6\u1E7D\xEB\u0155\xFD\u27E7
setup-discovery-hint = \u27E6\u0191\xEF\xF1\u0111 \u0155\xEB\xE5\xE7\u0127\xE5\u0180\u013C\xEB \u1E55\xEB\xEB\u0155\u015F \xFC\u015F\xEF\xF1\u011D \u0163\u0127\xEB \xF6\u1E7D\xEB\u0155\u013C\xE5\xFD \u0111\xEF\u015F\xE7\xF6\u1E7D\xEB\u0155\xFD \u015F\xEB\u0155\u1E7D\xEF\xE7\xEB \xF6\xF1 \u0180\u0155\xF6\xE5\u0111\u0180\xE5\xF1\u0111 \u013C\xEF\xF1\u0137\u015F.\u27E7
setup-vpn-intro = \u27E6\u0162\xFC\u0155\xF1 \xF6\xF1 \u0163\u0127\xEB \xF6\u1E7D\xEB\u0155\u013C\xE5\xFD \u0163\xFC\xF1\xF1\xEB\u013C \xEF\u0192 \xFD\xF6\xFC \u0175\xE5\xF1\u0163 \u0163\xF6 \u0155\xF6\xFC\u0163\xEB \u0163\u0155\xE5\u0192\u0192\xEF\xE7 \u1E55\u0155\xEF\u1E7D\xE5\u0163\xEB\u013C\xFD. \u015E\u1E55\u013C\xEF\u0163 \u0163\xFC\xF1\xF1\xEB\u013C \u0137\xEB\xEB\u1E55\u015F \u013C\xF6\xE7\xE5\u013C \u0163\u0155\xE5\u0192\u0192\xEF\xE7 \u0111\xEF\u0155\xEB\xE7\u0163; \u0192\xFC\u013C\u013C \u0163\xFC\xF1\xF1\xEB\u013C \u0155\xF6\xFC\u0163\xEB\u015F \xEB\u1E7D\xEB\u0155\xFD\u0163\u0127\xEF\xF1\u011D \u0163\u0127\u0155\xF6\xFC\u011D\u0127 \u0163\u0127\xEB \xF6\u1E7D\xEB\u0155\u013C\xE5\xFD.\u27E7
setup-routing-hint = \u27E6\u015E\u1E55\u013C\xEF\u0163 \u0163\xFC\xF1\xF1\xEB\u013C \u0155\xF6\xFC\u0163\xEB\u015F \xF6\xF1\u013C\xFD \u015F\xEB\u013C\xEB\xE7\u0163\xEB\u0111 \u0155\xE5\xF1\u011D\xEB\u015F; \u0192\xFC\u013C\u013C \u0163\xFC\xF1\xF1\xEB\u013C \u015F\xEB\xF1\u0111\u015F \xE5\u013C\u013C \u0163\u0155\xE5\u0192\u0192\xEF\xE7 \u0175\u0127\xEB\xF1 \u1E7C\u1E54\xD1 \xEF\u015F \xEB\xF1\xE5\u0180\u013C\xEB\u0111.\u27E7
setup-review-intro = \u27E6\u0154\xEB\u1E7D\xEF\xEB\u0175 \u0163\u0127\xEB \u011D\xEB\xF1\xEB\u0155\xE5\u0163\xEB\u0111 \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1 \xE5\xF1\u0111 \xEF\u0163\u015F \u0163\xFD\u1E55\xEB\u0111 \u0111\xEF\u0192\u0192. \xC5\u1E55\u1E55\u013C\xFD\xEF\xF1\u011D \xFC\u015F\xEB\u015F \u0163\u0127\xEB \xEB\u1E8B\u1E55\xEB\xE7\u0163\xEB\u0111 \u011D\xEB\xF1\xEB\u0155\xE5\u0163\xEF\xF6\xF1 \xE5\xF1\u0111 \u0155\xEB\u024B\xFC\xEF\u0155\xEB\u015F \xEB\u1E8B\u1E55\u013C\xEF\xE7\xEF\u0163 \xE7\xF6\xF1\u0192\xEF\u0155\u0271\xE5\u0163\xEF\xF6\xF1.\u27E7
setup-review-summary = \u27E6\u015E\xEB\u0163\xFC\u1E55 \u015F\xFC\u0271\u0271\xE5\u0155\xFD\u27E7
setup-review-toml = \u27E6\u011C\xEB\xF1\xEB\u0155\xE5\u0163\xEB\u0111 \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1 \u1E55\xE5\u0163\xE7\u0127\u27E7
setup-plan = \u27E6\u1E54\u013C\xE5\xF1 \u015F\xEB\u0163\xFC\u1E55\u27E7
setup-plan-ready = \u27E6\u015E\xEB\u0163\xFC\u1E55 \u1E55\u013C\xE5\xF1 \u0155\xEB\xE5\u0111\xFD \u0192\xF6\u0155 \u0155\xEB\u1E7D\xEF\xEB\u0175.\u27E7
setup-confirm = \u27E6\xCF \u0155\xEB\u1E7D\xEF\xEB\u0175\xEB\u0111 \u0163\u0127\xEB \u015F\xEB\u0163\xFC\u1E55 \u1E55\u013C\xE5\xF1 \xE5\xF1\u0111 \u0175\xE5\xF1\u0163 \u0163\xF6 \xE5\u1E55\u1E55\u013C\xFD \xEF\u0163.\u27E7
setup-apply = \u27E6\xC5\u1E55\u1E55\u013C\xFD \xE5\xF1\u0111 \xE7\xF6\xF1\xF1\xEB\xE7\u0163\u27E7
setup-applied = \u27E6\u015E\xEB\u0163\xFC\u1E55 \xE5\u1E55\u1E55\u013C\xEF\xEB\u0111 \xE5\u0163 \u011D\xEB\xF1\xEB\u0155\xE5\u0163\xEF\xF6\xF1 { $generation }. \xDD\xF6\xFC\u0155 \xF1\xF6\u0111\xEB \xEF\u015F \u0155\xEB\xE5\u0111\xFD.\u27E7
setup-done-intro = \u27E6\xDD\xF6\xFC\u0155 \xEF\u0111\xEB\xF1\u0163\xEF\u0163\xFD, \u015F\u0163\xF6\u0155\xE5\u011D\xEB, \xF1\xEB\u0163\u0175\xF6\u0155\u0137, \xE5\xF1\u0111 \u1E7C\u1E54\xD1 \u1E55\u0155\xEB\u0192\xEB\u0155\xEB\xF1\xE7\xEB\u015F \xE5\u0155\xEB \u015F\xE5\u1E7D\xEB\u0111. \u015E\u0127\xE5\u0155\xEB \xFD\xF6\xFC\u0155 \u1E55\xE5\xEF\u0155\xEF\xF1\u011D \u013C\xEF\xF1\u0137 \xF6\u0155 \xF6\u1E55\xEB\xF1 \xE7\u0127\xE5\u0163 \u0163\xF6 \u015F\xEB\xF1\u0111 \xFD\xF6\xFC\u0155 \u0192\xEF\u0155\u015F\u0163 \u0271\xEB\u015F\u015F\xE5\u011D\xEB \xE5\xF1\u0111 \u0192\xEF\u013C\xEB.\u27E7
setup-invite-title = \u27E6\u015E\u0127\xE5\u0155\xEB \xFD\xF6\xFC\u0155 \u1E55\xE5\xEF\u0155\xEF\xF1\u011D \u013C\xEF\xF1\u0137\u27E7
setup-invite-intro = \u27E6\xD6\xF1\xEB \xE7\u013C\xEF\xE7\u0137 \xE7\xF6\u1E55\xEF\xEB\u015F \xE5 \u1E552\u1E55:// \xE7\xF6\xF1\u0163\xE5\xE7\u0163 \u013C\xEF\xF1\u0137; \u0163\u0127\xEB \u024A\u0154 \xE7\xF6\u0111\xEB \u013C\xEB\u0163\u015F \xE5\xF1\xF6\u0163\u0127\xEB\u0155 \u0111\xEB\u1E7D\xEF\xE7\xEB \xE5\u0111\u0111 \xFD\xF6\xFC \u0175\xEF\u0163\u0127\xF6\xFC\u0163 \u0163\xFD\u1E55\xEF\xF1\u011D \u0137\xEB\xFD\u015F \xF6\u0155 \xEB\xF1\u0111\u1E55\xF6\xEF\xF1\u0163\u015F.\u27E7
setup-invite-link = \u27E6\xDD\xF6\xFC\u0155 \u1E55\xE5\xEF\u0155\xEF\xF1\u011D \u013C\xEF\xF1\u0137\u27E7
setup-invite-qr-alt = \u27E6\u024A\u0154 \xE7\xF6\u0111\xEB \xE7\xF6\xF1\u0163\xE5\xEF\xF1\xEF\xF1\u011D \xFD\xF6\xFC\u0155 \u1E552\u1E55 \u1E55\xE5\xEF\u0155\xEF\xF1\u011D \u013C\xEF\xF1\u0137\u27E7
setup-invite-qr-unavailable = \u27E6\u0162\u0127\xEF\u015F \u1E55\xE5\xEF\u0155\xEF\xF1\u011D \u013C\xEF\xF1\u0137 \xEF\u015F \u0163\xF6\xF6 \u013C\xF6\xF1\u011D \u0192\xF6\u0155 \u0163\u0127\xEB \u0180\xFC\xEF\u013C\u0163-\xEF\xF1 \u024A\u0154 \xE7\xF6\u0111\xEB. \xC7\xF6\u1E55\xFD \u0163\u0127\xEB \u013C\xEF\xF1\u0137 \xEF\xF1\u015F\u0163\xEB\xE5\u0111.\u27E7
setup-copy-failed = \u27E6\xC7\u013C\xEF\u1E55\u0180\xF6\xE5\u0155\u0111 \xE5\xE7\xE7\xEB\u015F\u015F \xEF\u015F \xFC\xF1\xE5\u1E7D\xE5\xEF\u013C\xE5\u0180\u013C\xEB. \u015E\xEB\u013C\xEB\xE7\u0163 \u0163\u0127\xEB \u013C\xEF\xF1\u0137 \xE5\xF1\u0111 \xE7\xF6\u1E55\xFD \xEF\u0163 \u0271\xE5\xF1\xFC\xE5\u013C\u013C\xFD.\u27E7
setup-open-chat = \u27E6\xD6\u1E55\xEB\xF1 \xE7\u0127\xE5\u0163\u27E7
setup-open-dashboard = \u27E6\xD6\u1E55\xEB\xF1 \u0111\xE5\u015F\u0127\u0180\xF6\xE5\u0155\u0111\u27E7
setup-restart = \u27E6\u0154\xFC\xF1 \u015F\xEB\u0163\xFC\u1E55 \xE5\u011D\xE5\xEF\xF1\u27E7
setup-restarted = \u27E6\u015E\xEB\u0163\xFC\u1E55 \u0111\u0155\xE5\u0192\u0163 \u0155\xEB\u015F\xEB\u0163 \u0163\xF6 \u015F\u0271\xE5\u0155\u0163 \u0111\xEB\u0192\xE5\xFC\u013C\u0163\u015F.\u27E7
setup-open-wizard = \u27E6\u015E\u0163\xE5\u0155\u0163 \u011D\xFC\xEF\u0111\xEB\u0111 \u015F\xEB\u0163\xFC\u1E55\u27E7
setup-validation-name = \u27E6\xCB\xF1\u0163\xEB\u0155 \xE5 \u0111\xEF\u015F\u1E55\u013C\xE5\xFD \xF1\xE5\u0271\xEB \u0180\xEB\u0163\u0175\xEB\xEB\xF1 1 \xE5\xF1\u0111 64 \u1E55\u0155\xEF\xF1\u0163\xE5\u0180\u013C\xEB \xE7\u0127\xE5\u0155\xE5\xE7\u0163\xEB\u0155\u015F.\u27E7
setup-validation-node-key = \u27E6\xD1\xF6\u0111\xEB \u0137\xEB\xFD \u0127\xE5\xF1\u0111\u013C\xEB \u0271\xFC\u015F\u0163 \u013C\xF6\xF6\u0137 \u013C\xEF\u0137\xEB \u0137\xEB\xFD\u015F\u0163\xF6\u0155\xEB:\xF1\xF6\u0111\xEB-\xEF\u0111\xEB\xF1\u0163\xEF\u0163\xFD.\u27E7
setup-validation-user-key = \u27E6\xDC\u015F\xEB\u0155 \xEF\u0111\xEB\xF1\u0163\xEF\u0163\xFD \u0127\xE5\xF1\u0111\u013C\xEB \u0271\xFC\u015F\u0163 \u013C\xF6\xF6\u0137 \u013C\xEF\u0137\xEB \u0137\xEB\xFD\u015F\u0163\xF6\u0155\xEB:\xFC\u015F\xEB\u0155-\xEF\u0111\xEB\xF1\u0163\xEF\u0163\xFD.\u27E7
setup-validation-storage = \u27E6\xCB\xF1\u0163\xEB\u0155 \xE5 \u1E55\u0155\xEF\xF1\u0163\xE5\u0180\u013C\xEB \u015F\u0163\xF6\u0155\xE5\u011D\xEB \u1E55\xE5\u0163\u0127 \u0175\xEF\u0163\u0127\xF6\xFC\u0163 \xE7\xF6\xF1\u0163\u0155\xF6\u013C \xE7\u0127\xE5\u0155\xE5\xE7\u0163\xEB\u0155\u015F.\u27E7
contact-link-qr-alt = \u27E6\u024A\u0154 \xE7\xF6\u0111\xEB \xE7\xF6\xF1\u0163\xE5\xEF\xF1\xEF\xF1\u011D \xFD\xF6\xFC\u0155 \u1E552\u1E55 \xE7\xF6\xF1\u0163\xE5\xE7\u0163 \u013C\xEF\xF1\u0137\u27E7
contact-link-qr-unavailable = \u27E6\u0162\u0127\xEF\u015F \xE7\xF6\xF1\u0163\xE5\xE7\u0163 \u013C\xEF\xF1\u0137 \xEF\u015F \u0163\xF6\xF6 \u013C\xF6\xF1\u011D \u0192\xF6\u0155 \xE5 \u024A\u0154 \xE7\xF6\u0111\xEB; \xE7\xF6\u1E55\xFD \u0163\u0127\xEB \u013C\xEF\xF1\u0137 \xEF\xF1\u015F\u0163\xEB\xE5\u0111.\u27E7
dashboard-title = \u27E6\xC7\xF6\xF1\xF1\xEB\xE7\u0163\xEF\xF6\xF1 \u0111\xE5\u015F\u0127\u0180\xF6\xE5\u0155\u0111\u27E7
dashboard-intro = \u27E6\u013B\xEF\u1E7D\xEB \xE7\xF6\xF1\xF1\xEB\xE7\u0163\xEF\xF6\xF1 \u015F\u0163\xE5\u0163\xEB, \u1E55\xEB\xEB\u0155 \xE7\xF6\xFC\xF1\u0163, \u013C\xE5\u0163\xEB\xF1\xE7\xFD, \u0163\u0127\u0155\xF6\xFC\u011D\u0127\u1E55\xFC\u0163, \xE5\xF1\u0111 \xEB\xF1\xE7\u0155\xFD\u1E55\u0163\xEF\xF6\xF1 \u0127\xEB\xE5\u013C\u0163\u0127 \u0192\u0155\xF6\u0271 \u0163\u0127\xEB \u013C\xF6\xE7\xE5\u013C \u0271\xE5\xF1\xE5\u011D\xEB\u0271\xEB\xF1\u0163 \xC5\u1E54\xCF.\u27E7
dashboard-connection = \u27E6\xC7\xF6\xF1\xF1\xEB\xE7\u0163\xEF\xF6\xF1\u27E7
dashboard-peers = \u27E6\xC5\xE7\u0163\xEF\u1E7D\xEB \u1E55\xEB\xEB\u0155\u015F\u27E7
dashboard-peers-detail = \u27E6\u1E54\xEB\xEB\u0155\u015F \u0175\xEF\u0163\u0127 \u013C\xEF\u1E7D\xEB \u015F\xEB\u015F\u015F\xEF\xF6\xF1\u015F\u27E7
dashboard-latency = \u27E6\u013B\xE5\u0163\xEB\xF1\xE7\xFD\u27E7
dashboard-idle = \u27E6\xCF\u0111\u013C\xEB\u27E7
dashboard-no-paths = \u27E6\xD1\xF6 \u013C\xEF\u1E7D\xEB \u1E55\xE5\u0163\u0127\u015F \u0271\xEB\xE5\u015F\xFC\u0155\xEB\u0111 \xFD\xEB\u0163\u27E7
dashboard-best-rtt = \u27E6\u0181\xEB\u015F\u0163 { $value }\u27E7
dashboard-throughput = \u27E6\u013B\xEF\u1E7D\xEB \u0163\u0127\u0155\xF6\xFC\u011D\u0127\u1E55\xFC\u0163\u27E7
dashboard-throughput-estimated = \u27E6\xCB\u015F\u0163\xEF\u0271\xE5\u0163\xEB\u0111 \u0192\u0155\xF6\u0271 \u0163\u0127\xEB \xE5\xE7\u0163\xEF\u1E7D\xEB \u0163\u0155\xE5\xF1\u015F\u0192\xEB\u0155\u27E7
dashboard-throughput-live = \u27E6\u015E\xE5\u0271\u1E55\u013C\xEB\u0111 \u0192\u0155\xF6\u0271 \u1E55\xE5\u0163\u0127 \u0271\xEB\u0163\u0155\xEF\xE7\u015F\u27E7
dashboard-encryption = \u27E6\xCB\xF1\xE7\u0155\xFD\u1E55\u0163\xEF\xF6\xF1 \u0127\xEB\xE5\u013C\u0163\u0127\u27E7
dashboard-healthy = \u27E6\u0126\xEB\xE5\u013C\u0163\u0127\xFD\u27E7
dashboard-attention = \u27E6\xD1\xEB\xEB\u0111\u015F \xE5\u0163\u0163\xEB\xF1\u0163\xEF\xF6\xF1\u27E7
dashboard-suite-detail = \u27E6\u015E\xFC\xEF\u0163\xEB { $suite } \xB7 { $state }\u27E7
dashboard-tunnel = \u27E6\u1E7C\u1E54\xD1 \u0163\xFC\xF1\xF1\xEB\u013C\u27E7
dashboard-tunnel-none = \u27E6\xD1\xF6 \u0163\xFC\xF1\xF1\xEB\u013C\u015F \xF6\u1E55\xEB\xF1\u27E7
dashboard-tunnel-value = \u27E6{ $attached } \xF6\u0192 { $total } \xE5\u0163\u0163\xE5\xE7\u0127\xEB\u0111\u27E7
dashboard-kill-switch-on = \u27E6\u0136\xEF\u013C\u013C \u015F\u0175\xEF\u0163\xE7\u0127 \xF6\xF1\u27E7
dashboard-kill-switch-off = \u27E6\u0136\xEF\u013C\u013C \u015F\u0175\xEF\u0163\xE7\u0127 \xF6\u0192\u0192\u27E7
dashboard-tunnel-healthy = \u27E6\u0162\xFC\xF1\xF1\xEB\u013C \xE5\u0163\u0163\xE5\xE7\u0127\xEB\u0111\u27E7
dashboard-tunnel-idle = \u27E6\u0162\xFC\xF1\xF1\xEB\u013C \u015F\u0163\xE5\xF1\u0111\u0180\xFD\u27E7
dashboard-post-quantum = \u27E6\u1E54\xF6\u015F\u0163-\u024B\xFC\xE5\xF1\u0163\xFC\u0271 \xEB\xF1\xE7\u0155\xFD\u1E55\u0163\xEF\xF6\xF1\u27E7
dashboard-vpn-on = \u27E6\u1E7C\u1E54\xD1 \xF6\xF1\u27E7
dashboard-vpn-off = \u27E6\u1E7C\u1E54\xD1 \xF6\u0192\u0192\u27E7
dashboard-vpn-title = \u27E6\u1E7C\u1E54\xD1 \xE5\xF1\u0111 \xF6\u1E7D\xEB\u0155\u013C\xE5\xFD \xE7\xF6\xF1\u0163\u0155\xF6\u013C\u015F\u27E7
dashboard-vpn-intro = \u27E6\u0162\xF6\u011D\u011D\u013C\xEB \u0163\u0127\xEB \xF6\u1E7D\xEB\u0155\u013C\xE5\xFD \u0163\xFC\xF1\xF1\xEB\u013C \xE5\xF1\u0111 \xE7\u0127\xF6\xF6\u015F\xEB \u0127\xF6\u0175 \u0163\u0155\xE5\u0192\u0192\xEF\xE7 \xEF\u015F \u0155\xF6\xFC\u0163\xEB\u0111. \xC7\u0127\xE5\xF1\u011D\xEB\u015F \xE5\u0155\xEB \u1E55\u013C\xE5\xF1\xF1\xEB\u0111 \xE5\xF1\u0111 \u0155\xEB\u024B\xFC\xEF\u0155\xEB \xE7\xF6\xF1\u0192\xEF\u0155\u0271\xE5\u0163\xEF\xF6\xF1 \u0180\xEB\u0192\xF6\u0155\xEB \xE5\u1E55\u1E55\u013C\xFD.\u27E7
dashboard-vpn-enable = \u27E6\xD6\u1E7D\xEB\u0155\u013C\xE5\xFD \u1E7C\u1E54\xD1 \xEB\xF1\xE5\u0180\u013C\xEB\u0111\u27E7
dashboard-vpn-enable-hint = \u27E6\u0154\xF6\xFC\u0163\xEB\u015F \u015F\xFC\u1E55\u1E55\xF6\u0155\u0163\xEB\u0111 \u0163\u0155\xE5\u0192\u0192\xEF\xE7 \u0163\u0127\u0155\xF6\xFC\u011D\u0127 \u0163\u0127\xEB \xEB\xF1\xE7\u0155\xFD\u1E55\u0163\xEB\u0111 \u1E55\xEB\xEB\u0155 \xF6\u1E7D\xEB\u0155\u013C\xE5\xFD.\u27E7
dashboard-vpn-routing-mode = \u27E6\u0154\xF6\xFC\u0163\xEF\xF1\u011D \u0271\xF6\u0111\xEB\u27E7
dashboard-vpn-split = \u27E6\u015E\u1E55\u013C\xEF\u0163 \u0163\xFC\xF1\xF1\xEB\u013C\u27E7
dashboard-vpn-full = \u27E6\u0191\xFC\u013C\u013C \u0163\xFC\xF1\xF1\xEB\u013C\u27E7
dashboard-vpn-exit-node = \u27E6\xCB\u1E8B\xEF\u0163 \xF1\xF6\u0111\xEB\u27E7
dashboard-vpn-exit-auto = \u27E6\xC5\xFC\u0163\xF6\u0271\xE5\u0163\xEF\xE7 (\u0180\xEB\u015F\u0163 \u1E55\xE5\u0163\u0127)\u27E7
dashboard-vpn-exit-note = \u27E6\xC7h\xF6\xF6\u015F\xEB \xE5 \xE7\xF6\xF1\u0163\xE5\xE7\u0163 \u0175\xEF\u0163\u0127 \xE5 \u0137\xF1\xF6\u0175\xF1 \u0271\xEB\u015F\u0127 \xEB\xF1\u0111\u1E55\xF6\xEF\xF1\u0163 \xE5\u015F \u0163\u0127\xEB VPN \xEB\u1E8B\xEF\u0163 \xF1\xF6\u0111\xEB, \xF6\u0155 \u013C\xEB\xE5\u1E7D\xEB \xC5\xFC\u0163\xF6 \u0163\xF6 \u013C\xEB\u0163 \u0163\u0127\xEB \u0111\xE5\xEB\u0271\xF6\xF1 \xE7\u0127\xF6\xF6\u015F\xEB.\u27E7
dashboard-vpn-dns-mode = \u27E6\u0110\xD1\u015E \u0271\xF6\u0111\xEB\u27E7
dashboard-vpn-dns-disabled = \u27E6\u0162\xFC\xF1\xF1\xEB\u013C \u0110\xD1\u015E \u0111\xEF\u015F\xE5\u0180\u013C\xEB\u0111\u27E7
dashboard-vpn-dns-local = \u27E6\u013B\xF6\xE7\xE5\u013C \u015F\u1E55\u013C\xEF\u0163 \u0110\xD1\u015E\u27E7
dashboard-vpn-dns-remote = \u27E6\u0154\xEB\u0271\xF6\u0163\xEB \u0163\xFC\xF1\xF1\xEB\u013C \u0110\xD1\u015E\u27E7
dashboard-vpn-dns-disabled-note = \u27E6\u0162\xFC\xF1\xF1\xEB\u013C \u0110\xD1\u015E \xEF\u015F \u0111\xEF\u015F\xE5\u0180\u013C\xEB\u0111, \u015F\xF6 \u0110\xD1\u015E q\xFB\xEB\u0157\xEF\xEB\u015F \xE7\xE5\xF1 \u0180\xFD\xFE\xE5\u015F\u015F \u0163\u0125\xEB \u1E7C\xDE\xD1. \xC7\u0125\xF6\xF6\u015F\xEB \u013C\xF6\xE7\xE5\u013C \xF6\u0157 \u0157\xEB\u0271\xF6\u0163\xEB \u0163\xFC\xF1\xF1\xEB\u013C \u0110\xD1\u015E.\u27E7
dashboard-vpn-kill-switch = \u27E6\u0136\xEF\u013C\u013C \u015F\u0175\xEF\u0163\xE7\u0127 / \u0192\xEF\u0155\xEB\u0175\xE5\u013C\u013C \u0180\u013C\xF6\xE7\u0137\u27E7
dashboard-vpn-firewall-note = \u27E6\u0181\u013C\xF6\xE7\u0137\u015F \xF1\xF6\xF1-\u0163\xFC\xF1\xF1\xEB\u013C \u0163\u0155\xE5\u0192\u0192\xEF\xE7 \u0175\u0127\xEF\u013C\xEB \u0163\u0127\xEB \u0163\xFC\xF1\xF1\xEB\u013C \xEF\u015F \u0111\xF6\u0175\xF1.\u27E7
dashboard-vpn-routes = \u27E6\xC5\u013C\u013C\xF6\u0175\xEB\u0111 \u0155\xF6\xFC\u0163\xEB\u015F\u27E7
dashboard-vpn-routes-placeholder = \u27E6\xC7\xCF\u0110\u0154\u015F \u015F\xEB\u1E55\xE5\u0155\xE5\u0163\xEB\u0111 \u0180\xFD \xE7\xF6\u0271\u0271\xE5\u015F, \xEB.\u011D. 10.0.0.0/8\u27E7
dashboard-vpn-routes-note = \u27E6\xD6\u1E7D\xEB\u0155\u013C\xE5\xFD \xF6\u0155 \u015F\u1E55\u013C\xEF\u0163 \u1E55\u0155\xEB\u0192\xEF\u1E8B\xEB\u015F \xF6\xF1\u013C\xFD. \u0110\xEB\u0192\xE5\xFC\u013C\u0163 \u0155\xF6\xFC\u0163\xEB\u015F \u013C\xEF\u0137\xEB 0.0.0.0/0 \xF6\u0155 ::/0 \xE5\u0155\xEB \xF1\xF6\u0163 \xE5\u013C\u013C\xF6\u0175\xEB\u0111; \xFC\u015F\xEB \u0192\xFC\u013C\u013C \u0163\xFC\xF1\xF1\xEB\u013C \xEF\xF1\u015F\u0163\xEB\xE5\u0111.\u27E7
dashboard-vpn-routes-default-route = \u27E6\u0110\xEB\u0192\xE5\xFC\u013C\u0163 \u0155\xF6\xFC\u0163\xEB { $route } \xEF\u015F \xF1\xF6\u0163 \xE5\u013C\u013C\xF6\u0175\xEB\u0111 \xEF\xF1 \xE5\u013C\u013C\xF6\u0175\xEB\u0111 \u0155\xF6\xFC\u0163\xEB\u015F. \xDC\u015F\xEB \u0192\xFC\u013C\u013C \u0163\xFC\xF1\xF1\xEB\u013C \xEF\xF1\u015F\u0163\xEB\xE5\u0111.\u27E7
dashboard-vpn-plan = \u27E6\u1E54\u013C\xE5\xF1 \u1E7C\u1E54\xD1 \xE7\u0127\xE5\xF1\u011D\xEB\u015F\u27E7
dashboard-planning = \u27E6\u1E54\u013C\xE5\xF1\xF1\xEF\xF1\u011D\u2026\u27E7
dashboard-applying = \u27E6\xC5\u1E55\u1E55\u013C\xFD\xEF\xF1\u011D\u2026\u27E7
dashboard-vpn-apply = \u27E6\xC5\u1E55\u1E55\u013C\xFD \u1E7C\u1E54\xD1 \u015F\xEB\u0163\u0163\xEF\xF1\u011D\u015F\u27E7
dashboard-vpn-applied = \u27E6\u1E7C\u1E54\xD1 \u015F\xEB\u0163\u0163\xEF\xF1\u011D\u015F \xE5\u1E55\u1E55\u013C\xEF\xEB\u0111 \xE5\u0163 \u011D\xEB\xF1\xEB\u0155\xE5\u0163\xEF\xF6\xF1 { $generation }.\u27E7
dashboard-plan-summary = \u27E6\u011C\xEB\xF1\xEB\u0155\xE5\u0163\xEF\xF6\xF1 { $from } \u2192 { $to }\u27E7
dashboard-plan-empty = \u27E6\xD1\xF6 \xE7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xE5\u0163\xEF\xF6\xF1 \xE7\u0127\xE5\xF1\u011D\xEB\u015F \u0175\xF6\xFC\u013C\u0111 \u0180\xEB \u0271\xE5\u0111\xEB.\u27E7
dashboard-plan-tunnels = \u27E6\u0162\xFC\xF1\xF1\xEB\u013C\u015F \u0163\xF6\u0155\xF1 \u0111\xF6\u0175\xF1: { $tunnels }.\u27E7
dashboard-plan-ready = \u27E6\u1E7C\u1E54\xD1 \u1E55\u013C\xE5\xF1 \u0155\xEB\xE5\u0111\xFD \u0192\xF6\u0155 \u0155\xEB\u1E7D\xEF\xEB\u0175.\u27E7
dashboard-open-network = \u27E6\xD6\u1E55\xEB\xF1 \u0192\xFC\u013C\u013C \xF1\xEB\u0163\u0175\xF6\u0155\u0137 \u015F\xEB\u0163\u0163\xEF\xF1\u011D\u015F\u27E7
dashboard-diagnostics-title = \u27E6\xD1\xEB\u0163\u0175\xF6\u0155\u0137 \u0111\xEF\xE5\u011D\xF1\xF6\u015F\u0163\xEF\xE7\u015F\u27E7
dashboard-diagnostics-unavailable = \u27E6\u0110\xEF\xE5\u011D\xF1\xF6\u015F\u0163\xEF\xE7\u015F \xE5\u0155\xEB \xF1\xF6\u0163 \xE5\u1E7D\xE5\xEF\u013C\xE5\u0180\u013C\xEB \xFD\xEB\u0163. \u0154\xEB\u0192\u0155\xEB\u015F\u0127 \u0163\u0127\xEB \xF1\xF6\u0111\xEB \u015F\u0163\xE5\u0163\xFC\u015F.\u27E7
dashboard-port-status = \u27E6\u013B\xEF\u015F\u0163\xEB\xF1 \u1E55\xF6\u0155\u0163\u27E7
dashboard-port-listening = \u27E6\u013B\xEF\u015F\u0163\xEB\xF1\xEF\xF1\u011D \xF6\xF1 { $address }\u27E7
dashboard-port-unbound = \u27E6\xD1\xF6 \xDC\u0110\u1E54 \u0163\u0155\xE5\xF1\u015F\u1E55\xF6\u0155\u0163 \xEF\u015F \u0180\xF6\xFC\xF1\u0111\u27E7
dashboard-udp-peers = \u27E6{ $count } \xDC\u0110\u1E54 \u1E55\xEB\xEB\u0155\u015F\u27E7
dashboard-nat-status = \u27E6\xD1\xC5\u0162 \u0163\u0155\xE5\u1E7D\xEB\u0155\u015F\xE5\u013C\u27E7
dashboard-nat-direct = \u27E6\u0174\xF6\u0155\u0137\xEF\xF1\u011D \u0111\xEF\u0155\xEB\xE7\u0163\u013C\xFD \u0175\xEF\u0163\u0127 { $count } \u013C\xEF\u1E7D\xEB \u1E55\xE5\u0163\u0127\u015F\u27E7
dashboard-nat-relay = \u27E6\xDC\u015F\xEF\xF1\u011D \u0155\xEB\u013C\xE5\xFD \u1E55\xE5\u0163\u0127\u015F \u0192\xF6\u0155 { $count } \u1E55\xEB\xEB\u0155\u015F\u27E7
dashboard-nat-waiting = \u27E6\u0174\xE5\xEF\u0163\xEF\xF1\u011D \u0192\xF6\u0155 \xE5 \u1E55\xEB\xEB\u0155 \u0163\xF6 \xE7\xF6\xF1\xF1\xEB\xE7\u0163\u27E7
dashboard-reachability = \u27E6\u1E54\xEB\xEB\u0155 \u0155\xEB\xE5\xE7\u0127\xE5\u0180\xEF\u013C\xEF\u0163\xFD\u27E7
dashboard-reachability-no-contacts = \u27E6\xD1\xF6 \xE7\xF6\xF1\u0163\xE5\xE7\u0163\u015F \xFD\xEB\u0163. \xC7\xF6\u1E55\xFD \xFD\xF6\xFC\u0155 \u1E55\xE5\xEF\u0155\xEF\xF1\u011D \u013C\xEF\xF1\u0137 \xF6\u0155 \xE5\u0111\u0111 \xE5 \xE7\xF6\xF1\u0163\xE5\xE7\u0163 \u0163\xF6 \u015F\u0163\xE5\u0155\u0163.\u27E7
dashboard-reachability-peers = \u27E6{ $peers } \u1E55\xEB\xEB\u0155\u015F \u0155\xEB\xE5\xE7\u0127\xE5\u0180\u013C\xEB \xE5\xE7\u0155\xF6\u015F\u015F { $paths } \u1E55\xE5\u0163\u0127\u015F\u27E7
dashboard-reachability-empty = \u27E6\xD1\xF6 \u0155\xEB\xE5\xE7\u0127\xE5\u0180\u013C\xEB \u1E55\xEB\xEB\u0155\u015F \u0155\xEF\u011D\u0127\u0163 \xF1\xF6\u0175\u27E7
dashboard-open-diagnostics = \u27E6\xD6\u1E55\xEB\xF1 \u0111\xEF\xE5\u011D\xF1\xF6\u015F\u0163\xEF\xE7\u015F\u27E7
dashboard-open-setup = \u27E6\xD6\u1E55\xEB\xF1 \u015F\xEB\u0163\xFC\u1E55 \u0175\xEF\u017E\xE5\u0155\u0111\u27E7
chat-presence-online = \u27E6{ $count } \u1E55\xEB\xEB\u0155\u015F \xF6\xF1\u013C\xEF\xF1\xEB\u27E7
chat-presence-offline = \u27E6\xD1\xF6 \u1E55\xEB\xEB\u0155\u015F \xF6\xF1\u013C\xEF\xF1\xEB\u27E7
chat-typing-self = \u27E6Dr\xE5ft\xEF\xF1g \xE5 m\xEB\u015F\u015F\xE5g\xEB t\xF6 { $destination }\u2026\u27E7
chat-your-peer = \u27E6\xFD\xF6\xFC\u0155 \u1E55\xEB\xEB\u0155\u27E7
chat-search-label = \u27E6\u015E\xEB\xE5\u0155\xE7\u0127 \xE7\xF6\xF1\u1E7D\xEB\u0155\u015F\xE5\u0163\xEF\xF6\xF1 \u0127\xEF\u015F\u0163\xF6\u0155\xFD\u27E7
chat-search-placeholder = \u27E6\u015E\xEB\xE5\u0155\xE7\u0127 \u0271\xEB\u015F\u015F\xE5\u011D\xEB\u015F, \xE7\xF6\xF1\u0163\xE5\xE7\u0163\u015F, \xF6\u0155 \u013C\xEF\xF1\u0137\u015F\u27E7
chat-search-clear = \u27E6\xC7\u013C\xEB\xE5\u0155 \u015F\xEB\xE5\u0155\xE7\u0127\u27E7
chat-search-empty = \u27E6\xD1\xF6 \u0271\xEB\u015F\u015F\xE5\u011D\xEB\u015F \u0271\xE5\u0163\xE7\u0127 \xFD\xF6\xFC\u0155 \u015F\xEB\xE5\u0155\xE7\u0127.\u27E7
chat-conversations = \u27E6\xC7\xF6\xF1\u1E7D\xEB\u0155\u015F\xE5\u0163\xEF\xF6\xF1\u015F\u27E7
chat-conversations-all = \u27E6\xC5\u013C\u013C \xE7\xF6\xF1\u1E7D\xEB\u0155\u015F\xE5\u0163\xEF\xF6\xF1\u015F\u27E7
chat-open-conversation = \u27E6\xD6\u1E55\xEB\xF1 \xE7\xF6\xF1\u1E7D\xEB\u0155\u015F\xE5\u0163\xEF\xF6\xF1 \u0175\xEF\u0163\u0127 { $name }\u27E7
chat-log-label = \u27E6\u1E40\xEB\u015F\u015F\xE5\u011D\xEB \u0127\xEF\u015F\u0163\xF6\u0155\xFD\u27E7
chat-you = \u27E6\xDD\xF6\xFC\u27E7
chat-message-label = \u27E6\u1E40\xEB\u015F\u015F\xE5\u011D\xEB \u0192\u0155\xF6\u0271 { $sender }\u27E7
chat-reply = \u27E6\u0154\xEB\u1E55\u013C\xFD\u27E7
chat-reply-aria = \u27E6\u0154\xEB\u1E55\u013C\xFD \u0163\xF6 { $sender }\u27E7
chat-reply-cancel = \u27E6\xC7\xE5\xF1\xE7\xEB\u013C \u0155\xEB\u1E55\u013C\xFD\u27E7
chat-replying-to = \u27E6\u0154\xEB\u1E55\u013C\xFD\xEF\xF1\u011D \u0163\xF6: { $text }\u27E7
chat-message-fallback = \u27E6\xEB\xE5\u0155\u013C\xEF\xEB\u0155 \u0271\xEB\u015F\u015F\xE5\u011D\xEB\u27E7
chat-status-queued = \u27E6\u024A\xFC\xEB\xFC\xEB\u0111\u27E7
chat-status-sent = \u27E6\u015E\xEB\xF1\u0163\u27E7
chat-status-delivered = \u27E6\u0110\xEB\u013C\xEF\u1E7D\xEB\u0155\xEB\u0111\u27E7
chat-status-read = \u27E6\u0154\xEB\xE5\u0111\u27E7
chat-status-received = \u27E6\u0154\xEB\xE7\xEB\xEF\u1E7D\xEB\u0111\u27E7
chat-status-failed = \u27E6\u0191\xE5\xEF\u013C\xEB\u0111\u27E7
chat-composer-title = \u27E6\xD1\xEB\u0175 \u0271\xEB\u015F\u015F\xE5\u011D\xEB\u27E7
chat-file-pick = \u27E6\xC5\u0163\u0163\xE5\xE7\u0127 \u0192\xEF\u013C\xEB\u015F\u27E7
chat-dropzone = \u27E6\u0110\u0155\xE5\u011D \xE5\xF1\u0111 \u0111\u0155\xF6\u1E55 \u0192\xEF\u013C\xEB\u015F \u0127\xEB\u0155\xEB, \xF6\u0155 \u1E55\u0155\xEB\u015F\u015F \xCB\xF1\u0163\xEB\u0155 \u0163\xF6 \xE7\u0127\xF6\xF6\u015F\xEB \u0192\xEF\u013C\xEB\u015F\u27E7
chat-attachment-limit = \u27E6\xDD\xF6\xFC \xE7\xE5\xF1 \xE5\u0163\u0163\xE5\xE7\u0127 \xFC\u1E55 \u0163\xF6 8 \u0192\xEF\u013C\xEB\u015F \xE5\u0163 \xE5 \u0163\xEF\u0271\xEB.\u27E7
chat-file-too-large = \u27E6\u0162\u0127\xEF\u015F \u0192\xEF\u013C\xEB \xEB\u1E8B\xE7\xEB\xEB\u0111\u015F \u0163\u0127\xEB { $max } \xE5\u0163\u0163\xE5\xE7\u0127\u0271\xEB\xF1\u0163 \u013C\xEF\u0271\xEF\u0163.\u27E7
chat-uploading = \u27E6\xDC\u1E55\u013C\xF6\xE5\u0111\xEF\xF1\u011D { $progress }%\u27E7
chat-upload-progress = \u27E6\xDC\u1E55\u013C\xF6\xE5\u0111 \u1E55\u0155\xF6\u011D\u0155\xEB\u015F\u015F \u0192\xF6\u0155 { $name }\u27E7
chat-upload-failed = \u27E6\u0191\xEF\u013C\xEB \u015F\u0127\xE5\u0155\xEF\xF1\u011D \u0192\xE5\xEF\u013C\xEB\u0111. \xC7\u0127\xEB\xE7\u0137 \u0163\u0127\xEB \u0111\xE5\xEB\u0271\xF6\xF1 \xE7\xF6\xF1\xF1\xEB\xE7\u0163\xEF\xF6\xF1 \xE5\xF1\u0111 \u0163\u0155\xFD \xE5\u011D\xE5\xEF\xF1.\u27E7
chat-share-failed = \u27E6\u0162\u0127\xEB \u0111\xE5\xEB\u0271\xF6\xF1 \u0111\xEF\u0111 \xF1\xF6\u0163 \u0155\xEB\u0163\xFC\u0155\xF1 \xE5 \u015F\u0127\xE5\u0155\xEB \u013C\xEF\xF1\u0137.\u27E7
chat-file-shared = \u27E6{ $name } \xEF\u015F \u0155\xEB\xE5\u0111\xFD \u0163\xF6 \u015F\u0127\xE5\u0155\xEB.\u27E7
chat-attachment-remove = \u27E6\u0154\xEB\u0271\xF6\u1E7D\xEB { $name }\u27E7
chat-attachment-remove-label = \u27E6\u0154\xEB\u0271\xF6\u1E7D\xEB\u27E7
chat-copy-link = \u27E6\xC7\xF6\u1E55\xFD \u015F\u0127\xE5\u0155\xEB \u013C\xEF\xF1\u0137 \u0192\xF6\u0155 { $name }\u27E7
chat-shared-files-title = \u27E6\u015E\u0127\xE5\u0155\xEB\u0111 \u0192\xEF\u013C\xEB\u015F\u27E7
chat-image-alt = \u27E6\u1E54\u0155\xEB\u1E7D\xEF\xEB\u0175 \xF6\u0192 { $name }\u27E7
chat-unnamed-file = \u27E6\xDC\xF1\xF1\xE5\u0271\xEB\u0111 \u0192\xEF\u013C\xEB\u27E7
error-daemon-unreachable = \u27E6\xC7\xE5\xF1\xF1\xF6\u0163 \u0155\xEB\xE5\xE7\u0127 \u0163\u0127\xEB \u013C\xF6\xE7\xE5\u013C \u024B\xFC\xE5\xF1\u0163\u013C\xEF\xF1\u0137\u015F \u0111\xE5\xEB\u0271\xF6\xF1. \u015E\u0163\xE5\u0155\u0163 \xF1\xEB\u0163\u0111 \u0192\xF6\u0155 \u0163\u0127\xEF\u015F \u015F\u0163\xE5\u0163\xEB \u0111\xEF\u0155\xEB\xE7\u0163\xF6\u0155\xFD, \u0163\u0127\xEB\xF1 \u0155\xEB\u0163\u0155\xFD.\u27E7
error-session-rejected = \u27E6\u0162\u0127\xEB \u013C\xF6\xE7\xE5\u013C \u015F\xEB\u015F\u015F\xEF\xF6\xF1 \u0175\xE5\u015F \u0155\xEB\u0135\xEB\xE7\u0163\xEB\u0111. \u0154\xEB\xF6\u1E55\xEB\xF1 \u0163\u0127\xEB \u013C\xE5\xFC\xF1\xE7\u0127 \u013C\xEF\xF1\u0137 \xF6\u0155 \u0155\xEB\u015F\u0163\xE5\u0155\u0163 \xF1\xEB\u0163\u0111 \u0163\xF6 \u011D\xEB\u0163 \xE5 \u0192\u0155\xEB\u015F\u0127 \u015F\xEB\u015F\u015F\xEF\xF6\xF1.\u27E7
error-api-mismatch = \u27E6\u0162\u0127\xEB \u0111\xE5\xEB\u0271\xF6\xF1 \u0111\xF6\xEB\u015F \xF1\xF6\u0163 \xEB\u1E8B\u1E55\xF6\u015F\xEB \u0163\u0127\xEF\u015F \xE5\xE7\u0163\xEF\xF6\xF1. \xDC\u1E55\u0111\xE5\u0163\xEB \u0163\u0127\xEB \xE5\u1E55\u1E55 \xE5\xF1\u0111 \u0111\xE5\xEB\u0271\xF6\xF1 \u0163\xF6 \u0271\xE5\u0163\xE7\u0127\xEF\xF1\u011D \u1E7D\xEB\u0155\u015F\xEF\xF6\xF1\u015F.\u27E7
error-timeout = \u27E6\u0162\u0127\xEB \u0155\xEB\u024B\xFC\xEB\u015F\u0163 \u0163\xEF\u0271\xEB\u0111 \xF6\xFC\u0163. \xC7\u0127\xEB\xE7\u0137 \u0163\u0127\xE5\u0163 \u0163\u0127\xEB \u0111\xE5\xEB\u0271\xF6\xF1 \xEF\u015F \u0155\xEB\u015F\u1E55\xF6\xF1\u015F\xEF\u1E7D\xEB, \u0163\u0127\xEB\xF1 \u0163\u0155\xFD \xE5\u011D\xE5\xEF\xF1.\u27E7
error-bad-response = \u27E6\u0162\u0127\xEB \u0111\xE5\xEB\u0271\xF6\xF1 \u0155\xEB\u0163\xFC\u0155\xF1\xEB\u0111 \xE5\xF1 \xFC\xF1\u0155\xEB\xE5\u0111\xE5\u0180\u013C\xEB \u0155\xEB\u015F\u1E55\xF6\xF1\u015F\xEB. \u0154\xFC\xF1 \u0111\xEF\xE5\u011D\xF1\xF6\u015F\u0163\xEF\xE7\u015F \u0163\xF6 \xE7\u0127\xEB\xE7\u0137 \u0163\u0127\xEB \u015F\xEB\u0155\u1E7D\xEF\xE7\xEB \u1E7D\xEB\u0155\u015F\xEF\xF6\xF1.\u27E7
error-permission = \u27E6\u1E54\xEB\u0155\u0271\xEF\u015F\u015F\xEF\xF6\xF1 \u0111\xEB\xF1\xEF\xEB\u0111. \xC7\u0127\xEB\xE7\u0137 \u0163\u0127\xEB \u015F\u0163\xE5\u0163\xEB \u0111\xEF\u0155\xEB\xE7\u0163\xF6\u0155\xFD \xF6\u0175\xF1\xEB\u0155\u015F\u0127\xEF\u1E55 \xE5\xF1\u0111 \u0137\xEB\xFD\u015F\u0163\xF6\u0155\xEB \xE5\xE7\xE7\xEB\u015F\u015F.\u27E7
error-generic = \u27E6\u015E\xF6\u0271\xEB\u0163\u0127\xEF\xF1\u011D \u0175\xEB\xF1\u0163 \u0175\u0155\xF6\xF1\u011D \u0175\u0127\xEF\u013C\xEB \u0163\xE5\u013C\u0137\xEF\xF1\u011D \u0163\xF6 \u0163\u0127\xEB \u0111\xE5\xEB\u0271\xF6\xF1. \xD6\u1E55\xEB\xF1 \u0111\xEF\xE5\u011D\xF1\xF6\u015F\u0163\xEF\xE7\u015F \u0192\xF6\u0155 \xE5 \u0127\xEB\xE5\u013C\u0163\u0127 \xE7\u0127\xEB\xE7\u0137 \xE5\xF1\u0111 \u0155\xEB\xE7\xEB\xF1\u0163 \u013C\xF6\u011D\u015F.\u27E7
chat-status-transmitted = \u27E6Tr\xE5\xF1\u015Fm\xEFtt\xEBd\u27E7
chat-status-relay-queued = \u27E6R\xEBl\xE5\xFD q\xFC\xEB\xFC\xEBd\u27E7
chat-status-expired = \u27E6\xCBxp\xEFr\xEBd\u27E7
deep-link-contact-loaded = \u27E6P\xE5\xEFr\xEF\xF1g l\xEF\xF1k l\xF6\xE5d\xEBd. R\xEBv\xEF\xEBw th\xEB \xF1\xE5m\xEB \xE5\xF1d \xE5dd th\xEB \xE7\xF6\xF1t\xE5\xE7t.\u27E7
deep-link-invalid-contact = \u27E6Th\xEF\u015F p\xE5\xEFr\xEF\xF1g l\xEF\xF1k \xEF\u015F \xEF\xF1v\xE5l\xEFd \xF6r m\xE5lf\xF6rm\xEBd.\u27E7
deep-link-share-loaded = \u27E6\u015Eh\xE5r\xEB l\xEF\xF1k l\xF6\xE5d\xEBd f\xF6r { $id }.\u27E7
validation-contact-endpoint = \u27E6P\xE5\xEFr\xEF\xF1g l\xEF\xF1k \xEB\xF1dp\xF6\xEF\xF1t m\xFC\u015Ft b\xEB \xE5 32-\xE7h\xE5r\xE5\xE7t\xEBr l\xF6w\xEBr\xE7\xE5\u015F\xEB h\xEBx m\xEB\u015Fh \xEFd\xEB\xF1t\xEFf\xEF\xEBr.\u27E7
chat-file-endpoint-missing = \u27E6Th\xEF\u015F \xE7\xF6\xF1t\xE5\xE7t h\xE5\u015F \xF1\xF6 m\xEB\u015Fh \xEB\xF1dp\xF6\xEF\xF1t \xFD\xEBt. \xC5dd th\xEB \xE7\xF6\xF1t\xE5\xE7t fr\xF6m \xE5 fr\xEB\u015Fh p\xE5\xEFr\xEF\xF1g l\xEF\xF1k \xF6r QR \xE7\xF6d\xEB th\xE5t \xEF\xF1\xE7l\xFCd\xEB\u015F th\xEB \xEB\xF1dp\xF6\xEF\xF1t, th\xEB\xF1 \u015F\xEB\xF1d th\xEB f\xEFl\xEB.\u27E7
chat-transfer-progress = \u27E6Tr\xE5\xF1\u015Ff\xEBrr\xEF\xF1g { $progress }%\u27E7
chat-file-ready = \u27E6R\xEB\xE5d\xFD t\xF6 \u015F\xEB\xF1d\u27E7
chat-file-link-label = \u27E6\u015Eh\xE5r\xEBd f\xEFl\xEB { $name }\u27E7
chat-file-preview-loading = \u27E6L\xF6\xE5d\xEF\xF1g f\xEFl\xEB pr\xEBv\xEF\xEBw\u2026\u27E7
chat-file-preview-failed = \u27E6Th\xEB f\xEFl\xEB \xE7\xF6\xFCld \xF1\xF6t b\xEB l\xF6\xE5d\xEBd fr\xF6m th\xEF\u015F \xF1\xF6d\xEB.\u27E7
chat-file-preview-retry = \u27E6R\xEBtr\xFD\u27E7
chat-file-preview-unavailable = \u27E6\xD1\xF6 \xEF\xF1l\xEF\xF1\xEB pr\xEBv\xEF\xEBw f\xF6r th\xEF\u015F f\xEFl\xEB t\xFDp\xEB. D\xF6w\xF1l\xF6\xE5d \xEFt \xEF\xF1\u015Ft\xEB\xE5d.\u27E7
chat-file-download = \u27E6D\xF6w\xF1l\xF6\xE5d { $name }\u27E7
setup-step-network = \u27E6Network and protection\u27E7
setup-network-mode = \u27E6Network mode\u27E7
setup-network-mode-internet = \u27E6Online \u2014 NAT traversal and peer discovery\u27E7
setup-network-mode-lan = \u27E6LAN only \u2014 local mesh, no public discovery\u27E7
setup-network-mode-constrained = \u27E6Constrained \u2014 field/radio defaults\u27E7
setup-network-mode-hint = \u27E6Choose a starting profile. Preset, NAT traversal, and discovery update together and remain editable.\u27E7
setup-review-toml-hint = \u27E6The exact configuration patch is available for review. Nothing changes until you plan and confirm.\u27E7
dashboard-throughput-sampled = \u27E6Sampled from daemon byte counters\u27E7
dashboard-throughput-measuring = \u27E6Measuring\u2026\u27E7
dashboard-throughput-measuring-detail = \u27E6Waiting for a second counter sample\u27E7
dashboard-throughput-unavailable = \u27E6Throughput unavailable\u27E7
dashboard-vpn-applied-state = \u27E6Applied\u27E7
dashboard-vpn-unknown = \u27E6Unknown\u27E7
dashboard-vpn-pending-state = [Pending changes \u2014 apply to save them.]
dashboard-vpn-clean-state = \u27E6No pending VPN changes.\u27E7
dashboard-port-hint = \u27E6UDP messaging transport is bound and ready for peer frames.\u27E7
dashboard-port-unbound-hint = \u27E6Bind a messaging UDP transport in Settings or check the transport configuration.\u27E7
dashboard-nat-hint = \u27E6If peers cannot connect directly, review NAT traversal and peer discovery in Setup.\u27E7
dashboard-reachability-hint = \u27E6\u015E\u0127\xE5\u0155\xEB \xE5 \u1E55\xE5\xEF\u0155\xEF\xF1\u011D \u013C\xEF\xF1\u0137 \xF6\u0155 \xE5\u0111\u0111 \xE5 \xE7\xF6\xF1\u0163\xE5\xE7\u0163 \xEF\xF1 \xC7\xF6\xF1\u0163\xE5\xE7\u0163\u015F \u0163\xF6 \u0155\xEB\xE5\xE7\u0127 \xE5 \u1E55\xEB\xEB\u0155.\u27E7
chat-contact-online = \u27E6Online\u27E7
chat-contact-offline = \u27E6Offline\u27E7
chat-contact-unknown = \u27E6Presence unknown\u27E7
chat-transfer-complete = \u27E6Transfer complete\u27E7
pairing-accept-title = \u27E6Pairing link ready\u27E7
pairing-accept-intro = \u27E6Review this identity hint before adding. Pairing links are unverified hints and grant no capabilities.\u27E7
pairing-claimed-name = \u27E6Claimed name\u27E7
pairing-peer = \u27E6Peer identifier\u27E7
pairing-endpoint = \u27E6Mesh endpoint\u27E7
pairing-endpoint-present = \u27E6Included\u27E7
pairing-endpoint-missing = \u27E6Not included \u2014 request a fresh link before sharing files\u27E7
pairing-accept-button = \u27E6Add contact\u27E7
pairing-dismiss = \u27E6Dismiss\u27E7
pairing-dismissed = \u27E6Pairing link dismissed.\u27E7

nav-more = \u27E6\u1E40\xF6\u0155\xEB\u27E7
setup-advanced = \u27E6\xC5\u0111\u1E7D\xE5\xF1\xE7\xEB\u0111\u27E7
setup-network-simple-intro = \u27E6\xC7\u0127\xF6\xF6\u015F\xEB \u0127\xF6\u0175 \u0163\u0127\xEF\u015F \xF1\xF6\u0111\xEB \u015F\u0127\xF6\xFC\u013C\u0111 \xE7\xF6\xF1\xF1\xEB\xE7\u0163. \u015E\u0163\xF6\u0155\xE5\u011D\xEB, \u1E55\u0155\xEB\u015F\xEB\u0163\u015F, \xD1\xC5\u0162, \xE5\xF1\u0111 \u1E7C\u1E54\xD1 \u0111\xEB\u0163\xE5\xEF\u013C\u015F \u015F\u0163\xE5\xFD \xFC\xF1\u0111\xEB\u0155 \xC5\u0111\u1E7D\xE5\xF1\xE7\xEB\u0111.\u27E7
overview-technical-details = \u27E6\u0162\xEB\xE7\u0127\xF1\xEF\xE7\xE5\u013C \u0111\xEB\u0163\xE5\xEF\u013C\u015F\u27E7
network-plan-technical = \u27E6\u0162\xEB\xE7\u0127\xF1\xEF\xE7\xE5\u013C \xEF\u0271\u1E55\xE5\xE7\u0163\u27E7
connection-direct-help = \u27E6\xC5 \u0111\xEF\u0155\xEB\xE7\u0163 \u1E55\xE5\u0163\u0127 \u0163\xF6 \xE5 \u1E55\xEB\xEB\u0155 \xEF\u015F \xFC\u1E55.\u27E7
connection-relay-help = \u27E6\u0162\u0155\xE5\u0192\u0192\xEF\xE7 \xEF\u015F \xFC\u015F\xEF\xF1\u011D \xE5 \u0155\xEB\u013C\xE5\xFD \u0180\xEB\xE7\xE5\xFC\u015F\xEB \xE5 \u0111\xEF\u0155\xEB\xE7\u0163 \u1E55\xE5\u0163\u0127 \xEF\u015F \xF1\xF6\u0163 \xE5\u1E7D\xE5\xEF\u013C\xE5\u0180\u013C\xEB.\u27E7
connection-degraded-help = \u27E6\u0162\u0127\xEB \xF1\xF6\u0111\xEB \xEF\u015F \u0155\xEB\xE5\xE7\u0127\xE5\u0180\u013C\xEB, \u0180\xFC\u0163 \u015F\xF6\u0271\xEB \u1E55\xE5\u0163\u0127\u015F \xF6\u0155 \xE7\u0127\xEB\xE7\u0137\u015F \xF1\xEB\xEB\u0111 \xE5\u0163\u0163\xEB\xF1\u0163\xEF\xF6\xF1.\u27E7
connection-blocked-help = \u27E6\u0162\u0127\xEB \xF1\xF6\u0111\xEB \xE7\xE5\xF1\xF1\xF6\u0163 \u0155\xEB\xE5\xE7\u0127 \u1E55\xEB\xEB\u0155\u015F. \xD6\u1E55\xEB\xF1 \u0110\xEF\xE5\u011D\xF1\xF6\u015F\u0163\xEF\xE7\u015F \xF6\u0155 \xE7\u0127\xEB\xE7\u0137 \u0163\u0127\xE5\u0163 \u0163\u0127\xEB \xE5\u1E55\u1E55 \xEF\u015F \u0155\xFC\xF1\xF1\xEF\xF1\u011D.\u27E7

nav-messages = \u27E6\u1E40\xEB\u015F\u015F\xE5\u011D\xEB\u015F\u27E7
messages-title = \u27E6\u1E40\xEB\u015F\u015F\xE5\u011D\xEB\u015F\u27E7
messages-description = \u27E6\u0156\xEB\xE5\u0111 \xE5\xF1\u0111 \u015F\xEB\xF1\u0111 \xEB\xF1\xE7\u0155\xFD\u01A5\u0163\xEB\u0111 \u0271\xEB\u015F\u015F\xE5\u011D\xEB\u015F, \u0192\xEF\u013C\xEB\u015F, \xE5\xF1\u0111 \u0155\xEB\xE7\xEB\xEF\u01A5\u0163\u015F \u0175\xEF\u0163\u0127 \xEB\xE5\xE7\u0127 \xE7\xF6\xF1\u0163\xE5\xE7\u0163.\u27E7
chat-unread-count = \u27E6{ $count } \xFC\xF1\u0155\xEB\xE5\u0111\u27E7
chat-no-preview = \u27E6\xD1\xF6 \u0271\xEB\u015F\u015F\xE5\u011D\xEB\u015F \xFD\xEB\u0163\u27E7
chat-byte-count = \u27E6{ $used } / { $max } \u0180\xFD\u0163\xEB\u015F\u27E7
chat-enter-hint = \u27E6\xCB\xF1\u0163\xEB\u0155 \u015F\xEB\xF1\u0111\u015F. \u015E\u0127\xEF\u0192\u0163+\xCB\xF1\u0163\xEB\u0155 \xE5\u0111\u0111\u015F \xE5 \xF1\xEB\u0175 \u013C\xEF\xF1\xEB.\u27E7
chat-advanced = \u27E6\xC5\u0111\u1E7D\xE5\xF1\xE7\xEB\u0111\u27E7
chat-details = \u27E6\xC7\xF6\xF1\u1E7D\xEB\u0155\u015F\xE5\u0163\xEF\xF6\xF1 \u0111\xEB\u0163\xE5\xEF\u013C\u015F\u27E7
chat-details-all = \u27E6\u015E\xEB\u013C\xEB\xE7\u0163 \xE5 \xE7\xF6\xF1\u1E7D\xEB\u0155\u015F\xE5\u0163\xEF\xF6\xF1 \u0163\xF6 \u015F\xEB\xEB \u01A5\xEB\xEB\u0155, \u01A5\xE5\u0163\u0127, \xE5\xF1\u0111 \u0271\xEB\u015F\u0127 \u0111\xEB\u0163\xE5\xEF\u013C\u015F.\u27E7
chat-peer-name = \u27E6\u01A4\xEB\xEB\u0155\u27E7
chat-peer-id = \u27E6\u01A4\xEB\xEB\u0155 \xEF\u0111\xEB\xF1\u0163\xEF\u0192\xEF\xEB\u0155\u27E7
chat-peer-verified = \u27E6\u01B2\xEB\u0155\xEF\u0192\xEF\xEB\u0111 \xE7\xF6\xF1\u0163\xE5\xE7\u0163\u27E7
chat-peer-unverified = \u27E6\xDC\xF1\u1E7D\xEB\u0155\xEF\u0192\xEF\xEB\u0111 \xF6\u0155 \xFC\xF1\u0137\xF1\xF6\u0175\xF1 \u01A5\xEB\xEB\u0155\u27E7
chat-contact-presence = \u27E6\u01A4\u0155\xEB\u015F\xEB\xF1\xE7\xEB\u27E7
chat-path-rtt = \u27E6\u013B\xEF\u1E7D\xEB \u01A5\xE5\u0163\u0127 \u0156\u0162\u0162 { $value } \u0271\u015F\u27E7
chat-path-none = \u27E6\xD1\xF6 \u013C\xEF\u1E7D\xEB \u01A5\xE5\u0163\u0127 \u0156\u0162\u0162 \xFD\xEB\u0163\u27E7
chat-mesh-hops = \u27E6\u1E40\xEB\u015F\u0127 \u01A5\xE5\u0163\u0127 { $hops } \u0127\xF6\u01A5\u015F \u1E7D\xEF\xE5 { $next }\u27E7
chat-mesh-none = \u27E6\xD1\xF6 \u0271\xEB\u015F\u0127 \u01A5\xE5\u0163\u0127 \u0155\xEB\xE7\xF6\u0155\u0111\xEB\u0111 \xFD\xEB\u0163\u27E7
chat-open-contact = \u27E6\xD6\u01A5\xEB\xF1 \xE7\xF6\xF1\u0163\xE5\xE7\u0163\u27E7
chat-queue-depth = \u27E6\u01EC\xFC\xEB\xFC\xEB { $count }\u27E7
chat-airtime = \u27E6\xC5\xEF\u0155\u0163\xEF\u0271\xEB { $value }\u2030\u27E7
chat-duty-cycle-ok = \u27E6\u0110\xFC\u0163\xFD \xE7\xFD\xE7\u013C\xEB \xD6\u0136\u27E7
chat-duty-cycle-blocked = \u27E6\u0110\xFC\u0163\xFD \xE7\xFD\xE7\u013C\xEB \xEB\u1E8B\xE7\xEB\xEB\u0111\xEB\u0111\u27E7
chat-radio-status = \u27E6\u0156\xE5\u0111\xEF\xF6\u27E7
chat-settings-link = \u27E6\xD6\u01A5\xEB\xF1 \u0155\xE5\u0111\xEF\xF6 \xE5\xF1\u0111 \u0271\xEB\u015F\u015F\xE5\u011D\xEF\xF1\u011D \u015F\xEB\u0163\u0163\xEF\xF1\u011D\u015F\u27E7
diagnostics-radio-attached = \u27E6\u0156\xE5\u0111\xEF\xF6 \xE5\u0163\u0163\xE5\xE7\u0127\xEB\u0111\u27E7
diagnostics-radio-tx = \u27E6\u0156\xE5\u0111\xEF\xF6 \u0162X \u0192\u0155\xE5\u0271\xEB\u015F\u27E7
diagnostics-radio-rx = \u27E6\u0156\xE5\u0111\xEF\xF6 \u0156X \u0192\u0155\xE5\u0271\xEB\u015F\u27E7
diagnostics-radio-tx-errors = \u27E6\u0156\xE5\u0111\xEF\xF6 \u0162X \xEB\u0155\u0155\xF6\u0155\u015F\u27E7
diagnostics-radio-rx-dropped = \u27E6\u0156\xE5\u0111\xEF\xF6 \u0156X \u0111\u0155\xF6\u01A5\u01A5\xEB\u0111\u27E7
messages-too-long = \u27E6\u0162\u0127\xEF\u015F \u0271\xEB\u015F\u015F\xE5\u011D\xEB \xEB\u1E8B\xE7\xEB\xEB\u0111\u015F \u0163\u0127\xEB 64 \u0136\xEF\u0181 \u013C\xEF\u0271\xEF\u0163.\u27E7

shutdown-button = \u27E6\u015E\u0127\xFC\u0163 \u0111\xF6\u0175\xF1 \xE5\xF1\u0111 \xEB\u1E8B\xEF\u0163\u27E7
shutdown-button-aria = \u27E6\u015E\u0127\xFC\u0163 \u0111\xF6\u0175\xF1 \xE5\u013C\u013C \u024A\xFC\xE5\xF1\u0163\u013C\xEF\xF1\u0137\u015F \xE5\u1E55\u1E55\u015F \xE5\xF1\u0111 \xE7\u013C\xF6\u015F\xEB \u0163\u0127\xEF\u015F \u0163\xE5\u0180\u27E7
shutdown-button-hint = \u27E6\u015E\u0163\xF6\u1E55 \xEB\u1E7D\xEB\u0155\xFD \u0155\xFC\xF1\xF1\xEF\xF1\u011D \u024A\xFC\xE5\xF1\u0163\u013C\xEF\xF1\u0137\u015F \xE5\u1E55\u1E55, \u0155\xEB\u015F\u0163\xF6\u0155\xEB \u0127\xF6\u015F\u0163 \xF1\xEB\u0163\u0175\xF6\u0155\u0137 \u015F\u0163\xE5\u0163\xEB, \xE5\xF1\u0111 \xE7\u013C\xF6\u015F\xEB \u0163\u0127\xEF\u015F \u0163\xE5\u0180 \xE5\u0192\u0163\xEB\u0155 \u015F\u0127\xFC\u0163\u0111\xF6\u0175\xF1 \xE7\xF6\u0271\u1E55\u013C\xEB\u0163\xEB\u015F.\u27E7
shutdown-progress = \u27E6\u015E\u0127\xFC\u0163\u0163\xEF\xF1\u011D \u0111\xF6\u0175\xF1 \xE5\u013C\u013C \u024A\xFC\xE5\xF1\u0163\u013C\xEF\xF1\u0137\u015F \xE5\u1E55\u1E55\u015F\u2026\u27E7
shutdown-incomplete = \u27E6\xD1\xF6\u0163 \xE5\u013C\u013C \u024A\xFC\xE5\xF1\u0163\u013C\xEF\xF1\u0137\u015F \xE5\u1E55\u1E55\u015F \xE7\xF6\xFC\u013C\u0111 \u0180\xEB \u015F\u0163\xF6\u1E55\u1E55\xEB\u0111.\u27E7
shutdown-timeout = \u27E6\u0162\xEF\u0271\xEB\u0111 \xF6\xFC\u0163 \u0175\xE5\xEF\u0163\xEF\xF1\u011D \u0192\xF6\u0155 \u024A\xFC\xE5\xF1\u0163\u013C\xEF\xF1\u0137\u015F \xE5\u1E55\u1E55\u015F \u0163\xF6 \u015F\u0163\xF6\u1E55.\u27E7
shutdown-complete = \u27E6\xC5\u013C\u013C \u024A\xFC\xE5\xF1\u0163\u013C\xEF\xF1\u0137\u015F \xE5\u1E55\u1E55\u015F \xE5\u0155\xEB \u015F\u0127\xFC\u0163 \u0111\xF6\u0175\xF1.\u27E7
shutdown-complete-hint = \u27E6\xDD\xF6\xFC \xE7\xE5\xF1 \xE7\u013C\xF6\u015F\xEB \u0163\u0127\xEF\u015F \u0163\xE5\u0180 \xF1\xF6\u0175.\u27E7
shutdown-complete-title = \u27E6\u024A\xFC\xE5\xF1\u0163\u013C\xEF\xF1\u0137\u015F \u015F\u0127\xFC\u0163 \u0111\xF6\u0175\xF1\u27E7
diagnostics-telemetry-fields-required = \u27E6\xCB\xF1\u0163\xEB\u0155 \xE5\u0163 \u013C\xEB\xE5\u015F\u0163 \xF6\xF1\xEB \u1E55\xFC\u0180\u013C\xEF\xE7 \u0192\xEF\xEB\u013C\u0111 \u0175\u0127\xEB\xF1 \u1E55\xFC\u0180\u013C\xEF\xE7 \u1E55\xFC\u0180\u013C\xEF\xE7\xE5\u0163\xEF\xF6\xF1 \xEF\u015F \xEB\xF1\xE5\u0180\u013C\xEB\u0111.\u27E7

connection-state-explain = \u27E6\u0174\u0127\xFD \u0163\u0127\xEF\u015F \u015F\u0163\xE5\u0163\xFC\u015F\u27E7
connection-state-source = \u27E6\u0110\xEB\u0155\xEF\u1E7D\xEB\u0111 \u0192\u0155\xF6\u0271 \xE5\xE7\u0163\xEF\u1E7D\xEB \u1E55\xEB\xEB\u0155\u015F, \u013C\xEF\u1E7D\xEB \u1E55\xE5\u0163\u0127\u015F, \u0111\xFC\u0163\xFD-\xE7\xFD\xE7\u013C\xEB \xE7\xF6\u0271\u1E55\u013C\xEF\xE5\xF1\xE7\xEB, \xE5\xF1\u0111 \u0163\xFC\xF1\xF1\xEB\u013C \u015F\xEB\u0163\u0163\xEF\xF1\u011D\u015F. \xC7\u0127\xE5\xF1\u011D\xEB \u0155\xF6\xFC\u0163\xEF\xF1\u011D \xEF\xF1 \xC7\xF6\xF1\xF1\xEB\xE7\u0163 \xF6\u0155 \xD1\xEB\u0163\u0175\xF6\u0155\u0137.\u27E7
dashboard-port-bind-default = \u27E6\xDC\u015F\xEB \u0111\xEB\u0192\xE5\xFC\u013C\u0163 \xDC\u0110\u1E54 \u0163\u0155\xE5\xF1\u015F\u1E55\xF6\u0155\u0163\u27E7
dashboard-port-bind-staged = \u27E6\u0110\xEB\u0192\xE5\xFC\u013C\u0163 \xDC\u0110\u1E54 \u0163\u0155\xE5\xF1\u015F\u1E55\xF6\u0155\u0163 \u015F\u0163\xE5\u011D\xEB\u0111; \u0155\xEB\u1E7D\xEF\xEB\u0175 \xE5\xF1\u0111 \xE5\u1E55\u1E55\u013C\xFD \xEF\u0163 \xEF\xF1 \xD1\xEB\u0163\u0175\xF6\u0155\u0137 (\u0163\u0155\xE5\xF1\u015F\u1E55\xF6\u0155\u0163 \xE7\u0127\xE5\xF1\u011D\xEB\u015F \u0155\xEBq\xFC\xEF\u0155\xEB \xE5 \xF1\xEB\u0163\u0111 \u0155\xEB\u015F\u0163\xE5\u0155\u0163).\u27E7
privacy-open-settings = \u27E6\u0154\xEB\u1E7D\xEF\xEB\u0175 \xEF\xF1 \u015E\xEB\u0163\u0163\xEF\xF1\u011D\u015F\u27E7
resolver-card = \u27E6\u0154\xEB\u015F\xF6\u013C\u1E7D\xEB\u0155 \xE5\xF1\u0111 \u0110\xD1\u015E\u27E7
resolver-intro = \u27E6\xC7\xF6\xF1\u0192\xEF\u011D\xFC\u0155\xEB \u0163\u0127\xEB \u0163\xFC\xF1\xF1\xEB\u013C \u0110\xD1\u015E \u0271\xF6\u0111\xEB, \u013C\xF6\xE7\xE5\u013C \u0110\xD1\u015E \u015F\u0163\xFC\u0180, \xE5\xF1\u0111 \xFC\u1E55\u015F\u0163\u0155\xEB\xE5\u0271 \u0155\xEB\u015F\xF6\u013C\u1E7D\xEB\u0155.\u27E7
resolver-vpn-dns-mode = \u27E6\u0162\xFC\xF1\xF1\xEB\u013C \u0110\xD1\u015E \u0271\xF6\u0111\xEB\u27E7
resolver-stub-enabled = \u27E6\xCB\xF1\xE5\u0180\u013C\xEB \u013C\xF6\xE7\xE5\u013C \u0110\xD1\u015E \u015F\u0163\xFC\u0180\u27E7
resolver-stub-listen = \u27E6\u015E\u0163\xFC\u0180 \u013C\xEF\u015F\u0163\xEB\xF1 \xE5\u0111\u0111\u0155\xEB\u015F\u015F\u27E7
resolver-upstream = \u27E6\xDC\u1E55\u015F\u0163\u0155\xEB\xE5\u0271 \u0155\xEB\u015F\xF6\u013C\u1E7D\xEB\u0155\u27E7
diagnostics-confirm-repair-required = \u27E6\xC7\u0127\xEB\xE7\u0137 "\xCF \xE7\xF6\xF1\u0192\xEF\u0155\u0271 \u0111\xF6\xE7\u0163\xF6\u0155 \u0155\xEB\u1E55\xE5\xEF\u0155 \u0271\xE5\xFD \u0271\xF6\u0111\xEF\u0192\xFD \u0127\xF6\u015F\u0163 \xF1\xEB\u0163\u0175\xF6\u0155\u0137 \u015F\u0163\xE5\u0163\xEB" \u0180\xEB\u0192\xF6\u0155\xEB \u0155\xEB\u1E55\xE5\xEF\u0155\xEF\xF1\u011D.\u27E7
diagnostics-doctor-repaired = \u27E6\xD1\xEB\u0163\u0175\xF6\u0155\u0137 \u0155\xEB\u1E55\xE5\xEF\u0155 \xE7\xF6\u0271\u1E55\u013C\xEB\u0163\xEB\u0111.\u27E7
nav-workloads = [Workloads]
nav-policy-resilience = [Policy & Resilience]
section-status-desc = [Current state reported by the daemon.]
section-controls-desc = [Primary controls for this task.]
section-config-desc = [Effective configuration values and where they came from.]
section-sharing-desc = [Optional sharing and sync tools, collapsed until you need them.]
section-advanced-desc = [Lower-frequency and expert options, collapsed until opened.]
section-advanced-danger-title = [Advanced and destructive actions]
section-danger-desc = [Changes here can interrupt connectivity or undo host network state. Review carefully.]
section-workloads-desc = [Supervised transfer, site, media, and plugin workloads with lifecycle state and accounting.]
relay-section-title = [Routing, relay, and VPN]
relay-section-desc = [Understand why relay paths are used and change routing or saved profiles.]
relay-explanation = [Relay mode forwards encrypted traffic through another reachable peer when a direct path is unavailable. Allow relay paths in routing settings if you want this node to relay for others; choose the Anonymous preset or enable garlic routing for privacy routing. Existing active peers without a direct path show Relay until a direct path appears.]
relay-open-settings = [Open relay settings]
relay-controls-title = [Relay routing controls]
relay-controls-desc = [Stage relay and routing profile changes, then plan and apply them with the rest of the configuration.]
relay-profile-label = [Default routing profile]
relay-profile-hint = [Direct multipath prefers direct paths; compact spanning mesh uses relays; garlic mixnet adds privacy hops; constrained parcel serves E0 links.]
relay-allow-label = [Allow relay paths]
relay-allow-hint = [Lets traffic use relay peers when a direct path is not available and lets this node forward relay traffic.]
relay-garlic-label = [Allow garlic mixnet]
relay-garlic-hint = [Enables privacy-routed garlic paths. Requires Allow relay paths.]
relay-staged = [Relay routing staged. Plan and apply configuration to activate it.]
relay-current-state = [Current connection: { $state }]
relay-state-reason = [Why: { $reason }]
connection-reason-direct = [a direct peer path or live tunnel is available.]
connection-reason-relay = [no direct path is available, so traffic uses relay paths or an active tunnel.]
connection-reason-degraded = [duty-cycle compliance or a subsystem check needs attention.]
connection-reason-blocked = [no active peer, path, or tunnel is available.]
connection-why-title = [Why this connection state]
diagnostics-connectivity-title = [Connectivity diagnostics]
diagnostics-connectivity-desc = [Radio modem, mesh paths, constrained transfers, and fast-path tunnel counters.]
diagnostics-privacy-title = [Privacy and telemetry]
diagnostics-privacy-desc = [Review telemetry consent and whether public ingest is running. Consent is off by default and persists until revoked.]
diagnostics-support-title = [Support, leak test, and repair]
diagnostics-support-desc = [Run containment checks, inspect or repair host networking, and exchange scoped support bundles.]
diagnostics-advanced-title = [Advanced: logs, metrics, and updates]
diagnostics-advanced-desc = [Bounded logs, link budgets, aggregate metrics, probes, and signed release updates.]
connect-intent-title = [Current connection intent]
connect-intent-desc = [The daemon's active preset and derived connection state before you choose a change.]
connect-routing-card = [Routing capabilities]
connect-routing-desc = [Routing profile and relay capabilities implied by the selected preset. Review them in Network before applying.]
connect-routing-link = [Open network routing controls]
messages-inbox-title = [Inbox and conversation]
messages-inbox-desc = [Pick a conversation, read its thread, and search message history.]
messages-composer-desc = [Write a message and attach files for the selected destination.]
messages-details-desc = [Contact verification and presence for the selected conversation. Network and radio details stay on Diagnostics.]
messages-shared-files-desc = [Files sent in this session with their transfer state and share links.]
chat-shared-files-empty = [No shared files in this session yet.]
settings-section-identity-title = [Identity and node]
settings-section-identity-desc = [Node role, display name, and intent preset.]
settings-section-network-title = [Network and messaging transport]
settings-section-network-desc = [Listener ports, peer limits, discovery, UDP/radio transport, and contribution limits.]
settings-section-dns-title = [DNS and resolver]
settings-section-dns-desc = [Tunnel DNS mode, local DNS stub, upstream resolver, and DNS blocklists.]
settings-section-routing-title = [Routing, VPN, and security]
settings-section-routing-desc = [Path selection, relay and mixnet capability, VPN tunnel behavior, kill switch, and routes.]
settings-section-advanced-title = [Advanced: storage, radio, plugins, telemetry, crypto, and secrets]
settings-section-advanced-desc = [Lower-frequency settings such as storage, radio hardware, plugins, telemetry ingest, cryptography, and key handles.]
settings-staged-title = [Apply staged changes]
settings-staged-desc = [Edits stay staged here until you apply them.]
settings-staged-none = [No staged settings changes. Edit a setting above, then plan and apply.]
settings-staged-count = [{ $count } staged changes]
settings-staged-change = [{ $key }: { $old } \u2192 { $new }]
settings-staged-plan = [Plan staged changes]
settings-staged-apply = [Apply staged changes]
settings-staged-discard = [Discard staged changes]
settings-staged-discarded = [Staged settings changes discarded.]
settings-staged-open = [Review in Network]
settings-staged-plan-ready = [Staged settings plan ready. Confirm the plan before applying.]
settings-restart-required = [Requires a daemon restart]
settings-restart-hint = [This change takes effect after the daemon restarts.]
settings-staged-plan-missing = [Stage at least one setting before planning.]
settings-staged-confirm = [I reviewed the staged plan and confirm applying it.]
docs-group-start = [Getting started]
docs-group-day-to-day = [Everyday tasks]
docs-group-network = [Network and routing]
docs-group-operations = [Operations]
docs-group-reference = [Controls and reference]
routing-profile-direct-multipath = [Direct multipath (Profile A)]
routing-profile-compact-spanning-mesh = [Compact spanning mesh (Profile B)]
routing-profile-garlic-mixnet = [Garlic mixnet (Profile C)]
routing-profile-constrained-parcel = [Constrained parcel (Profile D)]
workloads-title = [Workloads]
policy-resilience-title = [Policy & Resilience]
github-link-label = [GitHub repository]
github-link-aria = [Open the quantlinks repository on GitHub]
workload-actions = [Actions]
workload-action-start = [Start]
workload-action-stop = [Stop]
workload-action-restart = [Restart]
workload-action-confirm = [I confirm start, stop, and restart actions for this workload section.]
workload-action-aria-start = [Start workload { $id }]
workload-action-aria-stop = [Stop workload { $id }]
workload-action-aria-restart = [Restart workload { $id }]
workload-action-required = [Confirm workload lifecycle actions before continuing.]
workload-action-done = [Workload { $id }: { $action } requested ({ $state }).]
workloads-other-title = [Other supervised workloads]
workloads-other-desc = [Tunnel, request, and other supervised workloads with lifecycle controls.]
transfer-start-title = [Start a transfer]
transfer-start-desc = [Send a verified resumable resource to a contact's mesh endpoint and track it here.]
transfer-destination-label = [Destination mesh endpoint]
transfer-destination-placeholder = [32-character lowercase hex endpoint id]
transfer-payload-label = [Text payload]
transfer-file-label = [Or choose a file]
transfer-start-button = [Start transfer]
transfer-start-required = [Enter a valid 32-character destination endpoint and a payload or file.]
transfer-started = [Transfer { $id } started for { $bytes } bytes.]
transfer-current-title = [Active resource transfers]
transfer-current-empty = [No resource transfers are active.]
site-host-title = [Host and share a site]
site-host-desc = [Publish a p2p:// site descriptor and share it through the local gateway at /p2p/<site>/.]
site-host-target-label = [Site path or alias]
site-host-target-placeholder = [e.g. notes or /srv/site]
site-host-label-label = [Display label (optional)]
site-host-expiry-label = [Share expiry in seconds (0 = never)]
site-host-button = [Host and create share link]
site-host-required = [Enter a site target before hosting.]
site-hosted = [Site share link created: p2p://share/{ $id }]
site-links-title = [Hosted site links]
site-links-empty = [No site share links yet.]
site-gateway-link = [Gateway URL: { $url }]
media-control-title = [Media and call controls]
media-control-desc = [Enable push-to-talk or one-way video and stage the media configuration for plan/apply.]
media-ptt-label = [Enable push-to-talk voice]
media-video-label = [Enable one-way live video]
media-fps-label = [Maximum video FPS]
media-bitrate-label = [Maximum video bitrate (bps)]
media-stage-button = [Stage media settings for review]
media-settings-staged = [Media settings staged; review and apply the configuration in Network.]
media-invalid = [Check the media FPS and bitrate values.]
chat-transport-title = [Manual transport exchange]
chat-transport-desc = [Drain queued frames or ingest supplied transport frames when automatic exchange is unavailable.]
chat-transport-max-label = [Maximum frames to drain]
chat-transport-transmit = [Transmit queued frames]
chat-transport-transmitted = [Drained { $frames } frame(s); { $remaining } remaining.]
chat-transport-frames-label = [Inbound frames JSON]
chat-transport-frames-placeholder = [[{"message_id":"msg-1","source":"alpha","destination":"beta","envelope":"e3","bytes":[]}]]
chat-transport-ingest = [Ingest frames]
chat-transport-ingested = [Accepted { $accepted }, received { $received }, relayed { $relayed }, rejected { $rejected }.]
chat-transport-invalid = [Enter a JSON array of message frames.]
media-stage-help = [Media controls stage a configuration proposal; nothing changes until the plan is confirmed and applied in Network.]
workload-actions-help = [Start, stop, and restart actions require the section confirmation checkbox and call the daemon workload supervisor.]
transfer-start-help = [Outbound resource transfers are chunked and resumable on constrained links and appear in Diagnostics resource transfers.]
site-host-help = [Site share links are local p2p:// descriptors; serve site manifests through the local gateway and control the site workload here.]
github-link-help = [The GitHub repository link opens the project source, issues, discussions, and releases in your browser.]
network-apply-card = [Apply configuration]
media-settings-applied = [Media settings applied.]

owner-access-title = \u27E6Owner approval and services\u27E7
owner-access-intro = \u27E6Applies owner-signed pairing approvals, revocations, service key enrollment, and remote invitations. The owner private key stays in the protected keystore and unlocks only with the entered passphrase.\u27E7
owner-access-passphrase = \u27E6Owner key passphrase\u27E7
owner-access-grant = \u27E6Grant (capability:kind[:resource])\u27E7
owner-access-days = \u27E6Grant lifetime in days\u27E7
owner-access-revoke-id = \u27E6Grant identifier to revoke\u27E7
owner-access-mailbox = \u27E6Service mailbox\u27E7
owner-access-endpoint = \u27E6Remote listen or invitation endpoint\u27E7
owner-access-refresh = \u27E6Refresh status\u27E7
owner-access-pending = \u27E6Pending pairing requests\u27E7
owner-access-pending-loaded = \u27E6Pending requests refreshed\u27E7
owner-access-approve = \u27E6Approve pairing\u27E7
owner-access-deny = \u27E6Deny\u27E7
owner-access-services = \u27E6List service keys\u27E7
owner-access-remote-status = \u27E6Remote listener status\u27E7
owner-access-revoke = \u27E6Revoke grant\u27E7
owner-access-enroll-service = \u27E6Enroll service key\u27E7
owner-access-invite = \u27E6Create remote invitation\u27E7
owner-access-enable-remote = \u27E6Enable remote listener\u27E7
owner-access-disable-remote = \u27E6Disable remote listener\u27E7
`},Xt=`# Quantlinks app guide

This guide is pinned to the running UI build. Every control links to the section
that describes its effect and authority.

## Overview {#overview}

The Overview shows the advertised node role, active preset, derived connection
state (Direct, Relay, Degraded, or Blocked), and active peers. Configuration
generation, envelope, queue depth, airtime utilization, suite id/state,
contact-window state, duty-cycle compliance, and policy provenance sit under
**Technical details**. The per-path throughput/RTT table is derived from the
push event stream; Refresh reloads live state from the local API.

A **Connection dashboard** summarizes connection state, active peers, live
latency, Tx/Rx throughput, encryption health, tunnel attachment, and quick VPN
controls (overlay toggle, split vs. full tunnel, DNS mode, route list, and the
kill-switch/firewall block) plus port, NAT, and reachability diagnostics with
plain-language hints. Tx/Rx rates are derived client-side from deltas of
daemon-owned byte counters and show a measuring state until a second sample is
available. The exit-node preference selects a contact with a known mesh
endpoint (or Auto to let the daemon choose) and is applied directly when you
select **Apply VPN settings**. The VPN card shows the currently applied
settings and flags unsaved changes until applied. Dashboard metrics refresh
automatically while the window is visible and idle. The **setup guide** shows up to four first-run
steps derived from live state:
finish guided setup, run a connection check, add a contact, and send a first
message. Hiding the checklist does not skip the guided setup wizard. The
preference is stored locally in this client. **Check connection** runs only read-only calls (status, config
explain, doctor inspect, leak test, and diagnostics) and lists suite, duty
cycle, doctor, leak test, peer/path, telemetry, and routing findings with links
to the relevant surface. It never repairs or changes anything. The **Privacy
and sharing summary** is read-only and links to existing controls for
telemetry, kill switch, routing profile, DHT, resolver, and support sharing.

Daemon roles restrict which surfaces are valid; see the roles table in the
website documentation. \`HeadlessRelay\` and \`Appliance\` nodes expose relay
administration without a user identity, and \`FieldRelay\` nodes are restricted
to the E0 parcel plane.

## Guided setup {#setup}

The **Guided setup** surface is a three-step first-run wizard: node identity,
network and protection, and review and connect, followed by a completion card.
It uses smart defaults tuned for 10 Gbps fiber (fast-transfer preset, automatic
NAT traversal via relay-assisted paths, and peer discovery) while keeping every
value editable. The identity step shows the daemon-reported local identity and
encryption suite and lets you choose a display name. Canonical daemon-managed
keystore references (\`keystore:node\` and \`keystore:user\`) stay under
**Advanced**; the wizard never creates keys and raw private keys never
enter the renderer or configuration. The network step asks for a network mode
(online, LAN-only, or constrained) and whether to enable the VPN. Storage path,
preset, NAT, discovery, split or full tunnel, DNS mode, kill switch, and
exit-node preference stay under **Advanced**. The review step summarizes the
choices in plain language, keeps the exact TOML patch under an optional Advanced
disclosure, and applies directly with **Apply and connect** without a separate
plan or confirmation step. On success it saves a non-secret
"Guided setup" connection profile, runs the read-only connection check, and
shows your \`p2p://contact\` pairing link with a scannable QR code plus shortcuts
to chat, the dashboard, and contacts. Draft progress is stored locally so a
closed window resumes at the same step, and validation, loading, and error
states explain what to fix.

## Connect {#connect}

The current connection intent section summarizes the active preset, derived
connection state, active peers, and the plain-language reason for that state.
Presets are intent-level profiles: Fast transfer, Private browse, Anonymous,
LAN mesh, Field, and Deep space. Each selection updates its protection and
exposure explainer and applies immediately through the local API using the
expected generation and an idempotency key. Errors are shown in the notice or
error region; there is no separate plan or confirmation step.

Open **Messages** to send and read chat. Connect keeps intent presets, the
offline pause control, and a shortcut to Messages.

Transport settings in \`[messaging]\` (\`udp_bind\`, \`udp_peers\`, \`bridge_radio\`,
\`poll_interval_ms\`, \`max_frames_per_poll\`) and \`[store_forward]\` (location,
quota, entry cap, expiry, sneakernet caps) are available from Settings with
provenance; messaging transport changes require a daemon restart. Automatic
UDP/radio frame exchange reports status in Diagnostics (\`frame-transport\`
subsystem and \`daemon_messaging_*\` metrics).

## Messages {#messages}

The **Messages** surface is an instant-messenger view organized as one
collapsible section per contact (and any unknown peer that has exchanged a
message). Each section contains that contact's complete message history,
presence/unread summary, reply context, attachments, shared files, and an
inline composer addressed to that contact. Opening a visible contact section
marks its inbound messages read and queues daemon read receipts. Unread messages
appear in the navigation badge, the new-message indicator banner, the window
title, and each conversation's unread summary; live refresh keeps those
indicators current even while another field is focused. Search filters messages
across all contact sections.

The thread groups messages by day and sender, shows timestamps and
daemon-reported delivery states (\`queued\`, \`transmitted\`, \`relay_queued\`,
\`received\`, \`delivered\`, \`read\`, \`expired\`, or \`failed\`), reply quoting, and
inline file links. Drag and drop files onto the contact's drop zone (or use
**Attach files**) to transfer them to that contact's mesh endpoint; ready
attachments are sent with the next message as \`p2p://file\` links with progress
bars, inline image/text previews on the receiving node, and download links.
Contacts added from a pairing link or QR code carry the mesh endpoint needed
for file transfer and for endpoint-addressed messaging. Messages are addressed
to the contact's endpoint identifier when known (falling back to the displayed
peer identifier), so two nodes that share the same display name still deliver
to the intended recipient and replies/receipts resolve back to the contact.
Per-contact presence is shown as **Online** when the contact's peer identifier
or mesh endpoint matches a live path event or an authenticated mesh-link
session; it is **Unknown** otherwise and is never guessed **Offline** merely
because no fast-path or mesh route exists. Broadband desktop nodes announce
themselves on the local network over UDP port 9477 and connect automatically
when a local contact's peer identifier or mesh endpoint matches the
authenticated announcement, so two paired nodes on the same LAN can message
each other without static \`udp_peers\` entries; firewalls must allow UDP 9477
and the node's UDP messaging port.

Transient notices such as status refreshes auto-dismiss after five seconds and
have an explicit dismiss button; error banners remain until dismissed or
replaced.

Each composer has a message body, attachment controls, and **Send message**.
Enter sends; Shift+Enter inserts a newline. A UTF-8 byte counter tracks the
64 KiB body limit. Expiry override in seconds (\`0\` uses \`[store_forward]
message_expiry_secs\`) stays under **Advanced**. The daemon automatically selects
E0 store-and-forward parcels for constrained/5 kbps links or a direct E1\u2013E3
stream for broadband links, learns E0 peers from inbound frames, and relays
across envelopes when a node is not the destination. Networking and radio
details stay on Diagnostics; **Manual transport exchange** lives under
**Diagnostics \u2192 Advanced**. All page sections are collapsed by default.

## Capability delegation {#delegation}

The **People** card keeps a contact address book of peer identifiers and
friendly names. You can share a \`p2p://contact\` link containing your local
endpoint identifier and name (with a scannable QR code for one-click pairing),
or open a pairing link directly (the desktop shell forwards \`p2p://\` deep links
into the app) to prefill the contact form, and add a contact from a link or raw
identifier, view your own SHA-512-derived safety number, compare a contact's
safety number, mark a contact verified/unverified, block/unblock locally, remove
it, or jump to Messages with the destination prefilled. Your safety number is
derived from your identity mesh endpoint identifier when available (otherwise
your local messaging identifier), and a contact's safety number is derived from
their saved mesh endpoint identifier when present (otherwise their peer
identifier), so a contact adding your pairing link sees the same number you
see. The setup completion card shows the same own safety number beside your
pairing link. Contact links are unverified hints and grant no capabilities;
safety-number verification is a local reminder only. Blocking refuses sends
from this UI and hides matching labels locally, but is not a network-level
block. Inbound/outbound message destination lists and history labels use
contact names when present, including messages addressed to a saved mesh
endpoint. Contacts persist in the daemon workspace store and reload in the app.

Each contact card includes a **Profile** section with a **Signed services**
list. Advertised descriptors are published by the contact as a namespaced
mutable DHT record signed with the contact's ML-DSA-87 identity key; each entry
shows the service class, label, usable locator (peer identifier, mesh endpoint,
or \`p2p://share/...\` link), verified signature, and monotonic catalog sequence.
Select **Refresh services** to refresh the local signed catalog and the cached
contact descriptors; expired descriptors are omitted. Services can include
chat, file transfer, hosted site/file share links, media calls, VPN, and plugin
hosts. A contact's signed descriptor only advertises a locator \u2014 it grants no
capability and never bypasses policy or verification.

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

Each workload table has per-row **Start**, **Stop**, and **Restart** actions
that call the daemon supervisor directly. Transfers also provides **Start a
transfer** for outbound resource transfers and an active resource-transfer
table; Sites provides **Host and share a site** for \`p2p://share/...\` site
descriptors and hosted-link controls; Media provides direct media workload
lifecycle and **Apply media settings** controls; Plugins provides install and
lifecycle actions. The same lifecycle actions remain available with
\`netctl workload-action <ID> start|stop|restart --confirm\` for CLI users.

## Network and apply {#network}

The **Saved connection profiles** card stores named, locally validated TOML
patch fragments in this client's storage. Saving uses the current Network
draft and rejects \`[secrets]\`, \`node.role\`, unknown line shapes, and oversized
input. Loading a profile fills the Network draft; click **Apply
configuration** to apply it. Deleting a profile affects only this client's
saved copy.

The Network surface shows effective network, routing, resolver, and VPN keys
with their complete provenance chain. The **Kill switch** toggle, relay
profile, relay/garlic routing checkboxes, raw **Configuration TOML patch**, and
**Apply configuration** button apply changes directly through the local API
using the current generation and an idempotency key; no separate plan or
confirmation step is required. The kill switch is bound to tunnel liveness
rather than a daemon-local refusal to forward. **Emergency stop** applies
immediately: it tears down tunnels, restores host network state, clears the
transmit queue (including an already-empty queue), and preserves identity and
regulatory ledgers. The latest applied operation handle is shown on the Network
surface. The saved connection profiles card stores locally validated TOML patch
fragments and can load them into the draft for direct apply.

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
  safe; **Repair network state** applies directly and shows health, journal
  restoration, restored generation, and orphan routes removed.

### Support bundle review and write

A support bundle is prepared as a redacted preview showing its digest,
artifacts, and redaction counts. Enter a reviewer identifier and select
**Write approved bundle**; there is no separate confirmation checkbox.
Redaction excludes key material, tokens, plaintext payloads, and peer addresses
by default. Output lands under \`<state-dir>/support-bundles/\` with a manifest.

### Signed release updates

The update workflow accepts signed manifest JSON or an allowlisted manifest URL
and a daemon-local artifact path or allowlisted artifact URL (exactly one of
each pair). **Apply update** verifies the manifest and immediately applies it
with no separate plan or confirmation step. The renderer never holds release
keys or counter-signing state; the daemon verifies signatures, channel,
anti-rollback counter, and artifact digests before touching A/B slots,
activates only after health checks, and rolls back on failure. The result card
shows activated/rolled-back status, slot, release, counters, and cause.

### Telemetry consent and ingest

**Telemetry consent** is off by default. The card shows active state, private
export/public publication selections, selected public fields, consent expiry,
and the pinned scope digest. Consent is persisted by the daemon in
\`telemetry-consent.json\`: a granted consent survives page refresh, reconnect,
and daemon restart until explicitly revoked, and the form reloads the persisted
selections instead of resetting them. Revoking writes the cleared state so it
also survives refresh and restart. Select **Grant consent** with future
consent/authorization expiry values and (for public publication) a
comma-separated public-field list; the local session performs the owner
step-up automatically with no extra confirmation checkbox. **Revoke consent**
clears persisted consent and stops future export or publication immediately. Public publication is a fixed public-safe projection,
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
with its label, short hint, description, default, constraints, effective value,
and ordered provenance layer chain. Fields are grouped into task-oriented
sections: Identity and node, Network and messaging transport, DNS and resolver,
Routing, VPN, and security, and an Advanced section (collapsed by default) for
storage, radio, plugins, telemetry, cryptography, and key handles. Editing a
field stages it in the **Apply staged changes** bar, which lists each staged
key with its old and new value and stays visible until applied or discarded.
**Apply staged changes** validates the TOML patch and applies it directly from
Settings with no separate plan or confirmation step. Messaging,
store-and-forward, radio, plugin, and telemetry fields are flagged as requiring
a daemon restart. The **All effective key provenance** table (under
Advanced) lists every effective key, value, and layer chain.

## Localization and accessibility {#localization}

Launch locales are English, French, Simplified Chinese, Arabic, Spanish, and a
pseudo-locale for layout testing. Text is externalized as Fluent messages with
named placeholders and CLDR plural and gender selectors. Dates, numbers, bytes,
RTT, and throughput use locale-aware formatting, while canonicalization and
locale-aware collation use ICU4X. Arabic switches the document to right-to-left
with bidirectional isolation, Simplified Chinese applies strict CJK line
breaking, and the launch fonts are bundled with the application.

Every control is reachable by keyboard and has an accessible name. Every titled
page section is collapsed by default and opens when its header is selected. The
skip link moves focus directly to the main surface. Primary navigation uses a left side
rail of task-oriented destinations (Overview, Contacts, Messages, Connect,
Network, Workloads, Policy & Resilience, Diagnostics, Settings, Setup, and
Docs), each with a Lucide icon and subtle motion that respects reduced-motion
preferences; legacy routes such as Transfers, Sites, Media, Plugins, Policy, and
Resilience resolve to the matching page and section. Contextual help links open
the exact pinned documentation section for that control, including options,
defaults, and effects. The header places a prominent **Shutdown and exit**
button beside the language selector; it stops all running Quantlinks apps and
closes the tab only after shutdown completes.

## Security boundary {#security}

The renderer is an unprivileged client. It holds no identity keys and speaks
only the \`net-api\` management interface through the desktop shell bridge or the
loopback web bridge. The web bridge is disabled by default, checks Host and
Origin on every request to block DNS rebinding and CSRF, never uses cookie
sessions, and requires the per-launch bearer token on every API call. The
strict Content Security Policy forbids remote code, inline script, and external
network connections. System webviews differ in rendering and accessibility and
are not treated as a memory-safety boundary. Raw tokens are consumed from the
launch URL fragment into page memory and same-tab history state so refresh keeps
the session, never placed in URLs or web storage, and never displayed.

Desktop shell behavior: the tray/menu-bar icon reflects connection state and
its tooltip summarizes connection plus host CPU/memory; system notifications
fire for degraded/blocked transitions and emergency stop completion; \`p2p://\`
links are registered to the shell. The shell accepts \`--state-dir\`, \`--role\`,
\`--session-file\`, repeatable \`--diagnostics-url NAME=URL\`, and
\`--diagnostics-smoke\`. With no state flags it uses the per-user data directory
(\`~/.local/share/quantlinks\` on Linux, \`~/Library/Application Support/quantlinks\`
on macOS, \`%LOCALAPPDATA%\\quantlinks\` on Windows), reuses a reachable node
there, and otherwise starts a bundled \`netd --role desktop\` for that directory.
Passing \`--state-dir\`, \`--role\`, or \`--session-file\` disables automatic startup
and connects only to the node you started.

## In-app documentation {#docs}

Documentation ships inside the application from versioned markdown pinned to
this build. Every control carries a contextual help link with a deep link to
its anchor, so a released interface cannot point at documentation for a
different version. The full website documentation adds feature, program,
setting, networking, content, plugin, constrained, identity, observability, and
limits guides.

## Refresh status {#control-refresh}

The **Refresh** button reloads live status, diagnostics, explanation,
workloads, messages, logs, delegations, and workspace state from the local
net-api boundary without changing configuration. Use it after external changes
or when a live sample is missing. It preserves staged settings, drafts, and
confirmation gates.

## Connection check {#control-connection-check}

**Check connection** runs read-only calls (status, config explain, doctor
inspect, leak test, and diagnostics) and reports suite, duty-cycle, doctor, leak
test, peer/path, telemetry, and routing findings. It never repairs or mutates
anything. Each finding links to the surface that owns the fix.

## Intent preset {#control-connect-preset}

The preset selector and preset buttons choose an intent-level profile: Fast
transfer, Private browse, Anonymous, LAN mesh, Field, or Deep space. Selecting
one updates the protection/exposure explainer and requests a configuration plan.
Nothing is applied until you review the typed diff, check the confirmation box,
and choose **Apply configuration**. Field and Deep space restrict live media and
TUN VPN; LAN mesh disables public discovery; Anonymous enables relay and garlic
mixnet routing.

## Revocation {#control-delegation-revoke}

**Revoke this delegation** invalidates that single pending capability request
immediately for future use. It does not display or require the raw token. The
effect preview, resource scope, expiry, and provenance chain remain visible for
audit, and revocation is scoped to the selected request only.

## Relay routing control {#control-relay}

Relay mode is selected when active peers exist but no direct path is available,
or when an active VPN tunnel has no direct peer path. The Overview and Network
pages explain the derived state and why it applies. The Network relay controls
stage three routing keys:

- \`routing.default_profile\` \u2014 choose \`direct-multipath\` (prefer direct paths),
  \`compact-spanning-mesh\` (relay-assisted mesh), \`garlic-mixnet\` (privacy hops),
  or \`constrained-parcel\` (E0 constrained links).
- \`routing.allow_relay\` \u2014 default \`false\`; allows traffic to use relay peers
  when a direct path is unavailable and allows this node to forward relay
  traffic for others.
- \`routing.allow_garlic\` \u2014 default \`false\`; enables privacy-routed garlic paths
  and requires \`routing.allow_relay = true\`.

Changing a relay control applies the matching TOML key directly. To change the
node's preset-level defaults, use Connect; to change persistent values, use
Settings.

## Kill switch {#control-kill-switch}

The **Kill switch** toggle applies \`vpn.kill_switch\` directly. When enabled,
non-tunnel traffic is blocked while the tunnel is down; the switch is bound to
tunnel liveness and repairs firewall state on reconnect. The default is
\`false\`.

## Network configuration patch {#control-network-plan}

Edit the configuration TOML patch and select **Apply configuration**. The
request carries the expected generation and an idempotency key; the daemon
validates the patch atomically and rejects stale generations instead of
overwriting newer state. There is no separate plan or confirmation step.

## Apply configuration {#control-apply-config}

**Apply configuration** submits the current configuration patch directly. On
success the notice reports the new generation, live state reloads, and staged
settings and drafts clear.

## Settings apply {#control-settings-apply}

Settings stages edits in memory and shows them in the persistent **Apply staged
changes** bar with old and new values. **Apply staged changes** builds the typed
TOML patch and applies it directly on the same page. **Discard staged
changes** clears the proposal. Restart-required entries are labelled in their
fields and in the documentation reference; applying writes the configuration,
and the daemon must restart for those keys to take effect.

## Send message {#control-message-send}

**Send message** queues the message for the selected destination, or sends it
over an active stream when available. Enter sends and Shift+Enter adds a new
line; the body limit is 64 KiB UTF-8. Ready attachments are uploaded and
included as \`p2p://file\` links. Sending requires a destination and either body
text or a ready attachment; blocked contacts are refused locally.

## Language selector {#control-locale}

The language selector switches the interface between English, French,
Simplified Chinese, Arabic, Spanish, and the pseudo-locale used for expansion
testing. Arabic switches the document to right-to-left and CJK locales apply
strict line breaking. The choice is stored locally in the browser/desktop
profile and can be overridden with the \`locale\` query parameter.

## Resolver leak test {#control-leak-test}

**Run leak test** checks kill-switch firewall state, route isolation, and
resolver scoping, then reports pass/fail with per-check detail. It is read-only
and does not change firewall, route, or DNS configuration. A failure means one
or more containment checks need review in Network or Settings.

## Doctor inspect and repair {#control-doctor}

**Inspect network state** is read-only and reports health, journal restoration,
restored generation, and orphan routes. **Repair network state** applies
directly, repairs durable host-network state, and restores firewall, resolver,
and routing state. The result is shown in the card and notice region.

## Support bundle {#control-support-bundle}

**Prepare redacted bundle** creates a preview with digest, artifacts, and
redaction counts. **Write approved bundle** requires a reviewer identifier and
matching expected digest; there is no separate review checkbox. Redaction
removes key material, tokens, plaintext payloads, and peer addresses by default.
Output goes under \`<state-dir>/support-bundles/\`.

## Signed release update {#control-release-update}

Enter either signed manifest JSON or an allowlisted manifest URL, and either a
daemon-local artifact path or an artifact URL (one of each pair, not both).
**Apply update** verifies signature, channel, anti-rollback counter, and
digests, activates the A/B slot only after health checks, and rolls back on
failure. No separate plan or confirmation step is required.

## Settings reference {#settings-reference}
Each setting below is also linked directly from its contextual help button in Settings. The section name is the task group where the control appears, followed by its TOML key, type, default, options or constraints, and effect. Apply changes from the Settings staged-changes bar; changes in messaging, store-and-forward, radio, plugins, and telemetry require a daemon restart.

## Setting \`contribution.download_limit_kbps\` {#setting-contribution-download-limit-kbps}

**Control:** \`contribution.download_limit_kbps\` in the **Network and messaging transport** section.

**Type:** number. **Default:** \`0\`.

**Effect:** Inbound traffic limit in kilobits per second (\`0\` means unlimited).

**Options and constraints:** Range: 0 to 10000000.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`contribution.storage_limit_mib\` {#setting-contribution-storage-limit-mib}

**Control:** \`contribution.storage_limit_mib\` in the **Network and messaging transport** section.

**Type:** number. **Default:** \`0\`.

**Effect:** Storage offered to store-and-forward and peer storage in MiB (\`0\` disables contribution).

**Options and constraints:** Range: 0 to 1048576.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`contribution.upload_limit_kbps\` {#setting-contribution-upload-limit-kbps}

**Control:** \`contribution.upload_limit_kbps\` in the **Network and messaging transport** section.

**Type:** number. **Default:** \`0\`.

**Effect:** Outbound traffic limit in kilobits per second (\`0\` means unlimited).

**Options and constraints:** Range: 0 to 10000000.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`crypto.require_post_quantum\` {#setting-crypto-require-post-quantum}

**Control:** \`crypto.require_post_quantum\` in the **Advanced** section (collapsed Advanced section).

**Type:** boolean. **Default:** \`true\`.

**Effect:** Require post-quantum primitives.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`crypto.rotation_months\` {#setting-crypto-rotation-months}

**Control:** \`crypto.rotation_months\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`12\`.

**Effect:** Key rotation interval in months (1-120).

**Options and constraints:** Range: 1 to 120.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`crypto.suite_floor\` {#setting-crypto-suite-floor}

**Control:** \`crypto.suite_floor\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`1\`.

**Effect:** Minimum suite ID (non-zero; policy bundles may raise but never lower it).

**Options and constraints:** Range: 1 to 65535.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`dns.stub_enabled\` {#setting-dns-stub-enabled}

**Control:** \`dns.stub_enabled\` in the **DNS and resolver** section.

**Type:** boolean. **Default:** \`false\`.

**Effect:** Enable the local UDP DNS stub/forwarder.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`dns.stub_listen\` {#setting-dns-stub-listen}

**Control:** \`dns.stub_listen\` in the **DNS and resolver** section.

**Type:** text. **Default:** \`127.0.0.1:5353\`.

**Effect:** Stub listen address (\`host:port\` or \`ip:port\`).

**Options and constraints:** Length: 3 to 255.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`dns.upstream\` {#setting-dns-upstream}

**Control:** \`dns.upstream\` in the **DNS and resolver** section.

**Type:** text. **Default:** \`null\`.

**Effect:** Optional upstream UDP DNS resolver (\`host:port\` or \`ip:port\`).

**Options and constraints:** Length: 3 to 255. Nullable; leave empty to write \`null\` where supported.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`media.max_video_bitrate_bps\` {#setting-media-max-video-bitrate-bps}

**Control:** \`media.max_video_bitrate_bps\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`500000\`.

**Effect:** Maximum video bitrate in bits per second (100,000-2,000,000).

**Options and constraints:** Range: 100000 to 2000000.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`media.max_video_fps\` {#setting-media-max-video-fps}

**Control:** \`media.max_video_fps\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`2\`.

**Effect:** Maximum video frames per second (1-5).

**Options and constraints:** Range: 1 to 5.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`media.ptt_enabled\` {#setting-media-ptt-enabled}

**Control:** \`media.ptt_enabled\` in the **Advanced** section (collapsed Advanced section).

**Type:** boolean. **Default:** \`false\`.

**Effect:** Enable push-to-talk voice.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`media.video_enabled\` {#setting-media-video-enabled}

**Control:** \`media.video_enabled\` in the **Advanced** section (collapsed Advanced section).

**Type:** boolean. **Default:** \`false\`.

**Effect:** Enable one-way live video.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`messaging.bridge_radio\` {#setting-messaging-bridge-radio}

**Control:** \`messaging.bridge_radio\` in the **Network and messaging transport** section.

**Type:** boolean. **Default:** \`true\`.

**Effect:** Automatically bridge live radio modem frames when \`[radio]\` is enabled.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`messaging.max_frames_per_poll\` {#setting-messaging-max-frames-per-poll}

**Control:** \`messaging.max_frames_per_poll\` in the **Network and messaging transport** section.

**Type:** number. **Default:** \`256\`.

**Effect:** Maximum outbound frames drained per poll pass (1-1,024).

**Options and constraints:** Range: 1 to 1024.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`messaging.poll_interval_ms\` {#setting-messaging-poll-interval-ms}

**Control:** \`messaging.poll_interval_ms\` in the **Network and messaging transport** section.

**Type:** number. **Default:** \`20\`.

**Effect:** Transport worker poll interval in milliseconds (1-5,000).

**Options and constraints:** Range: 1 to 5000.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`messaging.udp_bind\` {#setting-messaging-udp-bind}

**Control:** \`messaging.udp_bind\` in the **Network and messaging transport** section.

**Type:** text. **Default:** \`null\`.

**Effect:** Optional UDP bind address (\`host:port\` or \`ip:port\`); \`null\` uses an automatic ephemeral UDP bind.

**Options and constraints:** Length: 3 to 255. Nullable; leave empty to write \`null\` where supported.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`messaging.udp_peer_ids\` {#setting-messaging-udp-peer-ids}

**Control:** \`messaging.udp_peer_ids\` in the **Network and messaging transport** section.

**Type:** list. **Default:** \`[]\`.

**Effect:** Expected mesh \`EndpointId\` (32 hex chars) for each \`udp_peers\` entry.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`messaging.udp_peers\` {#setting-messaging-udp-peers}

**Control:** \`messaging.udp_peers\` in the **Network and messaging transport** section.

**Type:** list. **Default:** \`[]\`.

**Effect:** UDP peer endpoints (\`host:port\`) that receive outbound frames.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`network.allowed_routing_profiles\` {#setting-network-allowed-routing-profiles}

**Control:** \`network.allowed_routing_profiles\` in the **Network and messaging transport** section.

**Type:** list. **Default:** \`["direct-multipath"]\`.

**Effect:** Allowed routing profiles (non-empty, unique).

**Options and constraints:** At least 1 item(s). Items must be unique.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`network.dht_bootstrap\` {#setting-network-dht-bootstrap}

**Control:** \`network.dht_bootstrap\` in the **Network and messaging transport** section.

**Type:** list. **Default:** \`[]\`.

**Effect:** DHT bootstrap endpoints (each 1-255 bytes, no control characters).

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`network.enable_dht\` {#setting-network-enable-dht}

**Control:** \`network.enable_dht\` in the **Network and messaging transport** section.

**Type:** boolean. **Default:** \`false\`.

**Effect:** Enable DHT discovery (E2+ only).

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`network.interfaces\` {#setting-network-interfaces}

**Control:** \`network.interfaces\` in the **Network and messaging transport** section.

**Type:** list. **Default:** \`[]\`.

**Effect:** Additional mesh interfaces configured alongside the legacy \`[radio]\` modem.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`network.listen_port\` {#setting-network-listen-port}

**Control:** \`network.listen_port\` in the **Network and messaging transport** section.

**Type:** number. **Default:** \`4433\`.

**Effect:** Local listen port (0 = ephemeral).

**Options and constraints:** Range: 0 to 65535.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`network.max_peers\` {#setting-network-max-peers}

**Control:** \`network.max_peers\` in the **Network and messaging transport** section.

**Type:** number. **Default:** \`64\`.

**Effect:** Maximum connected peers (1-4096).

**Options and constraints:** Range: 1 to 4096.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`node.display_name\` {#setting-node-display-name}

**Control:** \`node.display_name\` in the **Identity and node** section.

**Type:** text. **Default:** \`null\`.

**Effect:** Optional display name (1-64 printable bytes, no control characters).

**Options and constraints:** Length: 1 to 64. Nullable; leave empty to write \`null\` where supported.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`node.link_rate_bps\` {#setting-node-link-rate-bps}

**Control:** \`node.link_rate_bps\` in the **Identity and node** section.

**Type:** number. **Default:** \`null\`.

**Effect:** Optional measured link rate in bits per second for preset validation (must be non-zero when set).

**Options and constraints:** Range: 1 to \u2014. Nullable; leave empty to write \`null\` where supported.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`node.preset\` {#setting-node-preset}

**Control:** \`node.preset\` in the **Identity and node** section.

**Type:** enum/select. **Default:** \`fast-transfer\`.

**Effect:** Intent preset.

**Options and constraints:** Allowed values: \`fast-transfer\`, \`private-browse\`, \`anonymous\`, \`lan-mesh\`, \`field\`, \`deep-space\`.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`node.role\` {#setting-node-role}

**Control:** \`node.role\` in the **Identity and node** section.

**Type:** enum/select. **Default:** \`desktop\`.

**Effect:** Node role.

**Options and constraints:** Allowed values: \`desktop\`, \`headless-relay\`, \`field-relay\`, \`appliance\`, \`ci\`.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`plugins.enabled\` {#setting-plugins-enabled}

**Control:** \`plugins.enabled\` in the **Advanced** section (collapsed Advanced section).

**Type:** boolean. **Default:** \`false\`.

**Effect:** Enable plugin runtime (not available on E0/field-relay).

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`plugins.max_disk_bytes\` {#setting-plugins-max-disk-bytes}

**Control:** \`plugins.max_disk_bytes\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`67108864\`.

**Effect:** Maximum plugin disk bytes (non-zero).

**Options and constraints:** Range: 1 to \u2014.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`plugins.max_fuel\` {#setting-plugins-max-fuel}

**Control:** \`plugins.max_fuel\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`10000000\`.

**Effect:** Maximum plugin fuel (non-zero).

**Options and constraints:** Range: 1 to \u2014.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`plugins.max_memory_bytes\` {#setting-plugins-max-memory-bytes}

**Control:** \`plugins.max_memory_bytes\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`16777216\`.

**Effect:** Maximum plugin memory bytes (1 byte to 1,073,741,824 bytes).

**Options and constraints:** Range: 1 to 1073741824.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`radio.bandwidth_khz\` {#setting-radio-bandwidth-khz}

**Control:** \`radio.bandwidth_khz\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`null\`.

**Effect:** Channel bandwidth in kHz (required when enabled).

**Options and constraints:** Range: 1 to 65535. Nullable; leave empty to write \`null\` where supported.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`radio.baud\` {#setting-radio-baud}

**Control:** \`radio.baud\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`115200\`.

**Effect:** Serial baud rate (non-zero).

**Options and constraints:** Range: 1 to \u2014.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`radio.coding_rate\` {#setting-radio-coding-rate}

**Control:** \`radio.coding_rate\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`null\`.

**Effect:** LoRa coding rate denominator (5-8 for 4/5-4/8).

**Options and constraints:** Range: 5 to 8. Nullable; leave empty to write \`null\` where supported.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`radio.device\` {#setting-radio-device}

**Control:** \`radio.device\` in the **Advanced** section (collapsed Advanced section).

**Type:** text. **Default:** \`null\`.

**Effect:** Serial device path or COM port (required when enabled).

**Options and constraints:** Length: 1 to 255. Nullable; leave empty to write \`null\` where supported.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`radio.enabled\` {#setting-radio-enabled}

**Control:** \`radio.enabled\` in the **Advanced** section (collapsed Advanced section).

**Type:** boolean. **Default:** \`false\`.

**Effect:** Enable the external radio modem.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`radio.frequency_hz\` {#setting-radio-frequency-hz}

**Control:** \`radio.frequency_hz\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`null\`.

**Effect:** Carrier frequency in Hz (required when enabled).

**Options and constraints:** Range: 1 to \u2014. Nullable; leave empty to write \`null\` where supported.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`radio.kind\` {#setting-radio-kind}

**Control:** \`radio.kind\` in the **Advanced** section (collapsed Advanced section).

**Type:** enum/select. **Default:** \`rnode\`.

**Effect:** Modem serial protocol.

**Options and constraints:** Allowed values: \`rnode\`, \`kiss\`.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`radio.mtu\` {#setting-radio-mtu}

**Control:** \`radio.mtu\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`255\`.

**Effect:** E0 payload MTU in bytes (1-255).

**Options and constraints:** Range: 1 to 255.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`radio.region_preset\` {#setting-radio-region-preset}

**Control:** \`radio.region_preset\` in the **Advanced** section (collapsed Advanced section).

**Type:** text. **Default:** \`null\`.

**Effect:** Optional regional preset used for radio parameters not set explicitly.

**Options and constraints:** Nullable; leave empty to write \`null\` where supported.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`radio.spreading_factor\` {#setting-radio-spreading-factor}

**Control:** \`radio.spreading_factor\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`null\`.

**Effect:** LoRa spreading factor (7-12).

**Options and constraints:** Range: 7 to 12. Nullable; leave empty to write \`null\` where supported.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`radio.tx_power_dbm\` {#setting-radio-tx-power-dbm}

**Control:** \`radio.tx_power_dbm\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`null\`.

**Effect:** Transmit power in dBm (-20 to 30).

**Options and constraints:** Range: -20 to 30. Nullable; leave empty to write \`null\` where supported.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`resilience.contact_plan_id\` {#setting-resilience-contact-plan-id}

**Control:** \`resilience.contact_plan_id\` in the **Advanced** section (collapsed Advanced section).

**Type:** text. **Default:** \`null\`.

**Effect:** Active contact-plan identifier (1-128 printable bytes, no control characters).

**Options and constraints:** Length: 1 to 128. Nullable; leave empty to write \`null\` where supported.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`resilience.deep_space_mode\` {#setting-resilience-deep-space-mode}

**Control:** \`resilience.deep_space_mode\` in the **Advanced** section (collapsed Advanced section).

**Type:** boolean. **Default:** \`false\`.

**Effect:** Deep-space/blackout operation mode.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`resilience.max_rtt_ms\` {#setting-resilience-max-rtt-ms}

**Control:** \`resilience.max_rtt_ms\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`2000\`.

**Effect:** Maximum tolerated RTT in milliseconds (1-600,000).

**Options and constraints:** Range: 1 to 600000.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`routing.allow_garlic\` {#setting-routing-allow-garlic}

**Control:** \`routing.allow_garlic\` in the **Routing, VPN, and security** section.

**Type:** boolean. **Default:** \`false\`.

**Effect:** Permit garlic mixnet paths (requires \`allow_relay = true\`).

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`routing.allow_relay\` {#setting-routing-allow-relay}

**Control:** \`routing.allow_relay\` in the **Routing, VPN, and security** section.

**Type:** boolean. **Default:** \`false\`.

**Effect:** Permit relay paths.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`routing.default_profile\` {#setting-routing-default-profile}

**Control:** \`routing.default_profile\` in the **Routing, VPN, and security** section.

**Type:** enum/select. **Default:** \`direct-multipath\`.

**Effect:** Default routing profile.

**Options and constraints:** Allowed values: \`direct-multipath\`, \`compact-spanning-mesh\`, \`garlic-mixnet\`, \`constrained-parcel\`.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`routing.max_hop_count\` {#setting-routing-max-hop-count}

**Control:** \`routing.max_hop_count\` in the **Routing, VPN, and security** section.

**Type:** number. **Default:** \`4\`.

**Effect:** Maximum hop count (1-32).

**Options and constraints:** Range: 1 to 32.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`secrets.node_key_handle\` {#setting-secrets-node-key-handle}

**Control:** \`secrets.node_key_handle\` in the **Advanced** section (collapsed Advanced section).

**Type:** secret handle/reference. **Default:** \`null\`.

**Effect:** Node key keystore handle.

**Options and constraints:** Nullable; leave empty to write \`null\` where supported.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`secrets.user_identity_handle\` {#setting-secrets-user-identity-handle}

**Control:** \`secrets.user_identity_handle\` in the **Advanced** section (collapsed Advanced section).

**Type:** secret handle/reference. **Default:** \`null\`.

**Effect:** User identity key keystore handle.

**Options and constraints:** Nullable; leave empty to write \`null\` where supported.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`store_forward.location\` {#setting-store-forward-location}

**Control:** \`store_forward.location\` in the **Advanced** section (collapsed Advanced section).

**Type:** text. **Default:** \`null\`.

**Effect:** Optional store-and-forward storage directory. Relative paths resolve under \`<state-dir>\`; \`null\` uses \`<state-dir>/workloads/dtn\`.

**Options and constraints:** Length: 1 to 4096. Nullable; leave empty to write \`null\` where supported.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`store_forward.max_bytes\` {#setting-store-forward-max-bytes}

**Control:** \`store_forward.max_bytes\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`67108864\`.

**Effect:** Maximum total bytes held in store-and-forward custody (1 B to 1 \`TiB\`).

**Options and constraints:** Range: 1 to 1099511627776.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`store_forward.max_entries\` {#setting-store-forward-max-entries}

**Control:** \`store_forward.max_entries\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`4096\`.

**Effect:** Maximum queued store-and-forward messages (1-1,000,000).

**Options and constraints:** Range: 1 to 1000000.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`store_forward.max_sneakernet_bundles\` {#setting-store-forward-max-sneakernet-bundles}

**Control:** \`store_forward.max_sneakernet_bundles\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`64\`.

**Effect:** Maximum stored sneakernet bundles (1-65,535).

**Options and constraints:** Range: 1 to 65535.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`store_forward.max_sneakernet_bytes\` {#setting-store-forward-max-sneakernet-bytes}

**Control:** \`store_forward.max_sneakernet_bytes\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`4194304\`.

**Effect:** Maximum total sneakernet bundle bytes (1 B to 1 \`TiB\`).

**Options and constraints:** Range: 1 to 1099511627776.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`store_forward.message_expiry_secs\` {#setting-store-forward-message-expiry-secs}

**Control:** \`store_forward.message_expiry_secs\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`2592000\`.

**Effect:** Default message expiry in seconds (1 second to 365 days).

**Options and constraints:** Range: 1 to 31536000.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`telemetry.ingest_admin_token_file\` {#setting-telemetry-ingest-admin-token-file}

**Control:** \`telemetry.ingest_admin_token_file\` in the **Advanced** section (collapsed Advanced section).

**Type:** text. **Default:** \`null\`.

**Effect:** Optional file containing the 64-hex-character ingest admin token.

**Options and constraints:** Length: 1 to 4096. Nullable; leave empty to write \`null\` where supported.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`telemetry.ingest_enabled\` {#setting-telemetry-ingest-enabled}

**Control:** \`telemetry.ingest_enabled\` in the **Advanced** section (collapsed Advanced section).

**Type:** boolean. **Default:** \`false\`.

**Effect:** Start the daemon-owned authenticated public telemetry ingest service.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`telemetry.ingest_listen\` {#setting-telemetry-ingest-listen}

**Control:** \`telemetry.ingest_listen\` in the **Advanced** section (collapsed Advanced section).

**Type:** text. **Default:** \`127.0.0.1:4319\`.

**Effect:** Ingest bind address (\`ip:port\` socket address); defaults to loopback.

**Options and constraints:** Length: 3 to 255.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`telemetry.ingest_threshold\` {#setting-telemetry-ingest-threshold}

**Control:** \`telemetry.ingest_threshold\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`2\`.

**Effect:** Minimum distinct-node cell threshold (2-10,000).

**Options and constraints:** Range: 2 to 10000.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`telemetry.ingest_window_ms\` {#setting-telemetry-ingest-window-ms}

**Control:** \`telemetry.ingest_window_ms\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`3600000\`.

**Effect:** Public aggregation window in milliseconds (1 ms to 24 hours).

**Options and constraints:** Range: 1 to 86400000.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`telemetry.public_submit_url\` {#setting-telemetry-public-submit-url}

**Control:** \`telemetry.public_submit_url\` in the **Advanced** section (collapsed Advanced section).

**Type:** text. **Default:** \`null\`.

**Effect:** Optional HTTP collector endpoint in \`host:port\` URL form used by the node-side public telemetry submission client.

**Options and constraints:** Length: 8 to 2048. Nullable; leave empty to write \`null\` where supported.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly. **Requires a daemon restart.**

## Setting \`version\` {#setting-version}

**Control:** \`version\` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** \`1\`.

**Effect:** Schema version (must be \`1\`).

**Options and constraints:** Range: 0 to \u2014.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`vpn.dns_mode\` {#setting-vpn-dns-mode}

**Control:** \`vpn.dns_mode\` in the **Routing, VPN, and security** section.

**Type:** enum/select. **Default:** \`disabled\`.

**Effect:** DNS mode.

**Options and constraints:** Allowed values: \`disabled\`, \`local-split\`, \`remote\`.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`vpn.enabled\` {#setting-vpn-enabled}

**Control:** \`vpn.enabled\` in the **Routing, VPN, and security** section.

**Type:** boolean. **Default:** \`false\`.

**Effect:** Enable VPN workload (not available on E0/field-relay).

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`vpn.exit_node\` {#setting-vpn-exit-node}

**Control:** \`vpn.exit_node\` in the **Routing, VPN, and security** section.

**Type:** text. **Default:** \`\`.

**Effect:** Preferred mesh endpoint identifier (32 lowercase hex characters) to use as the VPN exit node. Empty lets the daemon choose.

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`vpn.kill_switch\` {#setting-vpn-kill-switch}

**Control:** \`vpn.kill_switch\` in the **Routing, VPN, and security** section.

**Type:** boolean. **Default:** \`false\`.

**Effect:** Enable kill switch (bound to tunnel liveness).

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`vpn.routes\` {#setting-vpn-routes}

**Control:** \`vpn.routes\` in the **Routing, VPN, and security** section.

**Type:** list. **Default:** \`[]\`.

**Effect:** VPN route prefixes (each CIDR-like \`address/prefix\`, 1-64 bytes, no control characters).

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Setting \`vpn.split_tunnel\` {#setting-vpn-split-tunnel}

**Control:** \`vpn.split_tunnel\` in the **Routing, VPN, and security** section.

**Type:** boolean. **Default:** \`false\`.

**Effect:** Enable split tunneling (platform capability-dependent).

**Apply:** Edit the value in Settings to stage it, then select **Apply staged changes** to apply it directly.

## Telemetry consent {#control-telemetry-consent}

Telemetry consent is off by default. **Enable private export** allows local
operator export; **Enable public publication** allows the fixed public-safe
projection with the comma-separated **Public fields** list (defaults to
protocol_version, platform_family, interface_class, uptime_bucket,
peer_count_bucket, path_types, delivered_count, and dropped_count). Choose
future **Consent expires (ms)** and **Authorization expires (ms)** timestamps and
select **Grant consent**. The daemon persists
the grant in \`telemetry-consent.json\`; refreshing the page, reconnecting, or
restarting the daemon keeps the enabled selections and expiry visible until
**Revoke consent** clears the persisted state and stops future export or
publication immediately.

## Workload lifecycle actions {#control-workload-actions}

Each supervised workload section on **Workloads** has per-row **Start**, **Stop**, and **Restart** controls. Selecting one applies immediately, calls the daemon workload supervisor with an idempotency key, records the operation handle, and refreshes workload state. Use these controls for transfers, sites, media, plugins, tunnel workloads, and other supervised kinds instead of editing host services directly. The same lifecycle actions remain available through \`netctl workload-action <ID> start|stop|restart --confirm\`.

## Start a transfer {#control-start-transfer}

The **Start a transfer** panel on **Workloads \u2192 Transfers** initiates an outbound constrained resumable resource transfer. Enter the destination contact's 32-character lowercase hexadecimal mesh endpoint, then provide either a text payload or choose a file. The file is read locally in the renderer, converted to bytes, and sent through the local API; no attachment leaves the device except to the selected endpoint. On success the returned resource id and byte count are shown, and progress appears in **Active resource transfers** and **Diagnostics \u2192 Resource transfers**. For ordinary chat attachments, use **Messages** instead; both paths use the same verified resource transfer layer.

## Host and share a site {#control-host-site}

The **Host and share a site** panel on **Workloads \u2192 Sites** creates a local \`p2p://share/<id>\` descriptor for a site target path or alias and lists hosted site links with copy, preview, and delete actions. Site content must be published as signed manifests and assets for the site gateway; the panel starts/stops the supervised site workload through its lifecycle controls. Serve hosted sites through the local HTTP/3 gateway at \`/p2p/<site>/\`. Site hosting is unavailable on E0/field-relay roles.

## Media and call controls {#control-media-controls}

The **Media and call controls** panel on **Workloads \u2192 Media** applies \`media.ptt_enabled\`, \`media.video_enabled\`, \`media.max_video_fps\`, and \`media.max_video_bitrate_bps\` directly when you select **Apply media settings**, and the media workload table exposes start/stop/restart lifecycle actions. Push-to-talk voice and one-way live video are bounded desktop features; live media is rejected on E0/field-relay roles, while asynchronous voice/video notes use store-and-forward parcels. Observed media session rows show session id, kind, state, and bitrate from daemon push events.

## Manual transport exchange {#control-message-transport}

The **Manual transport exchange** section on **Messages** exposes the explicit frame hand-off path for environments where automatic UDP/radio exchange is unavailable. **Transmit queued frames** drains up to the requested number of due outbound/relay frames and reports the count and remaining queue. **Ingest frames** accepts a JSON array of message-frame objects (\`message_id\`, \`source\`, \`destination\`, \`envelope\`, and \`bytes\`) and reports accepted, received, relayed, and rejected counts. Automatic exchange remains the normal path when \`[messaging]\` transport and radio bridging are configured.

## GitHub repository {#control-github}

The left rail footer links to the quantlinks GitHub repository at
\`github.com/quantlinks/quantlinks\`. The link opens in a new browser
context with \`noopener noreferrer\`, giving direct access to source code,
issues, discussions, and releases without embedding remote content inside the
renderer.
`,Qn={$defs:{ContributionConfig:{additionalProperties:!1,description:"Bandwidth shaping and storage contribution preferences.",properties:{download_limit_kbps:{default:0,description:"Inbound traffic limit in kilobits per second (`0` means unlimited).",format:"uint32",maximum:1e7,minimum:0,type:"integer"},storage_limit_mib:{default:0,description:"Storage offered to store-and-forward and peer storage in MiB (`0` disables contribution).",format:"uint64",maximum:1048576,minimum:0,type:"integer"},upload_limit_kbps:{default:0,description:"Outbound traffic limit in kilobits per second (`0` means unlimited).",format:"uint32",maximum:1e7,minimum:0,type:"integer"}},type:"object"},CryptoConfig:{additionalProperties:!1,description:"Cryptography policy settings.",properties:{require_post_quantum:{default:!0,description:"Require post-quantum primitives.",type:"boolean"},rotation_months:{default:12,description:"Key rotation interval in months (1-120).",format:"uint32",maximum:120,minimum:1,type:"integer"},suite_floor:{default:1,description:"Minimum suite ID (non-zero; policy bundles may raise but never lower it).",format:"uint16",maximum:65535,minimum:1,type:"integer"}},type:"object"},DnsConfig:{additionalProperties:!1,description:"Local DNS stub and forwarding behavior.",properties:{stub_enabled:{default:!1,description:"Enable the local UDP DNS stub/forwarder.",type:"boolean"},stub_listen:{default:"127.0.0.1:5353",description:"Stub listen address (`host:port` or `ip:port`).",maxLength:255,minLength:3,type:"string"},upstream:{default:null,description:"Optional upstream UDP DNS resolver (`host:port` or `ip:port`).",maxLength:255,minLength:3,type:["string","null"]}},type:"object"},DnsMode:{description:"DNS mode for VPN sessions.",oneOf:[{const:"disabled",description:"No tunnel DNS.",type:"string"},{const:"local-split",description:"Local split DNS only.",type:"string"},{const:"remote",description:"Remote tunnel DNS.",type:"string"}]},MediaConfig:{additionalProperties:!1,description:"Media workload settings.",properties:{max_video_bitrate_bps:{default:5e5,description:"Maximum video bitrate in bits per second (100,000-2,000,000).",format:"uint32",maximum:2e6,minimum:1e5,type:"integer"},max_video_fps:{default:2,description:"Maximum video frames per second (1-5).",format:"uint8",maximum:5,minimum:1,type:"integer"},ptt_enabled:{default:!1,description:"Enable push-to-talk voice.",type:"boolean"},video_enabled:{default:!1,description:"Enable one-way live video.",type:"boolean"}},type:"object"},MeshInterfaceConfig:{additionalProperties:!1,description:"One additional declared mesh interface.",properties:{baud:{default:115200,description:"Optional serial baud rate for RNode/KISS interfaces.",format:"uint32",minimum:1,type:"integer"},device:{default:null,description:"Optional serial device path for RNode/KISS interfaces.",maxLength:255,minLength:1,type:["string","null"]},enabled:{default:!0,description:"Whether the interface is enabled.",type:"boolean"},kind:{$ref:"#/$defs/MeshInterfaceKindConfig",default:"udp",description:"Interface driver class."},mtu:{default:255,description:"Interface payload MTU in bytes (1-4096).",format:"uint16",maximum:4096,minimum:1,type:"integer"},name:{default:"mesh0",description:"Operator-visible interface name (1-64 printable bytes, unique).",maxLength:64,minLength:1,type:"string"},role:{$ref:"#/$defs/MeshInterfaceRoleConfig",default:"local",description:"Scoped routing role."}},type:"object"},MeshInterfaceKindConfig:{description:"Supported mesh interface driver classes.",oneOf:[{const:"rnode",description:"External `RNode` serial modem.",type:"string"},{const:"kiss",description:"KISS TNC serial modem.",type:"string"},{const:"udp",description:"Direct UDP peer transport.",type:"string"},{const:"quic",description:"Direct QUIC peer transport.",type:"string"},{const:"lan",description:"LAN discovery transport.",type:"string"},{const:"relay",description:"Relay client transport.",type:"string"}]},MeshInterfaceRoleConfig:{description:"Routing role for one mesh interface.",oneOf:[{const:"local",description:"Local segment only; never relay floods to another local segment.",type:"string"},{const:"relay",description:"Relay traffic for other mesh endpoints.",type:"string"},{const:"uplink",description:"Boundary/uplink toward another network segment.",type:"string"}]},MessagingConfig:{additionalProperties:!1,description:"Automatic live frame transport settings for cross-envelope messaging.",properties:{bridge_radio:{default:!0,description:"Automatically bridge live radio modem frames when `[radio]` is enabled.",type:"boolean"},max_frames_per_poll:{default:256,description:"Maximum outbound frames drained per poll pass (1-1,024).",format:"uint32",maximum:1024,minimum:1,type:"integer"},poll_interval_ms:{default:20,description:"Transport worker poll interval in milliseconds (1-5,000).",format:"uint64",maximum:5e3,minimum:1,type:"integer"},udp_bind:{default:null,description:"Optional UDP bind address (`host:port` or `ip:port`); `null` uses an automatic ephemeral UDP bind.",maxLength:255,minLength:3,type:["string","null"]},udp_peer_ids:{default:[],description:"Expected mesh `EndpointId` (32 hex chars) for each `udp_peers` entry.",items:{maxLength:32,minLength:32,type:"string"},type:"array"},udp_peers:{default:[],description:"UDP peer endpoints (`host:port`) that receive outbound frames.",items:{maxLength:255,minLength:3,type:"string"},type:"array"}},type:"object"},NetworkConfig:{additionalProperties:!1,description:"Network and discovery settings.",properties:{allowed_routing_profiles:{default:["direct-multipath"],description:"Allowed routing profiles (non-empty, unique).",items:{$ref:"#/$defs/RoutingProfileName"},minItems:1,type:"array",uniqueItems:!0},dht_bootstrap:{default:[],description:"DHT bootstrap endpoints (each 1-255 bytes, no control characters).",items:{maxLength:255,minLength:1,type:"string"},type:"array"},enable_dht:{default:!1,description:"Enable DHT discovery (E2+ only).",type:"boolean"},interfaces:{default:[],description:"Additional mesh interfaces configured alongside the legacy `[radio]` modem.",items:{$ref:"#/$defs/MeshInterfaceConfig"},maxItems:16,type:"array"},listen_port:{default:4433,description:"Local listen port (0 = ephemeral).",format:"uint16",maximum:65535,minimum:0,type:"integer"},max_peers:{default:64,description:"Maximum connected peers (1-4096).",format:"uint32",maximum:4096,minimum:1,type:"integer"}},type:"object"},NodeConfig:{additionalProperties:!1,description:"Node identity and intent preset settings.",properties:{display_name:{default:null,description:"Optional display name (1-64 printable bytes, no control characters).",maxLength:64,minLength:1,type:["string","null"]},link_rate_bps:{default:null,description:"Optional measured link rate in bits per second for preset validation (must be non-zero when set).",format:"uint64",minimum:1,type:["integer","null"]},preset:{$ref:"#/$defs/PresetName",default:"fast-transfer",description:"Intent preset."},role:{$ref:"#/$defs/NodeRoleName",default:"desktop",description:"Node role."}},type:"object"},NodeRoleName:{description:"Node role name serialized in TOML.",oneOf:[{const:"desktop",description:"Workstation/personal node.",type:"string"},{const:"headless-relay",description:"Server/relay appliance.",type:"string"},{const:"field-relay",description:"E0 constrained-site relay.",type:"string"},{const:"appliance",description:"Fixed-function managed node.",type:"string"},{const:"ci",description:"Ephemeral test node.",type:"string"}]},PluginsConfig:{additionalProperties:!1,description:"Plugin runtime settings.",properties:{enabled:{default:!1,description:"Enable plugin runtime (not available on E0/field-relay).",type:"boolean"},max_disk_bytes:{default:67108864,description:"Maximum plugin disk bytes (non-zero).",format:"uint64",minimum:1,type:"integer"},max_fuel:{default:1e7,description:"Maximum plugin fuel (non-zero).",format:"uint64",minimum:1,type:"integer"},max_memory_bytes:{default:16777216,description:"Maximum plugin memory bytes (1 byte to 1,073,741,824 bytes).",format:"uint64",maximum:1073741824,minimum:1,type:"integer"}},type:"object"},PresetName:{description:"Intent preset name serialized in TOML.",oneOf:[{const:"fast-transfer",description:"Fast transfer.",type:"string"},{const:"private-browse",description:"Private browse.",type:"string"},{const:"anonymous",description:"Anonymous.",type:"string"},{const:"lan-mesh",description:"LAN mesh.",type:"string"},{const:"field",description:"Field E0 preset.",type:"string"},{const:"deep-space",description:"Deep-space preset.",type:"string"}]},RadioConfig:{additionalProperties:!1,description:"External LoRa modem (USB serial `RNode` or KISS TNC) settings.",properties:{bandwidth_khz:{default:null,description:"Channel bandwidth in kHz (required when enabled).",format:"uint16",maximum:65535,minimum:1,type:["integer","null"]},baud:{default:115200,description:"Serial baud rate (non-zero).",format:"uint32",minimum:1,type:"integer"},coding_rate:{default:null,description:"LoRa coding rate denominator (5-8 for 4/5-4/8).",format:"uint8",maximum:8,minimum:5,type:["integer","null"]},device:{default:null,description:"Serial device path or COM port (required when enabled).",maxLength:255,minLength:1,type:["string","null"]},enabled:{default:!1,description:"Enable the external radio modem.",type:"boolean"},frequency_hz:{default:null,description:"Carrier frequency in Hz (required when enabled).",format:"uint32",minimum:1,type:["integer","null"]},kind:{$ref:"#/$defs/RadioKind",default:"rnode",description:"Modem serial protocol."},mtu:{default:255,description:"E0 payload MTU in bytes (1-255).",format:"uint16",maximum:255,minimum:1,type:"integer"},region_preset:{anyOf:[{$ref:"#/$defs/RadioRegionPreset"},{type:"null"}],default:null,description:"Optional regional preset used for radio parameters not set explicitly."},spreading_factor:{default:null,description:"LoRa spreading factor (7-12).",format:"uint8",maximum:12,minimum:7,type:["integer","null"]},tx_power_dbm:{default:null,description:"Transmit power in dBm (-20 to 30).",format:"int8",maximum:30,minimum:-20,type:["integer","null"]}},type:"object"},RadioKind:{description:"Radio modem protocol kind.",oneOf:[{const:"rnode",description:"`RNode` firmware serial protocol.",type:"string"},{const:"kiss",description:"KISS TNC serial protocol.",type:"string"}]},RadioRegionPreset:{description:`Regional LoRa radio presets that supply modem parameters when explicit
frequency/bandwidth/SF/CR/TX-power values are not set.`,oneOf:[{const:"us915",description:"United States 902-928 `MHz` ISM band.",type:"string"},{const:"eu868",description:"Europe 863-870 `MHz` SRD band.",type:"string"},{const:"au915",description:"Australia/New Zealand 915-928 `MHz` band.",type:"string"},{const:"as923",description:"Asia-Pacific 923 `MHz` band.",type:"string"},{const:"in865",description:"India 865-867 `MHz` band.",type:"string"},{const:"kr920",description:"Korea 920-923 `MHz` band.",type:"string"}]},ResilienceConfig:{additionalProperties:!1,description:"Resilience and contact-plan settings.",properties:{contact_plan_id:{default:null,description:"Active contact-plan identifier (1-128 printable bytes, no control characters).",maxLength:128,minLength:1,type:["string","null"]},deep_space_mode:{default:!1,description:"Deep-space/blackout operation mode.",type:"boolean"},max_rtt_ms:{default:2e3,description:"Maximum tolerated RTT in milliseconds (1-600,000).",format:"uint64",maximum:6e5,minimum:1,type:"integer"}},type:"object"},RoutingConfig:{additionalProperties:!1,description:"Routing policy settings.",properties:{allow_garlic:{default:!1,description:"Permit garlic mixnet paths (requires `allow_relay = true`).",type:"boolean"},allow_relay:{default:!1,description:"Permit relay paths.",type:"boolean"},default_profile:{$ref:"#/$defs/RoutingProfileName",default:"direct-multipath",description:"Default routing profile."},max_hop_count:{default:4,description:"Maximum hop count (1-32).",format:"uint8",maximum:32,minimum:1,type:"integer"}},type:"object"},RoutingProfileName:{description:"Routing profile name serialized in TOML.",oneOf:[{const:"direct-multipath",description:"Direct multipath (Profile A).",type:"string"},{const:"compact-spanning-mesh",description:"Compact spanning mesh (Profile B).",type:"string"},{const:"garlic-mixnet",description:"Garlic mixnet (Profile C).",type:"string"},{const:"constrained-parcel",description:"Constrained parcel (Profile D).",type:"string"}]},SecretRef:{description:"Keystore handle reference (`keystore:<handle>`); config never carries key material.",maxLength:128,minLength:10,pattern:"^keystore:[A-Za-z0-9._-]{1,119}$",type:"string"},SecretsConfig:{additionalProperties:!1,description:"Secret handle references (never key material).",properties:{node_key_handle:{anyOf:[{$ref:"#/$defs/SecretRef"},{type:"null"}],default:null,description:"Node key keystore handle."},user_identity_handle:{anyOf:[{$ref:"#/$defs/SecretRef"},{type:"null"}],default:null,description:"User identity key keystore handle."}},type:"object"},StoreForwardConfig:{additionalProperties:!1,description:"Store-and-forward custody location, quota, and message expiry settings.",properties:{location:{default:null,description:"Optional store-and-forward storage directory. Relative paths resolve\nunder `<state-dir>`; `null` uses `<state-dir>/workloads/dtn`.",maxLength:4096,minLength:1,type:["string","null"]},max_bytes:{default:67108864,description:"Maximum total bytes held in store-and-forward custody (1 B to 1 `TiB`).",format:"uint64",maximum:1099511627776,minimum:1,type:"integer"},max_entries:{default:4096,description:"Maximum queued store-and-forward messages (1-1,000,000).",format:"uint32",maximum:1e6,minimum:1,type:"integer"},max_sneakernet_bundles:{default:64,description:"Maximum stored sneakernet bundles (1-65,535).",format:"uint32",maximum:65535,minimum:1,type:"integer"},max_sneakernet_bytes:{default:4194304,description:"Maximum total sneakernet bundle bytes (1 B to 1 `TiB`).",format:"uint64",maximum:1099511627776,minimum:1,type:"integer"},message_expiry_secs:{default:2592e3,description:"Default message expiry in seconds (1 second to 365 days).",format:"uint64",maximum:31536e3,minimum:1,type:"integer"}},type:"object"},TelemetryConfig:{additionalProperties:!1,description:"Telemetry ingest and node-side public submission settings.",properties:{ingest_admin_token_file:{default:null,description:"Optional file containing the 64-hex-character ingest admin token.",maxLength:4096,minLength:1,type:["string","null"]},ingest_enabled:{default:!1,description:"Start the daemon-owned authenticated public telemetry ingest service.",type:"boolean"},ingest_listen:{default:"127.0.0.1:4319",description:"Ingest bind address (`ip:port` socket address); defaults to loopback.",maxLength:255,minLength:3,type:"string"},ingest_threshold:{default:2,description:"Minimum distinct-node cell threshold (2-10,000).",format:"uint32",maximum:1e4,minimum:2,type:"integer"},ingest_window_ms:{default:36e5,description:"Public aggregation window in milliseconds (1 ms to 24 hours).",format:"uint64",maximum:864e5,minimum:1,type:"integer"},public_submit_url:{default:null,description:"Optional HTTP collector endpoint in `host:port` URL form used by the\nnode-side public telemetry submission client.",maxLength:2048,minLength:8,type:["string","null"]}},type:"object"},VpnConfig:{additionalProperties:!1,description:"VPN and tunnel settings.",properties:{dns_mode:{$ref:"#/$defs/DnsMode",default:"disabled",description:"DNS mode."},enabled:{default:!1,description:"Enable VPN workload (not available on E0/field-relay).",type:"boolean"},exit_node:{default:"",description:`Preferred mesh endpoint identifier (32 lowercase hex characters) to use
as the VPN exit node. Empty lets the daemon choose.`,type:"string"},kill_switch:{default:!1,description:"Enable kill switch (bound to tunnel liveness).",type:"boolean"},routes:{default:[],description:"VPN route prefixes (each CIDR-like `address/prefix`, 1-64 bytes, no control characters).",items:{maxLength:64,minLength:1,type:"string"},type:"array"},split_tunnel:{default:!1,description:"Enable split tunneling (platform capability-dependent).",type:"boolean"}},type:"object"}},additionalProperties:!1,description:"Complete declarative configuration document.",properties:{contribution:{$ref:"#/$defs/ContributionConfig",default:{download_limit_kbps:0,storage_limit_mib:0,upload_limit_kbps:0},description:"Bandwidth shaping and storage contribution preferences."},crypto:{$ref:"#/$defs/CryptoConfig",default:{require_post_quantum:!0,rotation_months:12,suite_floor:1},description:"Crypto settings."},dns:{$ref:"#/$defs/DnsConfig",default:{stub_enabled:!1,stub_listen:"127.0.0.1:5353",upstream:null},description:"Local DNS stub and forwarding settings."},media:{$ref:"#/$defs/MediaConfig",default:{max_video_bitrate_bps:5e5,max_video_fps:2,ptt_enabled:!1,video_enabled:!1},description:"Media settings."},messaging:{$ref:"#/$defs/MessagingConfig",default:{bridge_radio:!0,max_frames_per_poll:256,poll_interval_ms:20,udp_bind:null,udp_peer_ids:[],udp_peers:[]},description:"Automatic live frame transport settings."},network:{$ref:"#/$defs/NetworkConfig",default:{allowed_routing_profiles:["direct-multipath"],dht_bootstrap:[],enable_dht:!1,interfaces:[],listen_port:4433,max_peers:64},description:"Network settings."},node:{$ref:"#/$defs/NodeConfig",default:{display_name:null,link_rate_bps:null,preset:"fast-transfer",role:"desktop"},description:"Node settings."},plugins:{$ref:"#/$defs/PluginsConfig",default:{enabled:!1,max_disk_bytes:67108864,max_fuel:1e7,max_memory_bytes:16777216},description:"Plugin settings."},radio:{$ref:"#/$defs/RadioConfig",default:{bandwidth_khz:null,baud:115200,coding_rate:null,device:null,enabled:!1,frequency_hz:null,kind:"rnode",mtu:255,region_preset:null,spreading_factor:null,tx_power_dbm:null},description:"External radio modem settings."},resilience:{$ref:"#/$defs/ResilienceConfig",default:{contact_plan_id:null,deep_space_mode:!1,max_rtt_ms:2e3},description:"Resilience settings."},routing:{$ref:"#/$defs/RoutingConfig",default:{allow_garlic:!1,allow_relay:!1,default_profile:"direct-multipath",max_hop_count:4},description:"Routing settings."},secrets:{$ref:"#/$defs/SecretsConfig",default:{node_key_handle:null,user_identity_handle:null},description:"Secret handle references."},store_forward:{$ref:"#/$defs/StoreForwardConfig",default:{location:null,max_bytes:67108864,max_entries:4096,max_sneakernet_bundles:64,max_sneakernet_bytes:4194304,message_expiry_secs:2592e3},description:"Store-and-forward location, storage quota, and message expiry settings."},telemetry:{$ref:"#/$defs/TelemetryConfig",default:{ingest_admin_token_file:null,ingest_enabled:!1,ingest_listen:"127.0.0.1:4319",ingest_threshold:2,ingest_window_ms:36e5,public_submit_url:null},description:"Telemetry ingest and node-side submission settings."},version:{const:1,default:1,description:"Schema version (must be `1`).",format:"uint32",minimum:0,type:"integer"},vpn:{$ref:"#/$defs/VpnConfig",default:{dns_mode:"disabled",enabled:!1,exit_node:"",kill_switch:!1,routes:[],split_tunnel:!1},description:"VPN settings."}},title:"ConfigDocument",type:"object"},Oe=[{id:"en",labelKey:"locale-en",dir:"ltr",intlLocale:"en"},{id:"fr",labelKey:"locale-fr",dir:"ltr",intlLocale:"fr"},{id:"zh-CN",labelKey:"locale-zh-CN",dir:"ltr",intlLocale:"zh-CN"},{id:"ar",labelKey:"locale-ar",dir:"rtl",intlLocale:"ar"},{id:"es",labelKey:"locale-es",dir:"ltr",intlLocale:"es"},{id:"pseudo",labelKey:"locale-pseudo",dir:"ltr",intlLocale:"en"}];var xn=class{bundle;current;numberFormats=new Map;dateFormats=new Map;relativeFormats=new Map;translations=new Map;constructor(e){this.current=Zt(e),this.bundle=es(this.current.id)}get locale(){return this.current}setLocale(e){this.current=Zt(e),this.bundle=es(this.current.id),this.numberFormats.clear(),this.dateFormats.clear(),this.relativeFormats.clear(),this.translations.clear(),document.documentElement.lang=this.current.id,document.documentElement.dir=this.current.dir,document.documentElement.dataset.cjk=this.current.id==="zh-CN"?"true":"false"}t(e,n={}){let i=Object.keys(n).length===0?e:`${e}|${JSON.stringify(n)}`,r=this.translations.get(i);if(r!==void 0)return r;let o=this.bundle.getMessage(e);if(!o)return e;let c=[],l=this.bundle.formatPattern(o.value??"",n,c);return this.translations.size<4096&&this.translations.set(i,l),l}numberFormat(e,n){let s=this.numberFormats.get(e);if(s)return s;let i=new Intl.NumberFormat(this.intlLocale(),n);return this.numberFormats.set(e,i),i}richNumber(e,n){let s=n?`rich:${JSON.stringify(n)}`:"rich";return this.numberFormat(s,n).format(e)}dateTime(e){let n="datetime",s=this.dateFormats.get(n);return s||(s=new Intl.DateTimeFormat(this.intlLocale(),{dateStyle:"medium",timeStyle:"short"}),this.dateFormats.set(n,s)),s.format(new Date(e))}dateOnly(e){let n="dateonly",s=this.dateFormats.get(n);return s||(s=new Intl.DateTimeFormat(this.intlLocale(),{dateStyle:"medium"}),this.dateFormats.set(n,s)),s.format(new Date(e))}relativeTime(e,n){let s=Math.round((e-n)/1e3),i=Math.abs(s),r="relative",o=this.relativeFormats.get(r);return o||(o=new Intl.RelativeTimeFormat(this.intlLocale(),{numeric:"auto"}),this.relativeFormats.set(r,o)),i<60?o.format(s,"second"):i<3600?o.format(Math.round(s/60),"minute"):i<86400?o.format(Math.round(s/3600),"hour"):o.format(Math.round(s/86400),"day")}bytes(e){let n=["byte","kilobyte","megabyte","gigabyte","terabyte"],s=e,i=0;for(;s>=1024&&i<n.length-1;)s/=1024,i+=1;let r=s>=10?0:1;return this.numberFormat(`bytes:${i}:${r}`,{style:"unit",unit:n[i],unitDisplay:"short",maximumFractionDigits:r}).format(s)}rtt(e){return this.numberFormat("rtt",{style:"unit",unit:"millisecond",unitDisplay:"short",maximumFractionDigits:0}).format(e)}throughput(e){return this.numberFormat("throughput",{style:"unit",unit:"megabit-per-second",unitDisplay:"short",maximumFractionDigits:1}).format(e)}percent(e){return this.numberFormat("percent",{style:"percent",maximumFractionDigits:1}).format(e/1e3)}intlLocale(){return this.current.intlLocale}};function Zt(t){return Oe.find(n=>n.id===t)??Oe[0]??{id:"en",labelKey:"locale-en",dir:"ltr",intlLocale:"en"}}function Jn(t){return Oe.some(e=>e.id===t)}function es(t){let e=new Xe(t==="pseudo"?"en":t,{useIsolating:!0,functions:{}}),n=Gn[t]??Gn.en??"",s=new Ze(n),i=e.addResource(s);return i.length>0&&console.error("Fluent catalog errors",t,i),e}function Z(t,e){let n=t.replace(/^Error:\s*/i,"").trim(),s=n.toLowerCase(),i=null;return s.includes("failed to fetch")||s.includes("networkerror")||s.includes("load failed")||s.includes("connection refused")||s.includes("econnrefused")?i="error-daemon-unreachable":s.includes("launch token")||s.includes("http 403")||s.includes("unauthorized")?i="error-session-rejected":s.includes("http 404")||s.includes("unknown local api method")?i="error-api-mismatch":s.includes("timeout")||s.includes("timed out")||s.includes("aborted")?i="error-timeout":s.includes("invalid json")||s.includes("invalid payload")?i="error-bad-response":s.includes("permission denied")||s.includes("permissionerror")?i="error-permission":(/^\s*at\s|\bat\s+\S+:\d+:\d+/.test(n)||n.includes("stack trace"))&&(i="error-generic"),i===null?n:e.t(i)}var Sn=["node","network","crypto","routing","vpn","media","plugins","resilience","radio","messaging","contribution","store_forward","secrets"];function Xa(t){return typeof t=="object"&&t!==null}function Za(){if(!Xa(Qn))throw new Error("embedded config schema is invalid");return Qn}function en(t,e){let n=t;for(let s=0;s<4;s+=1){let i=n.$ref;if(!i||!i.startsWith("#/$defs/"))break;let r=i.slice(8),o=e.$defs?.[r];if(!o)break;n=o}return n}function Ve(t){return typeof t.type=="string"?[t.type]:Array.isArray(t.type)?t.type.filter(e=>typeof e=="string"):Array.isArray(t.anyOf)?t.anyOf.flatMap(e=>Ve(e)):Array.isArray(t.oneOf)?t.oneOf.flatMap(e=>Ve(e)):[]}function ei(t,e){let n=t.anyOf??t.oneOf;if(Array.isArray(n)){let s=n.filter(i=>{let r=Ve(i);return!(r.length===1&&r[0]==="null")});if(s.length>=1&&s[0])return{node:en(s[0],e),nullable:!0}}return{node:en(t,e),nullable:!1}}function Yn(t,e){let n=en(t,e);for(let s of[t,n]){if(Array.isArray(s.oneOf)){let i=s.oneOf.map(r=>r.const).filter(r=>typeof r=="string"||typeof r=="number").map(r=>String(r));if(i.length>0)return i}if(Array.isArray(s.enum)){let i=s.enum.filter(r=>typeof r=="string"||typeof r=="number").map(r=>String(r));if(i.length>0)return i}}return[]}function ni(t){return t===void 0?"":t===null?"null":typeof t=="string"?t:typeof t=="number"||typeof t=="boolean"?String(t):JSON.stringify(t)}function ti(t){let e=[];return t.options.length>0&&e.push(`allowed: ${t.options.join(", ")}`),t.minimum!==void 0&&t.maximum!==void 0?e.push(`range ${t.minimum}-${t.maximum}`):t.minimum!==void 0?e.push(`minimum ${t.minimum}`):t.maximum!==void 0&&e.push(`maximum ${t.maximum}`),t.minLength!==void 0&&t.maxLength!==void 0?e.push(`length ${t.minLength}-${t.maxLength}`):t.minLength!==void 0?e.push(`minimum length ${t.minLength}`):t.maxLength!==void 0&&e.push(`maximum length ${t.maxLength}`),t.pattern&&e.push(`pattern ${t.pattern}`),t.minItems!==void 0&&e.push(`at least ${t.minItems} item(s)`),t.uniqueItems&&e.push("unique items"),t.itemTypes&&t.itemTypes.length>0&&e.push(`items: ${Array.from(new Set(t.itemTypes)).join(" or ")}`),t.nullable&&e.push("nullable"),e}function Xn(t,e,n,s){let i=ei(n,s),r=i.node,o=Ve(n),c=Ve(r),l=o.length>0?o:c,d=new Set(l),p=new Set(l.filter(k=>k!=="null")),u=Yn(n,s).length>0?Yn(n,s):Yn(r,s),m=n.const??r.const,g=i.nullable||d.has("null")||n.default===null||n.default===void 0&&r.default===null,h="string";m!==void 0&&u.length===0?h="readonly":u.length>0?h="select":p.has("boolean")?h="boolean":p.has("integer")||p.has("number")?h="number":p.has("array")&&(h="list");let v=n.items??r.items,y=v?en(v,s):void 0,f=y?Ve(y).filter(k=>k!=="null"):[],w=ni(m!==void 0?m:n.default!==void 0?n.default:r.default),x=n.description??r.description??"",b=ti({options:u,nullable:g,minimum:m!==void 0?void 0:r.minimum,maximum:m!==void 0?void 0:r.maximum,minLength:r.minLength,maxLength:r.maxLength,pattern:r.pattern,minItems:r.minItems,uniqueItems:r.uniqueItems,itemTypes:f});return{key:t?`${t}.${e}`:e,section:t,name:e,kind:h,description:x,defaultValue:w,options:u,nullable:g,constraints:b,minimum:r.minimum,maximum:r.maximum,minItems:r.minItems,uniqueItems:r.uniqueItems}}function si(){let t=Za(),e=t.properties??{},n=Object.keys(e).filter(r=>r!=="version").sort((r,o)=>{let c=Sn.indexOf(r),l=Sn.indexOf(o),d=c<0?Sn.length:c,p=l<0?Sn.length:l;return d!==p?d-p:r.localeCompare(o)}),s=[];for(let r of n){let o=e[r];if(!o)continue;let l=en(o,t).properties;if(l)for(let d of Object.keys(l).sort((p,u)=>p.localeCompare(u))){let p=l[d];p&&s.push(Xn(r,d,p,t))}else s.push(Xn("",r,o,t))}let i=e.version;return i&&s.push(Xn("","version",i,t)),s}var _n=si(),ns=["direct-multipath","compact-spanning-mesh","garlic-mixnet","constrained-parcel"];function ts(t,e){let n=e??t.defaultValue;return t.nullable&&n==="null"?"":n}function Zn(t,e=_n){let n=new Map;for(let i of e){if(!(i.key in t))continue;let r=t[i.key];if(r===void 0||i.kind==="readonly"||i.nullable&&r.trim()==="")continue;let o;switch(i.kind){case"boolean":if(r!=="true"&&r!=="false")throw new Error(i.key);o=r;break;case"number":{let l=r.trim();if(!/^-?\d+$/.test(l))throw new Error(i.key);let d=Number(l);if(i.minimum!==void 0&&d<i.minimum)throw new Error(i.key);if(i.maximum!==void 0&&d>i.maximum)throw new Error(i.key);o=l;break}case"list":{let l;try{l=JSON.parse(r)}catch{throw new Error(i.key)}if(!Array.isArray(l)||!l.every(d=>typeof d=="string"))throw new Error(i.key);if(i.minItems!==void 0&&l.length<i.minItems)throw new Error(i.key);if(i.uniqueItems&&new Set(l).size!==l.length)throw new Error(i.key);o=`[${l.map(d=>JSON.stringify(d)).join(", ")}]`;break}case"select":if(i.options.length>0&&!i.options.includes(r))throw new Error(i.key);o=JSON.stringify(r);break;case"string":o=JSON.stringify(r);break}let c=n.get(i.section)??[];c.push(`${i.name} = ${o}`),n.set(i.section,c)}let s=[];for(let[i,r]of n)s.push(i?`[${i}]
${r.join(`
`)}`:r.join(`
`));if(s.length===0)throw new Error("empty");return`${s.join(`

`)}
`}function nn(t,e){let n=`kill_switch = ${e?"true":"false"}`,s=/^kill_switch\s*=\s*(?:true|false)\s*$/m;if(s.test(t))return t.replace(s,n);let i=/^\[vpn\]\s*$/m;if(i.test(t))return t.replace(i,`[vpn]
${n}`);let r=t.trimEnd();return`${r.length>0?`${r}

`:""}[vpn]
${n}
`}function et(t,e,n,s){let i=`${n} = ${s}`,r=t.split(`
`),o=r.findIndex(l=>l.trim()===`[${e}]`);if(o>=0){for(let l=o+1;l<r.length;l+=1){let d=r[l]??"";if(/^\s*\[/.test(d))break;if(new RegExp(`^\\s*${n.replace(/[.*+?^${}()|[\]\\]/g,"\\$&")}\\s*=`).test(d))return r[l]=i,r.join(`
`)}return r.splice(o+1,0,i),r.join(`
`)}let c=t.trimEnd();return`${c.length>0?`${c}

`:""}[${e}]
${i}
`}function ss(t,e){return et(t,"messaging","udp_bind",JSON.stringify(e))}function as(t){let e=t.lastIndexOf("/");if(e<0)return!1;let n=t.slice(e+1).trim();return/^\d+$/.test(n)&&Number(n)===0}function De(t){let e=t.trim();if(e.startsWith("["))try{let s=JSON.parse(e);if(Array.isArray(s)){let i=s.filter(r=>typeof r=="string").map(r=>r.trim()).filter(r=>r.length>0);return{routes:i,defaultRoute:i.find(as)??null}}}catch{}(e.startsWith('"')&&e.endsWith('"')||e.startsWith("'")&&e.endsWith("'"))&&(e=e.slice(1,-1));let n=e.split(/[\n,]+/).map(s=>s.trim()).filter(s=>s.length>0);return{routes:n,defaultRoute:n.find(as)??null}}function is(t){return De(t).routes.join(", ")}var nt="quantlinks.ui.setup.wizard.v1";function tt(t){return t.preset==="field"||t.preset==="deep-space"?"constrained":t.preset==="lan-mesh"&&!t.natTraversal&&!t.peerDiscovery?"lan":"internet"}function rs(t,e){t.preset=e,e==="lan-mesh"||e==="field"||e==="deep-space"?(t.natTraversal=!1,t.peerDiscovery=!1):(t.natTraversal=!0,t.peerDiscovery=!0)}function os(t,e){if(e==="lan"){t.preset="lan-mesh",t.natTraversal=!1,t.peerDiscovery=!1;return}if(e==="constrained"){t.preset="field",t.natTraversal=!1,t.peerDiscovery=!1;return}(t.preset==="field"||t.preset==="deep-space"||t.preset==="lan-mesh")&&(t.preset="fast-transfer"),t.natTraversal=!0,t.peerDiscovery=!0}var st="keystore:node",at="keystore:user";function cs(t){try{return window.localStorage.getItem(t)}catch{return null}}function ai(t,e){try{window.localStorage.setItem(t,e)}catch{}}function xe(t,e){if(typeof t!="string")return"";let n="";for(let s of t){let i=s.codePointAt(0)??0;if(i>=32&&i!==127&&(n+=s),n.length>=e)break}return n.trim()}function ii(t){return typeof t=="object"&&t!==null}function tn(t){return{step:1,displayName:xe(t.displayName,64),stateDir:xe(t.stateDir,4096),nodeKeyHandle:st,userKeyHandle:at,storageLocation:t.storageLocation,preset:t.preset||"fast-transfer",natTraversal:t.natTraversal??!0,peerDiscovery:t.peerDiscovery??!0,vpnEnabled:t.vpnEnabled,routingMode:t.routingMode,exitNode:t.exitNode,dnsMode:t.vpnEnabled&&t.dnsMode==="disabled"?"remote":t.dnsMode,killSwitch:t.killSwitch,completed:!1}}function ls(){return cs(nt)!==null}function ds(t){let e=tn(t),n=cs(nt);if(!n)return e;try{let s=JSON.parse(n);if(!ii(s))return e;let i=xe(s.preset,32)||e.preset,r=s.routingMode==="full"?"full":"split",o=s.vpnEnabled===!0,c=s.dnsMode==="remote"?"remote":s.dnsMode==="local-split"?"local-split":"disabled",l=o&&c==="disabled"?"remote":c,d=typeof s.step=="number"?s.step:1;return{step:Math.min(3,Math.max(1,Math.trunc(d))),displayName:xe(s.displayName,64),stateDir:xe(s.stateDir,4096),nodeKeyHandle:xe(s.nodeKeyHandle,128)||e.nodeKeyHandle,userKeyHandle:xe(s.userKeyHandle,128)||e.userKeyHandle,storageLocation:xe(s.storageLocation,4096)||e.storageLocation,preset:i,natTraversal:s.natTraversal!==!1,peerDiscovery:s.peerDiscovery!==!1,vpnEnabled:o,routingMode:r,exitNode:xe(s.exitNode,4096),dnsMode:l,killSwitch:s.killSwitch!==!1,completed:s.completed===!0}}catch{return e}}function ne(t){ai(nt,JSON.stringify(t))}function ps(t){let e=tn(t);return ne(e),e}function ce(t){let e="";for(let n of t){let s=n.codePointAt(0)??0;n==="\\"?e+="\\\\":n==='"'?e+='\\"':n===`
`?e+="\\n":n==="\r"?e+="\\r":n==="	"?e+="\\t":s>=32&&s!==127&&(e+=n)}return`"${e}"`}function it(t){if(t.displayName.length<1||t.displayName.length>64)return"setup-validation-name";if(!/^keystore:[A-Za-z0-9._-]{1,119}$/.test(t.nodeKeyHandle))return"setup-validation-node-key";if(!/^keystore:[A-Za-z0-9._-]{1,119}$/.test(t.userKeyHandle))return"setup-validation-user-key";if(t.storageLocation.length<1||t.storageLocation.length>4096)return"setup-validation-storage";for(let e of t.storageLocation){let n=e.codePointAt(0)??0;if(n<32||n===127)return"setup-validation-storage"}return null}function En(t,e){if(t==="field"||t==="deep-space")return{allowedProfiles:["constrained-parcel"],defaultProfile:"constrained-parcel",allowRelay:!1,allowGarlic:!1};let n=e||t==="anonymous",s=["direct-multipath","compact-spanning-mesh"];n&&s.push("garlic-mixnet");let i=t==="lan-mesh"?"compact-spanning-mesh":t==="anonymous"?"garlic-mixnet":"direct-multipath",r=s.includes(i)?i:"direct-multipath";return{allowedProfiles:s,defaultProfile:r,allowRelay:n,allowGarlic:n&&s.includes("garlic-mixnet")}}function us(t){let n=En(t,t!=="field"&&t!=="deep-space"&&t!=="lan-mesh");return["[node]",`preset = ${ce(t)}`,"","[network]",`allowed_routing_profiles = [${n.allowedProfiles.map(ce).join(", ")}]`,"","[routing]",`default_profile = ${ce(n.defaultProfile)}`,`allow_relay = ${n.allowRelay}`,`allow_garlic = ${n.allowGarlic}`,""].join(`
`)}function $n(t){let e=En(t.preset,t.natTraversal),n=["[node]",`display_name = ${ce(t.displayName)}`,`preset = ${ce(t.preset)}`];return(t.preset==="fast-transfer"||t.preset==="private-browse"||t.preset==="lan-mesh")&&n.push(`link_rate_bps = ${1e10}`),n.push("","[network]",`enable_dht = ${t.peerDiscovery?"true":"false"}`,"max_peers = 64",`allowed_routing_profiles = [${e.allowedProfiles.map(ce).join(", ")}]`),n.push("","[routing]",`default_profile = ${ce(e.defaultProfile)}`,`allow_relay = ${e.allowRelay}`,`allow_garlic = ${e.allowGarlic}`,"","[vpn]",`enabled = ${t.vpnEnabled?"true":"false"}`,`split_tunnel = ${t.routingMode==="split"?"true":"false"}`,`dns_mode = ${ce(t.dnsMode)}`,`kill_switch = ${t.killSwitch?"true":"false"}`),t.vpnEnabled&&t.exitNode.length>0&&/^[0-9a-f]{32}$/.test(t.exitNode)&&n.push(`exit_node = ${ce(t.exitNode)}`),n.push("","[secrets]",`node_key_handle = ${ce(t.nodeKeyHandle)}`,`user_identity_handle = ${ce(t.userKeyHandle)}`,"","[store_forward]",`location = ${ce(t.storageLocation)}`),`${n.join(`
`)}
`}function gs(t){return $n(t).replace(/\n\[secrets\][\s\S]*?(?=\n\[|$)/,"").trim()}var hs="quantlinks.ui.setup.dismissed.v1",fs="quantlinks.ui.setup.guide.hidden.v1",rt="quantlinks.ui.contact-endpoints.v1",An=/^[0-9a-f]{32}$/;var ri=new Set(["chat","file-transfer","site","media","vpn","plugin","gateway","other"]),oi=32,ci=16384;function ot(t){try{return window.localStorage.getItem(t)}catch{return null}}function vs(t,e){try{window.localStorage.setItem(t,e)}catch{}}function ys(t){return t<32||t===127}function Se(t){for(let e=0;e<t.length;e+=1)if(ys(t.charCodeAt(e)))return!0;return!1}function bs(t){let e="";for(let n=0;n<t.length;n+=1){let s=t.charCodeAt(n);ys(s)||(e+=t.charAt(n))}return e}function ws(t){return typeof t=="object"&&t!==null}function an(t){let e=t.trim();if(e.length<1||e.length>4096)throw new Error("validation-peer-length");if(Se(e)||/\s/.test(e))throw new Error("validation-peer-chars");return e}function je(t,e){let n=t.replace(/\s+/g," ").trim();if(e&&n.length===0)throw new Error("validation-contact-name-required");if(n.length>64||Se(n))throw new Error("validation-contact-name-length");return n}function ct(t){let e=t.replace(/\s+/g," ").trim();if(e.length<1||e.length>48||Se(e))throw new Error("validation-profile-name");return e}function lt(t){let e=t.replace(/\s+/g," ").trim();if(e.length>160||Se(e))throw new Error("validation-profile-description");return e}function li(t,e,n){let s=t.slice(e,e+n);if(s.length!==n||!/^[0-9a-fA-F]+$/.test(s))return null;let i=Number.parseInt(s,16);return!Number.isFinite(i)||i>1114111||i>=55296&&i<=57343?null:{value:String.fromCodePoint(i),next:e+n}}function ms(t){let e=[],n="",s=null;for(let i=0;i<t.length;i+=1){let r=t.charAt(i);if(s!==null){if(r===s)s=null;else if(r==="\\"&&s==='"'){if(i+=1,i>=t.length)return null;let o=t.charAt(i),c="";if(o==="b")c="\b";else if(o==="t")c="	";else if(o==="n")c=`
`;else if(o==="f")c="\f";else if(o==="r")c="\r";else if(o==='"')c='"';else if(o==="\\")c="\\";else if(o==="u"||o==="U"){let l=li(t,i+1,o==="u"?4:8);if(l===null)return null;c=l.value,i=l.next-1}else return null;if(Se(c))return null;n+=c}else{if(Se(r))return null;n+=r}continue}if(r==='"'||r==="'")s=r;else if(r==="."){if(n.length===0)return null;e.push(n),n=""}else{if(/\s/.test(r))continue;if(Se(r))return null;n+=r}}return s!==null||n.length===0?null:(e.push(n),e.join(".").toLowerCase())}function dt(t){let e=t.trim();if(e.length===0)throw new Error("validation-profile-toml-empty");if(new TextEncoder().encode(e).length>ci)throw new Error("validation-profile-toml-size");if(Se(e.replace(/[\n\r\t]/g,"")))throw new Error("validation-profile-toml-control");let n="";for(let s of e.split(/\r?\n/)){let i=s.trim();if(i.length===0||i.startsWith("#"))continue;let r=/^\[([^\]]+)\]$/.exec(i);if(r){let d=(r[1]??"").replace(/^\[(.*)\]$/,"$1"),p=ms(d);if(p===null)throw new Error("validation-profile-toml-section");if(n=p,n==="secrets"||n.startsWith("secrets."))throw new Error("validation-profile-toml-secrets");continue}let o=i.indexOf("=");if(o<0)throw new Error("validation-profile-toml-unsupported");let c=ms(i.slice(0,o).trim());if(c===null)throw new Error("validation-profile-toml-key");let l=n.length>0?`${n}.${c}`:c;if(l==="secrets"||l.startsWith("secrets.")||l==="node.role"||l==="role")throw new Error("validation-profile-toml-role");if(s.length>1024)throw new Error("validation-profile-toml-line")}return e}function Re(t){let e=t.trim();if(e.length===0)throw new Error("validation-contact-link-empty");if(e.toLowerCase().startsWith("p2p://")){let n;try{n=new URL(e)}catch{throw new Error("validation-contact-link-malformed")}if(n.hostname.toLowerCase()!=="contact")throw new Error("validation-contact-link");let s=n.searchParams.get("peer")??n.searchParams.get("did")??"",i=n.searchParams.get("name")??"",r=(n.searchParams.get("endpoint")??"").trim().toLowerCase();if(r.length>0&&!An.test(r))throw new Error("validation-contact-endpoint");return{peer:an(s),claimedName:je(i,!1),endpoint:r}}if(/^[a-z][a-z0-9+.-]*:\/\//i.test(e))throw new Error("validation-contact-link");return{peer:an(e),claimedName:"",endpoint:""}}function Cn(t,e,n=""){let s;try{s=an(t)}catch{return null}let i=new URLSearchParams;i.set("peer",s);let r=e.replace(/\s+/g," ").trim();r.length>0&&r.length<=64&&!Se(r)&&i.set("name",r);let o=n.trim().toLowerCase();return An.test(o)&&i.set("endpoint",o),`p2p://contact?${i.toString()}`}function ks(){let t=ot(rt);if(!t)return{};try{let e=JSON.parse(t);if(!ws(e))return{};let n={},s=0;for(let[i,r]of Object.entries(e)){if(s>=4096)break;if(typeof r!="string")continue;let o=r.trim().toLowerCase();if(!An.test(o))continue;let c;try{c=an(i)}catch{continue}n[c]=o,s+=1}return n}catch{return{}}}function xs(t,e,n){let s=e.trim().toLowerCase();if(!An.test(s))return n;let i={...n,[t]:s};try{window.localStorage.setItem(rt,JSON.stringify(i))}catch{}return i}function Ss(t,e){if(!(t in e))return e;let n={...e};delete n[t];try{window.localStorage.setItem(rt,JSON.stringify(n))}catch{}return n}function sn(t,e){if(typeof t!="string")return"";let n=bs(t).trim();return n.length===0||new TextEncoder().encode(n).length>e?"":n}function di(t){if(!ws(t))return null;let e=sn(t.id,64),n=sn(t.kind,32),s=sn(t.label,64),i=sn(t.locator,256),r=sn(t.owner_did,4096);if(e.length===0||s.length===0||i.length===0||r.length===0)return null;let o=ri.has(n)?n:"other",c=typeof t.published_at_ms=="number"&&Number.isFinite(t.published_at_ms)?t.published_at_ms:0,l=typeof t.expires_at_ms=="number"&&Number.isFinite(t.expires_at_ms)?t.expires_at_ms:0,d=typeof t.sequence=="number"&&Number.isFinite(t.sequence)?t.sequence:0;return{id:e,kind:o,label:s,locator:i,publishedAtMs:c,expiresAtMs:l,ownerDid:r,sequence:d}}function pi(t){if(!Array.isArray(t))return[];let e=[];for(let n of t.slice(0,16)){let s=di(n);s&&(e.some(i=>i.id===s.id)||e.push(s))}return e}function ui(t){let e;try{e=an(t.peer)}catch{return null}let n="";try{n=je(t.petname,!1)}catch{n=""}let s="";try{s=je(t.claimed_name,!1)}catch{s=""}let i=typeof t.note=="string"&&t.note.length<=256?bs(t.note):"";return{peer:e,petname:n||s||e.slice(0,16),claimedName:s,note:i,verified:t.verified,blocked:t.blocked,createdAtMs:typeof t.created_at_ms=="number"&&Number.isFinite(t.created_at_ms)?t.created_at_ms:Date.now(),services:pi(t.services)}}function $e(t){let e=[];for(let n of t.slice(0,4096)){let s=ui(n);s&&(e.some(i=>i.peer===s.peer)||e.push(s))}return e}function gi(t){let e,n,s;try{e=ct(t.name),n=lt(t.description),s=dt(t.toml)}catch{return null}return{name:e,description:n,toml:s,updatedAtMs:typeof t.updated_at_ms=="number"&&Number.isFinite(t.updated_at_ms)?t.updated_at_ms:Date.now()}}function rn(t){let e=[];for(let n of t.slice(0,oi)){let s=gi(n);s&&(e.some(i=>i.name===s.name)||e.push(s))}return e}function H(t){let e=typeof globalThis.crypto.randomUUID=="function"?globalThis.crypto.randomUUID():`${Date.now()}-${Math.floor(Math.random()*1e6)}`;return`ui-${t}-${e}`}function _s(){return ot(hs)==="true"}function Ue(t){vs(hs,t?"true":"false")}function Es(){return ot(fs)==="true"}function pt(t){vs(fs,t?"true":"false")}function _e(t,e){let n=t.find(s=>s.peer===e);return n?n.petname||n.claimedName||e.slice(0,16):e}function mi(t){let e=[];for(let n=0;n<12;n+=1){let s=n*4,i=((t[s]??0)*16777216+((t[s+1]??0)<<16)+((t[s+2]??0)<<8)+(t[s+3]??0))%1e5;e.push(String(i).padStart(5,"0"))}return e.join(" ")}async function on(t){let e=t.trim(),n=new TextEncoder().encode(`quantlinks.identity.safety-number.v1
${e.length}:${e}
`),s=await globalThis.crypto.subtle.digest("SHA-512",n);return mi(new Uint8Array(s))}function Te(t){return t.length<=28?t:`${t.slice(0,14)}\u2026${t.slice(-10)}`}var hi=`[routing]
default_profile = "direct-multipath"
`,As="quantlinks.ui.chat.lastread.v1";function fi(){try{let t=window.localStorage.getItem(As);if(!t)return{};let e=JSON.parse(t);if(!e||typeof e!="object"||Array.isArray(e))return{};let n={};for(let[s,i]of Object.entries(e))typeof i=="number"&&Number.isFinite(i)&&s.length>0&&(n[s]=i);return n}catch{return{}}}function Cs(t){try{window.localStorage.setItem(As,JSON.stringify(t))}catch{}}var vi=["fast-transfer","private-browse","anonymous","lan-mesh","field","deep-space"],cn=vi;function Ls(){return{status:null,explain:null,workloads:[],messages:null,messageDraftDestination:"",messageDraftBody:"",messageDraftExpiry:"0",selectedConversation:"",conversationDrafts:{},chatLastRead:fi(),chatMarkedIds:[],messageComposerBusy:!1,messageComposerCaretStart:0,messageComposerCaretEnd:0,chatStickToBottom:!0,chatDetailsOpen:!0,events:[],doctor:null,diagnostics:null,diagnosticProbes:[],shellDiagnostics:null,updateManifest:"",updateManifestUrl:"",updateArtifactPath:"",updateArtifactUrl:"",updatePlannedManifest:"",updatePlan:null,updateResult:null,supportPreview:null,supportWrite:null,supportReviewer:"",supportBundles:[],supportAgentBundle:null,telemetryDraft:null,supportInboxDraft:null,logs:[],plan:null,plannedToml:"",planSource:null,lastOperation:null,selectedPreset:"fast-transfer",killSwitch:!0,draftToml:hi,settingsDraft:{},delegations:[],revokedIds:[],leakTest:"not-run",leakDetail:"",supportBundleReviewed:!1,supportBundlePath:"",contacts:[],contactEndpoints:ks(),resourcePreviews:{},profiles:[],shareLinks:[],syncFolders:[],syncConflicts:[],installedPlugins:[],transferFileHex:"",transferFileName:"",transferStartNotice:"",transportLastResult:"",dnsBlocklistText:"",dnsAllowlistText:"",dnsDraftDirty:!1,dnsStatus:null,connectivityPaused:!1,connectivityReason:"",connectionCheck:null,onboardingDismissed:_s(),setupGuideHidden:Es(),setup:ds(tn({displayName:"",stateDir:"",storageLocation:"",preset:"fast-transfer",vpnEnabled:!1,routingMode:"split",exitNode:"",dnsMode:"disabled",killSwitch:!0})),setupPlan:null,setupPlannedToml:"",setupBusy:!1,setupAutoPlanStarted:!1,setupHydrated:!1,eventEpoch:0,dashboardPlan:null,dashboardPlannedToml:"",dashboardBusy:!1,dashboardConfirmed:!1,vpnDraftDirty:!1,vpnEnabled:!1,vpnSplitTunnel:!1,vpnExitNode:"",vpnDnsMode:"disabled",vpnKillSwitch:!0,vpnRoutesText:"",appliedVpn:null,throughputSample:null,throughputRates:null,messageSearch:"",messageReplyToId:"",messageReplies:{},pendingContactLink:"",pendingShareId:"",attachments:[],sharedFiles:[],formDrafts:{contactAddLink:"",contactAddPetname:"",profileName:"",profileDescription:"",pauseReason:"",shareKind:"file",shareTarget:"",shareLabel:"",syncName:"",syncPath:"",syncPolicy:"prompt",pluginManifestPath:"",pluginWasmPath:"",pluginTokenChain:"",transferDestination:"",transferPayload:"",siteHostTarget:"",siteHostLabel:"",siteHostExpiry:"0",transportMaxFrames:"16",transportFramesJson:"[]"},confirmGates:{networkApply:!1,connectApply:!1,setupApply:!1,pluginInstall:!1,emergencyStop:!1,doctorRepair:!1,updateApply:!1,workloadTransfer:!1,workloadSite:!1,workloadMedia:!1,workloadPlugin:!1,workloadOther:!1},notice:"",error:""}}function ue(t,e){t.killSwitch=e,t.vpnKillSwitch=e}function Ln(t,e){let n=0,s=!1;for(let i of t){let r=i.name.toLowerCase();if(!e.includes(r))continue;let o=Number.parseFloat(i.value);!Number.isFinite(o)||o<0||(n+=o,s=!0)}return s?n:null}function Ds(t,e=Date.now()){let n=t.diagnostics?.metrics??[],s=Ln(n,["airtime_tx_bytes"]),i=Ln(n,["airtime_rx_bytes"]),r=s!==null&&i!==null?s:Ln(n,["host_network_tx_bytes"]),o=s!==null&&i!==null?i:Ln(n,["host_network_rx_bytes"]);if(r===null||o===null)return;let c=t.throughputSample;if(t.throughputSample={timestampMs:e,txBytes:r,rxBytes:o},!c){t.throughputRates=null;return}let l=e-c.timestampMs;if(l<=0||r<c.txBytes||o<c.rxBytes){t.throughputRates=null;return}t.throughputRates={txBps:(r-c.txBytes)*8*1e3/l,rxBps:(o-c.rxBytes)*8*1e3/l,sampledAtMs:e}}function Rs(t){let e=t.appliedVpn;if(!e)return t.vpnDraftDirty;let{routes:n}=De(t.vpnRoutesText),s=De(e.routesText).routes;return t.vpnEnabled!==e.enabled||t.vpnSplitTunnel!==e.splitTunnel||t.vpnExitNode!==e.exitNode||t.vpnDnsMode!==e.dnsMode||t.killSwitch!==e.killSwitch||n.length!==s.length||n.some((i,r)=>i!==s[r])}async function we(t,e){e.error="";let n=await Promise.allSettled([t.getNodeStatus(),t.explainConfig(),t.listWorkloads(),t.subscribe(0),t.logTail(50),t.listDelegations(),t.listMessages(),t.diagnostics(),t.diagnosticProbes(),t.shellDiagnostics(),t.getWorkspace(),t.getDnsPolicy()]),[s,i,r,o,c,l,d,p,u,m,g,h]=n,v=e.status===null,y=e.settingsDraft["vpn.kill_switch"]!==void 0,f=y||e.vpnDraftDirty,w=null;if(s.status==="fulfilled"&&(e.status=s.value,e.eventEpoch=s.value.event_epoch??0,v&&(e.selectedPreset=s.value.preset||e.selectedPreset),f||(w=s.value.role!=="field-relay")),h.status==="fulfilled"&&(e.dnsStatus=h.value.status,e.dnsDraftDirty||(e.dnsBlocklistText=h.value.blocklist_text,e.dnsAllowlistText=h.value.allowlist_text)),i.status==="fulfilled"&&(e.explain=i.value,!f)){let b=i.value.entries.find(k=>k.key==="vpn.kill_switch");b&&(w=b.value==="true")}if(r.status==="fulfilled"&&(e.workloads=r.value.workloads),o.status==="fulfilled"&&(e.events=o.value.slice(-2e3)),c.status==="fulfilled"&&(e.logs=c.value.lines),l.status==="fulfilled"&&(e.delegations=l.value.delegations.map(bi)),d.status==="fulfilled"&&(e.messages=d.value),p.status==="fulfilled"&&(e.diagnostics=p.value,Ds(e)),u.status==="fulfilled"&&(e.diagnosticProbes=u.value),m.status==="fulfilled"&&(e.shellDiagnostics=m.value),g.status==="fulfilled"?(e.contacts=$e(g.value.contacts),e.profiles=rn(g.value.profiles),e.shareLinks=g.value.share_links,e.syncFolders=g.value.sync_folders,e.syncConflicts=g.value.sync_conflicts,e.installedPlugins=g.value.installed_plugins,e.connectivityPaused=g.value.connectivity?.paused===!0,e.connectivityReason=g.value.connectivity?.reason??""):e.error=String(g.reason),e.diagnostics&&e.explain){let b=L=>e.explain?.entries.find(K=>K.key===L)?.value??null,k=b("vpn.enabled"),E=b("vpn.split_tunnel"),C=b("vpn.dns_mode"),z=b("vpn.exit_node"),S=b("vpn.kill_switch"),_=b("vpn.routes"),$={enabled:k===null?e.appliedVpn?.enabled??e.vpnEnabled:k==="true",splitTunnel:E===null?e.appliedVpn?.splitTunnel??e.vpnSplitTunnel:E==="true",exitNode:z??e.appliedVpn?.exitNode??e.vpnExitNode,dnsMode:C==="remote"?"remote":C==="local-split"?"local-split":C==="disabled"?"disabled":e.appliedVpn?.dnsMode??e.vpnDnsMode,killSwitch:S===null?e.appliedVpn?.killSwitch??e.vpnKillSwitch:S==="true",routesText:is(_??e.appliedVpn?.routesText??"")};if(e.appliedVpn=$,e.vpnDraftDirty||(e.vpnEnabled=$.enabled,e.vpnSplitTunnel=$.splitTunnel,e.vpnDnsMode=$.dnsMode,e.vpnExitNode=$.exitNode,ue(e,S===null?e.killSwitch:$.killSwitch),e.vpnRoutesText=$.routesText),!e.setupHydrated){let L=e.diagnostics.service?.state_dir??e.shellDiagnostics?.state_dir??"",K=ls(),U=K&&e.setup.stateDir.length>0&&L.length>0&&e.setup.stateDir!==L,ee=b("node.display_name"),J=ee&&ee!=="null"?ee:"";if(!K||U){let Y=e.status?.preset||"fast-transfer",D=Y==="lan-mesh"||Y==="field"||Y==="deep-space",P=b("vpn.split_tunnel");e.setup=tn({displayName:J||e.messages?.local_id.trim()||e.status?.role||"quantlinks-node",stateDir:L,storageLocation:L.length>0?`${L.replace(/\/+$/,"")}/store-forward`:"store-forward",preset:Y,vpnEnabled:b("vpn.enabled")==="true",routingMode:P==="false"?"full":P==="true"||e.vpnSplitTunnel?"split":"full",exitNode:b("vpn.exit_node")??"",dnsMode:b("vpn.dns_mode")==="remote"?"remote":b("vpn.dns_mode")==="local-split"?"local-split":"disabled",killSwitch:e.killSwitch,natTraversal:!D,peerDiscovery:!D}),U&&(e.onboardingDismissed=!1,Ue(!1)),ne(e.setup)}else e.setup.stateDir.length===0&&(e.setup.stateDir=L),e.setup.storageLocation||(e.setup.storageLocation=L.length>0?`${L.replace(/\/+$/,"")}/store-forward`:"store-forward"),e.setup.displayName||(e.setup.displayName=J||e.messages?.local_id.trim()||"quantlinks-node"),ne(e.setup);e.setupHydrated=!0}}y?ue(e,e.settingsDraft["vpn.kill_switch"]==="true"):e.vpnDraftDirty?ue(e,e.killSwitch):w!==null?(ue(e,w),v&&(e.draftToml=nn(e.draftToml,e.killSwitch))):v?(ue(e,e.killSwitch),e.draftToml=nn(e.draftToml,e.killSwitch)):ue(e,e.killSwitch);let x=n.filter(b=>b.status==="rejected");if(x.length>0){let b=new Set(x.map(k=>String(k.reason)));e.error=Array.from(b).join("; ")}}var ut=!1;function yi(t){let e=0;for(let n of t)n.sequence>e&&(e=n.sequence);return e}async function Ts(t,e){if(ut)return{changed:!1,error:""};ut=!0;try{let n=yi(e.events),[s,i,r,o]=await Promise.allSettled([t.getNodeStatus(),t.listMessages(),t.diagnostics(),t.subscribe(n)]),c=!1,l=!1;if(s.status==="fulfilled"){JSON.stringify(s.value)!==JSON.stringify(e.status)&&(e.status=s.value,c=!0);let u=s.value.event_epoch??0;e.eventEpoch!==0&&u!==e.eventEpoch&&(l=!0),e.eventEpoch=u}if(i.status==="fulfilled"&&JSON.stringify(i.value)!==JSON.stringify(e.messages)&&(e.messages=i.value,c=!0),r.status==="fulfilled"&&JSON.stringify(r.value)!==JSON.stringify(e.diagnostics)&&(e.diagnostics=r.value,Ds(e),c=!0),l){let u=await t.subscribe(0);e.events=u.slice(-2e3),c=!0}else if(o.status==="fulfilled"&&o.value.length>0){let u=new Set(e.events.map(g=>g.sequence)),m=o.value.filter(g=>!u.has(g.sequence));m.length>0&&(e.events=[...e.events,...m].sort((g,h)=>g.sequence-h.sequence).slice(-2e3),c=!0)}let d=[s,i,r,o].filter(u=>u.status==="rejected"),p=d.length===0?"":Array.from(new Set(d.map(u=>String(u.reason)))).join("; ");return{changed:c,error:p}}catch(n){return{changed:!1,error:n instanceof Error?n.message:String(n)}}finally{ut=!1}}function bi(t){let e=t.effect?.action,n=t.gender==="masculine"||t.gender==="feminine"?t.gender:"other";return{id:t.id,requester:t.requester,gender:n,effect:{action:e==="send-media"||e==="write-site"||e==="read-files"?e:"read-files",resource:t.effect?.resource??"",expiresAtMs:t.effect?.expires_at_ms??0},provenance:t.provenance.map(s=>({role:s.role==="device"||s.role==="plugin"?s.role:"root",signer:s.signer})),scopes:t.scopes,disclosure:{encoding:t.disclosure?.encoding??"",cid:t.disclosure?.cid??"",byteRange:t.disclosure?.byte_range??""}}}function Ns(t,e){let n=t.delegations.findIndex(i=>i.id===e);if(n<0)return null;let[s]=t.delegations.splice(n,1);return s&&t.revokedIds.push(e),s??null}function ln(t,e){return t.filter(n=>n.kind===e)}function Ne(t,e){let n=t.explain?.entries.find(s=>s.key===e);return n?{value:n.value,layers:n.layers}:null}function dn(t){let e=t.status?.active_peers??0;if(e>0)return e;let n=new Set;for(let s of t.diagnostics?.fast_path_sessions??[]){let i=(s.peer_key_prefix||s.remote||s.session_id).trim();i.length>0&&n.add(i)}for(let s of t.diagnostics?.mesh_paths??[])s.destination.length>0&&n.add(s.destination);for(let s of t.diagnostics?.mesh_link_sessions??[])s.length>0&&n.add(s);return n.size}function wi(t){return(t.diagnostics?.fast_path_sessions??[]).some(s=>s.path.toLowerCase()==="direct")?!0:(t.diagnostics?.mesh_paths??[]).some(s=>s.hops===1)}function ge(t){if(t.status&&!t.status.duty_cycle_compliant)return"degraded";let e=dn(t),n=t.appliedVpn?.enabled===!0;return e===0?n?"relay":"blocked":ke(t).length>0||wi(t)?"direct":e>0||n?"relay":"blocked"}var $s=new WeakMap;function ke(t){let e=$s.get(t.events);if(e)return e;let n=new Map;for(let i of t.events){if(!i.peer_path)continue;let r=i.peer_path,o=`${r.peer_id}:${r.path_id}`;if(r.kind==="removed"){n.delete(o);continue}(r.kind==="added"||r.kind==="migrated")&&n.set(o,{peerId:r.peer_id,pathId:r.path_id,kind:r.kind,rttMs:r.rtt_ms})}let s=Array.from(n.values());return $s.set(t.events,s),s}var Ps=["http:","","www.w3.org","2000","svg"].join("/"),ki={"layout-dashboard":[{tag:"rect",x:"3",y:"3",width:"7",height:"9",rx:"1"},{tag:"rect",x:"14",y:"3",width:"7",height:"5",rx:"1"},{tag:"rect",x:"14",y:"12",width:"7",height:"9",rx:"1"},{tag:"rect",x:"3",y:"16",width:"7",height:"5",rx:"1"}],users:[{tag:"path",d:"M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"},{tag:"circle",cx:"9",cy:"7",r:"4"},{tag:"path",d:"M22 21v-2a4 4 0 0 0-3-3.87"},{tag:"path",d:"M16 3.13a4 4 0 0 1 0 7.75"}],"message-square":[{tag:"path",d:"M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"}],plug:[{tag:"path",d:"M12 22v-5"},{tag:"path",d:"M9 8V2"},{tag:"path",d:"M15 8V2"},{tag:"path",d:"M18 8v5a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V8Z"}],network:[{tag:"rect",x:"16",y:"16",width:"6",height:"6",rx:"1"},{tag:"rect",x:"2",y:"16",width:"6",height:"6",rx:"1"},{tag:"rect",x:"9",y:"2",width:"6",height:"6",rx:"1"},{tag:"path",d:"M5 16v-3a1 1 0 0 1 1-1h12a1 1 0 0 1 1 1v3"},{tag:"path",d:"M12 12V8"}],layers:[{tag:"path",d:"m12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83Z"},{tag:"path",d:"m22 17.65-9.17 4.16a2 2 0 0 1-1.66 0L2 17.65"},{tag:"path",d:"m22 12.65-9.17 4.16a2 2 0 0 1-1.66 0L2 12.65"}],"shield-check":[{tag:"path",d:"M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"},{tag:"path",d:"m9 12 2 2 4-4"}],activity:[{tag:"path",d:"M22 12h-4l-3 9L9 3l-3 9H2"}],settings:[{tag:"path",d:"M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"},{tag:"circle",cx:"12",cy:"12",r:"3"}],rocket:[{tag:"path",d:"M4.5 16.5c-1.5 1.26-2 5-2 5s3.74-.5 5-2c.71-.84.7-2.13-.09-2.91a2.18 2.18 0 0 0-2.91-.09z"},{tag:"path",d:"m12 15-3-3a22 22 0 0 1 2-3.95A12.88 12.88 0 0 1 22 2c0 2.72-.78 7.5-6 11a22.35 22.35 0 0 1-4 2z"},{tag:"path",d:"M9 12H4s.55-3.03 2-4c1.62-1.08 5 0 5 0"},{tag:"path",d:"M12 15v5s3.03-.55 4-2c1.08-1.62 0-5 0-5"}],"book-open":[{tag:"path",d:"M12 7v14"},{tag:"path",d:"M3 18a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h5a4 4 0 0 1 4 4 4 4 0 0 1 4-4h5a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1h-6a3 3 0 0 0-3 3 3 3 0 0 0-3-3z"}],github:[{tag:"path",d:"M15 22v-4a4.8 4.8 0 0 0-1-3.5c3 0 6-2 6-5.5.08-1.25-.27-2.48-1-3.5.28-1.15.28-2.35 0-3.5 0 0-1 0-3 1.5-2.64-.5-5.36-.5-8 0C6 2 5 2 5 2c-.3 1.15-.3 2.35 0 3.5A5.403 5.403 0 0 0 4 9c0 3.5 3 5.5 6 5.5-.39.49-.68 1.05-.85 1.65-.17.6-.22 1.23-.15 1.85v4"},{tag:"path",d:"M9 18c-4.51 2-5-2-7-2"}],waypoints:[{tag:"circle",cx:"12",cy:"4.5",r:"2.5"},{tag:"path",d:"m10.2 6.3-3.9 3.9"},{tag:"circle",cx:"4.5",cy:"12",r:"2.5"},{tag:"path",d:"M7 12h10"},{tag:"circle",cx:"19.5",cy:"12",r:"2.5"},{tag:"path",d:"m13.8 17.7 3.9-3.9"},{tag:"circle",cx:"12",cy:"19.5",r:"2.5"}]};function Dn(t,e=20){let n=document.createElementNS(Ps,"svg");n.setAttribute("viewBox","0 0 24 24"),n.setAttribute("width",String(e)),n.setAttribute("height",String(e)),n.setAttribute("fill","none"),n.setAttribute("stroke","currentColor"),n.setAttribute("stroke-width","1.8"),n.setAttribute("stroke-linecap","round"),n.setAttribute("stroke-linejoin","round"),n.setAttribute("aria-hidden","true"),n.setAttribute("focusable","false"),n.classList.add("lucide",`lucide-${t}`,"nav-icon"),n.setAttribute("data-icon",t);for(let s of ki[t]){let i=document.createElementNS(Ps,s.tag);s.tag==="path"?i.setAttribute("d",s.d):s.tag==="circle"?(i.setAttribute("cx",s.cx),i.setAttribute("cy",s.cy),i.setAttribute("r",s.r)):s.tag==="rect"?(i.setAttribute("x",s.x),i.setAttribute("y",s.y),i.setAttribute("width",s.width),i.setAttribute("height",s.height),s.rx&&i.setAttribute("rx",s.rx)):(i.setAttribute("x1",s.x1),i.setAttribute("y1",s.y1),i.setAttribute("x2",s.x2),i.setAttribute("y2",s.y2)),n.append(i)}return n}var qs=new Map;function M(t){let{id:e,title:n,description:s,children:i,danger:r=!1,className:o=""}=t,c=a("details",{id:`section-${e}`,class:`page-section card${r?" page-section-danger":""}${o?` ${o}`:""}`,data:{sectionId:e,defaultCollapsed:"true"}}),l=qs.get(e);c.open=l??t.openByDefault??!1,c.addEventListener("toggle",()=>{qs.set(e,c.open)});let d=a("summary",{class:"page-section-summary"},[a("span",{class:"page-section-heading"},[a("h2",{class:"card-title page-section-title"},[n]),a("span",{class:"page-section-desc"},[s])])]),p=a("div",{class:"page-section-body"},i);return c.append(d,p),c}function le(t,e,n,s={}){let i=typeof t=="string"?document.createTextNode(t):t,r=a("div",{class:s.className?`page-row ${s.className}`:"page-row"},[a("div",{class:"page-row-copy"},[a("div",{class:"page-row-label"},[i]),e.length>0?a("p",{class:"page-row-hint"},[e]):null]),a("div",{class:"page-row-control"},[n])]);return s.id&&(r.id=s.id),r}var Ms=512*1024,Is=4*1024*1024,xi=8,Rn=64*1024,js="*";function zs(t,e){if(e.blocked)return"offline";let n=(t.contactEndpoints[e.peer]??"").toLowerCase(),s=e.peer.toLowerCase(),i=[...ke(t).map(o=>o.peerId.toLowerCase()),...(t.diagnostics?.mesh_link_sessions??[]).map(o=>o.toLowerCase())];return i.length===0?"unknown":i.some(o=>o===s||n.length>0&&o===n)?"online":"unknown"}function Pe(t,e){let n=e.trim();if(n.length===0)return e;let s=n.toLowerCase();for(let i of t.contacts){if(i.peer===n)return i.peer;let r=(t.contactEndpoints[i.peer]??"").trim().toLowerCase();if(r.length>0&&r===s||i.peer.toLowerCase()===s)return i.peer}return e}function gt(t){return new TextEncoder().encode(t).length}function mt(t){return t.messages?.local_id||t.status?.local_endpoint_hex||""}function ht(t,e,n){return e.direction==="outbound"?Pe(t,e.destination):e.direction==="inbound"||e.source&&e.source!==n?Pe(t,e.source):Pe(t,e.destination)}function Tn(t,e){return _e(t.contacts,e)||Te(e)||e}function Si(t,e){let n=t.contacts.find(s=>s.peer===e);return n?zs(t,n):zs(t,{peer:e,blocked:!1})}function Pn(t){let e=new Set;for(let n of t.contacts){if(!n.blocked)continue;e.add(n.peer.toLowerCase());let s=(t.contactEndpoints[n.peer]??"").trim().toLowerCase();s.length>0&&e.add(s)}return(t.messages?.messages??[]).filter(n=>!e.has(n.source.toLowerCase())&&!e.has(n.destination.toLowerCase()))}function Us(t){let e=mt(t),n=new Set;for(let s of t.contacts)s.blocked||n.add(s.peer);for(let s of Pn(t)){let i=ht(t,s,e);i&&i!==e&&n.add(Pe(t,i))}return Array.from(n)}function Nn(t,e){let n=mt(t),s=Pe(t,e);return Pn(t).filter(i=>e?ht(t,i,n)===s:!0)}function ft(t,e){let n=t.chatLastRead[e]??0;return Nn(t,e).filter(s=>s.direction==="inbound"&&s.created_ms>n&&!t.chatMarkedIds.includes(s.id))}function _i(t){let e=t.selectedConversation||js;t.conversationDrafts[e]=t.messageDraftBody}function Bs(t,e){_i(t),t.selectedConversation=e,e&&(t.messageDraftDestination=e),t.messageDraftBody=t.conversationDrafts[e||js]??"",t.messageReplyToId="",t.chatStickToBottom=!0}function Ei(t,e=t.selectedConversation){if(!e)return[];let n=ft(t,e);if(n.length===0)return[];let s=n.reduce((r,o)=>Math.max(r,o.created_ms),t.chatLastRead[e]??0);t.chatLastRead[e]=s,Cs(t.chatLastRead);let i=n.map(r=>r.id).filter(r=>!t.chatMarkedIds.includes(r));return t.chatMarkedIds=Array.from(new Set([...t.chatMarkedIds,...i])).slice(-2048),i}function $i(t,e){switch(e.toLowerCase()){case"queued":return t.t("chat-status-queued");case"transmitted":return t.t("chat-status-transmitted");case"relay_queued":return t.t("chat-status-relay-queued");case"received":return t.t("chat-status-received");case"delivered":return t.t("chat-status-delivered");case"read":return t.t("chat-status-read");case"expired":return t.t("chat-status-expired");case"failed":return t.t("chat-status-failed");default:return e}}function Ai(t){switch(t.toLowerCase()){case"queued":return"\u25F7";case"transmitted":return"\u2191";case"relay_queued":return"\u21BB";case"received":return"\u2193";case"delivered":case"read":return"\u2713\u2713";case"expired":return"\u231B";case"failed":return"!";default:return"\u2022"}}function Ci(t){switch(t.toLowerCase()){case"failed":case"expired":return"status-failed";case"delivered":case"read":case"received":return"status-delivered";default:return"status-pending"}}function Li(t,e){if(e){let r=e.replace(/^>\s?/gm,"").trim(),o=`> ${r.replace(/\n/g,`
> `)}`;if(t.startsWith(o))return{reply:r,text:t.slice(o.length).trimStart()};let c=t.startsWith(e)?t.slice(e.length).trimStart():t;return{reply:r,text:c}}if(!t.startsWith("> "))return{reply:"",text:t};let n=t.split(`
`),s=[],i=0;for(;i<n.length&&(n[i]??"").startsWith(">");)s.push((n[i]??"").replace(/^>\s?/,"")),i+=1;for(;i<n.length&&(n[i]??"").trim().length===0;)i+=1;return{reply:s.join(`
`).trim(),text:n.slice(i).join(`
`)}}function Os(t,e,n){let{i18n:s,state:i}=t,r=a("article",{class:e.state==="error"?"chat-attachment error":"chat-attachment",data:{attachmentId:e.id}}),o=a("div",{class:"chat-attachment-header"},[a("strong",{class:"chat-attachment-name"},[e.name]),a("span",{class:"chat-attachment-size"},[s.bytes(e.size)])]);if(r.append(o),e.previewUrl.length>0&&e.mime.startsWith("image/")){let c=a("img",{class:"chat-attachment-image",alt:s.t("chat-image-alt",{name:e.name})});c.src=e.previewUrl,r.append(c)}else e.textPreview.length>0&&r.append(a("pre",{class:"chat-attachment-preview"},[e.textPreview]));if(e.state!=="error"){let c=(i.diagnostics?.resource_transfers??[]).find(u=>u.resource_id===e.resourceId),l=e.progress,d=!1;e.state==="sent"?c&&c.total_bytes>0?(l=Math.min(100,Math.round(c.bytes_received/c.total_bytes*100)),d=c.bytes_received>=c.total_bytes):(l=e.resourceId.length>0?Math.max(l,0):100,d=e.resourceId.length>0):e.state==="ready"&&(l=100);let p=a("progress",{id:`chat-progress-${e.id}`,class:"chat-progress",ariaLabel:s.t("chat-upload-progress",{name:e.name})});p.max=100,p.value=l,r.append(p),e.state==="reading"||e.state==="sending"?r.append(a("span",{class:"explainer",id:`chat-progress-label-${e.id}`},[s.t("chat-uploading",{progress:s.richNumber(Math.round(l))})])):e.state==="sent"?r.append(a("span",{class:"explainer",id:`chat-progress-label-${e.id}`},[d?s.t("chat-transfer-complete"):s.t("chat-transfer-progress",{progress:s.richNumber(Math.round(l))})])):r.append(a("span",{class:"explainer",id:`chat-progress-label-${e.id}`},[s.t("chat-file-ready")]))}if(e.state==="sent"&&e.shareLink.length>0){let c=a("code",{class:"chat-share-link",id:`chat-share-link-${e.id}`},[e.shareLink]);r.append(c);let l=a("button",{type:"button",class:"secondary-button",ariaLabel:s.t("chat-copy-link",{name:e.name})},[s.t("share-copy")]);l.addEventListener("click",()=>{(async()=>{try{await navigator.clipboard.writeText(e.shareLink),t.setNotice(s.t("share-copied")),t.rerender()}catch{t.setError(s.t("setup-copy-failed")),t.rerender()}})()}),r.append(a("div",{class:"action-row"},[l]))}else if(e.state==="error"&&(r.append(a("p",{class:"chat-attachment-error",role:"alert"},[e.error||s.t("chat-upload-failed")])),e.contentHex.length>0)){let c=a("button",{type:"button",class:"secondary-button",id:`chat-attachment-retry-${e.id}`,ariaLabel:s.t("chat-file-preview-retry")},[s.t("chat-file-preview-retry")]);c.addEventListener("click",()=>{e.state="ready",e.error="",e.progress=0,i.error="",t.rerender()}),r.append(c)}if(n){let c=a("button",{type:"button",class:"secondary-button",id:`chat-attachment-remove-${e.id}`,ariaLabel:s.t("chat-attachment-remove",{name:e.name})},[s.t("chat-attachment-remove-label")]);c.addEventListener("click",()=>{i.attachments=i.attachments.filter(l=>l.id!==e.id),t.rerender()}),r.append(c)}return r}function Di(t,e){return t.startsWith("image/")?"image":t.startsWith("text/")||/\.(txt|md|json|toml|yaml|yml|csv|log|ts|rs|js)$/i.test(e)?"text":"other"}function Ri(t,e){return new Promise((n,s)=>{let i=new FileReader;i.addEventListener("progress",r=>{r.lengthComputable&&r.total>0&&e(Math.min(99,r.loaded/r.total*100))}),i.addEventListener("error",()=>s(new Error("reader-failed"))),i.addEventListener("load",()=>{i.result instanceof ArrayBuffer?n(new Uint8Array(i.result)):s(new Error("reader-failed"))}),i.readAsArrayBuffer(t)})}function Ti(t){let e="";for(let n of t)e+=n.toString(16).padStart(2,"0");return e}function Ni(t){let e="";for(let s=0;s<t.length;s+=32768){let i=t.subarray(s,s+32768),r="";for(let o of i)r+=String.fromCharCode(o);e+=r}return btoa(e)}function Pi(t){let e=atob(t),n=new Uint8Array(e.length);for(let s=0;s<e.length;s+=1)n[s]=e.charCodeAt(s);return n}function qi(t){let e;try{e=new URL(t)}catch{return null}if(e.protocol.toLowerCase()!=="p2p:"||e.hostname.toLowerCase()!=="file")return null;let n=e.pathname.replace(/^\/+/,"");if(!/^[A-Za-z0-9._-]{1,128}$/.test(n))return null;let s="";for(let c of(e.searchParams.get("name")??"").trim()){let l=c.codePointAt(0)??0;l>=32&&l!==127&&(s+=c)}let i=s.length>0?s.slice(0,160):n,r=(e.searchParams.get("mime")??"").trim().toLowerCase(),o=/^[a-z0-9.+-]+\/[a-z0-9.+-]+$/.test(r)?r:"application/octet-stream";return{id:n,name:i,mime:o}}function Mi(t){return["image/png","image/jpeg","image/gif","image/webp"].includes(t)}function Ii(t){return t.mime.startsWith("text/")||/\.(txt|md|json|toml|yaml|yml|csv|log|ts|rs|js)$/i.test(t.name)}function zi(t,e){let n=t.state.resourcePreviews[e.id];if(n)return n;let s={state:"loading",base64:"",error:""};return t.state.resourcePreviews[e.id]=s,(async()=>{try{let i=await t.client.readShareLink(e.id,8388608);t.state.resourcePreviews[e.id]={state:"ready",base64:i.content,error:""}}catch(i){t.state.resourcePreviews[e.id]={state:"error",base64:"",error:Z(i instanceof Error?i.message:String(i),t.i18n)}}t.rerender()})(),s}function Oi(t,e){let{i18n:n,state:s}=t,i=s.resourcePreviews[e.id]??zi(t,e),r=a("span",{class:"chat-file-link",id:`chat-file-${e.id}`,role:"group",ariaLabel:n.t("chat-file-link-label",{name:e.name})}),o=a("span",{class:"chat-file-link-header"},[a("strong",{class:"chat-file-link-name"},[e.name]),a("span",{class:"chat-file-link-mime"},[e.mime])]);if(r.append(o),i.state==="loading")return r.append(a("span",{class:"explainer"},[n.t("chat-file-preview-loading")])),r;if(i.state==="error"){r.append(a("span",{class:"chat-attachment-error",role:"alert"},[i.error||n.t("chat-file-preview-failed")]));let l=a("button",{type:"button",class:"secondary-button",ariaLabel:n.t("chat-file-preview-retry")},[n.t("chat-file-preview-retry")]);return l.addEventListener("click",()=>{delete s.resourcePreviews[e.id],t.rerender()}),r.append(l),r}if(Mi(e.mime)){let l=a("img",{class:"chat-attachment-image",alt:n.t("chat-image-alt",{name:e.name})});l.src=`data:${e.mime};base64,${i.base64}`,r.append(l)}else if(Ii(e))try{let l=new TextDecoder().decode(Pi(i.base64).slice(0,4096));r.append(a("pre",{class:"chat-attachment-preview"},[l]))}catch{r.append(a("span",{class:"explainer"},[n.t("chat-file-preview-unavailable")]))}else r.append(a("span",{class:"explainer"},[n.t("chat-file-preview-unavailable")]));let c=a("a",{class:"secondary-button chat-file-download",ariaLabel:n.t("chat-file-download",{name:e.name})},[n.t("chat-file-download",{name:e.name})]);return c.href=`data:application/octet-stream;base64,${i.base64}`,c.download=e.name,r.append(c),r}async function Vi(t,e,n){let{i18n:s,state:i}=t;if(i.attachments.length>=xi){t.setError(s.t("chat-attachment-limit")),t.rerender();return}let r={id:`att-${Date.now()}-${Math.floor(Math.random()*1e6)}`,name:e.name.slice(0,160)||s.t("chat-unnamed-file"),size:e.size,mime:e.type||"application/octet-stream",progress:0,state:"reading",shareLink:"",resourceId:"",contentHex:"",previewUrl:"",textPreview:"",error:"",peer:n};if(i.attachments.push(r),e.size>Is){r.state="error",r.error=s.t("chat-file-too-large",{max:s.bytes(Is)}),t.rerender();return}t.rerender();try{let c=await Ri(e,d=>{r.progress=d;let p=document.getElementById(`chat-progress-${r.id}`);p instanceof HTMLProgressElement&&(p.value=d);let u=document.getElementById(`chat-progress-label-${r.id}`);u&&(u.textContent=s.t("chat-uploading",{progress:s.richNumber(Math.round(d))}))});r.contentHex=Ti(c);let l=Di(r.mime,r.name);e.size<=Ms&&l==="image"?r.previewUrl=`data:${r.mime};base64,${Ni(c)}`:e.size<=Ms&&l==="text"&&(r.textPreview=new TextDecoder().decode(c.slice(0,4096)).slice(0,4096)),r.progress=100,r.state="ready",t.setNotice(s.t("chat-file-shared",{name:r.name}))}catch(o){r.state="error",r.error=o instanceof Error&&o.message==="reader-failed"?s.t("chat-upload-failed"):Z(o instanceof Error?o.message:String(o),s),t.setError(r.error)}t.rerender()}async function Vs(t,e,n){let s=Array.from(e);s.length!==0&&await Promise.allSettled(s.map(i=>Vi(t,i,n)))}function ji(t,e){let{i18n:n,state:s}=t,i=e.direction==="outbound",r=Pe(s,i?e.destination:e.source||e.destination),o=Tn(s,r)||n.t("chat-your-peer"),c=i?`${n.t("chat-you")} \u2192 ${o}`:o,{reply:l,text:d}=Li(e.body,s.messageReplies[e.id]),p=$i(n,e.status),u=a("article",{class:i?"chat-message chat-outbound":"chat-message chat-inbound",data:{messageId:e.id},ariaLabel:n.t("chat-message-label",{sender:c})}),m=a("div",{class:"chat-message-header"},[a("strong",{class:"chat-sender"},[c]),a("time",{class:"chat-time",dateTime:new Date(e.created_ms).toISOString()},[n.dateTime(e.created_ms)])]);u.append(m),l.length>0&&u.append(a("blockquote",{class:"chat-reply-quote"},[l]));let g=a("p",{class:"chat-message-body"}),h=/p2p:\/\/(?:file\/[A-Za-z0-9._-]+(?:\?[^\s]*)?|share\/[A-Za-z0-9._-]+)/g,v=0,y=h.exec(d);for(;y!==null;){let b=d.slice(v,y.index);b.length>0&&g.append(document.createTextNode(b));let k=qi(y[0]);k?g.append(Oi(t,k)):g.append(a("code",{class:"chat-inline-link"},[y[0]])),v=y.index+y[0].length,y=h.exec(d)}let f=d.slice(v);(f.length>0||d.length===0)&&g.append(document.createTextNode(f)),u.append(g);let w=a("div",{class:"chat-message-footer"},[a("span",{class:`status-pill chat-status ${Ci(e.status)}`,id:`message-status-${e.id}`},[`${Ai(e.status)} ${p}`])]),x=a("button",{type:"button",class:"secondary-button chat-reply-button",id:`message-reply-${e.id}`,ariaLabel:n.t("chat-reply-aria",{sender:c})},[n.t("chat-reply")]);return x.addEventListener("click",()=>{s.messageReplyToId=e.id,t.rerender()}),w.append(x),u.append(w),u}function Ui(t){return t.replace(/[^A-Za-z0-9_-]/g,"-").slice(0,96)||"conversation"}function Hs(t){let{i18n:e,state:n,client:s}=t,i=a("div",{class:"chat-stack",id:"chat-card"}),r=a("input",{id:"messages-search",type:"search",name:"message_search",ariaLabel:e.t("chat-search-label"),value:n.messageSearch});r.setAttribute("placeholder",e.t("chat-search-placeholder"));let o=null;r.addEventListener("input",()=>{n.messageSearch=r.value,o!==null&&window.clearTimeout(o),o=window.setTimeout(()=>{o=null,t.rerender()},150)});let c=a("div",{class:"card messages-toolbar"},[a("div",{class:"form-row chat-search-row"},[a("label",{class:"field-label",for:"messages-search"},[e.t("chat-search-label")]),r])]);if(n.messageSearch.length>0){let p=a("button",{type:"button",id:"messages-search-clear",class:"secondary-button",ariaLabel:e.t("chat-search-clear")},[e.t("chat-search-clear")]);p.addEventListener("click",()=>{n.messageSearch="",t.rerender()}),c.append(p)}i.append(c),n.messages||i.append(a("p",{class:"loading",role:"status",id:"messages-loading"},[e.t("loading")]));let l=n.messageSearch.trim().toLowerCase(),d=Us(n).slice().sort((p,u)=>{let m=Nn(n,p).at(-1)?.created_ms??0,g=Nn(n,u).at(-1)?.created_ms??0;return m!==g?g-m:Tn(n,p).localeCompare(Tn(n,u))});if(d.length===0)return i.append(a("p",{class:"empty",id:"messages-empty"},[e.t("messages-empty")])),i;for(let p of d){let u=Tn(n,p),m=Ui(p),g=Si(n,p),h=g==="online"?e.t("chat-contact-online"):g==="offline"?e.t("chat-contact-offline"):e.t("chat-contact-unknown"),v=ft(n,p).length,y=Nn(n,p).slice().sort((R,O)=>R.created_ms-O.created_ms),f=y.at(-1),w=f?f.body.replace(/\s+/g," ").trim().slice(0,72):e.t("chat-no-preview"),x=`${h}${v>0?` \xB7 ${e.t("chat-unread-count",{count:v})}`:""} \xB7 ${w}`,b=y.filter(R=>l.length===0?!0:`${R.body} ${R.source} ${R.destination} ${_e(n.contacts,R.source)} ${_e(n.contacts,R.destination)}`.toLowerCase().includes(l)),k=[],E=n.messageReplyToId?Pn(n).find(R=>R.id===n.messageReplyToId):void 0;if(E&&ht(n,E,mt(n))===p){let R=(n.messageReplies[E.id]??E.body).replace(/^>\s?.*$/gm,"").trim().slice(0,140),O=a("button",{type:"button",class:"secondary-button",ariaLabel:e.t("chat-reply-cancel")},[e.t("chat-reply-cancel")]);O.addEventListener("click",()=>{n.messageReplyToId="",t.rerender()}),k.push(a("div",{class:"chat-reply-banner",id:`messages-reply-banner-${m}`},[a("span",{},[e.t("chat-replying-to",{text:R||e.t("chat-message-fallback")})]),O]))}let C=a("div",{class:"chat-log",id:`chat-log-${m}`,role:"log",ariaLive:"polite",ariaLabel:e.t("chat-log-label"),data:{scrollKey:`chat-log:${p}`}});if(b.length===0)C.append(a("p",{class:"empty",id:`chat-empty-${m}`},[l.length>0?e.t("chat-search-empty"):e.t("messages-empty")]));else{let R="",O="",Ke=0;for(let oe of b){let Ce=e.dateOnly(oe.created_ms);Ce!==R&&(R=Ce,O="",C.append(a("div",{class:"chat-date-separator",role:"separator",ariaLabel:Ce},[Ce])));let We=`${oe.direction}:${oe.direction==="outbound"?oe.destination:oe.source}`,Ge=We===O&&oe.created_ms-Ke<=3e5,Ie=ji(t,oe);Ge&&Ie.classList.add("chat-grouped"),O=We,Ke=oe.created_ms,C.append(Ie)}}k.push(C);let z=n.sharedFiles.filter(R=>R.peer===p);if(z.length>0){let R=a("section",{class:"chat-shared-files"},[a("h3",{},[e.t("chat-shared-files-title")])]),O=a("div",{class:"chat-shared-list"});for(let Ke of z)O.append(Os(t,Ke,!1));R.append(O),k.push(R)}let S=`messages-body-${m}`,_=`messages-expiry-${m}`,$=a("p",{class:"chat-typing",id:`chat-typing-${m}`,ariaLive:"polite"},[""]),L=a("textarea",{id:S,name:"body",ariaLabel:e.t("messages-body-label")});L.rows=3,L.value=n.conversationDrafts[p]??"";let K=a("p",{class:"chat-byte-count",id:`messages-byte-count-${m}`},[e.t("chat-byte-count",{used:gt(L.value),max:Rn})]),U=a("input",{id:_,name:"expires_in_secs",type:"number",ariaLabel:e.t("messages-expiry-label"),value:n.messageDraftExpiry});U.min="0",U.addEventListener("input",()=>{n.messageDraftExpiry=U.value});let ee=a("datalist",{id:`messages-contact-options-${m}`});ee.append(a("option",{value:p},[u]));let J=a("input",{id:`chat-file-input-${m}`,type:"file",ariaLabel:e.t("chat-file-pick"),class:"visually-hidden"});J.multiple=!0,J.addEventListener("change",()=>{J.files&&Vs(t,J.files,p)});let Y=a("button",{type:"button",id:`chat-file-pick-${m}`,class:"secondary-button",ariaLabel:e.t("chat-file-pick")},[e.t("chat-file-pick")]);Y.addEventListener("click",()=>{J.click()});let D=a("div",{id:`chat-dropzone-${m}`,class:"chat-dropzone",role:"group",tabIndex:0,ariaLabel:e.t("chat-dropzone")},[a("span",{class:"chat-dropzone-icon",ariaHidden:!0},["\u2B06"]),a("span",{},[e.t("chat-dropzone")])]);D.addEventListener("click",()=>{J.click()}),D.addEventListener("keydown",R=>{(R.key==="Enter"||R.key===" ")&&(R.preventDefault(),J.click())}),D.addEventListener("dragover",R=>{R.preventDefault(),D.classList.add("dragging")}),D.addEventListener("dragleave",()=>{D.classList.remove("dragging")}),D.addEventListener("drop",R=>{R.preventDefault(),D.classList.remove("dragging");let O=R.dataTransfer?.files;O&&O.length>0&&Vs(t,O,p)});let P=()=>n.attachments.filter(R=>R.peer===p&&R.state==="ready"),V=a("button",{type:"button",id:`messages-send-${m}`,ariaLabel:e.t("messages-send"),data:{helpAnchor:"control-message-send"}},[e.t("messages-send")]),se=()=>{let R=gt(L.value);K.textContent=e.t("chat-byte-count",{used:R,max:Rn}),$.textContent=L.value.trim().length>0?e.t("chat-typing-self",{destination:u}):"",V.disabled=n.messageComposerBusy||R>Rn||L.value.trim().length===0&&P().length===0};L.addEventListener("input",()=>{n.conversationDrafts[p]=L.value,n.messageComposerCaretStart=L.selectionStart,n.messageComposerCaretEnd=L.selectionEnd,se()}),L.addEventListener("keyup",()=>{n.messageComposerCaretStart=L.selectionStart,n.messageComposerCaretEnd=L.selectionEnd}),L.addEventListener("click",()=>{n.messageComposerCaretStart=L.selectionStart,n.messageComposerCaretEnd=L.selectionEnd});let Ee=()=>{V.disabled||(async()=>{n.messageComposerBusy=!0,V.disabled=!0;try{let R=p,O=P();if(L.value.trim().length===0&&O.length===0)throw new Error(e.t("messages-required"));if(gt(L.value)>Rn)throw new Error(e.t("messages-too-long"));if(n.contacts.find(I=>I.peer===R)?.blocked)throw new Error(e.t("contact-blocked-send"));let oe=/^[0-9a-f]{32}$/.test(R)?R:n.contactEndpoints[R]??"",Ce=oe.length>0?oe:R;if(O.length>0&&oe.length===0)throw new Error(e.t("chat-file-endpoint-missing"));for(let I of O)I.state="sending",I.progress=0,I.error="";O.length>0&&t.rerender(),await Promise.all(O.map(async I=>{if(!(I.resourceId.length>0&&I.shareLink.length>0))try{let pe=await s.startResourceTransfer(oe,I.contentHex);I.resourceId=pe.resource_id,I.shareLink=`p2p://file/${pe.resource_id}?name=${encodeURIComponent(I.name)}&mime=${encodeURIComponent(I.mime)}`,I.progress=0}catch(pe){I.state="error",I.progress=0,I.error=Z(pe instanceof Error?pe.message:String(pe),e)}}));let We=O.filter(I=>I.state==="error");if(We.length>0){for(let I of O)I.state==="sending"&&(I.state="ready");throw new Error(We[0]?.error||e.t("chat-upload-failed"))}let Ge=Number.parseInt(n.messageDraftExpiry||"0",10),Ie=n.messageReplyToId,Qe="";if(Ie.length>0){let I=Pn(n).find(pe=>pe.id===Ie);Qe=n.messageReplies[Ie]??(I?.body??"").replace(/^>\s?.*$/gm,"").trim().slice(0,140)}let vn=[];Qe.length>0&&vn.push(`> ${Qe.replace(/\n/g,`
> `)}`,""),L.value.trim().length>0&&vn.push(L.value);for(let I of O)vn.push(`${I.name}: ${I.shareLink}`);let Dt=vn.join(`
`),ve;try{ve=await s.sendMessage(Ce,Dt,Number.isFinite(Ge)&&Ge>0?Ge:0)}catch(I){for(let pe of O)pe.state==="sending"&&(pe.state="ready");throw I}Qe.length>0&&(n.messageReplies[ve.message_id]=Qe);for(let I of O)I.state="sent",n.sharedFiles.push(I);n.attachments=n.attachments.filter(I=>!O.includes(I)),n.conversationDrafts[p]="",n.messageDraftBody="",n.messageReplyToId="",n.notice=e.t("messages-sent",{id:ve.message_id}),n.error="",await we(s,n),n.messages&&!n.messages.messages.some(I=>I.id===ve.message_id)&&n.messages.messages.push({id:ve.message_id,direction:"outbound",source:ve.local_id||n.messages.local_id,destination:Ce,body:Dt,envelope:ve.envelope,status:ve.status,fragments:ve.fragments,created_ms:Date.now(),expires_ms:ve.expires_at_ms})}catch(R){let O=R instanceof Error?R.message:String(R);n.error=O.startsWith("validation-")?e.t(O):Z(O,e)}n.messageComposerBusy=!1,t.rerender()})()};V.addEventListener("click",()=>{Ee()}),L.addEventListener("keydown",R=>{R.key!=="Enter"||R.shiftKey||R.isComposing||(R.preventDefault(),Ee())}),se();let fe=n.attachments.filter(R=>R.peer===p),X=[ee,$,a("div",{class:"form-row"},[a("label",{class:"field-label",for:S},[e.t("messages-body-label")]),L]),K,a("p",{class:"explainer"},[e.t("chat-enter-hint")]),J,a("div",{class:"chat-attach-row"},[Y,D])];if(fe.length>0){let R=a("div",{class:"chat-attachment-tray",id:`chat-attachment-tray-${m}`});for(let O of fe)R.append(Os(t,O,!0));X.push(R)}let de=a("details",{class:"chat-advanced",id:`chat-advanced-${m}`},[a("summary",{},[e.t("chat-advanced")]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:_},[e.t("messages-expiry-label")]),U])]);X.push(de),X.push(a("div",{class:"action-row"},[V,a("a",{class:"help-link",href:"#/docs/control-message-send",ariaLabel:e.t("help-link-aria",{control:e.t("messages-send")}),data:{helpAnchor:"control-message-send",helpControl:"messages-send"}},["?"])])),k.push(a("div",{class:"chat-composer"},[a("h3",{},[e.t("chat-composer-title")]),...X]));let Ae=M({id:`messages-contact-${m}`,title:u,description:x,openByDefault:n.selectedConversation===p,children:k});Ae.dataset.contactPeer=p,Ae.addEventListener("toggle",()=>{!(Ae instanceof HTMLDetailsElement)||!Ae.open||(n.selectedConversation=p,n.messageDraftDestination=p,vt(t,p).then(R=>{R&&t.rerender()}))}),i.append(Ae)}return i}function qn(t){return Us(t).reduce((e,n)=>e+ft(t,n).length,0)}async function vt(t,e=t.state.selectedConversation){let n=Ei(t.state,e);if(n.length===0)return!1;try{return await t.client.markMessagesRead(n),t.state.messages=await t.client.listMessages(),!0}catch{return t.state.chatMarkedIds=t.state.chatMarkedIds.filter(s=>!n.includes(s)),!1}}async function me(t,e,n="apply"){let{state:s,client:i,i18n:r}=t;if(!s.status)throw new Error(r.t("loading"));let o=s.status.generation,c=await i.applyConfig(o,e,H(`config-${n}`));return s.lastOperation=c.operation,s.plan=null,s.plannedToml="",s.planSource=null,s.settingsDraft={},s.confirmGates.networkApply=!1,s.confirmGates.connectApply=!1,await we(i,s),s.status.generation=c.generation,c}function pn(t){return t.status==="fulfilled"?t.value:null}async function Mn(t,e){let[n,s,i,r,o]=await Promise.allSettled([t.getNodeStatus(),t.explainConfig(),t.doctor(!1),t.leakTest(),t.diagnostics()]),c=pn(n),l=pn(s),d=pn(i),p=pn(r),u=pn(o),m=[];if(!c)m.push({id:"status",severity:"action",detailKey:"check-status-failed",args:{},route:"diagnostics"});else{let f=c.suite_state.toLowerCase(),w=f==="active"||f==="ok";m.push({id:"suite",severity:w?"ok":"action",detailKey:w?"check-suite-ok":"check-suite-action",args:{state:c.suite_state,suite:c.suite_id},route:"policy"}),m.push({id:"duty-cycle",severity:c.duty_cycle_compliant?"ok":"action",detailKey:c.duty_cycle_compliant?"check-duty-cycle-ok":"check-duty-cycle-action",args:{utilization:Math.round(c.airtime_utilization_permille/10)},route:"network"})}if(d?m.push({id:"doctor",severity:d.healthy?"ok":"action",detailKey:d.healthy?"check-doctor-ok":"check-doctor-action",args:{restored:d.restored_from_journal?1:0},route:"diagnostics"}):m.push({id:"doctor",severity:"notice",detailKey:"check-doctor-unavailable",args:{},route:"diagnostics"}),!p)m.push({id:"leak-test",severity:"notice",detailKey:"check-leak-unavailable",args:{},route:"diagnostics"});else{let f=p.checks.filter(w=>!w.passed).map(w=>w.name);m.push({id:"leak-test",severity:p.passed?"ok":"action",detailKey:p.passed?"check-leak-ok":"check-leak-action",args:{failed:f.length>0?f.join(", "):"unknown",passed:p.checks.length-f.length,total:p.checks.length},route:"diagnostics"})}if(c){let f=ke(e),w=dn(e);w===0?m.push({id:"peers",severity:"notice",detailKey:"check-peers-empty",args:{count:w},route:"peers-requests"}):f.length===0?m.push({id:"peers",severity:"notice",detailKey:"check-path-empty",args:{count:w},route:"peers-requests"}):m.push({id:"peers",severity:"ok",detailKey:"check-peers-ok",args:{count:w,paths:f.length},route:"overview"})}let g=u?.telemetry_consent?.active===!0||u?.service?.telemetry_enabled===!0;m.push({id:"telemetry",severity:g?"notice":"ok",detailKey:g?"check-telemetry-on":"check-telemetry-off",args:{},route:"diagnostics"});let h=l?.entries.find(f=>f.key==="routing.default_profile")?.value??c?.preset??"unknown";m.push({id:"routing",severity:"ok",detailKey:"check-routing",args:{profile:h},route:"connect"});let v=m.filter(f=>f.severity==="action").length,y=m.filter(f=>f.severity==="notice").length;return{ranAtMs:Date.now(),items:m,actions:v,notices:y}}function yt(t,e){let n=0,s=!1;for(let i of t){if(!e(i.name.toLowerCase()))continue;let r=Number.parseFloat(i.value);Number.isFinite(r)&&(n+=r,s=!0)}return s?n:null}function Bi(t){let{state:e}=t,s=ke(e).map(g=>g.rttMs),i=s.length>0?Math.round(s.reduce((g,h)=>g+h,0)/s.length):null,r=s.length>0?Math.min(...s):null,o=e.diagnostics?.metrics??[],c=null,l=null,d="unavailable",p=!1;if(e.throughputRates)c=e.throughputRates.txBps/1e6,l=e.throughputRates.rxBps/1e6,d="sampled";else if(c=yt(o,g=>g.includes("throughput")&&g.includes("path")),c===null&&(c=yt(o,g=>g.includes("tx")&&g.includes("throughput"))),l=yt(o,g=>g.includes("rx")&&g.includes("throughput")),c!==null||l!==null)d="reported";else if(e.throughputSample)d="measuring";else{let g=e.events.slice().reverse().find(h=>h.transfer!==void 0&&h.transfer!==null)?.transfer;if(g&&g.total_bytes>0&&g.time_to_complete_ms>0){let h=Math.max(0,g.total_bytes-g.bytes_done);c=(h>0?h:g.total_bytes)*8*1e3/g.time_to_complete_ms/1e6,p=!0,d="estimated"}}let u=e.diagnostics?.fast_path_sessions??[],m=u.filter(g=>g.tun_attached).length;return{connection:ge(e),peers:dn(e),avgRttMs:i,minRttMs:r,txBps:c,rxBps:l,suiteId:e.status?.suite_id??null,suiteState:e.status?.suite_state??"unknown",tunnelsAttached:m,tunnelsTotal:u.length,killSwitch:e.killSwitch,estimatedFromTransfer:p,throughputSource:d}}function un(t,e,n,s,i=""){let r=i.length>0?`metric-tile metric-${i}`:"metric-tile";return a("div",{class:r,id:t,role:"group",ariaLabel:`${e}: ${n}`},[a("span",{class:"metric-label"},[e]),a("strong",{class:"metric-value"},[n]),a("span",{class:"metric-detail"},[s])])}function Hi(t,e){return t.diagnostics?.subsystems.find(s=>s.name===e)?.detail??null}function Fi(t){let e=new Map;if(!t)return e;for(let n of t.split(/\s+/)){let s=n.indexOf("=");s<=0||e.set(n.slice(0,s),n.slice(s+1))}return e}function Ki(t){let e=["[vpn]",`enabled = ${t.vpnEnabled?"true":"false"}`,`split_tunnel = ${t.vpnSplitTunnel?"true":"false"}`,`dns_mode = "${t.vpnDnsMode}"`,`kill_switch = ${t.killSwitch?"true":"false"}`],{routes:n}=De(t.vpnRoutesText);return t.vpnExitNode.length>0&&/^[0-9a-f]{32}$/.test(t.vpnExitNode)&&e.push(`exit_node = ${JSON.stringify(t.vpnExitNode)}`),n.length>0&&e.push(`routes = [${n.map(s=>JSON.stringify(s)).join(", ")}]`),`${e.join(`
`)}
`}function Fs(t){let{i18n:e,state:n}=t,s=a("div",{class:"dashboard-stack"});if(!n.status)return s.append(a("section",{class:"card dashboard-card"},[a("h2",{class:"card-title"},[e.t("dashboard-title")]),a("p",{class:"loading",role:"status"},[e.t("loading")])])),s;let i=Bi(t),r=i.avgRttMs===null?e.t("dashboard-idle"):e.rtt(i.avgRttMs),o=i.minRttMs===null?e.t("dashboard-no-paths"):e.t("dashboard-best-rtt",{value:e.rtt(i.minRttMs)}),c=i.throughputSource==="measuring"?e.t("dashboard-throughput-measuring"):e.t("dashboard-idle"),l=i.txBps===null?c:e.throughput(i.txBps),d=i.rxBps===null?c:e.throughput(i.rxBps),p=i.throughputSource==="sampled"?"dashboard-throughput-sampled":i.throughputSource==="estimated"?"dashboard-throughput-estimated":i.throughputSource==="reported"?"dashboard-throughput-live":i.throughputSource==="measuring"?"dashboard-throughput-measuring-detail":"dashboard-throughput-unavailable",u=i.suiteState.toLowerCase()==="active"||i.suiteState.toLowerCase()==="ok",m=i.tunnelsTotal===0?e.t("dashboard-tunnel-none"):e.t("dashboard-tunnel-value",{attached:i.tunnelsAttached,total:i.tunnelsTotal}),g=i.tunnelsAttached>0,h=M({id:"overview-status",title:e.t("dashboard-title"),description:e.t("dashboard-intro"),className:"dashboard-card",children:[a("div",{class:"dashboard-grid"},[un("dashboard-connection",e.t("dashboard-connection"),e.t(`connection-${i.connection}`),`${n.status.role} \xB7 ${n.status.preset}`,i.connection==="direct"?"ok":i.connection==="blocked"?"warn":""),un("dashboard-peers",e.t("dashboard-peers"),e.richNumber(i.peers),e.t("active-peers",{count:i.peers})),un("dashboard-latency",e.t("dashboard-latency"),r,o),a("div",{class:"metric-tile",id:"dashboard-throughput",role:"group",ariaLabel:e.t("dashboard-throughput")},[a("span",{class:"metric-label"},[e.t("dashboard-throughput")]),a("div",{class:"throughput-pair"},[a("span",{class:"throughput-item"},[a("span",{class:"throughput-axis"},["Tx"]),a("strong",{class:"metric-value",id:"dashboard-tx"},[l])]),a("span",{class:"throughput-item"},[a("span",{class:"throughput-axis"},["Rx"]),a("strong",{class:"metric-value",id:"dashboard-rx"},[d])])]),a("span",{class:"metric-detail"},[e.t(p)])]),un("dashboard-encryption",e.t("dashboard-encryption"),u?e.t("dashboard-healthy"):e.t("dashboard-attention"),e.t("dashboard-suite-detail",{suite:i.suiteId===null?"\u2014":e.richNumber(i.suiteId),state:i.suiteState}),u?"ok":"warn"),un("dashboard-tunnel",e.t("dashboard-tunnel"),m,i.killSwitch?e.t("dashboard-kill-switch-on"):e.t("dashboard-kill-switch-off"),g?"ok":"")]),a("div",{class:"connection-explainer-block",id:"connection-explainer"},[a("p",{class:"explainer connection-explainer"},[`${e.t("connection-state-explain")}: ${e.t(`connection-${i.connection}-help`)} ${e.t("connection-state-source")}`]),a("p",{class:"explainer connection-why",id:"connection-why"},[a("strong",{},[e.t("connection-why-title")]),`: ${e.t(`connection-${i.connection}-help`)} ${e.t(`connection-reason-${i.connection}`)}`]),a("p",{class:"explainer"},[a("a",{class:"inline-link",href:"#/network"},[e.t("relay-open-settings")])," \xB7 ",a("a",{class:"inline-link",href:"#/settings"},[e.t("privacy-open-settings")])])]),a("div",{class:"health-strip"},[a("span",{class:g?"status-pill status-ok":"status-pill status-pending",id:"dashboard-tunnel-health"},[g?e.t("dashboard-tunnel-healthy"):e.t("dashboard-tunnel-idle")]),a("span",{class:u?"status-pill status-ok":"status-pill status-pending",id:"dashboard-crypto-health"},[e.t("dashboard-post-quantum")]),a("span",{class:n.vpnEnabled?"status-pill status-ok":"status-pill status-pending",id:"dashboard-vpn-state"},[n.vpnEnabled?e.t("dashboard-vpn-on"):e.t("dashboard-vpn-off")])])]});s.append(h);let v=a("input",{id:"vpn-toggle",type:"checkbox",name:"vpn_enabled",ariaLabel:e.t("dashboard-vpn-enable")});v.checked=n.vpnEnabled;let y=a("select",{id:"vpn-routing-mode",name:"vpn_routing_mode",ariaLabel:e.t("dashboard-vpn-routing-mode")});y.append(a("option",{value:"split"},[e.t("dashboard-vpn-split")]),a("option",{value:"full"},[e.t("dashboard-vpn-full")])),y.value=n.vpnSplitTunnel?"split":"full";let f=a("select",{id:"vpn-exit-node",name:"vpn_exit_node",ariaLabel:e.t("dashboard-vpn-exit-node")});f.append(a("option",{value:""},[e.t("dashboard-vpn-exit-auto")]));let w=n.vpnExitNode.length===0;for(let X of n.contacts){if(X.blocked)continue;let de=n.contactEndpoints[X.peer];de&&(de===n.vpnExitNode&&(w=!0),f.append(a("option",{value:de},[_e(n.contacts,X.peer)])))}w||f.append(a("option",{value:n.vpnExitNode},[n.vpnExitNode])),f.value=n.vpnExitNode;let x=a("select",{id:"vpn-dns-mode",name:"vpn_dns_mode",ariaLabel:e.t("dashboard-vpn-dns-mode")});x.append(a("option",{value:"disabled"},[e.t("dashboard-vpn-dns-disabled")]),a("option",{value:"local-split"},[e.t("dashboard-vpn-dns-local")]),a("option",{value:"remote"},[e.t("dashboard-vpn-dns-remote")])),x.value=n.vpnDnsMode;let b=a("input",{id:"vpn-kill-switch",type:"checkbox",name:"vpn_kill_switch",ariaLabel:e.t("dashboard-vpn-kill-switch")});b.checked=n.killSwitch;let k=a("input",{id:"vpn-routes",type:"text",name:"vpn_routes",ariaLabel:e.t("dashboard-vpn-routes")});k.value=n.vpnRoutesText,k.setAttribute("placeholder",e.t("dashboard-vpn-routes-placeholder"));let E=()=>{n.vpnEnabled=v.checked,n.vpnSplitTunnel=y.value==="split",n.vpnExitNode=f.value,n.vpnDnsMode=x.value==="remote"?"remote":x.value==="local-split"?"local-split":"disabled",ue(n,b.checked),n.settingsDraft["vpn.kill_switch"]=b.checked?"true":"false",n.vpnRoutesText=k.value,n.vpnDraftDirty=!0};v.addEventListener("change",()=>{v.checked&&x.value==="disabled"&&(x.value="remote"),E(),t.rerender()});for(let X of[y,f,x,b])X.addEventListener("change",()=>{E(),t.rerender()});k.addEventListener("input",()=>{E()});let C=a("button",{type:"button",id:"vpn-apply-button",ariaLabel:e.t("dashboard-vpn-apply"),disabled:n.dashboardBusy},[n.dashboardBusy?e.t("dashboard-applying"):e.t("dashboard-vpn-apply")]);C.addEventListener("click",()=>{(async()=>{if(!n.status){t.setError(e.t("loading")),t.rerender();return}E();let{defaultRoute:X}=De(n.vpnRoutesText);if(X!==null){t.setError(e.t("dashboard-vpn-routes-default-route",{route:X})),t.rerender();return}n.dashboardBusy=!0,t.setError(""),t.rerender();try{let de=await me(t,Ki(n),"vpn");n.vpnDraftDirty=!1,n.appliedVpn={enabled:n.vpnEnabled,splitTunnel:n.vpnSplitTunnel,exitNode:n.vpnExitNode,dnsMode:n.vpnDnsMode,killSwitch:n.killSwitch,routesText:n.vpnRoutesText},t.setNotice(e.t("dashboard-vpn-applied",{generation:e.richNumber(de.generation)}))}catch(de){let Ae=de instanceof Error?de.message:String(de);t.setError(Z(Ae,e))}finally{n.dashboardBusy=!1,t.rerender()}})()});let z=Rs(n),S=n.vpnEnabled&&n.vpnDnsMode==="disabled"?a("p",{class:"explainer vpn-dns-warning",id:"vpn-dns-warning",role:"note"},[e.t("dashboard-vpn-dns-disabled-note")]):null,_=n.appliedVpn,$=_?[_.enabled?e.t("dashboard-vpn-on"):e.t("dashboard-vpn-off"),_.splitTunnel?e.t("dashboard-vpn-split"):e.t("dashboard-vpn-full"),e.t(_.dnsMode==="remote"?"dashboard-vpn-dns-remote":_.dnsMode==="local-split"?"dashboard-vpn-dns-local":"dashboard-vpn-dns-disabled")].join(" \xB7 "):e.t("dashboard-vpn-unknown"),L=[a("p",{class:"intro"},[e.t("dashboard-vpn-intro")]),a("div",{class:"vpn-status-strip"},[a("p",{class:"vpn-applied-summary",id:"vpn-applied-state"},[a("strong",{},[e.t("dashboard-vpn-applied-state")]),`: ${$}`]),a("p",{class:z?"vpn-pending-note pending":"vpn-pending-note",id:"vpn-pending-state",role:"status"},[z?e.t("dashboard-vpn-pending-state"):e.t("dashboard-vpn-clean-state")])]),a("div",{class:"vpn-controls"},[a("div",{class:"form-row switch-row"},[v,a("label",{class:"field-label",for:"vpn-toggle"},[e.t("dashboard-vpn-enable")]),a("span",{class:"explainer"},[e.t("dashboard-vpn-enable-hint")])]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"vpn-routing-mode"},[e.t("dashboard-vpn-routing-mode")]),y]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"vpn-exit-node"},[e.t("dashboard-vpn-exit-node")]),f,a("span",{class:"explainer"},[e.t("dashboard-vpn-exit-note")])]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"vpn-dns-mode"},[e.t("dashboard-vpn-dns-mode")]),x]),S,a("div",{class:"form-row switch-row"},[b,a("label",{class:"field-label",for:"vpn-kill-switch"},[e.t("dashboard-vpn-kill-switch")]),a("span",{class:"explainer"},[e.t("dashboard-vpn-firewall-note")])]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"vpn-routes"},[e.t("dashboard-vpn-routes")]),k,a("span",{class:"explainer"},[e.t("dashboard-vpn-routes-note")])])]),a("div",{class:"action-row"},[C,a("a",{class:"inline-link",href:"#/network"},[e.t("dashboard-open-network")])])];s.append(M({id:"overview-vpn",title:e.t("dashboard-vpn-title"),description:e.t("dashboard-vpn-intro"),className:"vpn-card",children:L}));let K=Fi(Hi(n,"frame-transport")),U=K.get("udp_bound"),ee=U&&U!=="disabled"?U:void 0,J=K.get("udp_peers"),Y=ke(n),D=Y.filter(X=>X.kind==="added"||X.kind==="migrated"),P=n.diagnostics?D.length>0?e.t("dashboard-nat-direct",{count:D.length}):i.peers>0?e.t("dashboard-nat-relay",{count:i.peers}):e.t("dashboard-nat-waiting"):e.t("dashboard-diagnostics-unavailable"),V=ee?e.t("dashboard-port-listening",{address:ee}):n.diagnostics?e.t("dashboard-port-unbound"):e.t("dashboard-diagnostics-unavailable"),se=n.contacts.length===0?e.t("dashboard-reachability-no-contacts"):i.peers>0?e.t("dashboard-reachability-peers",{peers:i.peers,paths:Y.length}):e.t("dashboard-reachability-empty"),Ee="0.0.0.0:9443",fe=!ee&&n.diagnostics?a("button",{type:"button",id:"port-bind-default",class:"secondary-button",ariaLabel:e.t("dashboard-port-bind-default")},[e.t("dashboard-port-bind-default")]):null;return fe&&fe.addEventListener("click",()=>{n.draftToml=ss(n.draftToml,Ee),n.settingsDraft["messaging.udp_bind"]=Ee,n.planSource==="network"&&(n.plan=null,n.plannedToml="",n.planSource=null,n.confirmGates.networkApply=!1),n.error="",n.notice=e.t("dashboard-port-bind-staged"),window.location.hash="#/network"}),s.append(M({id:"overview-network-diagnostics",title:e.t("dashboard-diagnostics-title"),description:e.t("dashboard-nat-hint"),className:"network-diagnostics-card",children:[a("dl",{class:"kv-list"},[a("dt",{},[e.t("dashboard-port-status")]),a("dd",{id:"port-status"},[a("span",{class:"diagnostic-value"},[V,J?` \xB7 ${e.t("dashboard-udp-peers",{count:J})}`:""]),a("span",{class:"diagnostic-hint",id:"port-status-hint"},[ee?e.t("dashboard-port-hint"):e.t("dashboard-port-unbound-hint")]),fe]),a("dt",{},[e.t("dashboard-nat-status")]),a("dd",{id:"nat-status"},[a("span",{class:"diagnostic-value"},[P]),a("span",{class:"diagnostic-hint",id:"nat-status-hint"},[e.t("dashboard-nat-hint")])]),a("dt",{},[e.t("dashboard-reachability")]),a("dd",{id:"reachability-status"},[a("span",{class:"diagnostic-value"},[se]),a("span",{class:"diagnostic-hint",id:"reachability-status-hint"},[e.t("dashboard-reachability-hint")])])]),a("div",{class:"action-row"},[a("a",{class:"inline-link",href:"#/diagnostics"},[e.t("dashboard-open-diagnostics")]),a("a",{class:"inline-link",href:"#/setup"},[e.t("dashboard-open-setup")])])]})),s}var Ks=[null,{totalCodewords:26,dataCodewords:16,eccPerBlock:10,groups:[{blocks:1,dataCodewords:16}]},{totalCodewords:44,dataCodewords:28,eccPerBlock:16,groups:[{blocks:1,dataCodewords:28}]},{totalCodewords:70,dataCodewords:44,eccPerBlock:26,groups:[{blocks:1,dataCodewords:44}]},{totalCodewords:100,dataCodewords:64,eccPerBlock:18,groups:[{blocks:2,dataCodewords:32}]},{totalCodewords:134,dataCodewords:86,eccPerBlock:24,groups:[{blocks:2,dataCodewords:43}]},{totalCodewords:172,dataCodewords:108,eccPerBlock:16,groups:[{blocks:4,dataCodewords:27}]},{totalCodewords:196,dataCodewords:124,eccPerBlock:18,groups:[{blocks:4,dataCodewords:31}]},{totalCodewords:242,dataCodewords:154,eccPerBlock:22,groups:[{blocks:2,dataCodewords:38},{blocks:2,dataCodewords:39}]},{totalCodewords:292,dataCodewords:182,eccPerBlock:22,groups:[{blocks:3,dataCodewords:36},{blocks:2,dataCodewords:37}]},{totalCodewords:346,dataCodewords:216,eccPerBlock:26,groups:[{blocks:4,dataCodewords:43},{blocks:1,dataCodewords:44}]}],Wi=[[],[],[6,18],[6,22],[6,26],[6,30],[6,34],[6,22,38],[6,24,42],[6,26,46],[6,28,50]],Gi=213,bt=["http:","","www.w3.org","2000","svg"].join("/");function St(t,e){let n=0,s=t,i=e;for(let r=0;r<8;r+=1){(i&1)!==0&&(n^=s);let o=(s&128)!==0;s=s<<1&255,o&&(s^=29),i>>=1}return n}function Qi(t){let e=Array.from({length:t},()=>0);e[t-1]=1;let n=1;for(let s=0;s<t;s+=1){for(let i=0;i<t;i+=1)e[i]=St(e[i]??0,n),i+1<t&&(e[i]=(e[i]??0)^(e[i+1]??0));n=St(n,2)}return e}function Ji(t,e){let n=Array.from({length:e.length},()=>0);for(let s of t){let i=s^(n.shift()??0);n.push(0);for(let r=0;r<e.length;r+=1)n[r]=(n[r]??0)^St(e[r]??0,i)}return n}function wt(t,e,n){for(let s=n-1;s>=0;s-=1)t.push(e>>>s&1)}function Yi(t){if(t.length>Gi)throw new Error("qr-payload-too-large");let e=1;for(;e<=10;e+=1){let h=Ks[e];if(!h)continue;let v=h.dataCodewords*8;if(4+(e>=10?16:8)+t.length*8<=v)break}if(e>10)throw new Error("qr-payload-too-large");let n=Ks[e];if(!n)throw new Error("qr-payload-too-large");let s=[];wt(s,4,4),wt(s,t.length,e>=10?16:8);for(let h of t)wt(s,h,8);let i=n.dataCodewords*8,r=Math.min(4,i-s.length);for(let h=0;h<r;h+=1)s.push(0);for(;s.length%8!==0;)s.push(0);let o=[];for(let h=0;h<s.length;h+=8){let v=0;for(let y=0;y<8;y+=1)v=v<<1|(s[h+y]??0);o.push(v)}let c=236;for(;o.length<n.dataCodewords;)o.push(c),c=c===236?17:236;let l=[],d=[],p=Qi(n.eccPerBlock),u=0;for(let h of n.groups)for(let v=0;v<h.blocks;v+=1){let y=o.slice(u,u+h.dataCodewords);u+=h.dataCodewords,l.push(y),d.push(Ji(y,p))}if(u!==n.dataCodewords)throw new Error("qr-encoding-failed");let m=Math.max(...l.map(h=>h.length)),g=[];for(let h=0;h<m;h+=1)for(let v of l){let y=v[h];y!==void 0&&g.push(y)}for(let h=0;h<n.eccPerBlock;h+=1)for(let v of d){let y=v[h];y!==void 0&&g.push(y)}if(g.length!==n.totalCodewords)throw new Error("qr-encoding-failed");return{version:e,codewords:g}}function kt(t){let e=17+t*4,n=Array.from({length:e},()=>Array.from({length:e},()=>!1)),s=Array.from({length:e},()=>Array.from({length:e},()=>!1));return{modules:n,functions:s,size:e}}function ie(t,e,n,s){if(e<0||n<0||e>=t.size||n>=t.size)return;let i=t.modules[n],r=t.functions[n];!i||!r||(i[e]=s,r[e]=!0)}function xt(t,e,n){for(let s=-4;s<=4;s+=1)for(let i=-4;i<=4;i+=1){let r=Math.max(Math.abs(i),Math.abs(s));ie(t,e+i,n+s,r!==2&&r!==4)}}function Xi(t,e,n){for(let s=-2;s<=2;s+=1)for(let i=-2;i<=2;i+=1){let r=Math.max(Math.abs(i),Math.abs(s));ie(t,e+i,n+s,r!==1)}}function _t(t,e){let n=0|e,s=n;for(let r=0;r<10;r+=1)s=s<<1^(s>>>9)*1335;let i=(n<<10|s)^21522;for(let r=0;r<=5;r+=1)ie(t,8,r,(i>>>r&1)!==0);ie(t,8,7,(i>>>6&1)!==0),ie(t,8,8,(i>>>7&1)!==0),ie(t,7,8,(i>>>8&1)!==0);for(let r=9;r<15;r+=1)ie(t,14-r,8,(i>>>r&1)!==0);for(let r=0;r<8;r+=1)ie(t,t.size-1-r,8,(i>>>r&1)!==0);for(let r=8;r<15;r+=1)ie(t,8,t.size-15+r,(i>>>r&1)!==0);ie(t,8,t.size-8,!0)}function Zi(t,e){if(e<7)return;let n=e;for(let i=0;i<12;i+=1)n=n<<1^(n>>>11)*7973;let s=e<<12|n;for(let i=0;i<18;i+=1){let r=(s>>>i&1)!==0,o=t.size-11+i%3,c=Math.floor(i/3);ie(t,o,c,r),ie(t,c,o,r)}}function er(t,e){for(let s=0;s<t.size;s+=1)ie(t,6,s,s%2===0),ie(t,s,6,s%2===0);xt(t,3,3),xt(t,t.size-4,3),xt(t,3,t.size-4);let n=Wi[e]??[];for(let s=0;s<n.length;s+=1)for(let i=0;i<n.length;i+=1){if(s===0&&i===0||s===0&&i===n.length-1||s===n.length-1&&i===0)continue;let o=n[i],c=n[s];o!==void 0&&c!==void 0&&Xi(t,o,c)}_t(t,0),Zi(t,e)}function nr(t,e){let n=0;for(let s=t.size-1;s>=1;s-=2){s===6&&(s=5);for(let i=0;i<t.size;i+=1)for(let r=0;r<2;r+=1){let o=s-r,l=(s+1&2)===0?t.size-1-i:i,d=t.functions[l],p=t.modules[l];if(!d||!p||d[o])continue;let u=e.length*8,m=n<u&&((e[n>>>3]??0)>>>7-(n&7)&1)!==0;p[o]=m,n+=1}}}function tr(t,e,n){switch(t){case 0:return(e+n)%2===0;case 1:return n%2===0;case 2:return e%3===0;case 3:return(e+n)%3===0;case 4:return(Math.floor(e/3)+Math.floor(n/2))%2===0;case 5:return e*n%2+e*n%3===0;case 6:return(e*n%2+e*n%3)%2===0;default:return((e+n)%2+e*n%3)%2===0}}function sr(t,e){for(let n=0;n<t.size;n+=1){let s=t.modules[n],i=t.functions[n];if(!(!s||!i))for(let r=0;r<t.size;r+=1)!i[r]&&tr(e,r,n)&&(s[r]=!s[r])}}function ar(t){let e=t.length,n=0;for(let d=0;d<e;d+=1){let p=!1,u=0;for(let m=0;m<e;m+=1){let g=t[d]?.[m]===!0;g===p?(u+=1,u===5?n+=3:u>5&&(n+=1)):(p=g,u=1)}}for(let d=0;d<e;d+=1){let p=!1,u=0;for(let m=0;m<e;m+=1){let g=t[m]?.[d]===!0;g===p?(u+=1,u===5?n+=3:u>5&&(n+=1)):(p=g,u=1)}}for(let d=0;d<e-1;d+=1)for(let p=0;p<e-1;p+=1){let u=t[d]?.[p];u===t[d]?.[p+1]&&u===t[d+1]?.[p]&&u===t[d+1]?.[p+1]&&(n+=3)}let s=[!0,!1,!0,!0,!0,!1,!0,!1,!1,!1,!1],i=s.slice().reverse();for(let d=0;d<e;d+=1)for(let p=0;p<=e-11;p+=1){let u=!0,m=!0;for(let g=0;g<11;g+=1){let h=t[d]?.[p+g]===!0;h!==s[g]&&(u=!1),h!==i[g]&&(m=!1)}(u||m)&&(n+=40)}for(let d=0;d<e;d+=1)for(let p=0;p<=e-11;p+=1){let u=!0,m=!0;for(let g=0;g<11;g+=1){let h=t[p+g]?.[d]===!0;h!==s[g]&&(u=!1),h!==i[g]&&(m=!1)}(u||m)&&(n+=40)}let r=0;for(let d of t)for(let p of d)p&&(r+=1);let o=e*e,c=Math.floor(r*100/o),l=Math.abs(c-50);return n+=Math.floor(l/5)*10,n}function ir(t){let e=new TextEncoder().encode(t),{version:n,codewords:s}=Yi(e),i=kt(n);er(i,n),nr(i,s);let r=0,o=Number.POSITIVE_INFINITY,c=i.modules;for(let d=0;d<8;d+=1){let p=kt(n);p.modules=i.modules.map(m=>m.slice()),p.functions=i.functions.map(m=>m.slice()),sr(p,d),_t(p,d);let u=ar(p.modules);u<o&&(o=u,r=d,c=p.modules)}let l=kt(n);return l.modules=c,_t(l,r),l.modules}function In(t,e,n=172){let s=ir(t),i=4,r=s.length+i*2,o=document.createElementNS(bt,"svg");if(!(o instanceof SVGSVGElement))throw new Error("qr-svg-unavailable");let c=o;c.setAttribute("viewBox",`0 0 ${r} ${r}`),c.setAttribute("class","qr-svg"),c.setAttribute("role","img"),c.setAttribute("aria-label",e),c.setAttribute("width",String(n)),c.setAttribute("height",String(n)),c.setAttribute("shape-rendering","crispEdges");let l=document.createElementNS(bt,"rect");l.setAttribute("width",String(r)),l.setAttribute("height",String(r)),l.setAttribute("fill","#ffffff"),c.append(l);let d="";for(let u=0;u<s.length;u+=1){let m=s[u];if(m)for(let g=0;g<m.length;g+=1)m[g]===!0&&(d+=`M${g+i} ${u+i}h1v1h-1z`)}let p=document.createElementNS(bt,"path");return p.setAttribute("d",d),p.setAttribute("fill","#162033"),c.append(p),c}var Gs=!1,Qs=!1;function rr(t){let e=t.state,n=e.diagnostics?.service?.state_dir??e.shellDiagnostics?.state_dir??"",s=e.status?.preset??"fast-transfer",i=s==="lan-mesh"||s==="field"||s==="deep-space";return{displayName:e.messages?.local_id.trim()??"",stateDir:n,storageLocation:n.length>0?`${n.replace(/\/+$/,"")}/store-forward`:"store-forward",preset:s,vpnEnabled:e.vpnEnabled,routingMode:e.vpnSplitTunnel?"split":"full",exitNode:e.vpnExitNode,dnsMode:e.vpnDnsMode,killSwitch:e.killSwitch,natTraversal:!i,peerDiscovery:!i}}function or(t,e,n,s){return a("span",{class:e?"status-pill status-ok":"status-pill status-pending"},[t.t(e?n:s)])}function Js(t,e,n){let s=["setup-step-identity","setup-step-network","setup-step-review"],i=a("ol",{class:"wizard-step-list"});return s.forEach((r,o)=>{let c=o+1,l=!n&&c===e,d=n||c<e,p=[a("span",{class:"wizard-step-number",ariaHidden:!0},[d?"\u2713":String(c)]),a("span",{class:"wizard-step-label"},[t.t(r)])];d&&p.push(a("span",{class:"visually-hidden"},[` (${t.t("setup-done")})`]));let u=a("li",{class:l?"wizard-step-item current":d?"wizard-step-item done":"wizard-step-item",...l?{ariaCurrent:"step"}:{}},p);i.append(u)}),i}function qe(t,e,n,s,i){let r=[a("label",{class:"field-label",for:e},[t.t(n)]),s];if(i){let o=`${e}-hint`;s.setAttribute("aria-describedby",o),r.push(a("p",{class:"explainer",id:o},[t.t(i)]))}return a("div",{class:"form-row setup-field"},r)}function Ys(t){let{i18n:e,state:n,client:s}=t,i=n.setup,r=a("section",{class:"surface setup-wizard"});r.append(a("h1",{id:"surface-heading",class:"section-title"},[e.t("setup-wizard-title")," ",a("a",{class:"help-link",href:"#/docs/setup",ariaLabel:e.t("help-link-aria",{control:e.t("setup-wizard-title")}),data:{helpAnchor:"setup",helpControl:"setup-wizard-title"}},["?"])]),a("p",{class:"intro"},[e.t("setup-wizard-intro")]));let o=l=>{ne(i),l&&t.rerender()};i.completed?r.append(Js(e,i.step,!0)):r.append(a("div",{class:"wizard-progress"},[a("p",{class:"wizard-progress-label"},[e.t("setup-progress-step",{step:e.richNumber(i.step),total:e.richNumber(3)})]),Js(e,i.step,i.completed)]));let c=a("div",{class:"card wizard-card",id:"setup-step-body",ariaLive:"polite"});if(i.step===1&&!i.completed){let l=n.messages?.local_id.trim()??"",d=a("input",{id:"setup-display-name",type:"text",name:"display_name",ariaLabel:e.t("setup-display-name"),value:i.displayName});d.maxLength=64,d.addEventListener("input",()=>{i.displayName=d.value,ne(i)});let p=a("code",{id:"setup-node-key-handle"},[i.nodeKeyHandle]),u=a("code",{id:"setup-user-key-handle"},[i.userKeyHandle]),m=n.status!==null&&(n.status.suite_state.toLowerCase()==="active"||n.status.suite_state.toLowerCase()==="ok");c.append(a("h2",{class:"card-title",id:"setup-step-identity"},[e.t("setup-step-identity")]),a("p",{class:"intro"},[e.t("setup-identity-intro")]),a("dl",{class:"kv-list"},[a("dt",{},[e.t("messages-local-id")]),a("dd",{id:"setup-local-id"},[l||e.t("setup-identity-pending")]),a("dt",{},[e.t("setup-key-status")]),a("dd",{},[or(e,m,"setup-key-ready","setup-key-pending")," ",n.status?e.t("dashboard-suite-detail",{suite:e.richNumber(n.status.suite_id),state:n.status.suite_state}):e.t("loading")])]),qe(e,"setup-display-name","setup-display-name",d,"setup-display-name-hint"),a("p",{class:"explainer"},[e.t("setup-key-custody-note")]),(()=>{let g=a("details",{class:"advanced-disclosure",id:"setup-identity-advanced"},[a("summary",{id:"setup-identity-advanced-summary"},[e.t("setup-advanced")]),a("div",{class:"form-row setup-field"},[a("span",{class:"field-label"},[e.t("setup-node-key-handle")]),p]),a("div",{class:"form-row setup-field"},[a("span",{class:"field-label"},[e.t("setup-user-key-handle")]),u])]);return g.open=Gs,g.addEventListener("toggle",()=>{Gs=g.open}),g})(),a("div",{class:"action-row wizard-actions"},[(()=>{let g=a("button",{type:"button",id:"setup-next-1",ariaLabel:e.t("setup-next")},[e.t("setup-next")]);return g.addEventListener("click",()=>{i.displayName=d.value.trim(),i.nodeKeyHandle=st,i.userKeyHandle=at;let h=it(i);if(h){t.setError(e.t(h)),t.rerender();return}i.step=2,t.setError(""),o(!0)}),g})()]))}else if(i.step===2&&!i.completed){let l=n.diagnostics?.service?.state_dir??n.shellDiagnostics?.state_dir??"",d=a("input",{id:"setup-storage-location",type:"text",name:"store_forward_location",ariaLabel:e.t("setup-storage-location"),value:i.storageLocation});d.addEventListener("input",()=>{i.storageLocation=d.value,ne(i)});let p=a("select",{id:"setup-network-mode",name:"network_mode",ariaLabel:e.t("setup-network-mode")});p.append(a("option",{value:"internet"},[e.t("setup-network-mode-internet")]),a("option",{value:"lan"},[e.t("setup-network-mode-lan")]),a("option",{value:"constrained"},[e.t("setup-network-mode-constrained")])),p.value=tt(i),p.addEventListener("change",()=>{let k=p.value==="lan"?"lan":p.value==="constrained"?"constrained":"internet";os(i,k),o(!0)});let u=a("select",{id:"setup-preset",name:"preset",ariaLabel:e.t("connect-preset-label")});for(let k of cn)u.append(a("option",{value:k},[e.t(`connect-preset-${k}`)]));u.value=i.preset,u.addEventListener("change",()=>{rs(i,u.value),o(!0)});let m=a("input",{id:"setup-nat",type:"checkbox",name:"nat_traversal",ariaLabel:e.t("setup-nat"),ariaDescribedBy:"setup-nat-hint"});m.checked=i.natTraversal,m.addEventListener("change",()=>{i.natTraversal=m.checked,ne(i)});let g=a("input",{id:"setup-discovery",type:"checkbox",name:"peer_discovery",ariaLabel:e.t("setup-discovery"),ariaDescribedBy:"setup-discovery-hint"});g.checked=i.peerDiscovery,g.addEventListener("change",()=>{i.peerDiscovery=g.checked,ne(i)});let h=a("input",{id:"setup-vpn-enabled",type:"checkbox",name:"vpn_enabled",ariaLabel:e.t("dashboard-vpn-enable"),ariaDescribedBy:"setup-vpn-enabled-hint"});h.checked=i.vpnEnabled;let v=a("select",{id:"setup-routing-mode",name:"vpn_routing_mode",ariaLabel:e.t("dashboard-vpn-routing-mode")});v.append(a("option",{value:"split"},[e.t("dashboard-vpn-split")]),a("option",{value:"full"},[e.t("dashboard-vpn-full")])),v.value=i.routingMode,v.addEventListener("change",()=>{i.routingMode=v.value==="full"?"full":"split",ne(i)});let y=a("select",{id:"setup-exit-node",name:"vpn_exit_node",ariaLabel:e.t("dashboard-vpn-exit-node")});y.append(a("option",{value:""},[e.t("dashboard-vpn-exit-auto")]));let f=i.exitNode.length===0;for(let k of n.contacts){if(k.blocked)continue;let E=n.contactEndpoints[k.peer];E&&(E===i.exitNode&&(f=!0),y.append(a("option",{value:E},[k.petname||k.peer])))}f||y.append(a("option",{value:i.exitNode},[i.exitNode])),y.value=i.exitNode,y.addEventListener("change",()=>{i.exitNode=y.value,ne(i)});let w=a("select",{id:"setup-dns-mode",name:"vpn_dns_mode",ariaLabel:e.t("dashboard-vpn-dns-mode")});w.append(a("option",{value:"disabled"},[e.t("dashboard-vpn-dns-disabled")]),a("option",{value:"local-split"},[e.t("dashboard-vpn-dns-local")]),a("option",{value:"remote"},[e.t("dashboard-vpn-dns-remote")])),w.value=i.dnsMode,w.addEventListener("change",()=>{i.dnsMode=w.value==="remote"?"remote":w.value==="local-split"?"local-split":"disabled",ne(i)}),h.addEventListener("change",()=>{i.vpnEnabled=h.checked,i.vpnEnabled&&i.dnsMode==="disabled"&&(i.dnsMode="remote",w.value="remote"),o(!0)});let x=a("input",{id:"setup-kill-switch",type:"checkbox",name:"vpn_kill_switch",ariaLabel:e.t("dashboard-vpn-kill-switch"),ariaDescribedBy:"setup-kill-switch-hint"});x.checked=i.killSwitch,x.addEventListener("change",()=>{i.killSwitch=x.checked,ne(i)});let b=a("details",{class:"advanced-disclosure",id:"setup-network-advanced"},[a("summary",{id:"setup-network-advanced-summary"},[e.t("setup-advanced")]),a("dl",{class:"kv-list"},[a("dt",{},[e.t("setup-state-dir")]),a("dd",{id:"setup-state-dir"},[l||e.t("setup-state-dir-unknown")])]),qe(e,"setup-storage-location","setup-storage-location",d,"setup-storage-hint"),qe(e,"setup-preset","connect-preset-label",u,"setup-preset-hint"),qe(e,"setup-routing-mode","dashboard-vpn-routing-mode",v,"setup-routing-hint"),qe(e,"setup-exit-node","dashboard-vpn-exit-node",y,"dashboard-vpn-exit-note"),qe(e,"setup-dns-mode","dashboard-vpn-dns-mode",w),a("div",{class:"form-row switch-row"},[x,a("label",{class:"field-label",for:"setup-kill-switch"},[e.t("dashboard-vpn-kill-switch")]),a("span",{class:"explainer",id:"setup-kill-switch-hint"},[e.t("dashboard-vpn-firewall-note")])])]);b.open=Qs,b.addEventListener("toggle",()=>{Qs=b.open}),c.append(a("h2",{class:"card-title",id:"setup-step-network"},[e.t("setup-step-network")]),a("p",{class:"intro"},[e.t("setup-network-simple-intro")]),a("dl",{class:"kv-list"},[a("dt",{},[e.t("setup-smart-defaults")]),a("dd",{},[e.t("setup-smart-defaults-value")])]),qe(e,"setup-network-mode","setup-network-mode",p,"setup-network-mode-hint"),a("div",{class:"form-row switch-row"},[m,a("label",{class:"field-label",for:"setup-nat"},[e.t("setup-nat")]),a("span",{class:"explainer",id:"setup-nat-hint"},[e.t("setup-nat-hint")])]),a("div",{class:"form-row switch-row"},[g,a("label",{class:"field-label",for:"setup-discovery"},[e.t("setup-discovery")]),a("span",{class:"explainer",id:"setup-discovery-hint"},[e.t("setup-discovery-hint")])]),a("h3",{class:"wizard-subheading",id:"setup-step-vpn"},[e.t("setup-step-vpn")]),a("p",{class:"intro"},[e.t("setup-vpn-intro")]),a("div",{class:"form-row switch-row"},[h,a("label",{class:"field-label",for:"setup-vpn-enabled"},[e.t("dashboard-vpn-enable")]),a("span",{class:"explainer",id:"setup-vpn-enabled-hint"},[e.t("dashboard-vpn-enable-hint")])]),b,a("div",{class:"action-row wizard-actions"},[(()=>{let k=a("button",{type:"button",id:"setup-back-2",class:"secondary-button",ariaLabel:e.t("setup-back")},[e.t("setup-back")]);return k.addEventListener("click",()=>{i.storageLocation=d.value,i.step=1,o(!0)}),k})(),(()=>{let k=a("button",{type:"button",id:"setup-next-2",ariaLabel:e.t("setup-next")},[e.t("setup-next")]);return k.addEventListener("click",()=>{i.storageLocation=d.value.trim();let E=it(i);if(E){t.setError(e.t(E)),t.rerender();return}i.step=3,t.setError(""),o(!0)}),k})()]))}else if(i.step===3&&!i.completed){let l=$n(i),d=a("pre",{class:"toml-preview",id:"setup-toml-preview",tabIndex:0},[l]),p=a("details",{class:"advanced-disclosure",id:"setup-advanced"},[a("summary",{id:"setup-advanced-summary"},[e.t("setup-review-toml")]),a("p",{class:"explainer"},[e.t("setup-review-toml-hint")]),d]),u=a("button",{type:"button",id:"setup-apply",ariaLabel:e.t("setup-apply"),disabled:n.setupBusy},[n.setupBusy?e.t("dashboard-applying"):e.t("setup-apply")]);u.addEventListener("click",()=>{(async()=>{if(!n.status){t.setError(e.t("loading")),t.rerender();return}n.setupBusy=!0,t.setError(""),t.rerender();try{let h=await me(t,$n(n.setup),"setup");n.vpnDraftDirty=!1;try{if(!n.profiles.find(y=>y.name==="Guided setup")){let y=await s.saveProfile("Guided setup","Created by the guided first-run wizard",gs(n.setup),H("setup-profile"));n.profiles=y.profiles.map(f=>({name:f.name,description:f.description,toml:f.toml,updatedAtMs:f.updated_at_ms}))}}catch{}try{n.connectionCheck=await Mn(s,n)}catch{}n.setup.completed=!0,n.setup.step=3,n.onboardingDismissed=!0,Ue(!0),ne(n.setup),t.setNotice(e.t("setup-applied",{generation:e.richNumber(h.generation)}))}catch(h){let v=h instanceof Error?h.message:String(h);t.setError(Z(v,e))}finally{n.setupBusy=!1,t.rerender()}})()});let m=tt(i),g=i.routingMode==="full"?e.t("dashboard-vpn-full"):e.t("dashboard-vpn-split");c.append(a("h2",{class:"card-title",id:"setup-step-review"},[e.t("setup-step-review")]),a("p",{class:"intro"},[e.t("setup-review-intro")]),a("h3",{},[e.t("setup-review-summary")]),a("dl",{class:"kv-list"},[a("dt",{},[e.t("setup-display-name")]),a("dd",{id:"setup-review-name"},[i.displayName]),a("dt",{},[e.t("setup-network-mode")]),a("dd",{id:"setup-review-network-mode"},[e.t(`setup-network-mode-${m}`)]),a("dt",{},[e.t("connect-preset-label")]),a("dd",{},[e.t(`connect-preset-${i.preset}`)]),a("dt",{},[e.t("setup-storage-location")]),a("dd",{},[i.storageLocation]),a("dt",{},[e.t("dashboard-vpn-title")]),a("dd",{},[i.vpnEnabled?e.t("yes"):e.t("no")]),a("dt",{},[e.t("dashboard-vpn-routing-mode")]),a("dd",{},[g])]),p,a("div",{class:"action-row wizard-actions"},[(()=>{let h=a("button",{type:"button",id:"setup-back-3",class:"secondary-button",ariaLabel:e.t("setup-back")},[e.t("setup-back")]);return h.addEventListener("click",()=>{i.step=2,o(!0)}),h})(),u]))}else{let l=n.messages?.local_id.trim()??"",d=l.length>0?Cn(l,l,n.status?.local_endpoint_hex??""):null,p=a("div",{class:"setup-invite"});if(d){let y=a("input",{id:"setup-invite-link",type:"text",ariaLabel:e.t("setup-invite-link"),value:d});y.readOnly=!0;let f=a("button",{type:"button",id:"setup-invite-copy",ariaLabel:e.t("contact-link-copy")},[e.t("contact-link-copy")]);f.addEventListener("click",()=>{(async()=>{try{await navigator.clipboard.writeText(d),t.setNotice(e.t("contact-link-copied")),t.rerender()}catch{t.setError(e.t("setup-copy-failed")),t.rerender()}})()}),p.append(a("label",{class:"field-label",for:"setup-invite-link"},[e.t("setup-invite-link")]),y,a("div",{class:"action-row"},[f]));try{let w=In(d,e.t("setup-invite-qr-alt"),176);w.id="setup-invite-qr",p.append(a("div",{class:"qr-frame"},[w]))}catch{p.append(a("p",{class:"explainer"},[e.t("setup-invite-qr-unavailable")]))}}else p.append(a("p",{class:"empty"},[e.t("people-link-unavailable")]));let u=(n.status?.local_endpoint_hex??"").trim().toLowerCase()||l,m=a("code",{class:"safety-number",id:"setup-own-safety-number",data:{safetyPeer:u}},[e.t("safety-calculating")]);u.length>0?(async()=>{try{m.textContent=await on(u)}catch{m.textContent=e.t("safety-unavailable")}})():m.textContent=e.t("safety-local-missing"),p.append(a("div",{class:"contact-safety-block",id:"setup-own-safety-block"},[a("p",{class:"safety-label"},[e.t("safety-your-number-label")]),m,a("p",{class:"explainer"},[e.t("safety-your-number-explainer")])]));let g=ge(n),h=n.status?[[e.t("overview-connection"),e.t(`connection-${g}`)],[e.t("overview-peers"),e.t("active-peers",{count:n.status.active_peers})],[e.t("messages-local-id"),l||"\u2014"]]:[],v=a("button",{type:"button",id:"setup-restart",class:"secondary-button",ariaLabel:e.t("setup-restart")},[e.t("setup-restart")]);v.addEventListener("click",()=>{n.setup=ps(rr(t)),n.setupPlan=null,n.setupPlannedToml="",n.onboardingDismissed=!1,t.setNotice(e.t("setup-restarted")),t.rerender()}),c.append(a("h2",{class:"card-title",id:"setup-step-done-title"},[e.t("setup-step-done")]),a("p",{class:"intro"},[e.t("setup-done-intro")]),a("dl",{class:"kv-list"},h.flatMap(([y,f])=>[a("dt",{},[y??""]),a("dd",{},[f??""])])),a("h3",{},[e.t("setup-invite-title")]),a("p",{class:"explainer"},[e.t("setup-invite-intro")]),p,a("div",{class:"action-row"},[a("a",{class:"button-link",href:"#/messages",id:"setup-open-chat"},[e.t("setup-open-chat")]),a("a",{class:"button-link secondary-button",href:"#/overview",id:"setup-open-dashboard"},[e.t("setup-open-dashboard")]),a("a",{class:"button-link secondary-button",href:"#/peers-requests"},[e.t("setup-open-people")])]),a("div",{class:"action-row"},[v]))}return r.append(c),r}var cr=/^##\s+(.+?)\s+\{#([a-z0-9-]+)\}\s*$/gm;function ea(t){let e=[],n=Array.from(t.matchAll(cr));for(let s=0;s<n.length;s+=1){let i=n[s];if(!i)continue;let r=i.index+i[0].length,c=n[s+1]?.index??t.length,l=i[2]??"",d=(i[1]??"").trim();e.push({anchor:l,title:d,body:t.slice(r,c).trim()})}return e}function lr(t){let e=t.trim();return e.length===0?null:e.startsWith("#")||e.startsWith("/")&&!e.startsWith("//")||/^https?:\/\//i.test(e)?e:/^[a-z][a-z0-9+.-]*:/i.test(e)||e.startsWith("//")?null:e}function Et(t,e,n){let s=lr(e);if(!s){t.push(document.createTextNode(n));return}let i=document.createElement("a");i.href=s,i.textContent=n,/^https?:\/\//i.test(s)&&(i.rel="noopener noreferrer"),t.push(i)}function Xs(t){let e=[],n=/(`[^`]+`|\*\*[^*]+\*\*|\[[^\]]+\]\([^)\s]+\)|<https?:\/\/[^>\s]+>|https?:\/\/[^\s<]+)/g,s=0;for(let i of t.matchAll(n)){let r=i.index;r>s&&e.push(document.createTextNode(t.slice(s,r)));let o=i[0];if(o.startsWith("`")){let c=document.createElement("code");c.textContent=o.slice(1,-1),e.push(c)}else if(o.startsWith("**")){let c=document.createElement("strong");c.textContent=o.slice(2,-2),e.push(c)}else if(o.startsWith("[")){let c=o.indexOf("](");Et(e,o.slice(c+2,-1),o.slice(1,c))}else if(o.startsWith("<")){let c=o.slice(1,-1);Et(e,c,c)}else{let c=o.replace(/[),.;:]+$/g,"");Et(e,c,c),c.length<o.length&&e.push(document.createTextNode(o.slice(c.length)))}s=r+o.length}return s<t.length&&e.push(document.createTextNode(t.slice(s))),e}var Zs=new Map;function dr(t){let e=document.createDocumentFragment(),n=t.split(`
`),s=[],i=null,r=()=>{if(s.length===0)return;let c=document.createElement("p");for(let[l,d]of s.entries()){l>0&&c.append(document.createElement("br"));for(let p of Xs(d))c.append(p)}e.append(c),s=[]},o=()=>{i&&e.append(i),i=null};for(let c of n){let l=c.trimEnd();if(l.startsWith("- ")){r(),i||(i=document.createElement("ul"));let d=document.createElement("li");for(let p of Xs(l.slice(2)))d.append(p);i.append(d);continue}if(o(),l.trim()===""){r();continue}if(l.startsWith("### ")){r();let d=document.createElement("h3");d.textContent=l.slice(4),e.append(d);continue}s.push(l)}return r(),o(),e}function na(t,e){let n=Zs.get(e);n||(n=dr(e),Zs.set(e,n)),t.replaceChildren(n.cloneNode(!0))}var ia=[{route:"overview",navKey:"nav-overview",titleKey:"overview-title",anchor:"overview"},{route:"setup",navKey:"nav-setup",titleKey:"setup-wizard-title",anchor:"setup"},{route:"connect",navKey:"nav-connect",titleKey:"connect-title",anchor:"connect"},{route:"peers-requests",navKey:"nav-peers-requests",titleKey:"peers-title",anchor:"delegation"},{route:"messages",navKey:"nav-messages",titleKey:"messages-title",anchor:"messages"},{route:"workloads",navKey:"nav-workloads",titleKey:"workloads-title",anchor:"workloads"},{route:"transfers",navKey:"nav-transfers",titleKey:"transfers-title",anchor:"workloads"},{route:"sites",navKey:"nav-sites",titleKey:"sites-title",anchor:"workloads"},{route:"media",navKey:"nav-media",titleKey:"media-title",anchor:"workloads"},{route:"plugins",navKey:"nav-plugins",titleKey:"plugins-title",anchor:"workloads"},{route:"network",navKey:"nav-network",titleKey:"network-title",anchor:"network"},{route:"policy-resilience",navKey:"nav-policy-resilience",titleKey:"policy-resilience-title",anchor:"policy"},{route:"policy",navKey:"nav-policy",titleKey:"policy-title",anchor:"policy"},{route:"resilience",navKey:"nav-resilience",titleKey:"resilience-title",anchor:"resilience"},{route:"diagnostics",navKey:"nav-diagnostics",titleKey:"diagnostics-title",anchor:"diagnostics"},{route:"settings",navKey:"nav-settings",titleKey:"settings-title",anchor:"settings"},{route:"docs",navKey:"nav-docs",titleKey:"docs-title",anchor:"docs"}],pr=["overview","setup","connect","messages","delegation","workloads","network","policy","resilience","diagnostics","settings","localization","security","docs"];function j(t,e,n,s,i){let r=s??t.t(e);return a("a",{class:"help-link",href:`#/docs/${n}`,ariaLabel:t.t("help-link-aria",{control:r}),...i&&i.length>0?{title:i}:{},data:{helpAnchor:n,helpControl:e,focusKey:`help:${n}:${e}`}},["?"])}function te(t,e){return a("span",{class:"button-with-help"},[t,e])}function he(t,e,n,s,i="h1"){return a(i,{id:e,class:"section-title"},[t.t(n)," ",j(t,n,s)])}function A(t,e,n="card"){return a("section",{class:n},[a("h2",{class:"card-title"},[t]),...e])}function F(t){let e=a("dl",{class:"kv-list"});for(let[n,s]of t)e.append(a("dt",{},[n]),a("dd",{},[s]));return e}function G(t,e,n){let s=a("table",{class:"data-table"});s.append(a("caption",{},[t]));let i=a("thead"),r=a("tr");for(let c of e)r.append(a("th",{scope:"col"},[c]));i.append(r);let o=a("tbody");for(let c of n){let l=a("tr");for(let d of c)l.append(a("td",{},[d]));o.append(l)}return s.append(i,o),a("div",{class:"table-scroll",role:"region",ariaLabel:t,tabIndex:0},[s])}function W(t,e="no-data"){return a("p",{class:"empty"},[t.t(e)])}function ur(t){return typeof t=="object"&&t!==null}function ra(t,e){e&&t.planSource!==e||(t.plan=null,t.plannedToml="",t.planSource=null,(!e||e==="network")&&(t.confirmGates.networkApply=!1),(!e||e==="connect")&&(t.confirmGates.connectApply=!1))}function Q(t,e,n){t.value=e;let s=t instanceof HTMLSelectElement?"change":"input";t.addEventListener(s,()=>{n(t.value)})}async function N(t,e){try{await e(),t.rerender()}catch(n){let s=n instanceof Error?n.message:String(n);t.setError(s.startsWith("validation-")?t.i18n.t(s):Z(s,t.i18n)),t.rerender()}}function oa(t,e,n){switch(t){case"overview":return ta(n);case"setup":return Ys(n);case"connect":return xr(n);case"messages":return wr(n);case"peers-requests":return $r(n);case"workloads":case"transfers":case"sites":case"media":case"plugins":return Nr(n,t);case"network":return Ir(n);case"policy-resilience":case"policy":case"resilience":return zr(n,t);case"diagnostics":return Vr(n);case"settings":return no(n);case"docs":return ao(e,n);default:return ta(n)}}function Be(t,e,n){return a("a",{class:"inline-link",href:`#/${e}`,ariaLabel:t.t(n)},[t.t(n)])}async function ca(t){let e=await Mn(t.client,t.state);t.state.connectionCheck=e,t.setNotice(t.i18n.t("connection-check-done",{actions:e.actions,notices:e.notices}))}function gr(t){let{i18n:e,state:n}=t,s=(n.messages?.messages??[]).some(d=>d.direction==="outbound"),i=[{id:"role",done:n.setup.completed,titleKey:"setup-step-role",control:Be(e,"setup","setup-open-wizard")},{id:"check",done:n.connectionCheck!==null,titleKey:"setup-step-check",control:(()=>{let d=a("button",{type:"button",id:"setup-check-button",ariaLabel:e.t("setup-run-check")},[e.t("setup-run-check")]);return d.addEventListener("click",()=>{N(t,async()=>{await ca(t)})}),d})()},{id:"contact",done:n.contacts.length>0,titleKey:"setup-step-contact",control:Be(e,"peers-requests","setup-open-people")},{id:"message",done:s,titleKey:"setup-step-message",control:Be(e,"messages","setup-open-messages")}],r=i.filter(d=>d.done).length,o=a("ol",{class:"setup-steps",id:"setup-steps"});for(let d of i){let p=a("span",{class:d.done?"status-pill status-ok":"status-pill status-pending"},[d.done?e.t("setup-done"):e.t("setup-todo")]);o.append(a("li",{class:d.done?"setup-step done":"setup-step",id:`setup-${d.id}`},[a("span",{class:"setup-step-title"},[e.t(d.titleKey)]),p,d.control]))}let c=a("button",{type:"button",id:"setup-dismiss",ariaLabel:e.t("setup-dismiss")},[e.t("setup-dismiss")]);c.addEventListener("click",()=>{n.setupGuideHidden=!0,pt(!0),t.setNotice(e.t("setup-dismissed")),t.rerender()});let l=a("a",{class:"button-link",href:"#/setup",id:"setup-open-wizard",ariaLabel:e.t("setup-open-wizard")},[e.t("setup-open-wizard")]);return A(e.t("setup-title"),[a("p",{class:"intro"},[e.t("setup-progress",{completed:r,total:i.length})]),o,a("div",{class:"action-row"},[l,c])],"card setup-card")}function mr(t){let{i18n:e,state:n}=t,s=a("button",{type:"button",id:"connection-check-run",ariaLabel:e.t("connection-check-run"),data:{helpAnchor:"overview"}},[e.t("connection-check-run")]);s.addEventListener("click",()=>{N(t,async()=>{await ca(t)})});let i=[a("p",{class:"intro"},[e.t("connection-check-intro")]),a("div",{class:"action-row"},[te(s,j(e,"connection-check-run","control-connection-check"))])],r=n.connectionCheck;if(r){let o=r.actions>0?"connection-check-summary-actions":r.notices>0?"connection-check-summary-notices":"connection-check-summary-ok",c=a("div",{class:"connection-check-result",id:"connection-check-result"},[a("p",{class:"connection-check-summary",role:"status"},[e.t(o,{actions:r.actions,notices:r.notices})])]),l=a("ul",{class:"check-list"});for(let d of r.items){let p=e.t(d.detailKey,d.args),u=a("li",{class:`check-item check-${d.severity}`,data:{checkId:d.id}},[a("span",{class:"check-marker",ariaHidden:!0},[d.severity==="ok"?"\u2713":d.severity==="notice"?"\u2022":"!"]),a("span",{class:"check-detail"},[p])]);d.route&&u.append(Be(e,d.route,"check-open-surface")),l.append(u)}c.append(l),i.push(c)}return A(e.t("connection-check-title"),i)}function hr(t){let{i18n:e,state:n}=t,s=w=>n.explain?.entries.find(x=>x.key===w)?.value??null,i=n.diagnostics,r=i===null?e.t("privacy-unknown"):i.telemetry_consent?.active===!0||i.service?.telemetry_enabled===!0?e.t("privacy-on"):e.t("privacy-off"),o=n.killSwitch?e.t("privacy-on"):e.t("privacy-off"),c=s("routing.default_profile")??n.status?.preset??e.t("privacy-unknown"),l=s("network.enable_dht"),d=l===null?e.t("privacy-unknown"):l==="true"?e.t("privacy-on"):e.t("privacy-off"),p=s("vpn.dns_mode"),u=p==="remote"?e.t("dashboard-vpn-dns-remote"):p==="local-split"?e.t("dashboard-vpn-dns-local"):p==="disabled"?e.t("dashboard-vpn-dns-disabled"):null,m=s("dns.upstream"),g=m!==null&&m!=="null"&&m.length>0?`${e.t("dns-upstream")}: ${m}`:null,h=[u,g].filter(w=>w!==null).join(" \xB7 ")||e.t("privacy-unknown"),v=i?.support_inbox,y=v?e.t("privacy-support-value",{pending:v.pending_bundles,readers:v.authorized_readers}):e.t("privacy-off"),f=(w,x,b,k)=>[w,a("span",{},[x," ",Be(e,b,k)])];return A(e.t("privacy-summary-title"),[a("p",{class:"intro"},[e.t("privacy-summary-intro")]),F([f(e.t("privacy-telemetry"),r,"diagnostics","privacy-open-diagnostics"),f(e.t("privacy-kill-switch"),o,"network","privacy-open-network"),f(e.t("privacy-routing"),c,"connect","privacy-open-connect"),f(e.t("privacy-dht"),d,"network","privacy-open-network"),f(e.t("privacy-resolver"),h,"settings","privacy-open-settings"),f(e.t("privacy-support"),y,"diagnostics","privacy-open-diagnostics"),f(e.t("privacy-offline-pause"),n.connectivityPaused?e.t("privacy-on"):e.t("privacy-off"),"connect","privacy-open-connect")])],"card privacy-summary-card")}var fr={chat:"service-kind-chat","file-transfer":"service-kind-file-transfer",site:"service-kind-site",media:"service-kind-media",vpn:"service-kind-vpn",plugin:"service-kind-plugin",gateway:"service-kind-gateway",other:"service-kind-other"};function vr(t,e){return t.t(fr[e]??"service-kind-other")}function yr(t){let{i18n:e,state:n}=t,s=n.messages?.local_id.trim()??"",i=(n.status?.local_endpoint_hex??"").trim().toLowerCase()||s,r=[a("p",{class:"intro"},[e.t("people-intro")])],o=s.length>0?Cn(s,s,n.status?.local_endpoint_hex??""):null;if(o){let m=a("input",{id:"contact-link-value",type:"text",ariaLabel:e.t("people-your-link"),value:o});m.readOnly=!0;let g=a("button",{type:"button",id:"contact-link-copy",ariaLabel:e.t("contact-link-copy")},[e.t("contact-link-copy")]);g.addEventListener("click",()=>{N(t,async()=>{await navigator.clipboard.writeText(o),t.setNotice(e.t("contact-link-copied"))})}),r.push(a("div",{class:"contact-link-block"},[a("label",{class:"field-label",for:"contact-link-value"},[e.t("people-your-link")]),m,a("div",{class:"action-row"},[g]),(()=>{try{let h=In(o,e.t("contact-link-qr-alt"),148);return h.id="contact-link-qr",a("div",{class:"qr-frame"},[h])}catch{return a("p",{class:"explainer"},[e.t("contact-link-qr-unavailable")])}})(),a("p",{class:"explainer"},[e.t("people-link-explainer")])]))}else r.push(a("p",{class:"explainer"},[e.t("people-link-unavailable")]));let c=a("code",{class:"safety-number",id:"own-safety-number",data:{safetyPeer:i}},[e.t("safety-calculating")]);i.length>0?(async()=>{try{c.textContent=await on(i)}catch{c.textContent=e.t("safety-unavailable")}})():c.textContent=e.t("safety-local-missing"),r.push(a("div",{class:"contact-safety-block",id:"own-safety-block"},[a("p",{class:"safety-label"},[e.t("safety-your-number-label")]),c,a("p",{class:"explainer"},[e.t("safety-your-number-explainer")])]));let l=a("input",{id:"contact-add-input",type:"text",ariaLabel:e.t("contact-add-link-label")});l.setAttribute("placeholder",e.t("contact-add-link-placeholder")),n.formDrafts.contactAddLink.length===0&&n.pendingContactLink.length>0&&(n.formDrafts.contactAddLink=n.pendingContactLink),Q(l,n.formDrafts.contactAddLink,m=>{n.formDrafts.contactAddLink=m});let d=a("input",{id:"contact-add-petname",type:"text",ariaLabel:e.t("contact-add-petname-label")});if(d.setAttribute("placeholder",e.t("contact-add-petname-placeholder")),n.formDrafts.contactAddPetname.length===0&&n.pendingContactLink.length>0)try{n.formDrafts.contactAddPetname=Re(n.pendingContactLink).claimedName}catch{}Q(d,n.formDrafts.contactAddPetname,m=>{n.formDrafts.contactAddPetname=m});let p=async(m,g)=>{let h=Re(m),v=je(g,!1),y=n.contacts.find(x=>x.peer===h.peer);if(!y&&n.contacts.length>=4096)throw new Error(e.t("contact-limit"));let f=je(v||y?.petname||h.claimedName||Te(h.peer),!0),w=await t.client.mutateContact("upsert",h.peer,f,h.claimedName,H("contact-upsert"));n.contacts=$e(w.contacts),h.endpoint.length>0&&(n.contactEndpoints=xs(h.peer,h.endpoint,n.contactEndpoints)),n.pendingContactLink="",n.formDrafts.contactAddLink="",n.formDrafts.contactAddPetname="",t.setNotice(y?e.t("contact-updated"):e.t("contact-added"))},u=a("button",{type:"button",id:"contact-add-button",ariaLabel:e.t("contact-add-button")},[e.t("contact-add-button")]);if(u.addEventListener("click",()=>{N(t,async()=>{await p(l.value,d.value)})}),n.pendingContactLink.length>0)try{let m=Re(n.pendingContactLink),g=a("button",{type:"button",id:"contact-accept-button",ariaLabel:e.t("pairing-accept-button")},[e.t("pairing-accept-button")]);g.addEventListener("click",()=>{N(t,async()=>{await p(n.pendingContactLink,m.claimedName)})});let h=a("button",{type:"button",id:"contact-dismiss-button",class:"secondary-button",ariaLabel:e.t("pairing-dismiss")},[e.t("pairing-dismiss")]);h.addEventListener("click",()=>{n.pendingContactLink="",t.setNotice(e.t("pairing-dismissed")),t.rerender()}),r.push(a("section",{class:"pairing-banner",id:"pairing-accept",ariaLive:"polite"},[a("h3",{},[e.t("pairing-accept-title")]),a("p",{class:"explainer"},[e.t("pairing-accept-intro")]),F([[e.t("pairing-claimed-name"),m.claimedName||"\u2014"],[e.t("pairing-peer"),Te(m.peer)],[e.t("pairing-endpoint"),m.endpoint.length>0?e.t("pairing-endpoint-present"):e.t("pairing-endpoint-missing")]]),a("div",{class:"action-row"},[g,h])]))}catch{}if(r.push(a("div",{class:"contact-add-form"},[a("div",{class:"form-row"},[a("label",{class:"field-label",for:"contact-add-input"},[e.t("contact-add-link-label")]),l]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"contact-add-petname"},[e.t("contact-add-petname-label")]),d]),a("div",{class:"action-row"},[u])])),n.contacts.length===0)r.push(a("p",{class:"empty"},[e.t("contacts-empty")]));else{let m=a("div",{class:"contact-list",id:"contact-list"});n.contacts.forEach((g,h)=>{let v=_e(n.contacts,g.peer),y=a("span",{class:g.verified?"status-pill status-ok":"status-pill status-pending",id:`contact-verified-${h}`},[g.verified?e.t("contact-verified"):e.t("contact-unverified")]),f=a("article",{class:g.blocked?"contact-card blocked":"contact-card",ariaLabel:e.t("contact-card-label",{name:v}),data:{contactPeer:g.peer}});f.append(a("h3",{class:"contact-name"},[v," ",y])),g.blocked&&f.append(a("p",{class:"blocked-note"},[e.t("contact-blocked")])),f.append(a("p",{class:"contact-peer"},[a("code",{title:g.peer},[Te(g.peer)])])),g.claimedName.length>0&&g.claimedName!==v&&f.append(a("p",{class:"explainer"},[e.t("contact-claimed-name",{name:g.claimedName})]));let w=a("section",{class:"contact-profile",id:`contact-profile-${h}`,ariaLabel:e.t("contact-profile-label",{name:v})},[a("h4",{},[e.t("contact-profile-title")]),a("p",{class:"contact-profile-peer"},[a("span",{},[e.t("contact-profile-peer-label")])," ",a("code",{title:g.peer},[Te(g.peer)])]),a("h5",{},[e.t("contact-services-title")])]);if(g.services.length===0)w.append(a("p",{class:"empty",id:`contact-services-empty-${h}`},[e.t("contact-services-empty")]));else{let _=a("ul",{class:"contact-service-list",id:`contact-services-${h}`});g.services.forEach($=>{let L=[a("span",{class:"status-pill status-ok contact-service-signed",title:$.ownerDid},[e.t("contact-service-signed",{sequence:e.richNumber($.sequence)})])];$.expiresAtMs>0&&L.push(a("span",{class:"contact-service-expiry"},[e.t("contact-service-expires",{date:e.dateOnly($.expiresAtMs)})])),_.append(a("li",{class:"contact-service",data:{serviceId:$.id,serviceKind:$.kind}},[a("div",{class:"contact-service-head"},[a("span",{class:"status-pill contact-service-kind"},[vr(e,$.kind)]),a("strong",{class:"contact-service-label"},[$.label])]),a("code",{class:"contact-service-locator",title:$.locator},[$.locator]),a("div",{class:"contact-service-meta"},L)]))}),w.append(_)}let x=a("button",{type:"button",class:"secondary-button",id:`contact-refresh-services-${h}`,ariaLabel:e.t("contact-services-refresh-action",{name:v}),data:{focusKey:`contact-services:${g.peer}`}},[e.t("contact-services-refresh")]);x.addEventListener("click",()=>{N(t,async()=>{let _=await t.client.mutateContact("refresh_services",g.peer,"","",H("contact-services"));n.contacts=$e(_.contacts);let $=n.contacts.find(L=>L.peer===g.peer);t.setNotice($&&$.services.length>0?e.t("contact-services-refreshed",{name:v}):e.t("contact-services-none",{name:v}))})}),w.append(a("div",{class:"action-row"},[x])),f.append(w);let b=(n.contactEndpoints[g.peer]??"").trim().toLowerCase()||g.peer,k=a("code",{class:"safety-number",id:`contact-safety-${h}`,data:{safetyPeer:b}},[e.t("safety-calculating")]);(async()=>{try{k.textContent=await on(b)}catch{k.textContent=e.t("safety-unavailable")}})(),f.append(a("p",{class:"safety-label"},[e.t("safety-number-label")]),k,a("p",{class:"explainer"},[e.t("safety-number-explainer")]));let E=a("button",{type:"button",id:`contact-message-${h}`,ariaLabel:e.t("contact-message",{name:v}),disabled:g.blocked},[e.t("contact-message-action")]);E.addEventListener("click",()=>{g.blocked||(Bs(n,g.peer),t.setNotice(e.t("contact-message-ready",{name:v})),window.location.hash="#/messages")});let C=a("button",{type:"button",id:`contact-verify-${h}`,ariaLabel:g.verified?e.t("contact-unverify-action",{name:v}):e.t("contact-verify-action",{name:v})},[g.verified?e.t("contact-unverify"):e.t("contact-verify")]);C.addEventListener("click",()=>{let _=!g.verified;N(t,async()=>{let $=await t.client.mutateContact(_?"verify":"unverify",g.peer,"","",H("contact-verify"));n.contacts=$e($.contacts),t.setNotice(_?e.t("contact-marked-verified"):e.t("contact-marked-unverified"))})});let z=a("button",{type:"button",id:g.blocked?`contact-unblock-${h}`:`contact-block-${h}`,ariaLabel:g.blocked?e.t("contact-unblock-action",{name:v}):e.t("contact-block-action",{name:v}),data:{focusKey:`contact-toggle:${g.peer}`}},[g.blocked?e.t("contact-unblock"):e.t("contact-block")]);z.addEventListener("click",()=>{let _=!g.blocked;N(t,async()=>{let $=await t.client.mutateContact(_?"block":"unblock",g.peer,"","",H("contact-block"));n.contacts=$e($.contacts),t.setNotice(_?e.t("contact-blocked-notice"):e.t("contact-unblocked-notice"))})});let S=a("button",{type:"button",class:"danger-button",id:`contact-remove-${h}`,ariaLabel:e.t("contact-remove-action",{name:v}),data:{focusKey:`contact-remove:${g.peer}`}},[e.t("contact-remove")]);S.addEventListener("click",()=>{N(t,async()=>{let _=await t.client.mutateContact("remove",g.peer,"","",H("contact-remove"));n.contactEndpoints=Ss(g.peer,n.contactEndpoints),n.contacts=$e(_.contacts),t.setNotice(e.t("contact-removed"))})}),f.append(a("div",{class:"action-row"},[E,C,z,S])),m.append(f)}),r.push(m)}return A(e.t("people-title"),r,"card people-card")}function br(t){let{i18n:e,state:n}=t,s=[a("p",{class:"intro"},[e.t("profiles-intro")])];if(n.profiles.length===0)s.push(a("p",{class:"empty"},[e.t("profiles-empty")]));else{let c=a("div",{class:"profile-list",id:"profile-list"});n.profiles.forEach((l,d)=>{let p=a("article",{class:"profile-card",ariaLabel:e.t("profile-card-label",{name:l.name})});p.append(a("h3",{class:"profile-name"},[l.name])),l.description.length>0&&p.append(a("p",{class:"explainer"},[l.description])),p.append(a("details",{class:"profile-patch"},[a("summary",{},[e.t("profile-show-patch")]),a("pre",{},[l.toml])]));let u=a("button",{type:"button",id:`profile-load-${d}`,ariaLabel:e.t("profile-load-action",{name:l.name})},[e.t("profile-load")]);u.addEventListener("click",()=>{n.draftToml=l.toml,n.settingsDraft={},ra(n),n.plan=null,n.plannedToml="",n.planSource=null,t.setNotice(e.t("profile-loaded",{name:l.name})),t.rerender()});let m=a("button",{type:"button",class:"danger-button",id:`profile-delete-${d}`,ariaLabel:e.t("profile-delete-action",{name:l.name}),data:{focusKey:`profile-delete:${l.name}`}},[e.t("profile-delete")]);m.addEventListener("click",()=>{N(t,async()=>{let g=await t.client.deleteProfile(l.name,H("profile-delete"));n.profiles=rn(g.profiles),t.setNotice(e.t("profile-deleted",{name:l.name}))})}),p.append(a("div",{class:"action-row"},[u,m])),c.append(p)}),s.push(c)}let i=a("input",{id:"profile-name",type:"text",ariaLabel:e.t("profile-name-label")});i.setAttribute("placeholder",e.t("profile-name-placeholder")),Q(i,n.formDrafts.profileName,c=>{n.formDrafts.profileName=c});let r=a("input",{id:"profile-description",type:"text",ariaLabel:e.t("profile-description-label")});Q(r,n.formDrafts.profileDescription,c=>{n.formDrafts.profileDescription=c});let o=a("button",{type:"button",id:"profile-save-button",ariaLabel:e.t("profile-save")},[e.t("profile-save")]);return o.addEventListener("click",()=>{N(t,async()=>{let c=ct(i.value),l=lt(r.value),d=dt(n.draftToml);if(n.profiles.findIndex(m=>m.name===c)<0&&n.profiles.length>=32)throw new Error(e.t("profile-limit"));let u=await t.client.saveProfile(c,l,d,H("profile-save"));n.profiles=rn(u.profiles),n.formDrafts.profileName="",n.formDrafts.profileDescription="",t.setNotice(u.replaced?e.t("profile-updated",{name:c}):e.t("profile-saved",{name:c}))})}),s.push(a("div",{class:"profile-add-form"},[a("div",{class:"form-row"},[a("label",{class:"field-label",for:"profile-name"},[e.t("profile-name-label")]),i]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"profile-description"},[e.t("profile-description-label")]),r]),a("div",{class:"action-row"},[o])])),A(e.t("profiles-title"),s,"card profiles-card")}function ta(t){let{i18n:e,state:n}=t,s=a("section",{class:"surface"});s.setAttribute("aria-labelledby","surface-heading"),s.append(he(e,"surface-heading","overview-title","overview")),s.append(a("p",{class:"intro"},[e.t("overview-intro")])),s.append(Fs(t));let i=[];!n.onboardingDismissed&&!n.setupGuideHidden&&i.push(gr(t)),i.push(mr(t));let r=a("button",{type:"button",id:"refresh-status",ariaLabel:e.t("refresh"),data:{testid:"refresh-status"}},[e.t("refresh")]),o=a("div",{class:"action-row page-toolbar"},[te(r,j(e,"refresh","control-refresh"))]);if(r.addEventListener("click",()=>{N(t,async()=>{if(await we(t.client,t.state),t.state.error)throw new Error(t.state.error);t.setNotice(e.t("refreshed"))})}),n.onboardingDismissed||n.setupGuideHidden){let p=a("button",{type:"button",id:"setup-show",ariaLabel:e.t("setup-show")},[e.t("setup-show")]);p.addEventListener("click",()=>{n.onboardingDismissed=!1,n.setupGuideHidden=!1,Ue(!1),pt(!1),t.setNotice(e.t("setup-shown")),t.rerender()}),o.append(p)}o.append(a("a",{class:"inline-link",href:"#/messages",id:"overview-open-messages",ariaLabel:e.t("setup-open-messages")},[e.t("setup-open-messages")])),i.push(o),s.append(M({id:"overview-setup-check",title:e.t("setup-title"),description:e.t("connection-check-intro"),children:i}));let c=[],l=n.status;if(l){let p=ge(n),u=A(e.t("overview-status-card"),[F([[e.t("overview-role"),l.role],[e.t("overview-preset"),e.t(`connect-preset-${l.preset}`)===`connect-preset-${l.preset}`?l.preset:e.t(`connect-preset-${l.preset}`)],[e.t("overview-connection"),e.t(`connection-${p}`)],[e.t("overview-peers"),e.t("active-peers",{count:l.active_peers})]])]),m=a("details",{class:"advanced-disclosure",id:"overview-technical-details"},[a("summary",{id:"overview-technical-summary"},[e.t("overview-technical-details")]),F([[e.t("overview-generation"),e.richNumber(l.generation)],[e.t("overview-envelope"),l.envelope],[e.t("overview-queue"),e.richNumber(l.queue_depth)],[e.t("overview-airtime"),e.percent(l.airtime_utilization_permille)],[e.t("overview-suite"),`${e.richNumber(l.suite_id)} \xB7 ${l.suite_state}`],[e.t("overview-contact-window"),l.contact_window_active?e.t("contact-window-active"):e.t("contact-window-closed")]]),a("p",{class:"provenance-note"},[e.t("overview-duty-cycle",{state:l.duty_cycle_compliant?e.t("compliant"):e.t("non-compliant")})])]);if(l.policy_provenance.length>0){let g=a("ul",{class:"provenance-list"});for(let h of l.policy_provenance)g.append(a("li",{},[`${h.key} = ${h.value} `,a("span",{class:"chain"},[h.layers.join(" \u2192 ")])]));m.append(a("h3",{},[e.t("policy-provenance")]),g)}u.append(m),c.push(u)}else c.push(W(e,"loading"));let d=ke(n);return c.push(A(e.t("overview-paths"),[d.length===0?W(e,"overview-no-paths"):G(e.t("overview-paths-caption"),[e.t("overview-peer"),e.t("overview-path"),e.t("overview-kind"),e.t("overview-rtt")],d.map(p=>[p.peerId,p.pathId,p.kind,e.rtt(p.rttMs)]))])),c.push(hr(t)),s.append(M({id:"overview-details-privacy",title:e.t("privacy-summary-title"),description:e.t("privacy-summary-intro"),children:c})),s}function la(t){let{i18n:e,state:n,client:s}=t;if(n.pendingShareId.length===0)return null;let i=a("code",{class:"share-link-value",id:"pending-share-id"},[`p2p://share/${n.pendingShareId}`]),r=a("button",{type:"button",id:"pending-share-preview",ariaLabel:e.t("share-preview")},[e.t("share-preview")]);return r.addEventListener("click",()=>{N(t,async()=>{let o=await s.readShareLink(n.pendingShareId);t.setNotice(e.t("share-preview-notice",{id:o.id,size:e.richNumber(o.size_bytes),digest:o.digest_hex.slice(0,12)}))})}),A(e.t("share-links-title"),[a("p",{class:"explainer"},[e.t("deep-link-share-loaded",{id:n.pendingShareId})]),i,a("div",{class:"action-row"},[r])],"card pending-share-card")}function wr(t){let{i18n:e}=t,n=a("section",{class:"surface"});n.setAttribute("aria-labelledby","surface-heading"),n.append(he(e,"surface-heading","messages-title","messages")),n.append(a("p",{class:"intro"},[e.t("messages-description")]));let s=la(t);return s&&n.append(M({id:"messages-pending-share",title:e.t("share-links-title"),description:e.t("section-sharing-desc"),openByDefault:!0,children:[s]})),n.append(Hs(t)),n}function kr(t){let{i18n:e,state:n,client:s}=t,i=n.connectivityPaused,r=i?e.t("pause-status-paused",{reason:n.connectivityReason}):e.t("pause-status-online"),o=a("input",{id:"pause-reason",type:"text",ariaLabel:e.t("pause-reason-label")});o.setAttribute("placeholder",e.t("pause-reason-placeholder")),i?o.value=n.connectivityReason:Q(o,n.formDrafts.pauseReason,d=>{n.formDrafts.pauseReason=d});let c=a("button",{type:"button",id:i?"pause-resume-button":"pause-button",ariaLabel:i?e.t("pause-resume-action"):e.t("pause-action"),data:{focusKey:"pause-toggle"}},[i?e.t("pause-resume-action"):e.t("pause-action")]);c.addEventListener("click",()=>{N(t,async()=>{if(i){let u=await s.setConnectivityPaused(!1,"",H("pause-resume"));n.connectivityPaused=u.paused,u.paused||(n.connectivityReason=""),t.setNotice(e.t("pause-notice-resumed"));return}let d=o.value.trim();if(d.length===0)throw new Error(e.t("pause-reason-required"));if(d.length>160)throw new Error(e.t("pause-reason-required"));let p=await s.setConnectivityPaused(!0,d,H("pause"));n.connectivityPaused=p.paused,n.connectivityReason=p.paused?d:"",p.paused&&(n.formDrafts.pauseReason=""),t.setNotice(e.t("pause-notice-paused"))})});let l=[a("p",{class:"intro"},[e.t("pause-intro")]),a("p",{class:"explainer",id:"pause-status"},[r])];return i||l.push(a("div",{class:"form-row"},[a("label",{class:"field-label",for:"pause-reason"},[e.t("pause-reason-label")]),o])),l.push(a("div",{class:"action-row"},[c])),A(e.t("pause-title"),l,"card pause-card")}function xr(t){let{i18n:e,state:n}=t,s=a("section",{class:"surface"});s.setAttribute("aria-labelledby","surface-heading"),s.append(he(e,"surface-heading","connect-title","connect")),s.append(a("p",{class:"intro"},[e.t("connect-description")]));let r=a("select",{id:"connect-preset",name:"preset",ariaLabel:e.t("connect-preset-label"),ariaRequired:!0,data:{helpAnchor:"connect"}});for(let u of cn){let m=a("option",{value:u},[e.t(`connect-preset-${u}`)]);u===n.selectedPreset&&(m.selected=!0),r.append(m)}let o=a("p",{class:"explainer",id:"preset-explainer",ariaLive:"polite"},[e.t(`connect-protection-${n.selectedPreset}`)]),c=u=>{n.selectedPreset=u,t.rerender(),N(t,async()=>{await me(t,us(u),"preset"),n.selectedPreset=u,t.setNotice(e.t("connect-preset-applied",{preset:e.t(`connect-preset-${u}`)}))})};r.addEventListener("change",()=>{c(r.value)});let l=le(a("span",{},[e.t("connect-preset-label")," ",j(e,"connect-preset-label","control-connect-preset")]),e.t("connect-description"),r),d=a("ul",{class:"preset-list"});for(let u of cn){let m=a("button",{type:"button",class:u===n.selectedPreset?"preset-button selected":"preset-button",ariaLabel:e.t("connect-select-preset",{preset:e.t(`connect-preset-${u}`)}),data:{preset:u,helpAnchor:"connect",focusKey:`preset:${u}`}},[e.t(`connect-preset-${u}`)]);m.addEventListener("click",()=>{c(u)}),d.append(a("li",{},[a("span",{class:"preset-actions"},[m,j(e,`connect-preset-${u}`,"control-connect-preset")]),a("span",{class:"preset-explainer"},[e.t(`connect-protection-${u}`)])]))}let p=ge(n);return s.append(M({id:"connect-intent",title:e.t("connect-intent-title"),description:e.t("connect-intent-desc"),children:[A(e.t("connect-intent-title"),[F([[e.t("overview-preset"),n.status?e.t(`connect-preset-${n.status.preset}`):"\u2014"],[e.t("overview-connection"),e.t(`connection-${p}`)],[e.t("overview-peers"),e.t("active-peers",{count:n.status?.active_peers??0})],[e.t("connection-why-title"),`${e.t(`connection-${p}-help`)} ${e.t(`connection-reason-${p}`)}`]])])]})),s.append(M({id:"connect-presets",title:e.t("connect-presets-card"),description:e.t("connect-description"),children:[l,o,A(e.t("connect-presets-card"),[d]),a("p",{class:"explainer"},[a("a",{class:"inline-link",href:"#/messages",ariaLabel:e.t("setup-open-messages")},[e.t("setup-open-messages")])])]})),s.append(M({id:"connect-routing-capabilities",title:e.t("connect-routing-card"),description:e.t("connect-routing-desc"),collapsed:!0,children:[(()=>{let u=En(n.selectedPreset,n.selectedPreset==="anonymous");return A(e.t("connect-routing-card"),[F([[e.t("relay-profile-label"),u.defaultProfile],[e.t("connect-routing-card"),u.allowedProfiles.join(", ")],[e.t("relay-allow-label"),u.allowRelay?e.t("yes"):e.t("no")],[e.t("relay-garlic-label"),u.allowGarlic?e.t("yes"):e.t("no")]]),a("p",{},[a("a",{class:"inline-link",href:"#/network"},[e.t("connect-routing-link")])])])})()]})),s.append(M({id:"connect-pause",title:e.t("pause-title"),description:e.t("pause-intro"),children:[kr(t)]})),s}function Sr(t,e){return t.t(`provenance-${e.role}`,{signer:e.signer})}function _r(t,e,n){let s=a("article",{class:"delegation-card",ariaLabel:t.t("delegation-card-label",{requester:e.requester}),data:{delegationId:e.id}}),i=t.t(`delegation-effect-${e.effect.action}`,{resource:e.effect.resource,expires:t.dateTime(e.effect.expiresAtMs)}),r=t.relativeTime(e.effect.expiresAtMs,Date.now());s.append(a("h3",{},[t.t("granted-by",{name:e.requester,gender:e.gender})]),a("p",{class:"effect-preview"},[a("strong",{},[t.t("delegation-effect-preview")]),": ",i]),a("p",{class:"expires"},[t.t("expires-relative",{relative:r})]),a("h4",{},[t.t("delegation-provenance")]));let o=a("ol",{class:"provenance-chain"});for(let p of e.provenance)o.append(a("li",{},[Sr(t,p)]));s.append(o);let c=a("ul",{class:"scope-list"});for(let p of e.scopes)c.append(a("li",{},[p]));s.append(a("h4",{},[t.t("delegation-scopes")]),c),s.append(a("p",{class:"no-raw"},[t.t("delegation-no-raw")]));let l=a("details",{class:"developer-disclosure"},[a("summary",{},[t.t("request-developer-disclosure")]),F([[t.t("request-encoding"),e.disclosure.encoding],[t.t("request-cid"),e.disclosure.cid],[t.t("request-byte-range"),e.disclosure.byteRange]])]);s.append(l);let d=a("button",{type:"button",class:"danger-button",ariaLabel:`${t.t("delegation-revoke")} \u2014 ${e.requester}`,data:{action:"revoke",revokeFor:e.id,focusKey:`revoke:${e.id}`}},[t.t("delegation-revoke")]);return d.addEventListener("click",()=>{N(n,async()=>{if(!(await n.client.revokeDelegation(e.id,`ui-revoke-${e.id}-${Date.now()}`)).revoked)throw new Error(t.t("delegation-revoke-failed"));Ns(n.state,e.id),n.setNotice(t.t("delegation-revoked-status"))})}),s.append(a("div",{class:"action-row"},[te(d,j(t,"delegation-revoke","control-delegation-revoke"))])),s}function Er(t){let{i18n:e,state:n,client:s}=t,i=[a("p",{class:"intro"},[e.t("workspace-extras-intro")])],r=a("select",{id:"share-kind",ariaLabel:e.t("share-kind-label")});r.append(a("option",{value:"file"},[e.t("share-kind-file")]),a("option",{value:"site"},[e.t("share-kind-site")])),Q(r,n.formDrafts.shareKind||"file",y=>{n.formDrafts.shareKind=y});let o=a("input",{id:"share-target",type:"text",ariaLabel:e.t("share-target-label")});Q(o,n.formDrafts.shareTarget,y=>{n.formDrafts.shareTarget=y});let c=a("input",{id:"share-label",type:"text",ariaLabel:e.t("share-label-label")});Q(c,n.formDrafts.shareLabel,y=>{n.formDrafts.shareLabel=y});let l=a("button",{type:"button",id:"share-create-button",ariaLabel:e.t("share-create")},[e.t("share-create")]);l.addEventListener("click",()=>{N(t,async()=>{let y=await s.mutateWorkspaceExtras({action:"share_create",kind:r.value,target:o.value.trim(),label:c.value.trim(),idempotency_key:H("share-create")});n.shareLinks=y.share_links,n.formDrafts.shareTarget="",n.formDrafts.shareLabel="",t.setNotice(e.t("share-created"))})});let d=[a("h3",{},[e.t("share-links-title")]),a("p",{class:"explainer"},[e.t("share-link-explainer")])];if(n.shareLinks.length===0)d.push(a("p",{class:"empty"},[e.t("share-empty")]));else{let y=a("div",{class:"share-link-list",id:"share-link-list"});n.shareLinks.forEach((f,w)=>{let x=`p2p://share/${f.id}`,b=a("button",{type:"button",id:`share-copy-${w}`,ariaLabel:e.t("share-copy")},[e.t("share-copy")]);b.addEventListener("click",()=>{N(t,async()=>{await navigator.clipboard.writeText(x),t.setNotice(e.t("share-copied"))})});let k=a("button",{type:"button",id:`share-preview-${w}`,ariaLabel:e.t("share-preview")},[e.t("share-preview")]);k.addEventListener("click",()=>{N(t,async()=>{let C=await s.readShareLink(f.id);t.setNotice(e.t("share-preview-notice",{id:C.id,size:e.richNumber(C.size_bytes),digest:C.digest_hex.slice(0,12)}))})});let E=a("button",{type:"button",class:"danger-button",id:`share-delete-${w}`,ariaLabel:`${e.t("share-delete")} ${f.id}`,data:{focusKey:`share-delete:${f.id}`}},[e.t("share-delete")]);E.addEventListener("click",()=>{N(t,async()=>{let C=await s.mutateWorkspaceExtras({action:"share_delete",id:f.id,idempotency_key:H("share-delete")});n.shareLinks=C.share_links,t.setNotice(e.t("share-deleted"))})}),y.append(a("article",{class:"share-link-card",data:{shareId:f.id}},[a("p",{},[a("strong",{},[f.label||f.target]),` \xB7 ${f.kind}`]),a("p",{class:"explainer"},[f.target]),a("code",{class:"share-link-value"},[x]),a("div",{class:"action-row"},[b,k,E])]))}),d.push(y)}d.push(a("div",{class:"form-row"},[a("label",{class:"field-label",for:"share-kind"},[e.t("share-kind-label")]),r]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"share-target"},[e.t("share-target-label")]),o]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"share-label"},[e.t("share-label-label")]),c]),a("div",{class:"action-row"},[l])),i.push(a("section",{class:"workspace-share-section"},d));let p=a("input",{id:"sync-name",type:"text",ariaLabel:e.t("sync-name-label")});Q(p,n.formDrafts.syncName,y=>{n.formDrafts.syncName=y});let u=a("input",{id:"sync-path",type:"text",ariaLabel:e.t("sync-path-label")});Q(u,n.formDrafts.syncPath,y=>{n.formDrafts.syncPath=y});let m=a("select",{id:"sync-policy",ariaLabel:e.t("sync-policy-label")});m.append(a("option",{value:"prompt"},[e.t("sync-policy-prompt")]),a("option",{value:"prefer-local"},[e.t("sync-policy-prefer-local")]),a("option",{value:"prefer-remote"},[e.t("sync-policy-prefer-remote")])),Q(m,n.formDrafts.syncPolicy||"prompt",y=>{n.formDrafts.syncPolicy=y});let g=a("button",{type:"button",id:"sync-add-button",ariaLabel:e.t("sync-add")},[e.t("sync-add")]);g.addEventListener("click",()=>{N(t,async()=>{let y=await s.mutateWorkspaceExtras({action:"sync_add",name:p.value.trim(),target:u.value.trim(),conflict_policy:m.value,idempotency_key:H("sync-add")});n.syncFolders=y.sync_folders,n.syncConflicts=y.sync_conflicts,n.formDrafts.syncName="",n.formDrafts.syncPath="",t.setNotice(e.t("sync-created"))})});let h=[a("h3",{},[e.t("sync-folders-title")])];if(n.syncFolders.length===0)h.push(a("p",{class:"empty"},[e.t("sync-empty")]));else{let y=a("div",{class:"sync-folder-list",id:"sync-folder-list"});n.syncFolders.forEach((f,w)=>{let x=`p2p://sync?folder=${f.id}&invite=${f.invite_code}`,b=a("button",{type:"button",id:`sync-copy-invite-${w}`,ariaLabel:e.t("sync-invite-copy")},[e.t("sync-invite-copy")]);b.addEventListener("click",()=>{N(t,async()=>{await navigator.clipboard.writeText(x),t.setNotice(e.t("sync-invite-copied"))})});let k=a("button",{type:"button",id:`sync-rotate-${w}`,ariaLabel:e.t("sync-rotate")},[e.t("sync-rotate")]);k.addEventListener("click",()=>{N(t,async()=>{let C=await s.mutateWorkspaceExtras({action:"sync_rotate_invite",id:f.id,idempotency_key:H("sync-rotate")});n.syncFolders=C.sync_folders,t.setNotice(e.t("sync-invite-rotated"))})});let E=a("button",{type:"button",class:"danger-button",id:`sync-delete-${w}`,ariaLabel:`${e.t("sync-delete")} ${f.name}`,data:{focusKey:`sync-delete:${f.id}`}},[e.t("sync-delete")]);E.addEventListener("click",()=>{N(t,async()=>{let C=await s.mutateWorkspaceExtras({action:"sync_delete",id:f.id,idempotency_key:H("sync-delete")});n.syncFolders=C.sync_folders,n.syncConflicts=C.sync_conflicts,t.setNotice(e.t("sync-deleted"))})}),y.append(a("article",{class:"sync-folder-card",data:{syncFolderId:f.id}},[a("p",{},[a("strong",{},[f.name]),` \xB7 ${f.conflict_policy}`]),a("p",{class:"explainer"},[f.local_path]),a("code",{class:"sync-invite-value"},[x]),a("div",{class:"action-row"},[b,k,E])]))}),h.push(y)}h.push(a("div",{class:"form-row"},[a("label",{class:"field-label",for:"sync-name"},[e.t("sync-name-label")]),p]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"sync-path"},[e.t("sync-path-label")]),u]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"sync-policy"},[e.t("sync-policy-label")]),m]),a("div",{class:"action-row"},[g])),i.push(a("section",{class:"workspace-sync-section"},h));let v=[a("h3",{},[e.t("sync-conflicts-title")])];if(n.syncConflicts.length===0)v.push(a("p",{class:"empty"},[e.t("sync-conflicts-empty")]));else{let y=a("div",{class:"sync-conflict-list",id:"sync-conflict-list"});n.syncConflicts.forEach((f,w)=>{let x=a("article",{class:"sync-conflict-card"},[a("p",{},[a("strong",{},[f.path]),` \xB7 ${f.resolved?e.t("sync-resolved"):e.t("sync-unresolved")}`]),a("p",{class:"explainer"},[f.detail])]);if(!f.resolved){let b=a("button",{type:"button",id:`sync-resolve-${w}`,ariaLabel:e.t("sync-resolve")},[e.t("sync-resolve")]);b.addEventListener("click",()=>{N(t,async()=>{let k=await s.mutateWorkspaceExtras({action:"sync_conflict_resolve",id:f.id,resolution:e.t("sync-resolution-local"),idempotency_key:H("sync-resolve")});n.syncConflicts=k.sync_conflicts,t.setNotice(e.t("sync-conflict-resolved"))})}),x.append(a("div",{class:"action-row"},[b]))}y.append(x)}),v.push(y)}return i.push(a("section",{class:"workspace-conflicts-section"},v)),A(e.t("workspace-extras-card"),i,"card workspace-extras-card")}function $r(t){let{i18n:e,state:n}=t,s=a("section",{class:"surface"});s.setAttribute("aria-labelledby","surface-heading"),s.append(he(e,"surface-heading","peers-title","delegation")),s.append(a("p",{class:"intro"},[e.t("peers-intro")])),s.append(M({id:"contacts-pairing",title:e.t("people-title"),description:e.t("people-intro"),children:[yr(t)]})),s.append(M({id:"contacts-sharing",title:e.t("workspace-extras-card"),description:e.t("section-sharing-desc"),collapsed:!0,children:[Er(t)]}));let i=la(t);i&&s.append(M({id:"contacts-pending-share",title:e.t("share-links-title"),description:e.t("section-sharing-desc"),openByDefault:!0,children:[i]}));let r=A(e.t("requests-title"),[]);r.append(a("p",{class:"intro"},[e.t("requests-intro")]));let o=n.delegations.length;if(r.append(a("p",{class:"delegation-count"},[e.t("delegation-count",{count:o})])),o===0)r.append(W(e,"requests-empty"));else for(let c of n.delegations)r.append(_r(e,c,t));return n.revokedIds.length>0&&r.append(a("p",{class:"revoked-summary"},[e.t("delegation-revoked-count",{count:n.revokedIds.length})])),s.append(M({id:"contacts-requests",title:e.t("requests-title"),description:e.t("requests-intro"),children:[r]})),n.status&&s.append(M({id:"contacts-summary",title:e.t("peers-summary-card"),description:e.t("section-status-desc"),collapsed:!0,children:[A(e.t("peers-summary-card"),[F([[e.t("overview-peers"),e.t("active-peers",{count:n.status.active_peers})],[e.t("overview-connection"),e.t(`connection-${ge(n)}`)]])])]})),s}function da(t){let e="";for(let n of t)e+=n.toString(16).padStart(2,"0");return e}function Ar(t){return new Promise((e,n)=>{let s=new FileReader;s.addEventListener("error",()=>n(new Error("reader-failed"))),s.addEventListener("load",()=>{s.result instanceof ArrayBuffer?e(da(new Uint8Array(s.result))):n(new Error("reader-failed"))}),s.readAsArrayBuffer(t)})}function Cr(t,e){let{i18n:n,state:s,client:i}=t,r=a("div",{class:"action-row workload-row-actions"}),o=[{action:"start"},{action:"stop",danger:!0},{action:"restart"}];for(let c of o){let l=a("button",{type:"button",id:`workload-${e.id}-${c.action}`,class:c.danger?"secondary-button workload-action-button":"workload-action-button",ariaLabel:n.t(`workload-action-aria-${c.action}`,{id:e.id})},[n.t(`workload-action-${c.action}`)]);l.addEventListener("click",()=>{N(t,async()=>{let d=await i.workloadAction(e.id,c.action,H(`workload-${c.action}`));s.lastOperation=d,s.notice=n.t("workload-action-done",{id:e.id,action:n.t(`workload-action-${c.action}`),state:d.state}),s.error="",await we(i,s)})}),r.append(l)}return r}function gn(t,e){let{i18n:n}=t;return e.length===0?W(n,"workloads-empty"):a("div",{class:"workload-table-block"},[G(n.t("workloads-caption"),[n.t("workload-id"),n.t("workload-kind"),n.t("workload-state"),n.t("workload-cause"),n.t("workload-restarts"),n.t("workload-actions")],e.map(s=>[s.id,s.kind,s.state,s.cause||"\u2014",n.richNumber(s.restart_count),Cr(t,s)]))])}function Lr(t){let{i18n:e,state:n,client:s}=t,i="transfer-destination",r=a("input",{id:i,type:"text",name:"transfer_destination",ariaLabel:e.t("transfer-destination-label")});r.setAttribute("placeholder",e.t("transfer-destination-placeholder")),r.setAttribute("list","transfer-destination-options"),Q(r,n.formDrafts.transferDestination,h=>{n.formDrafts.transferDestination=h});let o=a("datalist",{id:"transfer-destination-options"});for(let h of n.contacts){let v=n.contactEndpoints[h.peer];v&&o.append(a("option",{value:v},[_e(n.contacts,h.peer)]))}let c="transfer-payload",l=a("textarea",{id:c,name:"transfer_payload",ariaLabel:e.t("transfer-payload-label")});l.rows=3,Q(l,n.formDrafts.transferPayload,h=>{n.formDrafts.transferPayload=h});let d="transfer-file-input",p=a("input",{id:d,type:"file",name:"transfer_file",ariaLabel:e.t("transfer-file-label")});p.addEventListener("change",()=>{let h=p.files?.[0];if(!h){n.transferFileHex="",n.transferFileName="";return}(async()=>{try{n.transferFileHex=await Ar(h),n.transferFileName=h.name}catch{n.transferFileHex="",n.transferFileName="",t.setError(e.t("transfer-start-required"))}t.rerender()})()});let u=a("button",{type:"button",id:"transfer-start-button",ariaLabel:e.t("transfer-start-button")},[e.t("transfer-start-button")]);u.addEventListener("click",()=>{N(t,async()=>{let h=r.value.trim().toLowerCase();if(!/^[0-9a-f]{32}$/.test(h))throw new Error(e.t("transfer-start-required"));let v=n.transferFileHex;if(v.length===0){let f=l.value;if(f.trim().length===0)throw new Error(e.t("transfer-start-required"));v=da(new TextEncoder().encode(f))}let y=await s.startResourceTransfer(h,v);n.transferStartNotice=e.t("transfer-started",{id:y.resource_id,bytes:e.richNumber(y.bytes)}),n.transferFileHex="",n.transferFileName="",n.formDrafts.transferDestination="",n.formDrafts.transferPayload="",t.setNotice(n.transferStartNotice),await we(s,n)})});let m=[a("p",{class:"intro"},[e.t("transfer-start-desc")]),o,a("div",{class:"form-row"},[a("label",{class:"field-label",for:i},[e.t("transfer-destination-label")]),r]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:c},[e.t("transfer-payload-label")]),l]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:d},[e.t("transfer-file-label")]),p])];n.transferFileName.length>0&&m.push(a("p",{class:"explainer",id:"transfer-file-selected"},[n.transferFileName])),m.push(a("div",{class:"action-row"},[te(u,j(e,"transfer-start-button","control-start-transfer"))])),n.transferStartNotice.length>0&&m.push(a("p",{class:"provenance-note",id:"transfer-start-result",role:"status"},[n.transferStartNotice]));let g=A(e.t("transfer-start-title"),m,"card transfer-start-card");return g.id="transfer-start-panel",g}function Dr(t){let{i18n:e,state:n}=t,s=n.diagnostics?.resource_transfers??[];return A(e.t("transfer-current-title"),[s.length===0?W(e,"transfer-current-empty"):G(e.t("transfer-current-title"),[e.t("diagnostics-resource-id"),e.t("diagnostics-resource-direction"),e.t("diagnostics-resource-state"),e.t("diagnostics-resource-progress"),e.t("diagnostics-resource-bytes")],s.map(i=>[i.resource_id,i.direction,i.state,`${i.chunks_received}/${i.chunks_total}`,`${i.bytes_received}/${i.total_bytes}`]))],"card active-transfers-card")}function Rr(t){let{i18n:e,state:n,client:s}=t,i="site-host-target",r=a("input",{id:i,type:"text",name:"site_host_target",ariaLabel:e.t("site-host-target-label")});r.setAttribute("placeholder",e.t("site-host-target-placeholder")),Q(r,n.formDrafts.siteHostTarget,v=>{n.formDrafts.siteHostTarget=v});let o="site-host-label",c=a("input",{id:o,type:"text",name:"site_host_label",ariaLabel:e.t("site-host-label-label")});Q(c,n.formDrafts.siteHostLabel,v=>{n.formDrafts.siteHostLabel=v});let l="site-host-expiry",d=a("input",{id:l,type:"number",name:"site_host_expiry",ariaLabel:e.t("site-host-expiry-label")});d.min="0",Q(d,n.formDrafts.siteHostExpiry,v=>{n.formDrafts.siteHostExpiry=v});let p=a("button",{type:"button",id:"site-host-button",ariaLabel:e.t("site-host-button")},[e.t("site-host-button")]);p.addEventListener("click",()=>{N(t,async()=>{let v=r.value.trim();if(v.length===0)throw new Error(e.t("site-host-required"));let y=Number.parseInt(d.value||"0",10),f=Number.isFinite(y)&&y>0?Date.now()+y*1e3:0,w=new Set(n.shareLinks.map(k=>k.id)),x=await s.mutateWorkspaceExtras({action:"share_create",kind:"site",target:v,label:c.value.trim(),expires_at_ms:f,idempotency_key:H("site-host")}),b=x.share_links.find(k=>!w.has(k.id));n.shareLinks=x.share_links,n.formDrafts.siteHostTarget="",n.formDrafts.siteHostLabel="",n.formDrafts.siteHostExpiry="0",t.setNotice(e.t("site-hosted",{id:b?.id??""}))})});let u=n.shareLinks.filter(v=>v.kind==="site"),m=[a("p",{class:"intro"},[e.t("site-host-desc")]),a("p",{class:"explainer",id:"site-gateway-url"},[e.t("site-gateway-link",{url:["http:","","127.0.0.1:9443","p2p","<site>","index.html"].join("/")})]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:i},[e.t("site-host-target-label")]),r]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:o},[e.t("site-host-label-label")]),c]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:l},[e.t("site-host-expiry-label")]),d]),a("div",{class:"action-row"},[te(p,j(e,"site-host-button","control-host-site"))])],g=a("div",{class:"site-link-list",id:"site-share-link-list"},[a("h3",{},[e.t("site-links-title")])]);u.length===0?g.append(a("p",{class:"empty"},[e.t("site-links-empty")])):u.forEach((v,y)=>{let f=`p2p://share/${v.id}`,w=a("button",{type:"button",id:`site-link-copy-${y}`,class:"secondary-button",ariaLabel:e.t("share-copy")},[e.t("share-copy")]);w.addEventListener("click",()=>{N(t,async()=>{await navigator.clipboard.writeText(f),t.setNotice(e.t("share-copied"))})});let x=a("button",{type:"button",id:`site-link-preview-${y}`,class:"secondary-button",ariaLabel:e.t("share-preview")},[e.t("share-preview")]);x.addEventListener("click",()=>{N(t,async()=>{let k=await s.readShareLink(v.id);t.setNotice(e.t("share-preview-notice",{id:k.id,size:e.richNumber(k.size_bytes),digest:k.digest_hex.slice(0,12)}))})});let b=a("button",{type:"button",id:`site-link-delete-${y}`,class:"danger-button",ariaLabel:`${e.t("share-delete")} ${v.id}`},[e.t("share-delete")]);b.addEventListener("click",()=>{N(t,async()=>{let k=await s.mutateWorkspaceExtras({action:"share_delete",id:v.id,idempotency_key:H("site-unhost")});n.shareLinks=k.share_links,t.setNotice(e.t("share-deleted"))})}),g.append(a("article",{class:"site-link-card",data:{shareLinkId:v.id}},[a("p",{},[a("strong",{},[v.label||v.target])]),a("code",{class:"share-link-value"},[f]),a("p",{class:"explainer"},[v.target]),a("div",{class:"action-row"},[w,x,b])]))}),m.push(g);let h=A(e.t("site-host-title"),m,"card site-host-card");return h.id="site-host-panel",h}function Tr(t){let{i18n:e,state:n}=t,s=(h,v)=>n.settingsDraft[h]??Ne(n,h)?.value??v,i="media-ptt-enabled",r=a("input",{id:i,type:"checkbox",name:"media_ptt_enabled",ariaLabel:e.t("media-ptt-label")});r.checked=s("media.ptt_enabled","false")==="true",r.addEventListener("change",()=>{n.settingsDraft["media.ptt_enabled"]=r.checked?"true":"false"});let o="media-video-enabled",c=a("input",{id:o,type:"checkbox",name:"media_video_enabled",ariaLabel:e.t("media-video-label")});c.checked=s("media.video_enabled","false")==="true",c.addEventListener("change",()=>{n.settingsDraft["media.video_enabled"]=c.checked?"true":"false"});let l="media-max-fps",d=a("input",{id:l,type:"number",name:"media_max_video_fps",ariaLabel:e.t("media-fps-label")});d.min="1",d.max="5",d.value=s("media.max_video_fps","2"),d.addEventListener("input",()=>{n.settingsDraft["media.max_video_fps"]=d.value});let p="media-max-bitrate",u=a("input",{id:p,type:"number",name:"media_max_video_bitrate_bps",ariaLabel:e.t("media-bitrate-label")});u.min="100000",u.max="2000000",u.value=s("media.max_video_bitrate_bps","500000"),u.addEventListener("input",()=>{n.settingsDraft["media.max_video_bitrate_bps"]=u.value});let m=a("button",{type:"button",id:"media-stage-button",ariaLabel:e.t("media-stage-button")},[e.t("media-stage-button")]);m.addEventListener("click",()=>{N(t,async()=>{let h=Number.parseInt(d.value,10),v=Number.parseInt(u.value,10);if(!Number.isFinite(h)||h<1||h>5||!Number.isFinite(v)||v<1e5||v>2e6)throw new Error(e.t("media-invalid"));let y=Zn({"media.ptt_enabled":r.checked?"true":"false","media.video_enabled":c.checked?"true":"false","media.max_video_fps":String(h),"media.max_video_bitrate_bps":String(v)});await me(t,y,"media"),t.setNotice(e.t("media-settings-applied"))})});let g=A(e.t("media-control-title"),[a("p",{class:"intro"},[e.t("media-control-desc")]),a("div",{class:"form-row"},[r,a("label",{class:"field-label",for:i},[e.t("media-ptt-label")])]),a("div",{class:"form-row"},[c,a("label",{class:"field-label",for:o},[e.t("media-video-label")])]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:l},[e.t("media-fps-label")]),d]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:p},[e.t("media-bitrate-label")]),u]),a("div",{class:"action-row"},[te(m,j(e,"media-stage-button","control-media-controls"))])],"card media-control-card");return g.id="media-control-panel",g}function Nr(t,e){let{i18n:n,state:s}=t,i=a("section",{class:"surface"});i.setAttribute("aria-labelledby","surface-heading"),i.append(he(n,"surface-heading","workloads-title","workloads")),i.append(a("p",{class:"intro"},[n.t("section-workloads-desc")])),i.append(M({id:"workloads-transfers",title:n.t("transfers-title"),description:n.t("section-workloads-desc"),children:[A(n.t("transfers-title"),[gn(t,ln(s.workloads,"transfer"))]),Lr(t),Dr(t)]}));let r=[A(n.t("sites-title"),[gn(t,ln(s.workloads,"site"))]),Rr(t)],o=Ne(s,"sites.aliases");o&&r.push(A(n.t("sites-config-card"),[pa(n,"sites.aliases",o)])),i.append(M({id:"workloads-sites",title:n.t("sites-title"),description:n.t("section-workloads-desc"),children:r}));let c=[A(n.t("media-title"),[gn(t,ln(s.workloads,"media"))]),Tr(t)],l=s.events.filter(p=>p.media);if(l.length>0){let p=l.map(u=>[u.media?.session_id??"",u.media?.kind??"",u.media?.state??"",u.media?.bitrate_bps?n.richNumber(u.media.bitrate_bps):"\u2014"]);c.push(A(n.t("media-sessions-card"),[G(n.t("media-sessions-caption"),[n.t("media-session"),n.t("media-kind"),n.t("media-state"),n.t("media-bitrate")],p)]))}i.append(M({id:"workloads-media",title:n.t("media-title"),description:n.t("section-workloads-desc"),children:c})),i.append(M({id:"workloads-plugins",title:n.t("plugins-title"),description:n.t("section-workloads-desc"),children:[Pr(t,!0)],collapsed:!0}));let d=s.workloads.filter(p=>!["transfer","site","media","plugin"].includes(p.kind));return i.append(M({id:"workloads-other",title:n.t("workloads-other-title"),description:n.t("workloads-other-desc"),children:[A(n.t("workloads-other-title"),[gn(t,d)])]})),i}function Pr(t,e=!1){let{i18n:n,state:s}=t,i=e?a("div",{class:"plugins-embedded"}):a("section",{class:"surface"});e||(i.setAttribute("aria-labelledby","surface-heading"),i.append(he(n,"surface-heading","plugins-title","workloads"))),i.append(A(n.t("plugins-title"),[gn(t,ln(s.workloads,"plugin"))]));let o=s.events.filter(f=>f.plugin).map(f=>[f.plugin?.plugin_id??"",f.plugin?.status??"",f.plugin?.fuel_used===void 0?n.t("plugin-accounting-unavailable"):n.t("plugin-fuel",{fuel:n.richNumber(f.plugin.fuel_used)}),f.plugin?.memory_bytes===void 0?n.t("plugin-accounting-unavailable"):n.bytes(f.plugin.memory_bytes),f.plugin?.disk_bytes===void 0?n.t("plugin-accounting-unavailable"):n.bytes(f.plugin.disk_bytes)]),c=A(n.t("plugins-accounting-card"),[a("p",{class:"intro"},[n.t("plugins-accounting-intro")]),o.length===0?W(n,"plugin-accounting-unavailable"):G(n.t("plugins-accounting-caption"),[n.t("workload-id"),n.t("workload-state"),n.t("plugin-fuel-header"),n.t("plugin-memory"),n.t("plugin-disk")],o)]);i.append(c);let l=(s.explain?.entries??[]).filter(f=>f.key.startsWith("plugins.")),d=l.find(f=>f.key==="plugins.enabled")?.value,p=d==="true"?n.t("plugins-permissions-enabled"):d==="false"?n.t("plugins-permissions-disabled"):n.t("plugins-permissions-unreported"),u=[a("p",{class:"intro"},[n.t("plugins-permissions-intro")]),a("p",{class:"explainer"},[n.t("plugins-install-guidance")]),F([[n.t("plugins-permissions-status"),p]]),a("p",{class:"explainer"},[n.t("plugins-permissions-worlds")]),a("h3",{},[n.t("plugins-permissions-limits")]),l.length===0?a("p",{class:"empty"},[n.t("plugins-permissions-unreported")]):G(n.t("plugins-permissions-limits"),[n.t("settings-key"),n.t("settings-value"),n.t("settings-provenance")],l.map(f=>[f.key,f.value,f.layers.join(" \u2192 ")])),a("div",{class:"action-row"},[Be(n,"settings","plugins-permissions-open-settings")])];i.append(A(n.t("plugins-permissions-card"),u,"card plugins-permissions-card"));let m=s.installedPlugins.map(f=>[f.plugin_id,f.status]),g=a("input",{id:"plugin-manifest-path",type:"text",ariaLabel:n.t("plugins-install-path-manifest")});Q(g,s.formDrafts.pluginManifestPath,f=>{s.formDrafts.pluginManifestPath=f});let h=a("input",{id:"plugin-wasm-path",type:"text",ariaLabel:n.t("plugins-install-path-wasm")});Q(h,s.formDrafts.pluginWasmPath,f=>{s.formDrafts.pluginWasmPath=f});let v=a("textarea",{id:"plugin-token-chain",ariaLabel:n.t("plugins-install-token-chain")});v.rows=4,Q(v,s.formDrafts.pluginTokenChain,f=>{s.formDrafts.pluginTokenChain=f});let y=a("button",{type:"button",id:"plugin-install-button",class:"danger-button",ariaLabel:n.t("plugins-install-button")},[n.t("plugins-install-button")]);return y.addEventListener("click",()=>{N(t,async()=>{let f=g.value.trim(),w=h.value.trim(),x=v.value.split(`
`).map(E=>E.trim()).filter(E=>E.length>0);if(!f||!w||x.length===0)throw new Error(n.t("plugins-install-required"));let b=await t.client.installPlugin(f,w,x,H("plugin-install")),k=await t.client.getWorkspace();s.installedPlugins=k.installed_plugins,s.formDrafts.pluginManifestPath="",s.formDrafts.pluginWasmPath="",s.formDrafts.pluginTokenChain="",t.setNotice(n.t("plugins-installed-notice",{id:b.plugin_id}))})}),i.append(A(n.t("plugins-installed-title"),[m.length===0?a("p",{class:"empty"},[n.t("plugins-installed-empty")]):G(n.t("plugins-installed-title"),[n.t("plugins-installed-id"),n.t("plugins-installed-status")],m),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"plugin-manifest-path"},[n.t("plugins-install-path-manifest")]),g]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"plugin-wasm-path"},[n.t("plugins-install-path-wasm")]),h]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"plugin-token-chain"},[n.t("plugins-install-token-chain")]),v]),a("div",{class:"action-row"},[y])],"card plugins-install-card")),i}function pa(t,e,n){let s=a("div",{class:"provenance-entry"});return s.append(F([[t.t("settings-key"),e],[t.t("settings-value"),n.value],[t.t("settings-provenance"),n.layers.join(" \u2192 ")]])),s}function qr(t){let{i18n:e,state:n,client:s}=t,i=n.dnsStatus,r=i?.stub_enabled===!0,o=a("textarea",{id:"dns-blocklist",ariaLabel:e.t("dns-blocklist-label")});o.rows=5,o.value=n.dnsBlocklistText,o.addEventListener("input",()=>{n.dnsBlocklistText=o.value,n.dnsDraftDirty=!0});let c=a("textarea",{id:"dns-allowlist",ariaLabel:e.t("dns-allowlist-label")});c.rows=4,c.value=n.dnsAllowlistText,c.addEventListener("input",()=>{n.dnsAllowlistText=c.value,n.dnsDraftDirty=!0});let l=a("button",{type:"button",id:"dns-update-button",ariaLabel:e.t("dns-update")},[e.t("dns-update")]);l.addEventListener("click",()=>{N(t,async()=>{let p=await s.updateDnsBlocklist(n.dnsBlocklistText,n.dnsAllowlistText,H("dns-update"));n.dnsBlocklistText=p.blocklist_text,n.dnsAllowlistText=p.allowlist_text,n.dnsStatus=p.status,n.dnsDraftDirty=!1,t.setNotice(e.t("dns-updated"))})});let d=i?[r?e.t("dns-enabled"):e.t("dns-disabled"),`${e.t("dns-listen")}: ${i.listen||e.t("dns-stub-none")}`,`${e.t("dns-upstream")}: ${i.upstream||e.t("dns-stub-none")}`,`${e.t("dns-queries")}: ${e.richNumber(i.queries)}`,`${e.t("dns-blocked")}: ${e.richNumber(i.blocked)}`,`${e.t("dns-forwarded")}: ${e.richNumber(i.forwarded)}`,`${e.t("dns-errors")}: ${e.richNumber(i.errors)}`,`${e.t("dns-entries")}: ${e.richNumber(i.blocked_entries)} / ${e.richNumber(i.allowed_entries)}`].join(" \xB7 "):e.t("dns-stub-none");return A(e.t("dns-card"),[a("p",{class:"intro"},[e.t("dns-intro")]),a("p",{class:"explainer",id:"dns-status"},[d]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"dns-blocklist"},[e.t("dns-blocklist-label")]),o]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:"dns-allowlist"},[e.t("dns-allowlist-label")]),c]),a("div",{class:"action-row"},[l])],"card dns-card")}function Mr(t){let{i18n:e,state:n}=t,s=n.settingsDraft["routing.default_profile"]??Ne(n,"routing.default_profile")?.value??"direct-multipath",i=(n.settingsDraft["routing.allow_relay"]??Ne(n,"routing.allow_relay")?.value)==="true",r=(n.settingsDraft["routing.allow_garlic"]??Ne(n,"routing.allow_garlic")?.value)==="true",o=n.status?ge(n):"blocked",c=(h,v,y)=>{let[f,w]=h.split(".");if(!f||!w)return;let x=et(n.draftToml,f,w,y);n.settingsDraft[h]=v,t.rerender(),N(t,async()=>{let b=await me(t,x,"relay");n.draftToml=x,t.setNotice(e.t("network-applied",{generation:e.richNumber(b.generation)}))})},d=a("select",{id:"relay-default-profile",name:"routing.default_profile",ariaLabel:e.t("relay-profile-label"),data:{helpAnchor:"control-relay"}});for(let h of ns){let v=a("option",{value:h},[e.t(`routing-profile-${h}`)]);h===s&&(v.selected=!0),d.append(v)}d.value=s,d.addEventListener("change",()=>{c("routing.default_profile",d.value,JSON.stringify(d.value))});let u=a("input",{id:"relay-allow-paths",type:"checkbox",name:"routing.allow_relay",ariaLabel:e.t("relay-allow-label"),data:{helpAnchor:"control-relay"}});u.checked=i,u.addEventListener("change",()=>{c("routing.allow_relay",u.checked?"true":"false",u.checked?"true":"false")});let g=a("input",{id:"relay-allow-garlic",type:"checkbox",name:"routing.allow_garlic",ariaLabel:e.t("relay-garlic-label"),data:{helpAnchor:"control-relay"}});return g.checked=r,g.disabled=!u.checked&&!r,g.addEventListener("change",()=>{c("routing.allow_garlic",g.checked?"true":"false",g.checked?"true":"false")}),A(e.t("relay-controls-title"),[a("p",{class:"explainer",id:"relay-current-state"},[e.t("relay-current-state",{state:e.t(`connection-${o}`)})," ",e.t("relay-state-reason",{reason:`${e.t(`connection-${o}-help`)} ${e.t(`connection-reason-${o}`)}`})]),a("p",{class:"intro"},[e.t("relay-controls-desc")]),le(a("span",{},[e.t("relay-profile-label")," ",j(e,"relay-profile-label","control-relay")]),e.t("relay-profile-hint"),d),le(a("span",{},[e.t("relay-allow-label")," ",j(e,"relay-allow-label","control-relay")]),e.t("relay-allow-hint"),u),le(a("span",{},[e.t("relay-garlic-label")," ",j(e,"relay-garlic-label","control-relay")]),e.t("relay-garlic-hint"),g)])}function Ir(t){let{i18n:e,state:n}=t,s=a("section",{class:"surface"});s.setAttribute("aria-labelledby","surface-heading"),s.append(he(e,"surface-heading","network-title","network"));let r=(n.explain?.entries??[]).filter(x=>x.key.startsWith("network.")||x.key.startsWith("routing.")||x.key.startsWith("resolver.")||x.key.startsWith("vpn.")||x.key.startsWith("contribution.")),o=A(e.t("network-config-card"),[r.length===0?W(e,"loading"):G(e.t("network-config-caption"),[e.t("settings-key"),e.t("settings-value"),e.t("settings-provenance")],r.map(x=>[x.key,x.value,x.layers.join(" \u2192 ")]))]),c=qr(t),l="network-kill-switch",d=a("input",{id:l,type:"checkbox",name:"kill_switch",ariaLabel:e.t("network-kill-switch"),data:{helpAnchor:"network"}});d.checked=n.killSwitch,d.addEventListener("change",()=>{let x=nn(n.draftToml,d.checked);ue(n,d.checked),n.settingsDraft["vpn.kill_switch"]=d.checked?"true":"false",N(t,async()=>{let b=await me(t,x,"kill-switch");n.draftToml=x,n.vpnDraftDirty=!1,t.setNotice(`${d.checked?e.t("network-kill-switch-on"):e.t("network-kill-switch-off")} ${e.t("network-applied",{generation:e.richNumber(b.generation)})}`)})});let p=A(e.t("network-kill-switch-card"),[a("div",{class:"form-row"},[d,a("label",{class:"field-label",for:l},[e.t("network-kill-switch")]),j(e,"network-kill-switch","control-kill-switch")]),a("p",{class:"explainer"},[e.t("network-kill-switch-explainer")])]),u=br(t),m=a("button",{type:"button",id:"network-emergency-stop",class:"danger-button",ariaLabel:e.t("network-emergency-stop")},[e.t("network-emergency-stop")]);m.addEventListener("click",()=>{N(t,async()=>{let x=await t.client.emergencyStop(e.t("emergency-stop-reason"),`ui-emergency-${Date.now()}`);t.setNotice(x.completed?e.t("network-emergency-complete"):e.t("network-emergency-incomplete"))})});let g=A(e.t("network-emergency-card"),[a("div",{class:"action-row"},[m])]),h="network-draft-toml",v=a("textarea",{id:h,name:"desired_toml",ariaLabel:e.t("network-plan-diff"),ariaRequired:!0,data:{helpAnchor:"network"}});v.rows=10,v.value=n.draftToml,v.addEventListener("input",()=>{n.draftToml=v.value});let y=a("button",{type:"button",id:"network-apply-button",ariaLabel:e.t("network-apply-button"),data:{helpAnchor:"network"}},[e.t("network-apply-button")]);y.addEventListener("click",()=>{N(t,async()=>{if(!n.status)throw new Error(e.t("loading"));let x=n.draftToml,b=await me(t,x,"network");n.draftToml=x,t.setNotice(e.t("network-applied",{generation:e.richNumber(b.generation)}))})});let w=[A(e.t("network-apply-card"),[a("label",{class:"field-label",for:h},[e.t("network-plan-diff")]),j(e,"network-plan-diff","control-network-plan"),v,a("div",{class:"action-row"},[te(y,j(e,"network-apply-button","control-network-plan"))])])];return n.lastOperation&&w.push(A(e.t("operation-latest-card"),[F([[e.t("operation-id"),n.lastOperation.operation_id],[e.t("operation-kind"),n.lastOperation.kind],[e.t("operation-state"),n.lastOperation.state],[e.t("operation-progress"),e.percent(n.lastOperation.progress_permille)]])])),s.append(M({id:"network-status-config",title:e.t("network-config-card"),description:e.t("section-status-desc"),children:[o]})),s.append(M({id:"network-plan-apply",title:e.t("network-apply-card"),description:e.t("section-controls-desc"),children:w})),s.append(M({id:"network-routing-relay",title:e.t("relay-section-title"),description:e.t("relay-section-desc"),children:[a("p",{class:"explainer",id:"relay-explanation"},[e.t("relay-explanation")]),a("p",{},[a("a",{class:"inline-link",href:"#/settings",ariaLabel:e.t("relay-open-settings")},[e.t("relay-open-settings")])," \xB7 ",a("a",{class:"inline-link",href:"#/docs/control-relay"},[e.t("help-link-aria",{control:e.t("relay-section-title")})])]),Mr(t),u]})),s.append(M({id:"network-dns-resolver",title:e.t("dns-card"),description:e.t("dns-intro"),children:[c]})),s.append(M({id:"network-advanced-danger",title:e.t("section-advanced-danger-title"),description:e.t("section-danger-desc"),collapsed:!0,danger:!0,children:[p,g]})),s}function zr(t,e){let{i18n:n,state:s}=t,i=a("section",{class:"surface"});i.setAttribute("aria-labelledby","surface-heading"),i.append(he(n,"surface-heading","policy-resilience-title",e==="resilience"?"resilience":"policy")),i.append(a("p",{class:"intro"},[n.t("policy-intro")]));let r=[];if(s.status){r.push(A(n.t("policy-suite-card"),[F([[n.t("crypto-suite-id"),n.richNumber(s.status.suite_id)],[n.t("crypto-suite-state"),s.status.suite_state]])]));let u=A(n.t("policy-provenance"),[]);if(s.status.policy_provenance.length===0)u.append(W(n));else for(let m of s.status.policy_provenance)u.append(pa(n,m.key,m));r.push(u)}else r.push(W(n,"loading"));i.append(M({id:"policy-suite-status",title:n.t("policy-suite-card"),description:n.t("policy-intro"),children:r}));let o=s.explain?.entries.filter(u=>u.key.startsWith("policy."))??[];o.length>0&&i.append(M({id:"policy-configuration",title:n.t("policy-config-card"),description:n.t("section-config-desc"),collapsed:!0,children:[A(n.t("policy-config-card"),[G(n.t("policy-config-caption"),[n.t("settings-key"),n.t("settings-value"),n.t("settings-provenance")],o.map(u=>[u.key,u.value,u.layers.join(" \u2192 ")]))])]}));let l=(s.explain?.entries??[]).filter(u=>u.key.startsWith("resilience.")||u.key.startsWith("contact.")||u.key.startsWith("store_forward.")),d=s.events.filter(u=>u.transfer),p=d.length>0?G(n.t("resilience-delivery-caption"),[n.t("transfer-id"),n.t("transfer-state"),n.t("transfer-progress"),n.t("resilience-eta")],d.map(u=>{let m=u.transfer;return[m?.transfer_id??"",m?.state??"",n.t("network-airtime-ms",{value:n.richNumber(m?.time_to_complete_ms??0)}),n.relativeTime(u.timestamp_ms+(m?.time_to_complete_ms??0),Date.now())]})):W(n,"resilience-no-estimates");return i.append(M({id:"resilience-contact-plan",title:n.t("resilience-title"),description:n.t("resilience-intro"),children:[A(n.t("resilience-config-card"),[l.length===0?W(n,"loading"):G(n.t("resilience-config-caption"),[n.t("settings-key"),n.t("settings-value"),n.t("settings-provenance")],l.map(u=>[u.key,u.value,u.layers.join(" \u2192 ")]))]),A(n.t("resilience-estimates-card"),[p])]})),s.status&&i.append(M({id:"resilience-contact-window",title:n.t("resilience-contact-card"),description:n.t("section-status-desc"),collapsed:!0,children:[A(n.t("resilience-contact-card"),[F([[n.t("resilience-contact-window"),s.status.contact_window_active?n.t("contact-window-active"):n.t("contact-window-closed")],[n.t("overview-airtime"),n.percent(s.status.airtime_utilization_permille)]])])]})),i}function Or(t){let{i18n:e,state:n,client:s}=t,i="messages-transport-max",r=a("input",{id:i,type:"number",name:"message_transport_max_frames",ariaLabel:e.t("chat-transport-max-label")});r.min="1",r.max="1024",Q(r,n.formDrafts.transportMaxFrames,m=>{n.formDrafts.transportMaxFrames=m});let o=a("button",{type:"button",id:"messages-transmit-button",ariaLabel:e.t("chat-transport-transmit")},[e.t("chat-transport-transmit")]);o.addEventListener("click",()=>{N(t,async()=>{let m=Number.parseInt(r.value||"16",10);if(!Number.isFinite(m)||m<1||m>1024)throw new Error(e.t("chat-transport-invalid"));let g=await s.transmitMessages(Date.now(),m);n.transportLastResult=e.t("chat-transport-transmitted",{frames:e.richNumber(g.frames.length),remaining:e.richNumber(g.remaining)}),t.setNotice(n.transportLastResult)})});let c="messages-transport-frames",l=a("textarea",{id:c,name:"message_transport_frames",ariaLabel:e.t("chat-transport-frames-label")});l.rows=4,l.setAttribute("placeholder",e.t("chat-transport-frames-placeholder")),Q(l,n.formDrafts.transportFramesJson,m=>{n.formDrafts.transportFramesJson=m});let d=a("button",{type:"button",id:"messages-ingest-button",class:"secondary-button",ariaLabel:e.t("chat-transport-ingest")},[e.t("chat-transport-ingest")]);d.addEventListener("click",()=>{N(t,async()=>{let m;try{m=JSON.parse(l.value)}catch{throw new Error(e.t("chat-transport-invalid"))}if(!Array.isArray(m))throw new Error(e.t("chat-transport-invalid"));let g=m.map(v=>{if(!ur(v))throw new Error(e.t("chat-transport-invalid"));let y=typeof v.message_id=="string"?v.message_id:"",f=typeof v.source=="string"?v.source:"",w=typeof v.destination=="string"?v.destination:"",x=typeof v.envelope=="string"?v.envelope:"",k=(Array.isArray(v.bytes)?v.bytes:[]).map(E=>typeof E=="number"&&E>=0&&E<=255?E:0);if(!y||!f||!w||!x)throw new Error(e.t("chat-transport-invalid"));return{message_id:y,source:f,destination:w,envelope:x,bytes:k}}),h=await s.ingestMessageFrames(g,Date.now());n.transportLastResult=e.t("chat-transport-ingested",{accepted:e.richNumber(h.accepted),received:e.richNumber(h.received),relayed:e.richNumber(h.relayed),rejected:e.richNumber(h.rejected)}),t.setNotice(n.transportLastResult)})});let p=[a("p",{class:"intro"},[e.t("chat-transport-desc")]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:i},[e.t("chat-transport-max-label")]),r]),a("div",{class:"action-row"},[te(o,j(e,"chat-transport-transmit","control-message-transport"))]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:c},[e.t("chat-transport-frames-label")]),l]),a("div",{class:"action-row"},[d])];n.transportLastResult.length>0&&p.push(a("p",{class:"provenance-note",id:"chat-transport-result",role:"status"},[n.transportLastResult]));let u=A(e.t("chat-transport-title"),p,"card message-transport-card");return u.id="message-transport-panel",u}function Vr(t){let{i18n:e,state:n,client:s}=t,i=a("section",{class:"surface"});i.setAttribute("aria-labelledby","surface-heading"),i.append(he(e,"surface-heading","diagnostics-title","diagnostics")),i.append(a("p",{class:"intro"},[e.t("diagnostics-intro")]));let r=[Ur(t)],o=[jr(t),Hr(t),Fr(t),Br(t)],c=[Kr(t),Wr(t)],l=[Gr(t)],d=[Qr(t),Jr(t)],p=n.logs.length===0?W(e):G(e.t("diagnostics-qlog-caption"),[e.t("diagnostics-sequence"),e.t("diagnostics-time"),e.t("diagnostics-level"),e.t("diagnostics-message")],n.logs.map(y=>[e.richNumber(y.sequence),e.dateTime(y.timestamp_ms),y.level,y.message]));d.push(A(e.t("diagnostics-qlog"),[p]));let u=[];n.status&&(u.push([e.t("overview-queue"),e.richNumber(n.status.queue_depth),e.t("overview-queue")]),u.push([e.t("diagnostics-airtime"),e.percent(n.status.airtime_utilization_permille),e.t("diagnostics-duty-cycle")]));for(let y of n.explain?.entries??[])(y.key.startsWith("resilience.")||y.key.startsWith("store_forward.")||y.key.startsWith("airtime."))&&u.push([y.key,y.value,y.layers.join(" \u2192 ")]);d.push(A(e.t("diagnostics-link-budget"),[u.length===0?W(e,"loading"):G(e.t("diagnostics-link-budget-caption"),[e.t("settings-key"),e.t("settings-value"),e.t("settings-provenance")],u)]));let m=a("button",{type:"button",id:"leak-test-button",ariaLabel:e.t("diagnostics-run-leak-test"),data:{helpAnchor:"diagnostics"}},[e.t("diagnostics-run-leak-test")]);m.addEventListener("click",()=>{N(t,async()=>{let y=await t.client.leakTest();n.leakTest=y.passed?"clean":"leaking",n.leakDetail=y.checks.map(f=>`${f.name}: ${f.detail}`).join("; "),t.setNotice(y.passed?e.t("diagnostics-leak-clean"):e.t("diagnostics-leak-leaking"))})}),l.push(A(e.t("diagnostics-leak-test"),[a("p",{},[n.leakTest==="clean"?e.t("diagnostics-leak-clean"):n.leakTest==="leaking"?e.t("diagnostics-leak-leaking"):e.t("diagnostics-leak-not-run")]),n.leakDetail?a("p",{class:"leak-detail"},[n.leakDetail]):null,a("div",{class:"action-row"},[te(m,j(e,"diagnostics-run-leak-test","control-leak-test"))])])),l.push(Yr(t));let g=a("button",{type:"button",id:"doctor-inspect",ariaLabel:e.t("diagnostics-doctor-inspect"),data:{helpAnchor:"diagnostics"}},[e.t("diagnostics-doctor-inspect")]);g.addEventListener("click",()=>{N(t,async()=>{n.doctor=await s.doctor(!1),t.setNotice(e.t("diagnostics-doctor-ready"))})});let h=a("button",{type:"button",id:"doctor-repair",class:"danger-button",ariaLabel:e.t("diagnostics-doctor-repair"),data:{helpAnchor:"diagnostics"}},[e.t("diagnostics-doctor-repair")]);h.addEventListener("click",()=>{N(t,async()=>{n.doctor=await s.doctor(!0),t.setNotice(e.t("diagnostics-doctor-repaired"))})});let v=n.doctor?F([[e.t("diagnostics-healthy"),n.doctor.healthy?e.t("yes"):e.t("no")],[e.t("diagnostics-restored"),n.doctor.restored_from_journal?e.t("yes"):e.t("no")],[e.t("diagnostics-restored-generation"),e.richNumber(n.doctor.restored_generation)],[e.t("diagnostics-orphan-routes"),n.doctor.orphan_routes_removed.join(", ")||"\u2014"]]):a("p",{},[e.t("diagnostics-doctor-not-run")]);return l.push(A(e.t("diagnostics-doctor"),[v,a("div",{class:"action-row"},[te(g,j(e,"diagnostics-doctor-inspect","control-doctor"))]),a("div",{class:"action-row"},[te(h,j(e,"diagnostics-doctor-repair","control-doctor"))])])),d.push(Xr(t)),d.push(Or(t)),i.append(M({id:"diagnostics-system",title:e.t("diagnostics-system"),description:e.t("diagnostics-intro"),children:r})),i.append(M({id:"diagnostics-connectivity",title:e.t("diagnostics-connectivity-title"),description:e.t("diagnostics-connectivity-desc"),collapsed:!0,children:o})),i.append(M({id:"diagnostics-privacy",title:e.t("diagnostics-privacy-title"),description:e.t("diagnostics-privacy-desc"),children:c})),i.append(M({id:"diagnostics-support",title:e.t("diagnostics-support-title"),description:e.t("diagnostics-support-desc"),children:l})),i.append(M({id:"diagnostics-advanced",title:e.t("diagnostics-advanced-title"),description:e.t("section-advanced-desc"),collapsed:!0,children:d})),i}function jr(t){let{i18n:e,state:n}=t,s=n.diagnostics,i=[];if(!s)i.push(W(e,"loading"));else{let r=s.subsystems.find(l=>l.name==="radio"),o=l=>s.metrics.find(d=>d.name===l)?.value??"\u2014";r?i.push(F([[e.t("settings-key"),r.status],[e.t("settings-value"),r.detail],[e.t("diagnostics-radio-attached"),o("daemon_radio_attached")],[e.t("diagnostics-radio-tx"),o("daemon_radio_tx_frames")],[e.t("diagnostics-radio-rx"),o("daemon_radio_rx_frames")],[e.t("diagnostics-radio-tx-errors"),o("daemon_radio_tx_errors")],[e.t("diagnostics-radio-rx-dropped"),o("daemon_radio_rx_dropped")]]),a("p",{},[a("a",{class:"inline-link",href:"#/settings",ariaLabel:e.t("chat-settings-link")},[e.t("chat-settings-link")])])):i.push(W(e));let c=(n.explain?.entries??[]).filter(l=>l.key.startsWith("radio."));c.length>0&&i.push(G(e.t("radio-card-caption"),[e.t("settings-key"),e.t("settings-value"),e.t("settings-provenance")],c.map(l=>[l.key,l.value,l.layers.join(" \u2192 ")])))}return A(e.t("radio-card"),i)}function Ur(t){let{i18n:e,state:n}=t,s=n.diagnostics,i=[];if(!s)i.push(W(e,"loading"));else{if(s.service){let r=s.service;i.push(a("h3",{},[e.t("diagnostics-service")]),F([[e.t("settings-key"),`${r.name} ${r.version}`],[e.t("overview-role"),r.role],[e.t("diagnostics-process"),`${e.richNumber(r.pid)} \xB7 ${r.target}`],[e.t("diagnostics-state-dir"),r.state_dir||"\u2014"],[e.t("overview-generation"),e.richNumber(s.config_generation)],[e.t("diagnostics-workloads-count"),e.richNumber(s.workload_count)],[e.t("diagnostics-subscribers"),e.richNumber(s.subscriber_count)],[e.t("diagnostics-telemetry"),r.telemetry_mode],[e.t("diagnostics-qlog-counters"),`${e.richNumber(s.qlog_retained_records)} / ${e.bytes(s.qlog_retained_bytes)} \xB7 anomalies ${e.richNumber(s.qlog_anomaly_records)}`]]))}if(s.update){let r=s.update;i.push(a("h3",{},[e.t("diagnostics-update")]),F([[e.t("diagnostics-update-channel"),r.allowed_channel||"\u2014"],[e.t("diagnostics-update-slot"),r.active_slot||"\u2014"],[e.t("diagnostics-update-release-id"),r.active_release_id||"\u2014"],[e.t("diagnostics-update-stored-counter"),e.richNumber(r.stored_counter)],[e.t("diagnostics-update-source"),r.source_configured?e.t("yes"):e.t("no")]]))}i.push(a("h3",{},[e.t("diagnostics-subsystems")]),s.subsystems.length===0?W(e,"diagnostics-none"):G(e.t("diagnostics-subsystems"),[e.t("diagnostics-subsystem"),e.t("diagnostics-status"),e.t("diagnostics-detail")],s.subsystems.map(r=>[r.name,r.status,r.detail])))}return A(e.t("diagnostics-system"),i)}function Br(t){let{i18n:e,state:n}=t,s=n.diagnostics?.fast_path_sessions??[];return s.length===0?A(e.t("diagnostics-fastpath-sessions"),[W(e,"diagnostics-none")]):A(e.t("diagnostics-fastpath-sessions"),[G(e.t("diagnostics-fastpath-caption"),[e.t("diagnostics-fastpath-session"),e.t("diagnostics-fastpath-path"),e.t("diagnostics-fastpath-remote"),e.t("diagnostics-fastpath-tun"),e.t("diagnostics-fastpath-datagrams")],s.map(i=>[i.session_id,i.path,i.remote,i.tun_attached?`${e.t("yes")} (${i.tun_mtu})`:e.t("no"),`${i.datagrams_to_quic}/${i.datagrams_from_quic}`]))])}function Hr(t){let{i18n:e,state:n}=t,s=n.diagnostics?.mesh_paths??[];return s.length===0?A(e.t("diagnostics-mesh-paths"),[W(e,"diagnostics-none")]):A(e.t("diagnostics-mesh-paths"),[G(e.t("diagnostics-mesh-paths-caption"),[e.t("diagnostics-mesh-destination"),e.t("diagnostics-mesh-next-hop"),e.t("diagnostics-mesh-interface"),e.t("diagnostics-mesh-hops"),e.t("diagnostics-mesh-expires")],s.map(i=>[i.destination,i.next_hop,String(i.interface_id),String(i.hops),String(i.expires_at_ms)]))])}function Fr(t){let{i18n:e,state:n}=t,s=n.diagnostics?.resource_transfers??[];return s.length===0?A(e.t("diagnostics-resource-transfers"),[W(e,"diagnostics-none")]):A(e.t("diagnostics-resource-transfers"),[G(e.t("diagnostics-resource-transfers-caption"),[e.t("diagnostics-resource-id"),e.t("diagnostics-resource-direction"),e.t("diagnostics-resource-state"),e.t("diagnostics-resource-progress"),e.t("diagnostics-resource-bytes")],s.map(i=>[i.resource_id,i.direction,i.state,`${i.chunks_received}/${i.chunks_total}`,`${i.bytes_received}/${i.total_bytes}`]))])}function Kr(t){let{i18n:e,state:n,client:s}=t,i=n.diagnostics?.telemetry_consent,r=Date.now(),o="protocol_version,platform_family,interface_class,uptime_bucket,peer_count_bucket,path_types,delivered_count,dropped_count",c=(i?.public_fields??[]).join(","),l=i&&i.active&&i.expires_at_ms>r?i.expires_at_ms:r+720*36e5,d={privateExport:i?.private_export??!1,publicPublish:i?.public_publish??!1,publicFields:c||o,expiresAtMs:String(l),authorizationExpiresAtMs:String(r+5*6e4),ownerStepUp:!1},p=n.telemetryDraft??d,u=E=>{n.telemetryDraft={...n.telemetryDraft??p,...E}},m="telemetry-private-export",g=a("input",{id:m,type:"checkbox",name:"telemetry_private_export",ariaLabel:e.t("diagnostics-telemetry-enable-private")});g.checked=p.privateExport,g.addEventListener("change",()=>{u({privateExport:g.checked})});let h="telemetry-public-publish",v=a("input",{id:h,type:"checkbox",name:"telemetry_public_publish",ariaLabel:e.t("diagnostics-telemetry-enable-public")});v.checked=p.publicPublish;let y=a("input",{id:"telemetry-public-fields",type:"text",name:"telemetry_public_fields",ariaLabel:e.t("diagnostics-telemetry-fields-input")});y.value=p.publicFields,v.addEventListener("change",()=>{let E=n.telemetryDraft?.publicFields??p.publicFields;if(v.checked&&E.trim().length===0){E=o,y.value=E,u({publicPublish:!0,publicFields:E});return}u({publicPublish:v.checked})}),y.addEventListener("input",()=>{u({publicFields:y.value})});let f=a("input",{id:"telemetry-expires-at",type:"number",name:"telemetry_expires_at_ms",ariaLabel:e.t("diagnostics-telemetry-expires-at")});f.value=p.expiresAtMs,f.addEventListener("input",()=>{u({expiresAtMs:f.value})});let w=a("input",{id:"telemetry-authorization-expires-at",type:"number",name:"telemetry_authorization_expires_at_ms",ariaLabel:e.t("diagnostics-telemetry-authorization-expires")});w.value=p.authorizationExpiresAtMs,w.addEventListener("input",()=>{u({authorizationExpiresAtMs:w.value})});let x=a("button",{type:"button",id:"telemetry-consent-grant",ariaLabel:e.t("diagnostics-telemetry-grant")},[e.t("diagnostics-telemetry-grant")]),b=a("button",{type:"button",id:"telemetry-consent-revoke",class:"danger-button",ariaLabel:e.t("diagnostics-telemetry-revoke")},[e.t("diagnostics-telemetry-revoke")]);x.addEventListener("click",()=>{N(t,async()=>{let E=n.telemetryDraft??p,C=Number.parseInt(E.expiresAtMs,10),z=Number.parseInt(E.authorizationExpiresAtMs,10);if(!Number.isFinite(C)||!Number.isFinite(z))throw new Error(e.t("diagnostics-telemetry-expires-at"));let S=E.publicFields.split(",").map($=>$.trim()).filter($=>$.length>0);if(E.publicPublish&&S.length===0)throw new Error(e.t("diagnostics-telemetry-fields-required"));let _=await s.grantTelemetryConsent(E.privateExport,E.publicPublish,S,C,!0,z);n.diagnostics=n.diagnostics?{...n.diagnostics,telemetry_consent:_}:n.diagnostics,n.telemetryDraft=null,t.setNotice(e.t("diagnostics-telemetry-granted"))})}),b.addEventListener("click",()=>{N(t,async()=>{let E=await s.revokeTelemetryConsent();n.diagnostics=n.diagnostics?{...n.diagnostics,telemetry_consent:E}:n.diagnostics,n.telemetryDraft=null,t.setNotice(e.t("diagnostics-telemetry-revoked"))})});let k=[F([[e.t("diagnostics-telemetry-active"),i?.active?e.t("yes"):e.t("no")],[e.t("diagnostics-telemetry-private"),i?.private_export?e.t("yes"):e.t("no")],[e.t("diagnostics-telemetry-public"),i?.public_publish?e.t("yes"):e.t("no")],[e.t("diagnostics-telemetry-fields"),i?.public_fields.join(", ")||"\u2014"],[e.t("diagnostics-telemetry-expires"),String(i?.expires_at_ms??0)],[e.t("diagnostics-telemetry-digest"),i?.digest_hex||"\u2014"]]),a("h3",{},[e.t("diagnostics-telemetry-grant")]),a("div",{class:"form-row"},[a("div",{class:"form-row"},[g,a("label",{class:"field-label",for:m},[e.t("diagnostics-telemetry-enable-private")])]),a("div",{class:"form-row"},[v,a("label",{class:"field-label",for:h},[e.t("diagnostics-telemetry-enable-public")])])]),a("div",{class:"form-row"},[y,f,w]),a("div",{class:"action-row"},[x,b])];return a("section",{class:"card telemetry-consent-card"},[a("h2",{class:"card-title"},[e.t("diagnostics-telemetry-consent")," ",j(e,"diagnostics-telemetry-consent","control-telemetry-consent")]),...k])}function Wr(t){let{i18n:e,state:n}=t,s=n.diagnostics?.telemetry_ingest;return s?A(e.t("diagnostics-telemetry-ingest"),[F([[e.t("diagnostics-telemetry-ingest-running"),s.running?e.t("yes"):e.t("no")],[e.t("diagnostics-telemetry-ingest-listen"),s.listen],[e.t("diagnostics-telemetry-ingest-window"),String(s.window_ms)],[e.t("diagnostics-telemetry-ingest-threshold"),String(s.threshold)],[e.t("diagnostics-telemetry-ingest-requests"),String(s.requests)],[e.t("diagnostics-telemetry-ingest-accepted"),String(s.accepted)],[e.t("diagnostics-telemetry-ingest-rejected"),String(s.rejected)]])]):A(e.t("diagnostics-telemetry-ingest"),[W(e,"diagnostics-none")])}function Gr(t){let{i18n:e,state:n,client:s}=t,i=n.diagnostics?.support_inbox;if(!i)return A(e.t("diagnostics-support-inbox"),[W(e,"diagnostics-none")]);let r={inviteRecipient:"",inviteCode:"123456",inviteTtlHours:"24",inviteMessageHex:"",readerId:"",readerScopes:"list,read",readerTtlHours:"24",bundleId:""},o=n.supportInboxDraft??r,c=k=>{n.supportInboxDraft={...n.supportInboxDraft??o,...k}},l=a("input",{id:"support-invite-recipient",type:"text",name:"support_invite_recipient",ariaLabel:e.t("diagnostics-support-recipient")});l.value=o.inviteRecipient,l.addEventListener("input",()=>{c({inviteRecipient:l.value})});let d=a("input",{id:"support-invite-code",type:"number",name:"support_invite_code",ariaLabel:e.t("diagnostics-support-code")});d.value=o.inviteCode,d.addEventListener("input",()=>{c({inviteCode:d.value})});let p=a("input",{id:"support-invite-ttl",type:"number",name:"support_invite_ttl_hours",ariaLabel:e.t("diagnostics-support-ttl-hours")});p.value=o.inviteTtlHours,p.addEventListener("input",()=>{c({inviteTtlHours:p.value})});let u=a("button",{type:"button",id:"support-invite-create",ariaLabel:e.t("diagnostics-support-invite-create")},[e.t("diagnostics-support-invite-create")]);u.addEventListener("click",()=>{N(t,async()=>{let k=n.supportInboxDraft??o,E=k.inviteRecipient.trim();if(!E)throw new Error(e.t("diagnostics-support-recipient"));let C=Number.parseInt(k.inviteCode,10)||0,z=Math.max(1,Number.parseInt(k.inviteTtlHours,10)||1),S=await s.createSupportInvite(E,C,z*3600);S.inbox&&(n.diagnostics=n.diagnostics?{...n.diagnostics,support_inbox:S.inbox}:n.diagnostics),c({inviteMessageHex:S.invite_message_hex??""}),t.setNotice(`${e.t("diagnostics-support-invite-created")}: ${S.id}`)})});let m=a("input",{id:"support-reader-id",type:"text",name:"support_reader_id",ariaLabel:e.t("diagnostics-support-reader-id")});m.value=o.readerId,m.addEventListener("input",()=>{c({readerId:m.value})});let g=a("input",{id:"support-reader-scopes",type:"text",name:"support_reader_scopes",ariaLabel:e.t("diagnostics-support-reader-scopes")});g.value=o.readerScopes,g.addEventListener("input",()=>{c({readerScopes:g.value})});let h=a("input",{id:"support-reader-ttl",type:"number",name:"support_reader_ttl_hours",ariaLabel:e.t("diagnostics-support-ttl-hours")});h.value=o.readerTtlHours,h.addEventListener("input",()=>{c({readerTtlHours:h.value})});let v=a("button",{type:"button",id:"support-reader-authorize",ariaLabel:e.t("diagnostics-support-reader-authorize")},[e.t("diagnostics-support-reader-authorize")]),y=a("button",{type:"button",id:"support-reader-revoke",class:"danger-button",ariaLabel:e.t("diagnostics-support-reader-revoke")},[e.t("diagnostics-support-reader-revoke")]);v.addEventListener("click",()=>{N(t,async()=>{let k=n.supportInboxDraft??o,E=k.readerId.trim();if(!E)throw new Error(e.t("diagnostics-support-reader-id"));let C=k.readerScopes.split(",").map(_=>_.trim()).filter(_=>_.length>0),z=Math.max(1,Number.parseInt(k.readerTtlHours,10)||1),S=await s.authorizeSupportReader(E,C,z*3600);S.inbox&&(n.diagnostics=n.diagnostics?{...n.diagnostics,support_inbox:S.inbox}:n.diagnostics),t.setNotice(`${e.t("diagnostics-support-reader-authorized")}: ${S.id}`)})}),y.addEventListener("click",()=>{N(t,async()=>{let E=(n.supportInboxDraft??o).readerId.trim();if(!E)throw new Error(e.t("diagnostics-support-reader-id"));let C=await s.revokeSupportReader(E);C.inbox&&(n.diagnostics=n.diagnostics?{...n.diagnostics,support_inbox:C.inbox}:n.diagnostics),t.setNotice(`${e.t("diagnostics-support-reader-revoked")}: ${C.id}`)})});let f=a("input",{id:"support-bundle-id",type:"text",name:"support_bundle_id",ariaLabel:e.t("diagnostics-support-bundle-id")});f.value=o.bundleId,f.addEventListener("input",()=>{c({bundleId:f.value})});let w=a("button",{type:"button",id:"support-bundle-list",ariaLabel:e.t("diagnostics-support-bundle-list")},[e.t("diagnostics-support-bundle-list")]),x=a("button",{type:"button",id:"support-bundle-read",ariaLabel:e.t("diagnostics-support-bundle-read")},[e.t("diagnostics-support-bundle-read")]);w.addEventListener("click",()=>{N(t,async()=>{let E=(n.supportInboxDraft??o).readerId.trim();if(!E)throw new Error(e.t("diagnostics-support-reader-id"));let C=await s.listSupportBundles(E);n.supportBundles=C.bundles,t.setNotice(`${e.t("diagnostics-support-bundle-list")}: ${C.bundles.length}`)})}),x.addEventListener("click",()=>{N(t,async()=>{let k=n.supportInboxDraft??o,E=k.readerId.trim(),C=k.bundleId.trim();if(!E)throw new Error(e.t("diagnostics-support-reader-id"));if(!C)throw new Error(e.t("diagnostics-support-bundle-id"));n.supportAgentBundle=await s.readSupportBundleAsAgent(E,C),t.setNotice(e.t("diagnostics-support-bundle-read"))})});let b=[F([[e.t("diagnostics-support-inbox-id"),i.inbox_id],[e.t("diagnostics-support-pending"),String(i.pending_bundles)],[e.t("diagnostics-support-invites"),String(i.active_invites)],[e.t("diagnostics-support-readers"),String(i.authorized_readers)]]),a("h3",{},[e.t("diagnostics-support-invite-create")]),a("div",{class:"form-row"},[l,d,p,u]),...o.inviteMessageHex?[a("label",{class:"field-label",for:"support-invite-message"},[e.t("diagnostics-support-invite-message")]),a("textarea",{id:"support-invite-message",ariaLabel:e.t("diagnostics-support-invite-message"),readOnly:!0,value:o.inviteMessageHex})]:[],a("h3",{},[e.t("diagnostics-support-reader-authorize")]),a("div",{class:"form-row"},[m,g,h,v,y]),a("h3",{},[e.t("diagnostics-support-bundle-list")]),a("div",{class:"form-row"},[f,w,x])];if(n.supportBundles.length>0&&b.push(G(e.t("diagnostics-support-bundle-list"),[e.t("diagnostics-support-bundle-id"),e.t("diagnostics-support-bundle-sender"),e.t("diagnostics-support-bundle-size"),e.t("diagnostics-support-bundle-read-state")],n.supportBundles.map(k=>[k.bundle_id,k.sender,String(k.package_size),k.read?e.t("yes"):e.t("no")]))),n.supportAgentBundle){let k=n.supportAgentBundle;b.push(a("div",{class:"plan-result",id:"support-agent-bundle"},[a("h3",{},[e.t("diagnostics-support-bundle-envelope")]),F([[e.t("diagnostics-support-bundle-id"),k.bundle_id],[e.t("diagnostics-support-bundle-digest"),k.package_digest_hex],[e.t("diagnostics-support-bundle-untrusted"),k.content_untrusted?e.t("yes"):e.t("no")],[e.t("diagnostics-support-bundle-tools"),k.tool_calls_allowed?e.t("yes"):e.t("no")],[e.t("diagnostics-support-bundle-respond"),k.respond_allowed?e.t("yes"):e.t("no")],[e.t("diagnostics-support-bundle-notice"),k.notice]])]))}return A(e.t("diagnostics-support-inbox"),b)}function Qr(t){let{i18n:e,state:n}=t,s=n.diagnostics?.metrics??[];return s.length===0?A(e.t("diagnostics-metrics"),[W(e,"diagnostics-none")]):A(e.t("diagnostics-metrics"),[G(e.t("diagnostics-metrics-caption"),[e.t("diagnostics-metric"),e.t("diagnostics-labels"),e.t("settings-kind"),e.t("settings-value")],s.map(i=>[i.name,i.labels.map(r=>`${r.key}=${r.value}`).join(", ")||"\u2014",i.kind,i.value]))])}function Jr(t){let{i18n:e,state:n}=t,s=[a("p",{class:"explainer"},[e.t("diagnostics-sources-intro")])];if(n.shellDiagnostics){let i=n.shellDiagnostics;s.push(a("h3",{},[e.t("diagnostics-shell")]),F([[e.t("settings-key"),`${i.name} ${i.version}`],[e.t("diagnostics-process"),i.target],[e.t("overview-role"),i.role],[e.t("diagnostics-state-dir"),i.state_dir],[e.t("diagnostics-session-file"),i.session_file],[e.t("diagnostics-probes-count"),e.richNumber(i.diagnostic_probe_count)]]))}return s.push(a("h3",{},[e.t("diagnostics-probes")])),n.diagnosticProbes.length===0?s.push(a("p",{class:"empty"},[e.t("diagnostics-no-probes")])):s.push(G(e.t("diagnostics-probes"),[e.t("diagnostics-probe"),e.t("diagnostics-status"),e.t("diagnostics-detail")],n.diagnosticProbes.map(i=>[i.name,i.ok?`${e.t("yes")} (${e.richNumber(i.status)})`:i.error||`${e.t("no")} (${e.richNumber(i.status)})`,i.payload.slice(0,160)||i.url]))),A(e.t("diagnostics-sources"),s)}function Yr(t){let{i18n:e,state:n,client:s}=t,i="support-bundle-reviewer",r=a("input",{id:i,type:"text",name:"support_bundle_reviewer",ariaLabel:e.t("diagnostics-support-reviewer")});r.value=n.supportReviewer;let o=a("button",{type:"button",id:"support-bundle-prepare",ariaLabel:e.t("diagnostics-support-prepare"),data:{helpAnchor:"diagnostics"}},[e.t("diagnostics-support-prepare")]),c=a("button",{type:"button",id:"support-bundle-write",class:"danger-button",ariaLabel:e.t("diagnostics-support-write"),disabled:!0,data:{helpAnchor:"diagnostics"}},[e.t("diagnostics-support-write")]),l=()=>{c.disabled=!(n.supportPreview&&r.value.trim().length>0)};r.addEventListener("input",()=>{n.supportReviewer=r.value,l()}),o.addEventListener("click",()=>{N(t,async()=>{let p=await s.prepareSupportBundle();n.supportPreview=p,n.supportWrite=null,t.setNotice(e.t("diagnostics-support-preview-ready"))})}),c.addEventListener("click",()=>{N(t,async()=>{if(!n.supportPreview)throw new Error(e.t("diagnostics-support-preview-required"));let p=r.value.trim();if(!p)throw new Error(e.t("diagnostics-support-reviewer-required"));let u=await s.writeSupportBundle(p,n.supportPreview.digest_hex,`ui-support-bundle-${n.supportPreview.digest_hex}`);n.supportWrite=u,n.supportReviewer=p,t.setNotice(e.t("diagnostics-support-written-ready"))})}),l();let d=[a("p",{class:"explainer"},[e.t("diagnostics-redacted")]),a("div",{class:"action-row"},[te(o,j(e,"diagnostics-support-prepare","control-support-bundle"))])];if(n.supportPreview){let p=n.supportPreview,u=p.redactions?.total_occurrences??0;d.push(a("div",{class:"plan-result",id:"support-bundle-preview"},[a("h3",{},[e.t("diagnostics-support-preview")]),F([[e.t("diagnostics-support-digest"),p.digest_hex],[e.t("diagnostics-support-artifacts"),p.artifact_names.join(", ")],[e.t("diagnostics-support-redactions"),e.richNumber(u)],[e.t("diagnostics-support-ready"),p.ready_for_approval?e.t("yes"):e.t("no")]])]))}if(d.push(a("div",{class:"form-row"},[a("label",{class:"field-label",for:i},[e.t("diagnostics-support-reviewer")]),r,j(e,"diagnostics-support-reviewer","control-support-bundle")]),a("div",{class:"action-row"},[te(c,j(e,"diagnostics-support-write","control-support-bundle"))])),n.supportWrite){let p=n.supportWrite;d.push(a("div",{class:"plan-result",id:"support-bundle-written"},[a("h3",{},[e.t("diagnostics-support-written")]),F([[e.t("diagnostics-support-output"),p.output_dir],[e.t("diagnostics-support-manifest"),p.manifest_path],[e.t("diagnostics-support-digest"),p.digest_hex],[e.t("diagnostics-support-reviewer"),p.reviewer]])]))}return A(e.t("diagnostics-support-bundle"),d)}function Xr(t){let{i18n:e,state:n,client:s}=t,i="update-manifest-json",r=a("textarea",{id:i,name:"signed_manifest_json",ariaLabel:e.t("diagnostics-update-manifest"),ariaRequired:!0,data:{helpAnchor:"diagnostics"}});r.rows=8,r.value=n.updateManifest;let o="update-manifest-url",c=a("input",{id:o,type:"text",name:"manifest_url",ariaLabel:e.t("diagnostics-update-manifest-url"),data:{helpAnchor:"diagnostics"}});c.value=n.updateManifestUrl;let l="update-artifact-path",d=a("input",{id:l,type:"text",name:"artifact_path",ariaLabel:e.t("diagnostics-update-artifact"),data:{helpAnchor:"diagnostics"}});d.value=n.updateArtifactPath;let p="update-artifact-url",u=a("input",{id:p,type:"text",name:"artifact_url",ariaLabel:e.t("diagnostics-update-artifact-url"),data:{helpAnchor:"diagnostics"}});u.value=n.updateArtifactUrl,r.addEventListener("input",()=>{n.updateManifest=r.value}),c.addEventListener("input",()=>{n.updateManifestUrl=c.value}),d.addEventListener("input",()=>{n.updateArtifactPath=d.value}),u.addEventListener("input",()=>{n.updateArtifactUrl=u.value});let m=a("button",{type:"button",id:"update-apply-button",class:"danger-button",ariaLabel:e.t("diagnostics-update-apply-button"),data:{helpAnchor:"diagnostics"}},[e.t("diagnostics-update-apply-button")]);m.addEventListener("click",()=>{N(t,async()=>{let h=r.value.trim(),v=c.value.trim();if(h&&v)throw new Error(e.t("diagnostics-update-source-exclusive"));if(!h&&!v)throw new Error(e.t("diagnostics-update-manifest-required"));let y=d.value.trim(),f=u.value.trim();if(y&&f)throw new Error(e.t("diagnostics-update-artifact-exclusive"));if(!y&&!f)throw new Error(e.t("diagnostics-update-artifact-required"));n.updateManifest=h,n.updateManifestUrl=v,n.updateArtifactPath=y,n.updateArtifactUrl=f;let w=await s.planUpdate(h,v);n.updateResult=null;let x=await s.applyUpdate(h,y,`ui-update-${w.proposed_counter}-${Date.now()}`,v,f);n.updateResult=x,x.activated?t.setNotice(e.t("diagnostics-update-applied",{release:x.release?.release_id??e.t("diagnostics-update-none"),slot:x.slot,counter:e.richNumber(x.stored_counter)})):t.setNotice(e.t("diagnostics-update-rolled-back",{slot:x.slot,cause:x.cause||e.t("diagnostics-update-unknown-cause")}))})});let g=[a("p",{class:"explainer"},[e.t("diagnostics-update-intro")]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:i},[e.t("diagnostics-update-manifest")]),j(e,"diagnostics-update-manifest","control-release-update"),r]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:o},[e.t("diagnostics-update-manifest-url")]),j(e,"diagnostics-update-manifest-url","control-release-update"),c]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:l},[e.t("diagnostics-update-artifact")]),j(e,"diagnostics-update-artifact","control-release-update"),d]),a("div",{class:"form-row"},[a("label",{class:"field-label",for:p},[e.t("diagnostics-update-artifact-url")]),j(e,"diagnostics-update-artifact-url","control-release-update"),u]),a("div",{class:"action-row"},[te(m,j(e,"diagnostics-update-apply-button","control-release-update"))])];if(n.updateResult){let h=n.updateResult,v=a("div",{class:"plan-result",id:"update-result",ariaLive:"polite"});v.append(a("h3",{},[e.t("diagnostics-update-result")]),F([[e.t("diagnostics-update-activated"),h.activated?e.t("yes"):e.t("no")],[e.t("diagnostics-update-slot"),h.slot],[e.t("diagnostics-update-release-id"),h.release?h.release.release_id:e.t("diagnostics-update-none")],[e.t("diagnostics-update-counter"),h.release?e.richNumber(h.release.counter):"\u2014"],[e.t("diagnostics-update-stored-counter"),e.richNumber(h.stored_counter)],[e.t("diagnostics-update-previous-release"),h.previous?`${h.previous.release_id} (${h.previous.slot})`:e.t("diagnostics-update-none")],[e.t("diagnostics-update-cause"),h.cause||e.t("diagnostics-update-none")]])),g.push(v)}return A(e.t("diagnostics-update"),g)}var Zr=new Set(["messaging","store_forward","radio","plugins","telemetry"]);function eo(t){let e=t.split(".")[0]??"";return t==="vpn.dns_mode"||e==="dns"?"dns":e==="node"?"identity":e==="network"||e==="messaging"||e==="contribution"?"network":e==="routing"||e==="vpn"?"routing":"advanced"}function Me(t){return`setting-${t.replaceAll(".","-").replaceAll("_","-")}`}function no(t){let{i18n:e,state:n}=t,s=a("section",{class:"surface"});s.setAttribute("aria-labelledby","surface-heading"),s.append(he(e,"surface-heading","settings-title","settings")),s.append(a("p",{class:"intro"},[e.t("settings-intro")]));let r={...{"dns.stub_enabled":"resolver-stub-enabled","dns.stub_listen":"resolver-stub-listen","dns.upstream":"resolver-upstream","vpn.dns_mode":"resolver-vpn-dns-mode"}},o=a("form",{class:"settings-form",id:"settings-form"}),c,l=()=>{let f=[];for(let w of _n){let x=n.settingsDraft[w.key];x!==void 0&&(w.nullable&&x.trim()===""||f.push({field:w,value:x}))}return f},d=()=>{if(l().length===0)throw new Error(e.t("settings-no-changes"));try{return Zn(n.settingsDraft)}catch(w){let x=w instanceof Error?w.message:String(w);throw new Error(e.t("settings-invalid-value",{key:x}),{cause:w})}},p=a("div",{class:"settings-staged-list",id:"settings-staged-changes"}),u=a("p",{class:"settings-staged-summary",id:"settings-staged-summary",role:"status"}),m=a("button",{type:"button",id:"settings-discard-button",class:"secondary-button",ariaLabel:e.t("settings-staged-discard")},[e.t("settings-staged-discard")]);m.addEventListener("click",()=>{n.settingsDraft={},ra(n,"network"),n.notice=e.t("settings-staged-discarded"),n.error="",t.rerender()});let g=a("button",{type:"submit",id:"settings-apply-button",ariaLabel:e.t("settings-staged-apply"),data:{focusKey:"settings-apply-button",helpAnchor:"control-settings-apply"}},[e.t("settings-staged-apply")]);o.addEventListener("submit",f=>{f.preventDefault(),N(t,async()=>{let w=d();n.draftToml=w,n.settingsDraft["vpn.kill_switch"]!==void 0&&ue(n,n.settingsDraft["vpn.kill_switch"]==="true");let x=await me(t,w,"settings");t.setNotice(e.t("network-applied",{generation:e.richNumber(x.generation)}))})}),c=()=>{let f=l();u.textContent=f.length===0?e.t("settings-staged-none"):e.t("settings-staged-count",{count:f.length}),Je(p);for(let w of f){let x=n.explain?.entries.find(b=>b.key===w.field.key)?.value??w.field.defaultValue;p.append(a("p",{class:"settings-staged-item",data:{stagedKey:w.field.key}},[e.t("settings-staged-change",{key:w.field.key,old:x||"\u2014",new:w.value||"null"})]))}g.disabled=f.length===0,m.disabled=f.length===0};let h=a("section",{class:"card settings-staged-bar",id:"settings-review-apply"},[a("h2",{class:"card-title"},[e.t("settings-staged-title")]),a("p",{class:"intro"},[e.t("settings-staged-desc")]),a("p",{class:"explainer"},[e.t("settings-schema-form")]),u,p,a("div",{class:"action-row settings-staged-actions"},[te(g,j(e,"settings-staged-apply","control-settings-apply")),m])]);o.append(h);let v=[{key:"identity",titleKey:"settings-section-identity-title",descriptionKey:"settings-section-identity-desc",collapsed:!1},{key:"network",titleKey:"settings-section-network-title",descriptionKey:"settings-section-network-desc",collapsed:!1},{key:"dns",titleKey:"resolver-card",descriptionKey:"settings-section-dns-desc",collapsed:!1,className:"resolver-card"},{key:"routing",titleKey:"settings-section-routing-title",descriptionKey:"settings-section-routing-desc",collapsed:!1},{key:"advanced",titleKey:"settings-section-advanced-title",descriptionKey:"settings-section-advanced-desc",collapsed:!0}],y=new Map;for(let f of _n){let w=eo(f.key),x=y.get(w)??[];x.push(f),y.set(w,x)}for(let f of v){let w=y.get(f.key)??[],x=[];f.key==="dns"&&x.push(a("p",{class:"intro"},[e.t("resolver-intro")]));for(let b of w){let k=Ne(n,b.key),E=b.key.replaceAll(".","-"),C=`setting-${E}`,z=r[b.key]?e.t(r[b.key]??b.key):b.key,S=n.settingsDraft[b.key],_=ts(b,S??k?.value);if(b.key==="node.display_name"&&S===void 0&&_.length===0){let D=n.setup.displayName.trim();D.length>0&&(_=D)}let $=D=>{n.settingsDraft[b.key]=D,c()},L;if(b.kind==="boolean"){let D=a("input",{id:C,type:"checkbox",name:b.key,ariaLabel:z,data:{helpAnchor:Me(b.key)}});D.checked=_==="true",D.addEventListener("change",()=>{$(D.checked?"true":"false")}),L=D}else if(b.kind==="select"){let D=a("select",{id:C,name:b.key,ariaLabel:z,data:{helpAnchor:Me(b.key)}});for(let P of b.options){let V=b.key==="vpn.dns_mode"?P==="remote"?e.t("dashboard-vpn-dns-remote"):P==="local-split"?e.t("dashboard-vpn-dns-local"):e.t("dashboard-vpn-dns-disabled"):P,se=a("option",{value:P},[V]);_===P&&(se.selected=!0),D.append(se)}D.value=_,D.addEventListener("change",()=>{$(D.value)}),L=D}else if(b.kind==="number"){let D=a("input",{id:C,type:"number",name:b.key,ariaLabel:z,value:_,data:{helpAnchor:Me(b.key)}});b.minimum!==void 0&&(D.min=String(b.minimum)),b.maximum!==void 0&&(D.max=String(b.maximum)),D.step="1",D.addEventListener("input",()=>{$(D.value)}),L=D}else if(b.kind==="list"){let D=a("textarea",{id:C,name:b.key,ariaLabel:z,data:{helpAnchor:Me(b.key)}});D.rows=2,D.value=_,D.addEventListener("input",()=>{$(D.value)}),L=D}else if(b.kind==="readonly"){let D=a("input",{id:C,type:"text",name:b.key,ariaLabel:z,value:b.defaultValue,disabled:!0,data:{helpAnchor:Me(b.key)}});D.readOnly=!0,L=D}else{let D=a("input",{id:C,type:"text",name:b.key,ariaLabel:z,value:_,data:{helpAnchor:Me(b.key)}});b.nullable&&(D.placeholder="null"),D.addEventListener("input",()=>{$(D.value)}),L=D}let K=[];b.description&&K.push(b.description),K.push(`${e.t("settings-default")}: ${b.defaultValue||"\u2014"}`),b.constraints.length>0&&K.push(b.constraints.join("; "));let U=Zr.has(b.section);U&&K.push(e.t("settings-restart-hint"));let ee=b.key==="node.display_name"&&(k?.value===void 0||k.value==="null")&&_.length>0?_:k?.value,J=a("div",{class:"settings-control-wrap"},[L,U?a("span",{class:"status-pill status-pending settings-restart-pill",id:`setting-restart-${E}`},[e.t("settings-restart-required")]):null]),Y=a("fieldset",{class:"setting-field",id:`setting-field-${E}`,data:{settingKey:b.key,settingGroup:f.key}},[a("legend",{},[z," ",j(e,b.key,Me(b.key),z,b.description)]),le(a("label",{class:"field-label",for:C},[z]),K.join(" \xB7 "),J)]);S!==void 0&&Y.append(a("p",{class:"provenance-note",id:`setting-staged-${E}`},[e.t("settings-staged",{value:S||"null"})])),Y.append(a("div",{class:"provenance-entry setting-provenance"},[k?G(e.t("settings-provenance-caption"),[e.t("settings-value"),e.t("settings-provenance")],[[ee??k.value,k.layers.join(" \u2192 ")]]):a("p",{class:"empty"},[e.t("settings-no-provenance")])])),x.push(Y)}if(f.key==="advanced"){let b=n.explain?.entries??[];b.length>0&&x.push(A(e.t("settings-all-provenance"),[G(e.t("settings-all-caption"),[e.t("settings-key"),e.t("settings-value"),e.t("settings-provenance")],b.map(k=>[k.key,k.value,k.layers.join(" \u2192 ")]))]))}o.append(M({id:`settings-${f.key}`,title:e.t(f.titleKey),description:e.t(f.descriptionKey),collapsed:f.collapsed,className:f.className,children:x}))}return c(),s.append(o),s.append(so(t)),s}function zn(t){if(typeof t!="string")return t;try{return JSON.parse(t)}catch{return t}}function sa(t){return typeof t=="object"&&t!==null&&!Array.isArray(t)}function to(t){return Array.isArray(t)?t.filter(e=>typeof e=="number").map(e=>e.toString(16).padStart(2,"0")).join(""):typeof t=="string"?t:""}function so(t){let{i18n:e}=t,n=a("pre",{class:"provenance-note",id:"owner-access-output",ariaLive:"polite"}),s=a("div",{class:"settings-staged-list",id:"owner-access-pending"}),i=a("input",{id:"owner-access-passphrase",type:"password",ariaLabel:e.t("owner-access-passphrase")});i.autocomplete="off";let r=a("input",{id:"owner-access-grant",type:"text",value:"interfaces.read:interface",ariaLabel:e.t("owner-access-grant")}),o=a("input",{id:"owner-access-days",type:"number",value:"30",ariaLabel:e.t("owner-access-days")});o.min="1",o.max="365";let c=a("input",{id:"owner-access-revoke-id",type:"text",ariaLabel:e.t("owner-access-revoke-id")}),l=a("input",{id:"owner-access-mailbox",type:"text",value:"service",ariaLabel:e.t("owner-access-mailbox")}),d=a("input",{id:"owner-access-endpoint",type:"text",ariaLabel:e.t("owner-access-endpoint")});d.placeholder="127.0.0.1:7443";let p=async h=>{try{n.textContent=String(await h()),t.setError("")}catch(v){t.setError(v instanceof Error?v.message:String(v))}},u=async()=>{let h=await t.client.ownerAccess("pending"),v=zn(h);if(s.replaceChildren(),!Array.isArray(v)){n.textContent=String(h);return}for(let y of v){if(!sa(y))continue;let f=to(y.id),x=(sa(y.ceremony)?y.ceremony:null)?.authenticating_string,b=typeof x=="string"?x:"\u2014",k=typeof y.label=="string"?y.label:"\u2014",E=a("div",{class:"provenance-entry"},[a("span",{},[`${k} \xB7 SAS ${b} \xB7 ${f.slice(0,12)}\u2026`])]),C=a("button",{type:"button",class:"secondary-button",ariaLabel:e.t("owner-access-approve")},[e.t("owner-access-approve")]);C.addEventListener("click",()=>{p(async()=>{let S=await t.client.ownerAccess("approve",{pendingId:f,passphrase:i.value,grants:[r.value],days:Number(o.value)||30});return await u(),S})});let z=a("button",{type:"button",class:"secondary-button",ariaLabel:e.t("owner-access-deny")},[e.t("owner-access-deny")]);z.addEventListener("click",()=>{p(async()=>{let S=await t.client.ownerAccess("deny",{pendingId:f});return await u(),S})}),E.append(C,z),s.append(E)}},m=(h,v,y)=>{let f=a("button",{type:"button",id:h,class:"secondary-button",ariaLabel:e.t(v)},[e.t(v)]);return f.addEventListener("click",()=>{y()}),f},g=[a("p",{class:"explainer"},[e.t("owner-access-intro")]),le(a("label",{class:"field-label",for:"owner-access-passphrase"},[e.t("owner-access-passphrase")]),"",i),a("div",{class:"inline-actions"},[m("owner-access-status","owner-access-refresh",()=>p(async()=>String(zn(await t.client.ownerAccess("status"))))),m("owner-access-pending-refresh","owner-access-pending",()=>p(async()=>(await u(),e.t("owner-access-pending-loaded")))),m("owner-access-services","owner-access-services",()=>p(async()=>String(zn(await t.client.ownerAccess("services"))))),m("owner-access-remote-status","owner-access-remote-status",()=>p(async()=>String(zn(await t.client.ownerAccess("remote-status")))))]),s,le(a("label",{class:"field-label",for:"owner-access-grant"},[e.t("owner-access-grant")]),"",r),le(a("label",{class:"field-label",for:"owner-access-days"},[e.t("owner-access-days")]),"",o),le(a("label",{class:"field-label",for:"owner-access-revoke-id"},[e.t("owner-access-revoke-id")]),"",c),m("owner-access-revoke","owner-access-revoke",()=>p(async()=>t.client.ownerAccess("revoke",{passphrase:i.value,grantId:c.value.trim()}))),le(a("label",{class:"field-label",for:"owner-access-mailbox"},[e.t("owner-access-mailbox")]),"",l),m("owner-access-enroll-service","owner-access-enroll-service",()=>p(async()=>t.client.ownerAccess("enroll-service",{passphrase:i.value,mailbox:l.value.trim()}))),le(a("label",{class:"field-label",for:"owner-access-endpoint"},[e.t("owner-access-endpoint")]),"",d),m("owner-access-invite","owner-access-invite",()=>p(async()=>t.client.ownerAccess("invite",{passphrase:i.value,endpoint:d.value.trim(),seconds:3600}))),m("owner-access-enable-remote","owner-access-enable-remote",()=>p(async()=>t.client.ownerAccess("remote-enable",{listen:d.value.trim()}))),m("owner-access-disable-remote","owner-access-disable-remote",()=>p(async()=>t.client.ownerAccess("remote-disable"))),n];return A(e.t("owner-access-title"),g)}function ao(t,e){let{i18n:n}=e,s=a("section",{class:"surface"});s.setAttribute("aria-labelledby","surface-heading"),s.append(he(n,"surface-heading","docs-title","docs")),s.append(a("p",{class:"docs-version"},[n.t("docs-version",{version:Yt})]),a("p",{class:"explainer",id:"docs-renderer-boundary"},[n.t("footer-renderer-boundary")]));let i=a("div",{class:"docs-layout"}),r=a("nav",{class:"docs-toc",ariaLabel:n.t("docs-toc-label")}),o=ua(),c=[{key:"start",labelKey:"docs-group-start",anchors:["overview","setup","connect"]},{key:"day-to-day",labelKey:"docs-group-day-to-day",anchors:["messages","delegation","workloads","localization"]},{key:"network",labelKey:"docs-group-network",anchors:["network","policy","resilience","security"]},{key:"operations",labelKey:"docs-group-operations",anchors:["diagnostics","docs"]},{key:"reference",labelKey:"docs-group-reference",anchors:[]}],l=u=>u.startsWith("setting-")||u.startsWith("control-")?"reference":c.find(g=>g.anchors.includes(u))?.key??"reference",d=new Map;for(let u of o){let m=l(u.anchor),g=d.get(m)??[];g.push(u),d.set(m,g)}for(let u of c){let m=d.get(u.key)??[];if(m.length===0)continue;let g=m.some(y=>y.anchor===t),h=a("details",{class:"docs-toc-group",id:`docs-toc-group-${u.key}`,data:{docGroup:u.key}});h.open=t===null||g,h.append(a("summary",{},[n.t(u.labelKey)]));let v=a("ul");for(let y of m){let f=t===y.anchor,w=a("a",{id:`doc-toc-${y.anchor}`,href:`#/docs/${y.anchor}`,...f?{ariaCurrent:"location"}:{},data:{docAnchor:y.anchor,focusKey:`docs:${y.anchor}`}},[y.title]);v.append(a("li",{},[w]))}h.append(v),r.append(h)}let p=a("div",{class:"docs-pane",id:"docs-pane"});p.append(a("p",{class:"intro"},[t?n.t("docs-pinned-anchor",{anchor:t}):n.t("docs-intro")]));for(let u of o){let m=a("article",{class:t===u.anchor?"doc-section highlighted":"doc-section",id:`doc-${u.anchor}`,data:{docAnchor:u.anchor}});m.append(a("h2",{},[u.title]));let g=a("div",{class:"doc-body"});na(g,u.body),m.append(g),p.append(m)}return i.append(r,p),s.append(i),s}var aa=null;function ua(){return aa??=ea(Xt),aa}function ga(t){return pr.includes(t)||ua().some(e=>e.anchor===t)?t:null}var va="quantlinks.ui.locale",ya=document.getElementById("app");if(!ya)throw new Error("UI root element is missing");var mn=ya;qt();function io(){let e=new URLSearchParams(window.location.search).get("locale");if(e&&Jn(e))return e;try{let n=window.localStorage.getItem(va);if(n&&Jn(n))return n}catch{}return"en"}var q=new xn(io());q.setLocale(q.locale.id);var T=Ls(),fn=It(),Lt=!1,ma="",He=!1,ro=[{route:"overview",labelKey:"nav-overview",match:["overview"],icon:"layout-dashboard"},{route:"peers-requests",labelKey:"nav-peers-requests",match:["peers-requests"],icon:"users"},{route:"messages",labelKey:"nav-messages",match:["messages"],icon:"message-square"},{route:"connect",labelKey:"nav-connect",match:["connect"],icon:"plug"},{route:"network",labelKey:"nav-network",match:["network"],icon:"network"},{route:"workloads",labelKey:"nav-workloads",match:["workloads","transfers","sites","media","plugins"],icon:"layers"},{route:"policy-resilience",labelKey:"nav-policy-resilience",match:["policy-resilience","policy","resilience"],icon:"shield-check"},{route:"diagnostics",labelKey:"nav-diagnostics",match:["diagnostics"],icon:"activity"},{route:"settings",labelKey:"nav-settings",match:["settings"],icon:"settings"},{route:"setup",labelKey:"nav-setup",match:["setup"],icon:"rocket"},{route:"docs",labelKey:"nav-docs",match:["docs"],icon:"book-open"}];function Vn(){let t=window.location.hash.replace(/^#/,""),e=t.startsWith("/")?t.slice(1):t,[n,s]=e.split("/");return n==="docs"?{route:"docs",docAnchor:s&&s.length>0?s:null}:{route:ia.find(r=>r.route===n)?.route??"overview",docAnchor:null}}async function ba(t=Date.now()+15e3){try{await fn.getNodeStatus()}catch{return!0}return Date.now()>=t?!1:(await new Promise(e=>window.setTimeout(e,150)),ba(t))}function oo(){window.close(),Je(mn),document.title=q.t("shutdown-complete-title"),mn.append(a("main",{id:"shutdown-complete",class:"shutdown-complete",role:"status"},[a("h1",{},[q.t("shutdown-complete")]),a("p",{},[q.t("shutdown-complete-hint")])]))}async function co(){if(!He){He=!0,hn!==null&&(window.clearInterval(hn),hn=null),T.error="",T.notice=q.t("shutdown-progress"),re();try{if(!(await fn.shutdown()).completed)throw new Error(q.t("shutdown-incomplete"));if(!await ba())throw new Error(q.t("shutdown-timeout"));oo()}catch(t){He=!1,T.notice="";let e=t instanceof Error?t.message:String(t);T.error=Z(e,q),re(),Sa()}}}function wa(){let t=qn(T);document.title=t>0?`(${t}) ${q.t("app-title")}`:q.t("app-title");let e=document.querySelector('.app-nav a[data-route="messages"]');if(e){let s=e.querySelector("#nav-messages-unread");t>0?(s||(s=a("span",{class:"nav-unread",id:"nav-messages-unread"},[String(t)]),e.append(s)),s.textContent=String(t),s.setAttribute("aria-label",q.t("chat-unread-count",{count:t}))):s&&s.remove()}let n=document.getElementById("new-message-indicator");n instanceof HTMLElement&&(n.classList.toggle("empty",t===0),n.replaceChildren(),t>0&&n.append(a("a",{class:"inline-link",href:"#/messages"},[`${q.t("nav-messages")} \xB7 ${q.t("chat-unread-count",{count:t})}`])))}async function lo(t){let e=Array.from(document.querySelectorAll('details[id^="section-messages-contact-"]')).filter(s=>s.open).map(s=>s.dataset.contactPeer??"").filter(s=>s.length>0);if(e.length===0)return;(await Promise.all(e.map(s=>vt(t,s)))).some(Boolean)&&Vn().route==="messages"&&re()}var po=5e3,Fe=null,On="";function ka(){Fe!==null&&(window.clearTimeout(Fe),Fe=null)}function uo(){if(T.notice===On&&Fe!==null||(ka(),On=T.notice,T.notice.length===0))return;let t=T.notice;Fe=window.setTimeout(()=>{if(Fe=null,T.notice!==t)return;T.notice="",On="";let e=document.getElementById("notice-region");e instanceof HTMLElement&&(e.className="notice empty",e.replaceChildren())},po)}function ha(t){let e=a("button",{type:"button",class:"notification-dismiss",id:`${t}-dismiss`,ariaLabel:q.t("notice-dismiss"),title:q.t("notice-dismiss")},["\xD7"]);return e.addEventListener("click",()=>{t==="notice"?(T.notice="",ka(),On=""):T.error="";let n=document.getElementById(`${t}-region`);n instanceof HTMLElement&&(n.className=t==="notice"?"notice empty":"error-banner empty",n.replaceChildren())}),e}function re(){jn();let t=new Map;for(let P of document.querySelectorAll("[data-scroll-key]")){let V=P.dataset.scrollKey;V&&t.set(V,{top:P.scrollTop,left:P.scrollLeft})}let e={x:window.scrollX,y:window.scrollY},n=document.activeElement instanceof HTMLElement?document.activeElement:null,s=n?.id??"",i=n?.dataset.focusKey??"",r=n!==null&&n!==document.body,{route:o,docAnchor:c}=Vn(),l=o!==ma,d=document.getElementById("chat-log");d&&(T.chatStickToBottom=d.scrollTop+d.clientHeight>=d.scrollHeight-32);let p=c?ga(c):null,u={i18n:q,state:T,client:fn,rerender:re,setNotice:P=>{T.notice=P,T.error=""},setError:P=>{T.error=P}},m=a("a",{class:"skip-link",href:"#main-content"},[q.t("skip-content")]);m.addEventListener("click",P=>{P.preventDefault();let V=document.getElementById("main-content");V instanceof HTMLElement&&(V.focus(),V.scrollIntoView({block:"start"}))});let g=a("div",{class:"brand"},[a("span",{class:"brand-mark",ariaHidden:!0},[Dn("waypoints",22)]),a("span",{class:"brand-name"},[q.t("app-title")])]),h="language-select",v=a("select",{id:h,name:"locale",ariaLabel:q.t("locale-label"),data:{helpAnchor:"control-locale"}});for(let P of Oe){let V=a("option",{value:P.id},[q.t(P.labelKey)]);P.id===q.locale.id&&(V.selected=!0),v.append(V)}v.addEventListener("change",()=>{let P=v.value;q.setLocale(P);try{window.localStorage.setItem(va,P)}catch{}T.notice=q.t("locale-changed"),re();let V=document.getElementById(h);V instanceof HTMLSelectElement&&V.focus()});let y=T.status?ge(T):"blocked",f=`${q.t(`connection-${y}-help`)} ${q.t("connection-state-source")}`,w=a("span",{class:`connection-badge connection-${y}`,role:"status",title:f,ariaLabel:q.t("connection-status-aria",{state:`${q.t(`connection-${y}`)}. ${f}`}),data:{connectionState:y}},[q.t(`connection-${y}`)]),x=a("div",{class:"locale-wrap"},[a("label",{class:"field-label",for:h},[q.t("locale-label")]),v,a("a",{class:"help-link",href:"#/docs/control-locale",ariaLabel:q.t("help-link-aria",{control:q.t("locale-label")}),data:{helpAnchor:"control-locale",helpControl:"locale-label",focusKey:"help:control-locale:locale-label"}},["?"])]),b=a("button",{type:"button",id:"shutdown-all-button",class:"danger-button shutdown-button",title:q.t("shutdown-button-hint"),disabled:He},[He?q.t("shutdown-progress"):q.t("shutdown-button")]);b.addEventListener("click",()=>{co()});let k=a("header",{class:"app-header"},[w,a("div",{class:"header-status"},[x,b])]),E=a("nav",{class:"app-nav",ariaLabel:q.t("nav-label")}),C=a("ul",{class:"nav-tabs nav-tabs-primary"});for(let P of ro){let V=P.match.includes(o),se=q.t(P.labelKey),Ee=a("a",{href:`#/${P.route}`,...V?{ariaCurrent:"page"}:{},class:V?"nav-link active":"nav-link",title:se,data:{route:P.route,focusKey:`nav:${P.route}`}},[Dn(P.icon,20),a("span",{class:"nav-label"},[se])]);if(P.route==="messages"){let fe=qn(T);fe>0&&Ee.append(a("span",{class:"nav-unread",id:"nav-messages-unread",ariaLabel:q.t("chat-unread-count",{count:fe})},[String(fe)]))}C.append(a("li",{},[Ee]))}E.append(C);let z=a("div",{id:"notice-region",class:T.notice?"notice":"notice empty",role:"status",ariaLive:"polite"},T.notice?[a("span",{class:"notification-text"},[T.notice]),ha("notice")]:[]),S=a("div",{id:"error-region",class:T.error?"error-banner":"error-banner empty",role:"alert",ariaLive:"assertive"},T.error?[a("span",{class:"notification-text"},[T.error]),ha("error")]:[]);uo();let _=a("main",{id:"main-content",class:"app-main",tabIndex:-1});Lt?_.append(oa(o,p,u)):_.append(a("p",{class:"loading"},[q.t("loading")]));let $=a("footer",{class:"app-footer"},[a("p",{class:"footer-meta"},[q.t("footer-build",{version:Wn})])]),L=a("a",{class:"rail-link",id:"github-link",href:["https:","","github.com","quantlinks","quantlinks"].join("/"),ariaLabel:q.t("github-link-label"),title:q.t("github-link-label"),data:{helpAnchor:"control-github",helpControl:"github-link"}},[Dn("github",18),a("span",{class:"nav-label"},[q.t("github-link-label")])]);L.target="_blank",L.rel="noopener noreferrer";let K=a("aside",{class:"app-rail"},[g,E,L]),U=a("div",{id:"new-message-indicator",class:qn(T)>0?"new-message-indicator":"new-message-indicator empty",role:"status",ariaLive:"polite"}),ee=a("div",{class:"app-workspace"},[k,U,z,S,_,$]);Je(mn),mn.append(m,K,ee);for(let P of mn.querySelectorAll("[data-scroll-key]")){let V=P.dataset.scrollKey,se=V?t.get(V):null;se&&(P.scrollTop=se.top,P.scrollLeft=se.left)}let J=document.getElementById("chat-log");J&&T.chatStickToBottom&&(J.scrollTop=J.scrollHeight);let Y=document.getElementById("messages-body");Y instanceof HTMLTextAreaElement&&s==="messages-body"&&(Y.focus(),Y.setSelectionRange(T.messageComposerCaretStart,T.messageComposerCaretEnd));let D=!1;if(i){let P=Array.from(document.querySelectorAll("[data-focus-key]")).find(V=>V.dataset.focusKey===i);P&&(P.focus(),D=!0)}if(!D&&!i&&s){let P=document.getElementById(s);P instanceof HTMLElement&&(P.focus(),D=!0)}!D&&(l||s||i||r)&&_.focus(),ma=o,l?window.scrollTo(0,0):window.scrollTo(e.x,e.y),o==="docs"&&p&&document.getElementById(`doc-${p}`)?.scrollIntoView({block:"start"}),wa(),o==="messages"&&document.visibilityState==="visible"&&lo(u)}window.addEventListener("hashchange",()=>re());function xa(t){let e=t.trim();if(e.length===0)return;let n;try{n=new URL(e)}catch{return}if(n.protocol.toLowerCase()!=="p2p:")return;let s=n.hostname.toLowerCase();if(s==="contact"){try{Re(e)}catch{T.error=q.t("deep-link-invalid-contact"),re();return}T.pendingContactLink=e,T.formDrafts.contactAddLink=e;try{T.formDrafts.contactAddPetname=Re(e).claimedName}catch{T.formDrafts.contactAddPetname=""}window.location.hash!=="#/peers-requests"&&(window.location.hash="#/peers-requests"),T.error="",T.notice=q.t("deep-link-contact-loaded"),re();return}if(s==="share"){let i=n.pathname.replace(/^\/+/,"").trim();i.length>0&&(T.pendingShareId=i,window.location.hash!=="#/messages"&&(window.location.hash="#/messages"),T.error="",T.notice=q.t("deep-link-share-loaded",{id:i}),re());return}}window.quantlinksHandleDeepLink=xa;function $t(){let t=document.activeElement;return t instanceof HTMLElement?t.isContentEditable?!0:t.tagName==="INPUT"||t.tagName==="TEXTAREA"||t.tagName==="SELECT":!1}function fa(){return He}var hn=null,At=0,Ct=!1;function Sa(){hn===null&&(hn=window.setInterval(()=>{if(fa())return;let t=Vn().route==="messages"&&$t();T.setupBusy||T.dashboardBusy||$t()&&!t||(async()=>{let e=await Ts(fn,T);if(!fa()){if(e.error){At+=1,At>=2&&(T.error=Z(e.error,q),Ct=!0,re());return}if(At=0,Ct){T.error="",Ct=!1,re();return}e.changed&&(wa(),(!$t()||Vn().route==="messages")&&re())}})()},5e3))}async function go(){re();try{await we(fn,T),T.error&&(T.error=Z(T.error,q))}catch(e){T.error||(T.error=Z(e instanceof Error?e.message:String(e),q))}Lt=!0;let t=new URLSearchParams(window.location.search).get("pair");if(t)xa(t);else{let e=window.location.hash.replace(/^#\/?/,"");!Mt()&&(e===""||e==="overview")&&!T.setup.completed&&!T.onboardingDismissed&&(Lt=!0,window.location.hash="#/setup")}re(),Sa()}go();
