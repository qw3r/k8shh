## ADDED Requirements

### Requirement: Colon Action Menu (Which-Key Popup)
Pressing `:` in `Browse` mode (when `!CONTROL && !ALT`) SHALL open a floating bottom k9s-style which-key popup (`Mode::ActionMenu`) framed above the status bar with five top-level groups: `f` (File), `s` (Secret / Cluster), `b` (Backups / History), `e` (Entry), and `v` (View & Display).

#### Scenario: Navigating groups, going back, and cancelling
- **WHEN** the user presses `:` in `Browse` mode
- **THEN** `Mode::ActionMenu` opens displaying the five top-level groups (`f`, `s`, `b`, `e`, `v`)
- **WHEN** the user presses a group key (`f`, `s`, `b`, `e`, or `v`)
- **THEN** the popup shows that group's subcommands
- **AND** pressing `Bksp` returns to the top-level menu from a group
- **AND** pressing `Esc` cancels the menu and returns to `Browse`

#### Scenario: Executing group subcommands
- **WHEN** `Mode::ActionMenu` is open in a group and the user presses a valid subcommand key
- **THEN** the corresponding action executes immediately:
  - `f`: `e` Export, `i` Import
  - `s`: `s` Save, `r` Reload from cluster, `x` Reset local edits, `d` Diff selected key, `u` Undo, `R` Redo
  - `b`: `k` History for selected key, `a` All backups for loaded secret
  - `e`: `a` Add entry, `n` Rename key, `y` Copy value (OSC 52), `v` View value modal, `d` Delete entry
  - `v`: `m` Cycle masking, `t` Theme selector, `r` Enter Resize mode, `?` Help cheatsheet

## MODIFIED Requirements

### Requirement: Two-Zone Focus and Toolbar Controls
The workspace SHALL divide keyboard focus between `Toolbar` and `List` zones, allowing `Tab` to toggle zones and arrow keys to move between toolbar controls and list rows. All bare letter keys in `Browse` mode (including vim navigation `h`, `j`, `k`, `l` and direct action keys) MUST only match when neither `CONTROL` nor `ALT` is held.

#### Scenario: Focus transitions between toolbar and list
- **WHEN** the user presses `Tab` in `Browse` mode
- **THEN** focus toggles between `Toolbar` and `List`
- **WHEN** focus is in `Toolbar` and the user presses `Down`
- **THEN** focus moves to `List`
- **WHEN** focus is in `List` at index `0` and the user presses `Up` or unmodified `k`
- **THEN** focus returns to `Toolbar`

#### Scenario: Modified bare letters do not trigger navigation or actions
- **WHEN** the user presses `h`, `j`, `k`, `l`, `b`, `a`, `d`, `v`, `y`, or `n` with `CONTROL` or `ALT` held in `Browse` mode
- **THEN** bare-letter navigation and action handlers do not fire

### Requirement: Secret List Rendering and Adjustable Column Split
The list pane SHALL display entries in a `NAME = VALUE` table with scrolling, change markers, binary `[bin]` Base64 previews, and user-adjustable column widths controlled via interactive `Mode::Resize` (entered with `: v r`). Bare `[` and `]` MUST NOT resize the column.

#### Scenario: Resizing NAME and VALUE columns
- **WHEN** the user selects `: v r` from the Action Menu
- **THEN** `Mode::Resize` activates with a clear resize bar/indicator in the status bar/overlay
- **AND** pressing `←` or `h` shrinks the `NAME` column and pressing `→` or `l` grows it within minimum column width bounds
- **AND** pressing `Enter` or `Esc` exits `Mode::Resize` back to `Browse`
- **AND** binary entries show `"[bin]"` followed by truncated Base64 and `" (<len>B)"`

#### Scenario: Bare brackets do not resize columns
- **WHEN** the user presses bare `[` or `]` in `Browse` mode
- **THEN** the `NAME` / `VALUE` column split does not change

### Requirement: Add, Delete, and Inline Single-Line Editing
The list SHALL allow adding (`a` or `: e a`), deleting (`Delete`/`Backspace` or `: e d`, undoable via `Ctrl+U`), renaming (`n`/`F2`/`Shift+Enter` or `: e n`), resetting local edits (`: s x`), saving (`Ctrl+S` or `: s s` — works in raw mode with `IXON` disabled by crossterm), reloading (`: s r` ONLY — no dedicated shortcut), and editing single-line non-JSON values inline (`Enter`) using a cursor-based text field. Bare `B`, `H`, `[`, and `]` MUST NOT trigger actions in `Browse` mode.

#### Scenario: Opening name or value edit from Browse
- **WHEN** the user presses `n`, `F2`, `Shift+Enter`, or `: e n` on a non-binary entry
- **THEN** inline `EditName` opens
- **WHEN** the user presses `Enter` on a single-line non-JSON text entry
- **THEN** inline `EditValue` opens; JSON or multiline text opens `ValueModal`

#### Scenario: Direct safe actions and Reload subcommand-only rule
- **WHEN** the user presses `a` in `Browse` List focus
- **THEN** a new entry is added and inline `EditName` opens
- **WHEN** the user presses `Delete` or `Backspace` in `Browse` List focus
- **THEN** the selected entry is deleted locally and can be undone with `Ctrl+U` (or `: s u`)
- **WHEN** the user presses `Ctrl+S` in `Browse` mode
- **THEN** the save validation and `ConfirmSave` flow starts
- **WHEN** the user selects `: s r` in the Action Menu
- **THEN** the secret reload flow starts
- **WHEN** the user presses bare `r` in `Browse` mode
- **THEN** reload does NOT start (Reload is `: s r` only)

### Requirement: OSC 52 Clipboard Copy and Per-Key Diff Modal
The application SHALL copy non-binary values using OSC 52 terminal escape sequences (capped at `56,000` raw bytes) via `y` (or `: e y`) and SHALL display a scrollable per-key LCS line diff modal with a large-input fallback guard via `d` (or `: s d`).

#### Scenario: Copying selected entry value
- **WHEN** the user presses `y` (or `: e y`) on a non-binary entry in `Browse` List focus
- **THEN** the value is written via `\x1b]52;c;<base64>\x07` and status confirms `"Copied value to clipboard."`
- **WHEN** the value exceeds `56,000` raw bytes
- **THEN** an error reports the size limit violation
- **WHEN** the user presses `y` on a binary entry
- **THEN** status shows `"Binary value cannot be copied as text."`

#### Scenario: Opening and navigating the KeyDiff modal
- **WHEN** the user presses `d` (or `: s d`) on an entry with unsaved changes
- **THEN** the `KeyDiff` modal opens titled `"Diff · <key>"` with status badge and masked/pretty-printed LCS line diff
- **AND** when line counts exceed `2000` or `n * m > 250,000`, diff falls back to all removed lines followed by all added lines
- **AND** `Esc`, `d`, `q`, or `Enter` closes the modal
- **WHEN** the user presses `d` (or `: s d`) on an unchanged entry
- **THEN** status shows `"No unsaved changes for \"<key>\"."`
