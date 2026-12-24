# Proposal

## Why

Holding arrow keys rapidly in `k8shh` can deliver split ANSI CSI escape sequences (`ESC [ B` for Down Arrow, `ESC [ H` for Home, `ESC [ ...` for every arrow/Home/End key) whose trailing bytes are interpreted as bare key events by the terminal. Because `Browse` mode (and `BackupModal`) previously bound bare single letters and brackets—specifically `B` (overall backups), `H` (cycle masking), and `[` (resize NAME column)—rapid navigation could accidentally trigger destructive or distracting actions such as opening the Backup modal, cycling secret masking, or resizing columns.

Switching `Browse` action shortcuts to require `Ctrl` or `Alt` modifiers eliminates ANSI split-escape traps while keeping navigation and ergonomics intact across macOS and Linux.

## What Changes

- Migrate all `Browse` mode action shortcuts off bare letters and `[` onto conflict-free `Ctrl` or `Alt` modifier bindings (keeping `Ctrl+Q`/`Ctrl+C`, `Ctrl+U`/`Ctrl+R`, `Ctrl+D`, `/`, `?`, and navigation keys unchanged).
- Remove bare `B`, `H`, and `[` triggers from `Browse` mode, and remove bare `B` from `BackupModal` (`backup_modal.rs`), replacing them with `Alt+Shift+B` (with macOS `⌥⇧B` = `ı` fallback), `Alt+h` (with macOS `⌥h` = `˙` fallback), and `Alt+[` / `<`.
- Support macOS Option-composed characters (`ß`, `®`, `∫`, `ı`, `˙`, `å`, `∂`, `√`) as fallbacks for `Alt+<key>` shortcuts when Option-as-Meta is disabled in the terminal.
- Guard vim navigation keys (`h`, `j`, `k`, `l`) in `Browse` mode with `!CONTROL && !ALT` so modifier shortcuts never trigger list or toolbar movement.
- Update the global theme selector shortcut from bare `T` to `Ctrl+T` so it cannot be triggered by stray CSI bytes or unshifted/shifted bare letters.
- Respect shell/readline/terminal builtins (`Ctrl+A`, `Ctrl+E`, `Ctrl+B`, `Ctrl+F`, `Ctrl+P`, `Ctrl+N`, `Ctrl+K`, `Ctrl+U`, `Ctrl+W`, `Ctrl+R`, `Ctrl+C`, `Ctrl+Z`, `Ctrl+S`, `Ctrl+Q`, `Ctrl+I`/`Tab`, `Ctrl+M`/`Enter`, `Ctrl+J`, `Ctrl+H`, `Ctrl+[`/`Esc`, `Ctrl+\`) and macOS OS/Cocoa builtins (`Ctrl+Space`, `Ctrl+Arrow`, and `Option` dead keys `⌥e`, `⌥i`, `⌥u`, `⌥n`, ``⌥` ``).
- Update status bar legends, `Help` modal cheatsheet, toolbar/error hints (including the HTTP 409 conflict reload hint), and tests to reflect the new keymap.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `secret-browsing-and-inline-editing`: Require modifier keys for list actions (`Ctrl+T`, `Ctrl+Y`, `Ctrl+X`, `Alt+a`, `Alt+d`, `Alt+n` / `Shift+Enter` / `F2`, `Alt+[` / `Alt+]` or `<` / `>`), drop bare `[`, and guard vim `h`/`j`/`k`/`l` with `!CONTROL && !ALT`.
- `tui-secret-export-import`: Rebind Export from bare `E` to `Ctrl+O` and Import from bare `I` to `Ctrl+G`.
- `backup-history-and-restore`: Rebind key-scoped backups from bare `b` to `Alt+b` (`∫`) and overall backups from bare `B` to `Alt+Shift+B` (`ı`) in both `Browse` mode and `BackupModal`.
- `secret-masking`: Remove bare `H` fallback for cycling mask mode; retain `Alt+h` (`˙`).
- `configuration-persistence-and-theming`: Rebind opening the theme selector from bare `T` / `t` to `Ctrl+T`.
- `cli-and-terminal-lifecycle`: Update `Help` modal cheatsheet, global theme shortcut (`Ctrl+T`), and status bar keybind legends to match the modifier-based keymap.
- `value-editor-modal`: Rebind opening `ValueModal` in `View` mode from `Browse` from bare `v` to `Ctrl+V` (with `Alt+v` / `√` fallback).
- `safe-save-and-rollout-restart`: Update the HTTP 409 conflict reload guidance to reference `Alt+r` (`⌥r`).

## Impact

- Formal spec (first task before any Rust changes): update and validate `spec/export_import.qnt` (and check `spec/k8shh.qnt` for any affected keybinding references or transitions).
- Rust code (after Quint validation):
  - `src/app.rs`: global `Ctrl+T`, `Browse` key handler, macOS Option fallback matching, `!CONTROL && !ALT` guards on vim `h/j/k/l`, status/error hints.
  - `src/components/backup_modal.rs`: replace bare `B` with `Alt+Shift+B` (`ı`) for switching to `Overall` scope.
  - `src/components/help_modal.rs`: update keybinding cheatsheet text.
  - `src/components/status_bar.rs`: update OS-aware `Browse` keybind legend.
  - `src/components/select_list.rs`: update theme picker test if it references `T`.
- Tests: update existing unit/integration key-handling tests across `src/app.rs`, `src/components/backup_modal.rs`, and `src/components/select_list.rs`, and add regression tests verifying bare `B`, `H`, `[`, `E`, `I`, `T`, `b`, `s`, `r`, `a`, `n`, `d`, `v`, `y`, `x` do not trigger actions in `Browse` mode.
