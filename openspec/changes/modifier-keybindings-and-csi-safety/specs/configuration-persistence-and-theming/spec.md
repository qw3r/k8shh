## MODIFIED Requirements

### Requirement: Built-In Themes, NO_COLOR Support, and Theme Picker
The application SHALL ship six built-in color themes (`crush` default, `amber`, `catppuccin-mocha`, `tokyo-night`, `nord`, `dracula`), honor the `NO_COLOR` environment variable, and provide a live theme picker opened with `Ctrl+T` (or `: v t` via the Action Menu) that persists the selection to `config.toml`. Bare `T` and `t` MUST NOT open the theme picker.

#### Scenario: Applying and persisting a theme
- **WHEN** the user presses `Ctrl+T` outside text-editing modes (or selects `: v t` in the Action Menu) to open `ThemeSelect` and presses `Enter` on a theme
- **THEN** the theme applies immediately and updates the top-level `theme = "<name>"` line in `config.toml`

#### Scenario: NO_COLOR disables ANSI palette colors
- **WHEN** `NO_COLOR` is set and non-empty
- **THEN** all UI and syntax color roles resolve to terminal default (`Reset`)
