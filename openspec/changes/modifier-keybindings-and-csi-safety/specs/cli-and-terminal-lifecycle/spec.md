## MODIFIED Requirements

### Requirement: Minimum Terminal Size and Responsive 3-Band Layout
The main screen SHALL render a 3-band vertical layout inside terminals of at least `40×10` cells: a 2-row toolbar, a rounded titled middle panel, and a 2-row status/keybind bar with OS-aware legends. Below `40×10`, it MUST display a centered size warning.

#### Scenario: Terminal smaller than minimum dimensions
- **WHEN** terminal width is less than `40` or height is less than `10`
- **THEN** the screen displays only the centered message `"Terminal too small (<w>×<h>, min 40×10)"`

#### Scenario: Middle titled panel and status bar
- **WHEN** the main screen renders
- **THEN** the middle panel uses a btop-style rounded border titled `╭─ <ns>/<sec> · <N> key(s) ───╮` (or `no secret loaded`)
- **AND** status bar row 0 shows the active mode badge, secret name (or `—`), and right-aligned `● unsaved` or `○ clean`
- **AND** status bar row 1 shows the active status message or OS-aware Browse keybind legend using the modifier-based shortcuts (`⌥s`/`⌥r`/`⌥h`/`⌥b`/`⌥⇧B`/`⇧Enter`/`^O`/`^G` on macOS; `Alt+s`/`Alt+r`/`Alt+h`/`Alt+b`/`Alt+Shift+B`/`F2`/`^O`/`^G` elsewhere)

### Requirement: Global Shortcuts and Help Cheatsheet Modal
The application SHALL reserve `Ctrl+Q`/`Ctrl+C` for quitting (never plain `q` in Browse mode) and SHALL provide a scrollable `Help` cheatsheet modal toggled with `?`, reflecting the modifier-based `Browse` keymap (including `Ctrl+O` for export, `Ctrl+G` for import, `Ctrl+T` for theme, `Alt+Shift+B` for overall backups, and `Alt+h` for masking).

#### Scenario: Quit shortcut behavior
- **WHEN** the user presses `Ctrl+Q` or `Ctrl+C` while loading or while already in `ConfirmDiscard` for quit
- **THEN** the application exits immediately
- **WHEN** the user presses `Ctrl+Q` or `Ctrl+C` with unsaved changes
- **THEN** the `ConfirmDiscard` modal opens before exiting
- **WHEN** the user presses plain `q` in `Browse` mode
- **THEN** the application does not quit

#### Scenario: Help modal open, clamped scroll, and close
- **WHEN** the user presses `?` outside text-editing modes
- **THEN** the `Help` modal opens showing categorized keybindings for Navigation & Global, Editing & Cluster Actions (including `Ctrl+O` for Export and `Ctrl+G` for Import), Backups (`Alt+b` / `Alt+Shift+B`), and Value Modal & Text Input
- **AND** scrolling clamps strictly within content bounds with no overshoot; pressing `Esc`, `q`, or `?` closes it

#### Scenario: Global theme and mask shortcuts
- **WHEN** the user is not in a text-editing mode
- **THEN** pressing `Ctrl+T` opens the theme selector and pressing `Alt+h` (`⌥h` / `˙` on macOS) cycles the secret mask mode
- **AND** bare `T` and bare `H` do not trigger these actions
