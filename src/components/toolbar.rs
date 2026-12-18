use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::state::store::{AppState, FocusZone, TOOLBAR_CONTROLS, ToolbarControl};
use crate::theme::Theme;
use crate::util::mask::MaskMode;
use crate::util::text::truncate_display;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn truncate(s: &str, max_cells: usize) -> String {
    truncate_display(s, max_cells)
}

fn push_chip(
    spans: &mut Vec<Span<'static>>,
    label: &str,
    value: &str,
    active: bool,
    theme: &Theme,
) {
    if active {
        spans.push(Span::styled(
            format!(" {label} {value} "),
            Style::default()
                .fg(theme.on)
                .bg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ));
    } else {
        spans.push(Span::styled(
            format!("{label} "),
            Style::default().fg(theme.muted),
        ));
        spans.push(Span::styled(
            value.to_string(),
            Style::default().add_modifier(Modifier::BOLD),
        ));
    }
}

fn push_button(
    spans: &mut Vec<Span<'static>>,
    label: &str,
    active: bool,
    color: Option<Color>,
    disabled: bool,
    compact: bool,
    theme: &Theme,
) {
    spans.push(Span::raw(if compact { " " } else { "  " }));
    if active {
        spans.push(Span::styled(
            format!(" {label} "),
            Style::default()
                .fg(theme.on)
                .bg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ));
    } else {
        let mut style = Style::default();
        if let Some(c) = color {
            style = style.fg(c);
        }
        if disabled {
            style = style.add_modifier(Modifier::DIM);
        }
        spans.push(Span::styled(label.to_string(), style));
    }
}

/// Top bar: centered branding row + breadcrumb/action row.
pub fn render_toolbar(
    frame: &mut Frame,
    area: Rect,
    state: &AppState,
    dirty: bool,
    mock: bool,
    theme: &Theme,
) {
    if area.height < 2 || area.width < 4 {
        return;
    }
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1)])
        .split(area);

    // Row 0: centered branding + optional MOCK / MASKED badges
    let mut title_spans = vec![
        Span::styled(
            "k8shh ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(VERSION, Style::default().fg(theme.muted)),
    ];
    if mock {
        title_spans.push(Span::raw("  "));
        title_spans.push(Span::styled(
            " MOCK ",
            Style::default()
                .fg(theme.on)
                .bg(theme.warn)
                .add_modifier(Modifier::BOLD),
        ));
    }
    let (mask_label, mask_bg) = match state.mask_mode {
        MaskMode::Smart => (" HIDE: smart ", theme.muted),
        MaskMode::Reveal => (" REVEALED ", theme.error),
        MaskMode::HideAll => (" HIDE: all ", theme.accent),
    };
    title_spans.push(Span::raw("  "));
    title_spans.push(Span::styled(
        mask_label,
        Style::default()
            .fg(theme.on)
            .bg(mask_bg)
            .add_modifier(Modifier::BOLD),
    ));
    frame.render_widget(
        Paragraph::new(Line::from(title_spans)).alignment(Alignment::Center),
        rows[0],
    );

    // Row 1: left chips + right action buttons, with 1-cell horizontal padding
    let inner = Rect {
        x: rows[1].x + 1,
        y: rows[1].y,
        width: rows[1].width.saturating_sub(2),
        height: 1,
    };

    let in_toolbar = state.focus_zone == FocusZone::Toolbar;
    let is_active = |ctrl: ToolbarControl| -> bool {
        in_toolbar && TOOLBAR_CONTROLS.get(state.toolbar_index) == Some(&ctrl)
    };

    let compact = inner.width < 96;
    let (ctx_max, ns_max, sec_max) = if inner.width < 84 {
        (10, 9, 10)
    } else if compact {
        (14, 12, 14)
    } else {
        (20, 16, 20)
    };
    let ctx_val = truncate(state.current_context.as_deref().unwrap_or("—"), ctx_max);
    let ns_val = truncate(state.current_namespace.as_deref().unwrap_or("—"), ns_max);
    let sec_val = truncate(state.current_secret.as_deref().unwrap_or("—"), sec_max);

    let mut left_spans = Vec::new();
    push_chip(
        &mut left_spans,
        "ctx",
        &ctx_val,
        is_active(ToolbarControl::Context),
        theme,
    );
    left_spans.push(Span::styled(" · ", Style::default().fg(theme.muted)));
    push_chip(
        &mut left_spans,
        "ns",
        &ns_val,
        is_active(ToolbarControl::Namespace),
        theme,
    );
    left_spans.push(Span::styled(" · ", Style::default().fg(theme.muted)));
    push_chip(
        &mut left_spans,
        "secret",
        &sec_val,
        is_active(ToolbarControl::Secret),
        theme,
    );

    let mut right_spans = Vec::new();
    push_button(
        &mut right_spans,
        "reload",
        is_active(ToolbarControl::Reload),
        None,
        false,
        compact,
        theme,
    );
    push_button(
        &mut right_spans,
        "reset",
        is_active(ToolbarControl::Reset),
        None,
        false,
        compact,
        theme,
    );
    push_button(
        &mut right_spans,
        if dirty { "save*" } else { "save" },
        is_active(ToolbarControl::Save),
        if dirty { Some(theme.warn) } else { None },
        !dirty,
        compact,
        theme,
    );
    push_button(
        &mut right_spans,
        "restart",
        is_active(ToolbarControl::Restart),
        None,
        state.current_secret.is_none(),
        compact,
        theme,
    );
    push_button(
        &mut right_spans,
        "backups",
        is_active(ToolbarControl::Backups),
        None,
        state.current_secret.is_none(),
        compact,
        theme,
    );

    let right_line = Line::from(right_spans);
    let right_w = right_line.width() as u16;
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Min(0),
            Constraint::Length(right_w.min(inner.width)),
        ])
        .split(inner);

    frame.render_widget(Paragraph::new(Line::from(left_spans)), cols[0]);
    frame.render_widget(Paragraph::new(right_line), cols[1]);
}
