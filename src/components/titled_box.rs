use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};

use crate::util::text::{display_width, truncate_display};

/// Segments of a btop-style top border (`╭─ title · extra ───╮`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopBorderParts {
    /// `╭─ ` (border color)
    pub lead: String,
    /// The title (title color)
    pub title: String,
    /// ` · extra` or empty (dim)
    pub extra: String,
    /// ` ───╮` (border color)
    pub tail: String,
}

/// Pure top-border math. The four returned segments concatenate to exactly
/// `width` terminal cells. Title (then extra) is truncated so at least one fill
/// dash and both corners always fit.
pub fn top_border_parts(title: &str, width: usize, extra: Option<&str>) -> TopBorderParts {
    const LEAD: &str = "╭─ ";
    const LEAD_LEN: usize = 3; // '╭', '─', ' '
    const TRAIL_LEN: usize = 2; // ' ', '╮'

    let mut t = title.to_string();
    let mut ex = match extra {
        Some(e) if !e.is_empty() => format!(" · {e}"),
        _ => String::new(),
    };

    let t_len = display_width(&t);
    let ex_len = display_width(&ex);
    let mut fill =
        width as isize - LEAD_LEN as isize - TRAIL_LEN as isize - t_len as isize - ex_len as isize;

    if fill < 1 && !ex.is_empty() {
        ex.clear();
        fill = width as isize - LEAD_LEN as isize - TRAIL_LEN as isize - t_len as isize;
    }

    if fill < 1 {
        let avail = width as isize - LEAD_LEN as isize - TRAIL_LEN as isize - 1;
        if avail <= 1 {
            t.clear();
        } else {
            t = truncate_display(&t, avail as usize);
        }
        let t_len = display_width(&t);
        let ex_len = display_width(&ex);
        fill = width as isize
            - LEAD_LEN as isize
            - TRAIL_LEN as isize
            - t_len as isize
            - ex_len as isize;
    }

    let fill_count = fill.max(1) as usize;
    let dashes = "─".repeat(fill_count);
    TopBorderParts {
        lead: LEAD.to_string(),
        title: t,
        extra: ex,
        tail: format!(" {dashes}╮"),
    }
}

/// Render a btop-style rounded titled box and return the inner content area
/// (excluding borders and horizontal 1-cell padding).
pub fn render_titled_box(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    extra: Option<&str>,
    border_color: Color,
    title_color: Color,
    bg_color: Option<Color>,
) -> Rect {
    if area.width < 4 || area.height < 2 {
        return area;
    }

    if let Some(bg) = bg_color {
        frame.render_widget(Clear, area);
        let bg_block = Block::default().style(Style::default().bg(bg));
        frame.render_widget(bg_block, area);
    }

    let parts = top_border_parts(title, area.width as usize, extra);
    let mut top_style = Style::default().fg(border_color);
    let mut title_style = Style::default()
        .fg(title_color)
        .add_modifier(Modifier::BOLD);
    let mut extra_style = Style::default().add_modifier(Modifier::DIM);
    if let Some(bg) = bg_color {
        top_style = top_style.bg(bg);
        title_style = title_style.bg(bg);
        extra_style = extra_style.bg(bg);
    }

    let mut spans = vec![
        Span::styled(parts.lead, top_style),
        Span::styled(parts.title, title_style),
    ];
    if !parts.extra.is_empty() {
        spans.push(Span::styled(parts.extra, extra_style));
    }
    spans.push(Span::styled(parts.tail, top_style));

    let top_rect = Rect {
        x: area.x,
        y: area.y,
        width: area.width,
        height: 1,
    };
    frame.render_widget(Paragraph::new(Line::from(spans)), top_rect);

    let body_rect = Rect {
        x: area.x,
        y: area.y + 1,
        width: area.width,
        height: area.height - 1,
    };
    let mut block = Block::default()
        .borders(Borders::LEFT | Borders::RIGHT | Borders::BOTTOM)
        .border_type(BorderType::Rounded)
        .border_style(top_style);
    if let Some(bg) = bg_color {
        block = block.style(Style::default().bg(bg));
    }
    frame.render_widget(block, body_rect);

    Rect {
        x: area.x + 2,
        y: area.y + 1,
        width: area.width.saturating_sub(4),
        height: area.height.saturating_sub(2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts_char_len(p: &TopBorderParts) -> usize {
        p.lead.chars().count()
            + p.title.chars().count()
            + p.extra.chars().count()
            + p.tail.chars().count()
    }

    #[test]
    fn top_border_segments_always_sum_to_exactly_width() {
        for width in [20, 30, 40, 80, 120] {
            for title in ["", "secrets", "prod/db-credentials"] {
                let p = top_border_parts(title, width, None);
                assert_eq!(parts_char_len(&p), width, "width={width} title={title:?}");
                assert!(p.lead.starts_with('╭'));
                assert!(p.tail.ends_with('╮'));
            }
        }
    }

    #[test]
    fn extra_info_fits_within_width() {
        let p = top_border_parts("Value", 50, Some("JSON · EDIT"));
        assert_eq!(parts_char_len(&p), 50);
        assert!(p.extra.contains("JSON"));
    }

    #[test]
    fn over_long_title_is_truncated_to_fit_still_exact_width() {
        let p = top_border_parts("a-very-long-secret-name-that-overflows", 20, None);
        assert_eq!(parts_char_len(&p), 20);
        assert!(p.tail.ends_with('╮'));
        assert!(p.lead.starts_with('╭'));
    }

    #[test]
    fn extra_is_dropped_before_title_when_space_is_tight() {
        let p = top_border_parts("tight-title-here", 22, Some("EXTRA"));
        assert_eq!(parts_char_len(&p), 22);
        assert_eq!(p.extra, "");
    }
}
