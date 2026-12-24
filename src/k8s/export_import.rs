use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use thiserror::Error;

use super::secrets::{decode_secret_bytes, find_duplicate_keys, new_entry_id};
use super::types::Entry;

/// Supported secret export and import formats (JSON default, optional `.env`).
/// YAML is intentionally unsupported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportFormat {
    #[default]
    Json,
    Dotenv,
}

impl ExportFormat {
    /// File extension including leading dot.
    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Json => ".json",
            ExportFormat::Dotenv => ".env",
        }
    }

    /// Human-readable label for UI display.
    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::Json => "JSON",
            ExportFormat::Dotenv => ".env (shell)",
        }
    }

    /// Return the other supported format.
    pub fn toggle(self) -> Self {
        match self {
            ExportFormat::Json => ExportFormat::Dotenv,
            ExportFormat::Dotenv => ExportFormat::Json,
        }
    }
}

/// Swap a default trailing `.json` / `.env` extension when toggling export format.
/// Leaves custom filenames without a matching trailing extension unchanged.
pub fn swap_default_extension(path: &str, target_format: ExportFormat) -> String {
    let lower = path.to_ascii_lowercase();
    match target_format {
        ExportFormat::Json => {
            if lower.ends_with(".env") {
                format!("{}.json", &path[..path.len() - 4])
            } else {
                path.to_string()
            }
        }
        ExportFormat::Dotenv => {
            if lower.ends_with(".json") {
                format!("{}.env", &path[..path.len() - 5])
            } else {
                path.to_string()
            }
        }
    }
}

/// Result of serializing secret entries for export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportResult {
    pub content: String,
    pub exported_count: usize,
    pub skipped_binary: usize,
}

/// Errors produced during export validation, format detection, or strict import parsing.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ExportImportError {
    #[error("Cannot export: secret contains blank key(s).")]
    BlankKey,

    #[error("Cannot export: duplicate key(s): {}", .0.join(", "))]
    DuplicateKeys(Vec<String>),

    #[error("Unsupported format for '{0}'. Only JSON (.json) and .env files are supported.")]
    UnsupportedFormat(String),

    #[error("File is not valid UTF-8: {0}")]
    InvalidUtf8(String),

    #[error("Invalid JSON: {0}")]
    InvalidJson(String),

    #[error("Invalid base64 for binary key '{key}': {message}")]
    InvalidBase64 { key: String, message: String },

    #[error("Import contains a blank key (line {line}).")]
    ImportBlankKeyLine { line: usize },

    #[error("Import contains a blank key in {section}.")]
    ImportBlankKey { section: &'static str },

    #[error("Import contains duplicate key '{key}' (line {line}).")]
    ImportDuplicateKeyLine { key: String, line: usize },

    #[error("Import contains duplicate key '{key}'.")]
    ImportDuplicateKey { key: String },

    #[error(".env line {line}: missing '=' in KEY=VALUE entry.")]
    DotenvMissingEquals { line: usize },

    #[error(".env line {line}: 'export ' prefix is not supported; use plain KEY=VALUE.")]
    DotenvExportPrefix { line: usize },

    #[error(".env line {line}: unclosed single quote.")]
    DotenvUnclosedQuote { line: usize },

    #[error(".env line {line}: unexpected characters after closing single quote.")]
    DotenvTrailingChars { line: usize },

    #[error("I/O error: {0}")]
    Io(String),
}

/// Strict JSON envelope matching Kubernetes Secret `stringData` / `data`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct JsonEnvelope {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_strict_string_map"
    )]
    string_data: Option<BTreeMap<String, String>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_strict_string_map"
    )]
    data: Option<BTreeMap<String, String>>,
}

