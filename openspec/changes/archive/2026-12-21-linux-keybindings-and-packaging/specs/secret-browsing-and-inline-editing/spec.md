## MODIFIED Requirements

### Requirement: Add, Delete, and Inline Single-Line Editing
The list SHALL allow adding (`a`), deleting (`Ctrl+d`), renaming (`Shift+Enter`, `F2`, or `n`), and editing single-line non-JSON values inline (`Enter`) using a cursor-based text field.

#### Scenario: Opening name or value edit from Browse
- **WHEN** the user presses `Shift+Enter`, `F2`, or `n` on a non-binary entry
- **THEN** inline `EditName` opens
- **WHEN** the user presses `Enter` on a single-line non-JSON text entry
- **THEN** inline `EditValue` opens; JSON or multiline text opens `ValueModal`
