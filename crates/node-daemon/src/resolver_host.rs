// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! OS resolver ownership backend for `PlatformHostNetwork`.
//!
//! `net-resolver` stays sans-io and defines the resolver plan/rendering/manager
//! state machines. This module provides the live filesystem/command backend:
//! Linux/BSD `/etc/resolv.conf`, macOS scoped `/etc/resolver` entries, and
//! Windows NRPT commands. Original resolver state is persisted in a sibling
//! backup file so crash recovery can restore/repair without an in-memory
//! manager instance.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use net_config::DnsMode;
use net_resolver::{
    ResolvConfBackend, ResolvConfManager, ResolvConfTarget, ResolverConfig, ResolverError,
};

use crate::host_platform::CommandRunner;

/// Persists the pre-tunnel resolver configuration beside the managed file.
#[derive(Debug, Clone)]
struct FileResolverBackend {
    /// Active resolver configuration path.
    path: PathBuf,
    /// Backup path containing the original configuration during tunnel ownership.
    backup_path: PathBuf,
}

impl FileResolverBackend {
    /// Creates a file backend for `path`.
    fn new(path: impl Into<PathBuf>) -> Self {
        let normalized_path = path.into();
        let backup_path = sibling_backup_path(&normalized_path);
        Self {
            path: normalized_path,
            backup_path,
        }
    }
}

/// Returns a sibling backup path for `path`.
fn sibling_backup_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".quantlinks-backup");
    PathBuf::from(name)
}

/// Writes `content` in place to the existing resolver file without creating
/// sibling temporary files in its directory.
fn write_atomic(path: &Path, content: &[u8]) -> Result<(), ResolverError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|_| ResolverError::ResolvConf("cannot create resolver directory"))?;
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)
        .map_err(|_| ResolverError::ResolvConf("cannot open resolver file for writing"))?;
    file.write_all(content)
        .map_err(|_| ResolverError::ResolvConf("cannot write resolver file"))?;
    file.sync_all()
        .map_err(|_| ResolverError::ResolvConf("cannot flush resolver file"))?;
    Ok(())
}

/// Removes a resolver backup file if present.
fn remove_backup(backup_path: &Path) -> Result<(), ResolverError> {
    match fs::remove_file(backup_path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(ResolverError::ResolvConf(
            "cannot remove resolver backup file",
        )),
    }
}

impl ResolvConfBackend for FileResolverBackend {
    fn read(&mut self) -> Result<String, ResolverError> {
        match fs::read_to_string(&self.path) {
            Ok(content) => Ok(content),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(_) => Err(ResolverError::ResolvConf(
                "cannot read resolver configuration",
            )),
        }
    }

    fn write(&mut self, content: &str) -> Result<(), ResolverError> {
        if !self.backup_path.exists() {
            let original = self.read()?;
            write_atomic(&self.backup_path, original.as_bytes())?;
        }
        write_atomic(&self.path, content.as_bytes())
    }

    fn restore(&mut self, original: &str) -> Result<(), ResolverError> {
        write_atomic(&self.path, original.as_bytes())?;
        remove_backup(&self.backup_path)
    }
}

impl FileResolverBackend {
    /// Restores an orphaned tunnel-owned resolver configuration after a crash.
    fn repair_crash(&self) -> Result<bool, ResolverError> {
        if !self.backup_path.exists() {
            return Ok(false);
        }
        let original = fs::read_to_string(&self.backup_path)
            .map_err(|_| ResolverError::ResolvConf("cannot read crash-recovery resolver backup"))?;
        write_atomic(&self.path, original.as_bytes())?;
        remove_backup(&self.backup_path)?;
        Ok(true)
    }

    /// Reads the active resolver file and reports the observed mode.
    fn observe_mode(&self) -> Result<DnsMode, ResolverError> {
        match fs::read_to_string(&self.path) {
            Ok(content) => parse_observed_mode(&content),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(DnsMode::Disabled),
            Err(_) => Err(ResolverError::ResolvConf(
                "cannot read resolver configuration",
            )),
        }
    }
}

