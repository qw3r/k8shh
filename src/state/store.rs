use crate::k8s::secrets::{blank_entry, clone_entries, decode_secret_bytes, new_entry_id};
use crate::k8s::types::{BackupScope, ContextInfo, Entry, LoadedSecret, SecretRef};
use crate::util::mask::MaskMode;
use crate::util::undo::UndoStack;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusZone {
    Toolbar,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectKind {
    Context,
    Namespace,
    Secret,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Info,
    Error,
    Success,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub kind: StatusKind,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarControl {
    Context,
    Namespace,
    Secret,
    Reload,
    Reset,
    Save,
    Restart,
    Backups,
}

/// Toolbar controls, left to right.
pub const TOOLBAR_CONTROLS: [ToolbarControl; 8] = [
    ToolbarControl::Context,
    ToolbarControl::Namespace,
    ToolbarControl::Secret,
    ToolbarControl::Reload,
    ToolbarControl::Reset,
    ToolbarControl::Save,
    ToolbarControl::Restart,
    ToolbarControl::Backups,
];

/// A deferred action to run after the user confirms discarding unsaved edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingAction {
    Reload,
    Reset,
    SelectContext { name: String },
    SelectNamespace { name: String },
    SelectSecret { name: String },
    Quit,
}

/// The operation to retry after the user re-authenticates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RetryAction {
    LoadNamespaces,
    LoadSecrets {
        namespace: String,
    },
    LoadSecret {
        namespace: String,
        name: String,
    },
    Save,
    Restart,
    LoadBackups {
        namespace: String,
        secret: String,
        scope: BackupScope,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartStatus {
    Pending,
    Running,
    Done,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestartItem {
    pub name: String,
    pub status: RestartStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalSub {
    View,
    Edit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditExitTarget {
    Name,
    Value,
    ValueModal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionMenuGroup {
    Root,
    File,
    Secret,
    Backups,
    Entry,
    View,
}

/// Overlay / editing state machine. Only the active mode consumes input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Browse,
    ActionMenu {
        group: ActionMenuGroup,
    },
    Resize,
    Filter,
    Select {
        which: SelectKind,
    },
    EditName {
        entry_id: String,
    },
    EditValue {
        entry_id: String,
    },
    ValueModal {
        entry_id: String,
        sub: ModalSub,
    },
    ConfirmSave,
    ConfirmDiscard {
        pending: PendingAction,
    },
    ConfirmEditExit {
        entry_id: String,
        target: EditExitTarget,
        old_text: String,
        new_text: String,
    },
    AuthError {
        message: String,
        retry: RetryAction,
    },
    RestartProgress {
        items: Vec<RestartItem>,
    },
    ThemeSelect,
    BackupModal,
    ExportModal,
    ImportModal,
    KeyDiff {
        entry_id: String,
    },
    Help,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppState {
    // cluster selection
    pub contexts: Vec<ContextInfo>,
    pub current_context: Option<String>,
    pub namespaces: Vec<String>,
    pub current_namespace: Option<String>,
    pub secrets: Vec<SecretRef>,
    pub current_secret: Option<String>,
    pub secret_type: Option<String>,
    pub resource_version: Option<String>,

    // data
    /// Pristine snapshot from the cluster.
    pub original: Vec<Entry>,
    /// Working copy.
    pub entries: Vec<Entry>,
    /// Undo/redo history for list-level changes to `entries`.
    pub undo_stack: UndoStack<Vec<Entry>>,

    // ui
    pub focus_zone: FocusZone,
    pub toolbar_index: usize,
    pub selected_index: usize,
    pub filter: String,
    pub viewport_rows: usize,
    pub mode: Mode,
    pub loading: bool,
    pub loading_message: Option<String>,
    pub status: Option<Status>,
    pub restart_on_save: bool,
    pub name_column_offset: isize,
    pub mask_mode: MaskMode,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            contexts: Vec::new(),
            current_context: None,
            namespaces: Vec::new(),
            current_namespace: None,
            secrets: Vec::new(),
            current_secret: None,
            secret_type: None,
            resource_version: None,
            original: Vec::new(),
            entries: Vec::new(),
            undo_stack: UndoStack::default(),
            focus_zone: FocusZone::Toolbar,
            toolbar_index: 0,
            selected_index: 0,
            filter: String::new(),
            viewport_rows: 10,
            mode: Mode::Browse,
            loading: false,
            loading_message: None,
            status: None,
            restart_on_save: true,
            name_column_offset: 0,
            mask_mode: MaskMode::Smart,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    SetLoading {
        loading: bool,
        message: Option<String>,
    },
    SetStatus(Option<Status>),
    SetContexts {
        contexts: Vec<ContextInfo>,
        current: Option<String>,
    },
    SetNamespaces(Vec<String>),
    SetCurrentContext(String),
    SetCurrentNamespace(Option<String>),
    SetSecrets(Vec<SecretRef>),
    SetCurrentSecret(Option<String>),
    LoadedSecret {
        loaded: LoadedSecret,
        focus_list: bool,
    },
    ClearSecret,
    FocusZone(FocusZone),
    ToolbarMove(isize),
    SetToolbarIndex(usize),
    ListMove {
        delta: isize,
        count: Option<usize>,
    },
    ListTo {
        index: usize,
        count: Option<usize>,
    },
    SetFilter(String),
    OpenFilter,
    OpenActionMenu(ActionMenuGroup),
    OpenResize,
    SetViewportRows(usize),
    OpenSelect(SelectKind),
    OpenThemeSelect,
    OpenBackupModal,
    OpenExportModal,
    OpenImportModal,
    OpenKeyDiff(String),
    OpenHelp,
    CloseMode,
    BeginEditName(String),
    BeginEditValue(String),
    CommitName {
        entry_id: String,
        key: String,
    },
    CommitValue {
        entry_id: String,
        value: String,
    },
    CommitBinary {
        entry_id: String,
        bytes: Vec<u8>,
    },
    OpenValueModal {
        entry_id: String,
        sub: ModalSub,
    },
    SetModalSub(ModalSub),
    AddEntry,
    DeleteEntry(String),
    RequestSave,
    ToggleRestartOnSave,
    SavedOk {
        resource_version: Option<String>,
    },
    ResetEdits,
    RequestDiscard(PendingAction),
    RequestEditExitConfirm {
        entry_id: String,
        target: EditExitTarget,
        old_text: String,
        new_text: String,
    },
    ShowAuthError {
        message: String,
        retry: RetryAction,
    },
    ShowRestartProgress(Vec<String>),
    UpdateRestartItem {
        name: String,
        status: RestartStatus,
    },
    AdjustNameColumn(isize),
    CycleMaskMode,
    Undo,
    Redo,
    RestoreBackupSnapshot {
        entries: Vec<Entry>,
    },
    RestoreBackupKey {
        key: String,
        value: Option<(String, bool, Option<Vec<u8>>)>,
    },
    ImportEntries {
        entries: Vec<Entry>,
    },
}

fn clamp_index(idx: isize, max_len: usize) -> usize {
    if max_len == 0 {
        return 0;
    }
    idx.clamp(0, (max_len - 1) as isize) as usize
}

pub fn reduce(state: &mut AppState, action: Action) {
    match action {
        Action::SetLoading { loading, message } => {
            state.loading = loading;
            state.loading_message = if loading { message } else { None };
        }
        Action::SetStatus(status) => {
            state.status = status;
        }
        Action::SetContexts { contexts, current } => {
            state.contexts = contexts;
            state.current_context = current;
        }
        Action::SetCurrentContext(name) => {
            state.current_context = Some(name);
        }
        Action::SetNamespaces(namespaces) => {
            state.namespaces = namespaces;
        }
        Action::SetCurrentNamespace(namespace) => {
            state.current_namespace = namespace;
        }
        Action::SetSecrets(secrets) => {
            state.secrets = secrets;
        }
        Action::SetCurrentSecret(name) => {
            state.current_secret = name;
        }
        Action::LoadedSecret { loaded, focus_list } => {
            let entries = clone_entries(&loaded.entries);
            state.current_secret = Some(loaded.name);
            state.current_namespace = Some(loaded.namespace);
            state.secret_type = Some(loaded.secret_type);
            state.resource_version = loaded.resource_version;
            state.original = loaded.entries;
            state.entries = entries;
            state.undo_stack.clear();
            state.selected_index = 0;
            state.filter.clear();
            if focus_list {
                state.focus_zone = FocusZone::List;
            }
            state.mode = Mode::Browse;
        }
        Action::ClearSecret => {
            state.current_secret = None;
            state.secret_type = None;
            state.resource_version = None;
            state.original.clear();
            state.entries.clear();
            state.undo_stack.clear();
            state.selected_index = 0;
            state.filter.clear();
            state.mode = Mode::Browse;
        }
        Action::FocusZone(zone) => {
            state.focus_zone = zone;
        }
        Action::ToolbarMove(delta) => {
            state.focus_zone = FocusZone::Toolbar;
            state.toolbar_index =
                clamp_index(state.toolbar_index as isize + delta, TOOLBAR_CONTROLS.len());
        }
        Action::SetToolbarIndex(index) => {
            state.toolbar_index = index.min(TOOLBAR_CONTROLS.len() - 1);
        }
        Action::ListMove { delta, count } => {
            let len = count.unwrap_or(state.entries.len());
            if len == 0 {
                state.selected_index = 0;
            } else {
                state.focus_zone = FocusZone::List;
                state.selected_index = clamp_index(state.selected_index as isize + delta, len);
            }
        }
        Action::ListTo { index, count } => {
            let len = count.unwrap_or(state.entries.len());
            state.selected_index = if len == 0 { 0 } else { index.min(len - 1) };
        }
        Action::SetFilter(value) => {
            state.filter = value;
            state.selected_index = 0;
        }
        Action::OpenFilter => {
            state.focus_zone = FocusZone::List;
            state.mode = Mode::Filter;
        }
        Action::OpenActionMenu(group) => {
            state.mode = Mode::ActionMenu { group };
        }
        Action::OpenResize => {
            state.status = None;
            state.mode = Mode::Resize;
        }
        Action::SetViewportRows(rows) => {
            state.viewport_rows = rows.max(1);
        }
        Action::OpenSelect(which) => {
            state.mode = Mode::Select { which };
        }
        Action::OpenThemeSelect => {
            state.mode = Mode::ThemeSelect;
        }
        Action::OpenBackupModal => {
            state.mode = Mode::BackupModal;
        }
        Action::OpenExportModal => {
            state.mode = Mode::ExportModal;
        }
        Action::OpenImportModal => {
            state.mode = Mode::ImportModal;
        }
        Action::OpenKeyDiff(entry_id) => {
            state.mode = Mode::KeyDiff { entry_id };
        }
        Action::OpenHelp => {
            state.mode = Mode::Help;
        }
        Action::CloseMode => {
            state.mode = Mode::Browse;
        }
        Action::BeginEditName(entry_id) => {
            state.mode = Mode::EditName { entry_id };
        }
        Action::BeginEditValue(entry_id) => {
            state.mode = Mode::EditValue { entry_id };
        }
        Action::CommitName { entry_id, key } => {
            if let Some(pos) = state.entries.iter().position(|e| e.id == entry_id)
                && state.entries[pos].key != key
            {
                let is_fresh_blank =
                    state.entries[pos].original_key.is_none() && state.entries[pos].key.is_empty();
                if !is_fresh_blank {
                    state.undo_stack.push(state.entries.clone());
                }
                state.entries[pos].key = key;
            }
            state.mode = Mode::Browse;
        }
        Action::CommitValue { entry_id, value } => {
            if let Some(pos) = state.entries.iter().position(|e| e.id == entry_id)
                && (state.entries[pos].binary || state.entries[pos].value != value)
            {
                state.undo_stack.push(state.entries.clone());
                state.entries[pos].value = value;
                state.entries[pos].binary = false;
                state.entries[pos].raw_bytes = None;
            }
            state.mode = Mode::Browse;
        }
        Action::CommitBinary { entry_id, bytes } => {
            if let Some(pos) = state.entries.iter().position(|e| e.id == entry_id) {
                let decoded = decode_secret_bytes(&bytes);
                if state.entries[pos].binary != decoded.binary
                    || state.entries[pos].value != decoded.value
                    || state.entries[pos].raw_bytes != decoded.raw_bytes
                {
                    state.undo_stack.push(state.entries.clone());
                    state.entries[pos].value = decoded.value;
                    state.entries[pos].binary = decoded.binary;
                    state.entries[pos].raw_bytes = decoded.raw_bytes;
                }
            }
            state.mode = Mode::Browse;
        }
        Action::OpenValueModal { entry_id, sub } => {
            state.mode = Mode::ValueModal { entry_id, sub };
        }
        Action::SetModalSub(sub) => {
            if let Mode::ValueModal { sub: cur, .. } = &mut state.mode {
                *cur = sub;
            }
        }
        Action::AddEntry => {
            state.undo_stack.push(state.entries.clone());
            let entry = blank_entry();
            let entry_id = entry.id.clone();
            state.entries.push(entry);
            state.selected_index = state.entries.len() - 1;
            state.focus_zone = FocusZone::List;
            state.mode = Mode::EditName { entry_id };
        }
        Action::DeleteEntry(entry_id) => {
            if let Some(pos) = state.entries.iter().position(|e| e.id == entry_id) {
                let is_fresh_blank =
                    state.entries[pos].original_key.is_none() && state.entries[pos].key.is_empty();
                if !is_fresh_blank {
                    state.undo_stack.push(state.entries.clone());
                }
                state.entries.remove(pos);
                state.selected_index = if state.entries.is_empty() {
                    0
                } else {
                    state.selected_index.min(state.entries.len() - 1)
                };
                state.mode = Mode::Browse;
            }
        }
        Action::RequestSave => {
            state.mode = Mode::ConfirmSave;
        }
        Action::ToggleRestartOnSave => {
            state.restart_on_save = !state.restart_on_save;
        }
        Action::SavedOk { resource_version } => {
            let promoted: Vec<Entry> = state
                .entries
                .iter()
                .filter(|e| !e.key.trim().is_empty())
                .cloned()
                .map(|mut e| {
                    e.original_key = Some(e.key.clone());
                    e
                })
                .collect();
            state.original = clone_entries(&promoted);
            state.entries = promoted;
            state.undo_stack.clear();
            if let Some(rv) = resource_version {
                state.resource_version = Some(rv);
            }
            state.mode = Mode::Browse;
            state.status = Some(Status {
                kind: StatusKind::Success,
                text: "Saved changes to the cluster.".to_string(),
            });
        }
        Action::ResetEdits => {
            if state.entries != state.original {
                state.undo_stack.push(state.entries.clone());
            }
            state.entries = clone_entries(&state.original);
            state.selected_index = if state.original.is_empty() {
                0
            } else {
                state.selected_index.min(state.original.len() - 1)
            };
            state.mode = Mode::Browse;
            state.status = Some(Status {
                kind: StatusKind::Info,
                text: "Reverted local edits.".to_string(),
            });
        }
        Action::RequestDiscard(pending) => {
            state.mode = Mode::ConfirmDiscard { pending };
        }
        Action::RequestEditExitConfirm {
            entry_id,
            target,
            old_text,
            new_text,
        } => {
            state.mode = Mode::ConfirmEditExit {
                entry_id,
                target,
                old_text,
                new_text,
            };
        }
        Action::ShowAuthError { message, retry } => {
            state.mode = Mode::AuthError { message, retry };
        }
        Action::ShowRestartProgress(names) => {
            state.mode = Mode::RestartProgress {
                items: names
                    .into_iter()
                    .map(|name| RestartItem {
                        name,
                        status: RestartStatus::Pending,
                    })
                    .collect(),
            };
        }
        Action::UpdateRestartItem { name, status } => {
            if let Mode::RestartProgress { items } = &mut state.mode
                && let Some(item) = items.iter_mut().find(|i| i.name == name)
            {
                item.status = status;
            }
        }
        Action::AdjustNameColumn(delta) => {
            state.name_column_offset = state.name_column_offset.saturating_add(delta);
        }
        Action::CycleMaskMode => {
            state.mask_mode = state.mask_mode.next();
        }
        Action::Undo => {
            if let Some(prev) = state.undo_stack.undo(state.entries.clone()) {
                state.entries = prev;
                let max_idx = state.entries.len().saturating_sub(1);
                state.selected_index = state.selected_index.min(max_idx);
                state.status = Some(Status {
                    kind: StatusKind::Info,
                    text: "Undid last change.".to_string(),
                });
            } else {
                state.status = Some(Status {
                    kind: StatusKind::Info,
                    text: "Nothing to undo.".to_string(),
                });
            }
        }
        Action::Redo => {
            if let Some(next) = state.undo_stack.redo(state.entries.clone()) {
                state.entries = next;
                let max_idx = state.entries.len().saturating_sub(1);
                state.selected_index = state.selected_index.min(max_idx);
                state.status = Some(Status {
                    kind: StatusKind::Info,
                    text: "Redid change.".to_string(),
                });
            } else {
                state.status = Some(Status {
                    kind: StatusKind::Info,
                    text: "Nothing to redo.".to_string(),
                });
            }
        }
        Action::RestoreBackupSnapshot { entries } => {
            state.undo_stack.push(state.entries.clone());
            state.entries = entries;
            let max_idx = state.entries.len().saturating_sub(1);
            state.selected_index = state.selected_index.min(max_idx);
            state.filter.clear();
            state.mode = Mode::Browse;
            state.status = Some(Status {
                kind: StatusKind::Info,
                text: "Restored backup into working copy — press Ctrl+S to save.".to_string(),
            });
        }
        Action::RestoreBackupKey { key, value } => match value {
            Some((val, binary, raw_bytes)) => {
                if let Some(pos) = state.entries.iter().position(|e| e.key == key) {
                    if state.entries[pos].value != val
                        || state.entries[pos].binary != binary
                        || state.entries[pos].raw_bytes != raw_bytes
                    {
                        state.undo_stack.push(state.entries.clone());
                        state.entries[pos].value = val;
                        state.entries[pos].binary = binary;
                        state.entries[pos].raw_bytes = raw_bytes;
                    }
                } else {
                    state.undo_stack.push(state.entries.clone());
                    let already_claimed = state
                        .entries
                        .iter()
                        .any(|e| e.original_key.as_deref() == Some(key.as_str()));
                    let original_key = (!already_claimed
                        && state.original.iter().any(|o| o.key == key))
                    .then(|| key.clone());
                    state.entries.push(Entry {
                        id: new_entry_id(),
                        key: key.clone(),
                        value: val,
                        original_key,
                        binary,
                        raw_bytes,
                    });
                    state.entries.sort_by(|a, b| a.key.cmp(&b.key));
                }
                state.status = Some(Status {
                    kind: StatusKind::Info,
                    text: format!("Staged key \"{key}\" from backup — press Ctrl+S to save."),
                });
            }
            None => {
                let before_len = state.entries.len();
                if state.entries.iter().any(|e| e.key == key) {
                    state.undo_stack.push(state.entries.clone());
                    state.entries.retain(|e| e.key != key);
                }
                if state.entries.len() != before_len {
                    let max_idx = state.entries.len().saturating_sub(1);
                    state.selected_index = state.selected_index.min(max_idx);
                }
                state.status = Some(Status {
                    kind: StatusKind::Info,
                    text: format!(
                        "Staged removal of \"{key}\" from backup — press Ctrl+S to save."
                    ),
                });
            }
        },
        Action::ImportEntries { entries } => {
            let prev = state.entries.clone();
            let mut next = state.entries.clone();
            let mut added = 0usize;
            let mut updated = 0usize;

            for imp in entries {
                if let Some(pos) = next.iter().position(|e| e.key == imp.key) {
                    if next[pos].value != imp.value
                        || next[pos].binary != imp.binary
                        || next[pos].raw_bytes != imp.raw_bytes
                    {
                        next[pos].value = imp.value;
                        next[pos].binary = imp.binary;
                        next[pos].raw_bytes = imp.raw_bytes;
                        updated += 1;
                    }
                } else {
                    let already_claimed = next
                        .iter()
                        .any(|e| e.original_key.as_deref() == Some(imp.key.as_str()));
                    let original_key = (!already_claimed
                        && state.original.iter().any(|o| o.key == imp.key))
                    .then(|| imp.key.clone());
                    next.push(Entry {
                        id: new_entry_id(),
                        key: imp.key,
                        value: imp.value,
                        original_key,
                        binary: imp.binary,
                        raw_bytes: imp.raw_bytes,
                    });
                    added += 1;
                }
            }

            if added > 0 || updated > 0 {
                next.sort_by(|a, b| a.key.cmp(&b.key));
                state.undo_stack.push(prev);
                state.entries = next;
                state.filter.clear();
                let max_idx = state.entries.len().saturating_sub(1);
                state.selected_index = state.selected_index.min(max_idx);
                state.mode = Mode::Browse;
                let summary = match (added, updated) {
                    (a, 0) => format!("{a} added"),
                    (0, u) => format!("{u} updated"),
                    (a, u) => format!("{a} added, {u} updated"),
                };
                state.status = Some(Status {
                    kind: StatusKind::Info,
                    text: format!("Imported {summary} — press Ctrl+S to save."),
                });
            } else {
                state.mode = Mode::Browse;
                state.status = Some(Status {
                    kind: StatusKind::Info,
                    text: "Import matched current secret — no changes applied.".to_string(),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_loaded() -> LoadedSecret {
        LoadedSecret {
            name: "my-secret".to_string(),
            namespace: "default".to_string(),
            secret_type: "Opaque".to_string(),
            resource_version: Some("10".to_string()),
            entries: vec![
                Entry {
                    id: "e1".to_string(),
                    key: "A".to_string(),
                    value: "1".to_string(),
                    original_key: Some("A".to_string()),
                    binary: false,
                    raw_bytes: None,
                },
                Entry {
                    id: "e2".to_string(),
                    key: "B".to_string(),
                    value: "2".to_string(),
                    original_key: Some("B".to_string()),
                    binary: false,
                    raw_bytes: None,
                },
            ],
        }
    }

    #[test]
    fn loaded_secret_and_edit_commit_flow() {
        let mut state = AppState::default();
        reduce(
            &mut state,
            Action::LoadedSecret {
                loaded: sample_loaded(),
                focus_list: true,
            },
        );
        assert_eq!(state.focus_zone, FocusZone::List);
        assert_eq!(state.entries.len(), 2);

        reduce(
            &mut state,
            Action::CommitValue {
                entry_id: "e1".to_string(),
                value: "one".to_string(),
            },
        );
        assert_eq!(state.entries[0].value, "one");
        assert_eq!(state.original[0].value, "1");

        reduce(&mut state, Action::AddEntry);
        assert_eq!(state.entries.len(), 3);
        assert_eq!(state.selected_index, 2);
        let added_id = state.entries[2].id.clone();
        assert_eq!(
            state.mode,
            Mode::EditName {
                entry_id: added_id.clone()
            }
        );

        reduce(
            &mut state,
            Action::CommitName {
                entry_id: added_id,
                key: "  ".to_string(),
            },
        );
        reduce(
            &mut state,
            Action::SavedOk {
                resource_version: Some("11".to_string()),
            },
        );
        // Blank key is filtered on save, remaining entries promoted
        assert_eq!(state.entries.len(), 2);
        assert_eq!(state.original.len(), 2);
        assert_eq!(state.resource_version.as_deref(), Some("11"));
        assert_eq!(
            state.status,
            Some(Status {
                kind: StatusKind::Success,
                text: "Saved changes to the cluster.".to_string(),
            })
        );
    }

    #[test]
    fn toolbar_and_list_navigation_clamp_to_bounds() {
        let mut state = AppState::default();
        reduce(&mut state, Action::ToolbarMove(-5));
        assert_eq!(state.toolbar_index, 0);
        reduce(&mut state, Action::ToolbarMove(99));
        assert_eq!(state.toolbar_index, TOOLBAR_CONTROLS.len() - 1);

        reduce(
            &mut state,
            Action::ListMove {
                delta: 3,
                count: None,
            },
        );
        assert_eq!(state.selected_index, 0);

        reduce(
            &mut state,
            Action::LoadedSecret {
                loaded: sample_loaded(),
                focus_list: false,
            },
        );
        assert_eq!(state.focus_zone, FocusZone::Toolbar);
        reduce(
            &mut state,
            Action::ListMove {
                delta: 5,
                count: None,
            },
        );
        assert_eq!(state.focus_zone, FocusZone::List);
        assert_eq!(state.selected_index, 1);
    }

    #[test]
    fn restart_progress_and_reset_edits() {
        let mut state = AppState::default();
        reduce(
            &mut state,
            Action::LoadedSecret {
                loaded: sample_loaded(),
                focus_list: true,
            },
        );
        reduce(&mut state, Action::DeleteEntry("e1".to_string()));
        assert_eq!(state.entries.len(), 1);
        reduce(&mut state, Action::ResetEdits);
        assert_eq!(state.entries.len(), 2);

        reduce(
            &mut state,
            Action::ShowRestartProgress(vec!["api".to_string(), "worker".to_string()]),
        );
        reduce(
            &mut state,
            Action::UpdateRestartItem {
                name: "api".to_string(),
                status: RestartStatus::Done,
            },
        );
        if let Mode::RestartProgress { items } = &state.mode {
            assert_eq!(items[0].status, RestartStatus::Done);
            assert_eq!(items[1].status, RestartStatus::Pending);
        } else {
            panic!("expected RestartProgress mode");
        }
    }

    #[test]
    fn restore_backup_snapshot_and_key_stage_into_working_copy() {
        let mut state = AppState::default();
        reduce(
            &mut state,
            Action::LoadedSecret {
                loaded: sample_loaded(),
                focus_list: true,
            },
        );
        reduce(&mut state, Action::OpenBackupModal);
        assert_eq!(state.mode, Mode::BackupModal);

        // Single-key update existing key A
        reduce(
            &mut state,
            Action::RestoreBackupKey {
                key: "A".to_string(),
                value: Some(("restored_1".to_string(), false, None)),
            },
        );
        assert_eq!(
            state.entries.iter().find(|e| e.key == "A").unwrap().value,
            "restored_1"
        );
        assert_eq!(state.original[0].value, "1");
        assert_eq!(state.mode, Mode::BackupModal);

        // Single-key add missing key C
        reduce(
            &mut state,
            Action::RestoreBackupKey {
                key: "C".to_string(),
                value: Some(("3".to_string(), false, None)),
            },
        );
        let c_entry = state.entries.iter().find(|e| e.key == "C").unwrap();
        assert_eq!(c_entry.value, "3");
        assert_eq!(c_entry.original_key, None);

        // Single-key remove key B
        reduce(
            &mut state,
            Action::RestoreBackupKey {
                key: "B".to_string(),
                value: None,
            },
        );
        assert!(state.entries.iter().all(|e| e.key != "B"));

        // Whole-secret restore replaces working copy and closes modal
        reduce(
            &mut state,
            Action::RestoreBackupSnapshot {
                entries: vec![Entry {
                    id: "snap1".to_string(),
                    key: "A".to_string(),
                    value: "old_a".to_string(),
                    original_key: Some("A".to_string()),
                    binary: false,
                    raw_bytes: None,
                }],
            },
        );
        assert_eq!(state.mode, Mode::Browse);
        assert_eq!(state.entries.len(), 1);
        assert_eq!(state.entries[0].value, "old_a");
        assert_eq!(state.original.len(), 2);

        // Reset still restores pristine cluster snapshot
        reduce(&mut state, Action::ResetEdits);
        assert_eq!(state.entries.len(), 2);
        assert_eq!(state.entries[0].value, "1");
    }

    #[test]
    fn list_undo_and_redo_cover_delete_add_rename_and_value_edit() {
        let mut state = AppState::default();
        reduce(
            &mut state,
            Action::LoadedSecret {
                loaded: sample_loaded(),
                focus_list: true,
            },
        );

        // 1. Delete e1 ("A")
        reduce(&mut state, Action::DeleteEntry("e1".to_string()));
        assert_eq!(state.entries.len(), 1);
        // Undo restores "A"
        reduce(&mut state, Action::Undo);
        assert_eq!(state.entries.len(), 2);
        assert_eq!(state.entries[0].key, "A");
        // Redo deletes "A" again
        reduce(&mut state, Action::Redo);
        assert_eq!(state.entries.len(), 1);
        // Undo restores "A"
        reduce(&mut state, Action::Undo);
        assert_eq!(state.entries.len(), 2);

        // 2. Rename "A" -> "ALPHA"
        reduce(
            &mut state,
            Action::CommitName {
                entry_id: "e1".to_string(),
                key: "ALPHA".to_string(),
            },
        );
        assert_eq!(state.entries[0].key, "ALPHA");
        reduce(&mut state, Action::Undo);
        assert_eq!(state.entries[0].key, "A");

        // 3. Add new entry and name it -> single undo removes it
        reduce(&mut state, Action::AddEntry);
        let new_id = state.entries.last().unwrap().id.clone();
        reduce(
            &mut state,
            Action::CommitName {
                entry_id: new_id,
                key: "C".to_string(),
            },
        );
        assert_eq!(state.entries.len(), 3);
        reduce(&mut state, Action::Undo);
        assert_eq!(state.entries.len(), 2);
        reduce(&mut state, Action::Redo);
        assert_eq!(state.entries.len(), 3);
    }

    #[test]
    fn import_entries_merges_preserves_absent_and_binary_and_uses_single_undo() {
        let mut state = AppState::default();
        reduce(
            &mut state,
            Action::LoadedSecret {
                loaded: LoadedSecret {
                    name: "my-secret".to_string(),
                    namespace: "default".to_string(),
                    secret_type: "Opaque".to_string(),
                    resource_version: Some("10".to_string()),
                    entries: vec![
                        Entry {
                            id: "e1".to_string(),
                            key: "A".to_string(),
                            value: "old".to_string(),
                            original_key: Some("A".to_string()),
                            binary: false,
                            raw_bytes: None,
                        },
                        Entry {
                            id: "e2".to_string(),
                            key: "BIN".to_string(),
                            value: "[binary: 3 bytes]".to_string(),
                            original_key: Some("BIN".to_string()),
                            binary: true,
                            raw_bytes: Some(vec![0, 1, 2]),
                        },
                        Entry {
                            id: "e3".to_string(),
                            key: "KEEP".to_string(),
                            value: "stay".to_string(),
                            original_key: Some("KEEP".to_string()),
                            binary: false,
                            raw_bytes: None,
                        },
                    ],
                },
                focus_list: true,
            },
        );
        // Set a filter and delete a key then undo so redo stack is non-empty
        reduce(&mut state, Action::SetFilter("K".to_string()));
        reduce(&mut state, Action::DeleteEntry("e3".to_string()));
        reduce(&mut state, Action::Undo);
        assert!(state.undo_stack.can_redo());

        // Now import updating A, adding C, and restoring original_key on nothing new.
        // BIN and KEEP are absent and must be preserved.
        reduce(&mut state, Action::OpenImportModal);
        reduce(
            &mut state,
            Action::ImportEntries {
                entries: vec![
                    Entry {
                        id: "imp1".to_string(),
                        key: "A".to_string(),
                        value: "new".to_string(),
                        original_key: None,
                        binary: false,
                        raw_bytes: None,
                    },
                    Entry {
                        id: "imp2".to_string(),
                        key: "C".to_string(),
                        value: "three".to_string(),
                        original_key: None,
                        binary: false,
                        raw_bytes: None,
                    },
                ],
            },
        );

        assert_eq!(state.mode, Mode::Browse);
        assert!(state.filter.is_empty());
        assert!(
            !state.undo_stack.can_redo(),
            "changing import clears redo stack"
        );
        assert_eq!(
            state
                .entries
                .iter()
                .map(|e| e.key.as_str())
                .collect::<Vec<_>>(),
            vec!["A", "BIN", "C", "KEEP"]
        );
        // Updated entry preserves id & original_key
        let a = state.entries.iter().find(|e| e.key == "A").unwrap();
        assert_eq!(a.id, "e1");
        assert_eq!(a.original_key.as_deref(), Some("A"));
        assert_eq!(a.value, "new");
        // Binary entry preserved untouched
        let bin = state.entries.iter().find(|e| e.key == "BIN").unwrap();
        assert!(bin.binary);
        assert_eq!(bin.raw_bytes.as_deref(), Some(&[0u8, 1, 2][..]));
        // Added entry has original_key == None since C not in original
        let c = state.entries.iter().find(|e| e.key == "C").unwrap();
        assert_eq!(c.original_key, None);
        assert_eq!(
            state.status.as_ref().unwrap().text,
            "Imported 1 added, 1 updated — press Ctrl+S to save."
        );

        // Single undo reverts entire merge
        reduce(&mut state, Action::Undo);
        assert_eq!(state.entries.len(), 3);
        assert_eq!(
            state.entries.iter().find(|e| e.key == "A").unwrap().value,
            "old"
        );
        assert!(state.entries.iter().all(|e| e.key != "C"));

        // Single redo re-applies entire merge
        reduce(&mut state, Action::Redo);
        assert_eq!(state.entries.len(), 4);
        assert_eq!(
            state.entries.iter().find(|e| e.key == "A").unwrap().value,
            "new"
        );
        assert!(state.entries.iter().any(|e| e.key == "C"));

        // Re-importing identical values is a no-op: does not push undo or clear redo
        reduce(&mut state, Action::Undo);
        assert!(state.undo_stack.can_redo());
        reduce(&mut state, Action::SetFilter("A".to_string()));
        reduce(
            &mut state,
            Action::ImportEntries {
                entries: vec![Entry {
                    id: "noop".to_string(),
                    key: "A".to_string(),
                    value: "old".to_string(),
                    original_key: None,
                    binary: false,
                    raw_bytes: None,
                }],
            },
        );
        assert!(
            state.undo_stack.can_redo(),
            "no-op import preserves redo stack"
        );
        assert_eq!(state.filter, "A", "no-op import preserves filter");
        assert_eq!(
            state.status.as_ref().unwrap().text,
            "Import matched current secret — no changes applied."
        );
    }

    #[test]
    fn import_entries_relinks_original_key_for_previously_deleted_key() {
        let mut state = AppState::default();
        reduce(
            &mut state,
            Action::LoadedSecret {
                loaded: sample_loaded(),
                focus_list: true,
            },
        );
        reduce(&mut state, Action::DeleteEntry("e2".to_string()));
        assert!(state.entries.iter().all(|e| e.key != "B"));

        reduce(
            &mut state,
            Action::ImportEntries {
                entries: vec![Entry {
                    id: "imp_b".to_string(),
                    key: "B".to_string(),
                    value: "2_restored".to_string(),
                    original_key: None,
                    binary: false,
                    raw_bytes: None,
                }],
            },
        );
        let b = state.entries.iter().find(|e| e.key == "B").unwrap();
        assert_eq!(b.original_key.as_deref(), Some("B"));
        assert_eq!(b.value, "2_restored");
    }
}
