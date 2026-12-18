use std::collections::HashMap;

use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState};

use crate::k8s::types::Entry;
use crate::theme::Theme;
use crate::util::mask::MaskMode;

use super::secret_row::{EditingField, RowStatus, render_secret_row};
use super::text_field::TextFieldState;

pub fn row_status(entry: &Entry, original_by_key: &HashMap<&str, &Entry>) -> RowStatus {
    let Some(orig_key) = entry.original_key.as_deref() else {
        return RowStatus::New;
    };
    if entry.key != orig_key {
        return RowStatus::Renamed;
    }
    if !entry.binary
        && let Some(orig) = original_by_key.get(orig_key)
        && orig.value != entry.value
    {
        return RowStatus::Changed;
    }
    RowStatus::Unchanged
}

#[allow(clippy::too_many_arguments)]
pub fn render_secret_list(
    frame: &mut Frame,
    area: Rect,
    entries: &[&Entry],
    original: &[Entry],
    selected_index: usize,
    focused: bool,
    editing_id: Option<&str>,
    editing_field: Option<EditingField>,
    editing_text: Option<&TextFieldState>,
    empty_hint: Option<&str>,
    dim: bool,
    mask_mode: MaskMode,
    name_column_offset: isize,
    theme: &Theme,
) {
    if area.width < 10 || area.height < 3 {
        return;
    }

    let inner = Rect {
        x: area.x + 1,
        y: area.y,
        width: area.width.saturating_sub(2),
        height: area.height,
    };
    let width = inner.width as isize;

    let base_name_width = (width / 2).clamp(8, 60);
    let min_name = 20isize;
    let min_value = 20isize;
    let max_offset = (width - base_name_width - 6 - min_value).max(0);
    let min_offset = -(base_name_width - min_name).max(0);
    let offset = name_column_offset.clamp(min_offset, max_offset);
    let name_width = (base_name_width + offset).max(8) as u16;
    let value_width = (width - name_width as isize - 6).max(6) as u16;

    let original_by_key: HashMap<&str, &Entry> =
        original.iter().map(|e| (e.key.as_str(), e)).collect();

    let body_rows = inner.height.saturating_sub(2).max(1) as usize;
    let max_start = entries.len().saturating_sub(body_rows);
    let start = selected_index.saturating_sub(body_rows / 2).min(max_start);
    let end = (start + body_rows).min(entries.len());

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .split(inner);

    // Header row
    let hdr_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(name_width),
            Constraint::Length(3),
            Constraint::Length(value_width),
        ])
        .split(layout[0]);
    frame.render_widget(
        Paragraph::new(Span::styled("NAME", Style::default().fg(theme.muted))),
        hdr_cols[1],
    );
    frame.render_widget(
        Paragraph::new(Span::styled("VALUE", Style::default().fg(theme.muted))),
        hdr_cols[3],
    );

    // Body rows
    if entries.is_empty() {
        let hint =
            empty_hint.unwrap_or("(no entries — press “a” to add, or choose a secret above)");
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                format!("   {hint}"),
                Style::default().add_modifier(Modifier::DIM),
            ))),
            layout[1],
        );
    } else {
        for (i, entry) in entries[start..end].iter().enumerate() {
            let idx = start + i;
            let row_rect = Rect {
                x: layout[1].x,
                y: layout[1].y + i as u16,
                width: layout[1].width,
                height: 1,
            };
            if row_rect.y >= layout[1].bottom() {
                break;
            }
            let row_edit = match (editing_id, editing_field, editing_text) {
                (Some(eid), Some(ef), Some(tf)) if eid == entry.id => Some((ef, tf)),
                _ => None,
            };
            render_secret_row(
                frame,
                row_rect,
                entry,
                focused && idx == selected_index,
                row_status(entry, &original_by_key),
                name_width,
                value_width,
                row_edit,
                dim,
                mask_mode,
                theme,
            );
        }
        if entries.len() > body_rows {
            let mut sb_state = ScrollbarState::new(entries.len()).position(selected_index);
            frame.render_stateful_widget(
                Scrollbar::new(ScrollbarOrientation::VerticalRight)
                    .thumb_style(Style::default().fg(theme.accent))
                    .track_style(Style::default().fg(theme.border)),
                layout[1],
                &mut sb_state,
            );
        }
    }

    // Footer row
    let mut footer = if entries.is_empty() {
        "0/0".to_string()
    } else {
        format!("{}/{}", selected_index + 1, entries.len())
    };
    if start > 0 {
        footer.push_str("  ↑ more");
    }
    if end < entries.len() {
        footer.push_str("  ↓ more");
    }
    frame.render_widget(
        Paragraph::new(Span::styled(footer, Style::default().fg(theme.muted))),
        layout[2],
    );
}
