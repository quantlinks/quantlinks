// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Key zeroization, memory locking, and dump-exclusion setup helpers.

use crate::error::KeystoreError;

/// Memory protection setup plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryProtectionPlan {
    /// Lock process pages with `mlockall` on Unix.
    pub lock_memory: bool,
    /// Disable core dumps via `RLIMIT_CORE=0` on Unix.
    pub exclude_dumps: bool,
}

impl Default for MemoryProtectionPlan {
    fn default() -> Self {
        Self {
            lock_memory: true,
            exclude_dumps: true,
        }
    }
}

/// Result of applying memory protection helpers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtectionReport {
    /// Whether process memory was locked.
    pub memory_locked: bool,
    /// Whether core dumps were excluded.
    pub dumps_excluded: bool,
    /// Platform status note.
    pub platform_note: &'static str,
}

/// Returns whether dump exclusion is implemented on this platform.
#[must_use]
pub const fn dump_exclusion_supported() -> bool {
    cfg!(unix)
}

/// Returns whether memory locking is implemented on this platform.
#[must_use]
pub const fn memory_locking_supported() -> bool {
    cfg!(unix)
}

/// Applies the requested memory protection plan best-effort.
///
/// On Unix this uses `mlockall(MCL_CURRENT | MCL_FUTURE)` and
/// `setrlimit(RLIMIT_CORE, 0)`. On Windows the safe helper reports unsupported
/// so the daemon can apply DPAPI/WER process setup at the privileged boundary.
///
/// # Errors
///
/// Returns [`KeystoreError::MemoryProtection`] if a Unix syscall fails.
#[allow(
    clippy::missing_const_for_fn,
    reason = "Unix implementation calls non-const nix syscalls; Windows branch is const-compatible"
)]
pub fn apply_memory_protection(
    plan: MemoryProtectionPlan,
) -> Result<ProtectionReport, KeystoreError> {
    #[cfg(unix)]
    {
        use nix::sys::mman::{MlockAllFlags, mlockall};
        use nix::sys::resource::{Resource, setrlimit};
        if plan.lock_memory {
            mlockall(MlockAllFlags::MCL_CURRENT | MlockAllFlags::MCL_FUTURE)
                .map_err(|_| KeystoreError::MemoryProtection("mlockall failed"))?;
        }
        if plan.exclude_dumps {
            setrlimit(Resource::RLIMIT_CORE, 0, 0)
                .map_err(|_| KeystoreError::MemoryProtection("setrlimit RLIMIT_CORE failed"))?;
        }
        Ok(ProtectionReport {
            memory_locked: plan.lock_memory,
            dumps_excluded: plan.exclude_dumps,
            platform_note: "unix mlockall + RLIMIT_CORE=0",
        })
    }
    #[cfg(not(unix))]
    {
        let requested = plan;
        Ok(ProtectionReport {
            memory_locked: false,
            dumps_excluded: false,
            platform_note: if requested.lock_memory || requested.exclude_dumps {
                "unsupported on this platform; daemon boundary must configure WER/dump policy"
            } else {
                "no protection requested"
            },
        })
    }
}

/// Unlocks process memory pages previously locked with `mlockall`.
///
/// # Errors
///
/// Returns [`KeystoreError::MemoryProtection`] on Unix failure.
#[allow(
    clippy::missing_const_for_fn,
    reason = "Unix implementation calls non-const nix syscalls; Windows branch is const-compatible"
)]
pub fn unlock_process_memory() -> Result<(), KeystoreError> {
    #[cfg(unix)]
    {
        nix::sys::mman::munlockall()
            .map_err(|_| KeystoreError::MemoryProtection("munlockall failed"))?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        Err(KeystoreError::MemoryProtection(
            "memory locking unsupported on this platform",
        ))
    }
}
