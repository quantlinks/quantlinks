// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Verification of v2 live-service boundary conformance vectors.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use net_auth::{DidKey, TimeConfidence};
use net_constrained::{CeremonyBundle, FrameType, ParcelHeader, SchcHeader};
use net_crypto::{SuiteId, identity_from_seed};
use net_dtn::{Bundle, BundleId, BundlePriority, LargeReplayWindow};
use net_envelope::{Envelope, TranscriptPolicy};
use net_media::{MediaBundle, MediaNoteKind, MediaTranscript};
use net_plugins::{
    PluginLimits, PluginManifest, PluginWorld, SignedPluginManifest, resource_covers,
};
use net_transport_proto::{
    AuthPolicy, PathId, SessionAuthMode, SessionConfig, SessionEngine, TransportError,
    ZeroRttOperation,
};
use net_update::{
    RELEASE_MANIFEST_VERSION, ReleaseManifest, ReleaseTrustRoot, SignedCounter, UpdateChannel,
    issue_signed_counter, verify_signed_counter,
};
use net_web::{GatewayMethod, WebError, gateway_http_error, gateway_request_from_parts};
use serde_json::Value;

use super::{
    expected_accepted, expected_str, expected_u64, hex_decode, hex_encode, input_str, input_u64,
};

/// Dispatches one v2 service-boundary vector.
#[allow(
    clippy::redundant_pub_crate,
    reason = "parent module dispatches to this private helper; crate visibility satisfies unreachable_pub"
)]
pub(crate) fn verify_service_vector(
    role: &str,
    kind: &str,
    input: &Value,
    expected: &Value,
) -> Result<(), String> {
    if role != "services" {
        return Err(format!("unknown v2 vector role {role}"));
    }
    match kind {
        "http3-gateway-request" => verify_http3_gateway_request(input, expected),
        "http3-gateway-error" => verify_http3_gateway_error(input, expected),
        "quic-anti-amplification" => verify_quic_anti_amplification(input, expected),
        "quic-zero-rtt" => verify_quic_zero_rtt(input, expected),
        "e0-schc-header" => verify_e0_schc_header(input, expected),
        "e0-ceremony" => verify_e0_ceremony(input, expected),
        "dtn-bundle" => verify_dtn_bundle(input, expected),
        "dtn-replay-window" => verify_dtn_replay_window(input, expected),
        "media-bundle" => verify_media_bundle(input, expected),
        "update-manifest" => verify_update_manifest(input, expected),
        "update-counter" => verify_update_counter(input, expected),
        "plugin-resource" => verify_plugin_resource(input, expected),
        _ => Err(format!("unknown v2 service vector kind {kind}")),
    }
}

fn optional_str<'a>(value: &'a Value, key: &str) -> Result<Option<&'a str>, String> {
    match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(item) => item
            .as_str()
            .map(Some)
            .ok_or_else(|| format!("{key} must be a string or null")),
    }
}

fn verify_http3_gateway_request(input: &Value, expected: &Value) -> Result<(), String> {
    let method = input_str(input, "method")?;
    let path = input_str(input, "path")?;
    let query = optional_str(input, "query")?;
    let url_header = optional_str(input, "p2p_url_header")?;
    let range_header = optional_str(input, "range_header")?;
    let accepted = expected_accepted(expected)?;
    match gateway_request_from_parts(method, path, query, url_header, range_header) {
        Ok(request) => {
            if !accepted {
                return Err(String::from("gateway request should have been rejected"));
            }
            let expected_url = expected_str(expected, "url")?;
            if request.url.to_string() != expected_url {
                return Err(format!(
                    "gateway URL mismatch: got {}, expected {expected_url}",
                    request.url
                ));
            }
            let expected_method = expected_str(expected, "method")?;
            let actual_method = match request.method {
                GatewayMethod::Get => "GET",
                GatewayMethod::Head => "HEAD",
                _ => "OTHER",
            };
            if actual_method != expected_method {
                return Err(format!("gateway method mismatch: got {actual_method}"));
            }
            if let Some(offset) = expected.get("range_offset").and_then(Value::as_u64) {
                let Some(range) = request.range else {
                    return Err(String::from("expected range missing from request"));
                };
                if range.offset != offset {
                    return Err(format!("range offset mismatch: got {}", range.offset));
                }
                let expected_length = expected_u64(expected, "range_length")?;
                if range.length != expected_length {
                    return Err(format!("range length mismatch: got {}", range.length));
                }
            } else if request.range.is_some() {
                return Err(String::from("unexpected range on full request"));
            }
            Ok(())
        }
        Err(_error) => {
            if accepted {
                Err(String::from("valid gateway request was rejected"))
            } else {
                Ok(())
            }
        }
    }
}

