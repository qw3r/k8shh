# Tasks

## 1. Formal Specification (MUST Complete Before Any Rust Changes)

- [x] 1.1 Inspect and update `spec/export_import.qnt` for the updated export/import triggers (`Ctrl+O` / `Ctrl+G`) and any affected `Browse` mode transitions, and check `spec/k8shh.qnt` for any bare keybinding references or affected state transitions.
- [x] 1.2 Validate `spec/export_import.qnt` (and `spec/k8shh.qnt` if modified) with Quint typecheck/verify before making any Rust edits.

## 2. Keybinding Implementation

- [x] 2.1 Update `src/app.rs` global shortcuts: rebind theme selector from bare `T` to `Ctrl+T`; keep `Alt+h` / `˙` for mask cycling and `?` for `Help`.
- [x] 2.2 Update `src/app.rs` `Browse` mode shortcuts to the approved modifier keymap (`Ctrl+O`, `Ctrl+G`, `Ctrl+Y`, `Ctrl+V` with `Alt+v`/`√`, `Ctrl+X`, `Alt+s`/`ß`, `Alt+r`/`®`, `Alt+b`/`∫`, `Alt+Shift+B`/`ı`, `Alt+a`/`å`, `Shift+Enter`/`F2`/`Alt+n`, `Alt+d`/`∂`, `Alt+[`/`Alt+]` or `<`/`>`).
- [x] 2.3 Remove bare `B`, `H`, `[`, `b` (Toolbar), `E`, `I`, `T`, `t`, `s`, `r`, `a`, `n`, `d`, `v`, `y`, `x` action triggers from `Browse` mode, and guard vim `h`/`j`/`k`/`l` with `!CONTROL && !ALT`.
- [x] 2.4 Update `src/components/backup_modal.rs` to replace bare `B` with `Alt+Shift+B` (`ı`) when switching from `Key` scope to `Overall` scope.
- [x] 2.5 Update `src/components/help_modal.rs`, `src/components/status_bar.rs`, and user-facing hints/error messages (including HTTP 409 conflict reload hint to `Alt+r` / `⌥r`, masked diff notice, and import completion status message).

## 3. Tests & Verification

- [x] 3.1 Update existing keybinding tests in `src/app.rs`, `src/components/backup_modal.rs`, and `src/components/select_list.rs`.
- [x] 3.2 Add unit tests verifying:
  - Every new `Ctrl`/`Alt` binding and macOS Option fallback (`ß`, `®`, `∫`, `ı`, `˙`, `å`, `∂`, `√`) triggers the expected action.
  - `Alt+Shift+B` (`Overall`) takes precedence over `Alt+b` (`Key`).
  - Bare `B`, `H`, `[`, `E`, `I`, `T`, `t`, `s`, `r`, `b`, `a`, `n`, `d`, `v`, `y`, `x` do NOT trigger actions in `Browse` mode, and bare `B` does NOT switch scope in `BackupModal`.
  - Vim `h`/`j`/`k`/`l` are ignored when `CONTROL` or `ALT` is held.
- [x] 3.3 Run `cargo test --locked` and verify all tests pass cleanly.
