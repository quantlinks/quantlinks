// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! OS keystore backend trait, in-memory mock, and platform bindings.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use std::io::Write;
use std::sync::Mutex;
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

    /// Returns whether this backend can plausibly store a secret of `len` raw
    /// bytes. Backends with hard payload limits (for example the macOS
    /// Keychain CLI stdin cap) override this so callers can avoid spawning
    /// cleanup subprocesses for secrets that could never have been stored.
    #[must_use]
    fn can_store_secret(&self, _len: usize) -> bool {
        true
    }
}

/// Deletes a secret blob from the fallback after a primary store succeeds or
/// clears a stale primary entry after falling back to the private file store.
///
/// # Errors
///
/// Returns [`KeystoreError`] when the fallback or stale-entry cleanup fails.
pub fn store_primary_or_fallback(
    primary: &mut dyn OsKeystoreBackend,
    fallback: &mut dyn OsKeystoreBackend,
    key_id: &str,
    secret: &[u8],
) -> Result<(), KeystoreError> {
    let primary_can_store = primary.can_store_secret(secret.len());
    if primary_can_store && primary.store_secret(key_id, secret).is_ok() {
        return match fallback.delete_secret(key_id) {
            Ok(()) | Err(KeystoreError::KeyNotFound) => Ok(()),
            Err(error) => Err(error),
        };
    }
    fallback.store_secret(key_id, secret)?;
    if !primary_can_store {
        // The primary backend rejects this payload size before touching its
        // store, so there is no stale primary entry to clear.
        return Ok(());
    }
    match primary.delete_secret(key_id) {
        Ok(()) | Err(KeystoreError::KeyNotFound) => Ok(()),
        Err(error) => Err(error),
    }
}

/// In-memory mock OS keystore used by tests and headless mock profiles.
///
/// Clones share the same backing map so a restart test can drop one keystore
/// and reopen a fresh one against the same persisted mock state.
#[derive(Clone, Default)]
pub struct MemoryOsStore {
    /// Secret blobs keyed by key identifier.
    secrets: Arc<Mutex<BTreeMap<String, Vec<u8>>>>,
}

impl MemoryOsStore {
    /// Creates an empty in-memory OS store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Locks the shared secret map and maps poisoning to a backend error.
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, BTreeMap<String, Vec<u8>>>, KeystoreError> {
        self.secrets
            .lock()
            .map_err(|_| KeystoreError::Backend(String::from("memory store lock poisoned")))
    }

    /// Returns the number of stored secrets.
    #[must_use]
    pub fn len(&self) -> usize {
        self.lock().map_or(0, |secrets| secrets.len())
    }

    /// Returns whether no secrets are stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Returns whether a key id is present.
    #[must_use]
    pub fn contains(&self, key_id: &str) -> bool {
        self.lock()
            .is_ok_and(|secrets| secrets.contains_key(key_id))
    }
}

impl fmt::Debug for MemoryOsStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MemoryOsStore")
            .field("keys", &self.len())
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
        let _previous = self.lock()?.insert(String::from(key_id), secret.to_vec());
        Ok(())
    }

    fn load_secret(&mut self, key_id: &str) -> Result<Vec<u8>, KeystoreError> {
        self.lock()?
            .get(key_id)
            .cloned()
            .ok_or(KeystoreError::KeyNotFound)
    }

    fn delete_secret(&mut self, key_id: &str) -> Result<(), KeystoreError> {
        let removed = {
            let mut guard = self.lock()?;
            guard.remove(key_id)
        };
        let Some(mut secret) = removed else {
            return Err(KeystoreError::KeyNotFound);
        };
        secret.zeroize();
        Ok(())
    }
}

/// User-private file fallback backend for hosts without a usable OS keystore.
///
/// Secrets are stored per service/key under a private directory with 0600
/// files on Unix. This is a last-resort fallback for unattended node DEKs; user
/// identity keys remain passphrase-wrapped by `KeyStore`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileOsStore {
    /// Root directory for fallback secret files.
    root: std::path::PathBuf,
    /// Service namespace.
    service: String,
}

impl FileOsStore {
    /// Creates a file fallback store for a service under `root`.
    ///
    /// # Errors
    ///
    /// Returns invalid-config errors for empty root/service or unsafe names.
    pub fn new(
        root_path: impl Into<std::path::PathBuf>,
        service: &str,
    ) -> Result<Self, KeystoreError> {
        let root = root_path.into();
        if root.as_os_str().is_empty() {
            return Err(KeystoreError::InvalidConfig("keystore fallback root empty"));
        }
        validate_name(service, "service")?;
        Ok(Self {
            root,
            service: String::from(service),
        })
    }

