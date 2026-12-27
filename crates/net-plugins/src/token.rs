// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Manifest-bound, attenuated pq-UCAN tokens for plugin invocation.

use alloc::string::String;
use alloc::vec::Vec;

use net_auth::{
    Capability, Delegation, DidKey, Lease, RevocationState, TimeConfidence, VerifiedChain,
    verify_chain,
};
use net_crypto::SignatureKeyPair;

use crate::error::PluginError;
use crate::manifest::{PluginWorld, SignedPluginManifest, VerifiedPluginManifest, resource_covers};

/// Attenuated pq-UCAN chain bound to a specific signed plugin manifest digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundPluginToken {
    /// SHA-384 digest of the signed manifest this token is bound to.
    manifest_digest: [u8; 48],
    /// Delegation chain from root to leaf.
    chain: Vec<Delegation>,
}

impl BoundPluginToken {
    /// Binds an existing delegation chain to a signed manifest.
    ///
    /// # Errors
    ///
    /// Returns manifest verification or empty-chain errors.
    pub fn bind(
        manifest: &SignedPluginManifest,
        chain: Vec<Delegation>,
    ) -> Result<Self, PluginError> {
        let manifest_digest = manifest.verify_with_digest()?;
        if chain.is_empty() {
            return Err(PluginError::TokenInvalid("empty plugin token chain"));
        }
        Ok(Self {
            manifest_digest,
            chain,
        })
    }

    /// Issues a root plugin token and binds it to a manifest.
    ///
    /// # Errors
    ///
    /// Returns manifest, capability, lease, or signing errors.
    pub fn issue(
        issuer_key: &SignatureKeyPair,
        manifest: &SignedPluginManifest,
        audience: DidKey,
        resource: &str,
        lease: Lease,
    ) -> Result<Self, PluginError> {
        let issuer = DidKey::from_verifying_key(issuer_key.public_key().clone());
        let capability = Capability::PluginInvoke {
            plugin_id: manifest.manifest.plugin_id.clone(),
            resource: String::from(resource),
        };
        let token = Delegation::issue(issuer_key, audience, issuer, vec![capability], lease, None)?;
        Self::bind(manifest, vec![token])
    }

    /// Attenuates the leaf token to a narrower resource for a new audience.
    ///
    /// # Errors
    ///
    /// Returns binding, proof-link, attenuation, or signing errors.
    pub fn attenuate(
        &self,
        issuer_key: &SignatureKeyPair,
        manifest: &SignedPluginManifest,
        audience: DidKey,
        resource: &str,
        lease: Lease,
    ) -> Result<Self, PluginError> {
        let digest = manifest.verify_with_digest()?;
        if digest != self.manifest_digest {
            return Err(PluginError::TokenInvalid("token manifest digest mismatch"));
        }
        let leaf = self
            .chain
            .last()
            .ok_or(PluginError::TokenInvalid("empty plugin token chain"))?;
        let child = leaf.attenuate(
            issuer_key,
            audience,
            vec![Capability::PluginInvoke {
                plugin_id: manifest.manifest.plugin_id.clone(),
                resource: String::from(resource),
            }],
            lease,
        )?;
        let mut chain = self.chain.clone();
        chain.push(child);
        Ok(Self {
            manifest_digest: self.manifest_digest,
            chain,
        })
    }

    /// Returns the bound manifest digest.
    #[must_use]
    pub const fn manifest_digest(&self) -> [u8; 48] {
        self.manifest_digest
    }

    /// Returns the delegation chain.
    #[must_use]
    pub fn chain(&self) -> &[Delegation] {
        &self.chain
    }

    /// Verifies the chain and checks that the leaf only grants resources
    /// declared by the manifest.
    ///
    /// # Errors
    ///
    /// Returns digest, chain, revocation, lease, or capability errors.
    pub fn authorize_start(
        &self,
        manifest: &SignedPluginManifest,
        time: &TimeConfidence,
        revocations: &RevocationState,
    ) -> Result<VerifiedChain, PluginError> {
        let verified = self.verify_binding(manifest, time, revocations)?;
        check_start_capabilities(
            &verified,
            &manifest.manifest.plugin_id,
            &manifest.manifest.resources,
        )?;
        Ok(verified)
    }

