# configuration-persistence-and-theming Specification

## Purpose
Defines XDG-aware `config.toml` seeding and parsing, per-context `last-selection.json` persistence, six built-in color themes, `NO_COLOR` support, and the live theme selector modal.

## Requirements

### Requirement: Configuration File Seeding and Options
The application SHALL resolve its config file from `$XDG_CONFIG_HOME/k8shh/config.toml` (only when absolute) or `$HOME/.config/k8shh/config.toml`, seeding a commented default TOML file on first run and tolerating missing/invalid files gracefully.

#### Scenario: Supported configuration keys and defaults
- **WHEN** `config.toml` is loaded
- **THEN** it reads optional `theme` and `[secrets].exclude_suffixes` (always prepending built-in `"-backup"` deduplicated)
- **AND** unknown keys are ignored and parse/I/O errors fall back to defaults

### Requirement: Per-Context Selection Persistence
The application SHALL persist the last selected context, namespace, and secret per context in `last-selection.json` alongside `config.toml` on every successful secret load.

#### Scenario: Preserving per-context selections
- **WHEN** a secret finishes loading successfully
- **THEN** `last-selection.json` is updated in camelCase JSON preserving entries for other contexts

### Requirement: Built-In Themes, NO_COLOR Support, and Theme Picker
The application SHALL ship six built-in color themes (`crush` default, `amber`, `catppuccin-mocha`, `tokyo-night`, `nord`, `dracula`), honor the `NO_COLOR` environment variable, and provide a live theme picker that persists the selection to `config.toml`.

#### Scenario: Applying and persisting a theme
- **WHEN** the user opens `ThemeSelect` and presses `Enter` on a theme
- **THEN** the theme applies immediately and updates the top-level `theme = "<name>"` line in `config.toml`

#### Scenario: NO_COLOR disables ANSI palette colors
- **WHEN** `NO_COLOR` is set and non-empty
- **THEN** all UI and syntax color roles resolve to terminal default (`Reset`)

### Requirement: Atomic Private Non-Symlink File Writes
All writes to `config.toml` and `last-selection.json` MUST protect user settings from symlink attacks and overly permissive file modes.

#### Scenario: Safe atomic file creation and replacement
- **WHEN** writing `config.toml` or `last-selection.json`
- **THEN** if the target path is a symlink, the write is refused with a permission-denied error
- **AND** the parent directory is ensured with Unix mode `0o700`
- **AND** content is written to a new sibling temp file (`create_new`, mode `0o600`), flushed, and atomically renamed into place
