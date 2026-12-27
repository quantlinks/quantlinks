// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! System policy layer: signed, restrict-only config constraints.

use alloc::string::String;
use alloc::vec::Vec;

use net_auth::DidKey;
use net_crypto::{Signature, SignatureKeyPair, sign, verify};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::ConfigError;
use crate::schema::{ConfigDocument, NodeRoleName, PresetName, RoutingProfileName};

/// Maximum serialized signed config policy bytes.
pub const MAX_CONFIG_POLICY_BYTES: usize = 1_048_576;
/// Domain separator for config policy signatures.
const POLICY_DOMAIN: &[u8] = b"quantlinks.config.policy.v1";

/// Restrict-only system policy constraints.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ConfigPolicy {
    /// Allowed node roles.
    pub allowed_roles: Option<Vec<NodeRoleName>>,
    /// Allowed intent presets.
    pub allowed_presets: Option<Vec<PresetName>>,
    /// Allowed routing profiles.
    pub allowed_routing_profiles: Option<Vec<RoutingProfileName>>,
    /// Disable DHT discovery.
    pub disable_dht: Option<bool>,
    /// Disable relay paths.
    pub disable_relay: Option<bool>,
    /// Disable garlic routing.
    pub disable_garlic: Option<bool>,
    /// Disable VPN workload.
    pub disable_vpn: Option<bool>,
    /// Disable plugin runtime.
    pub disable_plugins: Option<bool>,
    /// Disable live video.
    pub disable_video: Option<bool>,
    /// Disable push-to-talk voice.
    pub disable_ptt: Option<bool>,
    /// Require post-quantum crypto.
    pub require_post_quantum: Option<bool>,
    /// Maximum peers.
    pub max_peers: Option<u32>,
    /// Maximum routing hop count.
    pub max_hop_count: Option<u8>,
    /// Minimum crypto suite floor.
    pub min_suite_floor: Option<u16>,
    /// Maximum video FPS.
    pub max_video_fps: Option<u8>,
    /// Maximum video bitrate.
    pub max_video_bitrate_bps: Option<u32>,
    /// Maximum plugin memory bytes.
    pub max_memory_bytes: Option<u64>,
    /// Maximum plugin fuel.
    pub max_fuel: Option<u64>,
    /// Maximum plugin disk bytes.
    pub max_disk_bytes: Option<u64>,
    /// Maximum tolerated RTT.
    pub max_rtt_ms: Option<u64>,
}

