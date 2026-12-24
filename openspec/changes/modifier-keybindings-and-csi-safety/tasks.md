# Tasks

## 1. Formal Specification (MUST Complete Before Any Rust Changes)

- [x] 1.1 Update `spec/export_import.qnt` for the `: f e` / `: f i` Action Menu triggers and any affected `Browse` mode transitions, and check `spec/k8shh.qnt` for any affected mode/keybinding transitions (`Mode::ActionMenu`, `Mode::Resize`).
- [x] 1.2 Validate `spec/export_import.qnt` (and `spec/k8shh.qnt` if modified) with Quint typecheck/verify before making any Rust edits.

## 2. Action Menu & Resize Mode

- [x] 2.1 Add `Mode::ActionMenu` (top-level + 5 groups: `f`, `s`, `b`, `e`, `v`) with `Bksp` to go back from a group and `Esc` to cancel, triggered by `:` in `Browse` mode.
- [x] 2.2 Implement the floating bottom which-key popup framed above the status bar showing available keys for the active menu level and `Bksp back · Esc cancel` hint.
- [x] 2.3 Wire all Action Menu subcommands:
  - `f`: `e` Export, `i` Import
  - `s`: `s` Save, `r` Reload, `x` Reset local edits, `d` Diff, `u` Undo, `R` Redo
  - `b`: `k` Key history, `a` All backups
  - `e`: `a` Add, `n` Rename, `y` Copy, `v` View, `d` Delete
  - `v`: `m` Cycle masking, `t` Theme selector, `r` Resize mode, `?` Help
- [x] 2.4 Add `Mode::Resize` entered via `: v r` with a clear resize bar/indicator in the status bar/overlay; handle `←`/`h` (shrink) and `→`/`l` (grow) column split, and `Enter`/`Esc` to return to `Browse`.

## 3. Browse Direct Keys, BackupModal & UI Updates

- [x] 3.1 Update `src/app.rs` global shortcuts: `Ctrl+T` for theme selector, `Alt+h`/`Alt+H`/`˙` for mask cycling, `?` for Help; remove bare `T`/`t` and bare `H`.
- [x] 3.2 Update `src/app.rs` `Browse` direct keys: `Ctrl+S` (save), `Ctrl+U` (undo), `Ctrl+R` (redo), `Ctrl+Q`/`Ctrl+C` (quit), `b` (key history), `a` (add), `d` (diff), `Delete`/`Backspace` (delete), `v` (view), `y` (copy), `n`/`F2`/`Shift+Enter` (rename), `/` (filter), `?` (help), `:` (Action Menu).
- [x] 3.3 Remove dedicated Reload shortcut (reload is `: s r` only), remove bare `B`, `H`, `[`, `]`, and guard all bare letter keys (`h`, `j`, `k`, `l`, `b`, `a`, `d`, `v`, `y`, `n`) with `!CONTROL && !ALT`.
- [x] 3.4 Update `src/components/backup_modal.rs` to remove bare `B` and keep `Alt+Shift+B` (`ı`) when switching from `Key` scope to `Overall` scope.
- [x] 3.5 Update `src/components/help_modal.rs`, `src/components/status_bar.rs`, and user-facing hints/error messages (including HTTP 409 conflict reload hint referencing `: s r`, masked diff notice, and import completion status message).

## 4. Tests & Verification

- [x] 4.1 Update existing keybinding tests in `src/app.rs`, `src/components/backup_modal.rs`, and `src/components/select_list.rs`.
- [x] 4.2 Add unit tests verifying:
  - Opening `:` Action Menu, navigating into each of the 5 groups (`f`, `s`, `b`, `e`, `v`), pressing `Bksp` to go back, `Esc` to cancel, and triggering every subcommand.
  - Entering `Mode::Resize` via `: v r`, resizing with `←`/`→`/`h`/`l`, and exiting with `Enter`/`Esc`.
  - Direct safe `Browse` keys (`Ctrl+S`, `Ctrl+T`, `Ctrl+U`, `Ctrl+R`, `b`, `a`, `d`, `Delete`/`Backspace`, `v`, `y`, `n`/`F2`/`Shift+Enter`, `Alt+h`/`Alt+H`/`˙`, `/`, `?`).
  - Bare `B`, `H`, `[`, `]` do NOT trigger actions in `Browse` mode, and bare `B` does NOT switch scope in `BackupModal`.
  - No dedicated key triggers Reload outside `: s r`.
  - Bare letter keys are ignored when `CONTROL` or `ALT` is held.
- [x] 4.3 Run `cargo test --locked` and verify all tests pass cleanly.
