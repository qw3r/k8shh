use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::theme::Theme;
use crate::util::json_highlight::highlight_json_line;

/// Result of handling a key event in `MultilineEditor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MultilineAction {
    None,
    Changed,
    Exit,
}

/// Resolved `{ line, col }` position for a flat char cursor index.
#[derive(Debug, Clone)]
pub struct Located<'a> {
    pub line: usize,
    pub col: usize,
    pub lines: Vec<&'a str>,
    /// Start char index of each line in the full string.
    pub starts: Vec<usize>,
}

/// Resolve a flat char-based cursor index into `{ line, col }`.
pub fn locate(value: &str, cursor: usize) -> Located<'_> {
    let lines: Vec<&str> = value.split('\n').collect();
    let mut starts = Vec::with_capacity(lines.len());
    let mut offset = 0usize;
    for l in &lines {
        starts.push(offset);
        offset += l.chars().count() + 1; // +1 for '\n'
    }
    let mut line = 0usize;
    for (i, &start) in starts.iter().enumerate() {
        if cursor >= start {
            line = i;
        } else {
            break;
        }
    }
    let col = cursor.saturating_sub(starts[line]);
    Located {
        line,
        col,
        lines,
        starts,
    }
}

fn char_to_byte(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(s.len())
}

/// Handle a key event for a controlled multiline string + char cursor.
pub fn handle_multiline_key(
    value: &mut String,
    cursor: &mut usize,
    key: KeyEvent,
) -> MultilineAction {
    let total_chars = value.chars().count();
    *cursor = (*cursor).min(total_chars);

    match key.code {
        KeyCode::Esc => MultilineAction::Exit,
        KeyCode::Left => {
            *cursor = cursor.saturating_sub(1);
            MultilineAction::None
        }
        KeyCode::Right => {
            *cursor = (*cursor + 1).min(total_chars);
            MultilineAction::None
        }
        KeyCode::Up => {
            let loc = locate(value, *cursor);
            if loc.line > 0 {
                let target = loc.line - 1;
                let target_len = loc.lines[target].chars().count();
                let new_col = loc.col.min(target_len);
                *cursor = loc.starts[target] + new_col;
            }
            MultilineAction::None
        }
        KeyCode::Down => {
            let loc = locate(value, *cursor);
            if loc.line + 1 < loc.lines.len() {
                let target = loc.line + 1;
                let target_len = loc.lines[target].chars().count();
                let new_col = loc.col.min(target_len);
                *cursor = loc.starts[target] + new_col;
            }
            MultilineAction::None
        }
        KeyCode::Home => {
            let loc = locate(value, *cursor);
            *cursor = loc.starts[loc.line];
            MultilineAction::None
        }
        KeyCode::End => {
            let loc = locate(value, *cursor);
            *cursor = loc.starts[loc.line] + loc.lines[loc.line].chars().count();
            MultilineAction::None
        }
        KeyCode::Enter => {
            let b = char_to_byte(value, *cursor);
            value.insert(b, '\n');
            *cursor += 1;
            MultilineAction::Changed
        }
        KeyCode::Backspace => {
            if *cursor > 0 {
                let start = char_to_byte(value, *cursor - 1);
                let end = char_to_byte(value, *cursor);
                value.replace_range(start..end, "");
                *cursor -= 1;
                MultilineAction::Changed
            } else {
                MultilineAction::None
            }
        }
        KeyCode::Delete => {
            if *cursor < total_chars {
                let start = char_to_byte(value, *cursor);
                let end = char_to_byte(value, *cursor + 1);
                value.replace_range(start..end, "");
                MultilineAction::Changed
            } else {
                MultilineAction::None
            }
        }
        KeyCode::Char(c) => {
            if key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            {
                return MultilineAction::None;
            }
            let b = char_to_byte(value, *cursor);
            value.insert(b, c);
            *cursor += 1;
            MultilineAction::Changed
        }
        _ => MultilineAction::None,
    }
}

fn render_cursor_line(text: &str, col: usize, width: usize) -> Line<'static> {
    let w = width.max(1);
    let chars: Vec<char> = text.chars().collect();
    let h_offset = if col > w.saturating_sub(1) {
        col - (w - 1)
    } else {
        0
    };
    let end = (h_offset + w).min(chars.len());
    let local_col = col.saturating_sub(h_offset);

    let before: String = chars[h_offset..h_offset + local_col.min(end - h_offset)]
        .iter()
        .collect();
    let at_idx = h_offset + local_col;
    let at: String = chars.get(at_idx).copied().unwrap_or(' ').to_string();
    let after: String = if at_idx + 1 < end {
        chars[at_idx + 1..end].iter().collect()
    } else {
        String::new()
    };

    let mut spans = Vec::new();
    if !before.is_empty() {
        spans.push(Span::raw(before));
    }
    spans.push(Span::styled(
        at,
        Style::default().add_modifier(Modifier::REVERSED),
    ));
    if !after.is_empty() {
        spans.push(Span::raw(after));
    }
    Line::from(spans)
}

/// Render a windowed multiline editor in `area`.
pub fn render_multiline_editor(
    frame: &mut Frame,
    area: Rect,
    value: &str,
    cursor: usize,
    is_active: bool,
    highlight_json: bool,
    theme: &Theme,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let height = area.height as usize;
    let width = area.width as usize;
    let loc = locate(value, cursor);
    let max_start = loc.lines.len().saturating_sub(height);
    let start = loc.line.saturating_sub(height / 2).min(max_start);

    let mut rendered_lines = Vec::with_capacity(height);
    for i in 0..height {
        let idx = start + i;
        if idx >= loc.lines.len() {
            rendered_lines.push(Line::from(Span::styled(
                "~",
                Style::default().add_modifier(Modifier::DIM),
            )));
            continue;
        }
        let text = loc.lines[idx];
        if idx == loc.line && is_active {
            rendered_lines.push(render_cursor_line(text, loc.col, width));
        } else if highlight_json && !text.is_empty() {
            rendered_lines.push(highlight_json_line(text, theme));
        } else if !text.is_empty() {
            rendered_lines.push(Line::from(Span::raw(text.to_string())));
        } else {
            rendered_lines.push(Line::from(Span::raw(" ")));
        }
    }

    frame.render_widget(Paragraph::new(rendered_lines), area);
}
