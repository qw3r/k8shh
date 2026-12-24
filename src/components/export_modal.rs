use std::path::Path;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::k8s::export_import::{
    ExportFormat, swap_default_extension, validate_entries_for_export, write_export_file,
};
use crate::k8s::types::Entry;
use crate::theme::Theme;
use crate::util::git_ignore::{GitIgnoreStatus, check_git_ignore};
use crate::util::path_complete::expand_tilde;

use super::text_field::{TextFieldAction, TextFieldState};
use super::titled_box::render_titled_box;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportModalAction {
    None,
    Cancel,
    Exported {
        path: String,
        exported_count: usize,
        skipped_binary: usize,
        format: ExportFormat,
    },
}

#[derive(Debug, Clone)]
pub struct ExportModalState {
    pub format: ExportFormat,
    pub field: TextFieldState,
    pub git_ignore: GitIgnoreStatus,
    pub confirm_overwrite: bool,
    pub error: Option<String>,
}

impl ExportModalState {
    pub fn new(secret_name: &str) -> Self {
        let format = ExportFormat::Json;
        let initial = format!("{secret_name}{}", format.extension());
        let mut state = Self {
            format,
            field: TextFieldState::new(initial),
            git_ignore: GitIgnoreStatus::NotInRepo,
            confirm_overwrite: false,
            error: None,
        };
        state.refresh_git_ignore();
        state
    }

    pub fn refresh_git_ignore(&mut self) {
        let trimmed = self.field.value.trim();
        if trimmed.is_empty() {
            self.git_ignore = GitIgnoreStatus::NotInRepo;
            return;
        }
        let expanded = expand_tilde(trimmed);
        self.git_ignore = check_git_ignore(Path::new(&expanded));
    }

    pub fn toggle_format(&mut self) {
        self.format = self.format.toggle();
        let updated = swap_default_extension(&self.field.value, self.format);
        self.field = TextFieldState::new(updated);
        self.confirm_overwrite = false;
        self.error = None;
        self.refresh_git_ignore();
    }

    pub fn paste(&mut self, text: &str) {
        if self.confirm_overwrite {
            return;
        }
        if matches!(self.field.insert_str(text), TextFieldAction::Changed(_)) {
            self.error = None;
            self.refresh_git_ignore();
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent, entries: &[Entry]) -> ExportModalAction {
        if self.confirm_overwrite {
            return match key.code {
                KeyCode::Char('y' | 'Y') | KeyCode::Enter => self.do_write(entries),
                KeyCode::Char('n' | 'N') | KeyCode::Esc => {
                    self.confirm_overwrite = false;
                    ExportModalAction::None
                }
                _ => ExportModalAction::None,
            };
        }

        let no_ctrl_alt = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);

        if no_ctrl_alt {
            match key.code {
                KeyCode::Esc => return ExportModalAction::Cancel,
                KeyCode::Tab | KeyCode::BackTab | KeyCode::Up | KeyCode::Down => {
                    self.toggle_format();
                    return ExportModalAction::None;
                }
                KeyCode::Enter => {
                    return self.submit(entries);
                }
                _ => {}
            }
        }

        match self.field.handle_key(key) {
            TextFieldAction::Changed(_) => {
                self.error = None;
                self.refresh_git_ignore();
                ExportModalAction::None
            }
            TextFieldAction::Submit(_) => self.submit(entries),
            TextFieldAction::Cancel => ExportModalAction::Cancel,
            TextFieldAction::None => ExportModalAction::None,
        }
    }

    fn submit(&mut self, entries: &[Entry]) -> ExportModalAction {
        let trimmed = self.field.value.trim();
        if trimmed.is_empty() {
            self.error = Some("Filename cannot be empty.".to_string());
            return ExportModalAction::None;
        }
        if let Err(err) = validate_entries_for_export(entries) {
            self.error = Some(err.to_string());
            return ExportModalAction::None;
        }
        let expanded = expand_tilde(trimmed);
        let path = Path::new(&expanded);
        if path.is_dir() {
            self.error = Some("Path is a directory.".to_string());
            return ExportModalAction::None;
        }
        if path.exists() {
            self.confirm_overwrite = true;
            self.error = None;
            return ExportModalAction::None;
        }
        self.do_write(entries)
    }

