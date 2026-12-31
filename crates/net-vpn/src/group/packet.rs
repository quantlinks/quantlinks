// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Overlay addressing, gateway routes, and strict IPv6 header parsing.

use core::fmt;
use core::net::Ipv6Addr;
use core::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::GroupError;
use super::codec::{Id, sha384};

/// MTU of every group tunnel, the IPv6 minimum.
pub const TUNNEL_MTU: usize = 1280;
/// Length of the fixed IPv6 header.
pub const IPV6_HEADER: usize = 40;
/// Prefix length of a group's overlay network.
pub const OVERLAY_PREFIX: u8 = 64;

/// The /64 unique-local prefix of one network.
#[must_use]
pub fn overlay_prefix(network: Id) -> Ipv6Addr {
    let mut octets = [0; 16];
    octets[0] = 0xfd;
    octets[1..8].copy_from_slice(&network.as_bytes()[..7]);
    Ipv6Addr::from(octets)
}

/// Stable overlay address of `member` inside `network`.
pub fn overlay_address(network: Id, member: Id) -> Result<Ipv6Addr, GroupError> {
    let digest = sha384(&[
        b"quantlinks.vpn.address.v1\0",
        network.as_bytes(),
        member.as_bytes(),
    ])?;
    let mut octets = overlay_prefix(network).octets();
    octets[8..].copy_from_slice(&digest[..8]);
    // Keep clear of the subnet-router anycast address.
    octets[8] |= 0x10;
    Ok(Ipv6Addr::from(octets))
}

/// Whether `address` lies in the unique-local range used for overlays.
#[must_use]
pub fn is_overlay_space(address: Ipv6Addr) -> bool {
    address.octets()[0] == 0xfd
}

/// Whether `address` is global unicast space that an exit may carry.
#[must_use]
pub fn is_global(address: Ipv6Addr) -> bool {
    address.octets()[0] & 0xe0 == 0x20
}

fn mask(len: u8) -> u128 {
    if len == 0 {
        0
    } else {
        u128::MAX << (128 - u32::from(len.min(128)))
    }
}

/// A canonical IPv6 prefix reachable through a gateway.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Route {
    base: u128,
    len: u8,
}

impl Route {
    /// Validates a split-tunnel route. Only global unicast prefixes of at
    /// least /16 and unique-local prefixes of at least /32 are accepted, so a
    /// route can never capture loopback, link-local, multicast, or most of
    /// the address space.
    pub fn new(address: Ipv6Addr, len: u8) -> Result<Self, GroupError> {
        if len > 128 {
            return Err(GroupError::Invalid("route prefix is too long"));
        }
        let bits = u128::from(address);
        if bits & !mask(len) != 0 {
            return Err(GroupError::Invalid("route has host bits set"));
        }
        let unique_local = address.octets()[0] & 0xfe == 0xfc;
        let allowed = (is_global(address) && len >= 16) || (unique_local && len >= 32);
        if !allowed {
            return Err(GroupError::Invalid(
                "route must be a global IPv6 prefix of /16 or longer, or a unique-local prefix of /32 or longer",
            ));
        }
        Ok(Self { base: bits, len })
    }

    /// Whether the route covers `address`.
    #[must_use]
    pub fn contains(&self, address: Ipv6Addr) -> bool {
        u128::from(address) & mask(self.len) == self.base
    }

    /// Whether two routes share any address.
    #[must_use]
    pub fn overlaps(&self, other: &Self) -> bool {
        let common = mask(self.len.min(other.len));
        self.base & common == other.base & common
    }

    /// Prefix length.
    #[must_use]
    pub const fn prefix_len(&self) -> u8 {
        self.len
    }
}

impl fmt::Display for Route {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", Ipv6Addr::from(self.base), self.len)
    }
}

impl FromStr for Route {
    type Err = GroupError;
    fn from_str(text: &str) -> Result<Self, GroupError> {
        let bad = GroupError::Invalid("route must look like 2001:db8::/32");
        if text.len() > 48 {
            return Err(bad);
        }
        let (address, len) = text.split_once('/').ok_or(bad.clone())?;
        if len.is_empty() || len.len() > 3 || !len.bytes().all(|c| c.is_ascii_digit()) {
            return Err(bad);
        }
        let address = address.parse().map_err(|_| bad.clone())?;
        let len = len.parse().map_err(|_| bad)?;
        Self::new(address, len)
    }
}

