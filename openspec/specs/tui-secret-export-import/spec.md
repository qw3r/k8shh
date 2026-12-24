# tui-secret-export-import Specification

## Purpose
Defines interactive TUI export and import modals for Kubernetes secrets, supporting lossless JSON and `.env` (shell) export with overwrite confirmation and secure file permissions, plus JSON and `.env` import with merge/replace modes, binary handling, and conflict preview.

## Requirements

### Requirement: TUI Export Modal with JSON and .env Formats
The TUI SHALL provide an Export modal opened with `E` (Shift+E) in `Browse` mode (when a secret is loaded) that exports the current working copy (`state.entries`) to a user-specified file in **JSON** format (default) or optional **`.env` (shell)** format.

#### Scenario: Opening Export modal from Browse mode
- **WHEN** a secret is loaded and the user presses `E` (Shift+E) in `Browse` mode (in either `Toolbar` or `List` focus)
- **THEN** the `ExportModal` opens with format defaulting to `JSON` and filename pre-populated from the current secret name (e.g. `<secret>.json`)
- **WHEN** no secret is loaded and the user presses `E` (Shift+E)
- **THEN** the modal does not open and status reads `"No secret loaded to export."`

#### Scenario: Exporting lossless JSON (default)
- **WHEN** the user exports in `JSON` format to a valid path
- **THEN** UTF-8 non-NUL entries are written under `stringData` as plain strings in sorted key order
- **AND** binary entries (invalid UTF-8 or containing NUL bytes) are written under `data` as standard Base64 strings in sorted key order
- **AND** `data` is omitted when there are no binary entries, and an empty secret serializes as `{"stringData": {}}`

#### Scenario: Toggling format to .env (shell)
- **WHEN** the user toggles the format selector in `ExportModal` from `JSON` to `.env (shell)`
- **THEN** the format updates to `.env` and a default trailing `.json` extension in the filename switches to `.env`
- **AND** text entries are written as sorted `KEY=VALUE` lines with POSIX single-quote escaping when values contain spaces, newlines, quotes, or shell metacharacters
- **AND** binary entries are skipped with a notice in the modal and their skipped count reported in the completion status message

#### Scenario: Invalid keys or empty path block export
- **WHEN** the target filename is blank, points to an existing directory, or the working copy contains blank or duplicate trimmed keys
- **THEN** export is blocked with an inline error inside `ExportModal` and no file is written

### Requirement: Export Overwrite Confirmation
When the target file already exists on disk as a regular file, `ExportModal` MUST request explicit confirmation before overwriting it.

#### Scenario: Confirming overwrite replaces existing file
- **WHEN** the user submits a filename that already exists and confirms overwrite (`y` or `Enter`)
- **THEN** the file is overwritten, `ExportModal` closes, and a success status message is displayed

#### Scenario: Declining overwrite preserves existing file
- **WHEN** the user submits a filename that already exists and declines overwrite (`n` or `Esc`)
- **THEN** the existing file is NOT modified and the user returns to editing the filename inside `ExportModal`

### Requirement: Export Git-Ignore Warning
When exporting to a path located inside a git working tree that is NOT ignored by git, `ExportModal` SHALL display a prominent warning message without blocking the user from proceeding.

#### Scenario: Unignored path inside a git repository displays warning
- **WHEN** the entered target path resides inside a git working tree and `git check-ignore` reports it is not ignored
- **THEN** `ExportModal` displays a warning indicating the file is not ignored by git and secrets may be committed

#### Scenario: Ignored path or path outside git repository shows no warning
- **WHEN** the entered target path is ignored by git or outside any git repository (or `git` is unavailable)
- **THEN** `ExportModal` does not display an unignored-file warning

### Requirement: TUI Import Modal with Filename Autocomplete
The TUI SHALL provide an Import modal opened with `I` (Shift+I) in `Browse` mode (when a secret is loaded) that prompts for a **JSON** or **`.env`** file path with a directory autocomplete dropdown.

#### Scenario: Opening Import modal from Browse mode
- **WHEN** a secret is loaded and the user presses `I` (Shift+I, `KeyCode::Char('I')`) in `Browse` mode (in either `Toolbar` or `List` focus)
- **THEN** the `ImportModal` opens with a focused filename input and live autocomplete suggestions from the current directory
- **AND** `E`/`I` follow `k8shh`'s existing uppercase Shift-letter convention (`B` = all backups, `H` = cycle masking, `T` = theme), transmitting plain ASCII everywhere with no conflict with `Ctrl+E` (end-of-line in text inputs), `Tab` (focus toggle), or lowercase `e` (edit in `ValueModal` View mode)
- **WHEN** no secret is loaded and the user presses `I` (Shift+I)
- **THEN** the modal does not open and status reads `"No secret loaded to import into."`

