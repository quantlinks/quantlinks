// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! One read-only view of owner-controlled access. Signing stays outside the
//! daemon in `accessctl`.

use net_access::overview;
use serde_json::{Value, json};

use super::super::util::*;
use super::super::{Ctx, Reply, unknown};
use super::Shared;

fn failed(error: net_access::AccessError) -> crate::error::DaemonError {
    unavailable(format!("access state is unavailable: {error}"))
}

pub(crate) fn call(shared: &Shared, ctx: &Ctx, op: &str) -> WfResult<Reply> {
    match op {
        "get" | "status" => view(shared, ctx).map(Reply::from),
        _ => Err(unknown(op)),
    }
}

pub(crate) fn snapshot(shared: &Shared) -> Value {
    let access = shared.access();
    json!({
        "ready": access.is_some(),
        "owner": access.map(|a| a.owner().identifier()),
    })
}

fn view(shared: &Shared, ctx: &Ctx) -> WfResult<Value> {
    let state_dir = ctx
        .daemon
        .state_dir
        .as_ref()
        .map(|dir| dir.display().to_string());
    let Some(access) = shared.access() else {
        let owner = shared.owner_key(ctx)?;
        return Ok(json!({
            "state_dir": state_dir,
            "ready": false,
            "configured": owner.is_some(),
            "owner": owner.map(|o| o.identifier()),
            "service": null,
            "revocation_epoch": 0,
            "tls_fingerprint": null,
            "listen": null,
            "endpoint": null,
            "pending": [],
            "grants": [],
            "invitations": [],
            "services": [],
            "operations": [],
            "directories": [],
            "presence": null,
            "settings": null,
            "delivery": null,
        }));
    };
    // Access records use real Unix time regardless of the daemon clock.
    let now = net_access::channel::unix_now();
    let (service, epoch, snapshot, settings, delivery, directories, operations, services) = access
        .with_service(|service| {
            let mut services = Vec::new();
            for (mailbox, public_key) in service.service_public_keys() {
                services.push(net_access::ServicePublic {
                    mailbox,
                    key_id: public_key.key_id()?,
                    public_key,
                });
            }
            let operations = service
                .pending_operations(now)
                .iter()
                .map(net_access::presence::PendingOperation::review)
                .collect::<Result<Vec<_>, _>>()?;
            Ok((
                service.server_key(),
                service.revocation_epoch(),
                service.public_snapshot()?,
                service.settings(),
                service.delivery_report(),
                service.directory_report(),
                operations,
                services,
            ))
        })
        .map_err(failed)?;
    let pending = access.pending_pairings(now).map_err(failed)?;
    let invitations = access.list_invitations(now).map_err(failed)?;
    let listen = access.remote_listen_addr().map_err(failed)?;
    Ok(json!({
        "state_dir": state_dir,
        "ready": true,
        "configured": true,
        "owner": access.owner().identifier(),
        "service": service.identifier(),
        "revocation_epoch": epoch,
        "tls_fingerprint": hex(&access.tls_fingerprint()),
        "listen": listen.map(|addr| addr.to_string()),
        "endpoint": delivery.endpoint,
        "pending": overview::pending(&pending),
        "grants": overview::grants(&snapshot, now).map_err(failed)?,
        "invitations": overview::invitations(&invitations),
        "services": to_value(&services)?,
        "operations": to_value(&operations)?,
        "directories": to_value(&directories)?,
        "presence": to_value(&settings.presence)?,
        "settings": to_value(&settings)?,
        "delivery": to_value(&delivery)?,
    }))
}