fn verify_http3_gateway_error(input: &Value, expected: &Value) -> Result<(), String> {
    let error = match input_str(input, "error")? {
        "offline_miss" => WebError::OfflineMiss,
        "range_rejected" => WebError::RangeRejected("bad range"),
        "invalid_url" => WebError::InvalidUrl("bad url"),
        "manifest_invalid" => WebError::ManifestInvalid("tampered manifest"),
        other => return Err(format!("unknown gateway error fixture {other}")),
    };
    let (status, response) = gateway_http_error(&error);
    if status != u16::try_from(expected_u64(expected, "status")?).unwrap_or(u16::MAX) {
        return Err(format!("gateway error status mismatch: got {status}"));
    }
    let content_type = expected_str(expected, "content_type")?;
    if response.header("content-type") != Some(content_type) {
        return Err(format!(
            "gateway error content-type mismatch: {:?}",
            response.header("content-type")
        ));
    }
    let length = expected_u64(expected, "content_length")?;
    if response.body.len() != usize::try_from(length).unwrap_or(usize::MAX)
        || response.header("content-length") != Some(length.to_string().as_str())
    {
        return Err(String::from("gateway error content-length mismatch"));
    }
    Ok(())
}

fn envelope_from_name(name: &str) -> Result<Envelope, String> {
    match name {
        "E0" => Ok(Envelope::E0),
        "E1" => Ok(Envelope::E1),
        "E2" => Ok(Envelope::E2),
        "E3" => Ok(Envelope::E3),
        other => Err(format!("unknown envelope {other}")),
    }
}

fn session_config(
    envelope: Envelope,
    allow_0rtt: bool,
    profile_anonymous: bool,
) -> Result<SessionConfig, String> {
    let policy = TranscriptPolicy {
        required_envelope: envelope,
        suite_floor: SuiteId::V1,
        allowed_suites: alloc::vec![SuiteId::V1],
        allow_classical_transport_pq: false,
    };
    let mut config = SessionConfig::new(envelope, policy, AuthPolicy::default())
        .map_err(|error| error.to_string())?;
    config.allow_0rtt = allow_0rtt;
    config.profile_anonymous = profile_anonymous;
    Ok(config)
}

fn established_engine(config: SessionConfig) -> Result<SessionEngine, String> {
    let time = TimeConfidence::new(500, 10).map_err(|error| error.to_string())?;
    let peer = identity_from_seed(&[0x21_u8; 32]).map_err(|error| error.to_string())?;
    let mut engine = SessionEngine::new(config).map_err(|error| error.to_string())?;
    engine
        .add_path(PathId::new(1))
        .map_err(|error| error.to_string())?;
    engine
        .begin_handshake(&time, 1, 1, SessionAuthMode::RawPublicKey)
        .map_err(|error| error.to_string())?;
    engine.record_client_flight_bytes(5_000);
    engine
        .authorize_server_flight(7_219)
        .map_err(|error| error.to_string())?;
    engine
        .complete_handshake(
            &time,
            peer.public_key().clone(),
            SuiteId::V1,
            [0x44_u8; 48],
            false,
        )
        .map_err(|error| error.to_string())?;
    Ok(engine)
}

fn verify_quic_anti_amplification(input: &Value, expected: &Value) -> Result<(), String> {
    let config = session_config(Envelope::E2, true, false)?;
    let mut engine = SessionEngine::new(config).map_err(|error| error.to_string())?;
    let client = input_u64(input, "client_flight_bytes")?;
    let requested = input_u64(input, "requested_bytes")?;
    engine.record_client_flight_bytes(client);
    let accepted = expected_accepted(expected)?;
    let result = engine.authorize_server_flight(requested);
    if accepted != result.is_ok() {
        return Err(format!(
            "anti-amplification mismatch: accepted={accepted}, result={result:?}"
        ));
    }
    Ok(())
}

