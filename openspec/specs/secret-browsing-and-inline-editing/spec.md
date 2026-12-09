# secret-browsing-and-inline-editing Specification

## Purpose
Defines secret data decoding into UTF-8 or binary entries, stable entry identity tracking, the two-zone focus model and toolbar controls, secret list rendering and column resizing, live filtering, and inline single-line editing.

## Requirements

### Requirement: Secret Decoding and Stable Entry Identity
The application SHALL decode loaded secret keys sorted ascending, classifying valid UTF-8 without NUL bytes as text and invalid UTF-8 or NUL-containing bytes as binary while preserving raw bytes. Every entry MUST carry a unique ID and an `original_key` distinguishing loaded entries from newly added ones.

#### Scenario: Text versus binary classification
- **WHEN** a secret's key bytes are valid UTF-8 without `\0`
- **THEN** the entry is stored as text with its decoded string value
- **WHEN** a secret's key bytes are invalid UTF-8 or contain `\0`
- **THEN** the entry is stored as binary preserving raw bytes

### Requirement: Two-Zone Focus and Toolbar Controls
The workspace SHALL divide keyboard focus between `Toolbar` and `List` zones, allowing `Tab` to toggle zones and arrow keys to move between toolbar controls and list rows.

#### Scenario: Focus transitions between toolbar and list
- **WHEN** the user presses `Tab` in `Browse` mode
- **THEN** focus toggles between `Toolbar` and `List`
- **WHEN** focus is in `Toolbar` and the user presses `Down`
- **THEN** focus moves to `List`
- **WHEN** focus is in `List` at index `0` and the user presses `Up` or `k`
- **THEN** focus returns to `Toolbar`

### Requirement: Secret List Rendering and Adjustable Column Split
The list pane SHALL display entries in a `NAME = VALUE` table with scrolling, change markers, and user-adjustable column widths controlled by `[` / `]` (`<` / `>`).

#### Scenario: Resizing NAME and VALUE columns
- **WHEN** the user presses `[` or `]` in `Browse` List focus
- **THEN** the `NAME` / `VALUE` column split adjusts within minimum column width bounds

### Requirement: Live Case-Insensitive List Filtering
The list SHALL support live filtering via `/` that matches entry keys and values case-insensitively and clears on `Esc`.

#### Scenario: Applying and clearing a search filter
- **WHEN** the user presses `/` in `Browse` mode
- **THEN** `Filter` mode opens, typing filters live resetting selection to `0`, `Enter` keeps the filter, and `Esc` clears it

### Requirement: Add, Delete, and Inline Single-Line Editing
The list SHALL allow adding (`a`), deleting (`Ctrl+d`), renaming (`Shift+Enter`), and editing single-line non-JSON values inline (`Enter`) using a cursor-based text field.

#### Scenario: Opening name or value edit from Browse
- **WHEN** the user presses `Shift+Enter` on a non-binary entry
- **THEN** inline `EditName` opens
- **WHEN** the user presses `Enter` on a single-line non-JSON text entry
- **THEN** inline `EditValue` opens; JSON or multiline text opens `ValueModal`
