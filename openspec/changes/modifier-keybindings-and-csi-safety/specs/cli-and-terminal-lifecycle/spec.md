## MODIFIED Requirements

### Requirement: Minimum Terminal Size and Responsive 3-Band Layout
The main screen SHALL render a 3-band vertical layout inside terminals of at least `40×10` cells: a 2-row toolbar, a rounded titled middle panel, and a 2-row status/keybind bar with concise legends (and a clear resize bar/indicator when in `Mode::Resize`). Below `40×10`, it MUST display a centered size warning.

#### Scenario: Terminal smaller than minimum dimensions
- **WHEN** terminal width is less than `40` or height is less than `10`
- **THEN** the screen displays only the centered message `"Terminal too small (<w>×<h>, min 40×10)"`

#### Scenario: Middle titled panel and status bar
- **WHEN** the main screen renders
- **THEN** the middle panel uses a btop-style rounded border titled `╭─ <ns>/<sec> · <N> key(s) ───╮` (or `no secret loaded`)
- **AND** status bar row 0 shows the active mode badge, secret name (or `—`), and right-aligned `● unsaved` or `○ clean`
- **AND** status bar row 1 shows the active status message, the `Mode::Resize` indicator (`←/→ or h/l resize · Enter/Esc done`) when resizing, or the concise `Browse` keybind legend featuring `:` (menu), `^S` (save), `^U/^R` (undo/redo), `a`/`n`/`d`/`v`/`y`/`b`, `/`, and `?`

### Requirement: Global Shortcuts and Help Cheatsheet Modal
The application SHALL reserve `Ctrl+Q`/`Ctrl+C` for quitting (never plain `q` in Browse mode) and SHALL provide a scrollable `Help` cheatsheet modal toggled with `?` (or `: v ?`), documenting the `:` Action Menu (all five groups), `Mode::Resize`, and the ANSI-safe direct `Browse` keymap.

#### Scenario: Quit shortcut behavior
- **WHEN** the user presses `Ctrl+Q` or `Ctrl+C` while loading or while already in `ConfirmDiscard` for quit
- **THEN** the application exits immediately
- **WHEN** the user presses `Ctrl+Q` or `Ctrl+C` with unsaved changes
- **THEN** the `ConfirmDiscard` modal opens before exiting
- **WHEN** the user presses plain `q` in `Browse` mode
- **THEN** the application does not quit

#### Scenario: Help modal open, clamped scroll, and close
- **WHEN** the user presses `?` outside text-editing modes (or selects `: v ?`)
- **THEN** the `Help` modal opens showing categorized keybindings for Navigation & Global, the `:` Action Menu (`f` File, `s` Secret / Cluster including `: s r` Reload, `b` Backups, `e` Entry, `v` View & Display including `: v r` Resize mode), Direct List Keys, and Value Modal & Text Input
- **AND** scrolling clamps strictly within content bounds with no overshoot; pressing `Esc`, `q`, or `?` closes it

#### Scenario: Global theme and mask shortcuts
- **WHEN** the user is not in a text-editing mode
- **THEN** pressing `Ctrl+T` opens the theme selector and pressing `Alt+h` / `Alt+H` / `˙` cycles the secret mask mode
- **AND** bare `T`, bare `t`, and bare `H` do not trigger these actions
