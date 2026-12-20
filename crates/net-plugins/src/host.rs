//! Host resource implementations for `p2p:service/chat`, `p2p:service/blobs`,
//! and opaque resource handle authorization.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "resource ids and queue lengths are bounded by opaque table and channel quotas"
)]

use alloc::collections::{BTreeMap, VecDeque};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use net_auth::{RevocationState, TimeConfidence};
use net_blobs::Hash;
use wasmtime::component::Resource;

use crate::error::PluginError;
use crate::manifest::SignedPluginManifest;
use crate::runtime::PluginStoreState;
use crate::sandbox::{HostResource, OpaqueResourceHandle};
use crate::token::BoundPluginToken;
use crate::wit::blobs::p2p::service::blobs_api::{BlobHandle, Host as BlobsHost, HostBlobHandle};
use crate::wit::chat::p2p::service::chat_api::{Channel, Host as ChatHost, HostChannel};

/// Maximum queued messages per opaque chat channel resource.
pub const MAX_HOST_CHANNEL_QUEUE: usize = 64;
/// Maximum chat message bytes accepted by host channels.
pub const MAX_HOST_CHAT_MESSAGE_BYTES: usize = 4_096;

/// Manifest/token/time/revocation authority checked on every host resource call.
#[derive(Debug, Clone)]
pub(crate) struct HostAuthorization {
    /// Signed plugin manifest.
    manifest: SignedPluginManifest,
    /// Attenuated manifest-bound token.
    token: BoundPluginToken,
    /// Time confidence at instantiation.
    time: TimeConfidence,
    /// Revocation state snapshot at instantiation.
    revocations: RevocationState,
    /// Known verified blob sizes for opaque blob handles.
    blob_sizes: BTreeMap<Hash, u64>,
}

impl HostAuthorization {
    /// Creates host call authorization from manifest/token context.
    #[must_use]
    pub(crate) const fn new(
        manifest: SignedPluginManifest,
        token: BoundPluginToken,
        time: TimeConfidence,
        revocations: RevocationState,
    ) -> Self {
        Self {
            manifest,
            token,
            time,
            revocations,
            blob_sizes: BTreeMap::new(),
        }
    }

    /// Refreshes the time and revocation context before a guest call.
    ///
    /// # Errors
    ///
    /// Returns token, lease, or revocation errors when the current context is
    /// no longer valid for this plugin instance.
    pub(crate) fn refresh(
        &mut self,
        time: &TimeConfidence,
        revocations: &RevocationState,
    ) -> Result<(), PluginError> {
        self.manifest.verify()?;
        let _verified = self
            .token
            .authorize_start(&self.manifest, time, revocations)?;
        self.time = *time;
        self.revocations = revocations.clone();
        Ok(())
    }

    /// Authorizes a specific host resource access with the attenuated token.
    pub(crate) fn authorize(&self, resource: &str) -> Result<(), PluginError> {
        let _verified = self.token.authorize_resource(
            &self.manifest,
            &self.time,
            &self.revocations,
            resource,
        )?;
        Ok(())
    }

    /// Registers a known blob size for resource handles.
    pub(crate) fn register_blob_size(&mut self, root_hash: Hash, size: u64) {
        let _previous = self.blob_sizes.insert(root_hash, size);
    }

    /// Returns a known blob size, if registered.
    pub(crate) fn blob_size(&self, root_hash: &Hash) -> Option<u64> {
        self.blob_sizes.get(root_hash).copied()
    }
}

/// Bounded per-channel host chat queues keyed by opaque resource rep.
#[derive(Debug, Clone, Default)]
pub(crate) struct HostChatState {
    /// Queues keyed by opaque resource representation.
    queues: BTreeMap<u32, VecDeque<String>>,
    /// Next backing host resource identifier.
    next_resource_id: u64,
}

impl HostChatState {
    /// Creates empty chat host state.
    #[must_use]
    pub(crate) const fn new() -> Self {
        Self {
            queues: BTreeMap::new(),
            next_resource_id: 0,
        }
    }

    /// Allocates a new host-side channel identifier.
    pub(crate) const fn allocate_id(&mut self) -> u64 {
        let id = self.next_resource_id;
        self.next_resource_id = self.next_resource_id.saturating_add(1);
        id
    }
}

/// Drops an opaque resource by representation using the typed host table.
fn remove_resource(table: &mut PluginStoreState, rep: u32) -> Result<HostResource, PluginError> {
    table.resources.remove(OpaqueResourceHandle::from_rep(rep))
}

/// Converts a component resource reference into an opaque handle.
fn handle_from_resource<T: 'static>(resource: &Resource<T>) -> OpaqueResourceHandle {
    OpaqueResourceHandle::from_rep(resource.rep())
}

impl ChatHost for PluginStoreState {
    fn open_channel(&mut self, room: String) -> Result<Resource<Channel>, String> {
        let resource = format!("chat/{room}");
        self.authorization
            .authorize(&resource)
            .map_err(|error| error.to_string())?;
        if room.is_empty() || room.len() > 128 || room.chars().any(char::is_control) {
            return Err(String::from("invalid chat room"));
        }
        let handle = self
            .resources
            .insert_chat_channel(&room)
            .map_err(|error| error.to_string())?;
        let _queue = self.chat.queues.insert(handle.rep(), VecDeque::new());
        Ok(Resource::new_own(handle.rep()))
    }
}