const fn transport_error_name(error: &TransportError) -> &'static str {
    match error {
        TransportError::ZeroRttForbidden(_) => "zero_rtt_forbidden",
        TransportError::ReplayDetected => "replay_detected",
        TransportError::InvalidState(_) => "invalid_state",
        TransportError::TimeConfidenceInsufficient => "time_confidence_insufficient",
        _ => "other",
    }
}

fn verify_quic_zero_rtt(input: &Value, expected: &Value) -> Result<(), String> {
    let envelope = envelope_from_name(input_str(input, "envelope")?)?;
    let allow_0rtt = input
        .get("allow_0rtt")
        .and_then(Value::as_bool)
        .ok_or_else(|| String::from("input.allow_0rtt must be bool"))?;
    let anonymous = input
        .get("profile_anonymous")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let config = session_config(envelope, allow_0rtt, anonymous)?;
    let mut engine = established_engine(config)?;
    let operation = match input_str(input, "operation")? {
        "blob_range" => ZeroRttOperation::BlobRangeRequest {
            offset: input_u64(input, "offset")?,
            length: input_u64(input, "length")?,
        },
        "capability_invocation" => ZeroRttOperation::CapabilityInvocation,
        "crdt_mutation" => ZeroRttOperation::CrdtMutation,
        "chat_send" => ZeroRttOperation::ChatSend,
        "resolver_update" => ZeroRttOperation::ResolverUpdate,
        "control_mutation" => ZeroRttOperation::ControlMutation,
        other => return Err(format!("unknown 0-RTT operation {other}")),
    };
    let nonce_bytes = hex_decode(input_str(input, "nonce_hex")?)?;
    let nonce: [u8; 16] = nonce_bytes
        .try_into()
        .map_err(|_| String::from("nonce must be 16 bytes"))?;
    let time = TimeConfidence::new(500, 10).map_err(|error| error.to_string())?;
    let repeat = input
        .get("repeat")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let first = engine.check_0rtt(&time, &operation, nonce);
    let result = if repeat {
        engine.check_0rtt(&time, &operation, nonce)
    } else {
        first
    };
    let accepted = expected_accepted(expected)?;
    if let Err(error) = result {
        if accepted {
            return Err(format!("0-RTT operation was rejected: {error}"));
        }
        if let Some(expected_error) = expected.get("error").and_then(Value::as_str) {
            let actual = transport_error_name(&error);
            if actual != expected_error {
                return Err(format!(
                    "0-RTT error mismatch: got {actual}, expected {expected_error}"
                ));
            }
        }
        return Ok(());
    }
    if accepted {
        Ok(())
    } else {
        Err(String::from("0-RTT operation should have been rejected"))
    }
}

fn verify_e0_schc_header(input: &Value, expected: &Value) -> Result<(), String> {
    let frame_type = match input_str(input, "frame_type")? {
        "data" => FrameType::Data,
        "ack" => FrameType::Ack,
        "path_request" => FrameType::PathRequest,
        "path_response" => FrameType::PathResponse,
        other => return Err(format!("unknown frame type {other}")),
    };
    let flags =
        u8::try_from(input_u64(input, "flags")?).map_err(|_| String::from("flags overflow"))?;
    let ttl = u8::try_from(input_u64(input, "ttl")?).map_err(|_| String::from("ttl overflow"))?;
    let hop = u8::try_from(input_u64(input, "hop_count")?)
        .map_err(|_| String::from("hop_count overflow"))?;
    let label = u16::try_from(input_u64(input, "link_label")?)
        .map_err(|_| String::from("link_label overflow"))?;
    let context = u16::try_from(input_u64(input, "context_id")?)
        .map_err(|_| String::from("context_id overflow"))?;
    let sequence = u16::try_from(input_u64(input, "sequence")?)
        .map_err(|_| String::from("sequence overflow"))?;
    let accepted = expected_accepted(expected)?;
    let result = ParcelHeader::new(frame_type, flags, ttl, hop, label, sequence)
        .map_err(|error| error.to_string())
        .and_then(|header| {
            let compressed =
                SchcHeader::from_header(&header, context).map_err(|error| error.to_string())?;
            let wire = compressed.encode();
            let decoded = SchcHeader::decode(&wire).map_err(|error| error.to_string())?;
            if decoded.to_header(label) != header {
                return Err(String::from("SCHC expansion mismatch"));
            }
            if hex_encode(&header.encode()) != expected_str(expected, "header_hex")? {
                return Err(String::from("parcel header hex mismatch"));
            }
            if hex_encode(&wire) != expected_str(expected, "schc_hex")? {
                return Err(String::from("SCHC header hex mismatch"));
            }
            Ok(())
        });
    match result {
        Ok(()) if accepted => Ok(()),
        Ok(()) => Err(String::from("invalid E0 header was accepted")),
        Err(error) if accepted => Err(error),
        Err(_) => Ok(()),
    }
}