    /// Returns the fallback root.
    #[must_use]
    pub fn root(&self) -> &std::path::Path {
        &self.root
    }

    /// Ensures the service directory exists with private permissions.
    fn service_dir(&self) -> Result<std::path::PathBuf, KeystoreError> {
        let dir = self.root.join(&self.service);
        std::fs::create_dir_all(&dir).map_err(|error| KeystoreError::Backend(error.to_string()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
                .map_err(|error| KeystoreError::Backend(error.to_string()))?;
        }
        Ok(dir)
    }

    /// Returns the secret file path for a validated key id.
    fn secret_path(&self, key_id: &str) -> Result<std::path::PathBuf, KeystoreError> {
        validate_name(key_id, "key id")?;
        Ok(self.service_dir()?.join(key_id))
    }
}

impl OsKeystoreBackend for FileOsStore {
    fn backend_name(&self) -> &'static str {
        "file-private-os-fallback"
    }

    fn store_secret(&mut self, key_id: &str, secret: &[u8]) -> Result<(), KeystoreError> {
        let path = self.secret_path(key_id)?;
        let temp = path.with_extension("tmp");
        let mut options = std::fs::OpenOptions::new();
        let _opts = options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            let _mode = options.mode(0o600);
        }
        let mut file = options
            .open(&temp)
            .map_err(|error| KeystoreError::Backend(error.to_string()))?;
        file.write_all(secret)
            .map_err(|error| KeystoreError::Backend(error.to_string()))?;
        file.sync_all()
            .map_err(|error| KeystoreError::Backend(error.to_string()))?;
        if std::fs::rename(&temp, &path).is_err() {
            let _removed = std::fs::remove_file(&temp);
            return Err(KeystoreError::Backend(String::from(
                "fallback secret rename failed",
            )));
        }
        Ok(())
    }

    fn load_secret(&mut self, key_id: &str) -> Result<Vec<u8>, KeystoreError> {
        let path = self.secret_path(key_id)?;
        std::fs::read(path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                KeystoreError::KeyNotFound
            } else {
                KeystoreError::Backend(error.to_string())
            }
        })
    }

    fn delete_secret(&mut self, key_id: &str) -> Result<(), KeystoreError> {
        let path = self.secret_path(key_id)?;
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Err(KeystoreError::KeyNotFound)
            }
            Err(error) => Err(KeystoreError::Backend(error.to_string())),
        }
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

    fn can_store_secret(&self, len: usize) -> bool {
        platform_can_store_secret(len)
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

/// Returns whether the process has a controlling terminal on macOS.
///
/// The `security` CLI opens `/dev/tty` directly for password prompts, even
/// when its stdin is piped, so storing from an interactive terminal would
/// block or read unintended input instead of consuming stdin.
#[cfg(target_os = "macos")]
fn macos_has_controlling_tty() -> bool {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/tty")
        .is_ok()
}

/// Returns whether the macOS `security` CLI stdin hex payload fits its 128-byte
/// password cap. Payloads above this immutable cap can never have been stored
/// by the platform backend, so fallback cleanup can skip spawning `security`.
#[cfg(target_os = "macos")]
const fn macos_secret_fits(len: usize) -> bool {
    len.saturating_mul(2) <= 128
}

/// Reports whether the platform backend can store a secret of `len` raw bytes.
#[cfg(target_os = "macos")]
const fn platform_can_store_secret(len: usize) -> bool {
    macos_secret_fits(len)
}

/// Reports whether the platform backend can store a secret of `len` raw bytes.
#[cfg(not(target_os = "macos"))]
const fn platform_can_store_secret(_len: usize) -> bool {
    true
}

/// Stores a secret in macOS Keychain.
#[cfg(target_os = "macos")]
fn platform_store(service: &str, key_id: &str, secret: &[u8]) -> Result<(), KeystoreError> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let encoded = hex_encode(secret);
    // macOS `security` stdin prompt truncates long passwords at 128 bytes;
    // fail over to the private file fallback for large metadata/secrets.
    if encoded.len() > 128 {
        return Err(KeystoreError::Backend(String::from(
            "macOS Keychain stdin password limit exceeded",
        )));
    }
    // `security add-generic-password -w` reads from /dev/tty if one exists,
    // ignoring piped stdin. Fail over to the private file fallback without
    // deleting an existing Keychain secret so interactive runs never hang.
    if macos_has_controlling_tty() {
        return Err(KeystoreError::Backend(String::from(
            "macOS Keychain store requires a non-interactive terminal; using private file fallback",
        )));
    }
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
        let input = format!("{encoded}\n{encoded}\n");
        stdin
            .write_all(input.as_bytes())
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
        return Err(macos_lookup_error(&output));
    }
    let text = String::from_utf8(output.stdout)
        .map_err(|_| KeystoreError::InvalidBackendData("macOS Keychain output not UTF-8"))?;
    hex_decode(&text)
}

