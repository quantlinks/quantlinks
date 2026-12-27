// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for TOML config/patch/migration and signed config policy decoders.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_config::{ConfigDocument, ConfigPatch, SignedConfigPolicy, migrate_toml_str};

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    if let Ok(document) = ConfigDocument::from_toml(&text)
        && let Ok(encoded) = document.to_toml()
    {
        drop(ConfigDocument::from_toml(&encoded));
    }
    drop(ConfigPatch::from_toml(&text));
    drop(migrate_toml_str(&text));
    if let Ok(policy) = SignedConfigPolicy::decode(data)
        && let Ok(encoded) = policy.encode()
    {
        drop(SignedConfigPolicy::decode(&encoded));
    }
});