fn verify_e0_ceremony(input: &Value, expected: &Value) -> Result<(), String> {
    let bytes = hex_decode(input_str(input, "bundle_hex")?)?;
    let accepted = expected_accepted(expected)?;
    let decoded = CeremonyBundle::decode(&bytes);
    if accepted != decoded.is_ok() {
        return Err(format!(
            "ceremony vector mismatch: accepted={accepted}, result={}",
            decoded.is_ok()
        ));
    }
    if let Ok(bundle) = decoded {
        let encoded = bundle.encode().map_err(|error| error.to_string())?;
        let again = CeremonyBundle::decode(&encoded).map_err(|error| error.to_string())?;
        if again != bundle {
            return Err(String::from("ceremony bundle roundtrip mismatch"));
        }
    }
    Ok(())
}

fn verify_dtn_bundle(input: &Value, expected: &Value) -> Result<(), String> {
    let source_seed = u8::try_from(input_u64(input, "source_seed")?)
        .map_err(|_| String::from("source_seed overflow"))?;
    let dest_seed = u8::try_from(input_u64(input, "dest_seed")?)
        .map_err(|_| String::from("dest_seed overflow"))?;
    let label = input_str(input, "label")?;
    let payload = hex_decode(input_str(input, "payload_hex")?)?;
    let creation = input_u64(input, "creation_secs")?;
    let expiry = input_u64(input, "expiry_secs")?;
    let priority = match input_str(input, "priority")? {
        "bulk" => BundlePriority::Bulk,
        "low" => BundlePriority::Low,
        "normal" => BundlePriority::Normal,
        "high" => BundlePriority::High,
        "emergency" => BundlePriority::Emergency,
        other => return Err(format!("unknown bundle priority {other}")),
    };
    let custody = input
        .get("custody")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let sequence = input_u64(input, "sequence")?;
    let tamper = input
        .get("tamper")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let accepted = expected_accepted(expected)?;
    let source_key = identity_from_seed(&[source_seed; 32]).map_err(|error| error.to_string())?;
    let dest_key = identity_from_seed(&[dest_seed; 32]).map_err(|error| error.to_string())?;
    let source = DidKey::from_verifying_key(source_key.public_key().clone());
    let destination = DidKey::from_verifying_key(dest_key.public_key().clone());
    let result = BundleId::derive(label, &payload)
        .map_err(|error| error.to_string())
        .and_then(|id| {
            Bundle::new(
                id,
                source,
                destination,
                net_dtn::TaiTime::new(creation),
                net_dtn::TaiTime::new(expiry),
                priority,
                custody,
                sequence,
                payload,
            )
            .map_err(|error| error.to_string())
        });
    match result {
        Ok(bundle) => {
            if tamper {
                let mut encoded = bundle.encode().map_err(|error| error.to_string())?;
                encoded.push(0);
                let decoded = Bundle::decode(&encoded);
                if decoded.is_ok() != accepted {
                    return Err(String::from("tampered bundle acceptance mismatch"));
                }
                return Ok(());
            }
            if !accepted {
                return Err(String::from("invalid bundle was accepted"));
            }
            let encoded = bundle.encode().map_err(|error| error.to_string())?;
            let decoded = Bundle::decode(&encoded).map_err(|error| error.to_string())?;
            if decoded != bundle {
                return Err(String::from("bundle roundtrip mismatch"));
            }
            if hex_encode(bundle.id.as_bytes()) != expected_str(expected, "bundle_id_hex")? {
                return Err(String::from("bundle id mismatch"));
            }
            if u64::try_from(encoded.len()).unwrap_or(u64::MAX)
                != expected_u64(expected, "encoded_len")?
            {
                return Err(String::from("bundle encoded length mismatch"));
            }
            Ok(())
        }
        Err(error) => {
            if accepted {
                Err(error)
            } else {
                Ok(())
            }
        }
    }
}

