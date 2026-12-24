use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
};

use crate::k8s::backups::{
    KeyBackupPoint, KeyChangeKind, compute_backup_diff, filter_snapshots_for_key,
};
use crate::k8s::types::{BackupScope, BackupSnapshot, Entry, EntryChange};
use crate::theme::Theme;
use crate::util::json::{is_json, pretty};
use crate::util::json_highlight::highlight_json_line;
use crate::util::text::{sanitize_single_line, truncate_display};

use super::filter_bar::{FilterBarProps, render_filter_bar};
use super::text_field::{TextFieldAction, TextFieldState};
use super::titled_box::render_titled_box;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupPane {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightViewMode {
    /// Diff between the immediately older backup and this backup.
    DiffPrev,
    /// Diff between the current working copy and this backup.
    DiffCurrent,
    /// All keys in this backup snapshot.
    All,
}

pub type RestoredKeyVal = (String, bool, Option<Vec<u8>>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupModalAction {
    None,
    Close,
    RestoreKey {
        key: String,
        value: Option<RestoredKeyVal>,
    },
    RestoreSnapshot {
        snapshot_index: usize,
    },
    Copy(String),
}

pub struct BackupModalState {
    pub secret_name: String,
    pub snapshots: Vec<BackupSnapshot>,
    pub scope: BackupScope,
    pub key_points: Vec<KeyBackupPoint>,
    pub pane: BackupPane,
    pub right_mode: RightViewMode,
    pub left_index: usize,
    pub right_index: usize,
    pub detail_scroll: usize,
    pub inspecting_detail: bool,
    pub filter: String,
    pub filtering: bool,
    filter_field: TextFieldState,
}

fn change_matches_query(change: &EntryChange, baseline: &[Entry], q: &str) -> bool {
    match change {
        EntryChange::Added { key, new_value, .. } => {
            key.to_lowercase().contains(q) || new_value.to_lowercase().contains(q)
        }
        EntryChange::Changed {
            key,
            old_value,
            new_value,
        } => {
            key.to_lowercase().contains(q)
                || old_value.to_lowercase().contains(q)
                || new_value.to_lowercase().contains(q)
        }
        EntryChange::Removed { key } => {
            key.to_lowercase().contains(q)
                || baseline
                    .iter()
                    .find(|e| e.key == *key)
                    .is_some_and(|e| e.value.to_lowercase().contains(q))
        }
        EntryChange::Renamed {
            old_key,
            key,
            old_value,
            new_value,
            ..
        } => {
            old_key.to_lowercase().contains(q)
                || key.to_lowercase().contains(q)
                || old_value.to_lowercase().contains(q)
                || new_value.to_lowercase().contains(q)
        }
    }
}

fn entry_matches_query(entry: &Entry, q: &str) -> bool {
    entry.key.to_lowercase().contains(q) || entry.value.to_lowercase().contains(q)
}

pub(crate) fn is_alt_shift_b(key: KeyEvent) -> bool {
    let alt =
        key.modifiers.contains(KeyModifiers::ALT) && !key.modifiers.contains(KeyModifiers::CONTROL);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    (alt && key.code == KeyCode::Char('B'))
        || (alt && shift && key.code == KeyCode::Char('b'))
        || key.code == KeyCode::Char('ı')
}

impl BackupModalState {
    pub fn new(
        secret_name: impl Into<String>,
        snapshots: Vec<BackupSnapshot>,
        scope: BackupScope,
    ) -> Self {
        let key_points = match &scope {
            BackupScope::Key(k) => filter_snapshots_for_key(&snapshots, k),
            BackupScope::Overall => Vec::new(),
        };
        Self {
            secret_name: secret_name.into(),
            snapshots,
            scope,
            key_points,
            pane: BackupPane::Left,
            right_mode: RightViewMode::DiffPrev,
            left_index: 0,
            right_index: 0,
            detail_scroll: 0,
            inspecting_detail: false,
            filter: String::new(),
            filtering: false,
            filter_field: TextFieldState::new(""),
        }
    }

    pub fn switch_to_overall(&mut self) {
        if let BackupScope::Key(_) = self.scope {
            let target_snap = self
                .selected_key_point()
                .map(|p| p.snapshot_index)
                .unwrap_or(0);
            self.scope = BackupScope::Overall;
            self.key_points.clear();
            self.filter.clear();
            self.filtering = false;
            self.filter_field = TextFieldState::new("");
            self.left_index = target_snap.min(self.snapshots.len().saturating_sub(1));
            self.right_index = 0;
            self.detail_scroll = 0;
            self.inspecting_detail = false;
            self.pane = BackupPane::Left;
        }
    }

    fn filter_query(&self) -> Option<String> {
        let q = self.filter.trim().to_lowercase();
        if q.is_empty() { None } else { Some(q) }
    }

    pub fn previous_snapshot(&self, index: usize) -> Option<&BackupSnapshot> {
        self.snapshots.get(index + 1)
    }

    fn baseline_for_snapshot<'a>(
        &'a self,
        snap_index: usize,
        current_entries: &'a [Entry],
    ) -> &'a [Entry] {
        match self.right_mode {
            RightViewMode::DiffPrev => self
                .previous_snapshot(snap_index)
                .map(|p| p.entries.as_slice())
                .unwrap_or(&[]),
            RightViewMode::DiffCurrent | RightViewMode::All => current_entries,
        }
    }

    fn filtered_diff_for_snapshot(
        &self,
        snap_index: usize,
        current_entries: &[Entry],
    ) -> Vec<EntryChange> {
        let Some(snap) = self.snapshots.get(snap_index) else {
            return Vec::new();
        };
        let baseline = self.baseline_for_snapshot(snap_index, current_entries);
        let diff = compute_backup_diff(baseline, &snap.entries);
        match self.filter_query() {
            None => diff,
            Some(q) => diff
                .into_iter()
                .filter(|c| change_matches_query(c, baseline, &q))
                .collect(),
        }
    }

    fn filtered_entries_for_snapshot(&self, snap_index: usize) -> Vec<&Entry> {
        let Some(snap) = self.snapshots.get(snap_index) else {
            return Vec::new();
        };
        match self.filter_query() {
            None => snap.entries.iter().collect(),
            Some(q) => snap
                .entries
                .iter()
                .filter(|e| entry_matches_query(e, &q))
                .collect(),
        }
    }

    pub fn visible_snapshot_indices(&self, current_entries: &[Entry]) -> Vec<usize> {
        let Some(_) = self.filter_query() else {
            return (0..self.snapshots.len()).collect();
        };
        (0..self.snapshots.len())
            .filter(|&idx| match self.right_mode {
                RightViewMode::DiffPrev | RightViewMode::DiffCurrent => !self
                    .filtered_diff_for_snapshot(idx, current_entries)
                    .is_empty(),
                RightViewMode::All => !self.filtered_entries_for_snapshot(idx).is_empty(),
            })
            .collect()
    }

    pub fn visible_key_point_indices(&self) -> Vec<usize> {
        let Some(q) = self.filter_query() else {
            return (0..self.key_points.len()).collect();
        };
        (0..self.key_points.len())
            .filter(|&idx| {
                let pt = &self.key_points[idx];
                if pt.backup_time.to_lowercase().contains(&q) {
                    return true;
                }
                if pt
                    .value
                    .as_deref()
                    .is_some_and(|v| v.to_lowercase().contains(&q))
                {
                    return true;
                }
                // For removed points, also match against the deleted previous value.
                if pt.kind == KeyChangeKind::Removed
                    && let Some(prev) = self.key_points.get(idx + 1)
                    && prev
                        .value
                        .as_deref()
                        .is_some_and(|v| v.to_lowercase().contains(&q))
                {
                    return true;
                }
                false
            })
            .collect()
    }

    pub fn selected_key_point_index(&self) -> Option<usize> {
        let visible = self.visible_key_point_indices();
        if visible.is_empty() {
            None
        } else {
            visible.get(self.left_index.min(visible.len() - 1)).copied()
        }
    }

    pub fn selected_key_point(&self) -> Option<&KeyBackupPoint> {
        self.selected_key_point_index()
            .and_then(|i| self.key_points.get(i))
    }

    pub fn selected_snapshot_index(&self, current_entries: &[Entry]) -> Option<usize> {
        let visible = self.visible_snapshot_indices(current_entries);
        if visible.is_empty() {
            None
        } else {
            visible.get(self.left_index.min(visible.len() - 1)).copied()
        }
    }

    pub fn selected_snapshot(&self, current_entries: &[Entry]) -> Option<&BackupSnapshot> {
        self.selected_snapshot_index(current_entries)
            .and_then(|i| self.snapshots.get(i))
    }

    fn current_diff_changes(&self, current_entries: &[Entry]) -> Vec<EntryChange> {
        let Some(snap_idx) = self.selected_snapshot_index(current_entries) else {
            return Vec::new();
        };
        match self.right_mode {
            RightViewMode::DiffPrev | RightViewMode::DiffCurrent => {
                self.filtered_diff_for_snapshot(snap_idx, current_entries)
            }
            RightViewMode::All => Vec::new(),
        }
    }

    fn right_item_count(&self, current_entries: &[Entry]) -> usize {
        let Some(snap_idx) = self.selected_snapshot_index(current_entries) else {
            return 0;
        };
        match self.right_mode {
            RightViewMode::DiffPrev | RightViewMode::DiffCurrent => self
                .filtered_diff_for_snapshot(snap_idx, current_entries)
                .len(),
            RightViewMode::All => self.filtered_entries_for_snapshot(snap_idx).len(),
        }
    }

    fn selected_overall_restore_key(
        &self,
        current_entries: &[Entry],
    ) -> Option<(String, Option<RestoredKeyVal>)> {
        let snap_idx = self.selected_snapshot_index(current_entries)?;
        let snap = self.snapshots.get(snap_idx)?;
        match self.right_mode {
            RightViewMode::DiffPrev | RightViewMode::DiffCurrent => {
                let diff = self.filtered_diff_for_snapshot(snap_idx, current_entries);
                let change = diff.get(self.right_index)?;
                match change {
                    EntryChange::Added {
                        key,
                        new_value,
                        binary,
                    } => {
                        let raw = snap
                            .entries
                            .iter()
                            .find(|e| e.key == *key)
                            .and_then(|e| e.raw_bytes.clone());
                        Some((key.clone(), Some((new_value.clone(), *binary, raw))))
                    }
                    EntryChange::Changed { key, new_value, .. } => {
                        let snap_entry = snap.entries.iter().find(|e| e.key == *key);
                        let (bin, raw) = snap_entry
                            .map(|e| (e.binary, e.raw_bytes.clone()))
                            .unwrap_or((false, None));
                        Some((key.clone(), Some((new_value.clone(), bin, raw))))
                    }
                    EntryChange::Removed { key } => Some((key.clone(), None)),
                    EntryChange::Renamed { key, new_value, .. } => {
                        let snap_entry = snap.entries.iter().find(|e| e.key == *key);
                        let (bin, raw) = snap_entry
                            .map(|e| (e.binary, e.raw_bytes.clone()))
                            .unwrap_or((false, None));
                        Some((key.clone(), Some((new_value.clone(), bin, raw))))
                    }
                }
            }
            RightViewMode::All => {
                let entries = self.filtered_entries_for_snapshot(snap_idx);
                let entry = entries.get(self.right_index)?;
                Some((
                    entry.key.clone(),
                    Some((entry.value.clone(), entry.binary, entry.raw_bytes.clone())),
                ))
            }
        }
    }

    pub fn paste(&mut self, text: &str) {
        if self.filtering
            && let TextFieldAction::Changed(v) = self.filter_field.insert_str(text)
        {
            self.filter = v;
            self.left_index = 0;
            self.right_index = 0;
            self.detail_scroll = 0;
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent, current_entries: &[Entry]) -> BackupModalAction {
        if self.filtering {
            match self.filter_field.handle_key(key) {
                TextFieldAction::Changed(v) => {
                    self.filter = v;
                    self.left_index = 0;
                    self.right_index = 0;
                    self.detail_scroll = 0;
                }
                TextFieldAction::Submit(_) => {
                    self.filtering = false;
                }
                TextFieldAction::Cancel => {
                    self.filtering = false;
                    self.filter.clear();
                    self.filter_field = TextFieldState::new("");
                    self.left_index = 0;
                    self.right_index = 0;
                    self.detail_scroll = 0;
                }
                TextFieldAction::None => {}
            }
            return BackupModalAction::None;
        }

        if self.inspecting_detail {
            return self.handle_detail_key(key, current_entries);
        }

        if key.code == KeyCode::Char('/') {
            self.filtering = true;
            self.filter_field = TextFieldState::new(self.filter.clone());
            return BackupModalAction::None;
        }
        if key.code == KeyCode::Esc && !self.filter.is_empty() {
            self.filter.clear();
            self.filter_field = TextFieldState::new("");
            self.left_index = 0;
            self.right_index = 0;
            self.detail_scroll = 0;
            return BackupModalAction::None;
        }

        match &self.scope {
            BackupScope::Key(_) => self.handle_key_scope_key(key),
            BackupScope::Overall => self.handle_overall_key(key, current_entries),
        }
    }

    fn handle_detail_key(&mut self, key: KeyEvent, current_entries: &[Entry]) -> BackupModalAction {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Enter => {
                self.inspecting_detail = false;
                self.detail_scroll = 0;
                BackupModalAction::None
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.detail_scroll = self.detail_scroll.saturating_sub(1);
                BackupModalAction::None
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.detail_scroll = self.detail_scroll.saturating_add(1);
                BackupModalAction::None
            }
            KeyCode::PageUp => {
                self.detail_scroll = self.detail_scroll.saturating_sub(10);
                BackupModalAction::None
            }
            KeyCode::PageDown => {
                self.detail_scroll = self.detail_scroll.saturating_add(10);
                BackupModalAction::None
            }
            KeyCode::Home => {
                self.detail_scroll = 0;
                BackupModalAction::None
            }
            KeyCode::Char('r') => {
                if let Some((k, val)) = self.selected_overall_restore_key(current_entries) {
                    BackupModalAction::RestoreKey { key: k, value: val }
                } else {
                    BackupModalAction::None
                }
            }
            KeyCode::Char('y') => {
                if let Some((_, Some((val, false, _)))) =
                    self.selected_overall_restore_key(current_entries)
                {
                    BackupModalAction::Copy(val)
                } else {
                    BackupModalAction::None
                }
            }
            _ => BackupModalAction::None,
        }
    }

    fn handle_key_scope_key(&mut self, key: KeyEvent) -> BackupModalAction {
        let key_name = match &self.scope {
            BackupScope::Key(k) => k.clone(),
            BackupScope::Overall => return BackupModalAction::None,
        };

        if is_alt_shift_b(key) {
            self.switch_to_overall();
            return BackupModalAction::None;
        }

        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => return BackupModalAction::Close,
            KeyCode::Tab => {
                self.pane = match self.pane {
                    BackupPane::Left => BackupPane::Right,
                    BackupPane::Right => BackupPane::Left,
                };
                return BackupModalAction::None;
            }
            KeyCode::Left | KeyCode::Char('h') => {
                self.pane = BackupPane::Left;
                return BackupModalAction::None;
            }
            KeyCode::Right | KeyCode::Char('l') => {
                self.pane = BackupPane::Right;
                return BackupModalAction::None;
            }
            KeyCode::Char('r') => {
                if let Some(pt) = self.selected_key_point() {
                    return BackupModalAction::RestoreKey {
                        key: key_name,
                        value: pt
                            .value
                            .clone()
                            .map(|v| (v, pt.binary, pt.raw_bytes.clone())),
                    };
                }
                return BackupModalAction::None;
            }
            KeyCode::Char('y') => {
                if let Some(pt) = self.selected_key_point()
                    && !pt.binary
                    && let Some(val) = &pt.value
                {
                    return BackupModalAction::Copy(val.clone());
                }
                return BackupModalAction::None;
            }
            _ => {}
        }

        match self.pane {
            BackupPane::Left => {
                let len = self.visible_key_point_indices().len();
                match key.code {
                    KeyCode::Up | KeyCode::Char('k') if len > 0 => {
                        self.left_index = self.left_index.saturating_sub(1);
                        self.detail_scroll = 0;
                    }
                    KeyCode::Down | KeyCode::Char('j') if len > 0 => {
                        self.left_index = (self.left_index + 1).min(len - 1);
                        self.detail_scroll = 0;
                    }
                    KeyCode::PageUp if len > 0 => {
                        self.left_index = self.left_index.saturating_sub(10);
                        self.detail_scroll = 0;
                    }
                    KeyCode::PageDown if len > 0 => {
                        self.left_index = (self.left_index + 10).min(len - 1);
                        self.detail_scroll = 0;
                    }
                    KeyCode::Home => {
                        self.left_index = 0;
                        self.detail_scroll = 0;
                    }
                    KeyCode::End if len > 0 => {
                        self.left_index = len - 1;
                        self.detail_scroll = 0;
                    }
                    KeyCode::Enter => {
                        if let Some(pt) = self.selected_key_point() {
                            return BackupModalAction::RestoreKey {
                                key: key_name,
                                value: pt
                                    .value
                                    .clone()
                                    .map(|v| (v, pt.binary, pt.raw_bytes.clone())),
                            };
                        }
                    }
                    _ => {}
                }
            }
            BackupPane::Right => match key.code {
                KeyCode::Up | KeyCode::Char('k') => {
                    self.detail_scroll = self.detail_scroll.saturating_sub(1);
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.detail_scroll = self.detail_scroll.saturating_add(1);
                }
                KeyCode::PageUp => {
                    self.detail_scroll = self.detail_scroll.saturating_sub(10);
                }
                KeyCode::PageDown => {
                    self.detail_scroll = self.detail_scroll.saturating_add(10);
                }
                KeyCode::Home => {
                    self.detail_scroll = 0;
                }
                _ => {}
            },
        }
        BackupModalAction::None
    }

    fn handle_overall_key(
        &mut self,
        key: KeyEvent,
        current_entries: &[Entry],
    ) -> BackupModalAction {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => return BackupModalAction::Close,
            KeyCode::Tab => {
                self.pane = match self.pane {
                    BackupPane::Left => BackupPane::Right,
                    BackupPane::Right => BackupPane::Left,
                };
                return BackupModalAction::None;
            }
            KeyCode::Left | KeyCode::Char('h') => {
                self.pane = BackupPane::Left;
                return BackupModalAction::None;
            }
            KeyCode::Right | KeyCode::Char('l') => {
                self.pane = BackupPane::Right;
                return BackupModalAction::None;
            }
            KeyCode::Char('v') => {
                self.right_mode = match self.right_mode {
                    RightViewMode::DiffPrev => RightViewMode::DiffCurrent,
                    RightViewMode::DiffCurrent => RightViewMode::All,
                    RightViewMode::All => RightViewMode::DiffPrev,
                };
                self.left_index = 0;
                self.right_index = 0;
                return BackupModalAction::None;
            }
            KeyCode::Char('R') => {
                if let Some(snapshot_index) = self.selected_snapshot_index(current_entries) {
                    return BackupModalAction::RestoreSnapshot { snapshot_index };
                }
                return BackupModalAction::None;
            }
            _ => {}
        }

        match self.pane {
            BackupPane::Left => {
                let len = self.visible_snapshot_indices(current_entries).len();
                match key.code {
                    KeyCode::Up | KeyCode::Char('k') if len > 0 => {
                        self.left_index = self.left_index.saturating_sub(1);
                        self.right_index = 0;
                    }
                    KeyCode::Down | KeyCode::Char('j') if len > 0 => {
                        self.left_index = (self.left_index + 1).min(len - 1);
                        self.right_index = 0;
                    }
                    KeyCode::PageUp if len > 0 => {
                        self.left_index = self.left_index.saturating_sub(10);
                        self.right_index = 0;
                    }
                    KeyCode::PageDown if len > 0 => {
                        self.left_index = (self.left_index + 10).min(len - 1);
                        self.right_index = 0;
                    }
                    KeyCode::Home => {
                        self.left_index = 0;
                        self.right_index = 0;
                    }
                    KeyCode::End if len > 0 => {
                        self.left_index = len - 1;
                        self.right_index = 0;
                    }
                    KeyCode::Enter => {
                        self.pane = BackupPane::Right;
                    }
                    _ => {}
                }
            }
            BackupPane::Right => {
                let len = self.right_item_count(current_entries);
                match key.code {
                    KeyCode::Up | KeyCode::Char('k') if len > 0 => {
                        self.right_index = self.right_index.saturating_sub(1);
                    }
                    KeyCode::Down | KeyCode::Char('j') if len > 0 => {
                        self.right_index = (self.right_index + 1).min(len - 1);
                    }
                    KeyCode::PageUp if len > 0 => {
                        self.right_index = self.right_index.saturating_sub(10);
                    }
                    KeyCode::PageDown if len > 0 => {
                        self.right_index = (self.right_index + 10).min(len - 1);
                    }
                    KeyCode::Home => {
                        self.right_index = 0;
                    }
                    KeyCode::End if len > 0 => {
                        self.right_index = len - 1;
                    }
                    KeyCode::Enter if len > 0 => {
                        self.inspecting_detail = true;
                        self.detail_scroll = 0;
                    }
                    KeyCode::Char('r') => {
                        if let Some((k, val)) = self.selected_overall_restore_key(current_entries) {
                            return BackupModalAction::RestoreKey { key: k, value: val };
                        }
                    }
                    KeyCode::Char('y') => {
                        if let Some((_, Some((val, false, _)))) =
                            self.selected_overall_restore_key(current_entries)
                        {
                            return BackupModalAction::Copy(val);
                        }
                    }
                    _ => {}
                }
            }
        }
        BackupModalAction::None
    }
}

