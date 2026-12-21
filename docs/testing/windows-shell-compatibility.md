# Windows shell compatibility evidence (F01)

Native Windows evidence for CLI behavior under Windows PowerShell 5.1 and
`cmd.exe`. Statuses use the task vocabulary **Passed**, **Failed**,
**Blocked**, **Not Tested**.

Evidence date: 2026-12-13. Host: Windows (`win32 10.0.26300`), Windows
PowerShell 5.1.26100.10248, `cmd.exe`. Binary:
`target/debug/trvaru.exe` built with `cargo build --locked --bin trvaru` on
branch `fix/cli-beta-issues`. All vaults, config directories, key files,
recovery kits, and frame files were synthetic and isolated under
`target/trvaru-test-tmp/f01-compat/`; no real user vault was read or written.

## Scenario results

| # | Scenario | Shell | Command shape | Expected | Actual | Exit | Status |
|---|---|---|---|---|---|---|---|
| 1 | Vault path containing spaces: init and basic workflow (add/get masked/get reveal/ls) | PowerShell 5.1 | `trvaru init ... --data-file "<dir with spaces>/vault one.db"`; `trvaru add/get/ls --config-dir "<dir with spaces>/config dir"` | Paths accepted and workflow succeeds | Init JSON `completed`; add `saved:true`; masked get `[REDACTED]`; reveal printed the synthetic value; ls listed the name | 0 | Passed |
| 2a | Unicode credential name (argv) | PowerShell 5.1 | `trvaru add 'clé-秘密-ключ' --value-stdin ...` | Name preserved round trip | JSON response echoed the exact name; `ls` lists it | 0 | Passed |
| 2b | Unicode secret value via `--value-stdin` with default `$OutputEncoding` | PowerShell 5.1 | `@($pass,$value) -join "`n" \| trvaru ...` | Value preserved | Revealed `p?ssw?rd-??-?`: PowerShell 5.1 encodes native stdin as US-ASCII by default | 0 | Failed (shell artifact) |
| 2c | Unicode secret value with `$OutputEncoding = UTF8Encoding($false)` | PowerShell 5.1 | same frame, UTF-8 encoding | Value preserved | Revealed `pässwörd-秘密-Ω` | 0 | Passed |
| 3 | Quoted arguments through `trvaru run`: `with space`, `quote"inside`, `single'quote`, trailing space, empty string | PowerShell 5.1 launcher + PowerShell child | argv array built with standard Windows quoting; stdin from file | Child receives each argument byte-exact | `ARG[0..5]` matched every argument, including `quote"inside` and `<>`; `COUNT=6` | 0 | Passed |
| 3b | Spaced argument through `cmd /c echo` | PowerShell 5.1 launcher | `trvaru run ... -- cmd /c echo "hello world"` | Child sees one argument | `"hello world"` (cmd echo prints its own quotes) | 0 | Passed |
| 4a | Empty argument | PowerShell 5.1 launcher | `... -- child ""` | Empty argument delivered | `ARG[0]=<> COUNT=1` | 0 | Passed |
| 4b | Empty credential value via `--value-stdin` | PowerShell 5.1 | first frame passphrase, second frame empty | Documented validation decision | Rejected: `field text must be non-empty and within size bounds` | 2 | Passed (validation rejects empty required value) |
| 5a | Passphrase-first frames for add (`--value-stdin`) | PowerShell 5.1 / cmd.exe | passphrase frame then value frame | Accepted | Credential created | 0 | Passed |
| 5b | Passphrase-first frames for get | PowerShell 5.1 / cmd.exe | passphrase frame | Accepted | Value returned | 0 | Passed |
| 5c | Multiline value via `--values-stdin` JSON (`line1\nline2\nline3`) | PowerShell 5.1 | passphrase frame then one JSON frame | Multiline value stored | `credential field get mline-cred note --reveal` printed three lines; masked get reports `present` only | 0 | Passed |
| 6 | Environment variable delivery to a child | PowerShell 5.1 launcher | project environment `F01_SYNTHETIC`; child prints only a marker | Variable present | `ENV_PRESENT=True LENGTH=22` (value never printed) | 0 | Passed |
| 7a | Success exit code | cmd.exe | `trvaru has spaced-path-cred` | 0 | `true` | 0 | Passed |
| 7b | Usage errors | cmd.exe | missing `<name>`; unknown flag | 2 | clap usage message | 2 | Passed |
| 7c | Missing credential | cmd.exe | `trvaru get no-such-credential` | 11 | `The requested credential object was not found.` | 11 | Passed |
| 7d | Invalid configuration (unsafe destination) | cmd.exe | init with `--data-file` under an existing file; init with `--config-dir` pointing at a file | 14 | `INVALID_CONFIGURATION` JSON envelope for each | 14 | Passed |
| 7e | Revision conflict | PowerShell 5.1 launcher | six concurrent `add` mutations | 19 on losing writers | 4 of 6 lost: `The credential changed concurrently; retry the operation.`; 2 succeeded | 19 | Passed (superseded 2026-12-16: independent creates now serialize by bounded retry; see below) |
| 7h | Parallel independent creates | Direct process spawn (8 workers) | 48 `credential create --value-stdin` with unique names against one vault | All succeed; each persisted exactly once | 48/48 accepted; list shows all 48 names exactly once. Before the fix: 41/48 failed with `REVISION_CONFLICT` mislabeled as a per-credential change | 0 | Passed |
| 7f | Child exit propagation through `run` | PowerShell 5.1 launcher | child `cmd /c exit 0/7/255`, `powershell -Command exit 3` | Exact child code | 0, 7, 255, and 3 propagated exactly | child code | Passed |
| 7g | No second shell evaluation of arguments | PowerShell 5.1 launcher | child receives `$HOME`, `%PATH%`, `a&b`, `a\|b`, `a>b`, `a<b` | Arguments unchanged | All six printed unchanged by the child | 0 | Passed |
| 8 | Documented invocation forms under PowerShell | PowerShell 5.1 | `trvaru --help`, `init/add/get/ls/run` with `--` and quoted paths | Forms accepted | All accepted; no `&&` appears in documented examples, so the PowerShell `;` requirement is not a doc defect | 0 | Passed |