#### Scenario: Autocomplete navigation and completion
- **WHEN** the user types a partial path in `ImportModal`
- **THEN** a dropdown lists matching directories (with trailing `/`), `.json` files, and `.env` / `.env.*` files (plus other regular files when a non-empty prefix is entered), up to 6 visible rows and capped at 50 matches, excluding dotfiles unless the prefix starts with `.`
- **AND** `Up`/`Down` moves the highlight and `Tab` completes the highlighted entry (appending `/` and refreshing suggestions for directories without closing the modal)
- **WHEN** the user submits a path pointing to a directory with `Enter`
- **THEN** the input descends into that directory with a trailing `/` instead of failing

#### Scenario: Strict JSON and .env import validation
- **WHEN** the user submits a missing file, unreadable file, non-UTF-8 file, unsupported format (e.g. YAML), invalid JSON, invalid Base64 in `data`, non-string scalar values in JSON, malformed `.env` line (missing `=`, `export ` prefix, unclosed single quote, or trailing characters after closing `'`), blank keys, or duplicate trimmed keys
- **THEN** `ImportModal` stays open, displays an inline error message (with line number for `.env` errors), and leaves `state.entries` and `state.undo_stack` unchanged

#### Scenario: Import format detection and POSIX .env parsing
- **WHEN** the user submits a file ending in `.json` (case-insensitive) or whose trimmed content starts with `{`
- **THEN** the importer parses it as the JSON `{ "stringData", "data" }` envelope
- **WHEN** the user submits a file named `.env`, ending in `.env`, containing `.env.` as its basename pattern (e.g. `.env.local`), or non-`{` content
- **THEN** the importer parses it as strict POSIX `.env`: skipping blank lines and `#` comment lines, requiring `KEY=VALUE` (no `export ` prefix) with non-blank unique trimmed keys, accepting unquoted values verbatim, and accepting single-quoted values (`'...'`) literally including newlines and `'\''` escapes decoded to `'`

### Requirement: Merge-Into-Draft Import Semantics
Importing a valid JSON or `.env` file SHALL merge its entries into the current secret's in-memory working copy (`state.entries`) without writing to the cluster, allowing the user to inspect diffs, edit further, undo/redo in a single step, and save via `ConfirmSave`.

#### Scenario: Merge updates matching keys and adds new keys while preserving absent keys
- **WHEN** a valid JSON or `.env` file containing keys `A` (new value) and `C` (new key) is imported into a secret containing `A` (old value) and `B`
- **THEN** `A` is updated in place (preserving its entry ID and `original_key`), `C` is added, and `B` remains untouched (including binary keys absent from a `.env` file)
- **AND** entries are sorted by key, the previous snapshot is pushed onto `undo_stack` once, `filter` is cleared, `ImportModal` closes, and status summarizes the added and updated counts reminding the user to press `s` to save

#### Scenario: Re-importing an identical JSON or .env export is a no-op
- **WHEN** a valid JSON export of the current secret or a valid `.env` export of the current secret's text entries is imported back into the same secret
- **THEN** `state.entries` is unchanged (including any binary entries absent from `.env`), no snapshot is pushed onto `undo_stack`, `ImportModal` closes, and status reads `"Import matched current secret — no changes applied."`

#### Scenario: Undo and redo reverse the entire merge
- **WHEN** the user presses `Ctrl+U` after a changing import
- **THEN** all changes from that import are reverted in a single step
- **AND** pressing `Ctrl+R` re-applies the merged entries

#### Scenario: No cluster writes occur during import
- **WHEN** a file is imported
- **THEN** no Kubernetes API write or patch is issued until the user explicitly triggers Save (`s`) and confirms in `ConfirmSave`

### Requirement: No Headless CLI Subcommands or YAML Support
Export and import MUST be available exclusively inside the TUI using JSON and `.env` formats, with no headless CLI subcommands and no YAML format support.

#### Scenario: CLI rejects unknown export and import subcommands
- **WHEN** the user invokes `k8shh export ...` or `k8shh import ...`
- **THEN** CLI argument parsing rejects the unknown subcommand and exits with a non-zero status code
