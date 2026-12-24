use std::path::Path;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::k8s::export_import::{ExportFormat, import_from_path};
use crate::k8s::types::Entry;
use crate::theme::Theme;
use crate::util::path_complete::{PathSuggestion, complete_path, expand_tilde};

use super::text_field::{TextFieldAction, TextFieldState};
use super::titled_box::render_titled_box;

pub const MAX_VISIBLE_SUGGESTIONS: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportModalAction {
    None,
    Cancel,
    Imported {
        path: String,
        format: ExportFormat,
        entries: Vec<Entry>,
    },
}

#[derive(Debug, Clone)]
pub struct ImportModalState {
    pub field: TextFieldState,
    pub suggestions: Vec<PathSuggestion>,
    pub highlight: usize,
    pub scroll: usize,
    pub error: Option<String>,
}

impl Default for ImportModalState {
    fn default() -> Self {
        Self::new()
    }
}

impl ImportModalState {
    pub fn new() -> Self {
        let mut state = Self {
            field: TextFieldState::new(""),
            suggestions: Vec::new(),
            highlight: 0,
            scroll: 0,
            error: None,
        };
        state.refresh_suggestions();
        state
    }

    pub fn refresh_suggestions(&mut self) {
        self.suggestions = complete_path(&self.field.value);
        self.highlight = 0;
        self.scroll = 0;
    }

    fn ensure_highlight_visible(&mut self) {
        if self.suggestions.is_empty() {
            self.highlight = 0;
            self.scroll = 0;
            return;
        }
        self.highlight = self.highlight.min(self.suggestions.len() - 1);
        if self.highlight < self.scroll {
            self.scroll = self.highlight;
        } else if self.highlight >= self.scroll + MAX_VISIBLE_SUGGESTIONS {
            self.scroll = self.highlight + 1 - MAX_VISIBLE_SUGGESTIONS;
        }
    }

    pub fn paste(&mut self, text: &str) {
        if matches!(self.field.insert_str(text), TextFieldAction::Changed(_)) {
            self.error = None;
            self.refresh_suggestions();
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> ImportModalAction {
        let no_ctrl_alt = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);

        if no_ctrl_alt {
            match key.code {
                KeyCode::Esc => return ImportModalAction::Cancel,
                KeyCode::Up => {
                    if !self.suggestions.is_empty() {
                        self.highlight = self.highlight.saturating_sub(1);
                        self.ensure_highlight_visible();
                    }
                    return ImportModalAction::None;
                }
                KeyCode::Down => {
                    if !self.suggestions.is_empty() {
                        self.highlight = (self.highlight + 1).min(self.suggestions.len() - 1);
                        self.ensure_highlight_visible();
                    }
                    return ImportModalAction::None;
                }
                KeyCode::Tab => {
                    if !self.suggestions.is_empty() {
                        let idx = self.highlight.min(self.suggestions.len() - 1);
                        let completed = self.suggestions[idx].path.clone();
                        self.field = TextFieldState::new(completed);
                        self.error = None;
                        self.refresh_suggestions();
                    }
                    return ImportModalAction::None;
                }
                KeyCode::Enter => {
                    return self.submit();
                }
                _ => {}
            }
        }

        match self.field.handle_key(key) {
            TextFieldAction::Changed(_) => {
                self.error = None;
                self.refresh_suggestions();
                ImportModalAction::None
            }
            TextFieldAction::Submit(_) => self.submit(),
            TextFieldAction::Cancel => ImportModalAction::Cancel,
            TextFieldAction::None => ImportModalAction::None,
        }
    }

    fn submit(&mut self) -> ImportModalAction {
        let trimmed = self.field.value.trim();
        if trimmed.is_empty() {
            self.error = Some("Filename cannot be empty.".to_string());
            return ImportModalAction::None;
        }
        let expanded = expand_tilde(trimmed);
        let path = Path::new(&expanded);
        if path.is_dir() {
            let mut next = trimmed.to_string();
            if !next.ends_with('/') {
                next.push('/');
            }
            self.field = TextFieldState::new(next);
            self.error = None;
            self.refresh_suggestions();
            return ImportModalAction::None;
        }
        match import_from_path(path) {
            Ok((format, entries)) => ImportModalAction::Imported {
                path: trimmed.to_string(),
                format,
                entries,
            },
            Err(err) => {
                self.error = Some(err.to_string());
                ImportModalAction::None
            }
        }
    }
}

pub fn render_import_modal(frame: &mut Frame, area: Rect, modal: &ImportModalState, theme: &Theme) {
    let inner = render_titled_box(
        frame,
        area,
        "Import secret",
        Some("JSON / .env"),
        theme.border,
        theme.accent,
        Some(theme.panel),
    );
    if inner.width < 10 || inner.height < 4 {
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(inner);

    let dim = Style::default().add_modifier(Modifier::DIM);
    let mut lines: Vec<Line<'static>> = Vec::new();

    let label = "File: ";
    let avail_w = (chunks[0].width as usize)
        .saturating_sub(label.len())
        .max(1);
    let field_line = modal.field.render_line(true, avail_w);
    let mut file_spans = vec![Span::styled(label.to_string(), dim)];
    file_spans.extend(field_line.spans);
    lines.push(Line::from(file_spans));

    if !modal.suggestions.is_empty() {
        let start = modal.scroll.min(modal.suggestions.len().saturating_sub(1));
        let end = (start + MAX_VISIBLE_SUGGESTIONS).min(modal.suggestions.len());
        let highlight_style = Style::default()
            .fg(theme.on)
            .bg(theme.accent)
            .add_modifier(Modifier::BOLD);
        for (i, sug) in modal.suggestions[start..end].iter().enumerate() {
            let abs_idx = start + i;
            let is_selected = abs_idx == modal.highlight;
            let style = if is_selected {
                highlight_style
            } else if sug.is_dir {
                Style::default().fg(theme.accent)
            } else {
                Style::default()
            };
            let prefix = if is_selected { "▸ " } else { "  " };
            lines.push(Line::from(Span::styled(
                format!("{prefix}{}", sug.display),
                style,
            )));
        }
        if modal.suggestions.len() > MAX_VISIBLE_SUGGESTIONS {
            lines.push(Line::from(Span::styled(
                format!("  ({}–{} of {})", start + 1, end, modal.suggestions.len()),
                Style::default().fg(theme.muted),
            )));
        }
    } else {
        lines.push(Line::from(Span::styled(
            "  (no matching files)",
            Style::default().fg(theme.muted),
        )));
    }

    if let Some(err) = &modal.error {
        lines.push(Line::default());
        lines.push(Line::from(Span::styled(
            err.clone(),
            Style::default().fg(theme.error),
        )));
    }

    frame.render_widget(Paragraph::new(lines), chunks[0]);

    frame.render_widget(
        Paragraph::new(Span::styled(
            "↑/↓ select · Tab complete · Enter import · Esc cancel",
            dim,
        )),
        chunks[1],
    );
}
