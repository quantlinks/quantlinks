// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! VPN overlay prefixes, self-certifying `0200::/7` addresses, `DN42`-style
//! segment allocations, and prefix containment helpers.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::large_enum_variant,
    reason = "prefix masking and address derivation operate on fixed-width 32/128-bit integers"
)]

use alloc::string::String;
use core::fmt;
use core::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use net_crypto::VerifyingKey;
use net_crypto::hash::sha384;

use crate::error::VpnError;

/// IPv4 `DN42`-style aggregate base `172.20.0.0/14`.
pub const DN42_V4_BASE: Ipv4Addr = Ipv4Addr::new(172, 20, 0, 0);
/// IPv4 `DN42`-style aggregate prefix length.
pub const DN42_V4_AGGREGATE_LEN: u8 = 14;
/// IPv4 `DN42`-style subnet prefix length.
pub const DN42_V4_SUBNET_LEN: u8 = 27;
/// IPv6 `DN42`-style aggregate base `fd00::/8`.
pub const DN42_V6_BASE: Ipv6Addr = Ipv6Addr::new(0xfd00, 0, 0, 0, 0, 0, 0, 0);
/// IPv6 `DN42`-style aggregate prefix length.
pub const DN42_V6_AGGREGATE_LEN: u8 = 8;
/// IPv6 `DN42`-style minimum subnet prefix length.
pub const DN42_V6_SUBNET_MIN_LEN: u8 = 48;
/// IPv6 `DN42`-style maximum subnet prefix length.
pub const DN42_V6_SUBNET_MAX_LEN: u8 = 64;
/// Self-certifying IPv6 overlay first-byte prefix (`0200::/7`).
pub const SELF_CERTIFYING_V6_PREFIX_BYTE: u8 = 0x02;
/// Self-certifying IPv6 overlay prefix length.
pub const SELF_CERTIFYING_V6_PREFIX_LEN: u8 = 7;

/// Validated IPv4/IPv6 CIDR prefix.
#[allow(
    variant_size_differences,
    reason = "IPv6 networks require 128 bits; prefixes are compact stack values"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VpnPrefix {
    /// IPv4 prefix.
    V4 {
        /// Network address.
        network: u32,
        /// Prefix length 0..=32.
        prefix_len: u8,
    },
    /// IPv6 prefix.
    V6 {
        /// Network address.
        network: u128,
        /// Prefix length 0..=128.
        prefix_len: u8,
    },
}

impl VpnPrefix {
    /// Creates a canonical IPv4 prefix.
    ///
    /// # Errors
    ///
    /// Returns [`VpnError::InvalidConfig`] for a prefix length > 32.
    pub fn new_v4(address: Ipv4Addr, prefix_len: u8) -> Result<Self, VpnError> {
        if prefix_len > 32 {
            return Err(VpnError::InvalidConfig("IPv4 prefix length exceeds 32"));
        }
        let mask = v4_mask(prefix_len);
        Ok(Self::V4 {
            network: u32::from(address) & mask,
            prefix_len,
        })
    }

    /// Creates a canonical IPv6 prefix.
    ///
    /// # Errors
    ///
    /// Returns [`VpnError::InvalidConfig`] for a prefix length > 128.
    pub fn new_v6(address: Ipv6Addr, prefix_len: u8) -> Result<Self, VpnError> {
        if prefix_len > 128 {
            return Err(VpnError::InvalidConfig("IPv6 prefix length exceeds 128"));
        }
        let mask = v6_mask(prefix_len);
        Ok(Self::V6 {
            network: u128::from(address) & mask,
            prefix_len,
        })
    }

    /// Parses a CIDR prefix string strictly.
    ///
    /// # Errors
    ///
    /// Returns [`VpnError::InvalidEncoding`] for malformed CIDR text.
    pub fn parse(text: &str) -> Result<Self, VpnError> {
        let (addr_text, len_text) = text
            .split_once('/')
            .ok_or(VpnError::InvalidEncoding("missing CIDR prefix length"))?;
        let addr: IpAddr = addr_text
            .parse()
            .map_err(|_| VpnError::InvalidEncoding("invalid CIDR address"))?;
        let prefix_len: u8 = len_text
            .parse()
            .map_err(|_| VpnError::InvalidEncoding("invalid CIDR prefix length"))?;
        match addr {
            IpAddr::V4(v4) => Self::new_v4(v4, prefix_len),
            IpAddr::V6(v6) => Self::new_v6(v6, prefix_len),
        }
    }

    /// Returns the prefix length.
    #[must_use]
    pub const fn prefix_len(self) -> u8 {
        match self {
            Self::V4 { prefix_len, .. } | Self::V6 { prefix_len, .. } => prefix_len,
        }
    }

    /// Returns whether this is the IPv4/IPv6 default route (0/0).
    #[must_use]
    pub const fn is_default_route(self) -> bool {
        self.prefix_len() == 0
    }

    /// Returns whether an IP address is contained in the prefix.
    #[must_use]
    pub fn contains_ip(self, ip: IpAddr) -> bool {
        match (self, ip) {
            (
                Self::V4 {
                    network,
                    prefix_len,
                },
                IpAddr::V4(v4),
            ) => u32::from(v4) & v4_mask(prefix_len) == network,
            (
                Self::V6 {
                    network,
                    prefix_len,
                },
                IpAddr::V6(v6),
            ) => u128::from(v6) & v6_mask(prefix_len) == network,
            _ => false,
        }
    }

