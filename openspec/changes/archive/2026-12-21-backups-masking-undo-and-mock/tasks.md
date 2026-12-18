# Tasks

## 1. Masking, Undo, and Clipboard Utilities

- [x] 1.1 Implement `src/util/mask.rs` (`Smart`, `Reveal`, `HideAll`, JSON/URI/key/value rules) and unit tests.
- [x] 1.2 Implement `src/util/undo.rs` (`UndoStack`, cap 200, dedup) and `src/util/clipboard.rs` (OSC 52).

## 2. Backups and Mock Cluster

- [x] 2.1 Implement `src/k8s/backups.rs`, `read_secret_backups`, and `src/components/backup_modal.rs`.
- [x] 2.2 Implement `src/k8s/mock.rs` and `--mock` CLI flag.

## 3. UI Enhancements and E2E Tests

- [x] 3.1 Implement `key_diff_modal.rs`, `help_modal.rs`, global shortcuts (`Ctrl+Q`/`Ctrl+C`, `?`, `T`, `Alt+h`), and `ValueModal` origin-aware `Esc` / JSON validation / `HideAll` guard.
- [x] 3.2 Add `tests/e2e.rs` covering startup masking, filtering, JSON validation, backups, help scroll, fuzzing, and recorded regressions; remove remaining TypeScript files.
