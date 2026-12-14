# Desktop updater verification matrix

Status: **implementation present, end-to-end evidence not yet collected.** Do not
describe the updater as fixed or verified until the rows below carry evidence
from the named platform.

## What must be proven

A signed install from version A to version B, followed by a restart, a version
readback, and reopening the same synthetic vault. A feed that returns valid JSON
is not sufficient evidence; neither is a unit test of URL selection.

## Prerequisites

- Two signed desktop builds, A (installed) and B (feed), on the same channel,
  built with the release signing key held only in CI secrets.
- The B manifest published to the channel feed with every signed artifact URL
  publicly reachable.
- A disposable synthetic vault with at least one credential and one project
  environment, created on A and reopened on B.
- Native hosts: Windows x86_64, macOS (aarch64 or x86_64), Linux x86_64.
  The updater supports AppImage, deb, and rpm on Linux, NSIS and MSI on
  Windows, and the app bundle on macOS. The manifest entry must match the
  installed bundle type exactly.

## Per-platform procedure

1. Install signed A. Record OS, architecture, package kind, version, and the
   updater feed reported by status.
2. Create the synthetic vault and record non-secret identifiers and a known
   credential/project value.
3. Exercise all four check paths: startup, periodic (temporarily shorten the
   interval in a test build or advance timers), Settings → Check for updates,
   and the application menu. Confirm every path reports the same channel feed.
4. Confirm B is offered, its signature is verified, and installation still
   requires explicit confirmation.
5. Install B, allow the restart, and read back the running version as B.
6. Reopen the same synthetic vault and verify the credential and project data.
7. Point the resolver at the other channel's feed and confirm it is ignored.
8. Point at an older manifest and confirm the feed gate refuses the rollback.

## Evidence record

| Platform | Package kind | A → B | Startup | Periodic | Settings | App menu | Signature | Restart | Version readback | Vault reopened | Result |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Windows x86_64 | NSIS | - | - | - | - | - | - | - | - | - | Not run |
| Windows x86_64 | MSI | - | - | - | - | - | - | - | - | - | Not run |
| macOS | app bundle | - | - | - | - | - | - | - | - | - | Not run |
| Linux x86_64 | AppImage | - | - | - | - | - | - | - | - | - | Not run |
| Linux x86_64 | deb | - | - | - | - | - | - | - | - | - | Not run |
| Linux x86_64 | rpm | - | - | - | - | - | - | - | - | - | Not run |

## What was verified locally

- Rust resolver unit tests: Beta versions select only the Beta feed, Stable
  versions select only the Stable feed, and a missing channel feed fails
  closed.
- Python feed-gate tests: channel derivation, SemVer ordering, rejection of
  non-GitHub URLs and malformed signatures, refusal to move a feed backwards,
  refusal to replace same-version content, and refusal to publish when an
  artifact URL is unreachable.
- Frontend tests for honest failure display and installer-format selection:
  a Debian install never accepts AppImage bytes, a matching Debian package is
  offered, and an NSIS install never accepts MSI bytes.
- Installer-format tooling tests: the manifest gate rejects generic platform
  keys and any bundle-type/URL substitution.

These are preconditions, not the signed install proof.
