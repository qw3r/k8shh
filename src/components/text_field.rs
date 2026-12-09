use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

/// Result of handling a key event in a `TextFieldState`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextFieldAction {
    None,
    Changed(String),
    Submit(String),
    Cancel,
}

/// Single-line text input state with char-indexed cursor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextFieldState {
    pub value: String,
    /// Cursor position in Unicode scalar values (chars).
    pub cursor: usize,
}

impl TextFieldState {
    pub fn new(initial: impl Into<String>) -> Self {
        let value = initial.into();
        let cursor = value.chars().count();
        Self { value, cursor }
    }

    fn char_to_byte(&self, char_idx: usize) -> usize {
        self.value
            .char_indices()
            .nth(char_idx)
            .map(|(b, _)| b)
            .unwrap_or(self.value.len())
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> TextFieldAction {
        let len = self.value.chars().count();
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
        let chars: Vec<char> = self.value.chars().collect();
        if !show_cursor {
            let s: String = if chars.is_empty() {
                " ".to_string()
            } else if max_width > 0 {
                chars.into_iter().take(max_width).collect()
            } else {
                self.value.clone()
            };
            return Line::from(Span::raw(s));
        }

        let w = max_width.max(1);
        let h_offset = if self.cursor > w.saturating_sub(1) {
            self.cursor - (w - 1)
        } else {
            0
        };
        let end = (h_offset + w).min(chars.len());
        let local_col = self.cursor.saturating_sub(h_offset);

        let before: String = chars[h_offset..h_offset + local_col.min(end - h_offset)]
            .iter()
            .collect();
        let at_idx = h_offset + local_col;
        let at: String = chars
            .get(at_idx)
            .copied()
            .unwrap_or(' ')
            .to_string();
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
