use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Terminal display cell width of a string.
pub fn display_width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}

/// Truncate `s` to fit within `max_cells` terminal columns, appending `…` if truncated.
pub fn truncate_display(s: &str, max_cells: usize) -> String {
    if max_cells == 0 {
        return String::new();
    }
    if display_width(s) <= max_cells {
        return s.to_string();
    }
    if max_cells == 1 {
        return "…".to_string();
    }
    let limit = max_cells - 1;
    let mut out = String::new();
    let mut used = 0usize;
    for ch in s.chars() {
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
}
