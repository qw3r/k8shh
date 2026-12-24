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

pub struct SearchResult {
    pub group: ActionMenuGroup,
    pub group_label: &'static str,
    pub group_key: &'static str,
    pub item: &'static ActionMenuItem,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionMenuState {
    pub selected: usize,
    pub search_active: bool,
    pub query: String,
}

impl ActionMenuState {
    pub fn reset(&mut self) {
        self.selected = 0;
        self.search_active = false;
        self.query.clear();
    }

    pub fn is_searching(&self) -> bool {
        self.search_active || !self.query.is_empty()
    }
}

pub const SUBGROUPS: &[(ActionMenuGroup, &str, &str)] = &[
    (ActionMenuGroup::File, "f", "File"),
    (ActionMenuGroup::Secret, "s", "Secret"),
    (ActionMenuGroup::Backups, "b", "Backups"),
    (ActionMenuGroup::Entry, "e", "Entry"),
    (ActionMenuGroup::View, "v", "View"),
];

pub fn subgroup_for_key(key: &str) -> Option<ActionMenuGroup> {
    SUBGROUPS
        .iter()
        .find(|(_, k, _)| *k == key)
        .map(|(g, _, _)| *g)
}

pub fn group_index(group: ActionMenuGroup) -> usize {
    SUBGROUPS
        .iter()
        .position(|(g, _, _)| *g == group)
        .unwrap_or(0)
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

/// Filters all leaf commands across all groups case-insensitively by shortcut
/// sequence (e.g. `fe` or `f e`), group label, action label, or hint.
pub fn search_items(query: &str) -> Vec<SearchResult> {
    let q = query.trim().to_ascii_lowercase();
    let q_compact: String = q.chars().filter(|c| !c.is_whitespace()).collect();
    let mut results = Vec::new();
    for &(group, group_key, group_label) in SUBGROUPS {
        for item in menu_items(group) {
            if q.is_empty() {
                results.push(SearchResult {
                    group,
                    group_label,
                    group_key,
                    item,
                });
                continue;
            }
            let seq_spaced = format!("{group_key} {}", item.key).to_ascii_lowercase();
            let seq_compact = format!("{group_key}{}", item.key).to_ascii_lowercase();
            let group_lc = group_label.to_ascii_lowercase();
            let label_lc = item.label.to_ascii_lowercase();
            let hint_lc = item.hint.unwrap_or("").to_ascii_lowercase();
            let matched = seq_spaced.contains(&q)
                || (!q_compact.is_empty() && seq_compact.contains(&q_compact))
                || group_lc.contains(&q)
                || label_lc.contains(&q)
                || hint_lc.contains(&q);
            if matched {
                results.push(SearchResult {
                    group,
                    group_label,
                    group_key,
                    item,
                });
            }
        }
    }
    results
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
pub fn render_action_menu(
    frame: &mut Frame,
    area: Rect,
    group: ActionMenuGroup,
    state: &ActionMenuState,
    theme: &Theme,
) {
    let searching = state.is_searching();
    let dim = Style::default().fg(theme.muted).add_modifier(Modifier::DIM);
    let selected_style = Style::default()
        .bg(theme.accent)
        .fg(theme.on)
        .add_modifier(Modifier::BOLD);

    let (title, footer, all_lines, max_item_w): (&str, &str, Vec<Line<'static>>, usize) =
        if searching {
            let matches = search_items(&state.query);
            let selected = if matches.is_empty() {
                0
            } else {
                state.selected.min(matches.len() - 1)
            };
            let mut max_w = 24usize;
            let lines: Vec<Line<'static>> = if matches.is_empty() {
                vec![Line::from(Span::styled("  No matching commands.", dim))]
            } else {
                matches
                    .iter()
                    .enumerate()
                    .map(|(idx, res)| {
                        let is_sel = idx == selected;
                        let hint_w = res.item.hint.map_or(0, |h| h.len() + 3);
                        let row_w = 10 + res.group_label.len() + 3 + res.item.label.len() + hint_w;
                        max_w = max_w.max(row_w);
                        let prefix = if is_sel { "> " } else { "  " };
                        let seq = format!("{} {}", res.group_key, res.item.key);
                        let label = format!("{} › {}", res.group_label, res.item.label);
                        if is_sel {
                            let mut spans = vec![
                                Span::styled(prefix, selected_style),
                                Span::styled(format!("[{seq}] "), selected_style),
                                Span::styled(label, selected_style),
                            ];
                            if let Some(hint) = res.item.hint {
                                spans.push(Span::styled(format!("  ({hint})"), selected_style));
                            }
                            Line::from(spans).style(selected_style)
                        } else {
                            let mut spans = vec![
                                Span::raw(prefix),
                                Span::styled("[", dim),
                                Span::styled(
                                    seq,
                                    Style::default()
                                        .fg(badge_color(res.group, res.item.key, theme))
                                        .add_modifier(Modifier::BOLD),
                                ),
                                Span::styled("] ", dim),
                                Span::raw(label),
                            ];
                            if let Some(hint) = res.item.hint {
                                spans.push(Span::styled(format!("  ({hint})"), dim));
                            }
                            Line::from(spans)
                        }
                    })
                    .collect()
            };
            (
                "Actions › Search",
                "↑/↓ move · Enter run · Esc clear search",
                lines,
                max_w,
            )
        } else {
            let items = menu_items(group);
            let selected = if items.is_empty() {
                0
            } else {
                state.selected.min(items.len() - 1)
            };
            let mut max_w = 24usize;
            let lines: Vec<Line<'static>> = items
                .iter()
                .enumerate()
                .map(|(idx, it)| {
                    let is_sel = idx == selected;
                    let hint_w = it.hint.map_or(0, |h| h.len() + 3);
                    let arrow_w = if group == ActionMenuGroup::Root { 2 } else { 0 };
                    let row_w = 8 + it.label.len() + hint_w + arrow_w;
                    max_w = max_w.max(row_w);
                    let prefix = if is_sel { "> " } else { "  " };
                    if is_sel {
                        let mut spans = vec![
                            Span::styled(prefix, selected_style),
                            Span::styled(format!("[{}] ", it.key), selected_style),
                            Span::styled(it.label.to_string(), selected_style),
                        ];
                        if let Some(hint) = it.hint {
                            spans.push(Span::styled(format!("  ({hint})"), selected_style));
                        }
                        if group == ActionMenuGroup::Root {
                            spans.push(Span::styled(" ›", selected_style));
                        }
                        Line::from(spans).style(selected_style)
                    } else {
                        let mut spans = vec![
                            Span::raw(prefix),
                            Span::styled("[", dim),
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
                        if group == ActionMenuGroup::Root {
                            spans.push(Span::styled(" ›", dim));
                        }
                        Line::from(spans)
                    }
                })
                .collect();
            let footer = if group == ActionMenuGroup::Root {
                "↑/↓ move · →/Enter select · / search · Esc cancel"
            } else {
                "↑/↓ move · →/Enter run · ←/Bksp back · / search · Esc cancel"
            };
            (menu_title(group), footer, lines, max_w)
        };

    // Border (2) + optional search line (1) + items + footer (1)
    let search_h: u16 = if searching { 1 } else { 0 };
    let desired_h = (all_lines.len() as u16)
        .saturating_add(3)
        .saturating_add(search_h);
    let height = desired_h.min(area.height);
    if height < 3 || area.width < 16 {
        return;
    }

    let search_w = if searching { 12 + state.query.len() } else { 0 };
    let content_w = max_item_w
        .max(search_w)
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

    let constraints = if searching {
        vec![
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
        ]
    } else {
        vec![Constraint::Min(1), Constraint::Length(1)]
    };
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(inner);

    let (list_area, footer_area) = if searching {
        let search_line = Line::from(vec![
            Span::styled(
                " Search: ",
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(state.query.clone()),
            Span::styled("▏", Style::default().fg(theme.accent)),
        ]);
        frame.render_widget(Paragraph::new(search_line), rows[0]);
        (rows[1], rows[2])
    } else {
        (rows[0], rows[1])
    };

    // Keep the selected row visible when the list exceeds available height.
    let visible_h = list_area.height as usize;
    let total = all_lines.len();
    let sel = if total == 0 {
        0
    } else {
        state.selected.min(total - 1)
    };
    let scroll = if total > visible_h && visible_h > 0 {
        sel.saturating_sub(visible_h.saturating_sub(1))
    } else {
        0
    };
    let visible_lines: Vec<Line<'static>> =
        all_lines.into_iter().skip(scroll).take(visible_h).collect();

    frame.render_widget(Paragraph::new(visible_lines), list_area);
    frame.render_widget(
        Paragraph::new(Span::styled(format!(" {footer}"), dim)),
        footer_area,
    );
}
