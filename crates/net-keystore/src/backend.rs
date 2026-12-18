//! OS keystore backend trait, in-memory mock, and platform bindings.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use zeroize::Zeroize;

use crate::error::KeystoreError;

/// Backend storing wrapped DEKs or node-key secrets outside the config document.
pub trait OsKeystoreBackend: Send {
    /// Returns the backend name for diagnostics.
    fn backend_name(&self) -> &'static str;

    /// Stores a secret blob for a key identifier.
    ///
    /// # Errors
    ///
    /// Returns [`KeystoreError::Backend`] on OS/mock failures.
    fn store_secret(&mut self, key_id: &str, secret: &[u8]) -> Result<(), KeystoreError>;

    /// Loads a secret blob for a key identifier.
    ///
    /// # Errors
    ///
    /// Returns [`KeystoreError::Backend`] or [`KeystoreError::KeyNotFound`].
    fn load_secret(&mut self, key_id: &str) -> Result<Vec<u8>, KeystoreError>;

    /// Deletes a secret blob for a key identifier.
    ///
    /// # Errors
    ///
    /// Returns [`KeystoreError::Backend`] on OS/mock failures.
    fn delete_secret(&mut self, key_id: &str) -> Result<(), KeystoreError>;
}

/// In-memory mock OS keystore used by tests and headless mock profiles.
#[derive(Default)]
pub struct MemoryOsStore {
    /// Secret blobs keyed by key identifier.
    secrets: BTreeMap<String, Vec<u8>>,
}

impl MemoryOsStore {
    /// Creates an empty in-memory OS store.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            secrets: BTreeMap::new(),
        }
    }

    /// Returns the number of stored secrets.
    #[must_use]
    pub fn len(&self) -> usize {
        self.secrets.len()
    }

    /// Returns whether no secrets are stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.secrets.is_empty()
    }

    /// Returns whether a key id is present.
    #[must_use]
    pub fn contains(&self, key_id: &str) -> bool {
        self.secrets.contains_key(key_id)
    }
}

impl fmt::Debug for MemoryOsStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MemoryOsStore")
            .field("keys", &self.secrets.len())
            .finish()
    }
}

impl OsKeystoreBackend for MemoryOsStore {
    fn backend_name(&self) -> &'static str {
        "memory-mock-os-store"
    }

    fn store_secret(&mut self, key_id: &str, secret: &[u8]) -> Result<(), KeystoreError> {
        if key_id.is_empty() {
            return Err(KeystoreError::InvalidKeyId("empty key id"));
        }
        let _previous = self.secrets.insert(String::from(key_id), secret.to_vec());
        Ok(())
    }

    fn load_secret(&mut self, key_id: &str) -> Result<Vec<u8>, KeystoreError> {
        self.secrets
            .get(key_id)
            .cloned()
            .ok_or(KeystoreError::KeyNotFound)
    }

    fn delete_secret(&mut self, key_id: &str) -> Result<(), KeystoreError> {
        let Some(mut secret) = self.secrets.remove(key_id) else {
            return Err(KeystoreError::KeyNotFound);
        };
        secret.zeroize();
        Ok(())
    }
}

/// Platform OS keystore binding:
/// - macOS Keychain via the `security` CLI,
/// - Linux Secret Service via `secret-tool`,
/// - Windows DPAPI via `PowerShell` `ProtectedData` with `CurrentUser` scope.
///
/// Platform backends are compile-checked on their target OS; tests use
/// [`MemoryOsStore`]. Secrets are hex-encoded and passed via stdin to avoid
/// exposing raw key material in process arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformOsStore {
    /// Service/namespace name.
    service: String,
}

impl PlatformOsStore {
    /// Creates a platform keystore binding for a service namespace.
    ///
    /// # Errors
    ///
    /// Returns [`KeystoreError::InvalidConfig`] for invalid service names.
    pub fn new(service: &str) -> Result<Self, KeystoreError> {
        validate_name(service, "service")?;
        Ok(Self {
            service: String::from(service),
        })
    }

    /// Returns the service namespace.
    #[must_use]
    pub fn service(&self) -> &str {
        &self.service
    }
}

impl OsKeystoreBackend for PlatformOsStore {
    fn backend_name(&self) -> &'static str {
        platform_backend_name()
    }

    fn store_secret(&mut self, key_id: &str, secret: &[u8]) -> Result<(), KeystoreError> {
        validate_name(key_id, "key id")?;
        platform_store(&self.service, key_id, secret)
    }

    fn load_secret(&mut self, key_id: &str) -> Result<Vec<u8>, KeystoreError> {
        validate_name(key_id, "key id")?;
        platform_load(&self.service, key_id)
    }

    fn delete_secret(&mut self, key_id: &str) -> Result<(), KeystoreError> {
        validate_name(key_id, "key id")?;
        platform_delete(&self.service, key_id)
    }
}