fn verify_dtn_replay_window(input: &Value, expected: &Value) -> Result<(), String> {
    let window_size = input_u64(input, "window_size")?;
    let sequences = input
        .get("sequences")
        .and_then(Value::as_array)
        .ok_or_else(|| String::from("input.sequences must be an array"))?;
    let expected_results = expected
        .get("results")
        .and_then(Value::as_array)
        .ok_or_else(|| String::from("expected.results must be an array"))?;
    if sequences.len() != expected_results.len() {
        return Err(String::from("replay results length mismatch"));
    }
    let mut window = LargeReplayWindow::new(window_size).map_err(|error| error.to_string())?;
    for (sequence, expected_value) in sequences.iter().zip(expected_results) {
        let value = sequence
            .as_u64()
            .ok_or_else(|| String::from("sequence must be unsigned"))?;
        let expected_accepted = expected_value
            .as_bool()
            .ok_or_else(|| String::from("expected result must be bool"))?;
        let actual = window.observe(value).is_ok();
        if actual != expected_accepted {
            return Err(format!(
                "replay decision mismatch for sequence {value}: got {actual}, expected {expected_accepted}"
            ));
        }
    }
    Ok(())
}

fn verify_media_bundle(input: &Value, expected: &Value) -> Result<(), String> {
    let kind = match input_str(input, "kind")? {
        "audio_note" => MediaNoteKind::AudioNote,
        "video_note" => MediaNoteKind::VideoNote,
        other => return Err(format!("unknown media note kind {other}")),
    };
    let priority = match input_u64(input, "priority")? {
        0 => net_constrained::ParcelPriority::Bulk,
        1 => net_constrained::ParcelPriority::Low,
        2 => net_constrained::ParcelPriority::Normal,
        3 => net_constrained::ParcelPriority::High,
        4 => net_constrained::ParcelPriority::Emergency,
        other => return Err(format!("unknown parcel priority {other}")),
    };
    let transcript = MediaTranscript::new(
        input_str(input, "language")?,
        input_str(input, "transcript")?,
    )
    .map_err(|error| error.to_string())?;
    let payload = hex_decode(input_str(input, "payload_hex")?)?;
    let thumbnail = hex_decode(input_str(input, "thumbnail_hex")?)?;
    let duration_ms = u32::try_from(input_u64(input, "duration_ms")?)
        .map_err(|_| String::from("duration_ms overflow"))?;
    let symbol_size = u16::try_from(input_u64(input, "symbol_size")?)
        .map_err(|_| String::from("symbol_size overflow"))?;
    let symbol_count = usize::try_from(input_u64(input, "symbol_count")?)
        .map_err(|_| String::from("symbol_count overflow"))?;
    let custody = input
        .get("custody")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let accepted = expected_accepted(expected)?;
    let result = MediaBundle::from_payload(
        kind,
        input_str(input, "codec")?,
        duration_ms,
        priority,
        input_u64(input, "expiry_ms")?,
        custody,
        transcript,
        thumbnail,
        &payload,
        symbol_size,
        symbol_count,
    )
    .map_err(|error| error.to_string())
    .and_then(|bundle| {
        let encoded = bundle.encode().map_err(|error| error.to_string())?;
        let decoded = MediaBundle::decode(&encoded).map_err(|error| error.to_string())?;
        if decoded != bundle {
            return Err(String::from("media bundle roundtrip mismatch"));
        }
        let rebuilt = decoded
            .decode_payload()
            .map_err(|error| error.to_string())?;
        if hex_encode(&rebuilt) != expected_str(expected, "payload_hex")? {
            return Err(String::from("media bundle payload reconstruction mismatch"));
        }
        Ok(())
    });
    match result {
        Ok(()) if accepted => Ok(()),
        Ok(()) => Err(String::from("invalid media bundle was accepted")),
        Err(error) if accepted => Err(error),
        Err(_) => Ok(()),
    }
}

