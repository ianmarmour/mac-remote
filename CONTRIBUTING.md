# Contributing to Mac Remote

Use [GitHub Issues](https://github.com/ianmarmour/mac-remote/issues) for reproducible bugs and feature requests. For setup help, start with [Support](https://mac-remote.app/#support). For a security issue, use the private email contact on that page.

## Report a bug

Include the app version, how you installed it, your macOS and tvOS versions, and your Apple TV model. Describe what you did, what you expected, and what happened. For volume issues, include how your speakers connect to the TV.

Keep pairing codes, settings files, and identifying network details out of public issues. A minimal reproduction with the simulated device is useful for connection problems.

## Work on the app

Install Xcode Command Line Tools and [rustup](https://rustup.rs/) on macOS. From the repository root, run `cargo run --locked --release -p mac-remote`. For a first change, see the [app module guide](crates/mac-remote/README.md) or the [Companion Link guide](crates/companion/README.md).

The following checks use the pinned toolchain. Unit tests and integration tests run without an Apple TV or signing credentials.

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --lib --bins --tests
RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps --document-private-items
```

## Test a change

- For remote controls, exercise both clicks and keyboard shortcuts. Include a screenshot or short recording for a visible change.
- For pairing or reconnection, add a case to the [session tests](crates/companion/tests/session.rs) or [controller tests](crates/mac-remote/tests/controller.rs).
- For compatibility changes, mention the Mac and Apple TV models you tested. Indicate which behavior you checked only with the simulator.

The [CI workflow](.github/workflows/ci.yml) also builds a universal app and checks it on macOS runners. Leave `packaging/smoke-test.sh` to a disposable Mac. It sends keyboard and pointer events, changes login and motion preferences, and captures the desktop.

Open a pull request against `main` with a short description of the behavior change and how you verified it. [Release signing](docs/releasing.md) runs separately from pull request checks.
