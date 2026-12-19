use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState};

use crate::theme::Theme;

use super::titled_box::render_titled_box;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectItem {
    pub label: String,
    pub value: String,
    pub hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectAction {
    None,
    Select(String),
    Cancel,
}

#[derive(Debug, Clone)]
pub struct SelectListState {
    pub title: String,
    pub items: Vec<SelectItem>,
    pub current_value: Option<String>,
    pub query: String,
    pub index: usize,
}

impl SelectListState {
    pub fn new(
        title: impl Into<String>,
        items: Vec<SelectItem>,
        current_value: Option<String>,
    ) -> Self {
        let index = current_value
            .as_deref()
            .and_then(|cv| items.iter().position(|it| it.value == cv))
            .unwrap_or(0);
        Self {
            title: title.into(),
            items,
            current_value,
            query: String::new(),
            index,
        }
    }

    pub fn filtered(&self) -> Vec<&SelectItem> {
        let q = self.query.trim().to_lowercase();
        if q.is_empty() {
            self.items.iter().collect()
        } else {
            self.items
                .iter()
                .filter(|it| it.label.to_lowercase().contains(&q))
                .collect()
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> SelectAction {
        let filtered_len = self.filtered().len();
        let max_index = filtered_len.saturating_sub(1);
        let safe_index = self.index.min(max_index);

        match key.code {
            KeyCode::Esc => SelectAction::Cancel,
            KeyCode::Enter => {
                let filtered = self.filtered();
                if let Some(sel) = filtered.get(safe_index) {
                    SelectAction::Select(sel.value.clone())
                } else {
                    SelectAction::None
                }
            }
            KeyCode::Up => {
                self.index = safe_index.saturating_sub(1);
                SelectAction::None
            }
            KeyCode::Down => {
                self.index = (safe_index + 1).min(max_index);
                SelectAction::None
            }
            KeyCode::PageUp => {
                self.index = safe_index.saturating_sub(10);
                SelectAction::None
            }
            KeyCode::PageDown => {
                self.index = (safe_index + 10).min(max_index);
                SelectAction::None
            }
            KeyCode::Home => {
                self.index = 0;
                SelectAction::None
            }
            KeyCode::End => {
                self.index = max_index;
                SelectAction::None
            }
            KeyCode::Backspace | KeyCode::Delete => {
                self.query.pop();
                self.index = 0;
                SelectAction::None
            }
            KeyCode::Char('p' | 'P') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.index = safe_index.saturating_sub(1);
                SelectAction::None
            }
            KeyCode::Char('n' | 'N') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.index = (safe_index + 1).min(max_index);
                SelectAction::None
            }
            KeyCode::Char(c) => {
                if key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                {
                    return SelectAction::None;
                }
                if c == '\r' || c == '\n' {
                    return SelectAction::None;
                }
                self.query.push(c);
                self.index = 0;
                SelectAction::None
            }
            _ => SelectAction::None,
        }
    }
}

pub fn render_select_list(frame: &mut Frame, area: Rect, state: &SelectListState, theme: &Theme) {
    let filtered = state.filtered();
    let extra = filtered.len().to_string();
    let inner = render_titled_box(
        frame,
        area,
        &state.title,
        Some(&extra),
        theme.border,
        theme.accent,
        Some(theme.panel),
    );
    if inner.width == 0 || inner.height < 3 {
        return;
    }

    let list_height = inner.height.saturating_sub(2) as usize;
    let max_index = filtered.len().saturating_sub(1);
    let safe_index = state.index.min(max_index);
    let max_start = filtered.len().saturating_sub(list_height);
    let start = safe_index.saturating_sub(list_height / 2).min(max_start);
    let end = (start + list_height).min(filtered.len());

    let dim = Style::default().add_modifier(Modifier::DIM);
    let mut lines = Vec::with_capacity(inner.height as usize);

    // Filter prompt line
    if state.query.is_empty() {
        lines.push(Line::from(vec![
            Span::styled("/ ", dim),
            Span::styled("type to filter", dim),
        ]));
    } else {
        lines.push(Line::from(Span::styled(format!("/ {}", state.query), dim)));
    }

    if filtered.is_empty() {
        lines.push(Line::from(Span::styled("no matches", dim)));
    } else {
        for (i, it) in filtered[start..end].iter().enumerate() {
            let idx = start + i;
            let selected = idx == safe_index;
            let is_current = state.current_value.as_deref() == Some(it.value.as_str());
            let mut text = format!(
                "{}{}",
                if selected { "› " } else { "  " },
                crate::util::text::sanitize_single_line(&it.label)
            );
            if is_current {
                text.push_str(" (current)");
            }
            if let Some(hint) = &it.hint
                && !hint.is_empty()
            {
                text.push_str(&format!(
                    "  {}",
                    crate::util::text::sanitize_single_line(hint)
                ));
            }
            let style = if selected {
                Style::default().fg(theme.on).bg(theme.accent)
            } else {
                Style::default().bg(theme.panel)
            };
            lines.push(Line::from(Span::styled(text, style)));
        }
    }

    // Pad remaining lines before footer
    while lines.len() < (inner.height as usize).saturating_sub(1) {
        lines.push(Line::default());
    }

    lines.push(Line::from(Span::styled(
        "↑/↓ move · Enter select · Esc cancel",
        dim,
    )));

    frame.render_widget(Paragraph::new(lines), inner);

    if filtered.len() > list_height && inner.height > 2 {
        let sb_area = Rect {
            x: inner.x,
            y: inner.y + 1,
            width: inner.width,
            height: inner.height.saturating_sub(2),
        };
        let mut sb_state = ScrollbarState::new(filtered.len()).position(safe_index);
        frame.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .thumb_style(Style::default().fg(theme.accent))
                .track_style(Style::default().fg(theme.border)),
            sb_area,
            &mut sb_state,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_list_accepts_uppercase_t_and_paging() {
        let items = vec![
            SelectItem {
                label: "alpha".to_string(),
                value: "alpha".to_string(),
                hint: None,
            },
            SelectItem {
                label: "Test-Secret".to_string(),
                value: "Test-Secret".to_string(),
                hint: None,
            },
        ];
        let mut st = SelectListState::new("Select", items, None);
        st.handle_key(KeyEvent::new(KeyCode::End, KeyModifiers::NONE));
        assert_eq!(st.index, 1);
        st.handle_key(KeyEvent::new(KeyCode::Home, KeyModifiers::NONE));
        assert_eq!(st.index, 0);

        st.handle_key(KeyEvent::new(KeyCode::Char('T'), KeyModifiers::SHIFT));
        assert_eq!(st.query, "T");
        assert_eq!(st.filtered().len(), 1);
        assert_eq!(st.filtered()[0].value, "Test-Secret");
    }
}
