use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::state::store::{AppState, Mode, StatusKind};
use crate::theme::Theme;

fn mode_label(mode: &Mode) -> &'static str {
    match mode {
        Mode::Browse => "NORMAL",
        Mode::ActionMenu { .. } => "ACTION",
        Mode::Resize => "RESIZE",
        Mode::Filter => "FILTER",
        Mode::Select { .. } => "SELECT",
        Mode::EditName { .. } | Mode::EditValue { .. } => "EDIT",
        Mode::ValueModal { .. } => "VALUE",
        Mode::ConfirmSave | Mode::ConfirmDiscard { .. } | Mode::ConfirmEditExit { .. } => "CONFIRM",
        Mode::AuthError { .. } => "AUTH",
        Mode::RestartProgress { .. } => "RESTART",
        Mode::ThemeSelect => "THEME",
        Mode::BackupModal => "BACKUPS",
        Mode::ExportModal => "EXPORT",
        Mode::ImportModal => "IMPORT",
        Mode::KeyDiff { .. } => "DIFF",
        Mode::Help => "HELP",
    }
}

fn key_color(key: &str, theme: &Theme) -> Color {
    match key {
        "Ctrl+S" | "^s" | "s" => theme.success,
        "Del" | "Bksp" | "d" | "x" | "^d" | "Ctrl+D" | "^x" | "Ctrl+X" => theme.error,
        _ => theme.accent,
    }
}

fn build_help_line(help: &str, theme: &Theme) -> Line<'static> {
    if help.is_empty() {
        return Line::default();
    }
    let mut spans = Vec::new();
    let dim = Style::default().add_modifier(Modifier::DIM);
    for (i, part) in help.split(" · ").enumerate() {
        if i > 0 {
            spans.push(Span::raw("  "));
        }
        let (key, label) = match part.find(' ') {
            Some(sp) => (&part[..sp], &part[sp..]),
            None => (part, ""),
        };
        spans.push(Span::styled("[", dim));
        spans.push(Span::styled(
            key.to_string(),
            Style::default()
                .fg(key_color(key, theme))
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled("]", dim));
        spans.push(Span::styled(label.to_string(), dim));
    }
    Line::from(spans)
}

/// Bottom bar: mode block + secret + dirty indicator, then a status or help line.
pub fn render_status_bar(
    frame: &mut Frame,
    area: Rect,
    state: &AppState,
    dirty: bool,
    help: &str,
    theme: &Theme,
) {
    if area.height < 2 || area.width < 4 {
        return;
    }

    let inner = Rect {
        x: area.x + 1,
        y: area.y,
        width: area.width.saturating_sub(2),
        height: area.height,
    };

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1)])
        .split(inner);

    // Row 0: mode badge + secret name on left, dirty indicator on right
    let left_line = Line::from(vec![
        Span::styled(
            format!(" {} ", mode_label(&state.mode)),
            Style::default()
                .fg(theme.on)
                .bg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(format!(
            " {}",
            state.current_secret.as_deref().unwrap_or("—")
        )),
    ]);

    let right_line = if dirty {
        Line::from(Span::styled("● unsaved", Style::default().fg(theme.warn)))
    } else {
        Line::from(Span::styled("○ clean", Style::default().fg(theme.muted)))
    };

    let right_w = right_line.width() as u16;
    let top_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Min(0),
            Constraint::Length(right_w.min(rows[0].width)),
        ])
        .split(rows[0]);

    frame.render_widget(Paragraph::new(left_line), top_cols[0]);
    frame.render_widget(
        Paragraph::new(right_line).alignment(Alignment::Right),
        top_cols[1],
    );

    // Row 1: status message or help line
    let bottom_line = if let Some(status) = &state.status {
        let mut spans = Vec::new();
        let badge = match status.kind {
            StatusKind::Success => Some((" OKAY! ", theme.success)),
            StatusKind::Error => Some((" ERROR ", theme.error)),
            StatusKind::Info => None,
        };
        if let Some((label, bg)) = badge {
            spans.push(Span::styled(
                label,
                Style::default()
                    .fg(theme.on)
                    .bg(bg)
                    .add_modifier(Modifier::BOLD),
            ));
        }
        let text_color = match status.kind {
            StatusKind::Error => theme.error,
            StatusKind::Success => theme.success,
            StatusKind::Info => theme.muted,
        };
        let text = if badge.is_some() {
            format!(" {}", status.text)
        } else {
            status.text.clone()
        };
        spans.push(Span::styled(text, Style::default().fg(text_color)));
        Line::from(spans)
    } else {
        build_help_line(help, theme)
    };

    frame.render_widget(Paragraph::new(bottom_line), rows[1]);
}
