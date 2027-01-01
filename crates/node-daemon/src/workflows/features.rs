// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Registry of workflow features.

use std::sync::Arc;

use super::util::*;
use super::{Ctx, Feature};

pub(crate) fn open(ctx: &Ctx) -> WfResult<Vec<Arc<dyn Feature>>> {
    let mut list = Vec::new();
    list.extend(super::lifecycle::open(ctx)?);
    list.extend(super::contacts::open(ctx)?);
    list.extend(super::peers::open(ctx)?);
    list.extend(super::transfers::open(ctx)?);
    list.extend(super::chat::open(ctx)?);
    list.extend(super::vpn::open(ctx)?);
    list.extend(super::media::open(ctx)?);
    list.extend(super::sites::open(ctx)?);
    list.extend(super::browser::open(ctx)?);
    list.extend(super::settings::open(ctx)?);
    list.extend(super::status::open(ctx)?);
    list.extend(super::authz::open(ctx)?);
    list.extend(super::sync::open(ctx)?);
    list.extend(super::controls::open(ctx)?);
    Ok(list)
}
