use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState};

use crate::k8s::types::EntryChange;
use crate::theme::Theme;
use crate::util::mask::{MaskMode, mask_value_for_display};
use crate::util::text::{sanitize_single_line, truncate_display};

use super::titled_box::render_titled_box;

fn shorten(s: &str, max_cells: usize) -> String {
    truncate_display(&sanitize_single_line(s), max_cells.max(4))
}

fn change_line(
    change: &EntryChange,
    width: usize,
    mask_mode: MaskMode,
    theme: &Theme,
) -> Line<'static> {
    let w = width.saturating_sub(16).max(10);
    match change {
        EntryChange::Added {
            key,
            new_value,
            binary,
        } => {
            let safe_key = sanitize_single_line(key);
            let shown = if *binary {
                new_value.clone()
            } else {
                mask_value_for_display(key, new_value, mask_mode)
            };
            let bin = if *binary { " (binary)" } else { "" };
            Line::from(Span::styled(
                format!("+ {safe_key} = {}{bin}", shorten(&shown, w)),
                Style::default().fg(theme.success),
            ))
        }
        EntryChange::Removed { key } => Line::from(Span::styled(
            format!("- {}", sanitize_single_line(key)),
            Style::default().fg(theme.error),
        )),
        EntryChange::Changed {
            key,
            old_value,
            new_value,
        } => {
            let safe_key = sanitize_single_line(key);
            let shown_old = mask_value_for_display(key, old_value, mask_mode);
            let shown_new = mask_value_for_display(key, new_value, mask_mode);
            Line::from(Span::styled(
                format!(
                    "~ {safe_key}: {} → {}",
                    shorten(&shown_old, w / 2),
                    shorten(&shown_new, w / 2)
                ),
                Style::default().fg(theme.warn),
            ))
        }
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
                format!(
                    "» {} → {}{suffix}",
                    sanitize_single_line(old_key),
                    sanitize_single_line(key)
                ),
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
    mask_mode: MaskMode,
    scroll: &mut usize,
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
    let max_scroll = changes.len().saturating_sub(body_height);
    *scroll = (*scroll).min(max_scroll);
    let offset = *scroll;
    if changes.is_empty() {
        lines.push(Line::from(Span::styled("No changes to save.", dim)));
    } else {
        let end = (offset + body_height).min(changes.len());
        for c in &changes[offset..end] {
            lines.push(change_line(c, area.width as usize, mask_mode, theme));
        }
    }
    frame.render_widget(Paragraph::new(lines), chunks[0]);

    if changes.len() > body_height {
        let mut sb_state = ScrollbarState::new(changes.len()).position(offset);
        frame.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .thumb_style(Style::default().fg(theme.accent))
                .track_style(Style::default().fg(theme.border)),
            chunks[0],
            &mut sb_state,
        );
    }

    let restart_line = Line::from(Span::styled(
        format!(
            "{} Rolling-restart deployments using this secret",
            if restart_on_save { "[x]" } else { "[ ]" }
        ),
        if restart_on_save {
            Style::default().fg(theme.success)
        } else {
            Style::default()
        },
    ));
    frame.render_widget(Paragraph::new(restart_line), chunks[1]);

    let help = if changes.is_empty() {
        "Esc to close"
    } else if changes.len() > body_height {
        "↑/↓ scroll · y/Enter confirm · space toggle restart · n/Esc cancel"
    } else {
        "y/Enter confirm · space toggle restart · n/Esc cancel"
    };
    frame.render_widget(Paragraph::new(Span::styled(help, dim)), chunks[2]);
}
