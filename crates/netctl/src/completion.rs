// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Shell completion generation driven by the CLI command coverage table.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use crate::command::{COMMAND_SPECS, Shell};

/// Generates a completion script for a shell from [`COMMAND_SPECS`].
#[must_use]
pub fn generate(shell: Shell) -> String {
    let mut words = Vec::new();
    for spec in COMMAND_SPECS {
        if let Some(first) = spec.command.split_whitespace().next()
            && !words.contains(&first)
        {
            words.push(first);
        }
    }
    words.sort_unstable();
    let joined = words.join(" ");
    match shell {
        Shell::Bash => format!(
            "# bash completion for netctl\n_netctl_complete() {{\n  local cur=\"${{COMP_WORDS[COMP_CWORD]}}\"\n  COMPREPLY=( $(compgen -W \"{joined}\" -- \"$cur\") )\n}}\ncomplete -F _netctl_complete netctl\n"
        ),
        Shell::Zsh => format!(
            "#compdef netctl\n_netctl() {{\n  local -a commands\n  commands=({joined})\n  _arguments '1:command:($commands)' '*::arg:->args'\n}}\ncompdef _netctl netctl\n"
        ),
        Shell::Fish => {
            let mut script = String::from("# fish completion for netctl\n");
            for word in &words {
                let _written = writeln!(
                    script,
                    "complete -c netctl -f -n '__fish_use_subcommand' -a '{word}'"
                );
            }
            script
        }
        Shell::PowerShell => format!(
            "# PowerShell completion for netctl\nRegister-ArgumentCompleter -Native -CommandName netctl -ScriptBlock {{\n  param($wordToComplete, $commandAst, $cursorPosition)\n  '{joined}'.Split(' ') | Where-Object {{ $_ -like \"$wordToComplete*\" }} | ForEach-Object {{ [System.Management.Automation.CompletionResult]::new($_, $_, 'ParameterValue', $_) }}\n}}\n"
        ),
    }
}
