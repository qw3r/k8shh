# Proposal

## Why

With the Rust/Ratatui core in place, `k8shh` v3.0.0 adds critical safety and usability features: smart secret masking, companion `-backup` history browsing and restore, list/modal undo/redo, OSC 52 clipboard copy, per-key diffing, a Help overlay, origin-aware `ValueModal` navigation with JSON validation, and an offline `--mock` cluster with E2E tests.

## What Changes

- Add `secret-masking`, `backup-history-and-restore`, and `mock-cluster-and-verification` capabilities.
- Extend `cli-and-terminal-lifecycle` with `Ctrl+Q`/`Ctrl+C`-only quitting, `?` Help modal, `T`, and `Alt+h`.
- Extend `secret-browsing-and-inline-editing` with 200-step list undo/redo, OSC 52 copy, and `KeyDiff` modal.
- Update `value-editor-modal` with origin-aware `Esc`, JSON validation and no-op preservation, modal undo/redo, and `HideAll` view protection.

## Capabilities

### New Capabilities

- `secret-masking`: `Smart`, `Reveal`, and `HideAll` display masking modes with recursive JSON masking, URI password redaction, sensitive key/value heuristics, and cross-view enforcement.
- `backup-history-and-restore`: Companion `<secret>-backup` Secret loading and parsing, key-scoped and overall backup browsing, diff/inspect modes, backup search, OSC 52 copy, and staged local restoration.
- `mock-cluster-and-verification`: Built-in offline `--mock` cluster fixtures and behaviors, plus the verification contract for E2E, fuzz, and regression testing.

### Modified Capabilities

- `cli-and-terminal-lifecycle`: Add global shortcuts (`Ctrl+Q`/`Ctrl+C` only, `?` Help modal, `T`, `Alt+h`).
- `secret-browsing-and-inline-editing`: Add 200-step list undo/redo, OSC 52 clipboard copy, and per-key diff modal (`d`).
- `value-editor-modal`: Update sub-mode navigation for origin-aware `Esc`, JSON validation and no-op preservation, 200-step modal undo/redo, and add `HideAll` view protection.

## Impact

- Adds `src/util/mask.rs`, `src/util/undo.rs`, `src/util/clipboard.rs`, `src/k8s/backups.rs`, `src/k8s/mock.rs`, `src/components/backup_modal.rs`, `src/components/key_diff_modal.rs`, `src/components/help_modal.rs`, and `tests/e2e.rs`.
- Removes remaining legacy TypeScript source files.
