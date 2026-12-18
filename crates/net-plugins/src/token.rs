//! Manifest-bound, attenuated pq-UCAN tokens for plugin invocation.

use alloc::string::String;
use alloc::vec::Vec;

use net_auth::{
    Capability, Delegation, DidKey, Lease, RevocationState, TimeConfidence, VerifiedChain,
    verify_chain,
};
use net_crypto::SignatureKeyPair;

use crate::error::PluginError;
use crate::manifest::{SignedPluginManifest, resource_covers};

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
        manifest.verify()?;
        if chain.is_empty() {
            return Err(PluginError::TokenInvalid("empty plugin token chain"));
        }
        Ok(Self {
            manifest_digest: manifest.digest()?,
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
        manifest.verify()?;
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
        manifest.verify()?;
        if manifest.digest()? != self.manifest_digest {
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
        if verified.capabilities().is_empty() {
            return Err(PluginError::Unauthorized(
                "plugin token has no capabilities",
            ));
        }
        for capability in verified.capabilities() {
            let Capability::PluginInvoke {
                plugin_id,
                resource,
            } = capability
            else {
                return Err(PluginError::Unauthorized(
                    "plugin token must grant only plugin/invoke",
                ));
            };
            if plugin_id != &manifest.manifest.plugin_id {
                return Err(PluginError::Unauthorized(
                    "plugin token grants another plugin id",
                ));
            }
            if !manifest.manifest.allows_resource(resource) {
                return Err(PluginError::Unauthorized(
                    "plugin token resource exceeds manifest resources",
                ));
            }
        }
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
        if !manifest.manifest.allows_resource(resource) {
            return Err(PluginError::Unauthorized(
                "requested resource is not declared by manifest",
            ));
        }
        let allowed = verified
            .capabilities()
            .iter()
            .any(|capability| match capability {
                Capability::PluginInvoke {
                    plugin_id,
                    resource: granted,
                } => {
                    plugin_id == &manifest.manifest.plugin_id && resource_covers(granted, resource)
                }
                _ => false,
            });
        if allowed {
            Ok(verified)
        } else {
            Err(PluginError::Unauthorized(
                "no plugin/invoke capability covers resource",
            ))
        }
    }

    /// Verifies digest binding and the full chain.
    fn verify_binding(
        &self,
        manifest: &SignedPluginManifest,
        time: &TimeConfidence,
        revocations: &RevocationState,
    ) -> Result<VerifiedChain, PluginError> {
        manifest.verify()?;
        if manifest.digest()? != self.manifest_digest {
            return Err(PluginError::TokenInvalid("token manifest digest mismatch"));
        }
        verify_chain(&self.chain, time, revocations).map_err(PluginError::Auth)
    }
}
