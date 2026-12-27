// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Platform UDP driver selection.

#[cfg(all(unix, not(target_os = "linux")))]
mod bsd;
#[cfg(not(any(unix, windows)))]
mod fallback;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(all(unix, not(target_os = "linux")))]
pub use bsd::PlatformDriver;
#[cfg(not(any(unix, windows)))]
pub use fallback::PlatformDriver;
#[cfg(target_os = "linux")]
pub use linux::PlatformDriver;
#[cfg(windows)]
pub use windows::PlatformDriver;