fn verify_update_manifest(input: &Value, expected: &Value) -> Result<(), String> {
    let channel = match input_str(input, "channel")? {
        "stable" => UpdateChannel::Stable,
        "beta" => UpdateChannel::Beta,
        "nightly" => UpdateChannel::Nightly,
        other => return Err(format!("unknown update channel {other}")),
    };
    let schema_version = u32::try_from(input_u64(input, "schema_version")?)
        .map_err(|_| String::from("schema_version overflow"))?;
    let accepted = expected_accepted(expected)?;
    if schema_version != RELEASE_MANIFEST_VERSION {
        return if accepted {
            Err(String::from(
                "unsupported manifest schema version was accepted",
            ))
        } else {
            Ok(())
        };
    }
    let release_id = input_str(input, "release_id")?;
    let counter = input_u64(input, "counter")?;
    let artifact = hex_decode(input_str(input, "artifact_sha384_hex")?)?;
    let full_hash = hex_decode(input_str(input, "full_release_hash_hex")?)?;
    let sbom = match optional_str(input, "sbom_sha384_hex")? {
        Some(text) => Some(hex_decode(text)?),
        None => None,
    };
    let delta_entry = match input.get("delta") {
        None | Some(Value::Null) => None,
        Some(delta) => Some(delta),
    };
    let delta_target = match delta_entry {
        Some(delta) => Some(hex_decode(input_str(
            delta,
            "target_full_release_hash_hex",
        )?)?),
        None => None,
    };
    if let Some(target) = &delta_target
        && target != &full_hash
    {
        return if accepted {
            Err(String::from(
                "delta target does not match full release hash",
            ))
        } else {
            Ok(())
        };
    }
    let constructed = match (delta_entry, delta_target) {
        (None, _) => ReleaseManifest::new_full(release_id, counter, channel, artifact, sbom),
        (Some(delta), Some(target)) => ReleaseManifest::new_delta(
            release_id,
            counter,
            channel,
            artifact,
            hex_decode(input_str(delta, "base_full_release_hash_hex")?)?,
            target,
            sbom,
        ),
        (Some(_), None) => return Err(String::from("delta target missing")),
    };
    if full_hash.len() != 48 {
        // Keep the full-hash field meaningful for tampered-digest vectors even
        // when the constructor already rejects malformed digest lengths.
        if constructed.is_ok() && input.get("delta").is_none_or(Value::is_null) {
            return if accepted {
                Err(String::from("full release hash length mismatch"))
            } else {
                Ok(())
            };
        }
    }
    let result = constructed
        .map_err(|error| error.to_string())
        .and_then(|manifest| {
            if input.get("delta").is_none_or(Value::is_null)
                && manifest.full_release_hash != full_hash
            {
                return Err(String::from("manifest full release hash mismatch"));
            }
            manifest.validate().map_err(|error| error.to_string())?;
            let signing = manifest
                .signing_bytes()
                .map_err(|error| error.to_string())?;
            if !signing.starts_with(b"quantlinks.update.manifest.v1\n") {
                return Err(String::from("manifest signing domain mismatch"));
            }
            let encoded = serde_json::to_vec(&manifest).map_err(|error| error.to_string())?;
            let decoded: ReleaseManifest =
                serde_json::from_slice(&encoded).map_err(|error| error.to_string())?;
            if decoded != manifest {
                return Err(String::from("manifest JSON roundtrip mismatch"));
            }
            let key = identity_from_seed(&[0x19_u8; 32]).map_err(|error| error.to_string())?;
            ReleaseTrustRoot::new(key.public_key().as_bytes().to_vec(), None, None)
                .map_err(|error| error.to_string())?;
            Ok(())
        });
    match result {
        Ok(()) if accepted => Ok(()),
        Ok(()) => Err(String::from("invalid update manifest was accepted")),
        Err(error) if accepted => Err(error),
        Err(_) => Ok(()),
    }
}

