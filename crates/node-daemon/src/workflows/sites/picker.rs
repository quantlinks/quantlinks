// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Native directory chooser for the daemon host.

use std::process::{Command, Output};

use super::rpc::{Res, fail};

const PROMPT: &str = "Choose a site directory";

/// Opens the host's native directory chooser and returns the selected path.
pub(crate) fn pick() -> Res<Option<String>> {
    #[cfg(target_os = "macos")]
    {
        pick_macos()
    }
    #[cfg(target_os = "windows")]
    {
        pick_windows()
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        pick_linux()
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(fail(
            "unavailable",
            "native directory selection is unavailable on this platform; enter a path manually",
        ))
    }
}

fn selected_path(stdout: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(stdout);
    let path = text.trim();
    (!path.is_empty()).then(|| path.to_owned())
}

fn failure_detail(output: &Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let detail = stderr.trim();
    if detail.is_empty() {
        format!("exited with status {}", output.status)
    } else {
        detail.to_owned()
    }
}

#[cfg(target_os = "macos")]
fn pick_macos() -> Res<Option<String>> {
    let script = format!("POSIX path of (choose folder with prompt \"{PROMPT}\")");
    let output = Command::new("osascript")
        .arg("-e")
        .arg(script)
        .output()
        .map_err(|error| {
            fail(
                "unavailable",
                format!("cannot open a directory chooser: {error}"),
            )
        })?;
    if output.status.success() {
        return Ok(selected_path(&output.stdout));
    }
    let stderr = String::from_utf8_lossy(&output.stderr).to_lowercase();
    if stderr.contains("user canceled") || stderr.contains("(-128)") {
        return Ok(None);
    }
    Err(fail(
        "unavailable",
        format!("the directory chooser failed: {}", failure_detail(&output)),
    ))
}

#[cfg(target_os = "windows")]
fn pick_windows() -> Res<Option<String>> {
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; \
         $dialog = New-Object System.Windows.Forms.FolderBrowserDialog; \
         $dialog.Description = '{PROMPT}'; \
         $dialog.ShowNewFolderButton = $false; \
         if ($dialog.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ \
           [Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
           [Console]::WriteLine($dialog.SelectedPath) \
         }}"
    );
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-STA", "-Command", &script])
        .output()
        .map_err(|error| {
            fail(
                "unavailable",
                format!("cannot open a directory chooser: {error}"),
            )
        })?;
    if !output.status.success() {
        return Err(fail(
            "unavailable",
            format!("the directory chooser failed: {}", failure_detail(&output)),
        ));
    }
    Ok(selected_path(&output.stdout))
}

#[cfg(all(unix, not(target_os = "macos")))]
const LINUX_CHOOSERS: &[(&str, &[&str])] = &[
    (
        "zenity",
        &[
            "--file-selection",
            "--directory",
            "--title=Choose a site directory",
        ],
    ),
    (
        "kdialog",
        &[
            "--getexistingdirectory",
            ".",
            "--title",
            "Choose a site directory",
        ],
    ),
    (
        "yad",
        &["--file", "--directory", "--title=Choose a site directory"],
    ),
    (
        "qarma",
        &[
            "--file-selection",
            "--directory",
            "--title=Choose a site directory",
        ],
    ),
];

#[cfg(all(unix, not(target_os = "macos")))]
fn pick_linux() -> Res<Option<String>> {
    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return Err(fail(
            "unavailable",
            "no graphical display is available for a directory chooser; enter a path manually",
        ));
    }
    let mut last_error = String::new();
    for &(program, args) in LINUX_CHOOSERS {
        match Command::new(program).args(args).output() {
            Ok(output) if output.status.success() => {
                return Ok(selected_path(&output.stdout));
            }
            Ok(output) => {
                let stderr = String::from_utf8_lossy(&output.stderr);
                if output.status.code() == Some(1) && stderr.trim().is_empty() {
                    return Ok(None);
                }
                last_error = format!("{program}: {}", failure_detail(&output));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                last_error = format!("{program}: {error}");
            }
        }
    }
    if last_error.is_empty() {
        Err(fail(
            "unavailable",
            "no directory chooser is available; install zenity or kdialog, or enter a path manually",
        ))
    } else {
        Err(fail(
            "unavailable",
            format!("the directory chooser failed: {last_error}"),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_path_trims_dialog_output() {
        assert_eq!(
            selected_path(b"  /srv/site/\r\n"),
            Some(String::from("/srv/site/"))
        );
        assert_eq!(selected_path(b"\n"), None);
        assert_eq!(selected_path(b"   "), None);
    }
}
