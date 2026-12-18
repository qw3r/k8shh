## ADDED Requirements

### Requirement: List-Level Undo and Redo History
The application SHALL maintain a 200-step undo/redo history for working-copy entry mutations, deduplicating consecutive identical snapshots and clearing redo history upon any new edit.

#### Scenario: Undo and redo operations
- **WHEN** the user presses `Ctrl+u` in `Browse` mode
- **THEN** the previous working-copy snapshot is restored, `selected_index` is clamped, and status reads `"Undid last change."` (or `"Nothing to undo."` if empty)
- **WHEN** the user presses `Ctrl+r` in `Browse` mode
- **THEN** the next undone snapshot is re-applied and status reads `"Redid change."` (or `"Nothing to redo."` if empty)

#### Scenario: Fresh blank collapse and history reset
- **WHEN** a user adds a blank entry and immediately names it
- **THEN** the add and initial naming collapse cleanly without leaving an intermediate unnamed undo step
- **WHEN** a secret is loaded, cleared, or saved
- **THEN** the undo/redo stack is cleared

### Requirement: OSC 52 Clipboard Copy and Per-Key Diff Modal
The application SHALL copy non-binary values using OSC 52 terminal escape sequences and SHALL display a scrollable per-key LCS line diff modal for any changed, added, or renamed entry.

#### Scenario: Copying selected entry value
- **WHEN** the user presses `y` on a non-binary entry in `Browse` List focus
- **THEN** the value is written via `\x1b]52;c;<base64>\x07` and status confirms `"Copied value to clipboard."`
- **WHEN** the user presses `y` on a binary entry
- **THEN** status shows `"Binary value cannot be copied as text."`

#### Scenario: Opening and navigating the KeyDiff modal
- **WHEN** the user presses `d` on an entry with unsaved changes
- **THEN** the `KeyDiff` modal opens titled `"Diff · <key>"` with status badge and masked/pretty-printed LCS line diff
- **AND** `Esc`, `d`, `q`, or `Enter` closes the modal
- **WHEN** the user presses `d` on an unchanged entry
- **THEN** status shows `"No unsaved changes for \"<key>\"."`