/// Validates service/key identifiers used in platform commands.
fn validate_name(value: &str, field: &'static str) -> Result<(), KeystoreError> {
    if value.is_empty()
        || value.len() > 64
        || !value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
    {
        return Err(KeystoreError::InvalidConfig(field));
    }
    Ok(())
}

/// Returns the compiled platform backend name.
#[must_use]
pub const fn platform_backend_name() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "macos-keychain"
    }
    #[cfg(target_os = "linux")]
    {
        "linux-secret-service"
    }
    #[cfg(windows)]
    {
        "windows-dpapi"
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    {
        "unsupported"
    }
}

/// Encodes bytes as lowercase hex for text-based OS keystore tools.
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let high = usize::from(byte >> 4);
        let low = usize::from(byte & 0x0f);
        if let (Some(h), Some(l)) = (HEX.get(high), HEX.get(low)) {
            out.push(char::from(*h));
            out.push(char::from(*l));
        }
    }
    out
}

/// Decodes hex bytes from text-based OS keystore tools.
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
fn hex_decode(value: &str) -> Result<Vec<u8>, KeystoreError> {
    let bytes = value.trim().as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return Err(KeystoreError::InvalidBackendData("odd-length keystore hex"));
    }
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let text = core::str::from_utf8(pair.as_slice())
                .map_err(|_| KeystoreError::InvalidBackendData("invalid keystore hex"))?;
            u8::from_str_radix(text, 16)
                .map_err(|_| KeystoreError::InvalidBackendData("invalid keystore hex digit"))
        })
        .collect()
}

/// Stores a secret in macOS Keychain.
#[cfg(target_os = "macos")]
fn platform_store(service: &str, key_id: &str, secret: &[u8]) -> Result<(), KeystoreError> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let encoded = hex_encode(secret);
    let mut child = Command::new("security")
        .args([
            "add-generic-password",
            "-U",
            "-a",
            key_id,
            "-s",
            service,
            "-w",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| KeystoreError::Backend(error.to_string()))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(encoded.as_bytes())
            .map_err(|error| KeystoreError::Backend(error.to_string()))?;
    }
    let status = child
        .wait()
        .map_err(|error| KeystoreError::Backend(error.to_string()))?;
    if status.success() {
        Ok(())
    } else {
        Err(KeystoreError::Backend(String::from(
            "macOS Keychain store failed",
        )))
    }
}

/// Loads a secret from macOS Keychain.
#[cfg(target_os = "macos")]
fn platform_load(service: &str, key_id: &str) -> Result<Vec<u8>, KeystoreError> {
    use std::process::Command;
    let output = Command::new("security")
        .args(["find-generic-password", "-a", key_id, "-s", service, "-w"])
        .output()
        .map_err(|error| KeystoreError::Backend(error.to_string()))?;
    if !output.status.success() {
        return Err(KeystoreError::KeyNotFound);
    }
    let text = String::from_utf8(output.stdout)
        .map_err(|_| KeystoreError::InvalidBackendData("macOS Keychain output not UTF-8"))?;
    hex_decode(&text)
}

/// Deletes a secret from macOS Keychain.
#[cfg(target_os = "macos")]
fn platform_delete(service: &str, key_id: &str) -> Result<(), KeystoreError> {
    use std::process::Command;
    let status = Command::new("security")
        .args(["delete-generic-password", "-a", key_id, "-s", service])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|error| KeystoreError::Backend(error.to_string()))?;
    if status.success() {
        Ok(())
    } else {
        Err(KeystoreError::KeyNotFound)
    }
}

/// Stores a secret in Linux Secret Service.
#[cfg(target_os = "linux")]
fn platform_store(service: &str, key_id: &str, secret: &[u8]) -> Result<(), KeystoreError> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let encoded = hex_encode(secret);
    let mut child = Command::new("secret-tool")
        .args([
            "store",
            "--label=quantlinks",
            "service",
            service,
            "key_id",
            key_id,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| KeystoreError::Backend(error.to_string()))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(encoded.as_bytes())
            .map_err(|error| KeystoreError::Backend(error.to_string()))?;
    }
    let status = child
        .wait()
        .map_err(|error| KeystoreError::Backend(error.to_string()))?;
    if status.success() {
        Ok(())
    } else {
        Err(KeystoreError::Backend(String::from(
            "Linux Secret Service store failed",
        )))
    }
}

/// Loads a secret from Linux Secret Service.
#[cfg(target_os = "linux")]
fn platform_load(service: &str, key_id: &str) -> Result<Vec<u8>, KeystoreError> {
    use std::process::Command;
    let output = Command::new("secret-tool")
        .args(["lookup", "service", service, "key_id", key_id])
        .output()
        .map_err(|error| KeystoreError::Backend(error.to_string()))?;
    if !output.status.success() {
        return Err(KeystoreError::KeyNotFound);
    }
    let text = String::from_utf8(output.stdout)
        .map_err(|_| KeystoreError::InvalidBackendData("Secret Service output not UTF-8"))?;
    hex_decode(&text)
}