fn shorten(s: &str, max_cells: usize) -> String {
    truncate_display(&sanitize_single_line(s), max_cells.max(4))
}

fn format_value_lines(val: &str, theme: &Theme) -> Vec<Line<'static>> {
    if is_json(val) {
        pretty(val)
            .lines()
            .map(|l| highlight_json_line(l, theme))
            .collect()
    } else {
        val.lines()
            .map(|l| Line::from(sanitize_single_line(l)))
            .collect()
    }
}

fn diff_summary_badge(current: &[Entry], snap: &BackupSnapshot) -> (String, bool) {
    let changes = compute_backup_diff(current, &snap.entries);
    if changes.is_empty() {
        return ("same".to_string(), false);
    }
    let mut added = 0usize;
    let mut changed = 0usize;
    let mut removed = 0usize;
    for c in &changes {
        match c {
            EntryChange::Added { .. } => added += 1,
            EntryChange::Changed { .. } | EntryChange::Renamed { .. } => changed += 1,
            EntryChange::Removed { .. } => removed += 1,
        }
    }
    let mut parts = Vec::new();
    if added > 0 {
        parts.push(format!("+{added}"));
    }
    if changed > 0 {
        parts.push(format!("~{changed}"));
    }
    if removed > 0 {
        parts.push(format!("-{removed}"));
    }
    (parts.join(" "), true)
}

