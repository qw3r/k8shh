use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::k8s::types::Entry;
use crate::state::store::ModalSub;
use crate::theme::Theme;
use crate::util::json::{is_json, minify, pretty};
use crate::util::json_highlight::highlight_json_line;

use super::multiline_editor::{MultilineAction, handle_multiline_key, render_multiline_editor};
use super::titled_box::render_titled_box;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValueModalAction {
    None,
    SetSub(ModalSub),
    Commit { entry_id: String, value: String },
    Cancel,
}

#[derive(Debug, Clone)]
pub struct ValueModalState {
    pub entry_id: String,
    pub draft: String,
    pub cursor: usize,
    pub scroll: usize,
}

impl ValueModalState {
    pub fn new(entry: &Entry) -> Self {
        let cursor = entry.value.chars().count();
        Self {
            entry_id: entry.id.clone(),
            draft: entry.value.clone(),
            cursor,
            scroll: 0,
        }
    }

    pub fn handle_key(
        &mut self,
        key: KeyEvent,
        sub: ModalSub,
        is_binary: bool,
        editor_height: usize,
    ) -> ValueModalAction {
        if sub == ModalSub::Edit {
            return match handle_multiline_key(&mut self.draft, &mut self.cursor, key) {
                MultilineAction::Exit => ValueModalAction::SetSub(ModalSub::View),
                MultilineAction::Changed | MultilineAction::None => ValueModalAction::None,
            };
        }

        let json = is_json(&self.draft);
        let line_count = self.draft.split('\n').count();
        let max_scroll = line_count.saturating_sub(editor_height.max(1));

        match key.code {
            KeyCode::Esc => ValueModalAction::Cancel,
            KeyCode::Enter | KeyCode::Char('s') => ValueModalAction::Commit {
                entry_id: self.entry_id.clone(),
                value: self.draft.clone(),
            },
            KeyCode::Char('e') if !is_binary => ValueModalAction::SetSub(ModalSub::Edit),
            KeyCode::Char('p') if json => {
                self.draft = pretty(&self.draft);
                self.cursor = self.draft.chars().count();
                self.scroll = 0;
                ValueModalAction::None
            }
            KeyCode::Char('m') if json => {
                self.draft = minify(&self.draft);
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
    state: &ValueModalState,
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
        if sub == ModalSub::Edit { "EDIT" } else { "VIEW" }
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

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(inner);

    if sub == ModalSub::Edit {
        render_multiline_editor(
            frame,
            chunks[0],
            &state.draft,
            state.cursor,
            true,
            json,
            theme,
        );
    } else {
        let editor_height = chunks[0].height as usize;
        let lines: Vec<&str> = state.draft.split('\n').collect();
        let max_scroll = lines.len().saturating_sub(editor_height.max(1));
        let start = state.scroll.min(max_scroll);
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
        frame.render_widget(Paragraph::new(view_lines), chunks[0]);
    }

    let help_text = if sub == ModalSub::View {
        format!(
            "{}{}↑/↓ scroll · Enter/s save · Esc cancel",
            if entry.binary { "" } else { "e edit · " },
            if json { "p pretty · m minify · " } else { "" }
        )
    } else {
        "type · arrows move · Enter newline · Esc back to view".to_string()
    };
    frame.render_widget(
        Paragraph::new(Span::styled(
            help_text,
            Style::default().add_modifier(Modifier::DIM),
        )),
        chunks[1],
    );
}
