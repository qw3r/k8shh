# value-editor-modal Specification

## Purpose
Defines the fullscreen value viewer and editor modal, including `View` and `Edit` sub-modes, JSON object/array detection, pretty/compact formatting, syntax highlighting, and multiline text editing.

## Requirements

### Requirement: View and Edit Sub-Modes
The modal SHALL support `View` and `Edit` sub-modes so users can inspect large or formatted values safely before editing and committing changes.

#### Scenario: Switching between View and Edit modes
- **WHEN** the user opens a value in `View` mode
- **THEN** pressing `e` enters `Edit`, pressing `Enter` or `s` commits, and pressing `Esc` cancels
- **WHEN** the user presses `Enter` on a JSON or multiline text entry in `Browse`
- **THEN** `ValueModal` opens directly in `Edit` mode

### Requirement: JSON Detection, Highlighting, and Formatting
The modal SHALL treat trimmed values that parse as JSON objects (`{...}`) or arrays (`[...]`)—not scalars—as JSON, auto-pretty-printing on open and syntax-highlighting keys, strings, numbers, booleans, null, and punctuation.

#### Scenario: JSON pretty-print and minify
- **WHEN** a JSON entry opens in `ValueModal`
- **THEN** it is pretty-printed with 2-space indentation and syntax highlighted
- **AND** pressing `p` (pretty) or `m` (minify) reformats the JSON draft

### Requirement: Multiline Editing
The `Edit` sub-mode SHALL provide a multiline Unicode-aware text editor with vertical and horizontal cursor scrolling, `Enter` newline insertion, and line-editing shortcuts.

#### Scenario: Multiline cursor and editing shortcuts
- **WHEN** editing in `ValueModal` `Edit` mode
- **THEN** `Left`/`Right`/`Up`/`Down`, `Home`/`Ctrl+a`, `End`/`Ctrl+e`, `Enter`, `Backspace`, `Delete`, `Ctrl+k`, and `Ctrl+w` are supported
