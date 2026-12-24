# Proposal

## Why

Users currently have to inspect or copy Kubernetes Secret values one key at a time inside `k8shh`. Adding interactive **TUI** export and import modals lets users snapshot the currently loaded secret to a file (JSON or `.env`) and merge a JSON or `.env` snapshot back into the working copy while staying inside `k8shh`'s safety model: nothing is ever written to the cluster until the user reviews and confirms the diff with Save (`s`), every import is undoable (`Ctrl+U`), and exporting warns before writing unignored secret files inside a git repository.

`k8shh` keeps its CLI surface minimal (TTY validation, `--version`, `--help`, and `--mock`), with export and import provided interactively inside the TUI using JSON and `.env` (POSIX single-quoted) formats.

## What Changes

- Keep CLI behavior minimal: `--version`, `--help`, `--mock`, and mandatory interactive stdout TTY validation (no headless `export`/`import` CLI subcommands and no YAML format support).
- Add **Export** modal inside the TUI (triggered by `E` (Shift+E) in `Browse` mode):
  - Exports the currently loaded secret's working copy (`state.entries`).
  - Defaults to **JSON** format with an option to switch to **`.env` (shell)** format inside the dialog.
  - Prompts for an output filename.
  - Requires explicit overwrite confirmation when the target file already exists.
  - Checks whether the target path is inside a git repository and not ignored (via `git check-ignore`), displaying a warning when exporting would risk committing secrets to git.
- Add **Import** modal inside the TUI (triggered by `I` (Shift+I) in `Browse` mode):
  - Prompts for an input filename with a lightweight directory autocomplete dropdown (`Tab` to complete, `Up`/`Down` to select), listing directories, `.json`, and `.env` / `.env.*` files.
  - Supports both **JSON** and **`.env` (POSIX single-quoted)** formats (no YAML), auto-detected from extension or content.
  - **Merges** imported entries into the current secret's in-memory working copy (`state.entries`), updating matching keys and adding missing keys while preserving existing keys (including binary keys) absent from the file.
  - Pushes a single undo snapshot so the entire import can be undone/redone with `Ctrl+U` / `Ctrl+R`, leaving the user in `Browse` mode to inspect diffs (`d`), edit further, or save via the existing `ConfirmSave` flow (`s`).
- Update `Help` modal and status bar mode badges (`EXPORT` / `IMPORT`).

## Capabilities

### New Capabilities

- `tui-secret-export-import`: Interactive TUI modals for exporting secrets to JSON (default) or `.env` (shell) with overwrite confirmation and git-ignore warning, and importing JSON or `.env` (POSIX single-quoted) secret files with filename autocomplete and merge-into-draft semantics.

### Modified Capabilities

- `cli-and-terminal-lifecycle`: Keep `CLI Flags and TTY Guard` strictly TTY-gated with `--version`/`--help` (no headless `export`/`import` subcommands) and document the new `E` (Shift+E) / `I` (Shift+I) shortcuts in `Global Shortcuts and Help Cheatsheet Modal`.

## Impact

- Formal spec (first task before any Rust changes): update and validate `spec/export_import.qnt` for the TUI export/import state machine (JSON & `.env` export, overwrite confirmation, git-ignore warning, JSON & `.env` import with merge semantics, undo/redo, and no-cluster-write-on-import invariants).
- Rust code (after Quint validation):
  - No changes needed to `src/main.rs` or `Cargo.toml`/`Cargo.lock`.
  - Add pure JSON and `.env` (POSIX single-quoted) serialization/parsing/validation, git-ignore check, and filename completion helpers.
  - Add `Mode::ExportModal`, `Mode::ImportModal`, `Action::ImportEntries`, keybindings `E`/`I` (Shift+E / Shift+I), modal rendering components, and `Help` modal entries.
- Tests: unit tests for JSON/`.env` serialization, POSIX single-quote parsing/escaping, validation, git-ignore check, autocomplete, and merge/undo reducer logic, plus app-level key handling and modal tests.
