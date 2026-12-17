# TUI guidelines

Stack: Ratatui + Crossterm over the shared Rust services. The TUI calls
`ProjectService`, `EnvironmentService`, `UsageService`, and `ExecutionService`
directly; it never spawns the CLI and never opens local HTTP.

## Structure

- Mode bar at the top: `[ Credentials ] [ Projects ]` plus a shared Usage
  indicator. Keys `1/2/3` switch; the active segment is marked with `>`.
- Main region: list pane + detail pane, or a single table when detail is
  contextual. One border level only.
- Status line above the hints: errors in `danger` with `!`, success neutral.
- Hint line: real keys only, context-specific, e.g. `Enter open  a add  / filter  ? help`.
- Dialogs are centered overlays with a title, fields, and explicit
  `Enter submit  Esc cancel`; multiline input uses a dedicated editor dialog.

## Keyboard model

- `j/k` or arrows move, `g/G` first/last, `Tab`/`Shift-Tab` cycle focus,
  `Enter` activate, `Esc` close/back, `/` filter, `?` help, `q` quit/back.
- Never overload a key with two meanings in the same context.
- Destructive actions require an explicit confirmation dialog naming the
  entity; `y` confirms only inside that dialog, never globally.
- Mode switching is presentation-only and must refuse to discard unsaved
  editor content; it never changes vault, profile, or authorization state.

## Rendering

- Minimum 80x24; degrade by hiding the detail pane, never by truncating keys.
  At short heights a workspace shows only the focused pane full-size rather
  than percentage-splitting into border-only strips: every pane in the focus
  order must render its title, the active selection, and at least one row.
- Measure all text with `unicode-width`; support CJK/emoji-width content from
  user data without breaking alignment.
- Credential Details metadata (name, description, created/updated dates,
  tags) wraps instead of truncating: the header grows to fit the wrapped
  rows up to half the pane, and any remainder scrolls with `Ctrl+J/K`
  (advertised in the Details hint at every width tier) without moving the
  field selection that plain `j/k` owns. Values stay masked; only the
  information layout changes.
- ASCII mode (`--ascii`): borders and markers fall back to `+ - |` and text.
- No-color mode: every state remains distinguishable through markers and words.
- Clear dialogs/overlays on resize and mode switch; no stale frames.
  The credential Details route and its selection are not overlays: closing
  or opening the split on resize preserves them (the narrow layout renders
  Details full-width from the same mode), while any reveal/palette overlay
  above Details is still dropped with its plaintext. A pending confirmation
  dialog is likewise preserved exactly as authored — action, lines, and
  scroll offset hold no geometry — and re-renders clamped at the new size;
  resizing never answers it. Dirty drafts (note editor, create form) also
  survive resize for the same reason.
- Redraw only on state change or input; avoid per-frame allocation in hot paths.

## Secret handling

- Values are masked by default; reveal is explicit and cleared on navigation,
  mode switch, dialog close, and resize.
- Never render a secret in a hint, title, log, or error message.
- Staged `.env`/variable buffers are dropped on workspace switch.

## Empty, error, loading

- Empty: one line explaining what would appear plus the create key.
- Error: cause + what remains possible (`r retry`, `Esc back`).
- Loading: a single status line; never a fabricated placeholder row.
- Verification states are mutually exclusive and explicit: authenticated
  success, structure-only check, not checked, and failure. A passive
  read-only inspection's disclaimer never appears as an unqualified warning
  beside an authenticated result; it belongs under technical details, and a
  later failure supersedes an older success receipt.
- A finished managed run pins its outcome and exit reason above the footer at
  every supported size; captured output scrolls in the remaining rows, and
  the builder state and an in-flight worker survive resizing.
