use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::theme::Theme;

use super::text_field::TextFieldState;

/// Prominent search bar shown at the top of the list panel.
pub fn render_filter_bar(
    frame: &mut Frame,
    area: Rect,
    query: &str,
    field: &TextFieldState,
    active: bool,
    match_count: usize,
    total: usize,
    theme: &Theme,
) {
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
        let max_w = inner
            .width
            .saturating_sub(2 + count_str.len() as u16) as usize;
        let line = field.render_line(true, max_w.max(1));
        spans.extend(line.spans);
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