## Defect found and fixed

**PowerShell 5.1 prepends a UTF-8 BOM to native-command stdin.** On this host
PowerShell 5.1 wrote `EF BB BF` before the first piped frame
(`[Console]::OutputEncoding` is UTF-8 code page 65001). The first protected
frame therefore began with `\uFEFF` before the passphrase, producing
`Credential unlock authentication failed.` (exit 10) or
`master passphrase confirmation does not match` for `init`. Setting
`$OutputEncoding` did not remove the BOM; file redirection and `cmd.exe`
pipes did.

Fixed in `src/commands/init/frames.rs`: a single leading UTF-8 BOM is stripped
from the protected stdin stream before frames are split; a BOM inside a frame is
preserved. Regression tests `strips_leading_utf8_byte_order_mark` and
`preserves_byte_order_mark_inside_a_frame` cover both behaviors. After the
fix, the default PowerShell 5.1 pipeline unlocks and returns the value with
exit 0.

## Shell artifacts distinguished from Trvaru behavior

- **PowerShell 5.1 stdin encoding (US-ASCII default).** Non-ASCII secret
  values piped to a native command are replaced with `?` before Trvaru sees
  them. Set `$OutputEncoding = New-Object System.Text.UTF8Encoding($false)`
  for Unicode frames.
- **PowerShell 5.1 BOM on native stdin.** Handled by the fix above; file
  redirection or `cmd.exe` pipes avoid it on unpatched builds.
- **PowerShell 5.1 script-file encoding.** A UTF-8 `.ps1` without a BOM is
  read as ANSI, so Unicode literals inside a harness script are mangled. This
  affected one harness invocation only; inline commands and BOM-encoded scripts
  delivered the correct Unicode argv, which Trvaru preserved.
- **`cmd.exe` quoting.** Single quotes are not quoting in `cmd.exe`;
  `|`, `&`, `<`, and `>` remain operators even inside single quotes, and
  `\"` toggles quotes for cmd's own parser. Arguments containing quotes or
  metacharacters must be launched from PowerShell (argv array) or a quoted
  Windows argv line, not from an unquoted `cmd.exe` line.
- **PowerShell 5.1 has no `&&`.** Use `;` and check `$LASTEXITCODE`.

## Observations not changed

- Historical observation, superseded 2026-12-20: `add`/`get` help listed
  `--data-file`, `--key-file`, `--database`, and `--collection`, but the
  credential engine rejects explicit values with exit 2: routing comes from
  the datastore profile. This was never a shell-compatibility defect. The
  help mismatch was fixed later by hiding these compatibility flags on
  credential-engine routes while preserving the diagnostic; see the CLI
  contract and the Linux help regression. That later change is not a new
  Windows shell-compatibility verification.
- `trvaru init` re-run over the existing complete installation reported an
  inconsistent installation with exit 15 rather than exit 14; exit 14 was
  verified through unsafe `--data-file`/`--config-dir` destinations.
