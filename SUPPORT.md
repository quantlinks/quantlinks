# Getting help with quantlinks

quantlinks is a volunteer-run open-source project under active development.
Documentation is the fastest way to get
unstuck, [GitHub Discussions](https://github.com/quantlinks/quantlinks/discussions)
is the place to ask usage questions or discuss designs, and the issue tracker
is the place to report a bug or request a concrete feature.

## Read first

- **[Documentation site](https://quantlinks.github.io/quantlinks/)** — searchable
  and localized documentation.
- **[Quick start](docs/quickstart.md)** — install the app, complete guided
  setup, and send a first message.
- **[Two-node walkthrough](docs/two-node-tutorial.md)** — run two local nodes
  and deliver a first message in a few commands.
- **[Using the app](docs/app-guide.md)** — task-oriented desktop and web
  control-plane walkthrough.
- **[Troubleshooting](docs/troubleshooting.md)** — diagnostics, common startup
  and auth problems, and how to inspect host state safely.
- **[Limits and restrictions](docs/limits.md)** — what quantlinks does not yet
  support.

## Ask a question or report a problem

Use [GitHub Discussions](https://github.com/quantlinks/quantlinks/discussions)
for usage questions, troubleshooting help, design ideas, and general
community discussion. Discussions are searchable and can be linked by URL.

Report reproducible bugs and concrete feature requests through the
[issue chooser](https://github.com/quantlinks/quantlinks/issues/new/choose).
It includes templates for bug reports, feature/design proposals, and usage or
documentation questions. Helpful reports include:

- the version or commit you are running;
- your platform and how you obtained quantlinks (source checkout, package, or
  dev launcher);
- exact commands and expected vs. actual behavior;
- redacted logs or `netctl` JSON output where relevant.

Before posting, run the read-only diagnostics described in
[troubleshooting.md](docs/troubleshooting.md#first-line-diagnostics). Review
support bundles and logs before sharing and remove anything private.

**Never paste secrets into issues, chats, or logs**, including session files
(`netd-session.json`), `#token=...` URLs, bearer tokens, private keys, or
unredacted peer addresses. If you accidentally disclose a secret, treat it as
compromised and rotate it.

## Report a security vulnerability privately

Do not open a public issue, pull request, or discussion for a vulnerability.
Follow [SECURITY.md](SECURITY.md) and report it privately through GitHub
Security Advisories.

## Contributing

Contributions are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for the local
toolchain setup, DCO sign-off requirement, code and documentation requirements,
and the pre-commit checks.