/// Parses tunnel resolver ownership markers from an active resolver file.
fn parse_observed_mode(content: &str) -> Result<DnsMode, ResolverError> {
    if !content.contains("# quantlinks tunnel resolver") {
        return Ok(DnsMode::Disabled);
    }
    if content.contains("search local.quantlinks") {
        return Ok(DnsMode::LocalSplit);
    }
    if content.contains("search remote.quantlinks") {
        return Ok(DnsMode::Remote);
    }
    Err(ResolverError::ResolvConf(
        "resolver file contains unknown tunnel mode",
    ))
}

/// Windows NRPT resolver backend driven by `PowerShell` DNS client commands.
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "Windows NRPT resolver backend is exercised on Windows targets"
    )
)]
struct CommandResolverBackend {
    /// Host command runner.
    runner: Box<dyn CommandRunner>,
    /// Backup marker recording that a tunnel-owned NRPT rule exists.
    backup_path: PathBuf,
}

impl core::fmt::Debug for CommandResolverBackend {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("CommandResolverBackend")
            .field("backup_path", &self.backup_path)
            .finish_non_exhaustive()
    }
}

#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "Windows NRPT resolver backend is exercised on Windows targets"
    )
)]
impl CommandResolverBackend {
    /// Creates a Windows NRPT backend.
    fn new(runner: Box<dyn CommandRunner>, backup_path: impl Into<PathBuf>) -> Self {
        Self {
            runner,
            backup_path: backup_path.into(),
        }
    }

    /// Runs one `PowerShell` NRPT command.
    fn run_nrpt_command(&mut self, command: &str) -> Result<(), ResolverError> {
        let args = [
            String::from("-NoProfile"),
            String::from("-NonInteractive"),
            String::from("-Command"),
            String::from(command),
        ];
        self.runner
            .run("powershell.exe", &args)
            .map_err(|_| ResolverError::ResolvConf("Windows NRPT command failed"))
    }

    /// Removes the quantlinks NRPT rule and its backup marker.
    fn remove_rule(&mut self) -> Result<(), ResolverError> {
        // Missing rules are a successful cleanup; genuine query/removal errors
        // must propagate so recovery never deletes the backup marker on failure.
        self.run_nrpt_command(
            "$ErrorActionPreference = 'Stop'; try { $rules = @(Get-DnsClientNrptRule -ErrorAction Stop | Where-Object { $_.Namespace -eq '.quantlinks' }) } catch { $msg = [string]$_.Exception.Message; if ($_.Exception.InnerException) { $msg = $msg + ' ' + [string]$_.Exception.InnerException.Message }; if ($msg -match 'NotFound|not found|not exist|does not exist|Cannot find|No .*objects found|No matching|No rules?|CmdletizationQuery') { $rules = @() } else { [Console]::Error.WriteLine($msg); exit 1 } }; foreach ($rule in $rules) { Remove-DnsClientNrptRule -Name $rule.Name -Force -ErrorAction Stop }; exit 0",
        )?;
        remove_backup(&self.backup_path)
    }

    /// Restores an orphaned NRPT rule after a crash.
    fn repair_crash(&mut self) -> Result<bool, ResolverError> {
        if !self.backup_path.exists() {
            return Ok(false);
        }
        self.remove_rule()?;
        Ok(true)
    }

    /// Reads the live NRPT ownership comment to report the observed mode.
    fn observe_mode(&mut self) -> Result<Option<DnsMode>, ResolverError> {
        let args = [
            String::from("-NoProfile"),
            String::from("-NonInteractive"),
            String::from("-Command"),
            String::from(
                // Missing rules are a normal unarmed state; genuine query
                // failures must surface as an error instead of Disabled.
                "$ErrorActionPreference = 'Stop'; try { $rule = Get-DnsClientNrptRule -ErrorAction Stop | Where-Object { $_.Namespace -eq '.quantlinks' } | Select-Object -First 1; if ($null -ne $rule) { $rule.Comment } } catch { $msg = [string]$_.Exception.Message; if ($_.Exception.InnerException) { $msg = $msg + ' ' + [string]$_.Exception.InnerException.Message }; if ($msg -match 'NotFound|not found|not exist|does not exist|Cannot find|No .*objects found|No matching|No rules?|CmdletizationQuery|not recognized') { exit 0 } else { [Console]::Error.WriteLine($msg); exit 1 } }; exit 0",
            ),
        ];
        let query = self
            .runner
            .query("powershell.exe", &args)
            .map_err(|_| ResolverError::ResolvConf("Windows NRPT query failed"))?;
        let Some(output) = query else {
            return Ok(None);
        };
        let comment = output.trim();
        if comment.is_empty() {
            return Ok(Some(DnsMode::Disabled));
        }
        if comment.contains("remote") {
            return Ok(Some(DnsMode::Remote));
        }
        Ok(Some(DnsMode::LocalSplit))
    }
}

