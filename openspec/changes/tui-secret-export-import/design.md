# Design

## Context

`k8shh` is a Ratatui TUI with a pure `AppState` / `reduce(state, action)` store (`src/state/store.rs`), reusable `TextFieldState` input (`src/components/text_field.rs`), floating dimmed modals framed with `render_titled_box`, an `UndoStack<Vec<Entry>>` (200 steps), and a `ConfirmSave` split-pane diff modal (`s`) that guards all writes to Kubernetes.

In `Browse` mode, `E` (Shift+E) and `I` (Shift+I) are currently unassigned and match `k8shh`'s existing uppercase Shift-letter convention (`B` = all backups, `H` = cycle masking, `T` = theme). Uppercase `E` and `I` send plain ASCII everywhere, avoiding conflicts with `Ctrl+E` (end-of-line in text inputs), `Tab` (focus toggle between `FocusZone::Toolbar` and `FocusZone::List`), and lowercase `e` (edit in `ValueModal` View mode).

`src/state/store.rs` already implements `Action::RestoreBackupKey` and `Action::RestoreBackupSnapshot`, establishing the exact convention for mutating `state.entries` in memory while preserving `original_key` tracking and pushing onto `state.undo_stack`.

## Goals / Non-Goals

**Goals:**
- Keep CLI behavior minimal and unchanged: `--version`, `--help`, `--mock`, and mandatory stdout TTY guard for launching the TUI.
- Provide fast, keyboard-driven Export (`E`) and Import (`I`) modals integrated with `AppState`, `TextFieldState`, `UndoStack`, and `ConfirmSave`.
- Export in **JSON** (default) with lossless text/binary handling, or optional **`.env` (shell)** format with safe POSIX single-quoting.
- Protect users from accidental data loss and credential leaks during export via overwrite confirmation and a live git-ignore warning.
- Import **JSON** and **`.env` (POSIX single-quoted)** files, validating strictly before mutation and merging into `state.entries` so users see exact diffs, can continue editing, undo/redo in one step, and save through the existing `ConfirmSave` flow.
- Formalize and validate the TUI state machine in `spec/export_import.qnt` *before* making any Rust changes.

**Non-Goals:**
- Headless CLI `export` or `import` subcommands.
- YAML export or import support.
- Writing directly to the Kubernetes cluster from the Import modal.
- Deleting existing keys that are absent from an imported file (import merges; it does not replace).
- Multi-secret batch export/import or full Kubernetes manifest (`apiVersion`/`kind`/`metadata`) export/import.

## Decisions

### 1. CLI Surface Stays Strictly Minimal
- `k8shh` accepts only `-v`/`--version`, `-h`/`--help`, and `--mock`.
- No `export` or `import` subcommands exist on the CLI.
- When `stdout` is not a TTY, `k8shh` writes `"k8shh requires an interactive terminal (TTY)."` to `stderr` and exits with code `1`.

### 2. Keybindings, Modes, and Status Integration
- Bind `E` (Shift+E, `KeyCode::Char('E')`) in `Browse` mode (both `Toolbar` and `List` zones) to open `Mode::ExportModal`.
- Bind `I` (Shift+I, `KeyCode::Char('I')`) in `Browse` mode (both `Toolbar` and `List` zones) to open `Mode::ImportModal`.
- This follows `k8shh`'s existing uppercase Shift-letter convention (`B` = all backups, `H` = cycle masking, `T` = theme).
- Because uppercase `E` and `I` transmit plain ASCII on every terminal, they require no keyboard enhancement protocol and have no conflict with `Ctrl+E` (end-of-line in text inputs), `Tab` (focus toggle between `FocusZone::Toolbar` and `FocusZone::List`), or lowercase `e` (edit in `ValueModal` View mode).
- Existing `Browse` bindings are unaffected: `Tab` continues to toggle `FocusZone::Toolbar` / `FocusZone::List`, `Ctrl+U`/`Ctrl+R` remain Undo/Redo, and `Ctrl+Q`/`Ctrl+C` remain Quit.
- If no secret is currently loaded (`state.current_secret.is_none()`), pressing `E` or `I` stays in `Browse` and sets an informational status message (`"No secret loaded to export."` / `"No secret loaded to import into."`).
- Status bar badges: `Mode::ExportModal => "EXPORT"`, `Mode::ImportModal => "IMPORT"`.
- Help modal (`src/components/help_modal.rs`): add `E` (Export) and `I` (Import) under "Editing & Cluster Actions".