    /// Verifies the chain and authorizes a specific plugin resource invocation.
    ///
    /// # Errors
    ///
    /// Returns digest, chain, or capability errors.
    pub fn authorize_resource(
        &self,
        manifest: &SignedPluginManifest,
        time: &TimeConfidence,
        revocations: &RevocationState,
        resource: &str,
    ) -> Result<VerifiedChain, PluginError> {
        let verified = self.verify_binding(manifest, time, revocations)?;
        check_resource_capability(
            &verified,
            &manifest.manifest.plugin_id,
            &manifest.manifest.resources,
            resource,
        )?;
        Ok(verified)
    }

    /// Verifies the chain against an already verified manifest wrapper.
    ///
    /// # Errors
    ///
    /// Returns digest, chain, revocation, or lease errors.
    pub(crate) fn verify_against_verified(
        &self,
        manifest: &VerifiedPluginManifest,
        time: &TimeConfidence,
        revocations: &RevocationState,
    ) -> Result<VerifiedChain, PluginError> {
        if manifest.digest() != self.manifest_digest {
            return Err(PluginError::TokenInvalid("token manifest digest mismatch"));
        }
        verify_chain(&self.chain, time, revocations).map_err(PluginError::Auth)
    }

    /// Verifies digest binding and the full chain.
    fn verify_binding(
        &self,
        manifest: &SignedPluginManifest,
        time: &TimeConfidence,
        revocations: &RevocationState,
    ) -> Result<VerifiedChain, PluginError> {
        let digest = manifest.verify_with_digest()?;
        if digest != self.manifest_digest {
            return Err(PluginError::TokenInvalid("token manifest digest mismatch"));
        }
        verify_chain(&self.chain, time, revocations).map_err(PluginError::Auth)
    }
}

/// Checks all leaf plugin/invoke capabilities at plugin start authorization.
fn check_start_capabilities(
    verified: &VerifiedChain,
    plugin_id: &str,
    resources: &[String],
) -> Result<(), PluginError> {
    if verified.capabilities().is_empty() {
        return Err(PluginError::Unauthorized(
            "plugin token has no capabilities",
        ));
    }
    for capability in verified.capabilities() {
        let Capability::PluginInvoke {
            plugin_id: granted_plugin,
            resource,
        } = capability
        else {
            return Err(PluginError::Unauthorized(
                "plugin token must grant only plugin/invoke",
            ));
        };
        if granted_plugin != plugin_id {
            return Err(PluginError::Unauthorized(
                "plugin token grants another plugin id",
            ));
        }
        if !manifest_resources_cover(resources, resource) {
            return Err(PluginError::Unauthorized(
                "plugin token resource exceeds manifest resources",
            ));
        }
    }
    Ok(())
}

/// Checks that token and manifest capabilities cover one requested resource.
fn check_resource_capability(
    verified: &VerifiedChain,
    plugin_id: &str,
    resources: &[String],
    resource: &str,
) -> Result<(), PluginError> {
    if !manifest_resources_cover(resources, resource) {
        return Err(PluginError::Unauthorized(
            "requested resource is not declared by manifest",
        ));
    }
    let allowed = verified
        .capabilities()
        .iter()
        .any(|capability| match capability {
            Capability::PluginInvoke {
                plugin_id: granted_plugin,
                resource: granted,
            } => granted_plugin == plugin_id && resource_covers(granted, resource),
            _ => false,
        });
    if allowed {
        Ok(())
    } else {
        Err(PluginError::Unauthorized(
            "no plugin/invoke capability covers resource",
        ))
    }
}

