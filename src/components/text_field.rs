use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use crate::util::undo::UndoStack;

/// Result of handling a key event in a `TextFieldState`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextFieldAction {
    None,
    Changed(String),
    Submit(String),
    Cancel,
}

/// Single-line text input state with char-indexed cursor and undo/redo history.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextFieldState {
    pub value: String,
    /// Cursor position in Unicode scalar values (chars).
    pub cursor: usize,
    undo_stack: UndoStack<(String, usize)>,
}

impl TextFieldState {
    pub fn new(initial: impl Into<String>) -> Self {
        let value = initial.into();
        let cursor = value.chars().count();
        Self {
            value,
            cursor,
            undo_stack: UndoStack::default(),
        }
    }

    fn snapshot(&mut self) {
        self.undo_stack.push((self.value.clone(), self.cursor));
    }

    fn char_to_byte(&self, char_idx: usize) -> usize {
        self.value
            .char_indices()
            .nth(char_idx)
            .map(|(b, _)| b)
            .unwrap_or(self.value.len())
    }

    /// Insert pasted text at the cursor (single-line: strips control & BiDi chars).
    pub fn insert_str(&mut self, text: &str) -> TextFieldAction {
        let cleaned = crate::util::text::sanitize_paste(text, false);
        if cleaned.is_empty() {
            return TextFieldAction::None;
        }
        self.snapshot();
        let byte_idx = self.char_to_byte(self.cursor);
        self.value.insert_str(byte_idx, &cleaned);
        self.cursor += cleaned.chars().count();
        TextFieldAction::Changed(self.value.clone())
    }

