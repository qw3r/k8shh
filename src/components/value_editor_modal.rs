use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState};

use crate::k8s::types::Entry;
use crate::state::store::ModalSub;
use crate::theme::Theme;
use crate::util::json::{is_json, minify, pretty};
use crate::util::json_highlight::highlight_json_line;
use crate::util::undo::UndoStack;

use super::multiline_editor::{
    MultilineAction, handle_multiline_key, insert_multiline_str, render_multiline_editor,
};
use super::titled_box::render_titled_box;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValueModalAction {
    None,
    SetSub(ModalSub),
    Commit { entry_id: String, value: String },
    Copy(String),
    Cancel,
}

#[derive(Debug, Clone)]
pub struct ValueModalState {
    pub entry_id: String,
    pub initial_value: String,
    pub initial_draft: String,
    pub draft: String,
    pub cursor: usize,
    pub scroll: usize,
    pub opened_as_json: bool,
    pub formatted: bool,
    /// True when the modal was opened in View mode (so `Esc` from Edit returns
    /// to View); false when opened directly in Edit mode from the list (so
    /// `Esc` from Edit returns to the list).
    pub opened_from_view: bool,
    pub validation_error: Option<String>,
    undo_stack: UndoStack<(String, usize)>,
}

fn is_option_f(key: KeyEvent) -> bool {
    matches!(key.code, KeyCode::Char('f' | 'F')) && key.modifiers.contains(KeyModifiers::ALT)
        || matches!(key.code, KeyCode::Char('ƒ'))
}

impl ValueModalState {
    pub fn new(entry: &Entry, initial_sub: ModalSub) -> Self {
        let opened_as_json = !entry.binary && is_json(&entry.value);
        let draft = if opened_as_json {
            pretty(&entry.value)
        } else {
            entry.value.clone()
        };
        let cursor = draft.chars().count();
        Self {
            entry_id: entry.id.clone(),
            initial_value: entry.value.clone(),
            initial_draft: draft.clone(),
            draft,
            cursor,
            scroll: 0,
            opened_as_json,
            formatted: opened_as_json,
            opened_from_view: initial_sub == ModalSub::View,
            validation_error: None,
            undo_stack: UndoStack::default(),
        }
    }

    fn commit_value(&self) -> String {
        if self.draft == self.initial_draft {
            return self.initial_value.clone();
        }
        if self.opened_as_json && is_json(&self.draft) {
            minify(&self.draft)
        } else {
            self.draft.clone()
        }
    }

    pub fn validate_json(&self) -> Result<(), String> {
        let trimmed = self.draft.trim();
        match serde_json::from_str::<serde_json::Value>(trimmed) {
            Ok(serde_json::Value::Object(_) | serde_json::Value::Array(_)) => Ok(()),
            Ok(_) => Err("Invalid JSON: expected a JSON object or array".to_string()),
            Err(e) => Err(format!("Invalid JSON: {e}")),
        }
    }

    pub fn toggle_format(&mut self) -> bool {
        if !is_json(&self.draft) {
            if self.opened_as_json
                && let Err(msg) = self.validate_json()
            {
                self.validation_error = Some(msg);
            }
            return false;
        }
        self.validation_error = None;
        self.undo_stack.push((self.draft.clone(), self.cursor));
        if self.formatted || self.draft.contains('\n') {
            self.draft = minify(&self.draft);
            self.formatted = false;
        } else {
            self.draft = pretty(&self.draft);
            self.formatted = true;
        }
        self.cursor = self.cursor.min(self.draft.chars().count());
        self.scroll = 0;
        true
    }

    pub fn paste(&mut self, text: &str) {
        let prev = (self.draft.clone(), self.cursor);
        if insert_multiline_str(&mut self.draft, &mut self.cursor, text) == MultilineAction::Changed
        {
            self.undo_stack.push(prev);
        }
        if self.validation_error.is_some() && self.validate_json().is_ok() {
            self.validation_error = None;
        }
    }

