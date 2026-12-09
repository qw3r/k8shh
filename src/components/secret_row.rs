use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::k8s::types::Entry;
use crate::theme::Theme;
use crate::util::json::is_json;

use super::text_field::TextFieldState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowStatus {
    New,
    Renamed,
    Changed,
    Unchanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditingField {
    Name,
    Value,
}

fn marker(status: RowStatus, theme: &Theme) -> (char, Option<Color>) {
    match status {
        RowStatus::New => ('+', Some(Color::Green)),
        RowStatus::Renamed => ('»', Some(theme.accent)),
        RowStatus::Changed => ('~', Some(Color::Yellow)),
        RowStatus::Unchanged => (' ', None),
    }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = s.chars().count();
    if count > max_chars {
        let take = max_chars.saturating_sub(1);
        let prefix: String = s.chars().take(take).collect();
        format!("{prefix}…")
    } else {
        s.to_string()
    }
}

fn build_value_preview(
    entry: &Entry,
    dim: bool,
    max_width: usize,
    theme: &Theme,
) -> Line<'static> {
    if entry.binary {
        let mut style = Style::default().add_modifier(Modifier::DIM);
        if dim {
            style = style.add_modifier(Modifier::DIM);
        }
        return Line::from(Span::styled(
            truncate_str(&entry.value, max_width),
            style,
        ));
    }

    let mut spans = Vec::new();
    let mut remaining = max_width;
    if is_json(&entry.value) && remaining >= 3 {
        let mut brace_style = Style::default();
        if dim {
            brace_style = brace_style.add_modifier(Modifier::DIM);
        } else {
            brace_style = brace_style.fg(theme.syntax.key);
        }
        spans.push(Span::styled("{}", brace_style));
        spans.push(Span::raw(" "));
        remaining = remaining.saturating_sub(3);
    }

    if entry.value.is_empty() {
        spans.push(Span::styled(
            truncate_str("(empty)", remaining),
            Style::default().add_modifier(Modifier::DIM),
        ));
    } else {
        let one_line = entry.value.replace('\n', "↵");
        let mut style = Style::default();
        if dim {
            style = style.add_modifier(Modifier::DIM);
        }
        spans.push(Span::styled(truncate_str(&one_line, remaining), style));
    }

    Line::from(spans)
}

#[allow(clippy::too_many_arguments)]
pub fn render_secret_row(
    frame: &mut Frame,
    area: Rect,
    entry: &Entry,
    selected: bool,
    status: RowStatus,
    name_width: u16,
    value_width: u16,
    editing: Option<(EditingField, &TextFieldState)>,
    dim: bool,
    theme: &Theme,
) {
    if area.height == 0 || area.width < 6 {
        return;
    }

    let (m_ch, m_color) = marker(status, theme);
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(name_width),
            Constraint::Length(3),
            Constraint::Length(value_width),
        ])
        .split(area);

    // Prefix: cursor bar + status marker
    let mut bar_style = Style::default();
    if selected && !dim {
        bar_style = bar_style.fg(theme.accent);
    }
    if dim {
        bar_style = bar_style.add_modifier(Modifier::DIM);
    }
    let mut marker_style = Style::default();
    if dim {
        marker_style = marker_style.add_modifier(Modifier::DIM);
    } else if let Some(c) = m_color {
        marker_style = marker_style.fg(c);
    }
    let prefix = Line::from(vec![
        Span::styled(if selected && !dim { "▌" } else { " " }, bar_style),
        Span::styled(format!("{m_ch} "), marker_style),
    ]);
    frame.render_widget(Paragraph::new(prefix), cols[0]);

    // Name column
    let name_line = match editing {
        Some((EditingField::Name, field)) => field.render_line(true, name_width as usize),
        _ => {
            let empty_key = entry.key.trim().is_empty();
            let text = if empty_key { "(unnamed)" } else { &entry.key };
            let mut style = Style::default();
            if dim {
                style = style.add_modifier(Modifier::DIM);
            } else if empty_key {
                style = style.fg(Color::Red);
            } else if selected {
                style = style.fg(theme.accent).add_modifier(Modifier::BOLD);
            }
            if selected && !dim {
                style = style.add_modifier(Modifier::BOLD);
            }
            Line::from(Span::styled(
                truncate_str(text, name_width as usize),
                style,
            ))
        }
    };
    frame.render_widget(Paragraph::new(name_line), cols[1]);

    // Separator
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " = ",
            Style::default().add_modifier(Modifier::DIM),
        ))),
        cols[2],
    );

    // Value column
    let val_line = match editing {
        Some((EditingField::Value, field)) => field.render_line(true, value_width as usize),
        _ => build_value_preview(entry, dim, value_width as usize, theme),
    };
    frame.render_widget(Paragraph::new(val_line), cols[3]);
}
