use crate::k8s::secrets::{blank_entry, clone_entries};
use crate::k8s::types::{ContextInfo, Entry, LoadedSecret, SecretRef};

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
}

/// Toolbar controls, left to right.
pub const TOOLBAR_CONTROLS: [ToolbarControl; 7] = [
    ToolbarControl::Context,
    ToolbarControl::Namespace,
    ToolbarControl::Secret,
    ToolbarControl::Reload,
    ToolbarControl::Reset,
    ToolbarControl::Save,
    ToolbarControl::Restart,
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
    LoadSecrets { namespace: String },
    LoadSecret { namespace: String, name: String },
    Save,
    Restart,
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

/// Overlay / editing state machine. Only the active mode consumes input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Browse,
    Filter,
    Select { which: SelectKind },
    EditName { entry_id: String },
    EditValue { entry_id: String },
    ValueModal { entry_id: String, sub: ModalSub },
    ConfirmSave,
    ConfirmDiscard { pending: PendingAction },
    AuthError { message: String, retry: RetryAction },
    RestartProgress { items: Vec<RestartItem> },
    ThemeSelect,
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
    SetViewportRows(usize),
    OpenSelect(SelectKind),
    OpenThemeSelect,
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
        Action::SetViewportRows(rows) => {
            state.viewport_rows = rows.max(1);
        }
        Action::OpenSelect(which) => {
            state.mode = Mode::Select { which };
        }
        Action::OpenThemeSelect => {
            state.mode = Mode::ThemeSelect;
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
            if let Some(entry) = state.entries.iter_mut().find(|e| e.id == entry_id) {
                entry.key = key;
            }
            state.mode = Mode::Browse;
        }
        Action::CommitValue { entry_id, value } => {
            if let Some(entry) = state.entries.iter_mut().find(|e| e.id == entry_id) {
                entry.value = value;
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
            let entry = blank_entry();
            let entry_id = entry.id.clone();
            state.entries.push(entry);
            state.selected_index = state.entries.len() - 1;
            state.focus_zone = FocusZone::List;
            state.mode = Mode::EditName { entry_id };
        }
        Action::DeleteEntry(entry_id) => {
            if let Some(pos) = state.entries.iter().position(|e| e.id == entry_id) {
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
            state.name_column_offset += delta;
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
                },
                Entry {
                    id: "e2".to_string(),
                    key: "B".to_string(),
                    value: "2".to_string(),
                    original_key: Some("B".to_string()),
                    binary: false,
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
}
