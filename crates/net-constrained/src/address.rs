// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! E0 constrained addressing: 8-byte global handle, 4-byte DAG node id,
//! 2-byte service id, off-air handle bindings, and rotation at ceremony/E1+.

use alloc::vec::Vec;

use net_crypto::hash::sha384;
use net_crypto::{Signature, SignatureKeyPair, VerifyingKey, sign, verify};

use crate::error::ConstrainedError;
use crate::wire::{WireReader, put_bytes, put_u8, put_u64};

/// Global short handle length in bytes.
pub const SHORT_HANDLE_LEN: usize = 8;
/// DAG-local node identifier length in bytes.
pub const NODE_ID_LEN: usize = 4;
/// Service identifier length in bytes.
pub const SERVICE_ID_LEN: usize = 2;
/// Domain separator for handle rotation signatures.
const HANDLE_ROTATION_DOMAIN: &[u8] = b"quantlinks.e0.handle-rotation.v1";

/// Globally unique 8-byte handle derived from the long identity root key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Handle([u8; SHORT_HANDLE_LEN]);

impl Handle {
    /// Creates a handle from raw bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; SHORT_HANDLE_LEN]) -> Self {
        Self(bytes)
    }

    /// Derives the short handle from an identity root verifying key.
    ///
    /// # Errors
    ///
    /// Returns [`ConstrainedError::Crypto`] if hashing fails.
    pub fn from_root_key(root_key: &VerifyingKey) -> Result<Self, ConstrainedError> {
        let digest = sha384(root_key.as_bytes())
            .map_err(|_| ConstrainedError::Crypto("short handle hash failed"))?;
        let bytes: [u8; SHORT_HANDLE_LEN] = digest
            .get(..SHORT_HANDLE_LEN)
            .ok_or(ConstrainedError::Crypto("short handle digest too short"))?
            .try_into()
            .map_err(|_| ConstrainedError::Crypto("short handle digest length mismatch"))?;
        Ok(Self(bytes))
    }

    /// Borrows the raw handle bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; SHORT_HANDLE_LEN] {
        &self.0
    }
}

/// 4-byte node identifier unique within a DODAG.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DagNodeId([u8; NODE_ID_LEN]);

impl DagNodeId {
    /// Creates a DAG node id from raw bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; NODE_ID_LEN]) -> Self {
        Self(bytes)
    }

    /// Creates a numeric DAG node id.
    #[must_use]
    pub const fn from_u32(value: u32) -> Self {
        Self(value.to_be_bytes())
    }

    /// Borrows the raw bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; NODE_ID_LEN] {
        &self.0
    }
}

/// 2-byte service identifier selecting the workload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ServiceId(u16);

impl ServiceId {
    /// Creates a service id.
    #[must_use]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    /// Returns the raw service id.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }
}

/// E0 parcel address; the long identity never appears on air.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParcelAddress {
    /// Global 8-byte handle.
    pub handle: Handle,
    /// DAG-local 4-byte node id.
    pub node_id: DagNodeId,
    /// 2-byte service id.
    pub service_id: ServiceId,
}

impl ParcelAddress {
    /// Creates an E0 parcel address.
    #[must_use]
    pub const fn new(handle: Handle, node_id: DagNodeId, service_id: ServiceId) -> Self {
        Self {
            handle,
            node_id,
            service_id,
        }
    }

    /// Returns the fixed encoded address length (14 bytes).
    #[must_use]
    pub const fn encoded_len() -> usize {
        SHORT_HANDLE_LEN + NODE_ID_LEN + SERVICE_ID_LEN
    }

    /// Encodes the address into its fixed 14-byte form.
    #[must_use]
    pub fn encode(&self) -> [u8; 14] {
        let mut out = [0_u8; 14];
        let mut offset = 0_usize;
        for chunk in [
            self.handle.as_bytes().as_slice(),
            self.node_id.as_bytes().as_slice(),
            &self.service_id.get().to_be_bytes(),
        ] {
            let end = offset.saturating_add(chunk.len());
            if let Some(slot) = out.get_mut(offset..end) {
                slot.copy_from_slice(chunk);
            }
            offset = end;
        }
        out
    }

