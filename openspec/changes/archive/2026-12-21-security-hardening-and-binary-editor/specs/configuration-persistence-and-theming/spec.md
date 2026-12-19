## ADDED Requirements

### Requirement: Atomic Private Non-Symlink File Writes
All writes to `config.toml` and `last-selection.json` MUST protect user settings from symlink attacks and overly permissive file modes.

#### Scenario: Safe atomic file creation and replacement
- **WHEN** writing `config.toml` or `last-selection.json`
- **THEN** if the target path is a symlink, the write is refused with a permission-denied error
- **AND** the parent directory is ensured with Unix mode `0o700`
- **AND** content is written to a new sibling temp file (`create_new`, mode `0o600`), flushed, and atomically renamed into place