/// Deserialize a JSON object of string-to-string pairs while rejecting blank
/// keys, duplicate trimmed keys, and non-string scalar values.
fn deserialize_strict_string_map<'de, D>(
    deserializer: D,
) -> Result<Option<BTreeMap<String, String>>, D::Error>
where
    D: Deserializer<'de>,
{
    struct StrictMapVisitor;

    impl<'de> Visitor<'de> for StrictMapVisitor {
        type Value = BTreeMap<String, String>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter
                .write_str("a JSON object mapping non-blank unique string keys to string values")
        }

        fn visit_map<A>(self, mut access: A) -> Result<Self::Value, A::Error>
        where
            A: MapAccess<'de>,
        {
            let mut map = BTreeMap::new();
            let mut seen_trimmed = HashSet::new();

            while let Some((key, value)) = access.next_entry::<String, String>()? {
                let trimmed = key.trim();
                if trimmed.is_empty() {
                    return Err(de::Error::custom("blank key is not allowed"));
                }
                if !seen_trimmed.insert(trimmed.to_string()) {
                    return Err(de::Error::custom(format!("duplicate key '{trimmed}'")));
                }
                map.insert(key, value);
            }

            Ok(map)
        }
    }

    deserializer.deserialize_map(StrictMapVisitor).map(Some)
}

/// Validate entries before exporting (reject blank keys and duplicate trimmed keys).
pub fn validate_entries_for_export(entries: &[Entry]) -> Result<(), ExportImportError> {
    if entries.iter().any(|e| e.key.trim().is_empty()) {
        return Err(ExportImportError::BlankKey);
    }
    let dupes = find_duplicate_keys(entries);
    if !dupes.is_empty() {
        return Err(ExportImportError::DuplicateKeys(dupes));
    }
    Ok(())
}

/// Serialize entries to the requested export format after validating keys.
pub fn export_entries(
    entries: &[Entry],
    format: ExportFormat,
) -> Result<ExportResult, ExportImportError> {
    validate_entries_for_export(entries)?;
    match format {
        ExportFormat::Json => export_json_validated(entries),
        ExportFormat::Dotenv => Ok(export_dotenv_validated(entries)),
    }
}

/// Serialize entries to lossless 2-space pretty-printed JSON.
pub fn export_json(entries: &[Entry]) -> Result<ExportResult, ExportImportError> {
    validate_entries_for_export(entries)?;
    export_json_validated(entries)
}

fn export_json_validated(entries: &[Entry]) -> Result<ExportResult, ExportImportError> {
    let mut string_data = BTreeMap::new();
    let mut data = BTreeMap::new();

    for entry in entries {
        if entry.binary {
            let bytes = entry.raw_bytes.as_deref().unwrap_or_default();
            data.insert(entry.key.clone(), STANDARD.encode(bytes));
        } else {
            string_data.insert(entry.key.clone(), entry.value.clone());
        }
    }

    let envelope = JsonEnvelope {
        string_data: (!string_data.is_empty() || data.is_empty()).then_some(string_data),
        data: (!data.is_empty()).then_some(data),
    };

    let content = serde_json::to_string_pretty(&envelope)
        .map_err(|e| ExportImportError::InvalidJson(e.to_string()))?;

    Ok(ExportResult {
        content,
        exported_count: entries.len(),
        skipped_binary: 0,
    })
}

/// Serialize text entries to sorted POSIX `.env` lines, skipping binary entries.
pub fn export_dotenv(entries: &[Entry]) -> Result<ExportResult, ExportImportError> {
    validate_entries_for_export(entries)?;
    Ok(export_dotenv_validated(entries))
}

fn export_dotenv_validated(entries: &[Entry]) -> ExportResult {
    let mut text_entries = BTreeMap::new();
    let mut skipped_binary = 0usize;

    for entry in entries {
        if entry.binary {
            skipped_binary += 1;
        } else {
            text_entries.insert(entry.key.as_str(), entry.value.as_str());
        }
    }

    let mut content = String::new();
    for (key, value) in &text_entries {
        content.push_str(key);
        content.push('=');
        content.push_str(&format_dotenv_value(value));
        content.push('\n');
    }

    ExportResult {
        content,
        exported_count: text_entries.len(),
        skipped_binary,
    }
}

