// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Per-user background service for a personal node: a launchd agent on
//! macOS, a systemd user unit on Linux, and a logon task on Windows.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::super::util::*;
use crate::error::DaemonError;
use crate::local::{LocalCall, LocalClient, LocalEndpoint, LocalRequest};
use crate::role::NodeRole;

pub(crate) const CAPTURED_LOG: &str = "netd.log";
const RECORD: &str = "user-service.json";
const USAGE: &str = "Usage: netd service <ensure|install|uninstall|start|stop|restart|status|render> --state-dir DIR [--role ROLE] [--autostart|--no-autostart] [--no-host-network]\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Manager {
    Launchd,
    Systemd,
    TaskScheduler,
}

impl Manager {
    fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Launchd
        } else if cfg!(windows) {
            Self::TaskScheduler
        } else {
            Self::Systemd
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Launchd => "launchd",
            Self::Systemd => "systemd",
            Self::TaskScheduler => "task_scheduler",
        }
    }
}

/// Whether `name` is a manager accepted by `netd --managed-by`.
#[must_use]
pub(crate) fn is_manager(name: &str) -> bool {
    matches!(name, "launchd" | "systemd" | "task_scheduler" | "detached")
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Record {
    autostart: bool,
    no_host_network: bool,
    installed: bool,
}

pub(crate) struct UserService {
    manager: Manager,
    role: NodeRole,
    exe: String,
    dir: PathBuf,
    dir_text: String,
    home: PathBuf,
    config_home: PathBuf,
    user: String,
    record: Record,
}

fn env(key: &str) -> Option<String> {
    std::env::var_os(key)
        .and_then(|value| value.into_string().ok())
        .filter(|value| !value.is_empty())
}

fn checked(path: &Path) -> WfResult<String> {
    let text = path
        .to_str()
        .ok_or_else(|| invalid("service paths must be valid UTF-8"))?;
    if text.chars().any(char::is_control) {
        return Err(invalid("service paths cannot contain control characters"));
    }
    Ok(text.to_owned())
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn unit_quote(text: &str) -> String {
    let escaped = text
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('%', "%%")
        .replace('$', "$$");
    format!("\"{escaped}\"")
}

fn windows_quote(text: &str) -> String {
    let trimmed = text.trim_end_matches('\\');
    let tail = "\\".repeat((text.len() - trimmed.len()) * 2);
    format!("\"{trimmed}{tail}\"")
}

fn run(program: &str, args: &[&str]) -> WfResult<String> {
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x0800_0000);
    }
    let output = command
        .output()
        .map_err(|error| unavailable(format!("cannot run {program}: {error}")))?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let detail = String::from_utf8_lossy(&output.stderr);
    let detail = if detail.trim().is_empty() {
        String::from_utf8_lossy(&output.stdout).into_owned()
    } else {
        detail.into_owned()
    };
    Err(unavailable(format!(
        "{program} {} failed: {}",
        args.first().copied().unwrap_or(""),
        detail.trim()
    )))
}

fn io(error: std::io::Error) -> DaemonError {
    storage(error.to_string())
}

fn write_plain(path: &Path, bytes: &[u8]) -> WfResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(io)?;
    }
    write_file(path, bytes)
}

