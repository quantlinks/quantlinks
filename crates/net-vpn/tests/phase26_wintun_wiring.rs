// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Source-wiring regression test for the Windows-only Wintun module.
//!
//! Cross-compiling `net-vpn` for Windows from macOS/Linux requires the Windows
//! C SDK for `aws-lc-sys`, so the Windows cfg branch cannot always be compiled
//! in local pre-commit. This host-independent test still fails immediately if
//! the feature-gated module declaration is dropped from `lib.rs`.

#[test]
fn wintun_feature_module_is_declared_in_lib_rs() {
    let lib = include_str!("../src/lib.rs");
    assert!(
        lib.contains("#[cfg(all(windows, feature = \"wintun-embed\"))]\npub mod wintun;"),
        "net-vpn/src/lib.rs must declare the feature-gated wintun module"
    );
    assert!(
        lib.contains("pub use wintun::wintun_driver_version;"),
        "net-vpn/src/lib.rs must re-export the Wintun diagnostics helper"
    );
    let platform = include_str!("../src/platform.rs");
    assert!(
        platform.contains("crate::wintun::open"),
        "platform.rs must wire Windows TUN open to the Wintun module"
    );
}
