## MODIFIED Requirements

### Requirement: Two-Zone Focus and Toolbar Controls
The workspace SHALL divide keyboard focus between `Toolbar` and `List` zones, allowing `Tab` to toggle zones and arrow keys to move between toolbar controls and list rows. Vim navigation keys (`h`, `j`, `k`, `l`) MUST only match when neither `CONTROL` nor `ALT` is held.

#### Scenario: Focus transitions between toolbar and list
- **WHEN** the user presses `Tab` in `Browse` mode
- **THEN** focus toggles between `Toolbar` and `List`
- **WHEN** focus is in `Toolbar` and the user presses `Down`
- **THEN** focus moves to `List`
- **WHEN** focus is in `List` at index `0` and the user presses `Up` or unmodified `k`
- **THEN** focus returns to `Toolbar`

#### Scenario: Modified vim keys do not trigger navigation
- **WHEN** the user presses `h`, `j`, `k`, or `l` with `CONTROL` or `ALT` held in `Browse` mode
- **THEN** focus and selection do not move due to vim navigation

### Requirement: Secret List Rendering and Adjustable Column Split
The list pane SHALL display entries in a `NAME = VALUE` table with scrolling, change markers, binary `[bin]` Base64 previews, and user-adjustable column widths controlled by `Alt+[` / `Alt+]` (or `<` / `>`). Bare `[` MUST NOT resize the column.

#### Scenario: Resizing NAME and VALUE columns
- **WHEN** the user presses `Alt+[` / `Alt+]` or `<` / `>` in `Browse` List focus
- **THEN** the `NAME` / `VALUE` column split adjusts within minimum column width bounds
- **AND** binary entries show `"[bin]"` followed by truncated Base64 and `" (<len>B)"`

#### Scenario: Bare bracket does not resize columns
- **WHEN** the user presses bare `[` in `Browse` List focus
- **THEN** the `NAME` / `VALUE` column split does not change

### Requirement: Add, Delete, and Inline Single-Line Editing
The list SHALL allow adding (`Alt+a` / `å`), deleting (`Ctrl+D`), renaming (`Shift+Enter`, `F2`, or `Alt+n`), resetting local edits (`Ctrl+X`), saving (`Alt+s` / `ß`), reloading (`Alt+r` / `®`), and editing single-line non-JSON values inline (`Enter`) using a cursor-based text field. Bare `a`, `n`, `x`, `s`, and `r` MUST NOT trigger these actions in `Browse` mode.

#### Scenario: Opening name or value edit from Browse
- **WHEN** the user presses `Shift+Enter`, `F2`, or `Alt+n` on a non-binary entry
- **THEN** inline `EditName` opens
- **WHEN** the user presses `Enter` on a single-line non-JSON text entry
- **THEN** inline `EditValue` opens; JSON or multiline text opens `ValueModal`

#### Scenario: Adding, saving, reloading, and resetting with modifiers
- **WHEN** the user presses `Alt+a` (or macOS `å`) in `Browse` List focus
- **THEN** a new entry is added and inline `EditName` opens
- **WHEN** the user presses `Alt+s` (or macOS `ß`) in `Browse` mode
- **THEN** the save validation and `ConfirmSave` flow starts
- **WHEN** the user presses `Alt+r` (or macOS `®`) in `Browse` mode
- **THEN** the secret reload flow starts
- **WHEN** the user presses `Ctrl+X` in `Browse` mode
- **THEN** the local edit reset flow starts

### Requirement: OSC 52 Clipboard Copy and Per-Key Diff Modal
The application SHALL copy non-binary values using OSC 52 terminal escape sequences (capped at `56,000` raw bytes) via `Ctrl+Y` and SHALL display a scrollable per-key LCS line diff modal with a large-input fallback guard via `Alt+d` (`∂`). Bare `y` and `d` MUST NOT trigger these actions in `Browse` mode.

#### Scenario: Copying selected entry value
- **WHEN** the user presses `Ctrl+Y` on a non-binary entry in `Browse` List focus
- **THEN** the value is written via `\x1b]52;c;<base64>\x07` and status confirms `"Copied value to clipboard."`
- **WHEN** the value exceeds `56,000` raw bytes
- **THEN** an error reports the size limit violation
- **WHEN** the user presses `Ctrl+Y` on a binary entry
- **THEN** status shows `"Binary value cannot be copied as text."`

#### Scenario: Opening and navigating the KeyDiff modal
- **WHEN** the user presses `Alt+d` (or macOS `∂`) on an entry with unsaved changes
- **THEN** the `KeyDiff` modal opens titled `"Diff · <key>"` with status badge and masked/pretty-printed LCS line diff
- **AND** when line counts exceed `2000` or `n * m > 250,000`, diff falls back to all removed lines followed by all added lines
- **AND** `Esc`, `d`, `q`, or `Enter` closes the modal
- **WHEN** the user presses `Alt+d` (or macOS `∂`) on an unchanged entry
- **THEN** status shows `"No unsaved changes for \"<key>\"."`