fn verify_update_counter(input: &Value, expected: &Value) -> Result<(), String> {
    let seed =
        u8::try_from(input_u64(input, "seed")?).map_err(|_| String::from("seed overflow"))?;
    let counter = input_u64(input, "counter")?;
    let key = identity_from_seed(&[seed; 32]).map_err(|error| error.to_string())?;
    let mut signed = issue_signed_counter(&key, counter).map_err(|error| error.to_string())?;
    if input
        .get("tamper_counter")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        signed = SignedCounter::new(counter.saturating_add(1), signed.signature);
    }
    if input
        .get("tamper_signature")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        let mut bytes = signed.signature.clone();
        if let Some(first) = bytes.first_mut() {
            *first ^= 0x01;
        }
        signed = SignedCounter::new(signed.counter, bytes);
    }
    let accepted = expected_accepted(expected)?;
    let result = verify_signed_counter(key.public_key(), &signed);
    if accepted != result.is_ok() {
        return Err(format!(
            "update counter verification mismatch: accepted={accepted}, result={result:?}"
        ));
    }
    Ok(())
}

fn verify_plugin_resource(input: &Value, expected: &Value) -> Result<(), String> {
    let seed = u8::try_from(input_u64(input, "publisher_seed")?)
        .map_err(|_| String::from("publisher_seed overflow"))?;
    let key = identity_from_seed(&[seed; 32]).map_err(|error| error.to_string())?;
    let publisher = DidKey::from_verifying_key(key.public_key().clone());
    let world = match input_str(input, "world")? {
        "http_service" => PluginWorld::HttpService,
        "http_middleware" => PluginWorld::HttpMiddleware,
        "chat" => PluginWorld::Chat,
        "blobs" => PluginWorld::Blobs,
        other => return Err(format!("unknown plugin world {other}")),
    };
    let resources = input
        .get("resources")
        .and_then(Value::as_array)
        .ok_or_else(|| String::from("input.resources must be an array"))?
        .iter()
        .map(|item| {
            item.as_str()
                .map(String::from)
                .ok_or_else(|| String::from("resource pattern must be a string"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let max_memory_bytes = input_u64(input, "max_memory_bytes")?;
    let max_fuel = input_u64(input, "max_fuel")?;
    let max_disk_bytes = input_u64(input, "max_disk_bytes")?;
    let plugin_id = input_str(input, "plugin_id")?;
    let plugin_version = input_str(input, "plugin_version")?;
    let entry = input_str(input, "entry")?;
    let accepted = expected_accepted(expected)?;
    let result = PluginLimits::new(max_memory_bytes, max_fuel, max_disk_bytes)
        .map_err(|error| error.to_string())
        .and_then(|limits| {
            PluginManifest::new(
                plugin_id,
                plugin_version,
                world,
                &publisher,
                entry,
                resources,
                limits,
            )
            .map_err(|error| error.to_string())
        })
        .and_then(|manifest| {
            let signed =
                SignedPluginManifest::sign(manifest, &key).map_err(|error| error.to_string())?;
            signed.verify().map_err(|error| error.to_string())?;
            let encoded = signed.encode().map_err(|error| error.to_string())?;
            let decoded =
                SignedPluginManifest::decode(&encoded).map_err(|error| error.to_string())?;
            if decoded != signed {
                return Err(String::from("plugin manifest roundtrip mismatch"));
            }
            let resource = input_str(input, "resource")?;
            let allowed = signed.manifest.allows_resource(resource);
            if let Some(expected_allowed) = expected.get("allows_resource").and_then(Value::as_bool)
                && allowed != expected_allowed
            {
                return Err(format!(
                    "plugin resource decision mismatch: got {allowed}, expected {expected_allowed}"
                ));
            }
            if let Some(pattern) = input.get("pattern").and_then(Value::as_str) {
                let expected_cover = expected
                    .get("covers_resource")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if resource_covers(pattern, resource) != expected_cover {
                    return Err(String::from("plugin resource_covers mismatch"));
                }
            }
            Ok(())
        });
    match result {
        Ok(()) if accepted => Ok(()),
        Ok(()) => Err(String::from("invalid plugin manifest was accepted")),
        Err(error) if accepted => Err(error),
        Err(_) => Ok(()),
    }
}
