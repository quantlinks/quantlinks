// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Telemetry consent behind a verifiable owner step-up.

use std::collections::BTreeSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use net_access::consent::{ApprovalPurpose, SignedTelemetryApproval, TelemetryApproval};
use net_keystore::{Argon2Params, MIN_PASSPHRASE_LEN, SecretBytes};
use net_telemetry::{OWNER_TELEMETRY_SCOPE, OwnerAuthorization, TelemetryScope};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::super::util::*;
use super::super::{Ctx, Reply, unknown};
use super::{Shared, clock, refused, restore, same};
use crate::telemetry::{TelemetryConsentStatus, field_key, parse_field};

const DOC: &str = "authz-telemetry";
const DEFAULT_SECS: u64 = 7 * 24 * 3600;
const MIN_SECS: u64 = 60;
const MAX_SECS: u64 = 90 * 24 * 3600;
const CHALLENGE_MS: u64 = 10 * 60 * 1000;
const STEP_UP_MS: u64 = 2 * 60 * 1000;
const MAX_CHALLENGES: usize = 8;
const MAX_PASSPHRASE: usize = 1024;
const FREE_ATTEMPTS: u32 = 5;
const LOCKOUT_MS: u64 = 60 * 1000;
const MAX_LOCKOUT_MS: u64 = 3600 * 1000;
const FIELDS: [&str; 10] = [
    "protocol_version",
    "platform_family",
    "interface_class",
    "radio_band",
    "uptime_bucket",
    "peer_count_bucket",
    "path_types",
    "delivered_count",
    "dropped_count",
    "coarse_cell",
];

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Doc {
    verifier: Option<Verifier>,
    failures: u32,
    locked_until_ms: u64,
    /// How the active consent was approved.
    method: String,
    granted_at_ms: u64,
}

#[derive(Clone, Serialize, Deserialize)]
struct Verifier {
    salt: String,
    hash: String,
}

struct Challenge {
    nonce: String,
    expires_mono: u64,
}

struct StepUp {
    scope: TelemetryScope,
    duration_secs: u64,
    method: &'static str,
    expires_mono: u64,
}

#[derive(Default)]
struct State {
    doc: Doc,
    /// A corrupt document must not reopen first-use enrollment.
    damaged: bool,
    challenges: Vec<Challenge>,
    step_up: Option<StepUp>,
}

#[derive(Default)]
pub(crate) struct Telemetry {
    state: Mutex<State>,
    /// Serializes passphrase derivation without holding `state`.
    deriving: Mutex<()>,
    was_active: AtomicBool,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Args {
    private_export: Option<bool>,
    public_publish: Option<bool>,
    public_fields: Option<Vec<String>>,
    duration_secs: Option<u64>,
    approval: Option<Value>,
    passphrase: Option<String>,
    current_passphrase: Option<String>,
}

impl Args {
    fn take(args: Value, payload: &[u8]) -> WfResult<(Self, Option<SecretBytes>)> {
        let mut parsed: Self = parse(args)?;
        let inline = parsed
            .passphrase
            .take()
            .map(|p| SecretBytes::new(p.into_bytes()));
        let secret = match (inline, payload.is_empty()) {
            (Some(_), false) => {
                return Err(invalid("give the passphrase once"));
            }
            (None, false) => Some(SecretBytes::from_slice(payload)),
            (inline, true) => inline,
        };
        if secret.as_ref().is_some_and(|s| s.len() > MAX_PASSPHRASE) {
            return Err(invalid("passphrase is too long"));
        }
        Ok((parsed, secret))
    }

