# FairVerity 0.1.0 · Local verification

## Scope

The library checks signed release manifests and scoped files, records signed evidence, applies review rules and checks server-timestamped movement. Temporal confirmation, allowed movement exceptions and risk decay feed operator reports. A C caller and Unity, Unreal and Godot integration sources demonstrate the interface.

**Stack** — Rust, Ed25519, SHA-256, C ABI, C, C#, C++ and GDScript.

[Source tree](../) · [Build prerequisites](../README.md) · [Tests](../tests/)

## Build and launch

From this repository root on Linux, with the prerequisites installed:

```sh
cargo build --locked
cc -std=c11 -Wall -Wextra -Werror -pedantic -Iinclude examples/simulate.c -Ltarget/debug -lfairverity -Wl,-rpath,'$ORIGIN/debug' -o target/fairverity-sim
./target/fairverity-sim
```

## Verification

The full run passed 26 Rust tests and three documentation examples. A repeat passed the 26 tests. The redundant documentation run was stopped under host I/O pressure. The C caller produced a confirmed speed flag and a risk score of 20 on the fifth sample.

Manifest and evidence tests, simulated movement, invalid input and ABI tests, Rust documentation examples and a C simulation linked to the actual shared library.

## Known limits

File confinement and evidence operations require Linux 5.6 or newer. ABI 1 exposes the default movement validator. The engine integrations have not been compiled in the corresponding engines. Risk thresholds need calibration for the target game. No automatic sanction is implemented.

## Next work

- [ ] Add game-specific inventory and action validators and calibrate statistical thresholds against labeled replay sets.
- [ ] Expand the C ABI to cover configuration, integrity checks and administrative reports. Automate engine builds against documented SDK versions.
- [ ] Review key rotation, crash recovery and independent checkpoint storage. Extend confined filesystem access beyond Linux.

## Publication status

Local source preview under [MIT](../LICENSE). The source tree includes
[dependency notices](THIRD_PARTY.md), contribution guidance and a CI workflow.
This record describes local testing. Check the Actions tab for hosted CI and
current dependency audit results. Version 0.1.0 is a development preview.
