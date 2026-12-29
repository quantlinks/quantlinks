// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Relay framing, credit, and path rules.

use serde_json::{Value, json};

use crate::*;

fn name(id: &str) -> Outcome<()> {
    protocol::service_id(id)?;
    ensure(id.len() <= 64 && !id.contains('@'), "invalid endpoint name")
}

fn node(id: &str) -> Outcome<()> {
    ensure(
        (1..=48).contains(&id.len())
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
        "invalid node",
    )
}

fn check_hex(value: &Value, key: &str, length: usize) -> Outcome<()> {
    let id = text(value, key)?;
    ensure(id.len() == length && is_hex(id), "malformed identifier")
}

pub(crate) fn target(id: &str, via: Option<&str>) -> Outcome<String> {
    name(id)?;
    let Some(via) = via else {
        return Ok(format!("service:{id}"));
    };
    node(via)?;
    Ok(format!("service:{id}@{via}"))
}

fn limits(kind: &str, set: &Value) -> Outcome<()> {
    let (window, idle) = match kind {
        "messages" => (262_144, 3600),
        "control" => (131_072, 600),
        "live-media" => (524_288, 120),
        _ => (1_048_576, 3600),
    };
    let (frame, size) = (num(set, "max_frame_bytes")?, num(set, "window_bytes")?);
    ensure(
        (1..=64).contains(&num(set, "max_clients")?)
            && (2048..=65_536).contains(&frame)
            && (65_536..=window).contains(&size)
            && frame <= size / 2
            && (1..=idle).contains(&num(set, "idle_secs")?)
            && (1..=86_400).contains(&num(set, "lifetime_secs")?),
        "relay limits out of range",
    )
}

fn label(value: &Value, key: &str) -> Outcome<()> {
    let seen = text(value, key)?;
    ensure(
        (1..=96).contains(&seen.len()) && !seen.chars().any(char::is_control),
        "bad label",
    )
}

fn leg(one: &Value) -> Outcome<()> {
    label(one, "from")?;
    label(one, "to")?;
    let route = at(one, "route");
    if !route.is_null() {
        label(route, "next_hop")?;
    }
    let ok = match (text(one, "kind")?, text(one, "transport")?) {
        ("application-data", "ipc") | ("headless-relay", "quic") => route.is_null(),
        ("mesh", "mesh-link" | "mesh-route" | "unknown") => true,
        _ => false,
    };
    ensure(
        ok && at(one, "rtt_ms").as_u64().unwrap_or(0) <= 3_600_000,
        "bad leg",
    )
}

/// Validates one frame and returns its canonical encoding.
pub(crate) fn frame(bytes: &[u8]) -> Outcome<Vec<u8>> {
    let length = u32_at(bytes, 0)? as usize;
    ensure(
        length >= 2 && bytes.len() == length + 4,
        "bad relay frame length",
    )?;
    let (tag, body) = (bytes[4], &bytes[5..]);
    let (max, kind) = match tag {
        1 => (65_536, ""),
        2 => (4, ""),
        3 => (1, ""),
        4 => (32_768, "Established"),
        5 => (32_768, "PathReport"),
        6 => (32_768, "ApplicationEndpoint"),
        7 => (32_768, "IncomingCall"),
        8 => (1_048_576, ""),
        9 => (32_768, "LinkCall"),
        _ => return refuse("unknown relay frame"),
    };
    ensure(body.len() <= max, "relay frame too large")?;
    match tag {
        2 => ensure(
            (1..=1_048_576).contains(&u32::from_be_bytes(fixed(body)?)),
            "bad credit",
        )?,
        3 => ensure(body[0] < 14, "unknown end reason")?,
        _ => {}
    }
    if kind.is_empty() {
        return Ok(bytes.to_vec());
    }
    let v = schema().decode(kind, body)?;
    match tag {
        4 => {
            name(text(&v, "service_id")?)?;
            limits(text(&v, "kind")?, at(&v, "limits"))?;
            check_path(at(&v, "path"))?;
            check_hex(&v, "call", 32)?;
            check_hex(&v, "caller", 96)?;
            check_hex(&v, "host", 96)?;
        }
        5 => check_path(&v)?,
        6 => {
            name(text(&v, "service_id")?)?;
            check_hex(&v, "host", 96)?;
            if !at(&v, "limits").is_null() {
                limits(text(&v, "kind")?, at(&v, "limits"))?;
            }
        }
        7 => {
            check_hex(&v, "call", 32)?;
            check_hex(&v, "caller", 96)?;
            at(&v, "via").as_str().map_or(Ok(()), node)?;
        }
        _ => {
            name(text(&v, "service_id")?)?;
            check_hex(&v, "caller", 96)?;
            leg(at(&v, "leg"))?;
            ensure(at(at(&v, "leg"), "kind") != "mesh", "bad call leg")?;
        }
    }
    let body = schema().encode(kind, &v)?;
    let mut out = (body.len() as u32 + 1).to_be_bytes().to_vec();
    out.push(tag);
    out.extend(body.bytes());
    Ok(out)
}