/// Format a `.env` value safely: plain unquoted when matching `[A-Za-z0-9_./:@+-]+`,
/// otherwise single-quoted with embedded `'` escaped as `'\''`.
pub fn format_dotenv_value(value: &str) -> String {
    if !value.is_empty() && value.bytes().all(is_safe_unquoted_dotenv_byte) {
        return value.to_string();
    }
    let mut out = String::with_capacity(value.len() + 2);
    out.push('\'');
    for ch in value.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

fn is_safe_unquoted_dotenv_byte(b: u8) -> bool {
    matches!(
        b,
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'/' | b':' | b'@' | b'+' | b'-'
    )
}

/// Detect import format from file extension first, then by sniffing file content.
pub fn detect_import_format(path: &Path, content: &str) -> Result<ExportFormat, ExportImportError> {
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let lower = file_name.to_ascii_lowercase();

    if lower.ends_with(".json") {
        return Ok(ExportFormat::Json);
    }
    if lower == ".env" || lower.ends_with(".env") || lower.contains(".env.") {
        return Ok(ExportFormat::Dotenv);
    }
    if lower.ends_with(".yaml") || lower.ends_with(".yml") {
        return Err(ExportImportError::UnsupportedFormat(
            path.display().to_string(),
        ));
    }

    let trimmed = content.trim_start();
    if trimmed.starts_with('{') {
        return Ok(ExportFormat::Json);
    }
    if looks_like_dotenv(trimmed) {
        return Ok(ExportFormat::Dotenv);
    }

    Err(ExportImportError::UnsupportedFormat(
        path.display().to_string(),
    ))
}

fn looks_like_dotenv(content: &str) -> bool {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        return trimmed.contains('=');
    }
    false
}

/// Parse entries using the given format.
pub fn parse_entries(content: &str, format: ExportFormat) -> Result<Vec<Entry>, ExportImportError> {
    match format {
        ExportFormat::Json => parse_json_entries(content),
        ExportFormat::Dotenv => parse_dotenv_entries(content),
    }
}

/// Parse a strict JSON `{ "stringData": ..., "data": ... }` envelope into sorted entries.
pub fn parse_json_entries(content: &str) -> Result<Vec<Entry>, ExportImportError> {
    let envelope: JsonEnvelope =
        serde_json::from_str(content).map_err(|e| ExportImportError::InvalidJson(e.to_string()))?;

    let mut seen_trimmed = HashSet::new();
    let mut entries = Vec::new();

    if let Some(string_data) = envelope.string_data {
        for (key, value) in string_data {
            let trimmed = key.trim();
            if trimmed.is_empty() {
                return Err(ExportImportError::ImportBlankKey {
                    section: "stringData",
                });
            }
            if !seen_trimmed.insert(trimmed.to_string()) {
                return Err(ExportImportError::ImportDuplicateKey {
                    key: trimmed.to_string(),
                });
            }
            entries.push(Entry {
                id: new_entry_id(),
                key,
                value,
                original_key: None,
                binary: false,
                raw_bytes: None,
            });
        }
    }

    if let Some(data) = envelope.data {
        for (key, encoded) in data {
            let trimmed = key.trim();
            if trimmed.is_empty() {
                return Err(ExportImportError::ImportBlankKey { section: "data" });
            }
            if !seen_trimmed.insert(trimmed.to_string()) {
                return Err(ExportImportError::ImportDuplicateKey {
                    key: trimmed.to_string(),
                });
            }
            let bytes =
                STANDARD
                    .decode(&encoded)
                    .map_err(|e| ExportImportError::InvalidBase64 {
                        key: key.clone(),
                        message: e.to_string(),
                    })?;
            let decoded = decode_secret_bytes(&bytes);
            entries.push(Entry {
                id: new_entry_id(),
                key,
                value: decoded.value,
                original_key: None,
                binary: decoded.binary,
                raw_bytes: decoded.raw_bytes,
            });
        }
    }

    entries.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(entries)
}