    fn names_scope(&self) -> bool {
        self.private_export.is_some()
            || self.public_publish.is_some()
            || self.public_fields.is_some()
            || self.duration_secs.is_some()
    }
}

fn scope_of(
    private_export: bool,
    public_publish: bool,
    names: &[String],
) -> WfResult<TelemetryScope> {
    if names.len() > 32 {
        return Err(invalid("too many telemetry fields"));
    }
    let mut public_fields = BTreeSet::new();
    for name in names {
        public_fields.insert(
            parse_field(name).ok_or_else(|| invalid(format!("unknown telemetry field: {name}")))?,
        );
    }
    let scope = TelemetryScope {
        private_export,
        public_publish,
        public_fields,
    };
    check_scope(&scope)?;
    Ok(scope)
}

fn check_scope(scope: &TelemetryScope) -> WfResult<()> {
    scope
        .validate()
        .map_err(|error| invalid(error.to_string()))?;
    if !scope.private_export && !scope.public_publish {
        return Err(invalid(
            "consent is empty: enable private export or public publication",
        ));
    }
    Ok(())
}

fn duration_of(secs: Option<u64>) -> WfResult<u64> {
    let secs = secs.unwrap_or(DEFAULT_SECS);
    if (MIN_SECS..=MAX_SECS).contains(&secs) {
        Ok(secs)
    } else {
        Err(invalid(format!(
            "duration_secs must be between {MIN_SECS} and {MAX_SECS}"
        )))
    }
}

fn derive(secret: &SecretBytes, salt: &[u8]) -> WfResult<String> {
    let key = net_keystore::derive_kek(secret, salt, Argon2Params::default())
        .map_err(|_| invalid("cannot derive a key from this passphrase"))?;
    digest_hex(&key)
}

fn approval_of(value: Value) -> WfResult<SignedTelemetryApproval> {
    match value {
        Value::String(text) => {
            serde_json::from_str(&text).map_err(|_| invalid("approval is malformed"))
        }
        other => serde_json::from_value(other).map_err(|_| invalid("approval is malformed")),
    }
}

fn consent_json(status: &TelemetryConsentStatus) -> Value {
    json!({
        "active": status.active,
        "private_export": status.private_export,
        "public_publish": status.public_publish,
        "public_fields": status.public_fields,
        "expires_at_ms": status.expires_at_ms,
        "digest_hex": status.digest_hex,
    })
}

impl Telemetry {
    pub(crate) fn restore(&self, ctx: &Ctx) {
        let mut state = locked(&self.state);
        match ctx.load::<Doc>(DOC) {
            Ok(doc) => state.doc = doc,
            Err(_) => {
                state.doc = restore(ctx, DOC);
                state.damaged = true;
            }
        }
    }

    pub(crate) fn call(
        &self,
        shared: &Shared,
        ctx: &Ctx,
        op: &str,
        args: Value,
        payload: &[u8],
    ) -> WfResult<Reply> {
        match op {
            "status" => self.status(shared, ctx).map(Reply::from),
            "challenge" => {
                let nonce = random_id()?;
                let now = ctx.mono();
                let mut state = locked(&self.state);
                state.challenges.retain(|c| c.expires_mono > now);
                if state.challenges.len() >= MAX_CHALLENGES {
                    state.challenges.remove(0);
                }
                state.challenges.push(Challenge {
                    nonce: nonce.clone(),
                    expires_mono: now + CHALLENGE_MS,
                });
                Ok(json!({
                    "challenge": nonce,
                    "expires_at_ms": ctx.now() + CHALLENGE_MS,
                    "owner_configured": shared.owner_key(ctx)?.is_some(),
                })
                .into())
            }
            "enroll" => self.enroll(shared, ctx, args, payload),
            "grant" => {
                let step = self.verify(shared, ctx, args, payload)?;
                let mut state = locked(&self.state);
                state.step_up = None;
                Self::apply(ctx, &mut state, &step)?;
                drop(state);
                self.status(shared, ctx).map(Reply::from)
            }
            "step_up" => {
                let step = self.verify(shared, ctx, args, payload)?;
                let reply = json!({
                    "approved": true,
                    "method": step.method,
                    "expires_at_ms": ctx.now() + STEP_UP_MS,
                    "duration_secs": step.duration_secs,
                    "private_export": step.scope.private_export,
                    "public_publish": step.scope.public_publish,
                    "public_fields": step.scope.public_fields.iter().map(|f| field_key(*f)).collect::<Vec<_>>(),
                });
                locked(&self.state).step_up = Some(step);
                Ok(reply.into())
            }
            "revoke" => {
                let mut state = locked(&self.state);
                ctx.daemon.revoke_telemetry_consent()?;
                Self::clear(ctx, &mut state);
                drop(state);
                self.status(shared, ctx).map(Reply::from)
            }
            _ => Err(unknown(op)),
        }
    }

    fn status(&self, shared: &Shared, ctx: &Ctx) -> WfResult<Value> {
        let now = clock(ctx)?;
        let status = ctx.daemon.telemetry_consent_status(now)?;
        let owner = shared.owner_key(ctx)?.is_some();
        let state = locked(&self.state);
        let enrolled = state.doc.verifier.is_some();
        let mut methods = Vec::new();
        if owner {
            methods.push("owner_approval");
        }
        if enrolled {
            methods.push("passphrase");
        }
        let mut out = consent_json(&status);
        let extra = json!({
            "method": if status.active { state.doc.method.as_str() } else { "" },
            "granted_at_ms": if status.active { state.doc.granted_at_ms } else { 0 },
            "remaining_ms": if status.active { status.expires_at_ms.saturating_sub(now) } else { 0 },
            "step_up_methods": methods,
            "passphrase_enrolled": enrolled,
            "enrollment_requires_approval": owner,
            "locked_until_ms": if state.doc.locked_until_ms > ctx.now() { state.doc.locked_until_ms } else { 0 },
            "step_up_pending": state.step_up.as_ref().is_some_and(|s| s.expires_mono > ctx.mono()),
            "available_fields": FIELDS,
            "default_duration_secs": DEFAULT_SECS,
            "min_duration_secs": MIN_SECS,
            "max_duration_secs": MAX_SECS,
        });
        if let (Some(out), Value::Object(extra)) = (out.as_object_mut(), extra) {
            out.extend(extra);
        }
        Ok(out)
    }