impl ConfigPolicy {
    /// Validates policy bounds.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::InvalidConfig`] for zero/out-of-range bounds.
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.max_peers == Some(0) || self.max_hop_count == Some(0) {
            return Err(ConfigError::InvalidConfig(
                "policy max_peers/max_hop_count must be non-zero",
            ));
        }
        if self.min_suite_floor == Some(0) {
            return Err(ConfigError::InvalidConfig(
                "policy min_suite_floor must be non-zero",
            ));
        }
        if self.max_video_fps == Some(0)
            || self.max_video_fps.is_some_and(|fps| fps > 5)
            || self.max_video_bitrate_bps == Some(0)
            || self
                .max_video_bitrate_bps
                .is_some_and(|rate| !(100_000..=2_000_000).contains(&rate))
        {
            return Err(ConfigError::InvalidConfig(
                "policy video bounds out of range",
            ));
        }
        if self.max_memory_bytes == Some(0)
            || self.max_fuel == Some(0)
            || self.max_disk_bytes == Some(0)
            || self.max_rtt_ms == Some(0)
        {
            return Err(ConfigError::InvalidConfig(
                "policy resource limits must be non-zero",
            ));
        }
        Ok(())
    }

    /// Merges a child policy restrictively; any loosening is rejected.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::PolicyLoosened`] when the child broadens a parent bound.
    pub fn merge_restrictive(&self, child: &Self) -> Result<Self, ConfigError> {
        self.validate()?;
        child.validate()?;
        Ok(Self {
            allowed_roles: merge_subset(
                self.allowed_roles.as_ref(),
                child.allowed_roles.as_ref(),
                "allowed_roles",
            )?,
            allowed_presets: merge_subset(
                self.allowed_presets.as_ref(),
                child.allowed_presets.as_ref(),
                "allowed_presets",
            )?,
            allowed_routing_profiles: merge_subset(
                self.allowed_routing_profiles.as_ref(),
                child.allowed_routing_profiles.as_ref(),
                "allowed_routing_profiles",
            )?,
            disable_dht: merge_required_bool(self.disable_dht, child.disable_dht, "disable_dht")?,
            disable_relay: merge_required_bool(
                self.disable_relay,
                child.disable_relay,
                "disable_relay",
            )?,
            disable_garlic: merge_required_bool(
                self.disable_garlic,
                child.disable_garlic,
                "disable_garlic",
            )?,
            disable_vpn: merge_required_bool(self.disable_vpn, child.disable_vpn, "disable_vpn")?,
            disable_plugins: merge_required_bool(
                self.disable_plugins,
                child.disable_plugins,
                "disable_plugins",
            )?,
            disable_video: merge_required_bool(
                self.disable_video,
                child.disable_video,
                "disable_video",
            )?,
            disable_ptt: merge_required_bool(self.disable_ptt, child.disable_ptt, "disable_ptt")?,
            require_post_quantum: merge_required_bool(
                self.require_post_quantum,
                child.require_post_quantum,
                "require_post_quantum",
            )?,
            max_peers: merge_max(self.max_peers, child.max_peers, "max_peers")?,
            max_hop_count: merge_max(self.max_hop_count, child.max_hop_count, "max_hop_count")?,
            min_suite_floor: merge_min(
                self.min_suite_floor,
                child.min_suite_floor,
                "min_suite_floor",
            )?,
            max_video_fps: merge_max(self.max_video_fps, child.max_video_fps, "max_video_fps")?,
            max_video_bitrate_bps: merge_max(
                self.max_video_bitrate_bps,
                child.max_video_bitrate_bps,
                "max_video_bitrate_bps",
            )?,
            max_memory_bytes: merge_max(
                self.max_memory_bytes,
                child.max_memory_bytes,
                "max_memory_bytes",
            )?,
            max_fuel: merge_max(self.max_fuel, child.max_fuel, "max_fuel")?,
            max_disk_bytes: merge_max(self.max_disk_bytes, child.max_disk_bytes, "max_disk_bytes")?,
            max_rtt_ms: merge_max(self.max_rtt_ms, child.max_rtt_ms, "max_rtt_ms")?,
        })
    }

    /// Applies this policy restrictively to a config document and returns
    /// key paths constrained by policy.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::PolicyViolation`] when role/preset/profile is disallowed.
    #[allow(
        clippy::too_many_lines,
        reason = "policy enforcement enumerates each restrictable config key"
    )]
    pub fn enforce_on(&self, document: &mut ConfigDocument) -> Result<Vec<String>, ConfigError> {
        self.validate()?;
        let mut touched = Vec::new();
        if let Some(allowed) = &self.allowed_roles {
            if !allowed.contains(&document.node.role) {
                return Err(ConfigError::PolicyViolation(
                    "node.role is not allowed by policy",
                ));
            }
            touched.push(String::from("node.role"));
        }
        if let Some(allowed) = &self.allowed_presets {
            if !allowed.contains(&document.node.preset) {
                return Err(ConfigError::PolicyViolation(
                    "node.preset is not allowed by policy",
                ));
            }
            touched.push(String::from("node.preset"));
        }
        if let Some(allowed) = &self.allowed_routing_profiles {
            if document
                .network
                .allowed_routing_profiles
                .iter()
                .any(|profile| !allowed.contains(profile))
            {
                return Err(ConfigError::PolicyViolation(
                    "network.allowed_routing_profiles exceeds policy",
                ));
            }
            if !allowed.contains(&document.routing.default_profile) {
                return Err(ConfigError::PolicyViolation(
                    "routing.default_profile is not allowed by policy",
                ));
            }
            touched.push(String::from("network.allowed_routing_profiles"));
            touched.push(String::from("routing.default_profile"));
        }
        if self.disable_dht == Some(true) {
            document.network.enable_dht = false;
            touched.push(String::from("network.enable_dht"));
        }
        if self.disable_relay == Some(true) {
            document.routing.allow_relay = false;
            touched.push(String::from("routing.allow_relay"));
        }
        if self.disable_garlic == Some(true) {
            document.routing.allow_garlic = false;
            touched.push(String::from("routing.allow_garlic"));
        }
        if self.disable_vpn == Some(true) {
            document.vpn.enabled = false;
            touched.push(String::from("vpn.enabled"));
        }
        if self.disable_plugins == Some(true) {
            document.plugins.enabled = false;
            touched.push(String::from("plugins.enabled"));
        }
        if self.disable_video == Some(true) {
            document.media.video_enabled = false;
            touched.push(String::from("media.video_enabled"));
        }
        if self.disable_ptt == Some(true) {
            document.media.ptt_enabled = false;
            touched.push(String::from("media.ptt_enabled"));
        }
        if self.require_post_quantum == Some(true) {
            document.crypto.require_post_quantum = true;
            touched.push(String::from("crypto.require_post_quantum"));
        }
        if let Some(max_peers) = self.max_peers {
            document.network.max_peers = document.network.max_peers.min(max_peers);
            touched.push(String::from("network.max_peers"));
        }
        if let Some(max_hop) = self.max_hop_count {
            document.routing.max_hop_count = document.routing.max_hop_count.min(max_hop);
            touched.push(String::from("routing.max_hop_count"));
        }
        if let Some(floor) = self.min_suite_floor {
            document.crypto.suite_floor = document.crypto.suite_floor.max(floor);
            touched.push(String::from("crypto.suite_floor"));
        }
        if let Some(max_fps) = self.max_video_fps {
            document.media.max_video_fps = document.media.max_video_fps.min(max_fps);
            touched.push(String::from("media.max_video_fps"));
        }
        if let Some(max_bitrate) = self.max_video_bitrate_bps {
            document.media.max_video_bitrate_bps =
                document.media.max_video_bitrate_bps.min(max_bitrate);
            touched.push(String::from("media.max_video_bitrate_bps"));
        }
        if let Some(max_memory) = self.max_memory_bytes {
            document.plugins.max_memory_bytes = document.plugins.max_memory_bytes.min(max_memory);
            touched.push(String::from("plugins.max_memory_bytes"));
        }
        if let Some(max_fuel) = self.max_fuel {
            document.plugins.max_fuel = document.plugins.max_fuel.min(max_fuel);
            touched.push(String::from("plugins.max_fuel"));
        }
        if let Some(max_disk) = self.max_disk_bytes {
            document.plugins.max_disk_bytes = document.plugins.max_disk_bytes.min(max_disk);
            touched.push(String::from("plugins.max_disk_bytes"));
        }
        if let Some(max_rtt) = self.max_rtt_ms {
            document.resilience.max_rtt_ms = document.resilience.max_rtt_ms.min(max_rtt);
            touched.push(String::from("resilience.max_rtt_ms"));
        }
        Ok(touched)
    }
}

