## MODIFIED Requirements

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
- **WHEN** the user presses `Ctrl+V` (or fallback `Alt+v` / macOS `√`) on any entry in `Browse` List focus
- **THEN** `ValueModal` opens in `View` mode (`opened_from_view = true`)
- **AND** pressing `e` switches to `Edit`; pressing `Esc` from `Edit` (with valid content) returns to `View` without committing yet
- **AND** bare `v` in `Browse` List focus does not open `ValueModal`