pub fn render_backup_modal(
    frame: &mut Frame,
    area: Rect,
    modal: &mut BackupModalState,
    current_entries: &[Entry],
    theme: &Theme,
) {
    let (title, extra) = match &modal.scope {
        BackupScope::Key(k) => (
            format!("Backups: {}/{k}", modal.secret_name),
            format!(
                "{} change{} ({} total)",
                modal.key_points.len(),
                if modal.key_points.len() == 1 { "" } else { "s" },
                modal.snapshots.len()
            ),
        ),
        BackupScope::Overall => (
            format!("Backups: {}-backup", modal.secret_name),
            format!(
                "{} snapshot{}",
                modal.snapshots.len(),
                if modal.snapshots.len() == 1 { "" } else { "s" }
            ),
        ),
    };

    let inner = render_titled_box(
        frame,
        area,
        &title,
        Some(&extra),
        theme.border,
        theme.accent,
        Some(theme.panel),
    );
    if inner.width < 12 || inner.height < 4 {
        return;
    }

    let show_filter = modal.filtering || !modal.filter.is_empty();
    let (filter_area, body, footer) = if show_filter && inner.height > 4 {
        let vert = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1),
                Constraint::Min(2),
                Constraint::Length(1),
            ])
            .split(inner);
        (Some(vert[0]), vert[1], vert[2])
    } else {
        let vert = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(2), Constraint::Length(1)])
            .split(inner);
        (None, vert[0], vert[1])
    };

    if let Some(f_area) = filter_area {
        let (match_count, total) = match modal.scope {
            BackupScope::Key(_) => (
                modal.visible_key_point_indices().len(),
                modal.key_points.len(),
            ),
            BackupScope::Overall => (
                modal.visible_snapshot_indices(current_entries).len(),
                modal.snapshots.len(),
            ),
        };
        render_filter_bar(
            frame,
            f_area,
            FilterBarProps {
                query: &modal.filter,
                field: &modal.filter_field,
                active: modal.filtering,
                match_count,
                total,
                theme,
            },
        );
    }

    if modal.inspecting_detail {
        render_overall_detail(frame, body, modal, current_entries, theme);
        let help = "↑/↓ scroll · r restore key · Enter/Esc back";
        frame.render_widget(
            Paragraph::new(Span::styled(
                help,
                Style::default().add_modifier(Modifier::DIM),
            )),
            footer,
        );
        return;
    }

    let left_pct = match modal.scope {
        BackupScope::Key(_) => 34,
        BackupScope::Overall => 32,
    };
    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(left_pct),
            Constraint::Percentage(100 - left_pct),
        ])
        .split(body);

    match modal.scope.clone() {
        BackupScope::Key(key_name) => {
            render_key_left_pane(frame, panes[0], modal, &key_name, current_entries, theme);
            render_key_right_pane(frame, panes[1], modal, &key_name, current_entries, theme);
            let help = if modal.filtering {
                "Type to filter · Enter apply · Esc clear"
            } else {
                "Tab pane · ↑/↓ move · / search · r/Enter restore key · Alt+Shift+B all backups · Esc close"
            };
            frame.render_widget(
                Paragraph::new(Span::styled(
                    help,
                    Style::default().add_modifier(Modifier::DIM),
                )),
                footer,
            );
        }
        BackupScope::Overall => {
            render_overall_left_pane(frame, panes[0], modal, current_entries, theme);
            render_overall_right_pane(frame, panes[1], modal, current_entries, theme);
            let mode_hint = match modal.right_mode {
                RightViewMode::DiffPrev => "v vs current",
                RightViewMode::DiffCurrent => "v all keys",
                RightViewMode::All => "v vs prev",
            };
            let help = if modal.filtering {
                "Type to filter affected backups · Enter apply · Esc clear".to_string()
            } else {
                format!(
                    "Tab pane · ↑/↓ move · / search · {mode_hint} · Enter inspect · r restore key · R restore all · Esc close"
                )
            };
            frame.render_widget(
                Paragraph::new(Span::styled(
                    help,
                    Style::default().add_modifier(Modifier::DIM),
                )),
                footer,
            );
        }
    }
}

