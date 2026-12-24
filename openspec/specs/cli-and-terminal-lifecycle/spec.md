# cli-and-terminal-lifecycle Specification

## Purpose
Defines the command-line interface, interactive TTY requirement, terminal setup and teardown guarantees, responsive main screen layout, status and loading overlays, and floating dimmed modal framing.

## Requirements

### Requirement: CLI Flags and TTY Guard
The application SHALL parse CLI flags before checking for an interactive terminal, supporting version display, help output, and the `--mock` flag. It MUST NOT expose headless `export` or `import` CLI subcommands and MUST refuse to start the TUI when stdout is not a TTY.

#### Scenario: Version and help flags work without a TTY
- **WHEN** the user invokes `k8shh -v`, `k8shh --version`, `k8shh -h`, or `k8shh --help` with stdout redirected
- **THEN** the application prints the version or help text and exits with code `0`

#### Scenario: Non-TTY launch fails cleanly
- **WHEN** the user invokes `k8shh` while stdout is not an interactive TTY
- **THEN** the application writes `"k8shh requires an interactive terminal (TTY)."` to stderr and exits with code `1`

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

### Requirement: Status Messages and Blocking Loading Overlay
The application SHALL auto-dismiss informational and success status messages after 3 seconds while keeping error messages sticky, and SHALL display a blocking animated loading modal during asynchronous startup and cluster operations.

#### Scenario: Blocking KITT loading modal
- **WHEN** an asynchronous load or save is in progress
- **THEN** a centered rounded modal renders a 7-cell ping-pong scanner bar (`░▒▓█▓▒░` advancing every 60ms), the loading message, and `^q quit`
- **AND** all input except quit is ignored while loading

### Requirement: Floating Dimmed Modals and Mouse Wheel Scrolling
When any overlay modal or loading screen is active, the application SHALL dim the underlying secret list and render the modal centered over the middle panel. Mouse wheel scroll events MUST scroll the active list or scrollable modal.

#### Scenario: Overlay modal framing
- **WHEN** a modal overlay opens
- **THEN** the underlying list is dimmed and the modal renders centered over the middle panel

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

### Requirement: Terminal Output and Bracketed Paste Sanitization
The application SHALL sanitize all untrusted cluster text and bracketed paste input to prevent terminal escape injection, BiDi spoofing, and excessive memory consumption.

#### Scenario: Terminal output control-character sanitization
- **WHEN** secret keys, values, or error messages are rendered to the terminal
- **THEN** ESC (`\x1b`) is replaced with `␛`, `\r` and Unicode BiDi controls (`U+061C`, `U+200E..=200F`, `U+202A..=202E`, `U+2066..=2069`) are dropped, and other C0/C1 control characters are replaced with `` (`\u{FFFD}`)
- **AND** tabs expand to 4 spaces in multiline mode or 1 space in single-line mode, and `\n` becomes `↵` in single-line mode

#### Scenario: Bracketed paste size cap and normalization
- **WHEN** text is pasted into any input field or modal editor
- **THEN** input is capped at `1,048,576` bytes (1 MiB), BiDi and control characters (except `\t` and allowed `\n`) are dropped, and `\r\n`/`\r` normalize to `\n` in multiline editors or are stripped in single-line inputs

#### Scenario: Unicode cell-width truncation
- **WHEN** displayed text exceeds its column budget
- **THEN** truncation measures grapheme/character terminal display width (including wide CJK/emoji cells) and appends `…` without exceeding the allotted cell width
