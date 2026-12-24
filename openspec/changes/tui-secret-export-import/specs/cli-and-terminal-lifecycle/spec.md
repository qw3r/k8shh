## MODIFIED Requirements

### Requirement: CLI Flags and TTY Guard
The application SHALL parse CLI flags before checking for an interactive terminal, supporting version display, help output, and the `--mock` flag. It MUST NOT expose headless `export` or `import` CLI subcommands and MUST refuse to start the TUI when stdout is not a TTY.

#### Scenario: Version and help flags work without a TTY
- **WHEN** the user invokes `k8shh -v`, `k8shh --version`, `k8shh -h`, or `k8shh --help` with stdout redirected
- **THEN** the application prints the version or help text and exits with code `0`

#### Scenario: Non-TTY launch fails cleanly
- **WHEN** the user invokes `k8shh` while stdout is not an interactive TTY
- **THEN** the application writes `"k8shh requires an interactive terminal (TTY)."` to stderr and exits with code `1`

### Requirement: Global Shortcuts and Help Cheatsheet Modal
The application SHALL reserve `Ctrl+Q`/`Ctrl+C` for quitting (never plain `q` in Browse mode) and SHALL provide a scrollable `Help` cheatsheet modal toggled with `?`, including the `E` (Shift+E, export) and `I` (Shift+I, import) shortcuts.

#### Scenario: Quit shortcut behavior
- **WHEN** the user presses `Ctrl+Q` or `Ctrl+C` while loading or while already in `ConfirmDiscard` for quit
- **THEN** the application exits immediately
- **WHEN** the user presses `Ctrl+Q` or `Ctrl+C` with unsaved changes
- **THEN** the `ConfirmDiscard` modal opens before exiting
- **WHEN** the user presses plain `q` in `Browse` mode
- **THEN** the application does not quit

#### Scenario: Help modal open, clamped scroll, and close
- **WHEN** the user presses `?` outside text-editing modes
- **THEN** the `Help` modal opens showing categorized keybindings for Navigation & Global, Editing & Cluster Actions (including `E` for Export and `I` for Import), Backups, and Value Modal & Text Input
- **AND** scrolling clamps strictly within content bounds with no overshoot; pressing `Esc`, `q`, or `?` closes it

#### Scenario: Global theme and mask shortcuts
- **WHEN** the user is not in a text-editing mode
- **THEN** pressing `T` opens the theme selector and pressing `Alt+h` (`⌥h` on macOS) cycles the secret mask mode
