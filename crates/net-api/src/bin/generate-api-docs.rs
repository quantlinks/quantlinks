//! Prints the generated API reference markdown to stdout.

#[allow(
    clippy::print_stdout,
    reason = "documentation generator writes markdown to stdout"
)]
fn main() {
    print!("{}", net_api::docs::reference_markdown());
}