    /// Decodes the fixed 14-byte address form.
    ///
    /// # Errors
    ///
    /// Returns [`ConstrainedError::InvalidEncoding`] for a wrong-length input.
    pub fn decode(bytes: &[u8]) -> Result<Self, ConstrainedError> {
        if bytes.len() != Self::encoded_len() {
            return Err(ConstrainedError::InvalidEncoding(
                "parcel address must be 14 bytes",
            ));
        }
        let mut reader = WireReader::new(bytes);
        let handle: [u8; SHORT_HANDLE_LEN] = reader
            .take(SHORT_HANDLE_LEN)?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated handle"))?;
        let node: [u8; NODE_ID_LEN] = reader
            .take(NODE_ID_LEN)?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated node id"))?;
        let service = ServiceId::new(reader.u16()?);
        reader.finish()?;
        Ok(Self {
            handle: Handle::from_bytes(handle),
            node_id: DagNodeId::from_bytes(node),
            service_id: service,
        })
    }
}

/// Signed binding from a short handle to a root verifying key at a version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandleBinding {
    /// Bound short handle.
    pub handle: Handle,
    /// Long identity root verifying key (off-air only).
    pub root_key: VerifyingKey,
    /// Monotonic binding version.
    pub version: u64,
}

impl HandleBinding {
    /// Creates and verifies a binding for an identity key.
    ///
    /// # Errors
    ///
    /// Returns an address derivation or key-length error.
    pub fn new(root_key: VerifyingKey, version: u64) -> Result<Self, ConstrainedError> {
        let handle = Handle::from_root_key(&root_key)?;
        Ok(Self {
            handle,
            root_key,
            version,
        })
    }

    /// Verifies that the handle is derived from the long root key.
    ///
    /// # Errors
    ///
    /// Returns [`ConstrainedError::AuthenticationFailed`] on mismatch.
    pub fn verify(&self) -> Result<(), ConstrainedError> {
        let expected = Handle::from_root_key(&self.root_key)?;
        if expected == self.handle {
            Ok(())
        } else {
            Err(ConstrainedError::AuthenticationFailed)
        }
    }

    /// Encodes the binding (off-air ceremony/E1+ only).
    ///
    /// # Errors
    ///
    /// Returns encoding errors if key bytes exceed bounds.
    pub fn encode(&self) -> Result<Vec<u8>, ConstrainedError> {
        let mut out = Vec::new();
        out.extend_from_slice(self.handle.as_bytes());
        put_bytes(&mut out, self.root_key.as_bytes())?;
        put_u64(&mut out, self.version);
        Ok(out)
    }

    /// Decodes and verifies a binding.
    ///
    /// # Errors
    ///
    /// Returns encoding or authentication errors.
    pub fn decode(bytes: &[u8]) -> Result<Self, ConstrainedError> {
        let mut reader = WireReader::new(bytes);
        let handle: [u8; SHORT_HANDLE_LEN] = reader
            .take(SHORT_HANDLE_LEN)?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated handle"))?;
        let key_bytes = reader.bytes()?;
        let root_key = VerifyingKey::from_bytes(&key_bytes)
            .map_err(|_| ConstrainedError::InvalidEncoding("invalid root key bytes"))?;
        let version = reader.u64()?;
        reader.finish()?;
        let binding = Self {
            handle: Handle::from_bytes(handle),
            root_key,
            version,
        };
        binding.verify()?;
        Ok(binding)
    }
}

/// Signed handle rotation from an old root key to a new binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandleRotation {
    /// Previous root key.
    pub old_root_key: VerifyingKey,
    /// New binding being rotated to.
    pub new_binding: HandleBinding,
    /// Old-root signature over the rotation payload.
    pub signature: Signature,
}