    pub(crate) fn snapshot(&self, ctx: &Ctx) -> Value {
        clock(ctx)
            .and_then(|now| ctx.daemon.telemetry_consent_status(now))
            .map_or(Value::Null, |status| consent_json(&status))
    }

    pub(crate) fn tick(&self, ctx: &Ctx) {
        let active = clock(ctx)
            .and_then(|now| ctx.daemon.telemetry_consent_status(now))
            .is_ok_and(|status| status.active);
        if self.was_active.swap(active, Ordering::Relaxed) != active {
            ctx.changed();
        }
    }

    fn enroll(&self, shared: &Shared, ctx: &Ctx, args: Value, payload: &[u8]) -> WfResult<Reply> {
        let (mut args, secret) = Args::take(args, payload)?;
        let secret = secret.ok_or_else(|| invalid("passphrase is required"))?;
        if secret.len() < MIN_PASSPHRASE_LEN {
            return Err(invalid("passphrase must be at least 8 bytes"));
        }
        let current = args
            .current_passphrase
            .take()
            .map(|p| SecretBytes::new(p.into_bytes()));
        let owner = shared.owner_key(ctx)?;
        let _serial = locked(&self.deriving);
        let (enrolled, damaged) = {
            let state = locked(&self.state);
            (state.doc.verifier.is_some(), state.damaged)
        };
        if let Some(approval) = args.approval.take() {
            self.open_approval(shared, ctx, approval, ApprovalPurpose::Enroll)?;
        } else if let (true, Some(current)) = (enrolled, current) {
            self.check_passphrase(ctx, &current)?;
        } else if enrolled {
            return Err(refused(
                "the current passphrase or an owner approval is required",
            ));
        } else if owner.is_some() {
            return Err(refused(
                "an owner approval is required to enroll a passphrase",
            ));
        } else if damaged {
            return Err(refused(
                "the stored passphrase is damaged; configure an owner key to replace it",
            ));
        }
        let salt = random::<16>()?;
        let verifier = Verifier {
            salt: hex(&salt),
            hash: derive(&secret, &salt)?,
        };
        let mut state = locked(&self.state);
        let mut doc = state.doc.clone();
        doc.verifier = Some(verifier);
        doc.failures = 0;
        doc.locked_until_ms = 0;
        ctx.save(DOC, &doc)?;
        state.doc = doc;
        state.damaged = false;
        state.step_up = None;
        drop(state);
        ctx.log("info", "telemetry step-up passphrase enrolled");
        self.status(shared, ctx).map(Reply::from)
    }

    fn open_approval(
        &self,
        shared: &Shared,
        ctx: &Ctx,
        approval: Value,
        purpose: ApprovalPurpose,
    ) -> WfResult<TelemetryApproval> {
        let owner = shared
            .owner_key(ctx)?
            .ok_or_else(|| refused("this node has no owner key"))?;
        let approval = approval_of(approval)?
            .verify(&owner)
            .map_err(|error| refused(format!("owner approval rejected: {error}")))?;
        if approval.purpose != purpose {
            return Err(refused("owner approval is for a different action"));
        }
        let now = ctx.mono();
        let mut state = locked(&self.state);
        state.challenges.retain(|c| c.expires_mono > now);
        let index = state
            .challenges
            .iter()
            .position(|c| c.nonce == approval.challenge)
            .ok_or_else(|| refused("owner approval is expired or already used"))?;
        state.challenges.remove(index);
        Ok(approval)
    }

    /// Callers hold `deriving`.
    fn check_passphrase(&self, ctx: &Ctx, secret: &SecretBytes) -> WfResult<()> {
        let now = ctx.now();
        let verifier = {
            let state = locked(&self.state);
            let verifier = state
                .doc
                .verifier
                .clone()
                .ok_or_else(|| refused("no step-up passphrase is enrolled"))?;
            if state.doc.locked_until_ms > now {
                return Err(refused(format!(
                    "too many wrong passphrases; retry in {} seconds",
                    (state.doc.locked_until_ms - now).div_ceil(1000)
                )));
            }
            verifier
        };
        let hash = derive(secret, &unhex(&verifier.salt)?)?;
        let mut state = locked(&self.state);
        if same(hash.as_bytes(), verifier.hash.as_bytes()) {
            if state.doc.failures > 0 {
                state.doc.failures = 0;
                state.doc.locked_until_ms = 0;
                ctx.save(DOC, &state.doc)?;
            }
            return Ok(());
        }
        state.doc.failures = state.doc.failures.saturating_add(1);
        if state.doc.failures >= FREE_ATTEMPTS {
            let shift = (state.doc.failures - FREE_ATTEMPTS).min(10);
            state.doc.locked_until_ms = now + (LOCKOUT_MS << shift).min(MAX_LOCKOUT_MS);
        }
        ctx.save(DOC, &state.doc)?;
        Err(refused("wrong passphrase"))
    }

