use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::theme::Theme;

use super::text_field::TextFieldState;

/// Properties for rendering the filter bar.
pub struct FilterBarProps<'a> {
    pub query: &'a str,
    pub field: &'a TextFieldState,
    pub active: bool,
    pub match_count: usize,
    pub total: usize,
    pub theme: &'a Theme,
}

/// Prominent search bar shown at the top of the list panel.
pub fn render_filter_bar(frame: &mut Frame, area: Rect, props: FilterBarProps<'_>) {
    let FilterBarProps {
        query,
        field,
        active,
        match_count,
        total,
        theme,
    } = props;
    if area.width < 4 || area.height == 0 {
        return;
    }

    let inner = Rect {
        x: area.x + 1,
        y: area.y,
        width: area.width.saturating_sub(2),
        height: 1,
    };

    let count_str = format!("  {match_count}/{total}");
    let mut spans = vec![Span::styled(
        "/ ",
        Style::default()
            .fg(if active { theme.accent } else { theme.muted })
            .add_modifier(Modifier::BOLD),
    )];

    if active {
        let max_w = inner.width.saturating_sub(2 + count_str.len() as u16) as usize;
        let line = field.render_line(true, max_w.max(1));
        spans.extend(line.spans);
        let cx = inner.x + 2 + field.cursor_x_offset(max_w.max(1));
        frame.set_cursor_position((cx, inner.y));
    } else if !query.is_empty() {
        spans.push(Span::styled(
            query.to_string(),
            Style::default().fg(theme.accent),
        ));
    } else {
        spans.push(Span::styled(
            "search…",
            Style::default().add_modifier(Modifier::DIM),
        ));
    }

    spans.push(Span::styled(
        count_str,
        Style::default().add_modifier(Modifier::DIM),
    ));

    frame.render_widget(Paragraph::new(Line::from(spans)), inner);
}
