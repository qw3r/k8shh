# value-editor-modal Specification

## Purpose
Defines the fullscreen value viewer and editor modal, including `View` and `Edit` sub-modes, JSON object/array detection, pretty/compact formatting, syntax highlighting, and multiline text editing.

## Requirements

### Requirement: View and Edit Sub-Modes
The modal SHALL support `View` and `Edit` sub-modes and MUST remember whether it was opened from `View` or directly from the list so `Esc` in `Edit` returns to the user's origin.

#### Scenario: Switching between View and Edit modes
- **WHEN** the user opens a value in `View` mode
- **THEN** pressing `e` enters `Edit`, pressing `Enter` or `s` commits, pressing `y` copies the draft, and pressing `Esc` cancels
- **WHEN** the user presses `Enter` on a JSON or multiline text entry in `Browse`
- **THEN** `ValueModal` opens directly in `Edit` mode

#### Scenario: Opening directly in Edit mode from Browse
- **WHEN** the user presses `Enter` on a JSON or multiline text entry in `Browse` List focus
- **THEN** `ValueModal` opens in `Edit` mode (`opened_from_view = false`)
- **AND** pressing `Esc` (with valid content) commits the draft and returns to `Browse`

#### Scenario: Opening in View mode and editing
- **WHEN** the user presses `v` on any entry in `Browse` List focus
- **THEN** `ValueModal` opens in `View` mode (`opened_from_view = true`)
- **AND** pressing `e` switches to `Edit`; pressing `Esc` from `Edit` (with valid content) returns to `View` without committing yet

### Requirement: JSON Detection, Highlighting, and Formatting
The modal SHALL treat trimmed values that parse as JSON objects (`{...}`) or arrays (`[...]`)—not scalars—as JSON, auto-pretty-printing on open, syntax-highlighting keys/strings/numbers/booleans/null/punctuation, validating on exit when opened as JSON, and preserving untouched originals verbatim.

#### Scenario: JSON pretty-print and minify
- **WHEN** a JSON entry opens in `ValueModal`
- **THEN** it is pretty-printed with 2-space indentation and syntax highlighted
- **AND** pressing `p` (pretty) or `m` (minify) reformats the JSON draft

#### Scenario: Invalid JSON blocks Edit exit
- **WHEN** an entry opened as JSON is edited into invalid JSON or a JSON scalar
- **THEN** pressing `Esc` in `Edit` keeps the modal open and displays an inline error (`"Invalid JSON: expected a JSON object or array"` or `"Invalid JSON: <reason>"`)

#### Scenario: No-op JSON edits preserve exact original value
- **WHEN** the user opens any non-binary entry and exits without changing the draft
- **THEN** the exact original value is preserved and the entry is NOT marked dirty
- **WHEN** the user modifies a JSON entry to different valid JSON and commits
- **THEN** the committed value is compacted to single-line JSON

### Requirement: Multiline Editing
The `Edit` sub-mode SHALL provide a multiline Unicode-aware text editor with cursor-centered vertical scrolling, horizontal cursor scrolling, bracketed paste, and a 200-step undo/redo stack.

#### Scenario: Multiline cursor and editing shortcuts
- **WHEN** editing in `ValueModal` `Edit` mode
- **THEN** `Left`/`Right`/`Up`/`Down`, `Home`/`Ctrl+a`, `End`/`Ctrl+e`, `Enter`, `Backspace`, `Delete`, `Ctrl+k`, and `Ctrl+w` are supported
- **AND** `Ctrl+u` undoes and `Ctrl+r` redoes edits (restoring draft and cursor, capped at 200 steps)

### Requirement: HideAll Masking Protection in View Mode
When the global mask mode is `HideAll`, `ValueModal` `View` mode MUST conceal the entry's value rather than displaying plaintext.

#### Scenario: Viewing an entry in HideAll mode
- **WHEN** `mask_mode` is `HideAll` and the user opens `ValueModal` in `View` mode
- **THEN** the modal body displays only `"••••••••  (masked in Hide All mode — press e to edit or Esc to close)"`

### Requirement: Binary Armored Base64 Preview, Hex Dump, and Editing
The modal SHALL display binary entries as standard Base64 (`binary (armored)`), allow toggling a 16-byte offset+hex+ASCII dump (`binary (hex)`) in `View` mode, and allow editing armored Base64 text in `Edit` mode without losing binary fidelity.

#### Scenario: Toggling hex dump in View mode
- **WHEN** a binary entry is open in `View` mode and the user presses `x` or `Alt+f` (`⌥f`)
- **THEN** the view toggles between armored Base64 and a 16-byte-per-row hex+ASCII dump (`{offset:08x}  {hex} |{ascii}|`, or `"(empty binary: 0 bytes)"` when empty) and resets scroll to `0`

#### Scenario: Committing edited binary values
- **WHEN** a binary entry is committed unchanged
- **THEN** its exact original raw bytes are preserved without dirtying the secret
- **WHEN** an edited draft decodes as forgiving Base64 (ignoring ASCII whitespace, padded or unpadded) and contains invalid UTF-8 or a `\0` byte
- **THEN** the entry is committed as binary with the decoded bytes
- **WHEN** an edited draft is valid UTF-8 text without NUL (after Base64 decode or as raw text)
- **THEN** the entry is committed as plain UTF-8 text