impl UserService {
    pub(crate) fn for_current(role: NodeRole, dir: &Path) -> WfResult<Self> {
        let exe = std::env::current_exe().map_err(io)?;
        let dir = std::path::absolute(dir).map_err(io)?;
        let manager = Manager::current();
        let home = PathBuf::from(
            env(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                .ok_or_else(|| unavailable("the user's home directory is unknown"))?,
        );
        let config_home =
            env("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from);
        let user = if cfg!(windows) {
            let name = env("USERNAME").unwrap_or_default();
            match env("USERDOMAIN") {
                Some(domain) => format!("{domain}\\{name}"),
                None => name,
            }
        } else {
            String::new()
        };
        let record = read_file(&dir.join(RECORD), 4096)
            .ok()
            .flatten()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or(Record {
                autostart: true,
                ..Record::default()
            });
        Ok(Self {
            manager,
            role,
            exe: checked(&exe)?,
            dir_text: checked(&dir)?,
            dir,
            home,
            config_home,
            user,
            record,
        })
    }

    fn name(&self) -> String {
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for byte in self.dir_text.bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
        let id = format!("{}-{:08x}", self.role.key(), hash & 0xffff_ffff);
        match self.manager {
            Manager::Launchd => format!("org.quantlinks.personal.{id}"),
            Manager::Systemd => format!("quantlinks-personal-{id}.service"),
            Manager::TaskScheduler => format!("quantlinks-personal-{id}"),
        }
    }

    fn arguments(&self, manager: &str) -> Vec<String> {
        let mut args: Vec<String> = [
            "--role",
            self.role.key(),
            "--state-dir",
            &self.dir_text,
            "--managed-by",
            manager,
        ]
        .map(String::from)
        .to_vec();
        if self.record.no_host_network {
            args.push("--no-host-network".into());
        }
        args
    }

    fn definition_path(&self) -> PathBuf {
        let name = self.name();
        match self.manager {
            Manager::Launchd if self.record.autostart => self
                .home
                .join("Library/LaunchAgents")
                .join(format!("{name}.plist")),
            Manager::Launchd => self.dir.join(format!("{name}.plist")),
            Manager::Systemd => self.config_home.join("systemd/user").join(name),
            Manager::TaskScheduler => self.dir.join(format!("{name}.xml")),
        }
    }

    fn render(&self) -> String {
        let name = self.name();
        let log = self.dir.join(CAPTURED_LOG).to_string_lossy().into_owned();
        let args = self.arguments(self.manager.key());
        match self.manager {
            Manager::Launchd => {
                let argv: String = std::iter::once(&self.exe)
                    .chain(&args)
                    .map(|arg| format!("    <string>{}</string>\n", xml(arg)))
                    .collect();
                let log = xml(&log);
                format!(
                    r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{name}</string>
  <key>ProgramArguments</key>
  <array>
{argv}  </array>
  <key>WorkingDirectory</key>
  <string>{}</string>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <dict>
    <key>Crashed</key>
    <true/>
  </dict>
  <key>ThrottleInterval</key>
  <integer>10</integer>
  <key>ExitTimeOut</key>
  <integer>20</integer>
  <key>Umask</key>
  <integer>63</integer>
  <key>ProcessType</key>
  <string>Standard</string>
  <key>StandardOutPath</key>
  <string>{log}</string>
  <key>StandardErrorPath</key>
  <string>{log}</string>
</dict>
</plist>
"#,
                    xml(&self.dir_text)
                )
            }
            Manager::Systemd => {
                let argv = std::iter::once(&self.exe)
                    .chain(&args)
                    .map(|arg| unit_quote(arg))
                    .collect::<Vec<_>>()
                    .join(" ");
                format!(
                    "[Unit]\nDescription=quantlinks personal node\nAfter=network-online.target\nStartLimitIntervalSec=120\nStartLimitBurst=5\n\n[Service]\nType=simple\nExecStart={argv}\nWorkingDirectory={}\nRestart=on-abnormal\nRestartSec=5s\nTimeoutStopSec=20s\nUMask=0077\n\n[Install]\nWantedBy=default.target\n",
                    self.dir_text.replace('%', "%%")
                )
            }
            Manager::TaskScheduler => {
                let argv = std::iter::once(&self.exe)
                    .chain(&args)
                    .map(|arg| windows_quote(arg))
                    .collect::<Vec<_>>()
                    .join(" ");
                let user = xml(&self.user);
                let trigger = if self.record.autostart {
                    format!(
                        "<LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger>"
                    )
                } else {
                    String::new()
                };
                format!(
                    r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>quantlinks personal node</Description></RegistrationInfo>
  <Triggers>{trigger}</Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <RestartOnFailure><Interval>PT1M</Interval><Count>3</Count></RestartOnFailure>
  </Settings>
  <Actions Context="Author"><Exec><Command>conhost.exe</Command><Arguments>--headless {}</Arguments><WorkingDirectory>{}</WorkingDirectory></Exec></Actions>
</Task>
"#,
                    xml(&argv),
                    xml(&self.dir_text)
                )
            }
        }
    }

    fn save(&self) -> WfResult<()> {
        let bytes =
            serde_json::to_vec(&self.record).map_err(|_| storage("cannot encode record"))?;
        write_file(&self.dir.join(RECORD), &bytes)
    }

    fn domain(&self) -> WfResult<String> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt as _;
            fs::create_dir_all(&self.dir).map_err(io)?;
            let uid = fs::metadata(&self.dir).map_err(io)?.uid();
            Ok(format!("gui/{uid}"))
        }
        #[cfg(not(unix))]
        {
            Err(unavailable("launchd is not available"))
        }
    }