### 3. Export Format: JSON (Default) and `.env` (Shell)
- **JSON (default)** — lossless envelope with sorted keys (`BTreeMap`):
  ```json
  {
    "stringData": {
      "APP_URL": "https://example.com"
    },
    "data": {
      "TLS_RAW_KEY": "<base64>"
    }
  }
  ```
  - Valid UTF-8 non-NUL entries go in `stringData` as plain strings.
  - Binary entries (invalid UTF-8 or containing `\0`) go in `data` as standard Base64 strings.
  - `data` is omitted when empty; `stringData` is emitted when non-empty or when both maps are empty (`{"stringData": {}}`).
  - Serialized pretty-printed with 2-space indentation for readability.
- **`.env` (shell)** — sorted `KEY=VALUE` lines for text entries:
  - Plain values matching safe unquoted characters (`[A-Za-z0-9_./:@+-]+`) may be emitted unquoted; values containing whitespace, empty strings, quotes, `#`, `$`, `\`, `` ` ``, `;`, `&`, `|`, `<`, `>`, `(`, `)`, or newlines are wrapped in single quotes with embedded `'` escaped as `'\''`.
  - Binary entries cannot be faithfully represented in plain `.env` text: skip them during `.env` export, show a subtle note in the Export dialog when `.env` is selected and binary entries exist, and include the skipped count in the success status message.
- Export reads from `state.entries` (the current working copy, including unsaved edits) so users can snapshot what they currently see.
- Before writing, validate that no entry has a blank key or duplicate trimmed key (consistent with pre-save validation); show an inline error if invalid.

### 4. Export Modal Flow, Overwrite Confirmation, and Git-Ignore Warning
- Modal fields:
  - Format selector: `JSON` (default) / `.env (shell)` — toggled with `Tab`, `Shift+Tab`, or `Up`/`Down` (leaving `Left`/`Right` and `Space` to navigate and edit the filename input).
  - Filename input: `TextFieldState`, initialized to `<secret-name>.json` (replacing a trailing `.json`/`.env` suffix when the user toggles format).
- **Git exposure warning**:
  - Whenever the filename changes (and on open), evaluate whether the resolved target path is inside a git working tree and NOT ignored by git:
    1. Run `git rev-parse --is-inside-work-tree` in the target's parent directory (walking up to the nearest existing ancestor if the parent directory does not yet exist).
    2. If inside a git repo, run `git check-ignore -q -- <path>` in that repo/directory.
    3. Exit status `1` means **not ignored** → display a prominent warning banner in the modal: `"Warning: file is not ignored by git — secrets may be committed."`.
    4. Exit status `0` means ignored → show a subtle `"gitignored"` note (no warning).
    5. If outside a git repo or `git` is unavailable, show no warning and never block export.
  - Because this check runs only when the user opens the modal or changes the filename text, it stays fast and non-intrusive; it does NOT block exporting if the user chooses to proceed.
- **Overwrite confirmation**:
  - On `Enter`, if the target path is empty, show an inline error.
  - If the target path is an existing directory, show an inline error (`"Path is a directory."`).
  - If the target path already exists as a file, switch the modal into an inline overwrite-confirm sub-state (`"File exists. Overwrite? (y/n)"`).
    - `y` or `Enter` writes the file, closes the modal, and shows a success status.
    - `n` or `Esc` returns to editing the filename inside the Export modal without writing.
  - On successful write of a non-existent file (or confirmed overwrite), close the modal and report `"Exported <N> key(s) to <path>."` (plus skipped binary count for `.env`, if any).
  - On I/O failure, stay in the Export modal and display the error inline.

