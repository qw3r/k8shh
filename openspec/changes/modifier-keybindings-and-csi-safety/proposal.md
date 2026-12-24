# Proposal

## Why

Holding arrow keys rapidly in `k8shh` can deliver split ANSI CSI escape sequences (`ESC [ B` for Down Arrow, `ESC [ H` for Home, `ESC [ ...` for every arrow/Home/End key) whose trailing bytes are interpreted as bare key events by the terminal. Because `Browse` mode (and `BackupModal`) previously bound bare uppercase letters and brackets—specifically `B` (overall backups), `H` (cycle masking), and `[` / `]` (resize NAME column)—rapid navigation could accidentally trigger destructive or distracting actions such as opening the Backup modal, cycling secret masking, or resizing columns.

Replacing those traps and crowded modifier-only bindings with a **k9s-style `:` (colon) which-key action menu (`Mode::ActionMenu`)**, an interactive **Resize mode (`Mode::Resize`)**, and **simple ANSI-safe direct list keys** eliminates split-escape traps while keeping the interface ergonomic, discoverable, and easy to remember across macOS and Linux.

## What Changes

- Add a floating bottom **k9s-style `:` (colon) which-key action menu (`Mode::ActionMenu`)** framed above the status bar with `Bksp` to go back from a group and `Esc` to cancel, organized into five groups:
  - `f` File: `e` Export, `i` Import
  - `s` Secret / Cluster: `s` Save, `r` Reload *(subcommand only — no dedicated shortcut)*, `x` Reset local edits, `d` Diff selected key, `u` Undo, `R` Redo
  - `b` Backups / History: `k` Key history, `a` All backups for loaded secret
  - `e` Entry: `a` Add entry, `n` Rename key, `y` Copy value (OSC 52), `v` View value modal, `d` Delete entry
  - `v` View & Display: `m` Cycle masking, `t` Theme selector, `r` Enter Resize mode, `?` Help cheatsheet
- Add an interactive **Resize mode (`Mode::Resize`)** entered via `: v r`, showing a clear resize indicator in the status bar/overlay where `←`/`→` (and `h`/`l`) shrink/grow the `NAME`/`VALUE` column split and `Enter`/`Esc` exits back to `Browse`.
- Keep **ANSI-safe direct keys** in `Browse` mode:
  - `Ctrl` keys: `Ctrl+S` (save — works in raw mode with `IXON` disabled by crossterm), `Ctrl+T` (theme selector), `Ctrl+U` (undo), `Ctrl+R` (redo), `Ctrl+Q`/`Ctrl+C` (quit).
  - Simple safe list keys: `:` (Action Menu), `b` (lowercase key history), `a` (add), `d` (diff), `Delete`/`Backspace` (delete — fast & undoable via `Ctrl+U`), `v` (view), `y` (copy), `n`/`F2`/`Shift+Enter` (rename), `/` (filter), `?` (help), `Alt+h`/`Alt+H`/`˙` (cycle masking).
  - Navigation: `↑`/`↓`/`j`/`k`, `←`/`→`/`h`/`l`, `PgUp`/`PgDn`/`Home`/`End`, `Tab`, `Enter`, `Shift+Enter`/`F2`, `Esc`.
- **No dedicated shortcut for Reload** — `: s r` only.
- Remove bare ANSI trap keys: bare `B` (in both `Browse` and `BackupModal` — `BackupModal` keeps `Alt+Shift+B` / `ı`), bare `H`, bare `[`, and bare `]`.
- Guard all bare letter keys in `Browse` mode with `!CONTROL && !ALT` so modifier shortcuts never trigger list or toolbar movement/actions.
- Update status bar legends, `Help` modal cheatsheet, toolbar/error hints (including the HTTP 409 conflict reload hint referencing `: s r`), and tests to match the new design.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `secret-browsing-and-inline-editing`: Add `:` Action Menu (`Mode::ActionMenu`), interactive `Resize` mode (`Mode::Resize` via `: v r`), simple safe direct keys (`Ctrl+S`, `Ctrl+T`, `Ctrl+U`, `Ctrl+R`, `a`, `d`, `Delete`/`Backspace`, `y`, `n`/`F2`/`Shift+Enter`, `:`), remove bare `[`/`]`/`B`/`H`, remove dedicated Reload shortcut (`: s r` only), and guard bare letters with `!CONTROL && !ALT`.
- `tui-secret-export-import`: Open Export via `: f e` and Import via `: f i` from the Action Menu (no bare `E`/`I` or `Ctrl+O`/`Ctrl+G` required).
- `backup-history-and-restore`: Keep lowercase `b` (and `: b k`) for key-scoped backups; open overall backups via `: b a` (or toolbar `Backups`). Remove bare `B` from both `Browse` and `BackupModal` (`BackupModal` retains `Alt+Shift+B` / `ı`).
- `secret-masking`: Cycle masking via `: v m` or `Alt+h` / `Alt+H` / `˙`; remove bare `H`.
- `configuration-persistence-and-theming`: Open theme selector via `Ctrl+T` or `: v t`; remove bare `T` / `t`.
- `cli-and-terminal-lifecycle`: Update `Help` modal cheatsheet, global theme shortcut (`Ctrl+T`), Action Menu entry point (`:`), and status bar keybind legends to match the new keymap.
- `value-editor-modal`: Open `ValueModal` in `View` mode from `Browse` via `v` or `: e v`.
- `safe-save-and-rollout-restart`: Update the HTTP 409 conflict reload guidance to reference `: s r` (and keep `Ctrl+S` / `: s s` for save).

## Impact

- Formal spec (first task before any Rust changes): update and validate `spec/export_import.qnt` (for `: f e` / `: f i` triggers) and check `spec/k8shh.qnt` for any affected mode/keybinding transitions (`ActionMenu`, `Resize`).
- Rust code (after Quint validation):
  - `src/app.rs`: add `Mode::ActionMenu` (with top-level and group sub-states) and `Mode::Resize`; update global `Ctrl+T`, `Browse` key handler (`Ctrl+S`, simple safe keys, `!CONTROL && !ALT` guards, remove bare `B`/`H`/`[`/`]`, remove dedicated Reload key), and status/error hints.
  - `src/components/action_menu.rs` (or equivalent overlay module): render the floating bottom k9s-style which-key popup framed above the status bar.
  - `src/components/backup_modal.rs`: remove bare `B` and retain `Alt+Shift+B` (`ı`) for switching to `Overall` scope.
  - `src/components/help_modal.rs`: update keybinding cheatsheet text to document `:`, all 5 groups, `Resize` mode, and safe direct keys.
  - `src/components/status_bar.rs`: update `Browse` keybind legend and render the `Mode::Resize` indicator/bar.
  - `src/components/select_list.rs`: update theme picker test references if needed.
- Tests: update existing key-handling tests and add regression tests verifying Action Menu groups/navigation, Resize mode entry/adjust/exit, safe direct keys, and that bare `B`, `H`, `[`, `]` do not trigger actions in `Browse` (and bare `B` does not switch scope in `BackupModal`).
