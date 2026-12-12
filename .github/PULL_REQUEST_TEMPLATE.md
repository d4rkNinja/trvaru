## What changed

Describe the user-visible behavior and why this approach is appropriate.

## Security impact

Describe affected trust boundaries, secret-handling paths, dependency direction,
and failure behavior. Write `None` only when the change cannot affect them.

## Verification

`scripts/verify-foundation.sh` runs the full local single-package gate. CI
(`.github/workflows/ci.yml`) additionally runs the pipeline checks below on
every pull request. If the foundation script is not used, run the equivalent
commands individually.

- [ ] `cargo fmt --all -- --check`
- [ ] `python3 -B scripts/check-module-boundaries.py`
- [ ] `python3 -B scripts/check-docs.py`
- [ ] `python3 -B scripts/check-ui-anti-slop.py`
- [ ] `python3 -B scripts/check-versions.py`
- [ ] `python3 -B scripts/check-branding.py`
- [ ] `python3 -B scripts/check-workflows.py`
- [ ] `python3 -B scripts/check-desktop-ipc-parity.py`
- [ ] `cargo check --locked --all-targets`
- [ ] `cargo clippy --locked --all-targets -- -D warnings`
- [ ] `cargo test --locked` (or `cargo nextest run` where installed)
- [ ] `cargo build --locked --release`
- [ ] `npm --prefix desktop/frontend ci`
- [ ] `npm --prefix desktop/frontend run typecheck`
- [ ] `npm --prefix desktop/frontend run lint`
- [ ] `npm --prefix desktop/frontend run test`
- [ ] `npm --prefix desktop/frontend run build`
- [ ] `cargo audit --file Cargo.lock`
- [ ] `cargo deny --locked check all`
- [ ] New behavior has positive and negative/adversarial tests
- [ ] Real MongoDB/keychain/platform integration gates ran when the change affects them
- [ ] No real secrets or secret-bearing logs are included
- [ ] Documentation, packaging, platform-support, and implementation-status claims are limited to verified behavior
