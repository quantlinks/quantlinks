// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic fuzz smoke corpus for TOML config, patch, and policy decoders.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    reason = "fuzz smoke test feeds pseudo-random bytes to untrusted config decoders"
)]

use net_config::{ConfigDocument, ConfigPatch, SignedConfigPolicy, migrate_toml_str};

#[test]
fn config_decoders_never_panic_on_smoke_corpus() {
    let mut state = 0x636f_6e66_6967_6675_u64;
    for _ in 0..1_500_u32 {
        state ^= state.wrapping_shl(13);
        state ^= state.wrapping_shr(7);
        state ^= state.wrapping_shl(17);
        let len = usize::try_from(state & 0x1ff).unwrap();
        let mut bytes = Vec::with_capacity(len);
        let mut next = state;
        for _ in 0..len {
            next = next.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            bytes.push(u8::try_from((next >> 32) & 0xff).unwrap());
        }
        let text = String::from_utf8_lossy(&bytes);
        drop(ConfigDocument::from_toml(&text));
        drop(ConfigPatch::from_toml(&text));
        drop(migrate_toml_str(&text));
        drop(SignedConfigPolicy::decode(&bytes));
        let mut mutated = bytes.clone();
        if let Some(first) = mutated.first_mut() {
            *first ^= 0xff;
        }
        drop(ConfigDocument::from_toml(&String::from_utf8_lossy(
            &mutated,
        )));
    }
}
