## ADDED Requirements

### Requirement: Global Shortcuts and Help Cheatsheet Modal
The application SHALL reserve `Ctrl+Q`/`Ctrl+C` for quitting (never plain `q` in Browse mode) and SHALL provide a scrollable `Help` cheatsheet modal toggled with `?`.

#### Scenario: Quit shortcut behavior
- **WHEN** the user presses `Ctrl+Q` or `Ctrl+C` while loading or while already in `ConfirmDiscard` for quit
- **THEN** the application exits immediately
- **WHEN** the user presses `Ctrl+Q` or `Ctrl+C` with unsaved changes
- **THEN** the `ConfirmDiscard` modal opens before exiting
- **WHEN** the user presses plain `q` in `Browse` mode
- **THEN** the application does not quit

#### Scenario: Help modal open, clamped scroll, and close
- **WHEN** the user presses `?` outside text-editing modes
- **THEN** the `Help` modal opens showing categorized keybindings for Navigation & Global, Editing & Cluster Actions, Backups, and Value Modal & Text Input
- **AND** scrolling clamps strictly within content bounds with no overshoot; pressing `Esc`, `q`, or `?` closes it

#### Scenario: Global theme and mask shortcuts
- **WHEN** the user is not in a text-editing mode
- **THEN** pressing `T` opens the theme selector and pressing `Alt+h` (`⌥h` on macOS) cycles the secret mask mode