    fn do_write(&mut self, entries: &[Entry]) -> ExportModalAction {
        let trimmed = self.field.value.trim().to_string();
        if trimmed.is_empty() {
            self.confirm_overwrite = false;
            self.error = Some("Filename cannot be empty.".to_string());
            return ExportModalAction::None;
        }
        if let Err(err) = validate_entries_for_export(entries) {
            self.confirm_overwrite = false;
            self.error = Some(err.to_string());
            return ExportModalAction::None;
        }
        let expanded = expand_tilde(&trimmed);
        let path = Path::new(&expanded);
        if path.is_dir() {
            self.confirm_overwrite = false;
            self.error = Some("Path is a directory.".to_string());
            return ExportModalAction::None;
        }
        match write_export_file(path, entries, self.format) {
            Ok(res) => ExportModalAction::Exported {
                path: trimmed,
                exported_count: res.exported_count,
                skipped_binary: res.skipped_binary,
                format: self.format,
            },
            Err(err) => {
                self.confirm_overwrite = false;
                self.error = Some(err.to_string());
                ExportModalAction::None
            }
        }
    }
}

pub fn render_export_modal(
    frame: &mut Frame,
    area: Rect,
    modal: &ExportModalState,
    entries: &[Entry],
    theme: &Theme,
) {
    let inner = render_titled_box(
        frame,
        area,
        "Export secret",
        Some(modal.format.label()),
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

    let active_style = Style::default()
        .fg(theme.on)
        .bg(theme.accent)
        .add_modifier(Modifier::BOLD);
    let inactive_style = Style::default().fg(theme.muted);
    let dim = Style::default().add_modifier(Modifier::DIM);

    let json_style = if modal.format == ExportFormat::Json {
        active_style
    } else {
        inactive_style
    };
    let dotenv_style = if modal.format == ExportFormat::Dotenv {
        active_style
    } else {
        inactive_style
    };

    let mut lines: Vec<Line<'static>> = Vec::new();
    lines.push(Line::from(vec![
        Span::styled("Format: ", dim),
        Span::styled(" JSON ", json_style),
        Span::raw("  "),
        Span::styled(" .env (shell) ", dotenv_style),
    ]));

    lines.push(Line::default());

    let label = "File:   ";
    let avail_w = (chunks[0].width as usize)
        .saturating_sub(label.len())
        .max(1);
    let field_line = modal.field.render_line(!modal.confirm_overwrite, avail_w);
    let mut file_spans = vec![Span::styled(label.to_string(), dim)];
    file_spans.extend(field_line.spans);
    lines.push(Line::from(file_spans));

    match modal.git_ignore {
        GitIgnoreStatus::NotIgnored => {
            lines.push(Line::from(Span::styled(
                "Warning: file is not ignored by git — secrets may be committed.",
                Style::default().fg(theme.warn).add_modifier(Modifier::BOLD),
            )));
        }
        GitIgnoreStatus::Ignored => {
            lines.push(Line::from(Span::styled(
                "gitignored",
                Style::default().fg(theme.muted),
            )));
        }
        GitIgnoreStatus::NotInRepo => {}
    }

    if modal.format == ExportFormat::Dotenv {
        let binary_count = entries.iter().filter(|e| e.binary).count();
        if binary_count > 0 {
            lines.push(Line::from(Span::styled(
                format!(
                    "Note: {binary_count} binary key(s) skipped in .env (use JSON for lossless)."
                ),
                Style::default().fg(theme.muted),
            )));
        }
    }

    if modal.confirm_overwrite {
        lines.push(Line::default());
        lines.push(Line::from(Span::styled(
            "File exists. Overwrite? (y/n)",
            Style::default().fg(theme.warn).add_modifier(Modifier::BOLD),
        )));
    } else if let Some(err) = &modal.error {
        lines.push(Line::default());
        lines.push(Line::from(Span::styled(
            err.clone(),
            Style::default().fg(theme.error),
        )));
    }

    frame.render_widget(Paragraph::new(lines), chunks[0]);

    let hint = if modal.confirm_overwrite {
        "y/Enter overwrite · n/Esc back"
    } else {
        "Tab/↑/↓ format · Enter export · Esc cancel"
    };
    frame.render_widget(Paragraph::new(Span::styled(hint, dim)), chunks[1]);
}
