## MODIFIED Requirements

### Requirement: Secret List Rendering and Adjustable Column Split
The list pane SHALL display entries in a `NAME = VALUE` table with scrolling, change markers, binary `[bin]` Base64 previews, and user-adjustable column widths controlled by `[` / `]` (`<` / `>`).

#### Scenario: Resizing NAME and VALUE columns
- **WHEN** the user presses `[` or `]` in `Browse` List focus
- **THEN** the `NAME` / `VALUE` column split adjusts within minimum column width bounds
- **AND** binary entries show `"[bin]"` followed by truncated Base64 and `" (<len>B)"`

### Requirement: OSC 52 Clipboard Copy and Per-Key Diff Modal
The application SHALL copy non-binary values using OSC 52 terminal escape sequences (capped at `56,000` raw bytes) and SHALL display a scrollable per-key LCS line diff modal with a large-input fallback guard.

#### Scenario: Copying selected entry value
- **WHEN** the user presses `y` on a non-binary entry in `Browse` List focus
- **THEN** the value is written via `\x1b]52;c;<base64>\x07` and status confirms `"Copied value to clipboard."`
- **WHEN** the value exceeds `56,000` raw bytes
- **THEN** an error reports the size limit violation
- **WHEN** the user presses `y` on a binary entry
- **THEN** status shows `"Binary value cannot be copied as text."`

#### Scenario: Opening and navigating the KeyDiff modal
- **WHEN** the user presses `d` on an entry with unsaved changes
- **THEN** the `KeyDiff` modal opens titled `"Diff · <key>"` with status badge and masked/pretty-printed LCS line diff
- **AND** when line counts exceed `2000` or `n * m > 250,000`, diff falls back to all removed lines followed by all added lines
- **AND** `Esc`, `d`, `q`, or `Enter` closes the modal
- **WHEN** the user presses `d` on an unchanged entry
- **THEN** status shows `"No unsaved changes for \"<key>\"."`