    fn launchctl(args: &[&str]) -> WfResult<String> {
        run("/bin/launchctl", args)
    }

    fn systemctl(args: &[&str]) -> WfResult<String> {
        let mut all = vec!["--user"];
        all.extend_from_slice(args);
        run("systemctl", &all)
    }

    fn write_definition(&self) -> WfResult<bool> {
        let path = self.definition_path();
        let text = self.render();
        let bytes: Vec<u8> = if self.manager == Manager::TaskScheduler {
            [0xff, 0xfe]
                .into_iter()
                .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
                .collect()
        } else {
            text.into_bytes()
        };
        if fs::read(&path).is_ok_and(|old| old == bytes) {
            return Ok(false);
        }
        write_plain(&path, &bytes)?;
        Ok(true)
    }

    fn register(&self) -> WfResult<()> {
        let name = self.name();
        match self.manager {
            Manager::Launchd => {
                let stale = self.other_plist();
                remove_file(&stale);
                Ok(())
            }
            Manager::Systemd => {
                Self::systemctl(&["daemon-reload"])?;
                let verb = if self.record.autostart {
                    "enable"
                } else {
                    "disable"
                };
                Self::systemctl(&[verb, &name]).map(drop)
            }
            Manager::TaskScheduler => {
                let path = checked(&self.definition_path())?;
                run(
                    "schtasks.exe",
                    &["/Create", "/F", "/TN", &name, "/XML", &path],
                )
                .map(drop)
            }
        }
    }

    fn other_plist(&self) -> PathBuf {
        let file = format!("{}.plist", self.name());
        if self.record.autostart {
            self.dir.join(file)
        } else {
            self.home.join("Library/LaunchAgents").join(file)
        }
    }

    fn install(&mut self) -> WfResult<bool> {
        fs::create_dir_all(&self.dir).map_err(io)?;
        let changed = self.write_definition()?;
        if changed || !self.record.installed {
            self.register()?;
        }
        self.record.installed = true;
        self.save()?;
        Ok(changed)
    }

    pub(crate) fn set_autostart(&mut self, enabled: bool) -> WfResult<()> {
        self.record.autostart = enabled;
        self.write_definition()?;
        self.register()?;
        self.save()
    }

    fn installed(&self) -> bool {
        self.record.installed && self.definition_path().exists()
    }

    pub(crate) fn describe(&self) -> Value {
        json!({
            "manager": self.manager.key(),
            "name": self.name(),
            "installed": self.installed(),
            "autostart": self.record.autostart,
            "definition": self.definition_path().to_string_lossy(),
        })
    }

    fn call(&self, operation: &str) -> Option<Value> {
        let bytes = fs::read(self.dir.join("netd-session.json")).ok()?;
        let session: Value = serde_json::from_slice(&bytes).ok()?;
        let token = session.get("bearer_token")?.as_str()?;
        let chain: Vec<u8> = serde_json::from_value(session.get("admin_chain")?.clone()).ok()?;
        let endpoint = LocalEndpoint::for_state_dir(&self.dir, self.role.key());
        let request = LocalRequest::new(
            token,
            LocalCall::WorkflowCall {
                session_chain: chain,
                operation: operation.into(),
                args_json: "{}".into(),
                payload: Vec::new(),
                idempotency_key: random_id().ok()?,
            },
        );
        let response = LocalClient::call(&endpoint, &request).ok()?;
        if !response.ok {
            return None;
        }
        let outer: Value = serde_json::from_str(&response.result_json).ok()?;
        serde_json::from_str(outer.get("result_json")?.as_str()?).ok()
    }

    fn lock_held(&self) -> bool {
        let path = self.dir.join("netd.lock");
        path.exists()
            && matches!(
                crate::journal::InstanceLock::acquire(path),
                Err(DaemonError::AlreadyRunning(_))
            )
    }

    fn running(&self) -> Option<Value> {
        self.call("lifecycle.status")
    }