    pub fn handle_key(
        &mut self,
        key: KeyEvent,
        sub: ModalSub,
        is_binary: bool,
        editor_height: usize,
    ) -> ValueModalAction {
        if !is_binary && is_option_f(key) {
            self.toggle_format();
            return ValueModalAction::None;
        }

        if sub == ModalSub::Edit {
            if key.modifiers.contains(KeyModifiers::CONTROL) {
                match key.code {
                    KeyCode::Char('u' | 'U') => {
                        if let Some((d, c)) =
                            self.undo_stack.undo((self.draft.clone(), self.cursor))
                        {
                            self.draft = d;
                            self.cursor = c;
                            if self.validation_error.is_some() && self.validate_json().is_ok() {
                                self.validation_error = None;
                            }
                        }
                        return ValueModalAction::None;
                    }
                    KeyCode::Char('r' | 'R') => {
                        if let Some((d, c)) =
                            self.undo_stack.redo((self.draft.clone(), self.cursor))
                        {
                            self.draft = d;
                            self.cursor = c;
                            if self.validation_error.is_some() && self.validate_json().is_ok() {
                                self.validation_error = None;
                            }
                        }
                        return ValueModalAction::None;
                    }
                    _ => {}
                }
            }
            let prev = (self.draft.clone(), self.cursor);
            return match handle_multiline_key(&mut self.draft, &mut self.cursor, key) {
                MultilineAction::Exit => {
                    if self.opened_as_json
                        && let Err(msg) = self.validate_json()
                    {
                        self.validation_error = Some(msg);
                        return ValueModalAction::None;
                    }
                    self.validation_error = None;
                    if self.opened_from_view {
                        ValueModalAction::SetSub(ModalSub::View)
                    } else {
                        ValueModalAction::Commit {
                            entry_id: self.entry_id.clone(),
                            value: self.commit_value(),
                        }
                    }
                }
                MultilineAction::Changed => {
                    self.undo_stack.push(prev);
                    if self.validation_error.is_some() && self.validate_json().is_ok() {
                        self.validation_error = None;
                    }
                    ValueModalAction::None
                }
                MultilineAction::None => ValueModalAction::None,
            };
        }

        let json = is_json(&self.draft);
        let line_count = self.draft.split('\n').count();
        let max_scroll = line_count.saturating_sub(editor_height.max(1));

        match key.code {
            KeyCode::Esc => ValueModalAction::Cancel,
            KeyCode::Enter | KeyCode::Char('s') => ValueModalAction::Commit {
                entry_id: self.entry_id.clone(),
                value: self.commit_value(),
            },
            KeyCode::Char('e') if !is_binary => ValueModalAction::SetSub(ModalSub::Edit),
            KeyCode::Char('y') if !is_binary => ValueModalAction::Copy(self.draft.clone()),
            KeyCode::Char('p') if json => {
                self.draft = pretty(&self.draft);
                self.formatted = true;
                self.cursor = self.draft.chars().count();
                self.scroll = 0;
                ValueModalAction::None
            }
            KeyCode::Char('m') if json => {
                self.draft = minify(&self.draft);
                self.formatted = false;
                self.cursor = self.draft.chars().count();
                self.scroll = 0;
                ValueModalAction::None
            }
            KeyCode::Up => {
                self.scroll = self.scroll.saturating_sub(1).min(max_scroll);
                ValueModalAction::None
            }
            KeyCode::Down => {
                self.scroll = (self.scroll + 1).min(max_scroll);
                ValueModalAction::None
            }
            KeyCode::PageUp => {
                self.scroll = self
                    .scroll
                    .saturating_sub(editor_height.max(1))
                    .min(max_scroll);
                ValueModalAction::None
            }
            KeyCode::PageDown => {
                self.scroll = (self.scroll + editor_height.max(1)).min(max_scroll);
                ValueModalAction::None
            }
            _ => ValueModalAction::None,
        }
    }
}

