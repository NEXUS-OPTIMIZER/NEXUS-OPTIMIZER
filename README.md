# NEXUS OPTIMIZER

Minimal desktop system information and diagnostics app for Windows 10 LTSC x64.

## Current status — v0.1.0

- Read-only Windows / hardware scan (Windows edition/build, CPU, visible RAM, GPU, last boot).
- Manual GitHub Releases update check.
- No registry, service, network, driver, or power-plan changes are made.

## Build locally

Install the stable Rust toolchain from https://rustup.rs/ and the Microsoft C++ Build Tools (Desktop development with C++ workload).

```powershell
cargo run --release
cargo build --release
```

The executable is created at `target\release\nexus-optimizer.exe`.

## Safety

NEXUS is being developed with a conservative approach: diagnostic first, then explicit opt-in changes with clear explanations and rollback where practical. Do not run untrusted builds. The update checker currently reports a release and links to GitHub; it does not silently replace the running executable.

## Releases

Push a version tag such as `v0.1.0` to trigger the Windows build workflow. GitHub Actions will attach the executable and a SHA-256 checksum to the release.