/// Parse a strict POSIX `.env` file into sorted text entries.
///
/// - Skips blank lines and `#` comment lines.
/// - Requires `KEY=VALUE` (explicitly rejecting `export ` prefix).
/// - Rejects blank keys and duplicate trimmed keys.
/// - Supports unquoted values verbatim and single-quoted values (`'...'`)
///   including multiline content and POSIX `'\''` escapes decoded to `'`.
pub fn parse_dotenv_entries(content: &str) -> Result<Vec<Entry>, ExportImportError> {
    let bytes = content.as_bytes();
    let mut pos = 0usize;
    let mut line = 1usize;
    let mut seen_keys = HashSet::new();
    let mut entries = Vec::new();

    while pos < bytes.len() {
        // Peek current line end (without consuming newline yet).
        let line_start = pos;
        let line_end = find_newline(bytes, pos);
        let raw_line = strip_trailing_cr(&content[line_start..line_end]);
        let trimmed = raw_line.trim();

        // Skip blank lines and comment lines.
        if trimmed.is_empty() || trimmed.starts_with('#') {
            pos = advance_past_newline(bytes, line_end, &mut line);
            continue;
        }

        let start_line = line;

        let Some(eq_idx) = raw_line.find('=') else {
            // Check for bare `export FOO` without `=` to give a clearer error.
            if raw_line.trim_start().starts_with("export ") {
                return Err(ExportImportError::DotenvExportPrefix { line: start_line });
            }
            return Err(ExportImportError::DotenvMissingEquals { line: start_line });
        };

        let raw_key = &raw_line[..eq_idx];
        let trimmed_key_start = raw_key.trim_start();
        if trimmed_key_start.starts_with("export ") {
            return Err(ExportImportError::DotenvExportPrefix { line: start_line });
        }

        let key = raw_key.trim();
        if key.is_empty() {
            return Err(ExportImportError::ImportBlankKeyLine { line: start_line });
        }
        if !seen_keys.insert(key.to_string()) {
            return Err(ExportImportError::ImportDuplicateKeyLine {
                key: key.to_string(),
                line: start_line,
            });
        }

        let value_start = line_start + eq_idx + 1;
        let value = if value_start < bytes.len() && bytes[value_start] == b'\'' {
            let mut val = String::new();
            let mut cursor = value_start + 1;
            let mut closed = false;

            while cursor < bytes.len() {
                if bytes[cursor] == b'\'' {
                    // POSIX single-quote escape: '\'' decodes to a literal '.
                    if bytes[cursor..].starts_with(b"'\\''") {
                        val.push('\'');
                        cursor += 4;
                        continue;
                    }
                    // Closing quote found.
                    cursor += 1;
                    closed = true;
                    break;
                }
                if bytes[cursor] == b'\n' {
                    line += 1;
                }
                let ch = content[cursor..]
                    .chars()
                    .next()
                    .expect("cursor is on a UTF-8 char boundary");
                val.push(ch);
                cursor += ch.len_utf8();
            }

            if !closed {
                return Err(ExportImportError::DotenvUnclosedQuote { line: start_line });
            }

            let rest_end = find_newline(bytes, cursor);
            let trailing = strip_trailing_cr(&content[cursor..rest_end]);
            if !trailing.trim().is_empty() {
                return Err(ExportImportError::DotenvTrailingChars { line });
            }

            pos = advance_past_newline(bytes, rest_end, &mut line);
            val
        } else {
            let val = strip_trailing_cr(&content[value_start..line_end]).to_string();
            pos = advance_past_newline(bytes, line_end, &mut line);
            val
        };

        entries.push(Entry {
            id: new_entry_id(),
            key: key.to_string(),
            value,
            original_key: None,
            binary: false,
            raw_bytes: None,
        });
    }

    entries.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(entries)
}

fn find_newline(bytes: &[u8], start: usize) -> usize {
    let mut i = start;
    while i < bytes.len() && bytes[i] != b'\n' {
        i += 1;
    }
    i
}

fn advance_past_newline(bytes: &[u8], newline_pos: usize, line: &mut usize) -> usize {
    if newline_pos < bytes.len() && bytes[newline_pos] == b'\n' {
        *line += 1;
        newline_pos + 1
    } else {
        newline_pos
    }
}

fn strip_trailing_cr(s: &str) -> &str {
    s.strip_suffix('\r').unwrap_or(s)
}

/// Read a file from disk, detect its format, and strictly parse its entries.
pub fn import_from_path(path: &Path) -> Result<(ExportFormat, Vec<Entry>), ExportImportError> {
    let raw = std::fs::read(path).map_err(|e| ExportImportError::Io(e.to_string()))?;
    let content =
        String::from_utf8(raw).map_err(|e| ExportImportError::InvalidUtf8(e.to_string()))?;
    let format = detect_import_format(path, &content)?;
    let entries = parse_entries(&content, format)?;
    Ok((format, entries))
}

