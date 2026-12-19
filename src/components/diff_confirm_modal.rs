use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
};

use crate::k8s::types::{Entry, EntryChange};
use crate::theme::Theme;
use crate::util::json::{is_json, pretty};
use crate::util::json_highlight::highlight_json_line;
use crate::util::mask::{MaskMode, mask_value_for_display};
use crate::util::text::{sanitize_single_line, truncate_display};

use super::key_diff_modal::{DiffLine, diff_lines};
use super::titled_box::render_titled_box;

fn format_for_diff(val: &str) -> Vec<String> {
    if is_json(val) {
        pretty(val).lines().map(str::to_string).collect()
    } else if val.is_empty() {
        Vec::new()
    } else {
        val.split('\n').map(str::to_string).collect()
    }
}

fn change_list_line(
    change: &EntryChange,
    selected: bool,
    focused: bool,
    width: usize,
    theme: &Theme,
) -> Line<'static> {
    let prefix = if selected { "› " } else { "  " };
    let (badge, label, color) = match change {
        EntryChange::Added { key, binary, .. } => (
            "+",
            format!(
                "{}{}",
                sanitize_single_line(key),
                if *binary { " (bin)" } else { "" }
            ),
            theme.success,
        ),
        EntryChange::Removed { key } => ("-", sanitize_single_line(key), theme.error),
        EntryChange::Changed { key, .. } => ("~", sanitize_single_line(key), theme.warn),
        EntryChange::Renamed {
            old_key,
            key,
            value_changed,
            ..
        } => (
            "»",
            format!(
                "{} → {}{}",
                sanitize_single_line(old_key),
                sanitize_single_line(key),
                if *value_changed { " *" } else { "" }
            ),
            theme.accent,
        ),
    };

    let text = truncate_display(&format!("{prefix}{badge} {label}"), width.max(4));
    let style = if selected && focused {
        Style::default()
            .fg(theme.on)
            .bg(theme.accent)
            .add_modifier(Modifier::BOLD)
    } else if selected {
        Style::default().fg(color).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(color)
    };
    Line::from(Span::styled(text, style))
}

