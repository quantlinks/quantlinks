// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! File-backed configuration loading for system policy, user, and session layers.
//!
//! Files are read with explicit size bounds, strict TOML/JSON decoding, and
//! verified signatures for system policy layers. Missing optional files are
//! distinct from malformed existing files; callers can use [`load_layered_config`]
//! to resolve the four architecture layers deterministically.

use alloc::format;
use alloc::string::String;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::error::ConfigError;
use crate::patch::ConfigPatch;
use crate::policy::{MAX_CONFIG_POLICY_BYTES, SignedConfigPolicy, VerifiedConfigPolicy};
use crate::resolver::{ConfigResolver, EffectiveConfig};
use crate::schema::{ConfigDocument, MAX_CONFIG_BYTES};

/// Optional file paths for each configuration layer.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConfigLayerPaths {
    /// Signed JSON system policy file (for example `/etc/netd/policy.json`).
    pub system_policy: Option<PathBuf>,
    /// Per-user TOML patch.
    pub user_config: Option<PathBuf>,
    /// Ephemeral session-override TOML patch.
    pub session_override: Option<PathBuf>,
}

impl ConfigLayerPaths {
    /// Creates layer paths from explicit paths.
    #[must_use]
    pub const fn new(
        system_policy: Option<PathBuf>,
        user_config: Option<PathBuf>,
        session_override: Option<PathBuf>,
    ) -> Self {
        Self {
            system_policy,
            user_config,
            session_override,
        }
    }

    /// Builds conventional file paths under a state/config directory.
    #[must_use]
    pub fn under(root: &Path) -> Self {
        Self {
            system_policy: Some(root.join("policy.json")),
            user_config: Some(root.join("config.toml")),
            session_override: Some(root.join("session-override.toml")),
        }
    }
}

/// Reads a bounded UTF-8 file, returning `Ok(None)` when it does not exist.
fn read_optional(
    path: &Path,
    max_bytes: usize,
    label: &'static str,
) -> Result<Option<String>, ConfigError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(ConfigError::Io(format!(
                "cannot read {label} {}: {error}",
                path.display()
            )));
        }
    };
    if bytes.len() > max_bytes {
        return Err(ConfigError::InvalidConfig(match label {
            "config" => "configuration exceeds size limit",
            "config patch" => "configuration patch exceeds size limit",
            "config policy" => "configuration policy exceeds size limit",
            _ => "configuration file exceeds size limit",
        }));
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| ConfigError::Io(format!("{label} {} is not valid UTF-8", path.display())))
}

/// Loads an optional complete TOML configuration document.
///
/// # Errors
///
/// Returns I/O, TOML, unknown-key, migration, or validation errors.
pub fn load_config_document_file(path: &Path) -> Result<Option<ConfigDocument>, ConfigError> {
    let Some(text) = read_optional(path, MAX_CONFIG_BYTES, "config")? else {
        return Ok(None);
    };
    ConfigDocument::from_toml(&text).map(Some)
}

/// Loads an optional TOML configuration patch.
///
/// # Errors
///
/// Returns I/O, TOML, unknown-key, or validation errors.
pub fn load_config_patch_file(path: &Path) -> Result<Option<ConfigPatch>, ConfigError> {
    let Some(text) = read_optional(path, MAX_CONFIG_BYTES, "config patch")? else {
        return Ok(None);
    };
    ConfigPatch::from_toml(&text).map(Some)
}

/// Loads and verifies an optional signed JSON configuration policy file.
///
/// # Errors
///
/// Returns I/O, size, parse, or signature errors.
pub fn load_signed_policy_file(path: &Path) -> Result<Option<SignedConfigPolicy>, ConfigError> {
    load_verified_policy_file(path).map(|policy| policy.map(VerifiedConfigPolicy::into_signed))
}

/// Loads an optional policy file and verifies it once at the trust boundary.
///
/// # Errors
///
/// Returns I/O, size, parse, or signature errors.
fn load_verified_policy_file(path: &Path) -> Result<Option<VerifiedConfigPolicy>, ConfigError> {
    let Some(text) = read_optional(path, MAX_CONFIG_POLICY_BYTES, "config policy")? else {
        return Ok(None);
    };
    VerifiedConfigPolicy::decode(text.as_bytes()).map(Some)
}

/// Resolves all file-backed layers over the compiled defaults.
///
/// # Errors
///
/// Returns any layer parsing, signature, validation, policy, or serialization
/// error from [`ConfigResolver::resolve`].
pub fn load_layered_config(
    defaults: ConfigDocument,
    paths: &ConfigLayerPaths,
) -> Result<EffectiveConfig, ConfigError> {
    let mut resolver = ConfigResolver::new(defaults)?;
    if let Some(path) = &paths.system_policy
        && let Some(signed) = load_verified_policy_file(path)?
    {
        resolver = resolver.with_verified_signed_policy(signed);
    }
    if let Some(path) = &paths.user_config
        && let Some(patch) = load_config_patch_file(path)?
    {
        resolver = resolver.with_user_patch(patch);
    }
    if let Some(path) = &paths.session_override
        && let Some(patch) = load_config_patch_file(path)?
    {
        resolver = resolver.with_session_patch(patch);
    }
    resolver.resolve()
}

/// Atomically writes a validated configuration document to a TOML file.
///
/// # Errors
///
/// Returns validation, serialization, or I/O errors.
pub fn write_config_document_file(
    path: &Path,
    document: &ConfigDocument,
) -> Result<(), ConfigError> {
    let text = document.to_toml()?;
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|error| {
            ConfigError::Io(format!(
                "cannot create config directory {}: {error}",
                parent.display()
            ))
        })?;
    }
    let temp = path.with_extension("toml.tmp");
    let mut file = File::create(&temp).map_err(|error| {
        ConfigError::Io(format!(
            "cannot write config temp {}: {error}",
            temp.display()
        ))
    })?;
    file.write_all(text.as_bytes()).map_err(|error| {
        ConfigError::Io(format!(
            "cannot write config temp {}: {error}",
            temp.display()
        ))
    })?;
    file.sync_all().map_err(|error| {
        ConfigError::Io(format!(
            "cannot sync config temp {}: {error}",
            temp.display()
        ))
    })?;
    fs::rename(&temp, path).map_err(|error| {
        ConfigError::Io(format!("cannot replace config {}: {error}", path.display()))
    })?;
    Ok(())
}