fn render_scrollbar(frame: &mut Frame, area: Rect, total: usize, position: usize, theme: &Theme) {
    if total > area.height as usize && area.height > 0 {
        let mut sb_state = ScrollbarState::new(total).position(position);
        frame.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .thumb_style(Style::default().fg(theme.accent))
                .track_style(Style::default().fg(theme.border)),
            area,
            &mut sb_state,
        );
    }
}

fn pane_block(title: &str, focused: bool, theme: &Theme) -> Block<'static> {
    let border_color = if focused { theme.accent } else { theme.border };
    let title_style = if focused {
        Style::default()
            .fg(theme.accent)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme.muted)
    };
    Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border_color))
        .title(Span::styled(format!(" {title} "), title_style))
}

fn render_key_left_pane(
    frame: &mut Frame,
    area: Rect,
    modal: &BackupModalState,
    key_name: &str,
    current_entries: &[Entry],
    theme: &Theme,
) {
    let block = pane_block("History", modal.pane == BackupPane::Left, theme);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height == 0 || inner.width == 0 {
        return;
    }

    let dim = Style::default().add_modifier(Modifier::DIM);
    if modal.key_points.is_empty() {
        let lines = vec![
            Line::from(Span::styled(
                format!("No backups contain \"{key_name}\"."),
                dim,
            )),
            Line::from(Span::styled(
                "Press Alt+Shift+B (⌥⇧B) to view all backups.",
                dim,
            )),
        ];
        frame.render_widget(Paragraph::new(lines), inner);
        return;
    }

    let indices = modal.visible_key_point_indices();
    if indices.is_empty() {
        frame.render_widget(
            Paragraph::new(Span::styled("No history entries match search.", dim)),
            inner,
        );
        return;
    }

    let cur_val = current_entries
        .iter()
        .find(|e| e.key == key_name)
        .map(|e| e.value.as_str());

    let visible = inner.height as usize;
    let sel_pos = modal.left_index.min(indices.len() - 1);
    let start = if sel_pos >= visible {
        sel_pos + 1 - visible
    } else {
        0
    };
    let end = (start + visible).min(indices.len());

    let mut lines = Vec::new();
    for (i, &pt_idx) in indices[start..end].iter().enumerate() {
        let pos = start + i;
        let pt = &modal.key_points[pt_idx];
        let selected = pos == sel_pos;
        let (tag, tag_color) = match pt.kind {
            KeyChangeKind::Added => ("+", theme.success),
            KeyChangeKind::Modified => ("~", theme.warn),
            KeyChangeKind::Removed => ("-", theme.error),
        };
        let is_same = pt.value.as_deref() == cur_val;
        let suffix = if is_same { " =" } else { "" };

        if selected {
            let text = format!(
                "{tag} {}{suffix}",
                shorten(&pt.backup_time, inner.width.saturating_sub(5) as usize)
            );
            lines.push(Line::from(Span::styled(
                text,
                Style::default()
                    .fg(theme.on)
                    .bg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            )));
        } else {
            lines.push(Line::from(vec![
                Span::styled(format!("{tag} "), Style::default().fg(tag_color)),
                Span::raw(shorten(
                    &pt.backup_time,
                    inner.width.saturating_sub(5) as usize,
                )),
                Span::styled(suffix, Style::default().fg(theme.muted)),
            ]));
        }
    }
    frame.render_widget(Paragraph::new(lines), inner);
    render_scrollbar(frame, inner, indices.len(), sel_pos, theme);
}