fn build_preview_lines(
    change: &EntryChange,
    original: &[Entry],
    mask_mode: MaskMode,
    theme: &Theme,
) -> (String, Vec<Line<'static>>) {
    let dim = Style::default().add_modifier(Modifier::DIM);
    let mut lines: Vec<Line<'static>> = Vec::new();

    match change {
        EntryChange::Added {
            key,
            new_value,
            binary,
        } => {
            let safe_key = sanitize_single_line(key);
            let title = format!("+ {safe_key} (added)");
            if *binary {
                lines.push(Line::from(Span::styled(
                    sanitize_single_line(new_value),
                    Style::default().fg(theme.success),
                )));
            } else {
                let shown = mask_value_for_display(key, new_value, mask_mode);
                let json = is_json(&shown);
                let formatted = format_for_diff(&shown);
                if formatted.is_empty() {
                    lines.push(Line::from(Span::styled("(empty)", dim)));
                } else {
                    for l in formatted {
                        if json {
                            let mut spans =
                                vec![Span::styled("+ ", Style::default().fg(theme.success))];
                            spans.extend(highlight_json_line(&l, theme).spans);
                            lines.push(Line::from(spans));
                        } else {
                            lines.push(Line::from(Span::styled(
                                format!("+ {}", sanitize_single_line(&l)),
                                Style::default().fg(theme.success),
                            )));
                        }
                    }
                }
            }
            (title, lines)
        }
        EntryChange::Removed { key } => {
            let safe_key = sanitize_single_line(key);
            let title = format!("- {safe_key} (removed)");
            if let Some(orig) = original.iter().find(|o| o.key == *key) {
                let shown = if orig.binary {
                    orig.value.clone()
                } else {
                    mask_value_for_display(&orig.key, &orig.value, mask_mode)
                };
                let formatted = format_for_diff(&shown);
                if formatted.is_empty() {
                    lines.push(Line::from(Span::styled("(empty)", dim)));
                } else {
                    for l in formatted {
                        lines.push(Line::from(Span::styled(
                            format!("- {}", sanitize_single_line(&l)),
                            Style::default().fg(theme.error),
                        )));
                    }
                }
            } else {
                lines.push(Line::from(Span::styled("Key will be deleted.", dim)));
            }
            (title, lines)
        }
        EntryChange::Changed {
            key,
            old_value,
            new_value,
        } => {
            let safe_key = sanitize_single_line(key);
            let title = format!("~ {safe_key} (changed)");
            let shown_old = mask_value_for_display(key, old_value, mask_mode);
            let shown_new = mask_value_for_display(key, new_value, mask_mode);
            let old_lines = format_for_diff(&shown_old);
            let new_lines = format_for_diff(&shown_new);
            if old_lines == new_lines {
                lines.push(Line::from(Span::styled(
                    "Value changed (masked — press Alt+h / ⌥h to reveal).",
                    dim,
                )));
            } else {
                for dl in diff_lines(&old_lines, &new_lines) {
                    match dl {
                        DiffLine::Same(l) => lines.push(Line::from(Span::styled(
                            format!("  {}", sanitize_single_line(&l)),
                            dim,
                        ))),
                        DiffLine::Removed(l) => lines.push(Line::from(Span::styled(
                            format!("- {}", sanitize_single_line(&l)),
                            Style::default().fg(theme.error),
                        ))),
                        DiffLine::Added(l) => lines.push(Line::from(Span::styled(
                            format!("+ {}", sanitize_single_line(&l)),
                            Style::default().fg(theme.success),
                        ))),
                    }
                }
            }
            (title, lines)
        }
        EntryChange::Renamed {
            old_key,
            key,
            value_changed,
            old_value,
            new_value,
        } => {
            let safe_old = sanitize_single_line(old_key);
            let safe_new = sanitize_single_line(key);
            let title = format!("» {safe_old} → {safe_new}");
            lines.push(Line::from(vec![
                Span::styled("Key: ", dim),
                Span::styled(safe_old, Style::default().fg(theme.error)),
                Span::styled(" → ", dim),
                Span::styled(safe_new, Style::default().fg(theme.success)),
            ]));
            lines.push(Line::default());
            if *value_changed {
                let shown_old = mask_value_for_display(old_key, old_value, mask_mode);
                let shown_new = mask_value_for_display(key, new_value, mask_mode);
                let old_lines = format_for_diff(&shown_old);
                let new_lines = format_for_diff(&shown_new);
                if old_lines == new_lines {
                    lines.push(Line::from(Span::styled(
                        "Value changed (masked — press Alt+h / ⌥h to reveal).",
                        dim,
                    )));
                } else {
                    for dl in diff_lines(&old_lines, &new_lines) {
                        match dl {
                            DiffLine::Same(l) => lines.push(Line::from(Span::styled(
                                format!("  {}", sanitize_single_line(&l)),
                                dim,
                            ))),
                            DiffLine::Removed(l) => lines.push(Line::from(Span::styled(
                                format!("- {}", sanitize_single_line(&l)),
                                Style::default().fg(theme.error),
                            ))),
                            DiffLine::Added(l) => lines.push(Line::from(Span::styled(
                                format!("+ {}", sanitize_single_line(&l)),
                                Style::default().fg(theme.success),
                            ))),
                        }
                    }
                }
            } else {
                lines.push(Line::from(Span::styled("Value unchanged.", dim)));
            }
            (title, lines)
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_diff_confirm_modal(
    frame: &mut Frame,
    area: Rect,
    changes: &[EntryChange],
    original: &[Entry],
    restart_on_save: bool,
    mask_mode: MaskMode,
    selected_index: &mut usize,
    preview_scroll: &mut usize,
    focus_preview: bool,
    theme: &Theme,
) {
    let extra = format!(
        "{} change{}",
        changes.len(),
        if changes.len() == 1 { "" } else { "s" }
    );
    let inner = render_titled_box(
        frame,
        area,
        "Review changes",
        Some(&extra),
        theme.border,
        theme.accent,
        Some(theme.panel),
    );
    if inner.width < 12 || inner.height < 4 {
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

    if changes.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled("No changes to save.", dim))),
            chunks[0],
        );
    } else {
        *selected_index = (*selected_index).min(changes.len().saturating_sub(1));
        let sel = *selected_index;

        let panes = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(36), Constraint::Percentage(64)])
            .split(chunks[0]);

        // Left pane: selectable changes list
        let left_border = if !focus_preview {
            theme.accent
        } else {
            theme.border
        };
        let left_block = Block::default()
            .borders(Borders::RIGHT)
            .border_style(Style::default().fg(left_border));
        let left_inner = left_block.inner(panes[0]);
        frame.render_widget(left_block, panes[0]);

        let list_h = left_inner.height as usize;
        let max_start = changes.len().saturating_sub(list_h);
        let start = sel.saturating_sub(list_h / 2).min(max_start);
        let end = (start + list_h).min(changes.len());
        let list_lines: Vec<Line<'static>> = changes[start..end]
            .iter()
            .enumerate()
            .map(|(i, c)| {
                change_list_line(
                    c,
                    start + i == sel,
                    !focus_preview,
                    left_inner.width as usize,
                    theme,
                )
            })
            .collect();
        frame.render_widget(Paragraph::new(list_lines), left_inner);

        if changes.len() > list_h && list_h > 0 {
            let mut sb = ScrollbarState::new(changes.len()).position(sel);
            frame.render_stateful_widget(
                Scrollbar::new(ScrollbarOrientation::VerticalRight)
                    .thumb_style(Style::default().fg(theme.accent))
                    .track_style(Style::default().fg(theme.border)),
                left_inner,
                &mut sb,
            );
        }

        // Right pane: formatted diff preview for the selected change
        let right_inner = Rect {
            x: panes[1].x + 1,
            y: panes[1].y,
            width: panes[1].width.saturating_sub(1),
            height: panes[1].height,
        };
        if right_inner.width > 0 && right_inner.height > 0 {
            let (preview_title, preview_lines) =
                build_preview_lines(&changes[sel], original, mask_mode, theme);

            let right_parts = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Length(1), Constraint::Min(1)])
                .split(right_inner);

            let title_style = if focus_preview {
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().add_modifier(Modifier::BOLD)
            };
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    truncate_display(&preview_title, right_parts[0].width as usize),
                    title_style,
                ))),
                right_parts[0],
            );

            let body_h = right_parts[1].height as usize;
            let total = preview_lines.len();
            let max_scroll = total.saturating_sub(body_h);
            *preview_scroll = (*preview_scroll).min(max_scroll);
            let offset = *preview_scroll;
            let visible: Vec<Line<'static>> = preview_lines
                .into_iter()
                .skip(offset)
                .take(body_h)
                .collect();
            frame.render_widget(Paragraph::new(visible), right_parts[1]);

            if total > body_h && body_h > 0 {
                let mut sb = ScrollbarState::new(total).position(offset);
                frame.render_stateful_widget(
                    Scrollbar::new(ScrollbarOrientation::VerticalRight)
                        .thumb_style(Style::default().fg(theme.accent))
                        .track_style(Style::default().fg(theme.border)),
                    right_parts[1],
                    &mut sb,
                );
            }
        }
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
    } else {
        "↑/↓ select · Tab/←/→ pane · PgUp/PgDn scroll preview · y/Enter confirm · space restart · n/Esc cancel"
    };
    frame.render_widget(Paragraph::new(Span::styled(help, dim)), chunks[2]);
}
