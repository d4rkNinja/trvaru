# ADR 0011 — Feature-gated desktop dependencies in the single package

**Status:** accepted

## Context

Trvaru ships two entry points from one Cargo package (ADR 0010): the console CLI/TUI `trvaru` and the windowed `trvaru-desktop`. The desktop entry point is the only consumer of Tauri, `rfd`, `tauri-plugin-opener`, and `tauri-plugin-updater`, but those crates were unconditional dependencies of the package. On Linux they pull GTK/WebKitGTK into the build and link requirements of every binary, so a server that only needs the terminal CLI still had to install desktop libraries.

AGENTS.md forbids splitting the project into a workspace or a second package, so the separation must be expressed as Cargo features within the existing package.

## Decision

- Add a `desktop` Cargo feature, enabled by default, that enables the optional `tauri`, `rfd`, `tauri-plugin-opener`, and `tauri-plugin-updater` dependencies.
- Keep `arboard` and `ratatui` unconditional: they are CLI/TUI dependencies, not desktop-only.
- `custom-protocol` implies `desktop` and adds `tauri/custom-protocol`, so Tauri's production asset protocol can never be selected without the desktop surface.
- Gate the Tauri-backed IPC modules under `src/infrastructure/ipc/` and the `TauriDesktopLauncher` composition in `src/bootstrap.rs` on the feature. The feature-independent IPC channel types remain always compiled.
- `build.rs` runs Tauri codegen only when `CARGO_FEATURE_DESKTOP` is set; a CLI-only build needs neither `desktop/tauri.conf.json` nor `desktop/frontend/dist`.
- Release CLI archives are built with `--no-default-features`; desktop bundles keep the default feature set.
- `trvaru desktop` is hidden from help in a CLI-only build and fails with the existing typed "desktop launcher is not composed" error rather than pretending to launch.
- CI adds a headless Ubuntu job that installs no GTK/WebKit packages, builds the CLI with `--no-default-features`, and runs `scripts/ci/headless-cli-smoke.sh` (`--version`, `ldd` linkage assertion, `init`, `add`/`ls`/`get`, and a second `init` that must report an existing installation).

## Consequences

- The terminal binary's dependency graph contains no Tauri, Wry, WebKit, or `rfd` crates, so server installs need no desktop libraries.
- Desktop builds are unchanged by default; omitting `--no-default-features` produces the previous full build rather than a broken one.
- The single-package rule is preserved: features express optional capability, not a second engine or package.
- `tauri-build` remains an unconditional build dependency because Cargo cannot feature-gate build dependencies; its codegen, configuration parsing, and capability generation only run for desktop builds.
- Tests keep the non-optional `tauri` dev-dependency (test runtime); it does not affect the normal CLI dependency graph.
- Code behind the feature must keep compiling in both configurations; default-feature `cargo check --all-targets` and the CLI-only build are both required gates.

## Evidence

- Windows (this branch): `cargo build --locked --bin trvaru --no-default-features` succeeds; `cargo tree --no-default-features -e normal` contains no `tauri`, `wry`, `webkit`, or `rfd` entries; `cargo check --locked --all-targets` (default features) and Clippy pass.
- Linux linkage evidence comes from the `headless-cli` CI job on `ubuntu-24.04`; it cannot be established from a Windows host.