    fn prev_word_boundary(&self) -> usize {
        let chars: Vec<char> = self.value.chars().collect();
        let mut i = self.cursor.min(chars.len());
        while i > 0 && !chars[i - 1].is_alphanumeric() && chars[i - 1] != '_' {
            i -= 1;
        }
        while i > 0 && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_') {
            i -= 1;
        }
        i
    }

    fn next_word_boundary(&self) -> usize {
        let chars: Vec<char> = self.value.chars().collect();
        let mut i = self.cursor.min(chars.len());
        while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
            i += 1;
        }
        while i < chars.len() && !chars[i].is_alphanumeric() && chars[i] != '_' {
            i += 1;
        }
        i
    }

    /// Column offset of the cursor inside a window of `max_width` cells.
    pub fn cursor_x_offset(&self, max_width: usize) -> u16 {
        let w = max_width.max(1);
        let h_offset = if self.cursor > w.saturating_sub(1) {
            self.cursor - (w - 1)
        } else {
            0
        };
        let local_col = self.cursor.saturating_sub(h_offset);
        let prefix: String = self.value.chars().skip(h_offset).take(local_col).collect();
        crate::util::text::display_width(&prefix).min(w.saturating_sub(1)) as u16
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> TextFieldAction {
        let len = self.value.chars().count();
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);

        if ctrl {
            return match key.code {
                KeyCode::Char('a' | 'A') => {
                    self.cursor = 0;
                    TextFieldAction::None
                }
                KeyCode::Char('e' | 'E') => {
                    self.cursor = len;
                    TextFieldAction::None
                }
                KeyCode::Char('u' | 'U') => {
                    if let Some((v, c)) = self.undo_stack.undo((self.value.clone(), self.cursor)) {
                        self.value = v;
                        self.cursor = c;
                        TextFieldAction::Changed(self.value.clone())
                    } else {
                        TextFieldAction::None
                    }
                }
                KeyCode::Char('r' | 'R') => {
                    if let Some((v, c)) = self.undo_stack.redo((self.value.clone(), self.cursor)) {
                        self.value = v;
                        self.cursor = c;
                        TextFieldAction::Changed(self.value.clone())
                    } else {
                        TextFieldAction::None
                    }
                }
                KeyCode::Char('k' | 'K') => {
                    if self.cursor < len {
                        self.snapshot();
                        let start = self.char_to_byte(self.cursor);
                        self.value.truncate(start);
                        TextFieldAction::Changed(self.value.clone())
                    } else {
                        TextFieldAction::None
                    }
                }
                KeyCode::Char('w' | 'W') => {
                    let target = self.prev_word_boundary();
                    if target < self.cursor {
                        self.snapshot();
                        let start = self.char_to_byte(target);
                        let end = self.char_to_byte(self.cursor);
                        self.value.replace_range(start..end, "");
                        self.cursor = target;
                        TextFieldAction::Changed(self.value.clone())
                    } else {
                        TextFieldAction::None
                    }
                }
                _ => TextFieldAction::None,
            };
        }

        if alt {
            return match key.code {
                KeyCode::Left | KeyCode::Char('b' | 'B') => {
                    self.cursor = self.prev_word_boundary();
                    TextFieldAction::None
                }
                KeyCode::Right | KeyCode::Char('f' | 'F') => {
                    self.cursor = self.next_word_boundary();
                    TextFieldAction::None
                }
                KeyCode::Backspace => {
                    let target = self.prev_word_boundary();
                    if target < self.cursor {
                        self.snapshot();
                        let start = self.char_to_byte(target);
                        let end = self.char_to_byte(self.cursor);
                        self.value.replace_range(start..end, "");
                        self.cursor = target;
                        TextFieldAction::Changed(self.value.clone())
                    } else {
                        TextFieldAction::None
                    }
                }
                _ => TextFieldAction::None,
            };
        }

        match key.code {
            KeyCode::Enter => TextFieldAction::Submit(self.value.clone()),
            KeyCode::Esc => TextFieldAction::Cancel,
            KeyCode::Left => {
                self.cursor = self.cursor.saturating_sub(1);
                TextFieldAction::None
            }
            KeyCode::Right => {
                self.cursor = (self.cursor + 1).min(len);
                TextFieldAction::None
            }
            KeyCode::Home => {
                self.cursor = 0;
                TextFieldAction::None
            }
            KeyCode::End => {
                self.cursor = len;
                TextFieldAction::None
            }
            KeyCode::Backspace => {
                if self.cursor > 0 {
                    self.snapshot();
                    let start = self.char_to_byte(self.cursor - 1);
                    let end = self.char_to_byte(self.cursor);
                    self.value.replace_range(start..end, "");
                    self.cursor -= 1;
                    TextFieldAction::Changed(self.value.clone())
                } else {
                    TextFieldAction::None
                }
            }
            KeyCode::Delete => {
                if self.cursor < len {
                    self.snapshot();
                    let start = self.char_to_byte(self.cursor);
                    let end = self.char_to_byte(self.cursor + 1);
                    self.value.replace_range(start..end, "");
                    TextFieldAction::Changed(self.value.clone())
                } else {
                    TextFieldAction::None
                }
            }
            KeyCode::Char(c) => {
                if key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                {
                    return TextFieldAction::None;
                }
                if c == '\r' || c == '\n' {
                    return TextFieldAction::None;
                }
                self.snapshot();
                let byte_idx = self.char_to_byte(self.cursor);
                self.value.insert(byte_idx, c);
                self.cursor += 1;
                TextFieldAction::Changed(self.value.clone())
            }
            _ => TextFieldAction::None,
        }
    }

    /// Render the text field as a styled `Line` with an inverse block at the cursor.
    pub fn render_line(&self, show_cursor: bool, max_width: usize) -> Line<'static> {
        let sanitized = crate::util::text::sanitize_single_line(&self.value);
        let chars: Vec<char> = sanitized.chars().collect();
        let cursor = self.cursor.min(chars.len());
        if !show_cursor {
            let s: String = if chars.is_empty() {
                " ".to_string()
            } else if max_width > 0 {
                chars.into_iter().take(max_width).collect()
            } else {
                sanitized
            };
            return Line::from(Span::raw(s));
        }

        let w = max_width.max(1);
        let h_offset = if cursor > w.saturating_sub(1) {
            cursor - (w - 1)
        } else {
            0
        };
        let end = (h_offset + w).min(chars.len());
        let local_col = cursor.saturating_sub(h_offset);

        let before: String = chars
            [h_offset..h_offset + local_col.min(end.saturating_sub(h_offset))]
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readline_shortcuts_and_paste_work() {
        let mut tf = TextFieldState::new("hello world foo");
        // Ctrl+W deletes "foo"
        tf.handle_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
        assert_eq!(tf.value, "hello world ");

        // Ctrl+A moves to start, Ctrl+K clears to end
        tf.handle_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL));
        assert_eq!(tf.cursor, 0);
        tf.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
        assert_eq!(tf.value, "");

        // Paste strips newlines
        tf.insert_str("line1\r\nline2");
        assert_eq!(tf.value, "line1line2");

        // Ctrl+U undoes paste, Ctrl+R redoes paste
        tf.handle_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(tf.value, "");
        tf.handle_key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
        assert_eq!(tf.value, "line1line2");
    }
}