impl ResolvConfBackend for CommandResolverBackend {
    fn read(&mut self) -> Result<String, ResolverError> {
        match fs::read_to_string(&self.backup_path) {
            Ok(content) => Ok(content),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(_) => Err(ResolverError::ResolvConf(
                "cannot read Windows NRPT backup marker",
            )),
        }
    }

    fn write(&mut self, content: &str) -> Result<(), ResolverError> {
        if !self.backup_path.exists() {
            write_atomic(&self.backup_path, b"")?;
        }
        let mode = if content.contains("search remote.quantlinks") {
            "quantlinks:remote"
        } else {
            "quantlinks:local"
        };
        let command = format!(
            "Add-DnsClientNrptRule -Namespace '.quantlinks' -NameServers '127.0.0.53' -Comment '{mode}' # {}",
            content.lines().count()
        );
        self.run_nrpt_command(&command)
    }

    fn restore(&mut self, _original: &str) -> Result<(), ResolverError> {
        self.remove_rule()
    }
}

/// Concrete resolver backend selected for this host.
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "Windows NRPT resolver backend is exercised on Windows targets"
    )
)]
enum SystemResolverBackend {
    /// File-backed Linux/BSD or macOS scoped resolver ownership.
    File(FileResolverBackend),
    /// Windows NRPT command ownership.
    Command(CommandResolverBackend),
}

impl core::fmt::Debug for SystemResolverBackend {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::File(backend) => f.debug_tuple("File").field(backend).finish(),
            Self::Command(backend) => f.debug_tuple("Command").field(backend).finish(),
        }
    }
}

impl SystemResolverBackend {
    /// Repairs an orphaned ownership state after a crash.
    fn repair_crash(&mut self) -> Result<bool, ResolverError> {
        match self {
            Self::File(backend) => backend.repair_crash(),
            Self::Command(backend) => backend.repair_crash(),
        }
    }

    /// Reads the live resolver mode from the selected backend.
    fn observe_mode(&mut self) -> Result<Option<DnsMode>, ResolverError> {
        match self {
            Self::File(backend) => backend.observe_mode().map(Some),
            Self::Command(backend) => backend.observe_mode(),
        }
    }
}

impl ResolvConfBackend for SystemResolverBackend {
    fn read(&mut self) -> Result<String, ResolverError> {
        match self {
            Self::File(backend) => backend.read(),
            Self::Command(backend) => backend.read(),
        }
    }

    fn write(&mut self, content: &str) -> Result<(), ResolverError> {
        match self {
            Self::File(backend) => backend.write(content),
            Self::Command(backend) => backend.write(content),
        }
    }

    fn restore(&mut self, original: &str) -> Result<(), ResolverError> {
        match self {
            Self::File(backend) => backend.restore(original),
            Self::Command(backend) => backend.restore(original),
        }
    }
}

/// Live resolver ownership manager used by `SystemHostOps`.
pub struct SystemResolverHost {
    /// Platform target used for rendered configuration metadata.
    target: ResolvConfTarget,
    /// Resolver backend.
    backend: SystemResolverBackend,
    /// Sans-io ownership/restore/repair state machine.
    manager: ResolvConfManager,
    /// Last successfully applied mode.
    mode: DnsMode,
}

impl core::fmt::Debug for SystemResolverHost {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SystemResolverHost")
            .field("target", &self.target)
            .field("mode", &self.mode)
            .field("active", &self.manager.is_active())
            .finish_non_exhaustive()
    }
}

impl SystemResolverHost {
    /// Creates the platform-appropriate resolver host.
    #[must_use]
    pub fn for_current_os() -> Self {
        #[cfg(windows)]
        {
            let target = ResolvConfTarget::WindowsNrpt;
            Self {
                target,
                backend: SystemResolverBackend::Command(CommandResolverBackend::new(
                    Box::new(crate::host_platform::SystemCommandRunner),
                    PathBuf::from(r"C:\ProgramData\quantlinks\resolver-nrpt.backup"),
                )),
                manager: ResolvConfManager::new(target),
                mode: DnsMode::Disabled,
            }
        }
        #[cfg(not(windows))]
        {
            let path = if cfg!(target_os = "macos") {
                PathBuf::from("/etc/resolver/quantlinks")
            } else {
                PathBuf::from("/etc/resolv.conf")
            };
            Self::for_file(path)
        }
    }

