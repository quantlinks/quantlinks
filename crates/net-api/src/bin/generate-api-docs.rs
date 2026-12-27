// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Prints the generated API reference markdown to stdout.

#[allow(
    clippy::print_stdout,
    reason = "documentation generator writes markdown to stdout"
)]
fn main() {
    print!("{}", net_api::docs::reference_markdown());
}
