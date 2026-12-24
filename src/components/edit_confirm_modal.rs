use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState};

use crate::state::store::EditExitTarget;
use crate::theme::Theme;
use crate::util::json::{is_json, pretty};
use crate::util::mask::{MaskMode, mask_value_for_display};
use crate::util::text::sanitize_single_line;

use super::key_diff_modal::{DiffLine, diff_lines};
use super::titled_box::render_titled_box;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditConfirmButton {
    #[default]
    Keep,
    Discard,
    Back,
}

impl EditConfirmButton {
    pub fn next(self) -> Self {
        match self {
            Self::Keep => Self::Discard,
            Self::Discard => Self::Back,
            Self::Back => Self::Keep,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Self::Keep => Self::Back,
            Self::Discard => Self::Keep,
            Self::Back => Self::Discard,
        }
    }
}

fn format_for_diff(val: &str) -> Vec<String> {
    if is_json(val) {
        pretty(val).lines().map(str::to_string).collect()
    } else if val.is_empty() {
        Vec::new()
    } else {
        val.split('\n').map(str::to_string).collect()
    }
}

pub fn build_edit_diff_lines(
    target: EditExitTarget,
    entry_key: &str,
    old_text: &str,
    new_text: &str,
    is_binary: bool,
    mask_mode: MaskMode,
    theme: &Theme,
) -> Vec<Line<'static>> {
    let dim = Style::default().add_modifier(Modifier::DIM);
    let mut lines: Vec<Line<'static>> = Vec::new();

    match target {
        EditExitTarget::Name => {
            lines.push(Line::from(Span::styled(
                format!("- {}", sanitize_single_line(old_text)),
                Style::default().fg(theme.error),
            )));
            lines.push(Line::from(Span::styled(
                format!("+ {}", sanitize_single_line(new_text)),
                Style::default().fg(theme.success),
            )));
        }
        EditExitTarget::Value | EditExitTarget::ValueModal => {
            let shown_old = if is_binary {
                old_text.to_string()
            } else {
                mask_value_for_display(entry_key, old_text, mask_mode)
            };
            let shown_new = if is_binary {
                new_text.to_string()
            } else {
                mask_value_for_display(entry_key, new_text, mask_mode)
            };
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
        }
    }

    lines
}

#[allow(clippy::too_many_arguments)]
pub fn render_edit_confirm_modal(
    frame: &mut Frame,
    area: Rect,
    target: EditExitTarget,
    entry_key: &str,
    old_text: &str,
    new_text: &str,
    is_binary: bool,
    mask_mode: MaskMode,
    focus: EditConfirmButton,
    scroll: &mut usize,
    theme: &Theme,
) {
    let badge = match target {
        EditExitTarget::Name => "key name",
        EditExitTarget::Value | EditExitTarget::ValueModal => "value",
    };
    let inner = render_titled_box(
        frame,
        area,
        "Keep changes?",
        Some(badge),
        theme.accent,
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
            Constraint::Length(1),
        ])
        .split(inner);

    let dim = Style::default().fg(theme.muted);
    let mut lines = Vec::new();
    if target != EditExitTarget::Name {
        let key_display = if entry_key.trim().is_empty() {
            "(unnamed)".to_string()
        } else {
            sanitize_single_line(entry_key)
        };
        lines.push(Line::from(vec![
            Span::styled("Key: ", dim),
            Span::styled(key_display, Style::default().add_modifier(Modifier::BOLD)),
        ]));
    }
    lines.extend(build_edit_diff_lines(
        target, entry_key, old_text, new_text, is_binary, mask_mode, theme,
    ));

    let body_h = chunks[0].height as usize;
    let total = lines.len();
    let max_scroll = total.saturating_sub(body_h);
    *scroll = (*scroll).min(max_scroll);
    let offset = *scroll;
    let visible: Vec<Line<'static>> = lines.into_iter().skip(offset).take(body_h).collect();
    frame.render_widget(Paragraph::new(visible), chunks[0]);

    if total > body_h && body_h > 0 {
        let mut sb = ScrollbarState::new(total).position(offset);
        frame.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .thumb_style(Style::default().fg(theme.accent))
                .track_style(Style::default().fg(theme.border)),
            chunks[0],
            &mut sb,
        );
    }

    let keep_style = if focus == EditConfirmButton::Keep {
        Style::default()
            .bg(theme.success)
            .fg(theme.on)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
            .fg(theme.success)
            .add_modifier(Modifier::BOLD)
    };
    let discard_style = if focus == EditConfirmButton::Discard {
        Style::default()
            .bg(theme.error)
            .fg(theme.on)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme.error)
    };
    let back_style = if focus == EditConfirmButton::Back {
        Style::default()
            .bg(theme.accent)
            .fg(theme.on)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme.muted)
    };

    let keep_span = if focus == EditConfirmButton::Keep {
        Span::styled("▸ Keep [y] ", keep_style)
    } else {
        Span::styled("[ Keep [y] ]", keep_style)
    };
    let discard_span = if focus == EditConfirmButton::Discard {
        Span::styled("▸ Discard [n] ", discard_style)
    } else {
        Span::styled("[ Discard [n] ]", discard_style)
    };
    let back_span = if focus == EditConfirmButton::Back {
        Span::styled("▸ Back [Esc] ", back_style)
    } else {
        Span::styled("[ Back [Esc] ]", back_style)
    };

    frame.render_widget(
        Paragraph::new(Line::from(vec![
            keep_span,
            Span::raw("  "),
            discard_span,
            Span::raw("  "),
            back_span,
        ])),
        chunks[2],
    );

    let hint = if total > body_h {
        "Tab/←/→ switch · ↑/↓ scroll · y/k keep · d/n discard · Esc back"
    } else {
        "Tab/←/→ switch · y/k keep · d/n discard · Esc back"
    };
    frame.render_widget(Paragraph::new(Span::styled(hint, dim)), chunks[3]);
}
