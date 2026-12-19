## ADDED Requirements

### Requirement: Binary Armored Base64 Preview, Hex Dump, and Editing
The modal SHALL display binary entries as standard Base64 (`binary (armored)`), allow toggling a 16-byte offset+hex+ASCII dump (`binary (hex)`) in `View` mode, and allow editing armored Base64 text in `Edit` mode without losing binary fidelity.

#### Scenario: Toggling hex dump in View mode
- **WHEN** a binary entry is open in `View` mode and the user presses `x` or `Alt+f` (`⌥f`)
- **THEN** the view toggles between armored Base64 and a 16-byte-per-row hex+ASCII dump (`{offset:08x}  {hex} |{ascii}|`, or `"(empty binary: 0 bytes)"` when empty) and resets scroll to `0`

#### Scenario: Committing edited binary values
- **WHEN** a binary entry is committed unchanged
- **THEN** its exact original raw bytes are preserved without dirtying the secret
- **WHEN** an edited draft decodes as forgiving Base64 (ignoring ASCII whitespace, padded or unpadded) and contains invalid UTF-8 or a `\0` byte
- **THEN** the entry is committed as binary with the decoded bytes
- **WHEN** an edited draft is valid UTF-8 text without NUL (after Base64 decode or as raw text)
- **THEN** the entry is committed as plain UTF-8 text
