use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::k8s::types::EntryChange;
use crate::theme::Theme;

use super::titled_box::render_titled_box;

fn shorten(s: &str, max_chars: usize) -> String {
    let one_line = s.replace('\n', "↵");
    let max = max_chars.max(4);
    let count = one_line.chars().count();
    if count > max {
        let prefix: String = one_line.chars().take(max - 1).collect();
        format!("{prefix}…")
    } else {
        one_line
    }
}

fn change_line(change: &EntryChange, width: usize, theme: &Theme) -> Line<'static> {
    let w = width.saturating_sub(16).max(10);
    match change {
        EntryChange::Added {
            key,
            new_value,
            binary,
        } => {
            let bin = if *binary { " (binary)" } else { "" };
            Line::from(Span::styled(
                format!("+ {key} = {}{bin}", shorten(new_value, w)),
                Style::default().fg(theme.success),
            ))
        }
        EntryChange::Removed { key } => Line::from(Span::styled(
            format!("- {key}"),
            Style::default().fg(theme.error),
        )),
        EntryChange::Changed {
            key,
            old_value,
            new_value,
        } => Line::from(Span::styled(
            format!(
                "~ {key}: {} → {}",
                shorten(old_value, w / 2),
                shorten(new_value, w / 2)
            ),
            Style::default().fg(theme.warn),
        )),
        EntryChange::Renamed {
            old_key,
            key,
            value_changed,
            ..
        } => {
            let suffix = if *value_changed {
                " (value changed)"
            } else {
                ""
            };
            Line::from(Span::styled(
                format!("» {old_key} → {key}{suffix}"),
                Style::default().fg(theme.accent),
            ))
        }
    }
}

pub fn render_diff_confirm_modal(
    frame: &mut Frame,
    area: Rect,
    changes: &[EntryChange],
    restart_on_save: bool,
    theme: &Theme,
) {
    let extra = changes.len().to_string();
    let inner = render_titled_box(
        frame,
        area,
        "Review changes",
        Some(&extra),
        theme.border,
        theme.accent,
        Some(theme.panel),
    );
    if inner.width == 0 || inner.height < 3 {
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(inner);

    let dim = Style::default().add_modifier(Modifier::DIM);
    let body_height = chunks[0].height as usize;

    let mut lines = Vec::new();
    if changes.is_empty() {
        lines.push(Line::from(Span::styled("No changes to save.", dim)));
    } else {
        let shown = changes.len().min(body_height);
        for c in &changes[..shown] {
            lines.push(change_line(c, area.width as usize, theme));
        }
        if changes.len() > shown {
            lines.push(Line::from(Span::styled(
                format!("…and {} more", changes.len() - shown),
                dim,
            )));
        }
    }
    frame.render_widget(Paragraph::new(lines), chunks[0]);

    let restart_line = Line::from(Span::styled(
        format!(
            "{} Rolling-restart deployments using this secret",
            if restart_on_save { "[x]" } else { "[ ]" }
        ),
        if restart_on_save {
            Style::default().fg(Color::Green)
        } else {
            Style::default()
        },
    ));
    frame.render_widget(Paragraph::new(restart_line), chunks[1]);

    let help = if changes.is_empty() {
        "Esc to close"
    } else {
        "y/Enter confirm · space toggle restart · n/Esc cancel"
    };
    frame.render_widget(Paragraph::new(Span::styled(help, dim)), chunks[2]);
}