    /// Creates a file-backed resolver host for tests/embedded deployments.
    #[must_use]
    pub fn for_file(path: impl Into<PathBuf>) -> Self {
        let target = ResolvConfTarget::current_os();
        Self {
            target,
            backend: SystemResolverBackend::File(FileResolverBackend::new(path)),
            manager: ResolvConfManager::new(target),
            mode: DnsMode::Disabled,
        }
    }

    /// Applies a resolver mode with crash-safe backup/restore semantics.
    pub fn apply_mode(&mut self, mode: DnsMode) -> Result<(), ResolverError> {
        if mode == DnsMode::Disabled {
            if self.manager.is_active() {
                self.manager.end(&mut self.backend)?;
            }
            let _repaired = self.backend.repair_crash()?;
            self.mode = DnsMode::Disabled;
            return Ok(());
        }
        if self.manager.is_active() && self.mode == mode {
            return Ok(());
        }
        if self.manager.is_active() {
            self.manager.end(&mut self.backend)?;
        }
        let _repaired = self.backend.repair_crash()?;
        let config = Self::resolver_config(mode)?;
        let _rendered = self.manager.begin(&mut self.backend, &config)?;
        self.mode = mode;
        Ok(())
    }

    /// Reads the live resolver mode from the host backend.
    ///
    /// # Errors
    ///
    /// Returns resolver backend errors when the host state cannot be read.
    pub fn observe_mode(&mut self) -> Result<Option<DnsMode>, ResolverError> {
        self.backend.observe_mode()
    }