impl Serialize for Route {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Route {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// Addresses read from a validated IPv6 packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Packet {
    /// Source address.
    pub source: Ipv6Addr,
    /// Destination address.
    pub destination: Ipv6Addr,
    /// First next-header value.
    pub protocol: u8,
}

fn address_at(bytes: &[u8], at: usize) -> Ipv6Addr {
    let mut octets = [0; 16];
    octets.copy_from_slice(&bytes[at..at + 16]);
    Ipv6Addr::from(octets)
}

/// Parses one IPv6 packet. The declared length must match exactly, and
/// routing and mobility headers are refused because they change the
/// effective destination after the address check.
pub fn parse_packet(bytes: &[u8]) -> Result<Packet, GroupError> {
    if bytes.len() < IPV6_HEADER {
        return Err(GroupError::Malformed("packet shorter than an IPv6 header"));
    }
    if bytes.len() > TUNNEL_MTU {
        return Err(GroupError::Malformed("packet exceeds the tunnel MTU"));
    }
    if bytes[0] >> 4 != 6 {
        return Err(GroupError::Malformed("only IPv6 packets are carried"));
    }
    let declared = usize::from(u16::from_be_bytes([bytes[4], bytes[5]]));
    if declared + IPV6_HEADER != bytes.len() {
        return Err(GroupError::Malformed("IPv6 length mismatch"));
    }
    let protocol = bytes[6];
    let mut next = protocol;
    let mut at = IPV6_HEADER;
    for _ in 0..8 {
        match next {
            43 | 135 => return Err(GroupError::Denied("routing headers are not carried")),
            0 | 60 | 44 => {
                if at + 8 > bytes.len() {
                    return Err(GroupError::Malformed("truncated extension header"));
                }
                let following = bytes[at];
                if next == 44 {
                    let offset = u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]) & 0xfff8;
                    if matches!(following, 43 | 135) {
                        return Err(GroupError::Denied("routing headers are not carried"));
                    }
                    if offset != 0 {
                        // Later fragments hide any further extension headers.
                        if matches!(following, 0 | 60 | 44) {
                            return Err(GroupError::Denied("hidden extension headers"));
                        }
                        break;
                    }
                    at += 8;
                } else {
                    at += (usize::from(bytes[at + 1]) + 1) * 8;
                    if at > bytes.len() {
                        return Err(GroupError::Malformed("truncated extension header"));
                    }
                }
                next = following;
            }
            _ => {
                return Ok(Packet {
                    source: address_at(bytes, 8),
                    destination: address_at(bytes, 24),
                    protocol,
                });
            }
        }
        if at == bytes.len() || next == 59 {
            break;
        }
    }
    if matches!(next, 0 | 60 | 44 | 43 | 135) && at < bytes.len() {
        return Err(GroupError::Denied("too many extension headers"));
    }
    if matches!(next, 43 | 135) {
        return Err(GroupError::Denied("routing headers are not carried"));
    }
    Ok(Packet {
        source: address_at(bytes, 8),
        destination: address_at(bytes, 24),
        protocol,
    })
}

/// Builds a UDP/IPv6 packet with a valid checksum.
pub fn udp_packet(
    source: Ipv6Addr,
    destination: Ipv6Addr,
    source_port: u16,
    destination_port: u16,
    payload: &[u8],
) -> Result<Vec<u8>, GroupError> {
    if payload.len() > TUNNEL_MTU - IPV6_HEADER - 8 {
        return Err(GroupError::Invalid("payload exceeds the tunnel MTU"));
    }
    let udp_len = u16::try_from(payload.len() + 8).unwrap_or(0);
    let mut out = Vec::with_capacity(IPV6_HEADER + usize::from(udp_len));
    out.extend_from_slice(&[0x60, 0, 0, 0]);
    out.extend_from_slice(&udp_len.to_be_bytes());
    out.extend_from_slice(&[17, 64]);
    out.extend_from_slice(&source.octets());
    out.extend_from_slice(&destination.octets());
    out.extend_from_slice(&source_port.to_be_bytes());
    out.extend_from_slice(&destination_port.to_be_bytes());
    out.extend_from_slice(&udp_len.to_be_bytes());
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(payload);

    let mut sum: u32 = u32::from(udp_len) + 17;
    for chunk in out[8..].chunks(2) {
        sum += u32::from(u16::from_be_bytes([
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
        ]));
    }
    while sum > 0xffff {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    let mut checksum = !u16::try_from(sum).unwrap_or(0);
    if checksum == 0 {
        checksum = 0xffff;
    }
    out[46..48].copy_from_slice(&checksum.to_be_bytes());
    Ok(out)
}
