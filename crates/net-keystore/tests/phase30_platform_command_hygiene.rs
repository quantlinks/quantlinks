// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 30 keystore subprocess-boundary checks: invalid names fail before
//! process spawn and platform CLI source keeps secrets on stdin/path channels.
#![allow(
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "regression test asserts platform command/secret hygiene invariants"
)]

use net_keystore::{KeystoreError, OsKeystoreBackend, PlatformOsStore};

#[test]
fn platform_store_rejects_invalid_names_before_spawning() {
    let mut store = PlatformOsStore::new("quantlinks-hygiene").unwrap();
    for bad in ["", "bad name", "bad/'name", "bad;name"] {
        assert!(matches!(
            store.store_secret(bad, b"secret"),
            Err(KeystoreError::InvalidConfig(_))
        ));
        assert!(matches!(
            store.load_secret(bad),
            Err(KeystoreError::InvalidConfig(_))
        ));
        assert!(matches!(
            store.delete_secret(bad),
            Err(KeystoreError::InvalidConfig(_))
        ));
    }
}

#[test]
fn platform_cli_implementation_never_passes_raw_secret_in_arguments() {
    let source = include_str!("../src/backend.rs");
    assert!(source.contains("hex_encode(secret)"));
    assert!(source.contains("Stdio::piped()") || source.contains("QUANTLINKS_DPAPI_PATH"));
    for forbidden in [
        ".arg(secret)",
        ".args([\"-w\", secret",
        ".arg(&encoded)",
        ".args([\"store\", secret",
    ] {
        assert!(
            !source.contains(forbidden),
            "platform keystore must not pass secrets through argv: {forbidden}"
        );
    }
    assert!(
        source.contains("QUANTLINKS_DPAPI_PATH"),
        "Windows DPAPI path must be passed through environment, not argv"
    );
    #[cfg(target_os = "macos")]
    {
        assert!(
            source.contains("macos_has_controlling_tty"),
            "macOS Keychain store must detect interactive terminals before invoking security"
        );
        assert!(
            source.contains("/dev/tty"),
            "macOS Keychain store must avoid the security /dev/tty prompt"
        );
        assert!(
            !source.contains("let _removed = platform_delete(service, key_id)"),
            "macOS Keychain interactive fallback must not delete an existing secret"
        );
    }
}
