// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Binds transfers to messages by authenticated endpoint.

use std::collections::BTreeMap;

use super::super::Ctx;
use super::super::util::*;

struct Known {
    local: String,
    wire: String,
    inbound: bool,
    endpoint: String,
}

/// Snapshot of message identities.
pub(super) struct Index {
    by_local: BTreeMap<String, Known>,
    by_wire: BTreeMap<(String, String), String>,
}

impl Index {
    pub(super) fn load(ctx: &Ctx) -> Self {
        let messages = locked(&ctx.daemon.services)
            .messaging_parts()
            .0
            .chat_messages();
        let mut index = Self {
            by_local: BTreeMap::new(),
            by_wire: BTreeMap::new(),
        };
        for message in messages {
            let inbound = message.record.direction == "inbound";
            let wire = message.wire_id().to_owned();
            let endpoint = message.meta.endpoint.to_ascii_lowercase();
            if inbound && !endpoint.is_empty() {
                index
                    .by_wire
                    .insert((endpoint.clone(), wire.clone()), message.record.id.clone());
            }
            index.by_local.insert(
                message.record.id.clone(),
                Known {
                    local: message.record.id,
                    wire,
                    inbound,
                    endpoint,
                },
            );
        }
        index
    }

    /// Local id of the message `peer` sent under `wire`.
    pub(super) fn inbound(&self, wire: &str, peer: &str) -> Option<String> {
        self.by_wire
            .get(&(peer.to_owned(), wire.to_owned()))
            .cloned()
    }

    /// Wire id for a message this node sends to `peer`.
    pub(super) fn outbound(&self, local: &str, peer: &str) -> WfResult<String> {
        let Some(known) = self.by_local.get(local) else {
            return Ok(local.to_owned());
        };
        if known.inbound || (!known.endpoint.is_empty() && known.endpoint != peer) {
            return Err(invalid(format!(
                "message {} was not sent to this peer",
                known.local
            )));
        }
        Ok(known.wire.clone())
    }
}