/// Verified signed config policy that can only be built at a trust boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VerifiedConfigPolicy {
    /// Signed policy that already passed issuer, signature, and bound checks.
    signed: SignedConfigPolicy,
}

impl VerifiedConfigPolicy {
    /// Verifies an untrusted signed policy once at the trust boundary.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::PolicySignatureInvalid`] or validation errors.
    pub(crate) fn verify(signed: SignedConfigPolicy) -> Result<Self, ConfigError> {
        signed.verify()?;
        Ok(Self { signed })
    }

    /// Parses and verifies untrusted encoded policy bytes once.
    ///
    /// # Errors
    ///
    /// Returns parse, size, signature, or validation errors.
    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, ConfigError> {
        if bytes.len() > MAX_CONFIG_POLICY_BYTES {
            return Err(ConfigError::InvalidConfig("config policy too large"));
        }
        let signed: SignedConfigPolicy = serde_json::from_slice(bytes)
            .map_err(|error| ConfigError::Serialization(error.to_string()))?;
        Self::verify(signed)
    }

    /// Returns the validated policy constraints.
    pub(crate) const fn policy(&self) -> &ConfigPolicy {
        &self.signed.policy
    }

    /// Returns the issuer DID string.
    pub(crate) fn issuer(&self) -> &str {
        self.signed.issuer()
    }

    /// Consumes the wrapper and returns the verified signed policy.
    pub(crate) fn into_signed(self) -> SignedConfigPolicy {
        self.signed
    }
}

/// ML-DSA-87-signed config policy bundle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedConfigPolicy {
    /// Signed policy constraints.
    pub policy: ConfigPolicy,
    /// Issuer `did:key`.
    pub issuer: String,
    /// Lowercase hex ML-DSA-87 signature.
    pub signature_hex: String,
}

impl SignedConfigPolicy {
    /// Signs a validated config policy.
    ///
    /// # Errors
    ///
    /// Returns validation, serialization, or signing errors.
    pub fn sign(policy: ConfigPolicy, key: &SignatureKeyPair) -> Result<Self, ConfigError> {
        policy.validate()?;
        let issuer = DidKey::from_verifying_key(key.public_key().clone());
        let payload = signing_payload(&policy)?;
        let signature =
            sign(key.secret_key(), &payload).map_err(|_| ConfigError::PolicySignatureInvalid)?;
        Ok(Self {
            policy,
            issuer: issuer.to_did_string(),
            signature_hex: hex_encode(signature.as_bytes()),
        })
    }

    /// Verifies issuer DID, signature, and policy validation.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::PolicySignatureInvalid`] or encoding errors.
    pub fn verify(&self) -> Result<(), ConfigError> {
        self.policy.validate()?;
        let issuer =
            DidKey::parse(&self.issuer).map_err(|_| ConfigError::PolicySignatureInvalid)?;
        let signature_bytes =
            hex_decode(&self.signature_hex).map_err(|_| ConfigError::PolicySignatureInvalid)?;
        let signature = Signature::from_bytes(&signature_bytes)
            .map_err(|_| ConfigError::PolicySignatureInvalid)?;
        let payload = signing_payload(&self.policy)?;
        verify(issuer.verifying_key(), &payload, &signature)
            .map_err(|_| ConfigError::PolicySignatureInvalid)
    }