### 5. Import Modal Flow and Filename Autocomplete Evaluation
- **Complexity evaluation**: Filename autocomplete in a single-line Ratatui modal requires ~80–120 lines of pure helper code and zero new dependencies. Because `TextFieldState` already exists, splitting the path into `(dir, name_prefix)`, listing `std::fs::read_dir`, filtering matches, and rendering a compact 6-row dropdown inside the modal is low risk and high ergonomics.
- **Design**:
  - Use `TextFieldState` for the path input.
  - On open and on every path change, compute suggestions from the parent directory of the current input (defaulting to `.` when no `/` is present; expanding leading `~/` via `HOME`).
  - Filter entries whose name starts with `name_prefix` (include dotfiles only when `name_prefix` starts with `.`).
  - Keep directories (suffixed with `/`), `.json` files, and `.env` / `.env.*` files (plus other regular files when `name_prefix` is non-empty), sorted directories-first then lexicographically, capped at 50 matches with up to 6 visible rows rendered below the input field.
  - Key handling inside `Mode::ImportModal`:
    - Typing/editing updates the path and refreshes suggestions (resetting dropdown highlight to `0`).
    - `Up` / `Down` moves the highlight within the visible dropdown list.
    - `Tab` completes the highlighted suggestion (or the first match); completing a directory appends `/` and refreshes suggestions for that directory without closing the modal.
    - `Enter`: if the typed path is an existing directory, appends `/` and refreshes suggestions; otherwise attempts to detect format, read, parse, validate, and merge the file.
    - `Esc` closes the modal without modifying `state.entries`.
  - Unreadable directories degrade gracefully to an empty suggestion list; users can always type any path manually.

### 6. Import Format Detection, Validation, and Merge Semantics
- **Format detection**:
  - If the filename ends with `.json` (case-insensitive), parse as **JSON**.
  - If the filename is `.env` or ends with `.env` / contains `.env.` as its final basename pattern (e.g., `.env.local`, `prod.env`), parse as **`.env`**.
  - Otherwise, sniff the trimmed content: if it starts with `{`, parse as **JSON**; otherwise parse as **`.env`**.
  - Display the detected format clearly in any parse error message.
- **JSON parsing & validation**:
  - Must match the `{ "stringData": { ... }, "data": { ... } }` envelope.
  - Reject non-UTF-8 files, invalid JSON, non-string scalar values, invalid Base64 in `data`, blank keys, and duplicate trimmed keys across `stringData` and `data`.
- **`.env` (POSIX single-quoted) parsing & validation**:
  - File must be valid UTF-8.
  - Blank lines (whitespace-only) and comment lines (first non-whitespace character is `#`) are skipped.
  - Each non-empty, non-comment line must strictly follow `KEY=VALUE` (no `export ` prefix):
    - `KEY` is trimmed and must be non-blank and contain no duplicate trimmed keys across the file.
    - Line must contain `=`; missing `=` is a parse error with line number.
    - **Single-quoted values**: when the value begins with `'`, read literally (preserving spaces, newlines, `$`, `#`, backslashes, and double quotes verbatim) until the closing `'`. The POSIX single-quote escape sequence `'\''` (closing quote, escaped literal quote, reopening quote) decodes to a literal `'`, matching the exporter's escaping for exact round-trip fidelity. Unclosed single quotes or unexpected trailing non-whitespace characters after the closing quote are parse errors with line number.
    - **Unquoted values**: when the value does not begin with `'`, read plain unquoted characters verbatim up to the newline (no variable interpolation, no escape interpretation, and no trailing inline comment stripping). Malformed lines or unclosed quotes report a line-numbered error.
  - Imported `.env` entries are text entries (`binary = false`, `raw_bytes = None`).
  - **Round-trip guarantee**: Exporting text entries to `.env` and importing that `.env` back into the same secret produces identical entries (a no-op with zero undo snapshot pushed). Binary entries skipped during `.env` export are preserved untouched when merging the `.env` back into the original secret.