fn render_key_right_pane(
    frame: &mut Frame,
    area: Rect,
    modal: &mut BackupModalState,
    key_name: &str,
    current_entries: &[Entry],
    theme: &Theme,
) {
    let block = pane_block("Value / Diff", modal.pane == BackupPane::Right, theme);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height == 0 || inner.width == 0 {
        return;
    }

    let dim = Style::default().add_modifier(Modifier::DIM);
    let Some(pt_idx) = modal.selected_key_point_index() else {
        frame.render_widget(
            Paragraph::new(Span::styled("No snapshot selected.", dim)),
            inner,
        );
        return;
    };
    let pt = &modal.key_points[pt_idx];

    let cur_entry = current_entries.iter().find(|e| e.key == key_name);
    let mut lines: Vec<Line<'static>> = Vec::new();
    lines.push(Line::from(vec![
        Span::styled(
            "Backup ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(pt.backup_time.clone(), dim),
    ]));

    match &pt.value {
        Some(val) => {
            if pt.binary {
                lines.push(Line::from(Span::styled(val.clone(), dim)));
            } else {
                lines.extend(format_value_lines(val, theme));
            }
        }
        None => {
            lines.push(Line::from(Span::styled(
                "<removed in this backup>",
                Style::default().fg(theme.error),
            )));
        }
    }

    if let Some(prev_pt) = modal.key_points.get(pt_idx + 1) {
        lines.push(Line::default());
        lines.push(Line::from(vec![
            Span::styled(
                "Previous backup ",
                Style::default()
                    .fg(theme.muted)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(prev_pt.backup_time.clone(), dim),
        ]));
        match &prev_pt.value {
            Some(val) if prev_pt.binary => lines.push(Line::from(Span::styled(val.clone(), dim))),
            Some(val) => lines.extend(format_value_lines(val, theme)),
            None => lines.push(Line::from(Span::styled(
                "<not present>",
                Style::default().fg(theme.error),
            ))),
        }
    }

    let differs = cur_entry.map(|e| e.value.as_str()) != pt.value.as_deref();
    lines.push(Line::default());
    if differs {
        lines.push(Line::from(Span::styled(
            "Current (working copy)",
            Style::default().fg(theme.warn).add_modifier(Modifier::BOLD),
        )));
        match cur_entry {
            Some(c) if c.binary => {
                lines.push(Line::from(Span::styled(c.value.clone(), dim)));
            }
            Some(c) => {
                lines.extend(format_value_lines(&c.value, theme));
            }
            None => {
                lines.push(Line::from(Span::styled("<not present>", dim)));
            }
        }
    } else {
        lines.push(Line::from(Span::styled(
            "Matches current working copy.",
            Style::default().fg(theme.success),
        )));
    }

    let total_lines = lines.len();
    let max_scroll = total_lines.saturating_sub(inner.height as usize);
    modal.detail_scroll = modal.detail_scroll.min(max_scroll);
    let scroll = modal.detail_scroll;
    let visible: Vec<Line<'static>> = lines
        .into_iter()
        .skip(scroll)
        .take(inner.height as usize)
        .collect();
    frame.render_widget(Paragraph::new(visible), inner);
    render_scrollbar(frame, inner, total_lines, scroll, theme);
}

fn render_overall_left_pane(
    frame: &mut Frame,
    area: Rect,
    modal: &BackupModalState,
    current_entries: &[Entry],
    theme: &Theme,
) {
    let block = pane_block("Snapshots", modal.pane == BackupPane::Left, theme);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height == 0 || inner.width == 0 {
        return;
    }

    let dim = Style::default().add_modifier(Modifier::DIM);
    if modal.snapshots.is_empty() {
        frame.render_widget(
            Paragraph::new(Span::styled("No backup snapshots.", dim)),
            inner,
        );
        return;
    }

    let indices = modal.visible_snapshot_indices(current_entries);
    if indices.is_empty() {
        frame.render_widget(
            Paragraph::new(Span::styled("No backups match search.", dim)),
            inner,
        );
        return;
    }

    let visible = inner.height as usize;
    let sel_pos = modal.left_index.min(indices.len() - 1);
    let start = if sel_pos >= visible {
        sel_pos + 1 - visible
    } else {
        0
    };
    let end = (start + visible).min(indices.len());

    let mut lines = Vec::new();
    for (i, &snap_idx) in indices[start..end].iter().enumerate() {
        let pos = start + i;
        let snap = &modal.snapshots[snap_idx];
        let selected = pos == sel_pos;
        let (badge, has_diff) = match modal.right_mode {
            RightViewMode::DiffPrev => match modal.previous_snapshot(snap_idx) {
                Some(prev) => diff_summary_badge(&prev.entries, snap),
                None => ("init".to_string(), false),
            },
            RightViewMode::DiffCurrent | RightViewMode::All => {
                diff_summary_badge(current_entries, snap)
            }
        };
        let max_ts = inner.width.saturating_sub(badge.chars().count() as u16 + 2) as usize;
        let ts = shorten(&snap.backup_time, max_ts.max(8));

        if selected {
            lines.push(Line::from(Span::styled(
                format!("{ts} {badge}"),
                Style::default()
                    .fg(theme.on)
                    .bg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            )));
        } else {
            let badge_style = if has_diff {
                Style::default().fg(theme.warn)
            } else {
                Style::default().fg(theme.muted)
            };
            lines.push(Line::from(vec![
                Span::raw(format!("{ts} ")),
                Span::styled(badge, badge_style),
            ]));
        }
    }
    frame.render_widget(Paragraph::new(lines), inner);
    render_scrollbar(frame, inner, indices.len(), sel_pos, theme);
}

fn render_overall_right_pane(
    frame: &mut Frame,
    area: Rect,
    modal: &BackupModalState,
    current_entries: &[Entry],
    theme: &Theme,
) {
    let selected_idx = modal.selected_snapshot_index(current_entries);
    let pane_title = match modal.right_mode {
        RightViewMode::DiffPrev => match selected_idx.and_then(|i| modal.previous_snapshot(i)) {
            Some(prev) => format!("Diff vs Prev ({})", prev.backup_time),
            None => "Initial Backup".to_string(),
        },
        RightViewMode::DiffCurrent => "Diff vs Current".to_string(),
        RightViewMode::All => "All Keys in Snapshot".to_string(),
    };
    let block = pane_block(&pane_title, modal.pane == BackupPane::Right, theme);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height == 0 || inner.width == 0 {
        return;
    }

    let dim = Style::default().add_modifier(Modifier::DIM);
    let Some(snap_idx) = selected_idx else {
        frame.render_widget(
            Paragraph::new(Span::styled("No snapshot selected.", dim)),
            inner,
        );
        return;
    };

    let visible = inner.height as usize;
    let w = inner.width as usize;

    match modal.right_mode {
        RightViewMode::DiffPrev | RightViewMode::DiffCurrent => {
            let changes = modal.current_diff_changes(current_entries);
            if changes.is_empty() {
                let empty_msg = match modal.right_mode {
                    RightViewMode::DiffPrev => {
                        "No changes from previous backup. Press v to compare vs current."
                    }
                    _ => "Identical to current working copy. Press v to view all keys.",
                };
                frame.render_widget(Paragraph::new(Span::styled(empty_msg, dim)), inner);
                return;
            }
            let sel = modal.right_index.min(changes.len() - 1);
            let start = if sel >= visible { sel + 1 - visible } else { 0 };
            let end = (start + visible).min(changes.len());

            let mut lines = Vec::new();
            for (i, change) in changes[start..end].iter().enumerate() {
                let idx = start + i;
                let selected = modal.pane == BackupPane::Right && idx == sel;
                let (text, color) = match change {
                    EntryChange::Added {
                        key,
                        new_value,
                        binary,
                    } => {
                        let bin = if *binary { " (binary)" } else { "" };
                        (
                            format!(
                                "+ {key} = {}{bin}",
                                shorten(new_value, w.saturating_sub(key.len() + 6))
                            ),
                            theme.success,
                        )
                    }
                    EntryChange::Removed { key } => (format!("- {key}"), theme.error),
                    EntryChange::Changed {
                        key,
                        old_value,
                        new_value,
                    } => {
                        let half = w.saturating_sub(key.len() + 8) / 2;
                        (
                            format!(
                                "~ {key}: {} → {}",
                                shorten(old_value, half),
                                shorten(new_value, half)
                            ),
                            theme.warn,
                        )
                    }
                    EntryChange::Renamed { old_key, key, .. } => {
                        (format!("» {old_key} → {key}"), theme.accent)
                    }
                };
                if selected {
                    lines.push(Line::from(Span::styled(
                        text,
                        Style::default()
                            .fg(theme.on)
                            .bg(theme.accent)
                            .add_modifier(Modifier::BOLD),
                    )));
                } else {
                    lines.push(Line::from(Span::styled(text, Style::default().fg(color))));
                }
            }
            frame.render_widget(Paragraph::new(lines), inner);
            render_scrollbar(frame, inner, changes.len(), sel, theme);
        }
        RightViewMode::All => {
            let entries = modal.filtered_entries_for_snapshot(snap_idx);
            if entries.is_empty() {
                frame.render_widget(
                    Paragraph::new(Span::styled("No matching keys in snapshot.", dim)),
                    inner,
                );
                return;
            }
            let sel = modal.right_index.min(entries.len() - 1);
            let start = if sel >= visible { sel + 1 - visible } else { 0 };
            let end = (start + visible).min(entries.len());

            let mut lines = Vec::new();
            for (i, entry) in entries[start..end].iter().enumerate() {
                let idx = start + i;
                let selected = modal.pane == BackupPane::Right && idx == sel;
                let cur = current_entries.iter().find(|e| e.key == entry.key);
                let (marker, marker_color) = match cur {
                    None => ("+", theme.success),
                    Some(c) if c.value != entry.value => ("~", theme.warn),
                    Some(_) => (" ", theme.muted),
                };
                let val_preview = shorten(&entry.value, w.saturating_sub(entry.key.len() + 6));
                if selected {
                    lines.push(Line::from(Span::styled(
                        format!("{marker} {} = {val_preview}", entry.key),
                        Style::default()
                            .fg(theme.on)
                            .bg(theme.accent)
                            .add_modifier(Modifier::BOLD),
                    )));
                } else {
                    lines.push(Line::from(vec![
                        Span::styled(format!("{marker} "), Style::default().fg(marker_color)),
                        Span::styled(
                            entry.key.clone(),
                            Style::default().add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" = ", dim),
                        Span::raw(val_preview),
                    ]));
                }
            }
            frame.render_widget(Paragraph::new(lines), inner);
            render_scrollbar(frame, inner, entries.len(), sel, theme);
        }
    }
}

fn render_overall_detail(
    frame: &mut Frame,
    area: Rect,
    modal: &mut BackupModalState,
    current_entries: &[Entry],
    theme: &Theme,
) {
    let Some(snap_idx) = modal.selected_snapshot_index(current_entries) else {
        return;
    };
    let snap = &modal.snapshots[snap_idx];
    let Some((key_name, backup_val)) = modal.selected_overall_restore_key(current_entries) else {
        return;
    };

    let block = pane_block(&format!("Key: {key_name}"), true, theme);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height == 0 || inner.width == 0 {
        return;
    }

    let dim = Style::default().add_modifier(Modifier::DIM);
    let mut lines: Vec<Line<'static>> = Vec::new();
    lines.push(Line::from(vec![
        Span::styled(
            "Backup ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(snap.backup_time.clone(), dim),
    ]));

    match &backup_val {
        Some((val, true, _)) => lines.push(Line::from(Span::styled(val.clone(), dim))),
        Some((val, false, _)) => lines.extend(format_value_lines(val, theme)),
        None => lines.push(Line::from(Span::styled(
            "<removed in this backup>",
            Style::default().fg(theme.error),
        ))),
    }

    if modal.right_mode == RightViewMode::DiffPrev
        && let Some(prev) = modal.previous_snapshot(snap_idx)
    {
        let prev_entry = prev.entries.iter().find(|e| e.key == key_name);
        lines.push(Line::default());
        lines.push(Line::from(vec![
            Span::styled(
                "Previous backup ",
                Style::default()
                    .fg(theme.muted)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(prev.backup_time.clone(), dim),
        ]));
        match prev_entry {
            Some(p) if p.binary => lines.push(Line::from(Span::styled(p.value.clone(), dim))),
            Some(p) => lines.extend(format_value_lines(&p.value, theme)),
            None => lines.push(Line::from(Span::styled("<not present>", dim))),
        }
    }

    let cur_entry = current_entries.iter().find(|e| e.key == key_name);
    lines.push(Line::default());
    lines.push(Line::from(Span::styled(
        "Current (working copy)",
        Style::default().fg(theme.warn).add_modifier(Modifier::BOLD),
    )));
    match cur_entry {
        Some(c) if c.binary => lines.push(Line::from(Span::styled(c.value.clone(), dim))),
        Some(c) => lines.extend(format_value_lines(&c.value, theme)),
        None => lines.push(Line::from(Span::styled("<not present>", dim))),
    }

    let total_lines = lines.len();
    let max_scroll = total_lines.saturating_sub(inner.height as usize);
    modal.detail_scroll = modal.detail_scroll.min(max_scroll);
    let scroll = modal.detail_scroll;
    let visible: Vec<Line<'static>> = lines
        .into_iter()
        .skip(scroll)
        .take(inner.height as usize)
        .collect();
    frame.render_widget(Paragraph::new(visible), inner);
    render_scrollbar(frame, inner, total_lines, scroll, theme);
}

#[cfg(test)]
mod tests {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use crossterm::event::KeyModifiers;

    use super::*;
    use crate::k8s::backups::parse_backup_json;

    fn b64(s: &str) -> String {
        STANDARD.encode(s.as_bytes())
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn sample_snapshots() -> Vec<BackupSnapshot> {
        let json = serde_json::json!([
            { "backupTime": "2026-01-01T01:00:00Z", "data": { "A": b64("1"), "B": b64("2") } },
            { "backupTime": "2026-01-02T01:00:00Z", "data": { "A": b64("10"), "B": b64("2") } }
        ]);
        parse_backup_json(json.to_string().as_bytes()).unwrap()
    }

    fn current_entries() -> Vec<Entry> {
        vec![
            Entry {
                id: "1".to_string(),
                key: "A".to_string(),
                value: "99".to_string(),
                original_key: Some("A".to_string()),
                binary: false,
                raw_bytes: None,
            },
            Entry {
                id: "2".to_string(),
                key: "B".to_string(),
                value: "2".to_string(),
                original_key: Some("B".to_string()),
                binary: false,
                raw_bytes: None,
            },
        ]
    }

    #[test]
    fn key_scope_restores_selected_version_and_switches_to_overall() {
        let cur = current_entries();
        let mut modal =
            BackupModalState::new("app", sample_snapshots(), BackupScope::Key("A".to_string()));
        assert_eq!(modal.key_points.len(), 2);

        // Move down to older version ("1") and press r
        modal.handle_key(key(KeyCode::Down), &cur);
        let action = modal.handle_key(key(KeyCode::Char('r')), &cur);
        assert_eq!(
            action,
            BackupModalAction::RestoreKey {
                key: "A".to_string(),
                value: Some(("1".to_string(), false, None)),
            }
        );

        // Bare 'B' (ANSI CSI Down Arrow trailing byte) must NOT switch to overall scope
        modal.handle_key(key(KeyCode::Char('B')), &cur);
        assert_eq!(modal.scope, BackupScope::Key("A".to_string()));
        modal.handle_key(KeyEvent::new(KeyCode::Char('B'), KeyModifiers::SHIFT), &cur);
        assert_eq!(modal.scope, BackupScope::Key("A".to_string()));

        // Press Alt+Shift+B to switch to overall scope
        modal.handle_key(
            KeyEvent::new(KeyCode::Char('B'), KeyModifiers::ALT | KeyModifiers::SHIFT),
            &cur,
        );
        assert_eq!(modal.scope, BackupScope::Overall);
        assert_eq!(modal.left_index, 1);

        // macOS Option+Shift+B ('ı') also switches to overall scope
        let mut modal2 =
            BackupModalState::new("app", sample_snapshots(), BackupScope::Key("A".to_string()));
        modal2.handle_key(key(KeyCode::Char('ı')), &cur);
        assert_eq!(modal2.scope, BackupScope::Overall);

        // Alt+B (without SHIFT flag, as sent by some terminals) also switches
        let mut modal3 =
            BackupModalState::new("app", sample_snapshots(), BackupScope::Key("A".to_string()));
        modal3.handle_key(KeyEvent::new(KeyCode::Char('B'), KeyModifiers::ALT), &cur);
        assert_eq!(modal3.scope, BackupScope::Overall);

        // Alt+Shift+b (lowercase char with ALT|SHIFT) also switches
        let mut modal4 =
            BackupModalState::new("app", sample_snapshots(), BackupScope::Key("A".to_string()));
        modal4.handle_key(
            KeyEvent::new(KeyCode::Char('b'), KeyModifiers::ALT | KeyModifiers::SHIFT),
            &cur,
        );
        assert_eq!(modal4.scope, BackupScope::Overall);
    }

    #[test]
    fn overall_scope_supports_backup_to_backup_diff_and_mode_cycle() {
        let cur = current_entries();
        let mut modal = BackupModalState::new("app", sample_snapshots(), BackupScope::Overall);
        // Defaults to DiffPrev (backup-to-backup diff)
        assert_eq!(modal.right_mode, RightViewMode::DiffPrev);

        // Newest snapshot (A="10", B="2") vs older snapshot (A="1", B="2") -> only A changed 1 -> 10
        let prev_diff = modal.current_diff_changes(&cur);
        assert_eq!(prev_diff.len(), 1);
        assert!(matches!(
            &prev_diff[0],
            EntryChange::Changed { key, old_value, new_value }
                if key == "A" && old_value == "1" && new_value == "10"
        ));

        // Tab to right pane, restore changed key A ("10")
        modal.handle_key(key(KeyCode::Tab), &cur);
        assert_eq!(modal.pane, BackupPane::Right);
        let action = modal.handle_key(key(KeyCode::Char('r')), &cur);
        assert_eq!(
            action,
            BackupModalAction::RestoreKey {
                key: "A".to_string(),
                value: Some(("10".to_string(), false, None)),
            }
        );

        // Cycle v: DiffPrev -> DiffCurrent -> All -> DiffPrev
        modal.handle_key(key(KeyCode::Char('v')), &cur);
        assert_eq!(modal.right_mode, RightViewMode::DiffCurrent);
        let cur_diff = modal.current_diff_changes(&cur);
        assert_eq!(cur_diff.len(), 1);
        assert!(matches!(
            &cur_diff[0],
            EntryChange::Changed { key, old_value, new_value }
                if key == "A" && old_value == "99" && new_value == "10"
        ));

        modal.handle_key(key(KeyCode::Char('v')), &cur);
        assert_eq!(modal.right_mode, RightViewMode::All);

        modal.handle_key(key(KeyCode::Char('v')), &cur);
        assert_eq!(modal.right_mode, RightViewMode::DiffPrev);

        // Whole-secret restore
        let action = modal.handle_key(key(KeyCode::Char('R')), &cur);
        assert_eq!(
            action,
            BackupModalAction::RestoreSnapshot { snapshot_index: 0 }
        );
    }

    #[test]
    fn search_filters_added_changed_and_deleted_values() {
        let json = serde_json::json!([
            { "backupTime": "2026-01-01T00:00:00Z", "data": { "A": b64("alpha"), "OLD": b64("gone_val") } },
            { "backupTime": "2026-01-02T00:00:00Z", "data": { "A": b64("beta"), "OLD": b64("gone_val") } },
            { "backupTime": "2026-01-03T00:00:00Z", "data": { "A": b64("beta"), "NEW": b64("added_val") } }
        ]);
        let snaps = parse_backup_json(json.to_string().as_bytes()).unwrap();
        // snaps[0] = t3 (deleted OLD="gone_val", added NEW="added_val")
        // snaps[1] = t2 (changed A: "alpha" -> "beta")
        // snaps[2] = t1 (init: A="alpha", OLD="gone_val")
        let cur = snaps[0].entries.clone();
        let mut modal = BackupModalState::new("app", snaps, BackupScope::Overall);

        // Press '/' and search for deleted value "gone_val"
        modal.handle_key(key(KeyCode::Char('/')), &cur);
        assert!(modal.filtering);
        for ch in "gone_val".chars() {
            modal.handle_key(key(KeyCode::Char(ch)), &cur);
        }
        modal.handle_key(key(KeyCode::Enter), &cur);
        assert!(!modal.filtering);

        // Matches t3 (where OLD="gone_val" was removed) and t1 (where OLD="gone_val" was initially added),
        // skipping t2 where OLD did not change.
        assert_eq!(modal.visible_snapshot_indices(&cur), vec![0, 2]);

        // Esc clears filter without closing modal
        let action = modal.handle_key(key(KeyCode::Esc), &cur);
        assert_eq!(action, BackupModalAction::None);
        assert!(modal.filter.is_empty());
        assert_eq!(modal.visible_snapshot_indices(&cur), vec![0, 1, 2]);
    }
}