    /// Encodes the signed policy as JSON.
    ///
    /// # Errors
    ///
    /// Returns serialization or size errors.
    pub fn encode(&self) -> Result<Vec<u8>, ConfigError> {
        let bytes = serde_json::to_vec(self)
            .map_err(|error| ConfigError::Serialization(error.to_string()))?;
        if bytes.len() > MAX_CONFIG_POLICY_BYTES {
            return Err(ConfigError::InvalidConfig("config policy too large"));
        }
        Ok(bytes)
    }

    /// Decodes and verifies a signed config policy.
    ///
    /// # Errors
    ///
    /// Returns parse, size, or signature errors.
    pub fn decode(bytes: &[u8]) -> Result<Self, ConfigError> {
        VerifiedConfigPolicy::decode(bytes).map(VerifiedConfigPolicy::into_signed)
    }

    /// Returns the issuer DID string.
    #[must_use]
    pub fn issuer(&self) -> &str {
        &self.issuer
    }
}

/// Builds domain-separated canonical policy signing payload.
fn signing_payload(policy: &ConfigPolicy) -> Result<Vec<u8>, ConfigError> {
    let encoded = serde_json::to_vec(policy)
        .map_err(|error| ConfigError::Serialization(error.to_string()))?;
    let mut payload = Vec::from(POLICY_DOMAIN);
    payload.extend_from_slice(&encoded);
    Ok(payload)
}

/// Merges upper bounds where smaller is stricter.
fn merge_max<T: Ord + Copy>(
    parent: Option<T>,
    child: Option<T>,
    field: &'static str,
) -> Result<Option<T>, ConfigError> {
    match (parent, child) {
        (None, None) => Ok(None),
        (Some(p), None) => Ok(Some(p)),
        (None, Some(c)) => Ok(Some(c)),
        (Some(p), Some(c)) => {
            if c > p {
                Err(ConfigError::PolicyLoosened(field))
            } else {
                Ok(Some(c))
            }
        }
    }
}

/// Merges lower bounds where larger is stricter.
fn merge_min<T: Ord + Copy>(
    parent: Option<T>,
    child: Option<T>,
    field: &'static str,
) -> Result<Option<T>, ConfigError> {
    match (parent, child) {
        (None, None) => Ok(None),
        (Some(p), None) => Ok(Some(p)),
        (None, Some(c)) => Ok(Some(c)),
        (Some(p), Some(c)) => {
            if c < p {
                Err(ConfigError::PolicyLoosened(field))
            } else {
                Ok(Some(c))
            }
        }
    }
}

/// Merges booleans where `true` is stricter.
const fn merge_required_bool(
    parent: Option<bool>,
    child: Option<bool>,
    field: &'static str,
) -> Result<Option<bool>, ConfigError> {
    match (parent, child) {
        (None, None) => Ok(None),
        (Some(p), None) => Ok(Some(p)),
        (None, Some(c)) => Ok(Some(c)),
        (Some(p), Some(c)) => {
            if p && !c {
                Err(ConfigError::PolicyLoosened(field))
            } else {
                Ok(Some(p || c))
            }
        }
    }
}

/// Merges allow-lists where the child must be a subset of the parent.
fn merge_subset<T: Clone + PartialEq>(
    parent: Option<&Vec<T>>,
    child: Option<&Vec<T>>,
    field: &'static str,
) -> Result<Option<Vec<T>>, ConfigError> {
    match (parent, child) {
        (None, None) => Ok(None),
        (Some(p), None) => Ok(Some(p.clone())),
        (None, Some(c)) => Ok(Some(c.clone())),
        (Some(p), Some(c)) => {
            if c.iter().any(|item| !p.contains(item)) {
                Err(ConfigError::PolicyLoosened(field))
            } else {
                Ok(Some(c.clone()))
            }
        }
    }
}

/// Encodes bytes as lowercase hex.
fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let high = usize::from(byte >> 4);
        let low = usize::from(byte & 0x0f);
        if let (Some(h), Some(l)) = (HEX.get(high), HEX.get(low)) {
            out.push(char::from(*h));
            out.push(char::from(*l));
        }
    }
    out
}

/// Decodes hex bytes.
fn hex_decode(value: &str) -> Result<Vec<u8>, ConfigError> {
    let bytes = value.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return Err(ConfigError::Serialization(
            "odd-length signature hex".into(),
        ));
    }
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let text = core::str::from_utf8(pair.as_slice())
                .map_err(|_| ConfigError::Serialization("invalid signature hex".into()))?;
            u8::from_str_radix(text, 16)
                .map_err(|_| ConfigError::Serialization("invalid signature hex digit".into()))
        })
        .collect()
}