    fn wait_ready(&self) -> WfResult<Value> {
        for _ in 0..150 {
            if let Some(status) = self.running() {
                return Ok(status);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err(unavailable(format!(
            "the node did not become ready within 15 seconds; see {}",
            self.dir.join(CAPTURED_LOG).display()
        )))
    }

    fn wait_stopped(&self) -> bool {
        for _ in 0..150 {
            if !self.lock_held() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    }

    fn start(&self) -> WfResult<Value> {
        if let Some(status) = self.running() {
            return Ok(status);
        }
        let name = self.name();
        match self.manager {
            Manager::Launchd => {
                let domain = self.domain()?;
                let target = format!("{domain}/{name}");
                if Self::launchctl(&["print", &target]).is_ok() {
                    Self::launchctl(&["kickstart", &target])?;
                } else {
                    Self::launchctl(&["bootstrap", &domain, &checked(&self.definition_path())?])?;
                }
            }
            Manager::Systemd => {
                drop(Self::systemctl(&["reset-failed", &name]));
                Self::systemctl(&["start", &name])?;
            }
            Manager::TaskScheduler => {
                run("schtasks.exe", &["/Run", "/TN", &name])?;
            }
        }
        self.wait_ready()
    }

    fn unload(&self) {
        let name = self.name();
        match self.manager {
            Manager::Launchd => {
                if let Ok(domain) = self.domain() {
                    drop(Self::launchctl(&["bootout", &format!("{domain}/{name}")]));
                }
            }
            Manager::Systemd => drop(Self::systemctl(&["stop", &name])),
            Manager::TaskScheduler => {
                if self.lock_held() {
                    drop(run("schtasks.exe", &["/End", "/TN", &name]));
                }
            }
        }
    }

    fn stop(&self) -> WfResult<Value> {
        let report = self.call("lifecycle.shutdown").unwrap_or(Value::Null);
        if !report.is_null() {
            self.wait_stopped();
        }
        if self.installed() {
            self.unload();
        }
        if !self.wait_stopped() {
            return Err(missing("the node is still running"));
        }
        Ok(report)
    }

    fn uninstall(&mut self) -> WfResult<()> {
        self.stop()?;
        let name = self.name();
        match self.manager {
            Manager::Launchd => remove_file(&self.other_plist()),
            Manager::Systemd => drop(Self::systemctl(&["disable", &name])),
            Manager::TaskScheduler => {
                if self.record.installed {
                    run("schtasks.exe", &["/Delete", "/F", "/TN", &name])?;
                }
            }
        }
        remove_file(&self.definition_path());
        if self.manager == Manager::Systemd {
            drop(Self::systemctl(&["daemon-reload"]));
        }
        self.record.installed = false;
        self.save()
    }

    /// Starts an unsupervised background process when no service manager is
    /// usable, for example in a container without a systemd user session.
    fn start_detached(&self) -> WfResult<Value> {
        let mut options = fs::OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let log = options.open(self.dir.join(CAPTURED_LOG)).map_err(io)?;
        let mut command = Command::new(&self.exe);
        command
            .args(self.arguments("detached"))
            .current_dir(&self.dir)
            .stdin(Stdio::null())
            .stdout(log.try_clone().map_err(io)?)
            .stderr(log);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt as _;
            command.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
            command.creation_flags(0x0000_0008 | 0x0000_0200);
        }
        let mut child = command.spawn().map_err(io)?;
        for _ in 0..150 {
            if let Some(status) = child.try_wait().map_err(io)? {
                return Err(missing(format!(
                    "the node exited during startup ({status}); see {}",
                    self.dir.join(CAPTURED_LOG).display()
                )));
            }
            if let Some(status) = self.running() {
                return Ok(status);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        drop(child.kill());
        drop(child.wait());
        Err(unavailable(
            "the node did not become ready within 15 seconds",
        ))
    }

    /// Attaches to a running node or starts one, preferring the OS manager.
    fn ensure(&mut self) -> WfResult<Value> {
        if let Some(status) = self.running() {
            let stale = status.get("version").and_then(Value::as_str)
                != Some(env!("CARGO_PKG_VERSION"))
                && status.get("managed_by").and_then(Value::as_str) == Some(self.manager.key());
            if !stale {
                return Ok(json!({ "started": false, "node": status, "service": self.describe() }));
            }
            self.stop()?;
        }
        fs::create_dir_all(&self.dir).map_err(io)?;
        let managed = self.install().and_then(|changed| {
            if changed {
                self.unload();
            }
            self.start()
        });
        match managed {
            Ok(status) => {
                Ok(json!({ "started": true, "node": status, "service": self.describe() }))
            }
            Err(error) => {
                if self.lock_held() {
                    let status = self.wait_ready()?;
                    return Ok(
                        json!({ "started": false, "node": status, "service": self.describe() }),
                    );
                }
                self.unload();
                let status = self.start_detached()?;
                Ok(json!({
                    "started": true,
                    "node": status,
                    "service": self.describe(),
                    "warning": error.to_string(),
                }))
            }
        }
    }
}

/// Runs `netd service ...` and returns JSON for standard output.
///
/// # Errors
///
/// Returns usage, service manager, and startup errors.
pub(crate) fn run_cli(args: &[String]) -> Result<String, DaemonError> {
    let mut args = args.iter();
    let verb = args.next().map_or("help", String::as_str);
    if matches!(verb, "help" | "--help" | "-h") {
        return Ok(USAGE.into());
    }
    let mut role = NodeRole::Desktop;
    let mut dir = None;
    let mut autostart = None;
    let mut no_host = false;
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| DaemonError::InvalidConfig(format!("{arg} requires a value")))
        };
        match arg.as_str() {
            "--state-dir" => dir = Some(PathBuf::from(value()?)),
            "--role" => role = NodeRole::parse(value()?)?,
            "--autostart" => autostart = Some(true),
            "--no-autostart" => autostart = Some(false),
            "--no-host-network" => no_host = true,
            other => {
                return Err(DaemonError::InvalidConfig(format!(
                    "unknown argument {other}"
                )));
            }
        }
    }
    let dir = dir.ok_or_else(|| DaemonError::InvalidConfig("--state-dir is required".into()))?;
    let mut service = UserService::for_current(role, &dir)?;
    if let Some(enabled) = autostart {
        service.record.autostart = enabled;
    }
    if no_host {
        service.record.no_host_network = true;
    }
    let out = match verb {
        "render" => return Ok(service.render()),
        "ensure" => service.ensure()?,
        "install" => {
            service.install()?;
            service.describe()
        }
        "uninstall" => {
            service.uninstall()?;
            service.describe()
        }
        "start" => {
            if !service.installed() {
                return Err(missing("the service is not installed"));
            }
            service.start()?
        }
        "stop" => json!({ "stopped": true, "report": service.stop()? }),
        "restart" => {
            if !service.installed() {
                return Err(missing("the service is not installed"));
            }
            service.stop()?;
            service.start()?
        }
        "status" => {
            let node = service.running();
            json!({ "running": node.is_some(), "node": node, "service": service.describe() })
        }
        other => {
            return Err(DaemonError::InvalidConfig(format!(
                "unknown service command {other}"
            )));
        }
    };
    Ok(out.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(manager: Manager) -> UserService {
        UserService {
            manager,
            role: NodeRole::Desktop,
            exe: "/opt/q & l/netd".into(),
            dir: "/home/u/100% state".into(),
            dir_text: "/home/u/100% state".into(),
            home: "/home/u".into(),
            config_home: "/home/u/.config".into(),
            user: "PC\\u".into(),
            record: Record {
                autostart: true,
                ..Record::default()
            },
        }
    }

    #[test]
    fn definitions_escape_paths_and_honor_autostart() {
        let mut mac = sample(Manager::Launchd);
        let plist = mac.render();
        assert!(plist.contains("/opt/q &amp; l/netd"));
        assert!(plist.contains("<string>launchd</string>"));
        assert!(
            mac.definition_path()
                .starts_with("/home/u/Library/LaunchAgents")
        );
        mac.record.autostart = false;
        assert!(mac.definition_path().starts_with("/home/u/100% state"));

        let unit = sample(Manager::Systemd).render();
        assert!(unit.contains("\"/home/u/100%% state\""));
        assert!(unit.contains("WantedBy=default.target"));

        let mut win = sample(Manager::TaskScheduler);
        assert!(win.render().contains("<LogonTrigger>"));
        assert!(win.render().contains("&quot;/opt/q &amp; l/netd&quot;"));
        win.record.autostart = false;
        assert!(!win.render().contains("<LogonTrigger>"));
    }
}
