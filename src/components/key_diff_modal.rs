use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState};

use crate::k8s::types::Entry;
use crate::theme::Theme;
use crate::util::json::{is_json, pretty};

use super::titled_box::render_titled_box;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffLine {
    Same(String),
    Removed(String),
    Added(String),
}

/// Simple LCS-based line diff between `old_lines` and `new_lines`.
pub fn diff_lines(old_lines: &[String], new_lines: &[String]) -> Vec<DiffLine> {
    let n = old_lines.len();
    let m = new_lines.len();

    // Guard against huge inputs (fall back to removed-then-added).
    if n.saturating_mul(m) > 250_000 {
        let mut out = Vec::with_capacity(n + m);
        for l in old_lines {
            out.push(DiffLine::Removed(l.clone()));
        }
        for l in new_lines {
            out.push(DiffLine::Added(l.clone()));
        }
        return out;
    }

    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            if old_lines[i] == new_lines[j] {
                dp[i][j] = dp[i + 1][j + 1] + 1;
            } else {
                dp[i][j] = dp[i + 1][j].max(dp[i][j + 1]);
            }
        }
    }

    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if old_lines[i] == new_lines[j] {
            out.push(DiffLine::Same(old_lines[i].clone()));
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push(DiffLine::Removed(old_lines[i].clone()));
            i += 1;
        } else {
            out.push(DiffLine::Added(new_lines[j].clone()));
            j += 1;
        }
    }
    while i < n {
        out.push(DiffLine::Removed(old_lines[i].clone()));
        i += 1;
    }
    while j < m {
        out.push(DiffLine::Added(new_lines[j].clone()));
        j += 1;
    }
    out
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

pub fn render_key_diff_modal(
    frame: &mut Frame,
    area: Rect,
    entry: &Entry,
    original: Option<&Entry>,
    scroll: &mut usize,
    theme: &Theme,
) {
    let key_display = if entry.key.trim().is_empty() {
        "(unnamed)"
    } else {
        entry.key.as_str()
    };
    let title = format!("Diff · {key_display}");
    let badge = match original {
        None => "added",
        Some(orig) if orig.key != entry.key && orig.value != entry.value => "renamed & changed",
        Some(orig) if orig.key != entry.key => "renamed",
        Some(_) => "changed",
    };

    let inner = render_titled_box(
        frame,
        area,
        &title,
        Some(badge),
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

    let dim = Style::default().add_modifier(Modifier::DIM);
    let mut lines: Vec<Line<'static>> = Vec::new();

    if let Some(orig) = original
        && orig.key != entry.key
    {
        lines.push(Line::from(vec![
            Span::styled("Key: ", dim),
            Span::styled(orig.key.clone(), Style::default().fg(theme.error)),
            Span::styled(" → ", dim),
            Span::styled(entry.key.clone(), Style::default().fg(theme.success)),
        ]));
        lines.push(Line::default());
    }

    let old_lines = original
        .map(|o| format_for_diff(&o.value))
        .unwrap_or_default();
    let new_lines = format_for_diff(&entry.value);

    if old_lines == new_lines {
        lines.push(Line::from(Span::styled("Value unchanged.", dim)));
    } else {
        for dl in diff_lines(&old_lines, &new_lines) {
            match dl {
                DiffLine::Same(l) => {
                    lines.push(Line::from(Span::styled(format!("  {l}"), dim)));
                }
                DiffLine::Removed(l) => {
                    lines.push(Line::from(Span::styled(
                        format!("- {l}"),
                        Style::default().fg(theme.error),
                    )));
                }
                DiffLine::Added(l) => {
                    lines.push(Line::from(Span::styled(
                        format!("+ {l}"),
                        Style::default().fg(theme.success),
                    )));
                }
            }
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
            "↑/↓ scroll · d/Esc close",
            Style::default().add_modifier(Modifier::DIM),
        )),
        chunks[1],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_lines_computes_lcs_for_json() {
        let old = format_for_diff(r#"{"a":1,"b":2,"c":3}"#);
        let new = format_for_diff(r#"{"a":1,"b":20,"c":3}"#);
        let d = diff_lines(&old, &new);
        assert!(d.contains(&DiffLine::Removed("  \"b\": 2,".to_string())));
        assert!(d.contains(&DiffLine::Added("  \"b\": 20,".to_string())));
        assert!(d.contains(&DiffLine::Same("  \"a\": 1,".to_string())));
    }
}
