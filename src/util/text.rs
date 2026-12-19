use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Maximum paste payload accepted (1 MiB, matching etcd / Kubernetes Secret limits).
pub const MAX_PASTE_BYTES: usize = 1024 * 1024;

/// Whether `ch` is a Unicode Bidirectional override/isolate control character
/// that can visually spoof diffs or filenames in a terminal.
pub fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{061C}'
            | '\u{200E}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
    )
}

/// Sanitize an untrusted string for safe multiline terminal rendering.
/// Neutralizes C0/C1 control characters (including ESC `\x1b`, BEL `\x07`, CSI `\u{9b}`,
/// OSC `\u{9d}`, CR `\r`) and Unicode BiDi overrides so untrusted Kubernetes Secret
/// values, keys, or error messages cannot inject terminal escape sequences.
pub fn sanitize_for_terminal(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch == '\n' {
            out.push('\n');
        } else if ch == '\t' {
            out.push_str("    ");
        } else if ch == '\r' || is_bidi_control(ch) {
            // Drop CR and BiDi spoofing controls.
        } else if ch == '\x1b' {
            out.push('␛');
        } else if ch.is_control() {
            out.push('\u{FFFD}');
        } else {
            out.push(ch);
        }
    }
    out
}

/// Sanitize an untrusted string for single-line terminal rendering (replaces `\n` with `↵`).
pub fn sanitize_single_line(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch == '\n' {
            out.push('↵');
        } else if ch == '\t' {
            out.push(' ');
        } else if ch == '\r' || is_bidi_control(ch) {
            // Drop CR and BiDi controls.
        } else if ch == '\x1b' {
            out.push('␛');
        } else if ch.is_control() {
            out.push('\u{FFFD}');
        } else {
            out.push(ch);
        }
    }
    out
}

/// Sanitize bracketed-paste text before inserting into an input buffer.
/// Strips C0/C1 control characters (including `\0` and `\x1b`) and BiDi overrides,
/// and caps length at `MAX_PASTE_BYTES`.
pub fn sanitize_paste(s: &str, allow_newlines: bool) -> String {
    let mut out = String::with_capacity(s.len().min(MAX_PASTE_BYTES));
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if out.len() >= MAX_PASTE_BYTES {
            break;
        }
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            if allow_newlines {
                out.push('\n');
            }
        } else if ch == '\n' {
            if allow_newlines {
                out.push('\n');
            }
        } else if ch == '\t' {
            out.push('\t');
        } else if ch.is_control() || is_bidi_control(ch) {
            // Drop NUL, ESC, and other control / BiDi characters on paste.
        } else {
            out.push(ch);
        }
    }
    out
}

/// Terminal display cell width of a string (after neutralizing control characters).
pub fn display_width(s: &str) -> usize {
    let clean = sanitize_single_line(s);
    UnicodeWidthStr::width(clean.as_str())
}

/// Truncate `s` to fit within `max_cells` terminal columns, appending `…` if truncated.
/// Also neutralizes terminal escape sequences and BiDi control characters.
pub fn truncate_display(s: &str, max_cells: usize) -> String {
    if max_cells == 0 {
        return String::new();
    }
    let clean = sanitize_single_line(s);
    if UnicodeWidthStr::width(clean.as_str()) <= max_cells {
        return clean;
    }
    if max_cells == 1 {
        return "…".to_string();
    }
    let limit = max_cells - 1;
    let mut out = String::new();
    let mut used = 0usize;
    for ch in clean.chars() {
        let w = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + w > limit {
            break;
        }
        out.push(ch);
        used += w;
    }
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_width_and_truncate_handle_ascii_and_wide_chars() {
        assert_eq!(display_width("hello"), 5);
        assert_eq!(display_width("日本語"), 6);
        assert_eq!(truncate_display("hello", 5), "hello");
        assert_eq!(truncate_display("hello world", 6), "hello…");
        // Each CJK char is 2 cells wide: max_cells=5 -> limit 4 -> 2 chars (4 cells) + '…' (1 cell) = 5 cells
        let t = truncate_display("日本語テスト", 5);
        assert_eq!(t, "日本…");
        assert!(display_width(&t) <= 5);
    }

    #[test]
    fn sanitize_neutralizes_ansi_osc_and_bidi_controls() {
        let malicious = "\x1b]52;c;YWJj\x07hello\u{202e}dlrow\u{9b}2J";
        let clean = sanitize_for_terminal(malicious);
        assert!(!clean.contains('\x1b'));
        assert!(!clean.contains('\x07'));
        assert!(!clean.contains('\u{202e}'));
        assert!(!clean.contains('\u{9b}'));
        assert!(clean.contains("hello"));

        let pasted = sanitize_paste("abc\x1b[31m\0\r\ndef", false);
        assert_eq!(pasted, "abc[31mdef");
        let pasted_ml = sanitize_paste("abc\x1b[31m\0\r\ndef", true);
        assert_eq!(pasted_ml, "abc[31m\ndef");
    }
}