/// Returns whether any manifest resource pattern covers `resource`.
fn manifest_resources_cover(resources: &[String], resource: &str) -> bool {
    resources
        .iter()
        .any(|pattern| resource_covers(pattern, resource))
}

/// Verified manifest and token authorization cached at the trust boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VerifiedPluginAuthorization {
    /// Cached manifest digest bound to the token chain.
    manifest_digest: [u8; 48],
    /// Plugin identifier from the manifest.
    plugin_id: String,
    /// Manifest-declared resource patterns.
    resources: Vec<String>,
    /// Manifest-typed WIT world.
    world: PluginWorld,
    /// Verified token chain with cached token IDs, capabilities, and leases.
    verified_chain: VerifiedChain,
}

impl VerifiedPluginAuthorization {
    /// Verifies a signed manifest and token once, caching authorization state.
    ///
    /// # Errors
    ///
    /// Returns manifest, token binding, chain, capability, lease, or revocation errors.
    pub(crate) fn verify_signed(
        manifest: &SignedPluginManifest,
        token: &BoundPluginToken,
        time: &TimeConfidence,
        revocations: &RevocationState,
    ) -> Result<Self, PluginError> {
        let digest = manifest.verify_with_digest()?;
        if token.manifest_digest() != digest {
            return Err(PluginError::TokenInvalid("token manifest digest mismatch"));
        }
        let verified = verify_chain(token.chain(), time, revocations).map_err(PluginError::Auth)?;
        Self::from_parts(
            digest,
            manifest.manifest.plugin_id.clone(),
            manifest.manifest.resources.clone(),
            manifest.manifest.world,
            verified,
        )
    }

    /// Builds authorization cache state from a verified manifest and token.
    ///
    /// # Errors
    ///
    /// Returns digest, chain, capability, lease, or revocation errors.
    pub(crate) fn verify_verified_manifest(
        manifest: &VerifiedPluginManifest,
        token: &BoundPluginToken,
        time: &TimeConfidence,
        revocations: &RevocationState,
    ) -> Result<Self, PluginError> {
        let verified = token.verify_against_verified(manifest, time, revocations)?;
        Self::from_parts(
            manifest.digest(),
            manifest.manifest().plugin_id.clone(),
            manifest.manifest().resources.clone(),
            manifest.world(),
            verified,
        )
    }

    /// Validates start capabilities and builds cached authorization.
    fn from_parts(
        manifest_digest: [u8; 48],
        plugin_id: String,
        resources: Vec<String>,
        world: PluginWorld,
        verified_chain: VerifiedChain,
    ) -> Result<Self, PluginError> {
        check_start_capabilities(&verified_chain, &plugin_id, &resources)?;
        Ok(Self {
            manifest_digest,
            plugin_id,
            resources,
            world,
            verified_chain,
        })
    }

    /// Rechecks lease time confidence and revocation state without signatures.
    ///
    /// # Errors
    ///
    /// Returns lease, time-confidence, or revocation errors.
    pub(crate) fn recheck(
        &self,
        time: &TimeConfidence,
        revocations: &RevocationState,
    ) -> Result<(), PluginError> {
        self.verified_chain
            .recheck_context(time, revocations)
            .map_err(PluginError::Auth)
    }

    /// Authorizes a host resource using cached capabilities and manifest policy.
    ///
    /// # Errors
    ///
    /// Returns capability or resource authorization errors.
    pub(crate) fn authorize_resource(&self, resource: &str) -> Result<(), PluginError> {
        check_resource_capability(
            &self.verified_chain,
            &self.plugin_id,
            &self.resources,
            resource,
        )
    }

    /// Returns the cached manifest digest.
    #[must_use]
    #[allow(
        dead_code,
        reason = "cached manifest digest is retained for trust-boundary introspection"
    )]
    pub(crate) const fn manifest_digest(&self) -> [u8; 48] {
        self.manifest_digest
    }

    /// Returns the manifest-typed WIT world.
    #[must_use]
    pub(crate) const fn world(&self) -> PluginWorld {
        self.world
    }
}
