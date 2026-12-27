// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `/etc/resolv.conf` (or platform equivalent) ownership for tunnel lifetime
//! with restore/repair hooks.

use alloc::string::String;
use alloc::vec::Vec;

use crate::error::ResolverError;
use crate::resolver::ResolverConfig;

/// Platform resolv.conf equivalent target.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvConfTarget {
    /// `/etc/resolv.conf` on Linux/Unix.
    EtcResolvConf,
    /// macOS scoped resolver/system configuration equivalent.
    MacOsScopedResolver,
    /// Windows NRPT policy equivalent.
    WindowsNrpt,
}

impl ResolvConfTarget {
    /// Returns the target appropriate for the current OS.
    #[must_use]
    pub const fn current_os() -> Self {
        #[cfg(target_os = "windows")]
        {
            Self::WindowsNrpt
        }
        #[cfg(target_os = "macos")]
        {
            Self::MacOsScopedResolver
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            Self::EtcResolvConf
        }
    }

    /// Returns a stable target name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::EtcResolvConf => "etc-resolv-conf",
            Self::MacOsScopedResolver => "macos-scoped-resolver",
            Self::WindowsNrpt => "windows-nrpt",
        }
    }
}

/// Host resolver configuration backend (sandboxed/mock in tests).
pub trait ResolvConfBackend {
    /// Reads current host resolver configuration.
    ///
    /// # Errors
    ///
    /// Returns backend errors.
    fn read(&mut self) -> Result<String, ResolverError>;

    /// Writes tunnel-owned resolver configuration.
    ///
    /// # Errors
    ///
    /// Returns backend errors.
    fn write(&mut self, content: &str) -> Result<(), ResolverError>;

    /// Restores original resolver configuration.
    ///
    /// # Errors
    ///
    /// Returns backend errors.
    fn restore(&mut self, original: &str) -> Result<(), ResolverError>;
}

/// Deterministic in-memory resolv.conf backend for tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InMemoryResolvConfBackend {
    /// Current content.
    content: String,
    /// Number of writes.
    writes: u32,
    /// Number of restores.
    restores: u32,
}

impl InMemoryResolvConfBackend {
    /// Creates an in-memory backend with initial content.
    #[must_use]
    pub fn new(initial: impl Into<String>) -> Self {
        Self {
            content: initial.into(),
            writes: 0,
            restores: 0,
        }
    }

    /// Returns current content.
    #[must_use]
    pub fn content(&self) -> &str {
        &self.content
    }

    /// Returns write count.
    #[must_use]
    pub const fn writes(&self) -> u32 {
        self.writes
    }

    /// Returns restore count.
    #[must_use]
    pub const fn restores(&self) -> u32 {
        self.restores
    }
}

impl ResolvConfBackend for InMemoryResolvConfBackend {
    fn read(&mut self) -> Result<String, ResolverError> {
        Ok(self.content.clone())
    }

    fn write(&mut self, content: &str) -> Result<(), ResolverError> {
        self.content = String::from(content);
        self.writes = self.writes.saturating_add(1);
        Ok(())
    }

    fn restore(&mut self, original: &str) -> Result<(), ResolverError> {
        self.content = String::from(original);
        self.restores = self.restores.saturating_add(1);
        Ok(())
    }
}

/// Renders tunnel resolver configuration (search domains + local stub nameserver).
#[must_use]
pub fn render_resolv_conf(config: &ResolverConfig, target: ResolvConfTarget) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push(String::from("# quantlinks tunnel resolver"));
    lines.push(alloc::format!("# target {}", target.name()));
    let mut search: Vec<String> = Vec::new();
    for domain in &config.search_domains {
        if !search.contains(&domain.domain) {
            search.push(domain.domain.clone());
        }
    }
    if !search.is_empty() {
        lines.push(alloc::format!("search {}", search.join(" ")));
    }
    lines.push(String::from("nameserver 127.0.0.53"));
    lines.push(String::from("options edns0"));
    for upstream in &config.clearnet_upstreams {
        lines.push(alloc::format!(
            "# doq-upstream {} {}",
            upstream.server_name(),
            upstream.address()
        ));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Resolver configuration ownership manager with restore/repair hooks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvConfManager {
    /// Platform target.
    target: ResolvConfTarget,
    /// Saved original content while active.
    original: Option<String>,
    /// Whether tunnel-owned config is active.
    active: bool,
}

impl ResolvConfManager {
    /// Creates a manager for a platform target.
    #[must_use]
    pub const fn new(target: ResolvConfTarget) -> Self {
        Self {
            target,
            original: None,
            active: false,
        }
    }

    /// Returns target.
    #[must_use]
    pub const fn target(&self) -> ResolvConfTarget {
        self.target
    }

    /// Returns whether tunnel resolver config is active.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.active
    }

    /// Takes ownership for tunnel lifetime: saves original, writes tunnel config.
    ///
    /// # Errors
    ///
    /// Returns config/backend errors if already active.
    pub fn begin(
        &mut self,
        backend: &mut impl ResolvConfBackend,
        config: &ResolverConfig,
    ) -> Result<String, ResolverError> {
        if self.active {
            return Err(ResolverError::ResolvConf(
                "tunnel resolver configuration already active",
            ));
        }
        config.validate()?;
        let original = backend.read()?;
        let rendered = render_resolv_conf(config, self.target);
        backend.write(&rendered)?;
        self.original = Some(original);
        self.active = true;
        Ok(rendered)
    }

    /// Ends tunnel lifetime and restores original config.
    ///
    /// # Errors
    ///
    /// Returns backend errors.
    pub fn end(&mut self, backend: &mut impl ResolvConfBackend) -> Result<(), ResolverError> {
        if let Some(original) = self.original.take() {
            backend.restore(&original)?;
        }
        self.active = false;
        Ok(())
    }

    /// Repairs/restores after a crash if tunnel config is still active.
    ///
    /// # Errors
    ///
    /// Returns backend errors.
    pub fn repair(&mut self, backend: &mut impl ResolvConfBackend) -> Result<bool, ResolverError> {
        if !self.active {
            return Ok(false);
        }
        let original = self.original.take().ok_or(ResolverError::ResolvConf(
            "missing original resolver backup",
        ))?;
        backend.restore(&original)?;
        self.active = false;
        Ok(true)
    }

    /// Restores a saved backup directly (for daemon crash reconciliation).
    ///
    /// # Errors
    ///
    /// Returns backend errors.
    pub fn restore_backup(
        backend: &mut impl ResolvConfBackend,
        original: &str,
    ) -> Result<(), ResolverError> {
        backend.restore(original)
    }
}
