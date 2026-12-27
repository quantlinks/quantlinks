// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Capability scopes and attenuation rules.

use core::net::IpAddr;

use crate::codec::{Reader, put_bytes, put_str, put_u64};
use crate::did::DidKey;
use crate::error::AuthError;

/// Root hash length for blob capabilities (SHA-384).
pub const BLOB_ROOT_HASH_LEN: usize = 48;

/// A capability granted by a delegation token.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Capability {
    /// Send messages to a room.
    MsgSend {
        /// Room name.
        room: String,
    },
    /// Moderate a room.
    MsgModerate {
        /// Room name.
        room: String,
    },
    /// Send media bursts in a room.
    MediaSend {
        /// Room name.
        room: String,
    },
    /// Receive media bursts from a room.
    MediaReceive {
        /// Room name.
        room: String,
    },
    /// Forward traffic for a VPN prefix.
    VpnForward {
        /// Canonical CIDR prefix.
        prefix: String,
    },
    /// Read a byte range of a content-addressed blob.
    BlobRead {
        /// SHA-384 root hash of the blob.
        root_hash: [u8; BLOB_ROOT_HASH_LEN],
        /// Inclusive start offset.
        offset: u64,
        /// Optional length; `None` means to the end of the blob.
        length: Option<u64>,
    },
    /// Write under a site path prefix.
    SiteWrite {
        /// Site identity DID.
        site: DidKey,
        /// Path prefix beginning with `/`.
        path_prefix: String,
    },
    /// Invoke a plugin resource.
    PluginInvoke {
        /// Plugin manifest identifier.
        plugin_id: String,
        /// Resource identifier or wildcard suffix.
        resource: String,
    },
    /// Hold a session-scoped administrative capability.
    AdminSession {
        /// Administrative scope; `*` suffix wildcards are allowed.
        scope: String,
    },
}