pub(crate) fn window(size: u64, steps: &[Value]) -> Outcome<Vec<(bool, u64)>> {
    let mut used = 0;
    let mut out = Vec::new();
    for step in steps.iter().take(1024) {
        let credit = step
            .get(0)
            .and_then(Value::as_bool)
            .ok_or_else(|| Refused("step".into()))?;
        let value = u64::from(serde_json::from_value::<u32>(
            step.get(1).cloned().unwrap_or_default(),
        )?);
        let (ok, next) = if credit {
            (value > 0 && value <= used, used.wrapping_sub(value))
        } else {
            let cost = value.max(512);
            (cost <= size - used, used + cost)
        };
        if ok {
            used = next;
        }
        out.push((ok, size - used));
    }
    Ok(out)
}

fn hop<'a>(relays: &mut Vec<&'a str>, next: &'a str) {
    if relays.last() != Some(&next) {
        relays.push(next);
    }
}

const SCOPES: [&str; 3] = ["local", "remote", "relayed"];

pub(crate) fn path(legs: &Value, fast: &Value, complete: bool) -> Outcome<Value> {
    let legs = list(legs)?
        .iter()
        .map(|l| schema().normalize("PathLeg", l))
        .collect::<Outcome<Vec<_>>>()?;
    ensure((1..=8).contains(&legs.len()), "bad number of legs")?;
    let fast = schema().normalize("FastPath", fast)?;
    let (mut scope, mut relays) = (0, Vec::<&str>::new());
    let (mut unknown, mut usable) = (false, true);
    let (mut total, mut slowest, mut most) = (Some(0_u64), None, None);
    for (index, one) in legs.iter().enumerate() {
        leg(one)?;
        let (from, to) = (text(one, "from")?, text(one, "to")?);
        if index > 0 {
            ensure(text(&legs[index - 1], "to")? == from, "legs do not connect")?;
            hop(&mut relays, from);
        }
        match text(one, "kind")? {
            "application-data" => continue,
            "headless-relay" => scope = scope.max(1),
            _ => {
                scope = 2;
                hop(&mut relays, from);
                if at(one, "transport") != "mesh-link" {
                    usable = false;
                    let route = at(one, "route");
                    if route.is_null() {
                        unknown = true;
                    } else if at(route, "next_hop") != to {
                        hop(&mut relays, text(route, "next_hop")?);
                        unknown |= num(route, "hops")? > 2;
                    }
                }
                hop(&mut relays, to);
            }
        }
        let rtt = at(one, "rtt_ms").as_u64();
        total = total.zip(rtt).map(|(a, b)| a + b);
        if rtt > most {
            (most, slowest) = (rtt, Some(index));
        }
    }
    schema().normalize(
        "PathReport",
        &json!({
            "scope": SCOPES[scope], "delivery": "interactive", "protection": "end-to-end",
            "legs": legs, "relays": relays, "unknown_hops": unknown, "complete": complete,
            "usable": usable, "rtt_ms": total.filter(|_| complete), "bottleneck": slowest,
            "fast_path": if scope == 2 { fast } else { json!("not-applicable") },
        }),
    )
}

fn check_path(report: &Value) -> Outcome<()> {
    let built = path(
        at(report, "legs"),
        at(report, "fast_path"),
        flag(report, "complete")?,
    )?;
    ensure(built == *report, "path contradicts its legs")
}

pub(crate) fn refusal(report: &Value, wants: &Value) -> Outcome<Option<&'static str>> {
    if !flag(report, "usable")? {
        return Ok(Some("no-path"));
    }
    let rank = |v: &Value| SCOPES.iter().position(|s| v == s);
    let known: u64 = list(at(report, "legs"))?
        .iter()
        .filter_map(|l| at(l, "rtt_ms").as_u64())
        .sum();
    let slow = at(wants, "max_rtt_ms").as_u64().is_some_and(|max| {
        known > max || (at(report, "complete") == true && at(report, "rtt_ms").is_null())
    });
    let scope = at(report, "scope");
    let bad = slow
        || rank(scope) > rank(at(wants, "widest"))
        || (flag(wants, "direct_fast_path")?
            && scope == "relayed"
            && at(report, "fast_path") != "direct")
        || (flag(wants, "known_hops")? && flag(report, "unknown_hops")?)
        || at(wants, "max_relays")
            .as_u64()
            .is_some_and(|max| list(at(report, "relays")).map_or(0, <[Value]>::len) as u64 > max);
    Ok(bad.then_some("unsuitable"))
}

pub(crate) fn derive(shared: &[u8], transcript: &[u8; 48], label: &str) -> Outcome<Vec<u8>> {
    let info = format!("quantlinks.access.relay.v1/{label}");
    Ok(net_crypto::hash::hkdf_sha384(transcript, shared, info.as_bytes(), 32)?.to_vec())
}
