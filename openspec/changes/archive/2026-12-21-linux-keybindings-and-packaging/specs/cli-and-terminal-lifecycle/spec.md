## MODIFIED Requirements

### Requirement: Terminal Setup, Event Handling, and Teardown
The application SHALL configure raw mode, alternate screen, bracketed paste, mouse capture, and Kitty keyboard enhancement (`DISAMBIGUATE_ESCAPE_CODES`) when supported, and MUST accept `Press`/`Repeat` key events while restoring the terminal cleanly on exit, panic, or `SIGINT`.

#### Scenario: Graceful exit and panic restoration
- **WHEN** the application exits normally, receives `SIGINT`, or encounters a panic
- **THEN** raw mode is disabled, Kitty keyboard enhancement flags are popped (if enabled), mouse capture and bracketed paste are disabled, the cursor is shown, and the alternate screen is exited

#### Scenario: Key event kinds accepted
- **WHEN** the terminal delivers keyboard events
- **THEN** the application processes `Press` and `Repeat` events and ignores `Release` events

### Requirement: Minimum Terminal Size and Responsive 3-Band Layout
The main screen SHALL render a 3-band vertical layout inside terminals of at least `40×10` cells: a 2-row toolbar, a rounded titled middle panel, and a 2-row status/keybind bar with OS-aware legends. Below `40×10`, it MUST display a centered size warning.

#### Scenario: Terminal smaller than minimum dimensions
- **WHEN** terminal width is less than `40` or height is less than `10`
- **THEN** the screen displays only the centered message `"Terminal too small (<w>×<h>, min 40×10)"`

#### Scenario: Middle titled panel and status bar
- **WHEN** the main screen renders
- **THEN** the middle panel uses a btop-style rounded border titled `╭─ <ns>/<sec> · <N> key(s) ───╮` (or `no secret loaded`)
- **AND** status bar row 0 shows the active mode badge, secret name (or `—`), and right-aligned `● unsaved` or `○ clean`
- **AND** status bar row 1 shows the active status message or OS-aware Browse keybind legend (`⌥h`/`⇧Enter` on macOS; `Alt+h`/`F2/n` elsewhere)
