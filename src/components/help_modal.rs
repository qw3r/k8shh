use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState};

use crate::theme::Theme;

use super::titled_box::render_titled_box;

const SECTIONS: &[(&str, &[(&str, &str)])] = &[
    (
        "Navigation & Global",
        &[
            ("Tab", "Switch focus between toolbar and secret list"),
            ("← / →  (h / l)", "Move between toolbar controls"),
            ("↑ / ↓  (j / k)", "Move row selection in secret list"),
            ("PgUp / PgDn / Home / End", "Jump by page or to start/end"),
            ("/", "Search / filter entries by key or value"),
            ("Alt+[ / Alt+]  (< / >)", "Resize NAME / VALUE column split"),
            ("Alt+h / ⌥h", "Cycle masking: smart → reveal → hide all"),
            ("Ctrl+T", "Open theme selector"),
            ("?", "Toggle this help cheatsheet"),
            ("Ctrl+Q / Ctrl+C", "Quit (prompts if unsaved changes)"),
        ],
    ),
    (
        "Editing & Cluster Actions",
        &[
            ("Enter", "Edit value (opens formatted modal for JSON)"),
            (
                "Ctrl+V  (Alt+v / ⌥v)",
                "View value in modal (read-only / formatted)",
            ),
            ("Shift+Enter / F2 / Alt+n", "Edit selected key name inline"),
            ("Alt+a / ⌥a", "Add a new secret entry"),
            ("Alt+d / ⌥d", "View diff of selected key (if changed)"),
            ("Ctrl+D", "Delete selected entry"),
            ("Ctrl+Y", "Copy selected value to clipboard (OSC 52)"),
            ("Alt+s / ⌥s", "Review diff & save changes to cluster"),
            ("Ctrl+U / Ctrl+R", "Undo / redo last change in list"),
            ("Ctrl+O", "Export current secret (JSON / .env)"),
            ("Ctrl+G", "Import secret (JSON / .env)"),
            ("Alt+r / ⌥r", "Reload secret from cluster"),
            ("Ctrl+X", "Reset local edits to cluster snapshot"),
        ],
    ),
    (
        "Backups (<secret>-backup)",
        &[
            ("Alt+b / ⌥b", "Open backup history for the selected key"),
            (
                "Alt+Shift+B / ⌥⇧B",
                "Open all backups for the loaded secret",
            ),
            ("v", "Cycle diff: vs prev backup / vs current / all keys"),
            ("/", "Search backups affecting a key or value"),
            ("Enter", "Inspect full value & diff (JSON highlighted)"),
            ("r", "Stage restore of selected key into working copy"),
            ("R", "Stage restore of entire backup into working copy"),
            ("y", "Copy backup value to clipboard (OSC 52)"),
        ],
    ),
    (
        "Value Modal & Text Input",
        &[
            ("e", "Enter edit mode (from view mode)"),
            ("Alt+f / ⌥f", "Toggle formatted / compact JSON view"),
            ("Enter / s", "Commit value (compacts JSON on save)"),
            ("Ctrl+A / Ctrl+E", "Move cursor to start / end of line"),
            ("Ctrl+U / Ctrl+R", "Undo / redo text edits"),
            ("Ctrl+K", "Delete to end of line"),
            ("Ctrl+W / Alt+Bksp", "Delete word left"),
            ("Alt+← / Alt+→", "Jump by word (single-line)"),
        ],
    ),
    (
        "macOS Option Key Note",
        &[
            ("⌥s/r/b/⇧B/h/a/d/v", "Work with or without Option-as-Meta"),
            (
                "Shift+Enter / F2",
                "Recommended for rename (⌥n is a dead key)",
            ),
        ],
    ),
];

pub fn render_help_modal(frame: &mut Frame, area: Rect, scroll: &mut usize, theme: &Theme) {
    let inner = render_titled_box(
        frame,
        area,
        "Keybindings & Help",
        Some("?"),
        theme.border,
        theme.accent,
        Some(theme.panel),
    );
    if inner.width < 10 || inner.height < 3 {
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(inner);

    let mut lines: Vec<Line<'static>> = Vec::new();
    for (idx, (section, bindings)) in SECTIONS.iter().enumerate() {
        if idx > 0 {
            lines.push(Line::default());
        }
        lines.push(Line::from(Span::styled(
            (*section).to_string(),
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        )));
        for (keys, desc) in *bindings {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  {keys:<24} "),
                    Style::default().fg(theme.warn).add_modifier(Modifier::BOLD),
                ),
                Span::raw((*desc).to_string()),
            ]));
        }
    }

    let total = lines.len();
    let body_h = chunks[0].height as usize;
    let max_scroll = total.saturating_sub(body_h);
    *scroll = (*scroll).min(max_scroll);
    let offset = *scroll;

    let visible: Vec<Line<'static>> = lines.into_iter().skip(offset).take(body_h).collect();
    frame.render_widget(Paragraph::new(visible), chunks[0]);

    if total > body_h {
        let mut sb_state = ScrollbarState::new(total).position(offset);
        frame.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .thumb_style(Style::default().fg(theme.accent))
                .track_style(Style::default().fg(theme.border)),
            chunks[0],
            &mut sb_state,
        );
    }

    frame.render_widget(
        Paragraph::new(Span::styled(
            "↑/↓ scroll · ?/Esc/q close",
            Style::default().add_modifier(Modifier::DIM),
        )),
        chunks[1],
    );
}