- **Atomicity**:
  - Validation errors stay in `Mode::ImportModal`, display inline, and NEVER modify `state.entries` or `state.undo_stack`.
- **Merge, never delete**:
  - On valid JSON or `.env`, dispatch pure reducer action `Action::ImportEntries { entries: Vec<Entry> }`:
    - For each imported entry:
      - If `state.entries` already contains an entry with the same `key`, update its `value`, `binary`, and `raw_bytes` in place (preserving `id` and `original_key`).
      - Otherwise, append a new `Entry` with a fresh `id`, setting `original_key` to `Some(key)` only if `state.original` contains `key` and no other working-copy entry already claims it (matching `Action::RestoreBackupKey`).
    - Entries already in `state.entries` whose keys are not in the imported file remain untouched (including binary entries when importing `.env`).
  - Sort `state.entries` by `key`.
  - **Single undo step**:
    - If `state.entries` actually changed, push the pre-merge snapshot onto `state.undo_stack` once, clear `state.filter`, clamp `state.selected_index`, close the modal, and set status `"Imported <A> added, <U> updated — press s to save."` (omitting zero counts or summarizing clearly).
    - If the merge produced zero effective changes, do NOT push onto `state.undo_stack`, close the modal, and set status `"Import matched current secret — no changes applied."`.
- **Safety guarantee**: Import NEVER calls the Kubernetes API or modifies the cluster. Users review changes with list markers, per-key diff (`d`), edit/undo (`Ctrl+U`)/redo (`Ctrl+R`), and persist via `ConfirmSave` (`s`).

### 7. Quint-First Formal Verification
- Task 1 in `tasks.md` updates and validates `spec/export_import.qnt` *before* any Rust code is modified.
- The Quint model covers:
  - TUI modes (`browse`, `exportModal`, `exportConfirmOverwrite`, `importModal`).
  - Export format (`json`, `dotenv`), filename entry, existing-file overwrite confirm, git-ignore warning state.
  - Import format (`json`, `dotenv`), parsing/validation, and merge-into-draft semantics (preserving existing absent keys and binary keys, updating matching keys, adding new keys).
  - Undo/redo snapshot atomicity (one undo step per changing import, none on no-op or error).
  - Safety invariants:
    - No cluster write occurs on export or import.
    - No file overwrite occurs without explicit overwrite confirmation.
    - No state mutation or undo snapshot occurs on invalid import or no-op import.
    - Importing a JSON export back into the same secret is a no-op (`entries` unchanged, zero undo step pushed).
    - Importing a `.env` export back into the same secret is a no-op (`entries` unchanged, zero undo step pushed, binary keys preserved).
    - Existing keys absent from the imported file are preserved after merge.
    - Exported JSON preserves both text and binary entries losslessly.

## Risks / Trade-offs

- **Unignored export in git**: `git check-ignore` only detects git repos where `git` is installed and accessible; if `git` fails or is absent, the warning is omitted rather than blocking export.
- **`.env` lossiness for binary entries**: Binary entries are skipped in `.env` export (never corrupted or silently Base64-wrapped). Users are warned inside the Export dialog and status bar, while JSON remains the lossless default. On `.env` import, existing binary entries absent from the `.env` file are preserved by merge semantics.
- **Large directories during autocomplete**: Capping filtered suggestions at 50 entries prevents slow rendering or excessive memory use when browsing large folders.
- **No overwrite protection outside the modal**: Only existing regular files trigger overwrite confirmation; race conditions from concurrent external edits are out of scope for a single-user TUI.
