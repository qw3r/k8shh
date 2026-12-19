## ADDED Requirements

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