pub fn render_value_editor_modal(
    frame: &mut Frame,
    area: Rect,
    entry: &Entry,
    sub: ModalSub,
    state: &mut ValueModalState,
    theme: &Theme,
) {
    let key_display = if entry.key.trim().is_empty() {
        "(unnamed)"
    } else {
        entry.key.as_str()
    };
    let title = format!("Value · {key_display}");
    let json = is_json(&state.draft);
    let extra = format!(
        "{}{} · {}",
        if json { "JSON" } else { "text" },
        if entry.binary {
            " · binary (read-only)"
        } else {
            ""
        },
        if sub == ModalSub::Edit {
            "EDIT"
        } else {
            "VIEW"
        }
    );

    let inner = render_titled_box(
        frame,
        area,
        &title,
        Some(&extra),
        theme.border,
        theme.accent,
        Some(theme.panel),
    );
    if inner.width == 0 || inner.height < 2 {
        return;
    }

    let has_err = state.validation_error.is_some() && inner.height >= 3;
    let (body_area, err_area, help_area) = if has_err {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Min(1),
                Constraint::Length(1),
                Constraint::Length(1),
            ])
            .split(inner);
        (chunks[0], Some(chunks[1]), chunks[2])
    } else {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(1), Constraint::Length(1)])
            .split(inner);
        (chunks[0], None, chunks[1])
    };

    if sub == ModalSub::Edit {
        render_multiline_editor(
            frame,
            body_area,
            &state.draft,
            state.cursor,
            true,
            json || state.opened_as_json,
            theme,
        );
    } else {
        let editor_height = body_area.height as usize;
        let lines: Vec<&str> = state.draft.split('\n').collect();
        let max_scroll = lines.len().saturating_sub(editor_height.max(1));
        state.scroll = state.scroll.min(max_scroll);
        let start = state.scroll;
        let end = (start + editor_height).min(lines.len());

        let view_lines: Vec<Line<'static>> = if lines.is_empty() {
            vec![Line::from(Span::styled(
                "(empty)",
                Style::default().add_modifier(Modifier::DIM),
            ))]
        } else {
            lines[start..end]
                .iter()
                .map(|l| {
                    if json && !l.is_empty() {
                        highlight_json_line(l, theme)
                    } else if !l.is_empty() {
                        Line::from(Span::raw((*l).to_string()))
                    } else {
                        Line::from(Span::raw(" "))
                    }
                })
                .collect()
        };
        frame.render_widget(Paragraph::new(view_lines), body_area);
        if lines.len() > editor_height {
            let mut sb_state = ScrollbarState::new(lines.len()).position(start);
            frame.render_stateful_widget(
                Scrollbar::new(ScrollbarOrientation::VerticalRight)
                    .thumb_style(Style::default().fg(theme.accent))
                    .track_style(Style::default().fg(theme.border)),
                body_area,
                &mut sb_state,
            );
        }
    }

    if let (Some(e_area), Some(err_msg)) = (err_area, &state.validation_error) {
        frame.render_widget(
            Paragraph::new(Span::styled(
                err_msg.clone(),
                Style::default().fg(theme.error),
            )),
            e_area,
        );
    }

    let esc_hint = if state.opened_from_view {
        "Esc back to view"
    } else {
        "Esc save & back"
    };
    let fmt_key = if cfg!(target_os = "macos") {
        "⌥f"
    } else {
        "Alt+f"
    };
    let help_text = if sub == ModalSub::View {
        format!(
            "{}{}↑/↓ scroll · Enter/s save · Esc cancel",
            if entry.binary {
                ""
            } else {
                "e edit · y copy · "
            },
            if json {
                format!("{fmt_key} format · ")
            } else {
                String::new()
            }
        )
    } else if json || state.opened_as_json {
        format!("type · arrows move · {fmt_key} format · Enter newline · {esc_hint}")
    } else {
        format!("type · arrows move · Enter newline · {esc_hint}")
    };
    frame.render_widget(
        Paragraph::new(Span::styled(
            help_text,
            Style::default().add_modifier(Modifier::DIM),
        )),
        help_area,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json_entry() -> Entry {
        Entry {
            id: "1".to_string(),
            key: "CFG".to_string(),
            value: r#"{"a":1,"b":true}"#.to_string(),
            original_key: Some("CFG".to_string()),
            binary: false,
        }
    }

    #[test]
    fn json_opens_formatted_toggles_with_option_f_and_commits_minified() {
        let entry = json_entry();
        let mut st = ValueModalState::new(&entry, ModalSub::View);
        assert!(st.opened_as_json);
        assert!(st.formatted);
        assert!(st.draft.contains('\n'));

        // Option+F in Edit mode compacts it
        st.handle_key(
            KeyEvent::new(KeyCode::Char('f'), KeyModifiers::ALT),
            ModalSub::Edit,
            false,
            20,
        );
        assert!(!st.formatted);
        assert!(!st.draft.contains('\n'));

        // macOS Option+F ('ƒ') formats it again
        st.handle_key(
            KeyEvent::new(KeyCode::Char('ƒ'), KeyModifiers::NONE),
            ModalSub::View,
            false,
            20,
        );
        assert!(st.formatted);
        assert!(st.draft.contains('\n'));

        // Commit compacts JSON back to single-line
        let act = st.handle_key(
            KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
            ModalSub::View,
            false,
            20,
        );
        assert_eq!(
            act,
            ValueModalAction::Commit {
                entry_id: "1".to_string(),
                value: r#"{"a":1,"b":true}"#.to_string(),
            }
        );
    }

    #[test]
    fn esc_from_edit_returns_to_origin_and_validates_json() {
        let entry = json_entry();

        // 1. Opened from View mode -> Esc stays on error, returns to View when valid
        let mut from_view = ValueModalState::new(&entry, ModalSub::View);
        from_view.draft.pop();
        from_view.cursor = from_view.draft.chars().count();

        let act = from_view.handle_key(
            KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
            ModalSub::Edit,
            false,
            20,
        );
        assert_eq!(act, ValueModalAction::None);
        assert!(from_view.validation_error.is_some());

        from_view.handle_key(
            KeyEvent::new(KeyCode::Char('}'), KeyModifiers::NONE),
            ModalSub::Edit,
            false,
            20,
        );
        assert!(from_view.validation_error.is_none());

        let act = from_view.handle_key(
            KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
            ModalSub::Edit,
            false,
            20,
        );
        assert_eq!(act, ValueModalAction::SetSub(ModalSub::View));

        // 2. Opened directly in Edit mode from the list -> Esc returns to list (Commit exact original if unchanged)
        let spaced_entry = Entry {
            id: "1".to_string(),
            key: "CFG".to_string(),
            value: "{ \"a\": 1, \"b\": true }\n".to_string(),
            original_key: Some("CFG".to_string()),
            binary: false,
        };
        let mut from_list = ValueModalState::new(&spaced_entry, ModalSub::Edit);
        let act = from_list.handle_key(
            KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
            ModalSub::Edit,
            false,
            20,
        );
        assert_eq!(
            act,
            ValueModalAction::Commit {
                entry_id: "1".to_string(),
                value: "{ \"a\": 1, \"b\": true }\n".to_string(),
            }
        );
    }

    #[test]
    fn edit_mode_supports_char_by_char_undo_and_redo() {
        let entry = Entry {
            id: "2".to_string(),
            key: "NOTE".to_string(),
            value: "hi".to_string(),
            original_key: Some("NOTE".to_string()),
            binary: false,
        };
        let mut st = ValueModalState::new(&entry, ModalSub::Edit);
        st.handle_key(
            KeyEvent::new(KeyCode::Char('!'), KeyModifiers::NONE),
            ModalSub::Edit,
            false,
            20,
        );
        st.handle_key(
            KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE),
            ModalSub::Edit,
            false,
            20,
        );
        assert_eq!(st.draft, "hi!?");

        // Ctrl+U undoes '?' then '!'
        st.handle_key(
            KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL),
            ModalSub::Edit,
            false,
            20,
        );
        assert_eq!(st.draft, "hi!");
        st.handle_key(
            KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL),
            ModalSub::Edit,
            false,
            20,
        );
        assert_eq!(st.draft, "hi");

        // Ctrl+R redoes '!'
        st.handle_key(
            KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL),
            ModalSub::Edit,
            false,
            20,
        );
        assert_eq!(st.draft, "hi!");
    }
}
