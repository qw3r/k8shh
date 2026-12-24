use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};

use crate::state::store::ActionMenuGroup;
use crate::theme::Theme;

pub struct ActionMenuItem {
    pub key: &'static str,
    pub label: &'static str,
    pub hint: Option<&'static str>,
}

pub fn menu_title(group: ActionMenuGroup) -> &'static str {
    match group {
        ActionMenuGroup::Root => "Actions",
        ActionMenuGroup::File => "Actions › File",
        ActionMenuGroup::Secret => "Actions › Secret",
        ActionMenuGroup::Backups => "Actions › Backups",
        ActionMenuGroup::Entry => "Actions › Entry",
        ActionMenuGroup::View => "Actions › View",
    }
}

pub fn menu_items(group: ActionMenuGroup) -> &'static [ActionMenuItem] {
    match group {
        ActionMenuGroup::Root => &[
            ActionMenuItem {
                key: "f",
                label: "File",
                hint: Some("export · import"),
            },
            ActionMenuItem {
                key: "s",
                label: "Secret",
                hint: Some("save · reload · reset · diff · undo/redo"),
            },
            ActionMenuItem {
                key: "b",
                label: "Backups",
                hint: Some("key history · all backups"),
            },
            ActionMenuItem {
                key: "e",
                label: "Entry",
                hint: Some("add · rename · copy · view · delete"),
            },
            ActionMenuItem {
                key: "v",
                label: "View",
                hint: Some("mask · theme · resize · help"),
            },
        ],
        ActionMenuGroup::File => &[
            ActionMenuItem {
                key: "e",
                label: "Export secret (JSON / .env)",
                hint: None,
            },
            ActionMenuItem {
                key: "i",
                label: "Import secret (JSON / .env)",
                hint: None,
            },
        ],
        ActionMenuGroup::Secret => &[
            ActionMenuItem {
                key: "s",
                label: "Save changes",
                hint: Some("Ctrl+S"),
            },
            ActionMenuItem {
                key: "r",
                label: "Reload from cluster",
                hint: None,
            },
            ActionMenuItem {
                key: "x",
                label: "Reset local edits",
                hint: None,
            },
            ActionMenuItem {
                key: "d",
                label: "Diff selected key",
                hint: Some("d"),
            },
            ActionMenuItem {
                key: "u",
                label: "Undo",
                hint: Some("Ctrl+U"),
            },
            ActionMenuItem {
                key: "R",
                label: "Redo",
                hint: Some("Ctrl+R"),
            },
        ],
        ActionMenuGroup::Backups => &[
            ActionMenuItem {
                key: "k",
                label: "Key history",
                hint: Some("b"),
            },
            ActionMenuItem {
                key: "a",
                label: "All backups for secret",
                hint: None,
            },
        ],
        ActionMenuGroup::Entry => &[
            ActionMenuItem {
                key: "a",
                label: "Add entry",
                hint: Some("a"),
            },
            ActionMenuItem {
                key: "n",
                label: "Rename key",
                hint: Some("n / F2"),
            },
            ActionMenuItem {
                key: "y",
                label: "Copy value",
                hint: Some("y"),
            },
            ActionMenuItem {
                key: "v",
                label: "View value",
                hint: Some("v"),
            },
            ActionMenuItem {
                key: "d",
                label: "Delete entry",
                hint: Some("Del / Bksp"),
            },
        ],
        ActionMenuGroup::View => &[
            ActionMenuItem {
                key: "m",
                label: "Cycle masking",
                hint: Some("Alt+h"),
            },
            ActionMenuItem {
                key: "t",
                label: "Theme selector",
                hint: Some("Ctrl+T"),
            },
            ActionMenuItem {
                key: "r",
                label: "Resize split mode",
                hint: None,
            },
            ActionMenuItem {
                key: "?",
                label: "Help cheatsheet",
                hint: Some("?"),
            },
        ],
    }
}

fn badge_color(group: ActionMenuGroup, key: &str, theme: &Theme) -> Color {
    match (group, key) {
        (ActionMenuGroup::Secret, "s") => theme.success,
        (ActionMenuGroup::Secret, "x") | (ActionMenuGroup::Entry, "d") => theme.error,
        _ => theme.accent,
    }
}

/// Renders a compact floating k9s-style `:` which-key popup anchored at the
/// bottom of `area` (just above the status bar).
pub fn render_action_menu(frame: &mut Frame, area: Rect, group: ActionMenuGroup, theme: &Theme) {
    let items = menu_items(group);
    let title = menu_title(group);
    let footer = if group == ActionMenuGroup::Root {
        "Esc cancel"
    } else {
        "Bksp back · Esc cancel"
    };

    // Border (2) + items + footer (1)
    let desired_h = (items.len() as u16).saturating_add(3);
    let height = desired_h.min(area.height);
    if height < 3 || area.width < 16 {
        return;
    }

    let content_w = items
        .iter()
        .map(|it| {
            let hint_w = it.hint.map_or(0, |h| h.len() + 3);
            6 + it.label.len() + hint_w
        })
        .max()
        .unwrap_or(24)
        .max(title.len() + 4)
        .max(footer.len() + 4);
    let max_w = area.width.saturating_sub(2).max(16) as usize;
    let width = (content_w + 4).min(max_w).max(32.min(max_w)) as u16;

    let x = area.x + 1;
    let y = area.y + area.height.saturating_sub(height);
    let popup = Rect {
        x,
        y,
        width,
        height,
    };

    frame.render_widget(Clear, popup);
    let block = Block::default()
        .title(Span::styled(
            format!(" : {title} "),
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.accent).bg(theme.panel))
        .style(Style::default().bg(theme.panel));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    if inner.height == 0 || inner.width == 0 {
        return;
    }

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(inner);

    let dim = Style::default().fg(theme.muted).add_modifier(Modifier::DIM);
    let lines: Vec<Line<'static>> = items
        .iter()
        .map(|it| {
            let mut spans = vec![
                Span::styled(" [", dim),
                Span::styled(
                    it.key.to_string(),
                    Style::default()
                        .fg(badge_color(group, it.key, theme))
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled("] ", dim),
                Span::raw(it.label.to_string()),
            ];
            if let Some(hint) = it.hint {
                spans.push(Span::styled(format!("  ({hint})"), dim));
            }
            Line::from(spans)
        })
        .collect();

    frame.render_widget(Paragraph::new(lines), rows[0]);
    frame.render_widget(
        Paragraph::new(Span::styled(format!(" {footer}"), dim)),
        rows[1],
    );
}
