# Tasks

## 1. Quint Formal Specification (Must Complete Before Any Rust Changes)

- [x] 1.1 Update `spec/export_import.qnt` for the TUI export/import state machine: `ExportModal` (`json` default / `dotenv`, filename entry, overwrite confirmation, git-ignore warning), `ImportModal` (`json` and POSIX single-quoted `dotenv` validation, autocomplete navigation, merge-into-draft semantics preserving absent and binary keys, single-step undo/redo), and core safety invariants (no cluster write on export/import, no overwrite without confirmation, no state/undo mutation on invalid or no-op import, lossless JSON and `.env` round-trip).
- [x] 1.2 Validate `spec/export_import.qnt` with `quint typecheck spec/export_import.qnt` and `quint run spec/export_import.qnt --invariant=allInvariants --max-samples=2000 --max-steps=20` (must pass before starting Section 2).

## 2. Core Export, Import, Git-Ignore, and Autocomplete Helpers

- [x] 2.1 Create `src/k8s/export_import.rs` with JSON lossless envelope serialization/parsing (`stringData` + optional Base64 `data`, strict validation of blank/duplicate keys and invalid Base64), `.env` (shell) export with POSIX single-quote escaping (`'\''`) and binary-entry skip tracking, format auto-detection (`.json` vs `.env`/`.env.*` or content sniff), and strict POSIX `.env` parsing (comments/blanks skipped, strict `KEY=VALUE`, unquoted and single-quoted values including multiline and `'\''` escapes, line-numbered error reporting, blank/duplicate key rejection, no YAML).
- [x] 2.2 Add a git exposure check helper that checks whether a target path (or its nearest existing ancestor inside a git working tree) is ignored by `git check-ignore`, returning a clean status (`Ignored`, `NotIgnored`, `NotInRepo`).
- [x] 2.3 Add a filename autocomplete helper (`dir_prefix` / `name_prefix` split, `~/` expansion, `std::fs::read_dir` filtering with dotfiles opt-in and directories / `.json` / `.env` / `.env.*` inclusion, directories-first sorting, 50-match cap, graceful error fallback).

## 3. TUI State Machine, Keybindings, and Modals

- [x] 3.1 Extend `src/state/store.rs` with `Mode::ExportModal`, `Mode::ImportModal`, and `Action::ImportEntries { entries }` implementing merge-into-draft semantics (update matching keys preserving `id`/`original_key`, add new keys resolving `original_key` against `state.original`, preserve absent keys including binary entries, push a single undo snapshot only when effective changes exist).
- [x] 3.2 Build `src/components/export_modal.rs` (`JSON` default / `.env (shell)` toggle, `TextFieldState` filename input, live git-ignore warning banner, binary-skip notice for `.env`, inline overwrite confirmation step) and `src/components/import_modal.rs` (`TextFieldState` filename input, 6-row autocomplete dropdown, inline validation errors).
- [x] 3.3 Wire `E` (Shift+E, export) and `I` (Shift+I, import) in `src/app.rs` (`Browse` mode in both `Toolbar` and `List` focus, matching the existing uppercase Shift-letter convention `B`/`H`/`T` with no conflict with `Ctrl+E`, `Tab`, or lowercase `e`), modal rendering overlays, status bar labels (`EXPORT` / `IMPORT`), and `Help` modal entries (`src/components/help_modal.rs`).

## 4. Verification

- [x] 4.1 Add unit tests for JSON serialization/parsing, `.env` POSIX single-quote escaping/parsing (including multiline, `'\''`, comments, blanks, malformed lines, unclosed quotes, duplicate/blank keys, binary skip handling, and JSON/`.env` round-trip no-op), format detection, git-ignore check, filename autocomplete (including `.json` and `.env`/`.env.*`), and `Action::ImportEntries` merge/undo/no-op behavior.
- [x] 4.2 Add app-level tests covering `E`/`I` (Shift+E / Shift+I) keybindings (ensuring `Tab` still toggles focus in `Browse`), no-secret guards, format toggle default extension switch, overwrite confirm/decline, git-ignore warning display, autocomplete `Tab`/`Up`/`Down`/`Enter`, JSON and `.env` merge-into-draft + `Ctrl+U`/`Ctrl+R`, and non-TTY CLI failure / unknown subcommand rejection.
- [x] 4.3 Run `cargo test`, `cargo clippy --all-targets`, and `cargo fmt --check`.
