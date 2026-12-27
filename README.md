# FairVerity

**0.1.0 · MIT · local development preview**

Add file integrity checks and advisory movement review to a game without a kernel driver. The Rust library exposes a C interface for native and managed integrations. It has no system-wide process or memory scanner.

## Build and run on Linux

Install stable Rust with Cargo and a C/C++ toolchain. From this repository's root:

```sh
cargo build --locked
cargo test --locked
cargo doc --no-deps
```

On Linux the debug shared library is `target/debug/libfairverity.so`. Use the [SDK instructions](docs/sdk.md) to run a native caller.

## Integration sequence

1. Keep the signing key outside the client. Authenticate the manifest with a public key from a trusted channel before checking the scoped game tree.
2. Keep independent validator state for each player. Supply timestamps and positions from the authoritative server and configure world units, sampling limits and legal movement exceptions.
3. Route reports to human review. Investigate lag, teleports, respawns and game-specific abilities. Never issue a permanent penalty from a statistical signal alone.
4. Restrict access to evidence, set a retention period and remove identifying data from exported examples.

The SDK is a library. It does not operate a hosted game service or enforce bans. Client-side checks cannot establish trust in a compromised client.

[Manifest and event core](docs/core.md) · [Server validator](docs/server.md) · [C ABI and engine examples](docs/sdk.md)

## Verify

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
```

See [CI](.github/workflows/ci.yml) for the clean build and dependency checks.

## Project information

[Roadmap](ROADMAP.md) · [Changes](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Community](CODE_OF_CONDUCT.md)

SPDX-License-Identifier: MIT

The project is distributed under the [full MIT license](LICENSE). See [third-party notices](docs/THIRD_PARTY.md) for dependency terms.
