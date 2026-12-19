use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

use crate::k8s::types::Entry;
use crate::theme::Theme;
use crate::util::json::is_json;
use crate::util::mask::{MaskMode, mask_value_for_display};
use crate::util::text::truncate_display;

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
        RowStatus::New => ('+', Some(theme.success)),
        RowStatus::Renamed => ('»', Some(theme.accent)),
        RowStatus::Changed => ('~', Some(theme.warn)),
        RowStatus::Unchanged => (' ', None),
    }
}

fn truncate_str(s: &str, max_cells: usize) -> String {
    truncate_display(s, max_cells)
}

fn build_value_preview(
    entry: &Entry,
    dim: bool,
    mask_mode: MaskMode,
    max_width: usize,
    theme: &Theme,
) -> Line<'static> {
    if entry.binary {
        let mut spans = Vec::new();
        let badge_style = if dim {
            Style::default().add_modifier(Modifier::DIM)
        } else {
            Style::default().fg(theme.warn)
        };
        let text_style = Style::default().add_modifier(Modifier::DIM);
        spans.push(Span::styled("[bin]", badge_style));
        let remaining = max_width.saturating_sub(6);
        if remaining > 0 {
            spans.push(Span::raw(" "));
            let preview = if mask_mode == MaskMode::HideAll {
                "••••••••".to_string()
            } else {
                let raw_text = entry
                    .raw_bytes
                    .as_deref()
                    .map(|b| STANDARD.encode(b))
                    .unwrap_or_else(|| entry.value.clone());
                let excerpt = truncate_str(&raw_text, 20.min(remaining));
                if let Some(bytes) = &entry.raw_bytes {
                    truncate_str(&format!("{excerpt} ({}B)", bytes.len()), remaining)
                } else {
                    excerpt
                }
            };
            spans.push(Span::styled(preview, text_style));
        }
        return Line::from(spans);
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
        let display = mask_value_for_display(&entry.key, &entry.value, mask_mode);
        let fully_masked = display == "••••••••";
        let one_line = display.replace('\n', "↵");
        let mut style = Style::default();
        if dim {
            style = style.add_modifier(Modifier::DIM);
        } else if fully_masked {
            style = style.fg(theme.muted);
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
    mask_mode: MaskMode,
    theme: &Theme,
) {
    if area.height == 0 || area.width < 6 {
        return;
    }

    let is_editing = editing.is_some();
    if is_editing && !dim {
        frame.render_widget(
            Block::default().style(Style::default().bg(theme.panel)),
            area,
        );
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
    if is_editing && !dim {
        bar_style = bar_style
            .fg(theme.warn)
            .bg(theme.panel)
            .add_modifier(Modifier::BOLD);
    } else if selected && !dim {
        bar_style = bar_style.fg(theme.accent);
    }
    if dim {
        bar_style = bar_style.add_modifier(Modifier::DIM);
    }
    let mut marker_style = Style::default();
    if is_editing && !dim {
        marker_style = marker_style.bg(theme.panel);
    }
    if dim {
        marker_style = marker_style.add_modifier(Modifier::DIM);
    } else if let Some(c) = m_color {
        marker_style = marker_style.fg(c);
    }
    let bar_glyph = if is_editing && !dim {
        "▸"
    } else if selected && !dim {
        "▌"
    } else {
        " "
    };
    let prefix = Line::from(vec![
        Span::styled(bar_glyph, bar_style),
        Span::styled(format!("{m_ch} "), marker_style),
    ]);
    let mut prefix_widget = Paragraph::new(prefix);
    if is_editing && !dim {
        prefix_widget = prefix_widget.style(Style::default().bg(theme.panel));
    }
    frame.render_widget(prefix_widget, cols[0]);

    // Name column
    let name_line = match editing {
        Some((EditingField::Name, field)) => {
            let cx = cols[1].x + field.cursor_x_offset(name_width as usize);
            frame.set_cursor_position((cx, cols[1].y));
            field.render_line(true, name_width as usize)
        }
        _ => {
            let empty_key = entry.key.trim().is_empty();
            let text = if empty_key { "(unnamed)" } else { &entry.key };
            let mut style = Style::default();
            if dim {
                style = style.add_modifier(Modifier::DIM);
            } else if empty_key {
                style = style.fg(theme.error);
            } else if selected || is_editing {
                style = style.fg(theme.accent).add_modifier(Modifier::BOLD);
            }
            if (selected || is_editing) && !dim {
                style = style.add_modifier(Modifier::BOLD);
            }
            Line::from(Span::styled(truncate_str(text, name_width as usize), style))
        }
    };
    let mut name_widget = Paragraph::new(name_line);
    if is_editing && !dim {
        let mut s = Style::default().bg(theme.panel);
        if matches!(editing, Some((EditingField::Name, _))) {
            s = s.fg(theme.warn).add_modifier(Modifier::BOLD);
        }
        name_widget = name_widget.style(s);
    }
    frame.render_widget(name_widget, cols[1]);

    // Separator
    let sep_style = if is_editing && !dim {
        Style::default()
            .fg(theme.accent)
            .bg(theme.panel)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().add_modifier(Modifier::DIM)
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(" = ", sep_style))),
        cols[2],
    );

    // Value column
    let val_line = match editing {
        Some((EditingField::Value, field)) => {
            let cx = cols[3].x + field.cursor_x_offset(value_width as usize);
            frame.set_cursor_position((cx, cols[3].y));
            field.render_line(true, value_width as usize)
        }
        _ => build_value_preview(entry, dim, mask_mode, value_width as usize, theme),
    };
    let mut val_widget = Paragraph::new(val_line);
    if is_editing && !dim {
        let mut s = Style::default().bg(theme.panel);
        if matches!(editing, Some((EditingField::Value, _))) {
            s = s.fg(theme.warn).add_modifier(Modifier::BOLD);
        }
        val_widget = val_widget.style(s);
    }
    frame.render_widget(val_widget, cols[3]);
}