/// Deletes a secret from Linux Secret Service.
#[cfg(target_os = "linux")]
fn platform_delete(service: &str, key_id: &str) -> Result<(), KeystoreError> {
    use std::process::Command;
    let status = Command::new("secret-tool")
        .args(["clear", "service", service, "key_id", key_id])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|error| KeystoreError::Backend(error.to_string()))?;
    if status.success() {
        Ok(())
    } else {
        Err(KeystoreError::KeyNotFound)
    }
}

/// Builds the per-user DPAPI blob path.
#[cfg(windows)]
#[allow(
    clippy::disallowed_methods,
    reason = "Windows DPAPI per-user blob path requires LOCALAPPDATA; this is platform custody state, not layered configuration"
)]
fn dpapi_path(service: &str, key_id: &str) -> Result<std::path::PathBuf, KeystoreError> {
    let base = std::env::var("LOCALAPPDATA")
        .map_err(|_| KeystoreError::Backend(String::from("LOCALAPPDATA unavailable")))?;
    Ok(std::path::PathBuf::from(base)
        .join("quantlinks")
        .join("keystore")
        .join(service)
        .join(alloc::format!("{key_id}.dpapi")))
}

/// Stores a secret encrypted with Windows DPAPI.
#[cfg(windows)]
fn platform_store(service: &str, key_id: &str, secret: &[u8]) -> Result<(), KeystoreError> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let path = dpapi_path(service, key_id)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| KeystoreError::Backend(error.to_string()))?;
    }
    let script = "$path=$env:QUANTLINKS_DPAPI_PATH;\
        $hex=[Console]::In.ReadToEnd().Trim();\
        $bytes=[Convert]::FromHexString($hex);\
        Add-Type -AssemblyName System.Security;\
        $enc=[Security.Cryptography.ProtectedData]::Protect($bytes,$null,[Security.Cryptography.DataProtectionScope]::CurrentUser);\
        [IO.File]::WriteAllText($path,[Convert]::ToHexString($enc));";
    let encoded = hex_encode(secret);
    let mut child = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("QUANTLINKS_DPAPI_PATH", &path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| KeystoreError::Backend(error.to_string()))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(encoded.as_bytes())
            .map_err(|error| KeystoreError::Backend(error.to_string()))?;
    }
    let status = child
        .wait()
        .map_err(|error| KeystoreError::Backend(error.to_string()))?;
    if status.success() {
        Ok(())
    } else {
        Err(KeystoreError::Backend(String::from(
            "Windows DPAPI store failed",
        )))
    }
}

/// Loads a secret decrypted with Windows DPAPI.
#[cfg(windows)]
fn platform_load(service: &str, key_id: &str) -> Result<Vec<u8>, KeystoreError> {
    use std::process::Command;
    let path = dpapi_path(service, key_id)?;
    if !path.exists() {
        return Err(KeystoreError::KeyNotFound);
    }
    let script = "Add-Type -AssemblyName System.Security;\
        $enc=[Convert]::FromHexString([IO.File]::ReadAllText($env:QUANTLINKS_DPAPI_PATH));\
        $dec=[Security.Cryptography.ProtectedData]::Unprotect($enc,$null,[Security.Cryptography.DataProtectionScope]::CurrentUser);\
        [Console]::Out.Write([Convert]::ToHexString($dec));";
    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("QUANTLINKS_DPAPI_PATH", &path)
        .output()
        .map_err(|error| KeystoreError::Backend(error.to_string()))?;
    if !output.status.success() {
        return Err(KeystoreError::Backend(String::from(
            "Windows DPAPI load failed",
        )));
    }
    let text = String::from_utf8(output.stdout)
        .map_err(|_| KeystoreError::InvalidBackendData("DPAPI output not UTF-8"))?;
    hex_decode(&text)
}

/// Deletes a Windows DPAPI blob.
#[cfg(windows)]
fn platform_delete(service: &str, key_id: &str) -> Result<(), KeystoreError> {
    let path = dpapi_path(service, key_id)?;
    if path.exists() {
        std::fs::remove_file(path).map_err(|error| KeystoreError::Backend(error.to_string()))
    } else {
        Err(KeystoreError::KeyNotFound)
    }
}

/// Reports unsupported platform store.
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn platform_store(_service: &str, _key_id: &str, _secret: &[u8]) -> Result<(), KeystoreError> {
    Err(KeystoreError::Backend(String::from(
        "unsupported platform keystore",
    )))
}

/// Reports unsupported platform load.
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn platform_load(_service: &str, _key_id: &str) -> Result<Vec<u8>, KeystoreError> {
    Err(KeystoreError::Backend(String::from(
        "unsupported platform keystore",
    )))
}

/// Reports unsupported platform delete.
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn platform_delete(_service: &str, _key_id: &str) -> Result<(), KeystoreError> {
    Err(KeystoreError::Backend(String::from(
        "unsupported platform keystore",
    )))
}