/// Builds the rotation signature payload binding old and new roots.
fn rotation_payload(old_root_key: &VerifyingKey, new_binding: &HandleBinding) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(HANDLE_ROTATION_DOMAIN);
    payload.extend_from_slice(old_root_key.as_bytes());
    payload.extend_from_slice(new_binding.handle.as_bytes());
    payload.extend_from_slice(new_binding.root_key.as_bytes());
    payload.extend_from_slice(&new_binding.version.to_be_bytes());
    payload
}

impl HandleRotation {
    /// Creates a signed rotation at a ceremony or over E1+.
    ///
    /// # Errors
    ///
    /// Returns key, signing, or version errors.
    pub fn create(
        old_identity: &SignatureKeyPair,
        new_root_key: VerifyingKey,
        version: u64,
    ) -> Result<Self, ConstrainedError> {
        if version == 0 {
            return Err(ConstrainedError::InvalidConfig(
                "rotation version must be non-zero",
            ));
        }
        let new_binding = HandleBinding::new(new_root_key, version)?;
        let payload = rotation_payload(old_identity.public_key(), &new_binding);
        let signature = sign(old_identity.secret_key(), &payload)
            .map_err(|_| ConstrainedError::Crypto("rotation signing failed"))?;
        Ok(Self {
            old_root_key: old_identity.public_key().clone(),
            new_binding,
            signature,
        })
    }

    /// Verifies the rotation signature and new binding derivation.
    ///
    /// # Errors
    ///
    /// Returns authentication or encoding errors.
    pub fn verify(&self) -> Result<(), ConstrainedError> {
        self.new_binding.verify()?;
        let payload = rotation_payload(&self.old_root_key, &self.new_binding);
        verify(&self.old_root_key, &payload, &self.signature)
            .map_err(|_| ConstrainedError::AuthenticationFailed)
    }

    /// Encodes the rotation for ceremony/E1+ import/export.
    ///
    /// # Errors
    ///
    /// Returns encoding errors for oversized fields.
    pub fn encode(&self) -> Result<Vec<u8>, ConstrainedError> {
        let mut out = Vec::new();
        out.extend_from_slice(HANDLE_ROTATION_DOMAIN);
        put_bytes(&mut out, self.old_root_key.as_bytes())?;
        put_bytes(&mut out, &self.new_binding.encode()?)?;
        put_bytes(&mut out, self.signature.as_bytes())?;
        put_u8(&mut out, 0);
        Ok(out)
    }

    /// Decodes and verifies a rotation.
    ///
    /// # Errors
    ///
    /// Returns encoding or authentication errors.
    pub fn decode(bytes: &[u8]) -> Result<Self, ConstrainedError> {
        let mut reader = WireReader::new(bytes);
        let domain = reader.take(HANDLE_ROTATION_DOMAIN.len())?;
        if domain != HANDLE_ROTATION_DOMAIN {
            return Err(ConstrainedError::InvalidEncoding("invalid rotation domain"));
        }
        let old_key_bytes = reader.bytes()?;
        let old_root_key = VerifyingKey::from_bytes(&old_key_bytes)
            .map_err(|_| ConstrainedError::InvalidEncoding("invalid old root key"))?;
        let binding_bytes = reader.bytes()?;
        let new_binding = HandleBinding::decode(&binding_bytes)?;
        let signature_bytes = reader.bytes()?;
        let signature = Signature::from_bytes(&signature_bytes)
            .map_err(|_| ConstrainedError::InvalidEncoding("invalid rotation signature"))?;
        let reserved = reader.u8()?;
        if reserved != 0 {
            return Err(ConstrainedError::InvalidEncoding(
                "non-zero rotation reserved byte",
            ));
        }
        reader.finish()?;
        let rotation = Self {
            old_root_key,
            new_binding,
            signature,
        };
        rotation.verify()?;
        Ok(rotation)
    }
}