/// Export entries in the given format and write them to `path`.
pub fn write_export_file(
    path: &Path,
    entries: &[Entry],
    format: ExportFormat,
) -> Result<ExportResult, ExportImportError> {
    let result = export_entries(entries, format)?;
    std::fs::write(path, &result.content).map_err(|e| ExportImportError::Io(e.to_string()))?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_entry(key: &str, value: &str) -> Entry {
        Entry {
            id: format!("id_{key}"),
            key: key.to_string(),
            value: value.to_string(),
            original_key: Some(key.to_string()),
            binary: false,
            raw_bytes: None,
        }
    }

    fn bin_entry(key: &str, bytes: Vec<u8>) -> Entry {
        Entry {
            id: format!("id_{key}"),
            key: key.to_string(),
            value: format!("<binary: {} bytes>", bytes.len()),
            original_key: Some(key.to_string()),
            binary: true,
            raw_bytes: Some(bytes),
        }
    }

    #[test]
    fn swap_default_extension_toggles_json_and_dotenv_only() {
        assert_eq!(
            swap_default_extension("secret.json", ExportFormat::Dotenv),
            "secret.env"
        );
        assert_eq!(
            swap_default_extension("secret.env", ExportFormat::Json),
            "secret.json"
        );
        assert_eq!(
            swap_default_extension("dir/SECRET.JSON", ExportFormat::Dotenv),
            "dir/SECRET.env"
        );
        assert_eq!(
            swap_default_extension("dir/SECRET.ENV", ExportFormat::Json),
            "dir/SECRET.json"
        );
        assert_eq!(
            swap_default_extension("custom.txt", ExportFormat::Dotenv),
            "custom.txt"
        );
        assert_eq!(
            swap_default_extension("custom.txt", ExportFormat::Json),
            "custom.txt"
        );
    }

    #[test]
    fn export_json_empty_and_lossless_sorted() {
        let empty = export_json(&[]).unwrap();
        assert_eq!(empty.content, "{\n  \"stringData\": {}\n}");
        assert_eq!(empty.exported_count, 0);
        assert_eq!(empty.skipped_binary, 0);

        let entries = vec![
            text_entry("Z_KEY", "last"),
            bin_entry("TLS_BIN", vec![0xff, 0x00, 0xfe]),
            text_entry("A_KEY", "first"),
        ];
        let exported = export_json(&entries).unwrap();
        assert_eq!(exported.exported_count, 3);
        assert_eq!(exported.skipped_binary, 0);
        let expected_b64 = STANDARD.encode([0xff_u8, 0x00, 0xfe]);
        assert_eq!(
            exported.content,
            format!(
                "{{\n  \"stringData\": {{\n    \"A_KEY\": \"first\",\n    \"Z_KEY\": \"last\"\n  }},\n  \"data\": {{\n    \"TLS_BIN\": \"{expected_b64}\"\n  }}\n}}"
            )
        );

        let text_only = export_json(&[text_entry("FOO", "bar")]).unwrap();
        assert!(!text_only.content.contains("\"data\""));
    }

    #[test]
    fn json_round_trip_preserves_text_and_binary_entries() {
        let entries = vec![
            text_entry("APP_URL", "https://example.com?a=1&b=2"),
            text_entry("MULTILINE", "line1\nline2\n'quoted'"),
            bin_entry("RAW", vec![0x01, 0x00, 0xff, 0x7f]),
        ];
        let exported = export_json(&entries).unwrap();
        let imported = parse_json_entries(&exported.content).unwrap();

        let mut expected_sorted = entries;
        expected_sorted.sort_by(|a, b| a.key.cmp(&b.key));
        assert_eq!(imported.len(), expected_sorted.len());
        for (got, want) in imported.iter().zip(expected_sorted.iter()) {
            assert_eq!(got.key, want.key);
            assert_eq!(got.value, want.value);
            assert_eq!(got.binary, want.binary);
            assert_eq!(got.raw_bytes, want.raw_bytes);
            assert!(got.original_key.is_none());
        }
    }

    #[test]
    fn export_validates_blank_and_duplicate_keys() {
        let blank = vec![text_entry("   ", "val")];
        assert!(matches!(
            export_entries(&blank, ExportFormat::Json),
            Err(ExportImportError::BlankKey)
        ));
        assert!(matches!(
            export_entries(&blank, ExportFormat::Dotenv),
            Err(ExportImportError::BlankKey)
        ));

        let dupes = vec![text_entry("A", "1"), text_entry(" A ", "2")];
        assert!(matches!(
            export_entries(&dupes, ExportFormat::Json),
            Err(ExportImportError::DuplicateKeys(ref ks)) if ks == &vec!["A".to_string()]
        ));
    }

    #[test]
    fn export_dotenv_quoting_sorting_and_binary_skip() {
        let entries = vec![
            text_entry("SIMPLE", "abc_123./:@+-"),
            text_entry("EMPTY", ""),
            text_entry("SPACE", "hello world"),
            text_entry("QUOTE", "it's ok"),
            text_entry("MULTI", "line1\nline2"),
            text_entry("META", "$HOME #comment; echo `id`"),
            bin_entry("BINARY_KEY", vec![0xff, 0x00]),
        ];
        let result = export_dotenv(&entries).unwrap();
        assert_eq!(result.exported_count, 6);
        assert_eq!(result.skipped_binary, 1);
        assert_eq!(
            result.content,
            concat!(
                "EMPTY=''\n",
                "META='$HOME #comment; echo `id`'\n",
                "MULTI='line1\nline2'\n",
                "QUOTE='it'\\''s ok'\n",
                "SIMPLE=abc_123./:@+-\n",
                "SPACE='hello world'\n",
            )
        );
    }

    #[test]
    fn dotenv_round_trip_preserves_text_entries_and_skips_binary() {
        let entries = vec![
            text_entry("PLAIN", "https://example.com:8443/api"),
            text_entry("EMPTY", ""),
            text_entry("SINGLE_QUOTES", "a'b''c"),
            text_entry("MULTILINE", "first\nsecond\n'third'\n"),
            text_entry("SPECIAL", "x=y # not comment $VAR \\n \"double\""),
            bin_entry("SKIP_ME", vec![0xde, 0xad, 0xbe, 0xef]),
        ];
        let exported = export_dotenv(&entries).unwrap();
        assert_eq!(exported.skipped_binary, 1);
        let imported = parse_dotenv_entries(&exported.content).unwrap();

        let mut expected: Vec<&Entry> = entries.iter().filter(|e| !e.binary).collect();
        expected.sort_by(|a, b| a.key.cmp(&b.key));
        assert_eq!(imported.len(), expected.len());
        for (got, want) in imported.iter().zip(expected.iter()) {
            assert_eq!(got.key, want.key);
            assert_eq!(got.value, want.value);
            assert!(!got.binary);
            assert!(got.raw_bytes.is_none());
        }
    }

    #[test]
    fn dotenv_parser_skips_blanks_comments_and_handles_crlf() {
        let content = "# header comment\r\n   \r\n  # indented comment\r\nFOO=bar\r\nQUOTED='line1\nline2'\r\nUNQUOTED=a # b $C\r\n";
        let entries = parse_dotenv_entries(content).unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].key, "FOO");
        assert_eq!(entries[0].value, "bar");
        assert_eq!(entries[1].key, "QUOTED");
        assert_eq!(entries[1].value, "line1\nline2");
        assert_eq!(entries[2].key, "UNQUOTED");
        assert_eq!(entries[2].value, "a # b $C");
    }

    #[test]
    fn dotenv_parser_rejects_malformed_lines_with_line_numbers() {
        assert_eq!(
            parse_dotenv_entries("\nNO_EQUALS").unwrap_err(),
            ExportImportError::DotenvMissingEquals { line: 2 }
        );
        assert_eq!(
            parse_dotenv_entries("export FOO=bar").unwrap_err(),
            ExportImportError::DotenvExportPrefix { line: 1 }
        );
        assert_eq!(
            parse_dotenv_entries("  export FOO").unwrap_err(),
            ExportImportError::DotenvExportPrefix { line: 1 }
        );
        assert_eq!(
            parse_dotenv_entries("=value").unwrap_err(),
            ExportImportError::ImportBlankKeyLine { line: 1 }
        );
        assert_eq!(
            parse_dotenv_entries("A=1\n A =2").unwrap_err(),
            ExportImportError::ImportDuplicateKeyLine {
                key: "A".to_string(),
                line: 2
            }
        );
        assert_eq!(
            parse_dotenv_entries("# ok\nBAD='unclosed\nline3").unwrap_err(),
            ExportImportError::DotenvUnclosedQuote { line: 2 }
        );
        assert_eq!(
            parse_dotenv_entries("BAD='ok'garbage").unwrap_err(),
            ExportImportError::DotenvTrailingChars { line: 1 }
        );
    }

    #[test]
    fn json_parser_rejects_invalid_shapes_unknown_fields_dupes_and_bad_base64() {
        assert!(matches!(
            parse_json_entries("{not json"),
            Err(ExportImportError::InvalidJson(_))
        ));
        assert!(matches!(
            parse_json_entries(r#"{"unknown": {}}"#),
            Err(ExportImportError::InvalidJson(_))
        ));
        assert!(matches!(
            parse_json_entries(r#"{"stringData": {"A": 123}}"#),
            Err(ExportImportError::InvalidJson(_))
        ));
        assert!(matches!(
            parse_json_entries(r#"{"stringData": {"A": true}}"#),
            Err(ExportImportError::InvalidJson(_))
        ));
        assert!(matches!(
            parse_json_entries(r#"{"stringData": {"   ": "x"}}"#),
            Err(ExportImportError::InvalidJson(_))
        ));
        assert!(matches!(
            parse_json_entries(r#"{"stringData": {"A": "1", " A ": "2"}}"#),
            Err(ExportImportError::InvalidJson(_))
        ));
        assert!(matches!(
            parse_json_entries(r#"{"stringData": {"A": "1"}, "data": {"A": "AQ=="}}"#),
            Err(ExportImportError::ImportDuplicateKey { ref key }) if key == "A"
        ));
        assert!(matches!(
            parse_json_entries(r#"{"data": {"BIN": "!!!not-base64!!!"}}"#),
            Err(ExportImportError::InvalidBase64 { ref key, .. }) if key == "BIN"
        ));
    }

    #[test]
    fn detect_import_format_handles_extensions_and_content_sniffing() {
        assert_eq!(
            detect_import_format(Path::new("secret.json"), "").unwrap(),
            ExportFormat::Json
        );
        assert_eq!(
            detect_import_format(Path::new("SECRET.JSON"), "").unwrap(),
            ExportFormat::Json
        );
        assert_eq!(
            detect_import_format(Path::new(".env"), "").unwrap(),
            ExportFormat::Dotenv
        );
        assert_eq!(
            detect_import_format(Path::new(".env.local"), "").unwrap(),
            ExportFormat::Dotenv
        );
        assert_eq!(
            detect_import_format(Path::new("prod.env"), "").unwrap(),
            ExportFormat::Dotenv
        );
        assert_eq!(
            detect_import_format(Path::new("noext"), "  {\"stringData\": {}}").unwrap(),
            ExportFormat::Json
        );
        assert_eq!(
            detect_import_format(Path::new("noext"), "FOO=bar\n").unwrap(),
            ExportFormat::Dotenv
        );
        assert!(matches!(
            detect_import_format(Path::new("secret.yaml"), "foo: bar\n"),
            Err(ExportImportError::UnsupportedFormat(_))
        ));
        assert!(matches!(
            detect_import_format(Path::new("noext"), "foo: bar\n"),
            Err(ExportImportError::UnsupportedFormat(_))
        ));
    }

    #[test]
    fn import_from_path_rejects_non_utf8() {
        let dir =
            std::env::temp_dir().join(format!("k8shh_export_import_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("bad.env");
        std::fs::write(&file, [0xff_u8, 0xfe, 0xfd]).unwrap();
        let err = import_from_path(&file).unwrap_err();
        assert!(matches!(err, ExportImportError::InvalidUtf8(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