impl Capability {
    /// Returns a short human-readable ability name.
    #[must_use]
    pub const fn ability_name(&self) -> &'static str {
        match self {
            Self::MsgSend { .. } => "msg/send",
            Self::MsgModerate { .. } => "msg/moderate",
            Self::MediaSend { .. } => "media/send",
            Self::MediaReceive { .. } => "media/receive",
            Self::VpnForward { .. } => "vpn/forward",
            Self::BlobRead { .. } => "blob/read",
            Self::SiteWrite { .. } => "site/write",
            Self::PluginInvoke { .. } => "plugin/invoke",
            Self::AdminSession { .. } => "admin/session",
        }
    }

    /// Validates a capability's fields.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidByteRange`] or [`AuthError::InvalidEncoding`]
    /// for malformed fields.
    pub fn validate(&self) -> Result<(), AuthError> {
        match self {
            Self::MsgSend { room }
            | Self::MsgModerate { room }
            | Self::MediaSend { room }
            | Self::MediaReceive { room } => {
                if room.is_empty() {
                    return Err(AuthError::InvalidEncoding("empty room name"));
                }
            }
            Self::VpnForward { prefix } => {
                parse_cidr(prefix).map_err(|_| AuthError::InvalidEncoding("invalid VPN prefix"))?;
            }
            Self::BlobRead {
                root_hash,
                offset,
                length,
            } => {
                if root_hash.len() != BLOB_ROOT_HASH_LEN {
                    return Err(AuthError::InvalidByteRange);
                }
                if let Some(len) = length
                    && (*len == 0 || offset.checked_add(*len).is_none())
                {
                    return Err(AuthError::InvalidByteRange);
                }
            }
            Self::SiteWrite { path_prefix, .. } => {
                if !site_path_is_canonical(path_prefix) {
                    return Err(AuthError::InvalidEncoding(
                        "site path must be a canonical absolute prefix",
                    ));
                }
            }
            Self::PluginInvoke {
                plugin_id,
                resource,
            } => {
                if plugin_id.is_empty() || resource.is_empty() {
                    return Err(AuthError::InvalidEncoding("empty plugin capability"));
                }
            }
            Self::AdminSession { scope } => {
                if scope.is_empty() {
                    return Err(AuthError::InvalidEncoding("empty admin scope"));
                }
            }
        }
        Ok(())
    }

    /// Checks whether `self` is an attenuation of `parent` (no expansion).
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::CapabilityExpansion`] when `self` broadens the
    /// ability, resource, or range of `parent`.
    pub fn check_attenuates(&self, parent: &Self) -> Result<(), AuthError> {
        let ok = match (self, parent) {
            (Self::MsgSend { room: child }, Self::MsgSend { room: parent_room })
            | (Self::MsgModerate { room: child }, Self::MsgModerate { room: parent_room })
            | (Self::MediaSend { room: child }, Self::MediaSend { room: parent_room })
            | (Self::MediaReceive { room: child }, Self::MediaReceive { room: parent_room }) => {
                child == parent_room
            }
            (
                Self::VpnForward { prefix: child },
                Self::VpnForward {
                    prefix: parent_prefix,
                },
            ) => cidr_covers(parent_prefix, child)?,
            (
                Self::BlobRead {
                    root_hash: child_hash,
                    offset: child_offset,
                    length: child_len,
                },
                Self::BlobRead {
                    root_hash: parent_hash,
                    offset: parent_offset,
                    length: parent_len,
                },
            ) => blob_range_attenuates(
                child_hash,
                *child_offset,
                *child_len,
                parent_hash,
                *parent_offset,
                *parent_len,
            ),
            (
                Self::SiteWrite {
                    site: child_site,
                    path_prefix: child_path,
                },
                Self::SiteWrite {
                    site: parent_site,
                    path_prefix: parent_path,
                },
            ) => child_site == parent_site && path_covers(parent_path, child_path),
            (
                Self::PluginInvoke {
                    plugin_id: child_plugin,
                    resource: child_resource,
                },
                Self::PluginInvoke {
                    plugin_id: parent_plugin,
                    resource: parent_resource,
                },
            ) => child_plugin == parent_plugin && wildcard_covers(parent_resource, child_resource),
            (
                Self::AdminSession { scope: child },
                Self::AdminSession {
                    scope: parent_scope,
                },
            ) => wildcard_covers(parent_scope, child),
            _ => {
                return Err(AuthError::CapabilityExpansion(
                    "ability differs from parent grant",
                ));
            }
        };
        if ok {
            Ok(())
        } else {
            Err(AuthError::CapabilityExpansion(
                "resource or range exceeds parent grant",
            ))
        }
    }

    /// Encodes this capability into canonical binary form.
    ///
    /// # Errors
    ///
    /// Returns an encoding error if a field is malformed or too long.
    pub fn encode(&self, out: &mut Vec<u8>) -> Result<(), AuthError> {
        self.validate()?;
        match self {
            Self::MsgSend { room } => {
                out.push(1);
                put_str(out, room)?;
            }
            Self::MsgModerate { room } => {
                out.push(2);
                put_str(out, room)?;
            }
            Self::MediaSend { room } => {
                out.push(3);
                put_str(out, room)?;
            }
            Self::MediaReceive { room } => {
                out.push(4);
                put_str(out, room)?;
            }
            Self::VpnForward { prefix } => {
                out.push(5);
                put_str(out, prefix)?;
            }
            Self::BlobRead {
                root_hash,
                offset,
                length,
            } => {
                out.push(6);
                put_bytes(out, root_hash)?;
                put_u64(out, *offset);
                match length {
                    Some(len) => {
                        out.push(1);
                        put_u64(out, *len);
                    }
                    None => out.push(0),
                }
            }
            Self::SiteWrite { site, path_prefix } => {
                out.push(7);
                put_str(out, &site.to_did_string())?;
                put_str(out, path_prefix)?;
            }
            Self::PluginInvoke {
                plugin_id,
                resource,
            } => {
                out.push(8);
                put_str(out, plugin_id)?;
                put_str(out, resource)?;
            }
            Self::AdminSession { scope } => {
                out.push(9);
                put_str(out, scope)?;
            }
        }
        Ok(())
    }

    /// Decodes a capability from canonical binary form.
    ///
    /// # Errors
    ///
    /// Returns an error for unknown tags, malformed fields, or invalid ranges.
    pub fn decode(reader: &mut Reader<'_>) -> Result<Self, AuthError> {
        let capability = match reader.u8()? {
            1 => Self::MsgSend {
                room: reader.string()?,
            },
            2 => Self::MsgModerate {
                room: reader.string()?,
            },
            3 => Self::MediaSend {
                room: reader.string()?,
            },
            4 => Self::MediaReceive {
                room: reader.string()?,
            },
            5 => Self::VpnForward {
                prefix: reader.string()?,
            },
            6 => {
                let hash_bytes = reader.bytes()?;
                let root_hash: [u8; BLOB_ROOT_HASH_LEN] = hash_bytes
                    .try_into()
                    .map_err(|_| AuthError::InvalidByteRange)?;
                let offset = reader.u64()?;
                let length = match reader.u8()? {
                    0 => None,
                    1 => Some(reader.u64()?),
                    _ => return Err(AuthError::InvalidEncoding("invalid optional length flag")),
                };
                Self::BlobRead {
                    root_hash,
                    offset,
                    length,
                }
            }
            7 => {
                let site = DidKey::parse(&reader.string()?)?;
                let path_prefix = reader.string()?;
                Self::SiteWrite { site, path_prefix }
            }
            8 => {
                let plugin_id = reader.string()?;
                let resource = reader.string()?;
                Self::PluginInvoke {
                    plugin_id,
                    resource,
                }
            }
            9 => Self::AdminSession {
                scope: reader.string()?,
            },
            _ => return Err(AuthError::InvalidEncoding("unknown capability tag")),
        };
        capability.validate()?;
        Ok(capability)
    }
}

/// Encodes a capability list with a `u16` length prefix.
///
/// # Errors
///
/// Returns an encoding error for invalid capabilities or too many entries.
pub fn encode_capabilities(
    out: &mut Vec<u8>,
    capabilities: &[Capability],
) -> Result<(), AuthError> {
    if capabilities.is_empty() {
        return Err(AuthError::EmptyCapabilities);
    }
    let count = u16::try_from(capabilities.len())
        .map_err(|_| AuthError::InvalidEncoding("too many capabilities"))?;
    out.extend_from_slice(&count.to_be_bytes());
    for capability in capabilities {
        capability.encode(out)?;
    }
    Ok(())
}

/// Decodes a capability list.
///
/// # Errors
///
/// Returns an error for empty/oversized lists or malformed entries.
pub fn decode_capabilities(reader: &mut Reader<'_>) -> Result<Vec<Capability>, AuthError> {
    let count = usize::from(reader.u16()?);
    if count == 0 {
        return Err(AuthError::EmptyCapabilities);
    }
    let mut capabilities = Vec::with_capacity(count);
    for _ in 0..count {
        capabilities.push(Capability::decode(reader)?);
    }
    Ok(capabilities)
}

/// Verifies every child capability is attenuated by some parent capability.
///
/// # Errors
///
/// Returns [`AuthError::CapabilityExpansion`] or [`AuthError::MissingCapability`].
pub fn verify_attenuation(parent: &[Capability], child: &[Capability]) -> Result<(), AuthError> {
    if child.is_empty() {
        return Err(AuthError::EmptyCapabilities);
    }
    for child_cap in child {
        let mut covered = false;
        let mut last_error = AuthError::MissingCapability;
        for parent_cap in parent {
            match child_cap.check_attenuates(parent_cap) {
                Ok(()) => {
                    covered = true;
                    break;
                }
                Err(error) => last_error = error,
            }
        }
        if !covered {
            return Err(last_error);
        }
    }
    Ok(())
}

/// Returns whether a child blob byte range is contained by a parent range
/// under the same root hash.
pub(crate) fn blob_range_attenuates(
    child_hash: &[u8; BLOB_ROOT_HASH_LEN],
    child_offset: u64,
    child_len: Option<u64>,
    parent_hash: &[u8; BLOB_ROOT_HASH_LEN],
    parent_offset: u64,
    parent_len: Option<u64>,
) -> bool {
    let child_end = range_end(child_offset, child_len);
    let parent_end = range_end(parent_offset, parent_len);
    child_hash == parent_hash && child_offset >= parent_offset && child_end <= parent_end
}

/// Computes the exclusive end of a blob byte range.
fn range_end(offset: u64, length: Option<u64>) -> u64 {
    length.map_or(u64::MAX, |len| offset.saturating_add(len))
}

/// Returns whether a site path prefix is absolute and free of `.`, `..`, and
/// empty segments other than a trailing slash.
fn site_path_is_canonical(path: &str) -> bool {
    if path == "/" {
        return true;
    }
    if !path.starts_with('/') {
        return false;
    }
    let trimmed = path.strip_suffix('/').unwrap_or(path);
    if trimmed.is_empty() {
        return false;
    }
    trimmed
        .split('/')
        .skip(1)
        .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

/// Checks whether a site path prefix covers a child path prefix.
fn path_covers(parent: &str, child: &str) -> bool {
    if !site_path_is_canonical(parent) || !site_path_is_canonical(child) {
        return false;
    }
    if parent == "/" || parent == child {
        return true;
    }
    if let Some(rest) = child.strip_prefix(parent) {
        if parent.ends_with('/') {
            return true;
        }
        return rest.starts_with('/');
    }
    false
}

/// Checks wildcard scope coverage where `*` is a trailing wildcard.
fn wildcard_covers(parent: &str, child: &str) -> bool {
    if parent == "*" || parent == child {
        return true;
    }
    if let Some(prefix) = parent.strip_suffix('*') {
        return child.starts_with(prefix);
    }
    false
}

/// Parsed IP network prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cidr {
    /// Network address mapped to `u128` (`IPv4` in low 32 bits).
    network: u128,
    /// Prefix length in the 128-bit space for `IPv6`, or 32-bit space for `IPv4`.
    bits: u8,
    /// Whether this is `IPv4`.
    v4: bool,
}

/// Parses an `IPv4` or `IPv6` CIDR prefix string.
fn parse_cidr(prefix: &str) -> Result<Cidr, AuthError> {
    let (addr_str, len_str) = prefix
        .split_once('/')
        .ok_or(AuthError::InvalidEncoding("missing prefix length"))?;
    let addr: IpAddr = addr_str
        .parse()
        .map_err(|_| AuthError::InvalidEncoding("invalid address"))?;
    let len: u8 = len_str
        .parse()
        .map_err(|_| AuthError::InvalidEncoding("invalid prefix length"))?;
    match addr {
        IpAddr::V4(v4) => {
            if len > 32 {
                return Err(AuthError::InvalidEncoding("invalid IPv4 prefix length"));
            }
            let mask = if len == 0 {
                0
            } else {
                u128::from(u32::MAX)
                    .checked_shl(32_u32.saturating_sub(u32::from(len)))
                    .unwrap_or(0)
            };
            Ok(Cidr {
                network: u128::from(u32::from(v4)) & mask,
                bits: len,
                v4: true,
            })
        }
        IpAddr::V6(v6) => {
            if len > 128 {
                return Err(AuthError::InvalidEncoding("invalid IPv6 prefix length"));
            }
            let mask = if len == 0 {
                0
            } else {
                u128::MAX
                    .checked_shl(128_u32.saturating_sub(u32::from(len)))
                    .unwrap_or(0)
            };
            Ok(Cidr {
                network: u128::from(v6) & mask,
                bits: len,
                v4: false,
            })
        }
    }
}

/// Checks whether `parent` CIDR contains `child` CIDR.
fn cidr_covers(parent: &str, child: &str) -> Result<bool, AuthError> {
    let parent_cidr = parse_cidr(parent)?;
    let child_cidr = parse_cidr(child)?;
    if parent_cidr.v4 != child_cidr.v4 || parent_cidr.bits > child_cidr.bits {
        return Ok(false);
    }
    let mask = if parent_cidr.bits == 0 {
        0
    } else if parent_cidr.v4 {
        u128::from(u32::MAX)
            .checked_shl(32_u32.saturating_sub(u32::from(parent_cidr.bits)))
            .unwrap_or(0)
    } else {
        u128::MAX
            .checked_shl(128_u32.saturating_sub(u32::from(parent_cidr.bits)))
            .unwrap_or(0)
    };
    Ok(parent_cidr.network & mask == child_cidr.network & mask)
}