    fn verify(&self, shared: &Shared, ctx: &Ctx, args: Value, payload: &[u8]) -> WfResult<StepUp> {
        let (mut args, secret) = Args::take(args, payload)?;
        let named = if args.names_scope() {
            Some((
                scope_of(
                    args.private_export.unwrap_or(false),
                    args.public_publish.unwrap_or(false),
                    args.public_fields.as_deref().unwrap_or_default(),
                )?,
                duration_of(args.duration_secs)?,
            ))
        } else {
            None
        };
        let (scope, duration_secs, method) = match (args.approval.take(), secret) {
            (Some(_), Some(_)) => return Err(invalid("give either an approval or a passphrase")),
            (Some(approval), None) => {
                let approval = self.open_approval(shared, ctx, approval, ApprovalPurpose::Grant)?;
                let names: Vec<String> = approval.public_fields.into_iter().collect();
                let scope = scope_of(approval.private_export, approval.public_publish, &names)?;
                let secs = duration_of(Some(approval.duration_secs))?;
                if let Some((wanted, wanted_secs)) = named
                    && (wanted != scope || (args.duration_secs.is_some() && wanted_secs != secs))
                {
                    return Err(refused("owner approval covers a different consent"));
                }
                (scope, secs, "owner_approval")
            }
            (None, Some(secret)) => {
                let (scope, secs) = named.ok_or_else(|| {
                    invalid("consent is empty: enable private export or public publication")
                })?;
                let _serial = locked(&self.deriving);
                self.check_passphrase(ctx, &secret)?;
                (scope, secs, "passphrase")
            }
            (None, None) => {
                if named.is_none() {
                    return Err(invalid(
                        "consent is empty: enable private export or public publication",
                    ));
                }
                return Err(refused(
                    "owner step-up required: give an owner-signed approval or the passphrase",
                ));
            }
        };
        Ok(StepUp {
            scope,
            duration_secs,
            method,
            expires_mono: ctx.mono() + STEP_UP_MS,
        })
    }

    fn apply(ctx: &Ctx, state: &mut State, step: &StepUp) -> WfResult<TelemetryConsentStatus> {
        let now = clock(ctx)?;
        let authorization = OwnerAuthorization {
            scope: OWNER_TELEMETRY_SCOPE.into(),
            step_up: true,
            expires_at_ms: now + STEP_UP_MS,
        };
        ctx.daemon.grant_telemetry_consent(
            step.scope.clone(),
            &authorization,
            now,
            now + step.duration_secs * 1000,
        )?;
        state.doc.method = step.method.into();
        state.doc.granted_at_ms = now;
        if !state.damaged {
            ctx.save(DOC, &state.doc)?;
        }
        ctx.changed();
        ctx.log(
            "info",
            &format!(
                "telemetry consent granted method={} duration_secs={}",
                step.method, step.duration_secs
            ),
        );
        ctx.daemon.telemetry_consent_status(now)
    }

    pub(crate) fn redeem(
        &self,
        ctx: &Ctx,
        scope: &TelemetryScope,
    ) -> WfResult<TelemetryConsentStatus> {
        check_scope(scope)?;
        let mut state = locked(&self.state);
        let step = state
            .step_up
            .take()
            .filter(|step| step.expires_mono > ctx.mono())
            .ok_or_else(|| {
                refused("verified owner step-up required: run telemetry.step_up or telemetry.grant")
            })?;
        if step.scope != *scope {
            return Err(refused("owner step-up covers a different consent"));
        }
        Self::apply(ctx, &mut state, &step)
    }

    fn clear(ctx: &Ctx, state: &mut State) {
        state.step_up = None;
        state.challenges.clear();
        if !state.doc.method.is_empty() {
            state.doc.method.clear();
            state.doc.granted_at_ms = 0;
            if !state.damaged {
                drop(ctx.save(DOC, &state.doc));
            }
        }
        ctx.changed();
    }

    pub(crate) fn forget(&self, ctx: &Ctx) {
        Self::clear(ctx, &mut locked(&self.state));
    }
}