impl HostChannel for PluginStoreState {
    fn send(&mut self, self_: Resource<Channel>, message: String) -> Result<String, String> {
        let handle = handle_from_resource(&self_);
        match self.resources.get(handle) {
            Ok(HostResource::ChatChannel { room }) => {
                let resource = format!("chat/{room}");
                self.authorization
                    .authorize(&resource)
                    .map_err(|error| error.to_string())?;
                let queue = self.chat.queues.entry(handle.rep()).or_default();
                if message.is_empty() || message.len() > MAX_HOST_CHAT_MESSAGE_BYTES {
                    return Err(String::from("chat message size invalid"));
                }
                if queue.len() >= MAX_HOST_CHANNEL_QUEUE {
                    return Err(String::from("chat channel backpressure queue full"));
                }
                queue.push_back(message);
                let id = self.chat.allocate_id();
                Ok(format!("{room}:{id}"))
            }
            _ => Err(String::from("opaque handle is not a chat channel")),
        }
    }

    fn recv(&mut self, self_: Resource<Channel>) -> Option<String> {
        let handle = handle_from_resource(&self_);
        let Ok(HostResource::ChatChannel { room }) = self.resources.get(handle) else {
            return None;
        };
        self.authorization.authorize(&format!("chat/{room}")).ok()?;
        self.chat
            .queues
            .get_mut(&handle.rep())
            .and_then(VecDeque::pop_front)
    }

    fn drop(&mut self, rep: Resource<Channel>) -> wasmtime::Result<()> {
        let handle = handle_from_resource(&rep);
        let resource = remove_resource(self, handle.rep())
            .map_err(|error| wasmtime::Error::msg(error.to_string()))?;
        match resource {
            HostResource::ChatChannel { .. } => {
                let _removed = self.chat.queues.remove(&handle.rep());
                Ok(())
            }
            _ => Err(wasmtime::Error::msg("opaque handle type mismatch")),
        }
    }
}

impl BlobsHost for PluginStoreState {
    fn open_blob(
        &mut self,
        root_hash: Vec<u8>,
        offset: u64,
        length: Option<u64>,
    ) -> Result<Resource<BlobHandle>, String> {
        let hash: Hash = root_hash
            .as_slice()
            .try_into()
            .map_err(|_| String::from("blob root hash must be 48 bytes"))?;
        let resource = format!("blob/{}", hex_bytes(&hash));
        self.authorization
            .authorize(&resource)
            .map_err(|error| error.to_string())?;
        let size = self
            .authorization
            .blob_size(&hash)
            .ok_or_else(|| String::from("blob size is unknown"))?;
        if let Some(requested) = length {
            let end = offset
                .checked_add(requested)
                .ok_or_else(|| String::from("blob range overflow"))?;
            if end > size {
                return Err(String::from("blob range exceeds blob size"));
            }
        } else if offset > size {
            return Err(String::from("blob offset exceeds blob size"));
        }
        let handle = self
            .resources
            .insert_blob(hash, size, offset, length)
            .map_err(|error| error.to_string())?;
        Ok(Resource::new_own(handle.rep()))
    }
}

impl HostBlobHandle for PluginStoreState {
    fn root_hash(&mut self, self_: Resource<BlobHandle>) -> Vec<u8> {
        let handle = handle_from_resource(&self_);
        match self.resources.get(handle) {
            Ok(HostResource::Blob { root_hash, .. }) => {
                if self
                    .authorization
                    .authorize(&format!("blob/{}", hex_bytes(&root_hash)))
                    .is_err()
                {
                    return Vec::new();
                }
                root_hash.to_vec()
            }
            _ => Vec::new(),
        }
    }

    fn size(&mut self, self_: Resource<BlobHandle>) -> u64 {
        let handle = handle_from_resource(&self_);
        match self.resources.get(handle) {
            Ok(HostResource::Blob {
                root_hash, size, ..
            }) => {
                if self
                    .authorization
                    .authorize(&format!("blob/{}", hex_bytes(&root_hash)))
                    .is_err()
                {
                    return 0;
                }
                size
            }
            _ => 0,
        }
    }

    fn drop(&mut self, rep: Resource<BlobHandle>) -> wasmtime::Result<()> {
        let handle = handle_from_resource(&rep);
        let resource = remove_resource(self, handle.rep())
            .map_err(|error| wasmtime::Error::msg(error.to_string()))?;
        match resource {
            HostResource::Blob { .. } => Ok(()),
            _ => Err(wasmtime::Error::msg("opaque handle type mismatch")),
        }
    }
}

/// Encodes a hash as lowercase hex for resource authorization strings.
fn hex_bytes(hash: &Hash) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(hash.len().saturating_mul(2));
    for byte in hash {
        let high = usize::from(byte >> 4);
        let low = usize::from(byte & 0x0f);
        if let (Some(h), Some(l)) = (HEX.get(high), HEX.get(low)) {
            out.push(char::from(*h));
            out.push(char::from(*l));
        }
    }
    out
}