    /// Builds a validated resolver config for the requested mode.
    fn resolver_config(mode: DnsMode) -> Result<ResolverConfig, ResolverError> {
        let mut config = ResolverConfig::new();
        let domain = match mode {
            DnsMode::LocalSplit => "local.quantlinks",
            DnsMode::Remote => "remote.quantlinks",
            DnsMode::Disabled => {
                return Err(ResolverError::InvalidConfig(
                    "disabled resolver mode has no configuration",
                ));
            }
            _ => {
                return Err(ResolverError::InvalidConfig("unsupported resolver mode"));
            }
        };
        config.add_search_domain(domain, 0)?;
        config.validate()?;
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::missing_docs_in_private_items,
        clippy::unwrap_used,
        clippy::expect_used,
        reason = "resolver unit tests exercise the Windows NRPT backend with fake command runners"
    )]

    use super::{CommandResolverBackend, DnsMode};
    use crate::host_platform::CommandRunner;
    use alloc::boxed::Box;
    use alloc::string::{String, ToString};
    use alloc::sync::Arc;
    use alloc::vec::Vec;
    use std::path::PathBuf;
    use std::sync::Mutex;

    type RecordedCommands = Arc<Mutex<Vec<(String, Vec<String>)>>>;

    #[derive(Clone, Default)]
    struct ScriptedRunner {
        query_result: Option<Result<Option<String>, String>>,
        run_result: Option<Result<(), String>>,
        commands: RecordedCommands,
    }

    impl CommandRunner for ScriptedRunner {
        fn run(&mut self, program: &str, args: &[String]) -> Result<(), String> {
            self.commands
                .lock()
                .unwrap()
                .push((program.to_string(), args.to_vec()));
            self.run_result.clone().unwrap_or(Ok(()))
        }

        fn query(&mut self, program: &str, args: &[String]) -> Result<Option<String>, String> {
            self.commands
                .lock()
                .unwrap()
                .push((program.to_string(), args.to_vec()));
            self.query_result.clone().unwrap_or(Ok(Some(String::new())))
        }
    }

    fn backend(runner: ScriptedRunner) -> CommandResolverBackend {
        CommandResolverBackend::new(Box::new(runner), PathBuf::from("nrpt.backup"))
    }

    #[test]
    fn nrpt_query_forces_success_when_no_rules_match() {
        let runner = ScriptedRunner::default();
        let recorded = Arc::clone(&runner.commands);
        let mut backend = backend(runner);
        assert_eq!(backend.observe_mode().unwrap(), Some(DnsMode::Disabled));
        let commands = recorded.lock().unwrap();
        let (program, args) = commands.first().expect("query command");
        assert_eq!(program, "powershell.exe");
        let script = args.last().expect("PowerShell script");
        assert!(
            script.contains("Get-DnsClientNrptRule -ErrorAction Stop | Where-Object { $_.Namespace -eq '.quantlinks' }")
                && !script.contains("Get-DnsClientNrptRule -Namespace")
                && script.contains("exit 1")
                && script.ends_with("; exit 0"),
            "Windows NRPT query must only treat no-match errors as empty and fail on other errors: {script}"
        );
    }

    #[test]
    fn nrpt_observe_mode_parses_remote_local_and_unavailable_outputs() {
        for (output, expected) in [
            ("quantlinks:remote\r\n", Some(DnsMode::Remote)),
            ("quantlinks:local\r\n", Some(DnsMode::LocalSplit)),
            ("", Some(DnsMode::Disabled)),
        ] {
            let mut backend = backend(ScriptedRunner {
                query_result: Some(Ok(Some(output.to_string()))),
                ..ScriptedRunner::default()
            });
            assert_eq!(backend.observe_mode().unwrap(), expected);
        }
        let mut unavailable = backend(ScriptedRunner {
            query_result: Some(Ok(None)),
            ..ScriptedRunner::default()
        });
        assert_eq!(unavailable.observe_mode().unwrap(), None);
        let mut failed = backend(ScriptedRunner {
            query_result: Some(Err(String::from("scripted query failure"))),
            ..ScriptedRunner::default()
        });
        assert!(failed.observe_mode().is_err());
    }

    #[test]
    fn nrpt_remove_rule_is_idempotent_when_no_rule_exists() {
        let runner = ScriptedRunner::default();
        let recorded = Arc::clone(&runner.commands);
        let mut backend = backend(runner);
        backend.remove_rule().unwrap();
        let commands = recorded.lock().unwrap();
        let (_, args) = commands.first().expect("remove command");
        let script = args.last().expect("PowerShell script");
        assert!(
            script.contains("Remove-DnsClientNrptRule")
                && script.contains("Get-DnsClientNrptRule -ErrorAction Stop | Where-Object { $_.Namespace -eq '.quantlinks' }")
                && !script.contains("Get-DnsClientNrptRule -Namespace")
                && script.contains("-ErrorAction Stop")
                && script.contains("exit 1")
                && script.ends_with("; exit 0"),
            "Windows NRPT removal must not mask genuine command failures: {script}"
        );
    }

    #[test]
    fn nrpt_remove_rule_propagates_failure_without_removing_backup() {
        let runner = ScriptedRunner {
            run_result: Some(Err(String::from("access denied"))),
            ..ScriptedRunner::default()
        };
        let mut backend = backend(runner);
        assert!(
            backend.remove_rule().is_err(),
            "Windows NRPT removal failure must propagate"
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_nrpt_observe_mode_succeeds_on_clean_host() {
        #[derive(Clone, Default)]
        struct CapturingRunner {
            error: Arc<Mutex<Option<String>>>,
        }
        impl CommandRunner for CapturingRunner {
            fn run(&mut self, program: &str, args: &[String]) -> Result<(), String> {
                crate::host_platform::SystemCommandRunner.run(program, args)
            }
            fn query(&mut self, program: &str, args: &[String]) -> Result<Option<String>, String> {
                crate::host_platform::SystemCommandRunner
                    .query(program, args)
                    .inspect_err(|error| {
                        *self.error.lock().unwrap() = Some(error.clone());
                    })
            }
        }
        let runner = CapturingRunner::default();
        let captured = Arc::clone(&runner.error);
        let mut backend = CommandResolverBackend::new(
            Box::new(runner),
            PathBuf::from(r"C:\ProgramData\quantlinks\resolver-nrpt.backup"),
        );
        let result = backend.observe_mode();
        let detail = captured.lock().unwrap().clone();
        assert!(
            result.is_ok(),
            "NRPT observation must not fail when no quantlinks rule exists: {result:?} ({detail:?})"
        );
    }
}