/// Maps `security find-generic-password` failures to missing-item vs backend errors.
#[cfg(target_os = "macos")]
fn macos_lookup_error(output: &std::process::Output) -> KeystoreError {
    let stderr = String::from_utf8_lossy(&output.stderr);
    if output.status.code() == Some(44) || stderr.contains("could not be found") {
        KeystoreError::KeyNotFound
    } else {
        KeystoreError::Backend(alloc::format!(
            "macOS Keychain lookup failed: {}",
            stderr.trim()
        ))
    }
}

/// Deletes a secret from macOS Keychain.
#[cfg(target_os = "macos")]
fn platform_delete(service: &str, key_id: &str) -> Result<(), KeystoreError> {
    use std::process::Command;
    let output = Command::new("security")
        .args(["delete-generic-password", "-a", key_id, "-s", service])
        .output()
        .map_err(|error| KeystoreError::Backend(error.to_string()))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    if output.status.code() == Some(44) || stderr.contains("could not be found") {
        return Err(KeystoreError::KeyNotFound);
    }
    Err(KeystoreError::Backend(alloc::format!(
        "macOS Keychain delete failed: {}",
        stderr.trim()
    )))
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
        return Err(linux_lookup_error(&output));
    }
    let text = String::from_utf8(output.stdout)
        .map_err(|_| KeystoreError::InvalidBackendData("Secret Service output not UTF-8"))?;
    hex_decode(&text)
}

/// Maps `secret-tool lookup` failures to missing-item vs backend errors.
#[cfg(target_os = "linux")]
fn linux_lookup_error(output: &std::process::Output) -> KeystoreError {
    if linux_status_is_missing(output.status.code(), &output.stdout, &output.stderr) {
        KeystoreError::KeyNotFound
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        KeystoreError::Backend(alloc::format!(
            "Linux Secret Service lookup failed: {}",
            stderr.trim()
        ))
    }
}

/// Returns whether a `secret-tool` status is a genuine missing-item result.
#[cfg(target_os = "linux")]
fn linux_status_is_missing(code: Option<i32>, stdout: &[u8], stderr: &[u8]) -> bool {
    code == Some(1) && stdout.iter().all(u8::is_ascii_whitespace) && {
        let stderr_text = String::from_utf8_lossy(stderr);
        let lowered = stderr_text.to_ascii_lowercase();
        stderr_text.trim().is_empty()
            || lowered.contains("not found")
            || lowered.contains("no matching")
            || lowered.contains("no such")
    }
}

/// Deletes a secret from Linux Secret Service.
#[cfg(target_os = "linux")]
fn platform_delete(service: &str, key_id: &str) -> Result<(), KeystoreError> {
    use std::process::Command;
    match Command::new("secret-tool")
        .args(["clear", "service", service, "key_id", key_id])
        .output()
    {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output)
            if linux_status_is_missing(output.status.code(), &output.stdout, &output.stderr) =>
        {
            Err(KeystoreError::KeyNotFound)
        }
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            Err(KeystoreError::Backend(alloc::format!(
                "Linux Secret Service delete failed: {}",
                stderr.trim()
            )))
        }
        // With no secret-tool binary there can be no stale Secret Service
        // primary entry to clear; fallback custody is already authoritative.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(KeystoreError::Backend(error.to_string())),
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

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #![allow(
        clippy::unwrap_used,
        reason = "classifier tests use fixed secret-tool status fixtures"
    )]

    use super::*;

    #[test]
    fn linux_missing_item_status_is_distinguished_from_backend_errors() {
        assert!(linux_status_is_missing(Some(1), b"", b""));
        assert!(linux_status_is_missing(Some(1), b"", b"secret not found"));
        assert!(!linux_status_is_missing(
            Some(1),
            b"",
            b"Cannot autolaunch D-Bus without X11 $DISPLAY"
        ));
        assert!(!linux_status_is_missing(Some(127), b"", b""));
        assert!(!linux_status_is_missing(None, b"", b""));
    }
}