    /// Returns whether this prefix covers `child`.
    #[must_use]
    pub fn covers(self, child: Self) -> bool {
        match (self, child) {
            (
                Self::V4 {
                    network: parent,
                    prefix_len: parent_len,
                },
                Self::V4 {
                    network: child_net,
                    prefix_len: child_len,
                },
            ) => {
                parent_len <= child_len
                    && (parent & v4_mask(parent_len)) == (child_net & v4_mask(parent_len))
            }
            (
                Self::V6 {
                    network: parent,
                    prefix_len: parent_len,
                },
                Self::V6 {
                    network: child_net,
                    prefix_len: child_len,
                },
            ) => {
                parent_len <= child_len
                    && (parent & v6_mask(parent_len)) == (child_net & v6_mask(parent_len))
            }
            _ => false,
        }
    }

    /// Returns whether this prefix lies in the self-certifying `0200::/7` overlay.
    #[must_use]
    pub const fn is_self_certifying_overlay(self) -> bool {
        match self {
            Self::V6 {
                network,
                prefix_len,
            } => {
                prefix_len >= SELF_CERTIFYING_V6_PREFIX_LEN
                    && (network >> 121) == 0x01
                    && (network.to_be_bytes()[0] & 0xfe) == SELF_CERTIFYING_V6_PREFIX_BYTE
            }
            Self::V4 { .. } => false,
        }
    }

    /// Returns whether this is a `DN42`-style IPv4 `/27` segment in `172.20.0.0/14`.
    #[must_use]
    pub fn is_dn42_v4_segment(self) -> bool {
        let aggregate = Self::new_v4(DN42_V4_BASE, DN42_V4_AGGREGATE_LEN);
        match (aggregate, self) {
            (
                Ok(Self::V4 {
                    network: base,
                    prefix_len: base_len,
                }),
                Self::V4 { prefix_len, .. },
            ) => prefix_len == DN42_V4_SUBNET_LEN && aggregate_covers_v4(base, base_len, self),
            _ => false,
        }
    }

    /// Returns whether this is a `DN42`-style IPv6 `/48–/64` segment in `fd00::/8`.
    #[must_use]
    pub fn is_dn42_v6_segment(self) -> bool {
        let aggregate = Self::new_v6(DN42_V6_BASE, DN42_V6_AGGREGATE_LEN);
        match (aggregate, self) {
            (
                Ok(Self::V6 {
                    network: base,
                    prefix_len: base_len,
                }),
                Self::V6 { prefix_len, .. },
            ) => {
                (DN42_V6_SUBNET_MIN_LEN..=DN42_V6_SUBNET_MAX_LEN).contains(&prefix_len)
                    && aggregate_covers_v6(base, base_len, self)
            }
            _ => false,
        }
    }

    /// Returns whether a group VPN may install this overlay prefix.
    #[must_use]
    pub fn is_group_overlay(self) -> bool {
        self.is_self_certifying_overlay() || self.is_dn42_v4_segment() || self.is_dn42_v6_segment()
    }
}

/// Returns whether a v4 aggregate covers a prefix.
fn aggregate_covers_v4(base: u32, base_len: u8, prefix: VpnPrefix) -> bool {
    match prefix {
        VpnPrefix::V4 {
            network,
            prefix_len,
        } => base_len <= prefix_len && (base & v4_mask(base_len)) == (network & v4_mask(base_len)),
        VpnPrefix::V6 { .. } => false,
    }
}

/// Returns whether a v6 aggregate covers a prefix.
fn aggregate_covers_v6(base: u128, base_len: u8, prefix: VpnPrefix) -> bool {
    match prefix {
        VpnPrefix::V6 {
            network,
            prefix_len,
        } => base_len <= prefix_len && (base & v6_mask(base_len)) == (network & v6_mask(base_len)),
        VpnPrefix::V4 { .. } => false,
    }
}

impl fmt::Display for VpnPrefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::V4 {
                network,
                prefix_len,
            } => {
                write!(f, "{}/{}", Ipv4Addr::from(*network), prefix_len)
            }
            Self::V6 {
                network,
                prefix_len,
            } => {
                write!(f, "{}/{}", Ipv6Addr::from(*network), prefix_len)
            }
        }
    }
}

/// Returns the IPv4 network mask for a prefix length.
fn v4_mask(prefix_len: u8) -> u32 {
    if prefix_len == 0 {
        0
    } else if prefix_len >= 32 {
        u32::MAX
    } else {
        let shift = 32 - prefix_len;
        u32::MAX.checked_shl(u32::from(shift)).unwrap_or_default()
    }
}

/// Returns the IPv6 network mask for a prefix length.
fn v6_mask(prefix_len: u8) -> u128 {
    if prefix_len == 0 {
        0
    } else if prefix_len >= 128 {
        u128::MAX
    } else {
        let shift = 128 - prefix_len;
        u128::MAX.checked_shl(u32::from(shift)).unwrap_or_default()
    }
}

/// Derives a self-certifying `0200::/7` IPv6 address from an identity public key.
///
/// # Errors
///
/// Returns a crypto/encoding error if hashing fails.
pub fn self_certifying_v6(public_key: &VerifyingKey) -> Result<Ipv6Addr, VpnError> {
    let digest = sha384(public_key.as_bytes())
        .map_err(|_| VpnError::InvalidEncoding("self-certifying address hash failed"))?;
    let mut bytes = [0_u8; 16];
    let prefix = digest.get(..16).ok_or(VpnError::InvalidEncoding(
        "self-certifying digest too short",
    ))?;
    bytes.copy_from_slice(prefix);
    // `0200::/7` fixes the top seven bits to 0000001; preserve one hash bit.
    bytes[0] = (bytes[0] & 0x01) | SELF_CERTIFYING_V6_PREFIX_BYTE;
    Ok(Ipv6Addr::from(bytes))
}

/// Returns a canonical string for a self-certifying prefix for tests/diagnostics.
#[must_use]
pub fn self_certifying_overlay_string() -> String {
    String::from("0200::/7")
}
