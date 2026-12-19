use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use crate::theme::Theme;

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn scan_string_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                i += 2;
            }
            b'"' => return Some(i + 1),
            _ => {
                i += 1;
            }
        }
    }
    None
}

fn scan_number_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    if bytes.get(i) == Some(&b'-') {
        i += 1;
    }
    let digit_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == digit_start {
        return None;
    }
    if bytes.get(i) == Some(&b'.') && bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
    }
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        let mut exp = i + 1;
        if matches!(bytes.get(exp), Some(b'+' | b'-')) {
            exp += 1;
        }
        let exp_digits = exp;
        while exp < bytes.len() && bytes[exp].is_ascii_digit() {
            exp += 1;
        }
        if exp > exp_digits {
            i = exp;
        }
    }
    Some(i)
}

fn match_keyword(line: &str, bytes: &[u8], i: usize, kw: &str) -> bool {
    if i > 0 && is_word_byte(bytes[i - 1]) {
        return false;
    }
    if !line[i..].starts_with(kw) {
        return false;
    }
    let end = i + kw.len();
    end == bytes.len() || !is_word_byte(bytes[end])
}

/// Render a single line of JSON with syntax colors. Strings followed by `:` are
/// treated as keys. Anything unrecognized is emitted as plain text, so this is
/// safe to run on partially-invalid JSON while the user is editing.
pub fn highlight_json_line(line: &str, theme: &Theme) -> Line<'static> {
    let clean = crate::util::text::sanitize_single_line(line);
    let line = clean.as_str();
    let bytes = line.as_bytes();
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut plain_start = 0;
    let mut i = 0;

    let flush_plain = |spans: &mut Vec<Span<'static>>, start: usize, end: usize| {
        if end > start {
            spans.push(Span::raw(line[start..end].to_string()));
        }
    };

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"'
            && let Some(end) = scan_string_end(bytes, i)
        {
            flush_plain(&mut spans, plain_start, i);
            let is_key = line[end..].trim_start().starts_with(':');
            let color = if is_key {
                theme.syntax.key
            } else {
                theme.syntax.string
            };
            spans.push(Span::styled(
                line[i..end].to_string(),
                Style::default().fg(color),
            ));
            i = end;
            plain_start = i;
            continue;
        }

        if matches!(b, b'{' | b'}' | b'[' | b']' | b',' | b':') {
            flush_plain(&mut spans, plain_start, i);
            spans.push(Span::styled(
                line[i..i + 1].to_string(),
                Style::default().add_modifier(Modifier::DIM),
            ));
            i += 1;
            plain_start = i;
            continue;
        }

        if (b == b'-' || b.is_ascii_digit())
            && let Some(end) = scan_number_end(bytes, i)
        {
            flush_plain(&mut spans, plain_start, i);
            spans.push(Span::styled(
                line[i..end].to_string(),
                Style::default().fg(theme.syntax.number),
            ));
            i = end;
            plain_start = i;
            continue;
        }

        if match_keyword(line, bytes, i, "true") {
            flush_plain(&mut spans, plain_start, i);
            spans.push(Span::styled(
                "true".to_string(),
                Style::default().fg(theme.syntax.bool),
            ));
            i += 4;
            plain_start = i;
            continue;
        }

        if match_keyword(line, bytes, i, "false") {
            flush_plain(&mut spans, plain_start, i);
            spans.push(Span::styled(
                "false".to_string(),
                Style::default().fg(theme.syntax.bool),
            ));
            i += 5;
            plain_start = i;
            continue;
        }

        if match_keyword(line, bytes, i, "null") {
            flush_plain(&mut spans, plain_start, i);
            spans.push(Span::styled(
                "null".to_string(),
                Style::default()
                    .fg(theme.syntax.null)
                    .add_modifier(Modifier::DIM),
            ));
            i += 4;
            plain_start = i;
            continue;
        }

        let ch_len = line[i..].chars().next().map_or(1, char::len_utf8);
        i += ch_len;
    }

    flush_plain(&mut spans, plain_start, bytes.len());
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::get_theme;

    #[test]
    fn highlights_keys_strings_numbers_bools_null_and_punct() {
        let theme = get_theme("crush").unwrap();
        let line = highlight_json_line(
            r#"  "host": "localhost", "port": 5432, "ok": true, "x": null"#,
            &theme,
        );
        let texts: Vec<&str> = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(
            texts,
            vec![
                "  ",
                "\"host\"",
                ":",
                " ",
                "\"localhost\"",
                ",",
                " ",
                "\"port\"",
                ":",
                " ",
                "5432",
                ",",
                " ",
                "\"ok\"",
                ":",
                " ",
                "true",
                ",",
                " ",
                "\"x\"",
                ":",
                " ",
                "null",
            ]
        );
        assert_eq!(line.spans[1].style.fg, Some(theme.syntax.key));
        assert_eq!(line.spans[4].style.fg, Some(theme.syntax.string));
        assert_eq!(line.spans[10].style.fg, Some(theme.syntax.number));
        assert_eq!(line.spans[16].style.fg, Some(theme.syntax.bool));
        assert_eq!(line.spans[22].style.fg, Some(theme.syntax.null));
    }

    #[test]
    fn handles_partial_invalid_json_safely() {
        let theme = get_theme("amber").unwrap();
        let line = highlight_json_line(r#"{"unclosed: 123"#, &theme);
        assert!(!line.spans.is_empty());
    }
}
