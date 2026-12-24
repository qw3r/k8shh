use std::io::{self, Stdout};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crossterm::event::{
    DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture, Event,
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, KeyboardEnhancementFlags, MouseEvent,
    MouseEventKind, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags, poll, read,
};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
    supports_keyboard_enhancement,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};
use ratatui::{Frame, Terminal};
use tokio::sync::{Mutex, mpsc};

use crate::components::action_menu::{
    ActionMenuState, group_index, menu_items, render_action_menu, search_items, subgroup_for_key,
};
use crate::components::backup_modal::{BackupModalAction, BackupModalState, render_backup_modal};
use crate::components::diff_confirm_modal::render_diff_confirm_modal;
use crate::components::edit_confirm_modal::{EditConfirmButton, render_edit_confirm_modal};
use crate::components::export_modal::{ExportModalAction, ExportModalState, render_export_modal};
use crate::components::filter_bar::{FilterBarProps, render_filter_bar};
use crate::components::help_modal::render_help_modal;
use crate::components::import_modal::{ImportModalAction, ImportModalState, render_import_modal};
use crate::components::key_diff_modal::render_key_diff_modal;
use crate::components::secret_list::render_secret_list;
use crate::components::secret_row::EditingField;
use crate::components::select_list::{
    SelectAction, SelectItem, SelectListState, render_select_list,
};
use crate::components::status_bar::render_status_bar;
use crate::components::text_field::{TextFieldAction, TextFieldState};
use crate::components::titled_box::render_titled_box;
use crate::components::toolbar::render_toolbar;
use crate::components::value_editor_modal::{
    ValueModalAction, ValueModalState, render_value_editor_modal,
};
use crate::k8s::backups::{materialize_snapshot_entries, parse_backup_json};
use crate::k8s::client::{K8sClient, describe_error, is_auth_error};
use crate::k8s::secrets::{
    build_merge_patch_with_rv, compute_changes, find_duplicate_keys, is_dirty,
};
use crate::k8s::types::{BackupScope, ContextInfo, Entry, LoadedSecret, SecretRef};
use crate::state::config::{load_config, save_theme_name};
use crate::state::persistence::{
    LastSelection, PerContextSelection, get_per_context_selection, load_last_selection,
    save_last_selection,
};
use crate::state::store::{
    Action, ActionMenuGroup, AppState, EditExitTarget, FocusZone, ModalSub, Mode, PendingAction,
    RestartItem, RestartStatus, RetryAction, SelectKind, Status, StatusKind, TOOLBAR_CONTROLS,
    ToolbarControl, reduce,
};
use crate::theme::{THEME_NAMES, Theme, apply_theme, resolve_theme};
use crate::util::clipboard::copy_osc52;
use crate::util::json::is_json;
use crate::util::mask::MaskMode;

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const SCAN_W: usize = 7; // ░▒▓█▓▒░

#[derive(Debug, Clone)]
pub struct K8sErr {
    pub message: String,
    pub is_auth: bool,
}

impl K8sErr {
    fn from_anyhow(err: &anyhow::Error) -> Self {
        Self {
            message: describe_error(err),
            is_auth: is_auth_error(err),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum AuthErrorButton {
    #[default]
    SignIn,
    Retry,
    Cancel,
}

impl AuthErrorButton {
    fn next(self) -> Self {
        match self {
            Self::SignIn => Self::Retry,
            Self::Retry => Self::Cancel,
            Self::Cancel => Self::SignIn,
        }
    }

    fn prev(self) -> Self {
        match self {
            Self::SignIn => Self::Cancel,
            Self::Retry => Self::SignIn,
            Self::Cancel => Self::Retry,
        }
    }
}

pub enum AppEvent {
    InitDone {
        client: Arc<Mutex<K8sClient>>,
        contexts: Vec<ContextInfo>,
        current_context: Option<String>,
        current_namespace: Option<String>,
        remembered_secret: Option<String>,
        context_error: Option<K8sErr>,
    },
    InitError(String),
    NamespacesLoaded(Result<Vec<String>, K8sErr>),
    SecretsLoaded {
        namespace: String,
        result: Result<Vec<SecretRef>, K8sErr>,
    },
    SecretLoaded {
        generation: u64,
        namespace: String,
        name: String,
        focus_list: bool,
        result: Result<LoadedSecret, K8sErr>,
    },
    ContextSwitched {
        name: String,
        default_ns: Option<String>,
        remembered: Option<PerContextSelection>,
        result: Result<(), String>,
    },
    SaveCompleted {
        result: Result<(LoadedSecret, String), K8sErr>,
    },
    RestartDeploymentsFound {
        namespace: String,
        secret: String,
        result: Result<Vec<String>, K8sErr>,
    },
    RestartItemProgress {
        name: String,
        status: RestartStatus,
    },
    RestartFinished,
    BackupsLoaded {
        namespace: String,
        secret: String,
        scope: BackupScope,
        result: Result<Option<Vec<u8>>, K8sErr>,
    },
}

pub struct App {
    pub state: AppState,
    pub theme: Theme,
    pub theme_name: String,
    mock: bool,
    client: Option<Arc<Mutex<K8sClient>>>,
    tx: mpsc::UnboundedSender<AppEvent>,
    rx: mpsc::UnboundedReceiver<AppEvent>,
    should_quit: bool,
    ball_tick: usize,
    restart_tick: usize,
    status_deadline: Option<Instant>,
    text_field: Option<TextFieldState>,
    select_state: Option<SelectListState>,
    value_modal: Option<ValueModalState>,
    backup_modal: Option<BackupModalState>,
    export_modal: Option<ExportModalState>,
    import_modal: Option<ImportModalState>,
    confirm_save_scroll: usize,
    confirm_save_preview_scroll: usize,
    confirm_save_focus_preview: bool,
    key_diff_scroll: usize,
    help_scroll: usize,
    action_menu: ActionMenuState,
    auth_error_focus: AuthErrorButton,
    edit_confirm_focus: EditConfirmButton,
    edit_confirm_scroll: usize,
    needs_clear: bool,
    loading_ops: usize,
    load_generation: u64,
}

impl App {
    pub fn new() -> Self {
        Self::new_with_mock(false)
    }

    pub fn new_with_mock(mock: bool) -> Self {
        let cfg = load_config();
        let (canonical_theme, theme) = resolve_theme(cfg.theme.as_deref());
        let (tx, rx) = mpsc::unbounded_channel();

        let state = AppState {
            loading: true,
            loading_message: Some(if mock {
                "Loading mock cluster…".to_string()
            } else {
                "Loading kubeconfig…".to_string()
            }),
            mask_mode: if cfg.mask_values {
                MaskMode::HideAll
            } else {
                MaskMode::Smart
            },
            ..AppState::default()
        };

        Self {
            state,
            theme,
            theme_name: canonical_theme.to_string(),
            mock,
            client: None,
            tx,
            rx,
            should_quit: false,
            ball_tick: 0,
            restart_tick: 0,
            status_deadline: None,
            text_field: None,
            select_state: None,
            value_modal: None,
            backup_modal: None,
            export_modal: None,
            import_modal: None,
            confirm_save_scroll: 0,
            confirm_save_preview_scroll: 0,
            confirm_save_focus_preview: false,
            key_diff_scroll: 0,
            help_scroll: 0,
            action_menu: ActionMenuState::default(),
            auth_error_focus: AuthErrorButton::SignIn,
            edit_confirm_focus: EditConfirmButton::Keep,
            edit_confirm_scroll: 0,
            needs_clear: false,
            loading_ops: 1,
            load_generation: 0,
        }
    }

    /// Construct an `App` backed by `MockK8sClient` and synchronously load its
    /// initial context, namespace, secrets, and `storefront` secret (for E2E tests).
    pub async fn new_mock_ready() -> Self {
        let mut app = Self::new_with_mock(true);
        app.spawn_init();
        app.drain_events_until_idle(Duration::from_millis(200))
            .await;
        app
    }

    /// Process any queued async `AppEvent`s until the app is no longer loading
    /// (or until `timeout` elapses). Useful in headless E2E tests.
    pub async fn drain_events_until_idle(&mut self, timeout: Duration) {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            while let Ok(ev) = self.rx.try_recv() {
                self.handle_event(ev);
            }
            if !self.state.loading {
                break;
            }
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                break;
            }
            match tokio::time::timeout(remaining, self.rx.recv()).await {
                Ok(Some(ev)) => self.handle_event(ev),
                _ => break,
            }
        }
    }

    /// Whether the app has requested exit (`Ctrl+Q` / `Ctrl+C`).
    pub fn should_quit(&self) -> bool {
        self.should_quit
    }

    /// Headless entry point for sending a key event in E2E / fuzz tests.
    pub fn send_key(&mut self, key: KeyEvent, term_size: (u16, u16)) {
        self.handle_key_inner(key, None, term_size);
    }

    /// Headless entry point for sending a bracketed paste event in E2E / fuzz tests.
    pub fn send_paste(&mut self, text: &str) {
        self.handle_paste(text);
    }

    /// Headless entry point for sending a mouse event in E2E / fuzz tests.
    pub fn send_mouse(&mut self, mouse: MouseEvent) {
        self.handle_mouse(mouse);
    }

    /// Draw the current UI state into any Ratatui `Frame` (including `TestBackend`).
    pub fn draw_frame(&mut self, frame: &mut Frame) {
        self.render(frame);
    }

    /// Current scroll offset of the Help modal (for testing).
    pub fn help_scroll(&self) -> usize {
        self.help_scroll
    }

    fn dispatch(&mut self, action: Action) {
        let track_status = matches!(
            &action,
            Action::SetStatus(Some(_))
                | Action::SavedOk { .. }
                | Action::ResetEdits
                | Action::ImportEntries { .. }
        );
        let clear_status = matches!(&action, Action::SetStatus(None));

        reduce(&mut self.state, action);

        if clear_status {
            self.status_deadline = None;
        } else if track_status && let Some(st) = &self.state.status {
            if st.kind == StatusKind::Error {
                self.status_deadline = None;
            } else {
                self.status_deadline = Some(Instant::now() + Duration::from_secs(3));
            }
        }
    }

    fn begin_loading(&mut self, message: Option<String>) {
        self.loading_ops = self.loading_ops.saturating_add(1);
        let msg = message.or_else(|| self.state.loading_message.clone());
        self.dispatch(Action::SetLoading {
            loading: true,
            message: msg,
        });
    }

    fn end_loading(&mut self) {
        self.loading_ops = self.loading_ops.saturating_sub(1);
        if self.loading_ops == 0 {
            self.dispatch(Action::SetLoading {
                loading: false,
                message: None,
            });
        }
    }

    fn next_load_generation(&mut self) -> u64 {
        self.load_generation = self.load_generation.wrapping_add(1);
        self.load_generation
    }

    fn set_error(&mut self, msg: impl Into<String>) {
        self.dispatch(Action::SetStatus(Some(Status {
            kind: StatusKind::Error,
            text: msg.into(),
        })));
    }

    fn set_info(&mut self, msg: impl Into<String>) {
        self.dispatch(Action::SetStatus(Some(Status {
            kind: StatusKind::Info,
            text: msg.into(),
        })));
    }

    fn set_auth_or_error(&mut self, err: K8sErr, retry: RetryAction) {
        if err.is_auth {
            self.auth_error_focus = AuthErrorButton::SignIn;
            self.needs_clear = true;
            self.dispatch(Action::ShowAuthError {
                message: err.message,
                retry,
            });
        } else {
            self.set_error(err.message);
        }
    }

    fn spawn_init(&self) {
        let tx = self.tx.clone();
        let mock = self.mock;
        tokio::spawn(async move {
            if mock {
                let client = K8sClient::new_mock();
                let contexts = client.list_contexts();
                let context = Some(client.get_current_context().to_string());
                let ns = context
                    .as_deref()
                    .and_then(|c| client.get_context_namespace(c));
                let initial_secret = Some("storefront".to_string());
                let _ = tx.send(AppEvent::InitDone {
                    client: Arc::new(Mutex::new(client)),
                    contexts,
                    current_context: context,
                    current_namespace: ns,
                    remembered_secret: initial_secret,
                    context_error: None,
                });
                return;
            }

            let mut client = match K8sClient::new() {
                Ok(c) => c,
                Err(e) => {
                    let _ = tx.send(AppEvent::InitError(describe_error(&e)));
                    return;
                }
            };
            let contexts = client.list_contexts();
            let last = load_last_selection();
            let kube_current = {
                let c = client.get_current_context();
                if c.is_empty() {
                    None
                } else {
                    Some(c.to_string())
                }
            };

            let mut context = kube_current.clone();
            if let Some(last_ctx) = last.as_ref().and_then(|l| l.context.as_ref())
                && contexts.iter().any(|c| &c.name == last_ctx)
            {
                context = Some(last_ctx.clone());
            }

            let remembered_ns = match (&last, &context) {
                (Some(l), Some(ctx)) if l.context.as_deref() == Some(ctx.as_str()) => {
                    l.namespace.clone()
                }
                _ => None,
            };
            let ns = remembered_ns.or_else(|| {
                context
                    .as_deref()
                    .and_then(|c| client.get_context_namespace(c))
            });
            let remembered_secret = match (&last, &context, &ns) {
                (Some(l), Some(ctx), Some(n))
                    if l.context.as_deref() == Some(ctx.as_str())
                        && l.namespace.as_deref() == Some(n.as_str()) =>
                {
                    l.secret.clone()
                }
                _ => None,
            };

            let context_error = if let Some(ctx) = &context {
                client
                    .set_context(ctx)
                    .await
                    .err()
                    .map(|e| K8sErr::from_anyhow(&e))
            } else {
                None
            };

            let _ = tx.send(AppEvent::InitDone {
                client: Arc::new(Mutex::new(client)),
                contexts,
                current_context: context,
                current_namespace: ns,
                remembered_secret,
                context_error,
            });
        });
    }

    fn spawn_load_namespaces(&mut self) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let current_ctx = self.state.current_context.clone();
        self.begin_loading(None);
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let mut guard = client.lock().await;
            if !guard.is_connected()
                && let Some(ctx) = current_ctx.as_deref()
                && let Err(e) = guard.set_context(ctx).await
            {
                let _ = tx.send(AppEvent::NamespacesLoaded(Err(K8sErr::from_anyhow(&e))));
                return;
            }
            let res = guard
                .list_namespaces()
                .await
                .map_err(|e| K8sErr::from_anyhow(&e));
            let _ = tx.send(AppEvent::NamespacesLoaded(res));
        });
    }

    fn spawn_load_secrets(&mut self, namespace: String) {
        let Some(client) = self.client.clone() else {
            return;
        };
        self.begin_loading(None);
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let guard = client.lock().await;
            let res = guard
                .list_secrets(&namespace)
                .await
                .map_err(|e| K8sErr::from_anyhow(&e));
            let _ = tx.send(AppEvent::SecretsLoaded {
                namespace,
                result: res,
            });
        });
    }

    fn spawn_load_secret(&mut self, namespace: String, name: String, focus_list: bool) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let generation = self.next_load_generation();
        self.begin_loading(None);
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let guard = client.lock().await;
            let res = guard
                .read_secret(&namespace, &name)
                .await
                .map_err(|e| K8sErr::from_anyhow(&e));
            let _ = tx.send(AppEvent::SecretLoaded {
                generation,
                namespace,
                name,
                focus_list,
                result: res,
            });
        });
    }

    fn perform_reload(&mut self) {
        if let (Some(ns), Some(sec)) = (
            self.state.current_namespace.clone(),
            self.state.current_secret.clone(),
        ) {
            self.spawn_load_secret(ns, sec, true);
        }
    }

    fn perform_select_context(&mut self, name: String) {
        let Some(client) = self.client.clone() else {
            return;
        };
        self.begin_loading(None);
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let mut guard = client.lock().await;
            match guard.set_context(&name).await {
                Ok(()) => {
                    let default_ns = guard.get_context_namespace(&name);
                    let remembered = get_per_context_selection(&name);
                    let _ = tx.send(AppEvent::ContextSwitched {
                        name,
                        default_ns,
                        remembered,
                        result: Ok(()),
                    });
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::ContextSwitched {
                        name,
                        default_ns: None,
                        remembered: None,
                        result: Err(describe_error(&e)),
                    });
                }
            }
        });
    }

    fn perform_select_namespace(&mut self, name: String) {
        self.next_load_generation();
        self.dispatch(Action::SetCurrentNamespace(Some(name.clone())));
        self.dispatch(Action::ClearSecret);
        self.dispatch(Action::SetSecrets(Vec::new()));
        self.spawn_load_secrets(name);
    }

    fn perform_select_secret(&mut self, name: String) {
        if let Some(ns) = self.state.current_namespace.clone() {
            self.spawn_load_secret(ns, name, true);
        }
    }

    fn perform_save(&mut self, restart: bool) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let (Some(namespace), Some(secret)) = (
            self.state.current_namespace.clone(),
            self.state.current_secret.clone(),
        ) else {
            return;
        };
        let patch = build_merge_patch_with_rv(
            &self.state.original,
            &self.state.entries,
            self.state.resource_version.as_deref(),
        );
        self.begin_loading(Some("Saving changes…".to_string()));
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let mut guard = client.lock().await;
            if let Err(e) = guard.patch_secret(&namespace, &secret, &patch).await {
                let _ = tx.send(AppEvent::SaveCompleted {
                    result: Err(K8sErr::from_anyhow(&e)),
                });
                return;
            }
            let mut note = String::new();
            if restart {
                match guard
                    .restart_deployments_using_secret(&namespace, &secret, |_, _| {})
                    .await
                {
                    Ok(names) => {
                        note = if names.is_empty() {
                            " No dependent deployments.".to_string()
                        } else {
                            format!(" Restarted {} deployment(s).", names.len())
                        };
                    }
                    Err(e) => {
                        note = format!(" (restart failed: {})", describe_error(&e));
                    }
                }
            }
            let res = guard
                .read_secret(&namespace, &secret)
                .await
                .map(|loaded| (loaded, note))
                .map_err(|e| K8sErr::from_anyhow(&e));
            let _ = tx.send(AppEvent::SaveCompleted { result: res });
        });
    }

    fn perform_restart(&mut self) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let (Some(namespace), Some(secret)) = (
            self.state.current_namespace.clone(),
            self.state.current_secret.clone(),
        ) else {
            self.set_info("No secret loaded.");
            return;
        };
        self.begin_loading(Some("Finding deployments…".to_string()));
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let guard = client.lock().await;
            let res = guard
                .find_deployments_using_secret(&namespace, &secret)
                .await
                .map_err(|e| K8sErr::from_anyhow(&e));
            let _ = tx.send(AppEvent::RestartDeploymentsFound {
                namespace,
                secret,
                result: res,
            });
        });
    }

    fn perform_open_backups(&mut self, scope: BackupScope) {
        let (Some(namespace), Some(secret)) = (
            self.state.current_namespace.clone(),
            self.state.current_secret.clone(),
        ) else {
            self.set_info("No secret loaded.");
            return;
        };
        self.spawn_load_backups(namespace, secret, scope);
    }

    fn spawn_load_backups(&mut self, namespace: String, secret: String, scope: BackupScope) {
        let Some(client) = self.client.clone() else {
            return;
        };
        self.begin_loading(Some("Loading backups…".to_string()));
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let guard = client.lock().await;
            let res = guard
                .read_secret_backups(&namespace, &secret)
                .await
                .map_err(|e| K8sErr::from_anyhow(&e));
            let _ = tx.send(AppEvent::BackupsLoaded {
                namespace,
                secret,
                scope,
                result: res,
            });
        });
    }

    fn handle_event(&mut self, ev: AppEvent) {
        match ev {
            AppEvent::InitDone {
                client,
                contexts,
                current_context,
                current_namespace,
                remembered_secret,
                context_error,
            } => {
                self.client = Some(client);
                self.end_loading();
                self.dispatch(Action::SetContexts {
                    contexts,
                    current: current_context.clone(),
                });
                if current_context.is_none() {
                    if self.state.contexts.is_empty() {
                        self.set_info("No contexts found in kubeconfig.");
                    } else {
                        // No previous selection yet — prompt for a context right away.
                        self.open_select(SelectKind::Context);
                    }
                    return;
                }
                if let Some(ns) = &current_namespace {
                    self.dispatch(Action::SetCurrentNamespace(Some(ns.clone())));
                }
                let ctrl = if current_namespace.is_some() {
                    ToolbarControl::Secret
                } else {
                    ToolbarControl::Namespace
                };
                if let Some(idx) = TOOLBAR_CONTROLS.iter().position(|&c| c == ctrl) {
                    self.dispatch(Action::SetToolbarIndex(idx));
                }
                if let Some(err) = context_error {
                    self.set_auth_or_error(err, RetryAction::LoadNamespaces);
                    return;
                }
                self.spawn_load_namespaces();
                if let Some(ns) = current_namespace {
                    self.spawn_load_secrets(ns.clone());
                    if let Some(sec) = remembered_secret {
                        self.spawn_load_secret(ns, sec, false);
                    }
                }
            }
            AppEvent::InitError(msg) => {
                self.end_loading();
                self.set_error(msg);
            }
            AppEvent::NamespacesLoaded(res) => {
                self.end_loading();
                match res {
                    Ok(namespaces) => self.dispatch(Action::SetNamespaces(namespaces)),
                    Err(err) => self.set_auth_or_error(err, RetryAction::LoadNamespaces),
                }
            }
            AppEvent::SecretsLoaded { namespace, result } => {
                self.end_loading();
                match result {
                    Ok(secrets) => self.dispatch(Action::SetSecrets(secrets)),
                    Err(err) => self.set_auth_or_error(err, RetryAction::LoadSecrets { namespace }),
                }
            }
            AppEvent::SecretLoaded {
                generation,
                namespace,
                name,
                focus_list,
                result,
            } => {
                self.end_loading();
                if generation != self.load_generation {
                    return;
                }
                match result {
                    Ok(loaded) => {
                        let ctx = self.state.current_context.clone();
                        self.dispatch(Action::LoadedSecret { loaded, focus_list });
                        self.dispatch(Action::SetStatus(None));
                        if !self.mock {
                            save_last_selection(&LastSelection {
                                context: ctx,
                                namespace: Some(namespace),
                                secret: Some(name),
                                per_context: None,
                            });
                        }
                    }
                    Err(err) => {
                        self.set_auth_or_error(err, RetryAction::LoadSecret { namespace, name });
                    }
                }
            }
            AppEvent::ContextSwitched {
                name,
                default_ns,
                remembered,
                result,
            } => {
                self.end_loading();
                if let Err(msg) = result {
                    self.set_error(msg);
                    return;
                }
                self.next_load_generation();
                self.dispatch(Action::SetCurrentContext(name));
                self.dispatch(Action::ClearSecret);
                self.dispatch(Action::SetSecrets(Vec::new()));
                self.dispatch(Action::SetCurrentNamespace(default_ns.clone()));
                self.spawn_load_namespaces();
                if let Some(ns) = default_ns {
                    self.spawn_load_secrets(ns.clone());
                    if let Some(rem) = remembered
                        && rem.namespace == ns
                        && !rem.secret.is_empty()
                    {
                        self.spawn_load_secret(ns, rem.secret, false);
                    }
                }
            }
            AppEvent::SaveCompleted { result } => {
                self.end_loading();
                match result {
                    Ok((loaded, note)) => {
                        self.next_load_generation();
                        self.dispatch(Action::LoadedSecret {
                            loaded,
                            focus_list: true,
                        });
                        self.dispatch(Action::SetStatus(Some(Status {
                            kind: StatusKind::Success,
                            text: format!("Saved changes to the cluster.{note}"),
                        })));
                    }
                    Err(err) => self.set_auth_or_error(err, RetryAction::Save),
                }
            }
            AppEvent::RestartDeploymentsFound {
                namespace,
                secret,
                result,
            } => {
                self.end_loading();
                match result {
                    Ok(names) if names.is_empty() => {
                        self.set_info("No deployments reference this secret.");
                    }
                    Ok(names) => {
                        self.dispatch(Action::ShowRestartProgress(names));
                        if let Some(client) = self.client.clone() {
                            let tx = self.tx.clone();
                            tokio::spawn(async move {
                                let guard = client.lock().await;
                                let _ = guard
                                    .restart_deployments_using_secret(
                                        &namespace,
                                        &secret,
                                        |dep_name, status| {
                                            let _ = tx.send(AppEvent::RestartItemProgress {
                                                name: dep_name.to_string(),
                                                status,
                                            });
                                        },
                                    )
                                    .await;
                                let _ = tx.send(AppEvent::RestartFinished);
                            });
                        }
                    }
                    Err(err) => self.set_auth_or_error(err, RetryAction::Restart),
                }
            }
            AppEvent::RestartItemProgress { name, status } => {
                self.dispatch(Action::UpdateRestartItem { name, status });
            }
            AppEvent::RestartFinished => {}
            AppEvent::BackupsLoaded {
                namespace,
                secret,
                scope,
                result,
            } => {
                self.end_loading();
                match result {
                    Ok(None) => {
                        self.set_info(format!("No backup secret ({secret}-backup) found."));
                    }
                    Ok(Some(bytes)) => match parse_backup_json(&bytes) {
                        Ok(snapshots) => {
                            if snapshots.is_empty() {
                                self.set_info(format!("No backups stored in {secret}-backup."));
                            } else {
                                self.backup_modal =
                                    Some(BackupModalState::new(secret, snapshots, scope));
                                self.dispatch(Action::OpenBackupModal);
                            }
                        }
                        Err(e) => {
                            self.set_error(format!("Failed to parse BACKUP JSON: {e}"));
                        }
                    },
                    Err(err) => {
                        self.set_auth_or_error(
                            err,
                            RetryAction::LoadBackups {
                                namespace,
                                secret,
                                scope,
                            },
                        );
                    }
                }
            }
        }
    }

    fn dirty(&self) -> bool {
        is_dirty(&self.state.original, &self.state.entries)
    }

    fn filtered_entries(&self) -> Vec<&Entry> {
        let q = self.state.filter.trim().to_lowercase();
        if q.is_empty() {
            self.state.entries.iter().collect()
        } else {
            self.state
                .entries
                .iter()
                .filter(|e| {
                    e.key.to_lowercase().contains(&q)
                        || (self.state.mask_mode != MaskMode::HideAll
                            && crate::util::mask::mask_value_for_display(
                                &e.key,
                                &e.value,
                                self.state.mask_mode,
                            )
                            .to_lowercase()
                            .contains(&q))
                })
                .collect()
        }
    }

    fn selected_entry_id_and_binary(&self) -> Option<(String, bool, String)> {
        let filtered = self.filtered_entries();
        if filtered.is_empty() {
            return None;
        }
        let idx = self.state.selected_index.min(filtered.len() - 1);
        let e = filtered[idx];
        Some((e.id.clone(), e.binary, e.value.clone()))
    }

    fn handle_save(&mut self) {
        if self.state.current_secret.is_none() {
            self.set_info("No secret loaded.");
            return;
        }
        if self.state.entries.iter().any(|e| e.key.trim().is_empty()) {
            self.set_error("Every entry needs a name.");
            return;
        }
        let dups = find_duplicate_keys(&self.state.entries);
        if !dups.is_empty() {
            self.set_error(format!("Duplicate keys: {}", dups.join(", ")));
            return;
        }
        let changes = compute_changes(&self.state.original, &self.state.entries);
        if changes.is_empty() {
            self.set_info("No changes to save.");
            return;
        }
        self.dispatch(Action::RequestSave);
    }

    fn handle_reload(&mut self) {
        if self.state.current_secret.is_none() {
            self.set_info("No secret loaded.");
            return;
        }
        if self.dirty() {
            self.dispatch(Action::RequestDiscard(PendingAction::Reload));
        } else {
            self.perform_reload();
        }
    }

    fn handle_reset(&mut self) {
        if !self.dirty() {
            self.set_info("Nothing to reset.");
            return;
        }
        self.dispatch(Action::RequestDiscard(PendingAction::Reset));
    }

    fn handle_quit(&mut self) {
        if self.dirty() {
            self.dispatch(Action::RequestDiscard(PendingAction::Quit));
        } else {
            self.should_quit = true;
        }
    }

    fn run_pending(&mut self, pending: PendingAction) {
        self.dispatch(Action::CloseMode);
        match pending {
            PendingAction::Reload => self.perform_reload(),
            PendingAction::Reset => self.dispatch(Action::ResetEdits),
            PendingAction::SelectContext { name } => self.perform_select_context(name),
            PendingAction::SelectNamespace { name } => self.perform_select_namespace(name),
            PendingAction::SelectSecret { name } => self.perform_select_secret(name),
            PendingAction::Quit => self.should_quit = true,
        }
    }

    fn run_retry(&mut self, retry: RetryAction) {
        self.dispatch(Action::CloseMode);
        match retry {
            RetryAction::LoadNamespaces => self.spawn_load_namespaces(),
            RetryAction::LoadSecrets { namespace } => self.spawn_load_secrets(namespace),
            RetryAction::LoadSecret { namespace, name } => {
                if self.dirty() {
                    let pending = if self.state.current_namespace.as_deref()
                        == Some(namespace.as_str())
                        && self.state.current_secret.as_deref() != Some(name.as_str())
                    {
                        PendingAction::SelectSecret { name }
                    } else {
                        PendingAction::Reload
                    };
                    self.dispatch(Action::RequestDiscard(pending));
                } else {
                    self.spawn_load_secret(namespace, name, true);
                }
            }
            RetryAction::Save => self.handle_save(),
            RetryAction::Restart => self.perform_restart(),
            RetryAction::LoadBackups {
                namespace,
                secret,
                scope,
            } => self.spawn_load_backups(namespace, secret, scope),
        }
    }

    fn run_gcloud_login(
        &mut self,
        retry: RetryAction,
        terminal: &mut Terminal<CrosstermBackend<Stdout>>,
        paused: &Arc<AtomicBool>,
    ) {
        paused.store(true, Ordering::SeqCst);
        // Wait briefly so the stdin reader thread observes `paused` before spawning gcloud.
        std::thread::sleep(Duration::from_millis(60));
        self.dispatch(Action::CloseMode);
        let _ = disable_raw_mode();
        let _ = execute!(
            io::stdout(),
            crossterm::cursor::Show,
            PopKeyboardEnhancementFlags,
            DisableMouseCapture,
            DisableBracketedPaste,
            LeaveAlternateScreen
        );
        println!("\nRunning: gcloud auth login\n");
        let _ = io::Write::flush(&mut io::stdout());

        let status = std::process::Command::new("gcloud")
            .args(["auth", "login"])
            .env_remove("PYTHONPATH")
            .env_remove("PYTHONSTARTUP")
            .env_remove("CLOUDSDK_PYTHON")
            .env_remove("LD_PRELOAD")
            .env_remove("DYLD_INSERT_LIBRARIES")
            .status();

        let _ = execute!(
            io::stdout(),
            EnterAlternateScreen,
            EnableBracketedPaste,
            EnableMouseCapture
        );
        if matches!(supports_keyboard_enhancement(), Ok(true)) {
            let _ = execute!(
                io::stdout(),
                PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
            );
        }
        let _ = enable_raw_mode();
        let _ = terminal.clear();
        paused.store(false, Ordering::SeqCst);

        match status {
            Ok(s) if s.success() => {
                self.set_info("Re-authenticated with gcloud — retrying…");
                self.run_retry(retry);
            }
            Ok(s) => {
                self.set_error(format!(
                    "gcloud auth login exited with code {}.",
                    s.code().unwrap_or(-1)
                ));
            }
            Err(_) => {
                self.set_error("Could not run gcloud — is it installed and on your PATH?");
            }
        }
    }

    fn open_select(&mut self, which: SelectKind) {
        let (title, items, current) = match which {
            SelectKind::Context => (
                "Select context",
                self.state
                    .contexts
                    .iter()
                    .map(|c| SelectItem {
                        label: c.name.clone(),
                        value: c.name.clone(),
                        hint: Some(c.cluster.clone()),
                    })
                    .collect(),
                self.state.current_context.clone(),
            ),
            SelectKind::Namespace => (
                "Select namespace",
                self.state
                    .namespaces
                    .iter()
                    .map(|n| SelectItem {
                        label: n.clone(),
                        value: n.clone(),
                        hint: None,
                    })
                    .collect(),
                self.state.current_namespace.clone(),
            ),
            SelectKind::Secret => (
                "Select secret",
                self.state
                    .secrets
                    .iter()
                    .map(|s| SelectItem {
                        label: s.name.clone(),
                        value: s.name.clone(),
                        hint: Some(s.secret_type.clone()),
                    })
                    .collect(),
                self.state.current_secret.clone(),
            ),
        };
        self.select_state = Some(SelectListState::new(title, items, current));
        self.dispatch(Action::OpenSelect(which));
    }

    fn open_theme_select(&mut self) {
        let items = THEME_NAMES
            .iter()
            .map(|&n| SelectItem {
                label: n.to_string(),
                value: n.to_string(),
                hint: None,
            })
            .collect();
        self.select_state = Some(SelectListState::new(
            "Theme",
            items,
            Some(self.theme_name.clone()),
        ));
        self.dispatch(Action::OpenThemeSelect);
    }

    fn activate_toolbar(&mut self) {
        let Some(&ctrl) = TOOLBAR_CONTROLS.get(self.state.toolbar_index) else {
            return;
        };
        match ctrl {
            ToolbarControl::Context => {
                if self.state.contexts.is_empty() {
                    self.set_info("No contexts found in kubeconfig.");
                } else {
                    self.open_select(SelectKind::Context);
                }
            }
            ToolbarControl::Namespace => {
                if self.state.current_context.is_none() {
                    self.set_info("Choose a context first.");
                } else {
                    self.open_select(SelectKind::Namespace);
                }
            }
            ToolbarControl::Secret => {
                if self.state.current_namespace.is_none() {
                    self.set_info("Choose a namespace first.");
                } else {
                    self.open_select(SelectKind::Secret);
                }
            }
            ToolbarControl::Reload => self.handle_reload(),
            ToolbarControl::Reset => self.handle_reset(),
            ToolbarControl::Save => self.handle_save(),
            ToolbarControl::Restart => self.perform_restart(),
            ToolbarControl::Backups => self.perform_open_backups(BackupScope::Overall),
        }
    }

    fn begin_edit(&mut self, field: EditingField) {
        let Some((id, binary, value)) = self.selected_entry_id_and_binary() else {
            return;
        };
        if binary {
            self.set_info("Binary value is read-only.");
            return;
        }
        let key_str = self
            .state
            .entries
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.key.clone())
            .unwrap_or_default();
        match field {
            EditingField::Name => {
                self.text_field = Some(TextFieldState::new(key_str));
                self.dispatch(Action::BeginEditName(id));
            }
            EditingField::Value => {
                self.text_field = Some(TextFieldState::new(value));
                self.dispatch(Action::BeginEditValue(id));
            }
        }
    }

    fn open_value_modal(&mut self, entry_id: String, sub: ModalSub) {
        if let Some(entry) = self.state.entries.iter().find(|e| e.id == entry_id) {
            self.value_modal = Some(ValueModalState::new(entry, sub));
            self.dispatch(Action::OpenValueModal { entry_id, sub });
        }
    }

    fn open_edit_exit_confirm(
        &mut self,
        entry_id: String,
        target: EditExitTarget,
        old_text: String,
        new_text: String,
    ) {
        self.edit_confirm_focus = EditConfirmButton::Keep;
        self.edit_confirm_scroll = 0;
        self.dispatch(Action::RequestEditExitConfirm {
            entry_id,
            target,
            old_text,
            new_text,
        });
    }

    fn resume_edit_exit(&mut self, entry_id: String, target: EditExitTarget) {
        match target {
            EditExitTarget::Name => {
                self.dispatch(Action::BeginEditName(entry_id));
            }
            EditExitTarget::Value => {
                self.dispatch(Action::BeginEditValue(entry_id));
            }
            EditExitTarget::ValueModal => {
                self.dispatch(Action::OpenValueModal {
                    entry_id,
                    sub: ModalSub::Edit,
                });
            }
        }
    }

    fn discard_edit_exit(&mut self, entry_id: String, target: EditExitTarget) {
        match target {
            EditExitTarget::Name => {
                self.text_field = None;
                let should_delete = self
                    .state
                    .entries
                    .iter()
                    .find(|e| e.id == entry_id)
                    .is_some_and(|e| e.original_key.is_none() && e.key.trim().is_empty());
                if should_delete {
                    self.dispatch(Action::DeleteEntry(entry_id));
                } else {
                    self.dispatch(Action::CloseMode);
                }
            }
            EditExitTarget::Value => {
                self.text_field = None;
                self.dispatch(Action::CloseMode);
            }
            EditExitTarget::ValueModal => {
                self.value_modal = None;
                self.dispatch(Action::CloseMode);
            }
        }
    }

    fn commit_edit_exit(&mut self, entry_id: String, target: EditExitTarget, new_text: String) {
        match target {
            EditExitTarget::Name => {
                if new_text.trim().is_empty() {
                    self.set_error("Key name cannot be empty.");
                    self.resume_edit_exit(entry_id, target);
                    return;
                }
                let is_duplicate = self
                    .state
                    .entries
                    .iter()
                    .any(|e| e.id != entry_id && e.key == new_text);
                if is_duplicate {
                    self.set_error(format!("Duplicate key: \"{new_text}\"."));
                    self.resume_edit_exit(entry_id, target);
                    return;
                }
                self.text_field = None;
                self.dispatch(Action::CommitName {
                    entry_id,
                    key: new_text,
                });
            }
            EditExitTarget::Value => {
                self.text_field = None;
                self.dispatch(Action::CommitValue {
                    entry_id,
                    value: new_text,
                });
            }
            EditExitTarget::ValueModal => {
                let result = if let Some(vm) = &mut self.value_modal {
                    if let Err(msg) = vm.validate_current() {
                        vm.validation_error = Some(msg);
                        Err(())
                    } else {
                        vm.validation_error = None;
                        match vm.commit_action() {
                            Ok(act) => Ok(act),
                            Err(msg) => {
                                vm.validation_error = Some(msg);
                                Err(())
                            }
                        }
                    }
                } else {
                    self.dispatch(Action::CloseMode);
                    return;
                };
                match result {
                    Ok(ValueModalAction::Commit { entry_id, value }) => {
                        self.value_modal = None;
                        self.dispatch(Action::CommitValue { entry_id, value });
                    }
                    Ok(ValueModalAction::CommitBinary { entry_id, bytes }) => {
                        self.value_modal = None;
                        self.dispatch(Action::CommitBinary { entry_id, bytes });
                    }
                    Ok(_) => {
                        self.value_modal = None;
                        self.dispatch(Action::CloseMode);
                    }
                    Err(()) => {
                        self.resume_edit_exit(entry_id, target);
                    }
                }
            }
        }
    }

    fn choose_from_list(&mut self, which: SelectKind, name: String) {
        let current = match which {
            SelectKind::Context => self.state.current_context.as_deref(),
            SelectKind::Namespace => self.state.current_namespace.as_deref(),
            SelectKind::Secret => self.state.current_secret.as_deref(),
        };
        if current == Some(name.as_str()) {
            self.dispatch(Action::CloseMode);
            self.select_state = None;
            return;
        }
        if self.dirty() {
            let pending = match which {
                SelectKind::Context => PendingAction::SelectContext { name },
                SelectKind::Namespace => PendingAction::SelectNamespace { name },
                SelectKind::Secret => PendingAction::SelectSecret { name },
            };
            self.select_state = None;
            self.dispatch(Action::RequestDiscard(pending));
            return;
        }
        self.select_state = None;
        self.dispatch(Action::CloseMode);
        match which {
            SelectKind::Context => self.perform_select_context(name),
            SelectKind::Namespace => self.perform_select_namespace(name),
            SelectKind::Secret => self.perform_select_secret(name),
        }
    }

    fn copy_to_clipboard(&mut self, value: &str, label: &str) {
        match copy_osc52(value) {
            Ok(()) => self.set_info(format!("Copied {label} to clipboard.")),
            Err(e) => self.set_error(format!("Clipboard copy failed: {e}")),
        }
    }

    fn handle_paste(&mut self, text: &str) {
        if self.state.loading {
            return;
        }
        match &self.state.mode {
            Mode::Filter => {
                if let Some(tf) = &mut self.text_field
                    && let TextFieldAction::Changed(v) = tf.insert_str(text)
                {
                    self.dispatch(Action::SetFilter(v));
                }
            }
            Mode::EditName { .. } | Mode::EditValue { .. } => {
                if let Some(tf) = &mut self.text_field {
                    let _ = tf.insert_str(text);
                }
            }
            Mode::ValueModal {
                sub: ModalSub::Edit,
                ..
            } => {
                if let Some(vm) = &mut self.value_modal {
                    vm.paste(text);
                }
            }
            Mode::BackupModal => {
                if let Some(bm) = &mut self.backup_modal {
                    bm.paste(text);
                }
            }
            Mode::ExportModal => {
                if let Some(em) = &mut self.export_modal {
                    em.paste(text);
                }
            }
            Mode::ImportModal => {
                if let Some(im) = &mut self.import_modal {
                    im.paste(text);
                }
            }
            Mode::Select { .. } | Mode::ThemeSelect => {
                if let Some(sel) = &mut self.select_state {
                    let cleaned = crate::util::text::sanitize_paste(text, false);
                    if !cleaned.is_empty() {
                        sel.query.push_str(&cleaned);
                        sel.index = 0;
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) {
        if self.state.loading {
            return;
        }
        let delta: isize = match mouse.kind {
            MouseEventKind::ScrollUp => -1,
            MouseEventKind::ScrollDown => 1,
            _ => return,
        };
        match self.state.mode {
            Mode::Browse => {
                let count = self.filtered_entries().len();
                if count > 0 {
                    self.dispatch(Action::ListMove {
                        delta,
                        count: Some(count),
                    });
                }
            }
            Mode::Select { .. } | Mode::ThemeSelect => {
                if let Some(sel) = &mut self.select_state {
                    let code = if delta < 0 {
                        KeyCode::Up
                    } else {
                        KeyCode::Down
                    };
                    let _ = sel.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
                }
            }
            Mode::ConfirmSave => {
                if delta < 0 {
                    self.confirm_save_scroll = self.confirm_save_scroll.saturating_sub(1);
                } else {
                    self.confirm_save_scroll = self.confirm_save_scroll.saturating_add(1);
                }
            }
            Mode::Help => {
                if delta < 0 {
                    self.help_scroll = self.help_scroll.saturating_sub(1);
                } else {
                    self.help_scroll = self.help_scroll.saturating_add(1);
                }
            }
            Mode::KeyDiff { .. } => {
                if delta < 0 {
                    self.key_diff_scroll = self.key_diff_scroll.saturating_sub(1);
                } else {
                    self.key_diff_scroll = self.key_diff_scroll.saturating_add(1);
                }
            }
            Mode::ConfirmEditExit { .. } => {
                if delta < 0 {
                    self.edit_confirm_scroll = self.edit_confirm_scroll.saturating_sub(1);
                } else {
                    self.edit_confirm_scroll = self.edit_confirm_scroll.saturating_add(1);
                }
            }
            Mode::ValueModal {
                sub: ModalSub::View,
                ..
            } => {
                if let Some(vm) = &mut self.value_modal {
                    if delta < 0 {
                        vm.scroll = vm.scroll.saturating_sub(1);
                    } else {
                        vm.scroll = vm.scroll.saturating_add(1);
                    }
                }
            }
            Mode::BackupModal => {
                if let Some(bm) = &mut self.backup_modal {
                    let code = if delta < 0 {
                        KeyCode::Up
                    } else {
                        KeyCode::Down
                    };
                    let _ =
                        bm.handle_key(KeyEvent::new(code, KeyModifiers::NONE), &self.state.entries);
                }
            }
            _ => {}
        }
    }

    fn handle_key(
        &mut self,
        key: KeyEvent,
        terminal: &mut Terminal<CrosstermBackend<Stdout>>,
        paused: &Arc<AtomicBool>,
        term_size: (u16, u16),
    ) {
        self.handle_key_inner(key, Some((terminal, paused)), term_size);
    }

    fn handle_key_inner(
        &mut self,
        key: KeyEvent,
        live_term: Option<(&mut Terminal<CrosstermBackend<Stdout>>, &Arc<AtomicBool>)>,
        term_size: (u16, u16),
    ) {
        if !matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
            return;
        }

        // Ctrl+Q / Ctrl+C quits cleanly from any mode (confirming if dirty, immediate if already prompting/loading).
        if matches!(key.code, KeyCode::Char('q' | 'Q' | 'c' | 'C'))
            && key.modifiers.contains(KeyModifiers::CONTROL)
        {
            if self.state.loading
                || matches!(
                    self.state.mode,
                    Mode::ConfirmDiscard {
                        pending: PendingAction::Quit
                    }
                )
            {
                self.should_quit = true;
            } else {
                self.handle_quit();
            }
            return;
        }

        if self.state.loading {
            return;
        }

        let is_text_editing = matches!(
            self.state.mode,
            Mode::EditName { .. }
                | Mode::EditValue { .. }
                | Mode::Filter
                | Mode::ValueModal {
                    sub: ModalSub::Edit,
                    ..
                }
                | Mode::Select { .. }
                | Mode::ThemeSelect
                | Mode::ExportModal
                | Mode::ImportModal
        ) || self.backup_modal.as_ref().is_some_and(|bm| bm.filtering);
        let in_action_menu = matches!(self.state.mode, Mode::ActionMenu { .. });
        let no_mods = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        let is_ctrl_t = matches!(key.code, KeyCode::Char('t' | 'T'))
            && key.modifiers.contains(KeyModifiers::CONTROL);
        if !is_text_editing && !in_action_menu && is_ctrl_t {
            self.open_theme_select();
            return;
        }
        let is_option_h = (matches!(key.code, KeyCode::Char('h' | 'H'))
            && key.modifiers.contains(KeyModifiers::ALT)
            && !key.modifiers.contains(KeyModifiers::CONTROL))
            || matches!(key.code, KeyCode::Char('˙'));
        if !is_text_editing && !in_action_menu && is_option_h {
            self.dispatch(Action::CycleMaskMode);
            self.set_info(format!("Mask mode: {}.", self.state.mask_mode.label()));
            return;
        }
        if !is_text_editing && !in_action_menu && no_mods && key.code == KeyCode::Char('?') {
            if matches!(self.state.mode, Mode::Help) {
                self.dispatch(Action::CloseMode);
            } else {
                self.help_scroll = 0;
                self.dispatch(Action::OpenHelp);
            }
            return;
        }

        match self.state.mode.clone() {
            Mode::Filter => {
                if let Some(tf) = &mut self.text_field {
                    match tf.handle_key(key) {
                        TextFieldAction::Changed(v) => {
                            self.dispatch(Action::SetFilter(v));
                        }
                        TextFieldAction::Submit(_) => {
                            self.text_field = None;
                            self.dispatch(Action::CloseMode);
                        }
                        TextFieldAction::Cancel => {
                            self.text_field = None;
                            self.dispatch(Action::SetFilter(String::new()));
                            self.dispatch(Action::CloseMode);
                        }
                        TextFieldAction::None => {}
                    }
                }
            }
            Mode::EditName { entry_id } => {
                let mut cancel_draft = None;
                if let Some(tf) = &mut self.text_field {
                    match tf.handle_key(key) {
                        TextFieldAction::Submit(k) => {
                            self.text_field = None;
                            self.dispatch(Action::CommitName { entry_id, key: k });
                            return;
                        }
                        TextFieldAction::Cancel => {
                            cancel_draft = Some(tf.value.clone());
                        }
                        TextFieldAction::Changed(_) | TextFieldAction::None => {}
                    }
                }
                if let Some(new_text) = cancel_draft {
                    let old_text = self
                        .state
                        .entries
                        .iter()
                        .find(|e| e.id == entry_id)
                        .map(|e| e.key.clone())
                        .unwrap_or_default();
                    if new_text != old_text {
                        self.open_edit_exit_confirm(
                            entry_id,
                            EditExitTarget::Name,
                            old_text,
                            new_text,
                        );
                    } else {
                        self.discard_edit_exit(entry_id, EditExitTarget::Name);
                    }
                }
            }
            Mode::EditValue { entry_id } => {
                let mut cancel_draft = None;
                if let Some(tf) = &mut self.text_field {
                    match tf.handle_key(key) {
                        TextFieldAction::Submit(v) => {
                            self.text_field = None;
                            self.dispatch(Action::CommitValue { entry_id, value: v });
                            return;
                        }
                        TextFieldAction::Cancel => {
                            cancel_draft = Some(tf.value.clone());
                        }
                        TextFieldAction::Changed(_) | TextFieldAction::None => {}
                    }
                }
                if let Some(new_text) = cancel_draft {
                    let old_text = self
                        .state
                        .entries
                        .iter()
                        .find(|e| e.id == entry_id)
                        .map(|e| e.value.clone())
                        .unwrap_or_default();
                    if new_text != old_text {
                        self.open_edit_exit_confirm(
                            entry_id,
                            EditExitTarget::Value,
                            old_text,
                            new_text,
                        );
                    } else {
                        self.discard_edit_exit(entry_id, EditExitTarget::Value);
                    }
                }
            }
            Mode::Select { which } => {
                if let Some(sel) = &mut self.select_state {
                    match sel.handle_key(key) {
                        SelectAction::Select(val) => self.choose_from_list(which, val),
                        SelectAction::Cancel => {
                            self.select_state = None;
                            self.dispatch(Action::CloseMode);
                        }
                        SelectAction::None => {}
                    }
                }
            }
            Mode::ThemeSelect => {
                if let Some(sel) = &mut self.select_state {
                    match sel.handle_key(key) {
                        SelectAction::Select(name) => {
                            if let Some(canonical) = apply_theme(&mut self.theme, &name) {
                                self.theme_name = canonical.to_string();
                                save_theme_name(canonical);
                                self.set_info(format!("Theme: {canonical}"));
                            }
                            self.select_state = None;
                            self.dispatch(Action::CloseMode);
                        }
                        SelectAction::Cancel => {
                            self.select_state = None;
                            self.dispatch(Action::CloseMode);
                        }
                        SelectAction::None => {}
                    }
                }
            }
            Mode::ValueModal { entry_id, sub } => {
                let is_binary = self
                    .state
                    .entries
                    .iter()
                    .find(|e| e.id == entry_id)
                    .is_some_and(|e| e.binary);
                let middle_rows = term_size.1.saturating_sub(4).max(4) as usize;
                let modal_h = (middle_rows * 96) / 100;
                let editor_h = modal_h.saturating_sub(6).max(3);
                if let Some(vm) = &mut self.value_modal {
                    match vm.handle_key(key, sub, is_binary, editor_h) {
                        ValueModalAction::Cancel => {
                            self.value_modal = None;
                            self.dispatch(Action::CloseMode);
                        }
                        ValueModalAction::SetSub(new_sub) => {
                            self.dispatch(Action::SetModalSub(new_sub));
                        }
                        ValueModalAction::Commit { entry_id, value } => {
                            self.value_modal = None;
                            self.dispatch(Action::CommitValue { entry_id, value });
                        }
                        ValueModalAction::CommitBinary { entry_id, bytes } => {
                            self.value_modal = None;
                            self.dispatch(Action::CommitBinary { entry_id, bytes });
                        }
                        ValueModalAction::Copy(val) => {
                            self.copy_to_clipboard(&val, "value");
                        }
                        ValueModalAction::ConfirmExit { old_text, new_text } => {
                            self.open_edit_exit_confirm(
                                entry_id,
                                EditExitTarget::ValueModal,
                                old_text,
                                new_text,
                            );
                        }
                        ValueModalAction::None => {}
                    }
                }
            }
            Mode::ConfirmSave => {
                let changes = compute_changes(&self.state.original, &self.state.entries);
                let has_changes = !changes.is_empty();
                match key.code {
                    KeyCode::Esc | KeyCode::Char('n') => {
                        self.confirm_save_scroll = 0;
                        self.confirm_save_preview_scroll = 0;
                        self.confirm_save_focus_preview = false;
                        self.dispatch(Action::CloseMode);
                    }
                    KeyCode::Tab => {
                        self.confirm_save_focus_preview = !self.confirm_save_focus_preview;
                    }
                    KeyCode::Left => {
                        self.confirm_save_focus_preview = false;
                    }
                    KeyCode::Right => {
                        self.confirm_save_focus_preview = true;
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        if self.confirm_save_focus_preview {
                            self.confirm_save_preview_scroll =
                                self.confirm_save_preview_scroll.saturating_sub(1);
                        } else {
                            let next = self.confirm_save_scroll.saturating_sub(1);
                            if next != self.confirm_save_scroll {
                                self.confirm_save_scroll = next;
                                self.confirm_save_preview_scroll = 0;
                            }
                        }
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        if self.confirm_save_focus_preview {
                            self.confirm_save_preview_scroll =
                                self.confirm_save_preview_scroll.saturating_add(1);
                        } else {
                            let next = self
                                .confirm_save_scroll
                                .saturating_add(1)
                                .min(changes.len().saturating_sub(1));
                            if next != self.confirm_save_scroll {
                                self.confirm_save_scroll = next;
                                self.confirm_save_preview_scroll = 0;
                            }
                        }
                    }
                    KeyCode::PageUp => {
                        self.confirm_save_preview_scroll =
                            self.confirm_save_preview_scroll.saturating_sub(10);
                    }
                    KeyCode::PageDown => {
                        self.confirm_save_preview_scroll =
                            self.confirm_save_preview_scroll.saturating_add(10);
                    }
                    KeyCode::Char(' ') | KeyCode::Char('r') => {
                        self.dispatch(Action::ToggleRestartOnSave);
                    }
                    KeyCode::Enter | KeyCode::Char('y') => {
                        self.confirm_save_scroll = 0;
                        self.confirm_save_preview_scroll = 0;
                        self.confirm_save_focus_preview = false;
                        if has_changes {
                            let restart = self.state.restart_on_save;
                            self.dispatch(Action::CloseMode);
                            self.perform_save(restart);
                        } else {
                            self.dispatch(Action::CloseMode);
                        }
                    }
                    _ => {}
                }
            }
            Mode::ConfirmDiscard { pending } => match key.code {
                KeyCode::Esc | KeyCode::Char('n') => self.dispatch(Action::CloseMode),
                KeyCode::Char('y') => self.run_pending(pending),
                _ => {}
            },
            Mode::ConfirmEditExit {
                entry_id,
                target,
                new_text,
                ..
            } => match key.code {
                KeyCode::Tab | KeyCode::Right => {
                    self.edit_confirm_focus = self.edit_confirm_focus.next();
                }
                KeyCode::BackTab | KeyCode::Left => {
                    self.edit_confirm_focus = self.edit_confirm_focus.prev();
                }
                KeyCode::Up => {
                    self.edit_confirm_scroll = self.edit_confirm_scroll.saturating_sub(1);
                }
                KeyCode::Down => {
                    self.edit_confirm_scroll = self.edit_confirm_scroll.saturating_add(1);
                }
                KeyCode::PageUp => {
                    self.edit_confirm_scroll = self.edit_confirm_scroll.saturating_sub(8);
                }
                KeyCode::PageDown => {
                    self.edit_confirm_scroll = self.edit_confirm_scroll.saturating_add(8);
                }
                KeyCode::Char('y' | 'k') => {
                    self.commit_edit_exit(entry_id, target, new_text);
                }
                KeyCode::Char('d' | 'n') => {
                    self.discard_edit_exit(entry_id, target);
                }
                KeyCode::Esc => {
                    self.resume_edit_exit(entry_id, target);
                }
                KeyCode::Enter => match self.edit_confirm_focus {
                    EditConfirmButton::Keep => {
                        self.commit_edit_exit(entry_id, target, new_text);
                    }
                    EditConfirmButton::Discard => {
                        self.discard_edit_exit(entry_id, target);
                    }
                    EditConfirmButton::Back => {
                        self.resume_edit_exit(entry_id, target);
                    }
                },
                _ => {}
            },
            Mode::AuthError { retry, .. } => match key.code {
                KeyCode::Esc => self.dispatch(Action::CloseMode),
                KeyCode::Tab | KeyCode::Right => {
                    self.auth_error_focus = self.auth_error_focus.next();
                }
                KeyCode::BackTab | KeyCode::Left => {
                    self.auth_error_focus = self.auth_error_focus.prev();
                }
                KeyCode::Char('l') => {
                    if let Some((terminal, paused)) = live_term {
                        self.run_gcloud_login(retry, terminal, paused);
                    }
                }
                KeyCode::Char('r') => self.run_retry(retry),
                KeyCode::Enter => match self.auth_error_focus {
                    AuthErrorButton::SignIn => {
                        if let Some((terminal, paused)) = live_term {
                            self.run_gcloud_login(retry, terminal, paused);
                        }
                    }
                    AuthErrorButton::Retry => self.run_retry(retry),
                    AuthErrorButton::Cancel => self.dispatch(Action::CloseMode),
                },
                _ => {}
            },
            Mode::RestartProgress { items } => {
                let all_done = items
                    .iter()
                    .all(|i| matches!(i.status, RestartStatus::Done | RestartStatus::Error));
                if key.code == KeyCode::Esc
                    || (all_done && matches!(key.code, KeyCode::Enter | KeyCode::Char('q')))
                {
                    self.dispatch(Action::CloseMode);
                }
            }
            Mode::BackupModal => {
                let action = if let Some(bm) = &mut self.backup_modal {
                    bm.handle_key(key, &self.state.entries)
                } else {
                    BackupModalAction::Close
                };
                match action {
                    BackupModalAction::None => {}
                    BackupModalAction::Close => {
                        self.backup_modal = None;
                        self.dispatch(Action::CloseMode);
                    }
                    BackupModalAction::RestoreKey { key, value } => {
                        self.dispatch(Action::RestoreBackupKey { key, value });
                    }
                    BackupModalAction::RestoreSnapshot { snapshot_index } => {
                        let materialized = self
                            .backup_modal
                            .as_ref()
                            .and_then(|bm| bm.snapshots.get(snapshot_index))
                            .map(|snap| materialize_snapshot_entries(snap, &self.state.original));
                        self.backup_modal = None;
                        if let Some(entries) = materialized {
                            self.dispatch(Action::RestoreBackupSnapshot { entries });
                        } else {
                            self.dispatch(Action::CloseMode);
                        }
                    }
                    BackupModalAction::Copy(val) => {
                        self.copy_to_clipboard(&val, "backup value");
                    }
                }
            }
            Mode::ExportModal => {
                let action = if let Some(em) = &mut self.export_modal {
                    em.handle_key(key, &self.state.entries)
                } else {
                    ExportModalAction::Cancel
                };
                match action {
                    ExportModalAction::None => {}
                    ExportModalAction::Cancel => {
                        self.export_modal = None;
                        self.dispatch(Action::CloseMode);
                    }
                    ExportModalAction::Exported {
                        path,
                        exported_count,
                        skipped_binary,
                        ..
                    } => {
                        self.export_modal = None;
                        self.dispatch(Action::CloseMode);
                        let msg = if skipped_binary > 0 {
                            format!(
                                "Exported {exported_count} key(s) to {path} ({skipped_binary} binary skipped)."
                            )
                        } else {
                            format!("Exported {exported_count} key(s) to {path}.")
                        };
                        self.dispatch(Action::SetStatus(Some(Status {
                            kind: StatusKind::Success,
                            text: msg,
                        })));
                    }
                }
            }
            Mode::ImportModal => {
                let action = if let Some(im) = &mut self.import_modal {
                    im.handle_key(key)
                } else {
                    ImportModalAction::Cancel
                };
                match action {
                    ImportModalAction::None => {}
                    ImportModalAction::Cancel => {
                        self.import_modal = None;
                        self.dispatch(Action::CloseMode);
                    }
                    ImportModalAction::Imported { entries, .. } => {
                        self.import_modal = None;
                        self.dispatch(Action::ImportEntries { entries });
                    }
                }
            }
            Mode::KeyDiff { .. } => match key.code {
                KeyCode::Esc | KeyCode::Char('d') | KeyCode::Char('q') | KeyCode::Enter => {
                    self.dispatch(Action::CloseMode);
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.key_diff_scroll = self.key_diff_scroll.saturating_sub(1);
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.key_diff_scroll = self.key_diff_scroll.saturating_add(1);
                }
                KeyCode::PageUp => {
                    self.key_diff_scroll = self.key_diff_scroll.saturating_sub(10);
                }
                KeyCode::PageDown => {
                    self.key_diff_scroll = self.key_diff_scroll.saturating_add(10);
                }
                KeyCode::Home => {
                    self.key_diff_scroll = 0;
                }
                _ => {}
            },
            Mode::Help => match key.code {
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('?') => {
                    self.dispatch(Action::CloseMode);
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.help_scroll = self.help_scroll.saturating_sub(1);
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.help_scroll = self.help_scroll.saturating_add(1);
                }
                KeyCode::PageUp => {
                    self.help_scroll = self.help_scroll.saturating_sub(10);
                }
                KeyCode::PageDown => {
                    self.help_scroll = self.help_scroll.saturating_add(10);
                }
                KeyCode::Home => {
                    self.help_scroll = 0;
                }
                _ => {}
            },
            Mode::ActionMenu { group } => self.handle_action_menu_key(group, key),
            Mode::Resize => self.handle_resize_key(key),
            Mode::Browse => self.handle_browse_key(key),
        }
    }

    fn open_export_modal(&mut self) {
        if let Some(secret_name) = self.state.current_secret.clone() {
            self.export_modal = Some(ExportModalState::new(&secret_name));
            self.dispatch(Action::OpenExportModal);
        } else {
            self.dispatch(Action::CloseMode);
            self.set_info("No secret loaded to export.");
        }
    }

    fn open_import_modal(&mut self) {
        if self.state.current_secret.is_some() {
            self.import_modal = Some(ImportModalState::new());
            self.dispatch(Action::OpenImportModal);
        } else {
            self.dispatch(Action::CloseMode);
            self.set_info("No secret loaded to import into.");
        }
    }

    fn open_key_backups(&mut self) {
        let selected_key = self
            .filtered_entries()
            .get(self.state.selected_index)
            .map(|e| e.key.clone());
        let scope = match selected_key {
            Some(k) if !k.trim().is_empty() && self.state.focus_zone == FocusZone::List => {
                BackupScope::Key(k)
            }
            _ => BackupScope::Overall,
        };
        self.perform_open_backups(scope);
    }

    fn open_view_value_modal(&mut self) {
        if let Some((id, _, _)) = self.selected_entry_id_and_binary() {
            self.open_value_modal(id, ModalSub::View);
        }
    }

    fn copy_selected_value(&mut self) {
        if let Some((_, binary, value)) = self.selected_entry_id_and_binary() {
            if binary {
                self.set_info("Binary value cannot be copied as text.");
            } else {
                self.copy_to_clipboard(&value, "value");
            }
        }
    }

    fn add_new_entry(&mut self) {
        if !self.state.filter.is_empty() {
            self.dispatch(Action::SetFilter(String::new()));
        }
        self.dispatch(Action::AddEntry);
        if let Mode::EditName { entry_id } = &self.state.mode {
            let key_str = self
                .state
                .entries
                .iter()
                .find(|e| e.id == *entry_id)
                .map(|e| e.key.clone())
                .unwrap_or_default();
            self.text_field = Some(TextFieldState::new(key_str));
        }
    }

    fn delete_selected_entry(&mut self) {
        if let Some((id, _, _)) = self.selected_entry_id_and_binary() {
            self.dispatch(Action::DeleteEntry(id));
        }
    }

    fn open_selected_diff(&mut self) {
        let filtered = self.filtered_entries();
        if let Some(entry) = filtered.get(self.state.selected_index) {
            let orig = entry
                .original_key
                .as_deref()
                .and_then(|ok| self.state.original.iter().find(|o| o.key == ok));
            let has_change = match orig {
                None => true,
                Some(o) => o.key != entry.key || (!entry.binary && o.value != entry.value),
            };
            if has_change {
                let id = entry.id.clone();
                self.key_diff_scroll = 0;
                self.dispatch(Action::OpenKeyDiff(id));
            } else {
                self.set_info(format!("No unsaved changes for \"{}\".", entry.key));
            }
        }
    }

    fn handle_action_menu_key(&mut self, group: ActionMenuGroup, key: KeyEvent) {
        let no_ctrl_alt = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);

        if self.action_menu.is_searching() {
            match key.code {
                KeyCode::Esc => {
                    self.action_menu.reset();
                }
                KeyCode::Up => {
                    let count = search_items(&self.action_menu.query).len();
                    if count > 0 {
                        self.action_menu.selected = if self.action_menu.selected == 0 {
                            count - 1
                        } else {
                            self.action_menu.selected - 1
                        };
                    }
                }
                KeyCode::Down => {
                    let count = search_items(&self.action_menu.query).len();
                    if count > 0 {
                        self.action_menu.selected = (self.action_menu.selected + 1) % count;
                    }
                }
                KeyCode::Enter | KeyCode::Right => {
                    let matches = search_items(&self.action_menu.query);
                    if let Some(res) = matches.get(self.action_menu.selected)
                        && let Some(ch) = res.item.key.chars().next()
                    {
                        let target_group = res.group;
                        self.action_menu.reset();
                        self.execute_action_menu_item(target_group, ch);
                    }
                }
                KeyCode::Backspace => {
                    if self.action_menu.query.pop().is_none() {
                        self.action_menu.search_active = false;
                    }
                    self.action_menu.selected = 0;
                }
                KeyCode::Char(ch) if no_ctrl_alt => {
                    self.action_menu.query.push(ch);
                    self.action_menu.selected = 0;
                }
                _ => {}
            }
            return;
        }

        match key.code {
            KeyCode::Esc => {
                self.action_menu.reset();
                self.dispatch(Action::CloseMode);
                return;
            }
            KeyCode::Up => {
                let count = menu_items(group).len();
                if count > 0 {
                    self.action_menu.selected = if self.action_menu.selected == 0 {
                        count - 1
                    } else {
                        self.action_menu.selected - 1
                    };
                }
                return;
            }
            KeyCode::Down => {
                let count = menu_items(group).len();
                if count > 0 {
                    self.action_menu.selected = (self.action_menu.selected + 1) % count;
                }
                return;
            }
            KeyCode::Right | KeyCode::Enter => {
                let items = menu_items(group);
                if let Some(item) = items.get(self.action_menu.selected) {
                    if group == ActionMenuGroup::Root {
                        if let Some(target) = subgroup_for_key(item.key) {
                            self.action_menu.selected = 0;
                            self.dispatch(Action::OpenActionMenu(target));
                        }
                    } else if let Some(ch) = item.key.chars().next() {
                        self.action_menu.reset();
                        self.execute_action_menu_item(group, ch);
                    }
                }
                return;
            }
            KeyCode::Left => {
                if group != ActionMenuGroup::Root {
                    self.action_menu.selected = group_index(group);
                    self.dispatch(Action::OpenActionMenu(ActionMenuGroup::Root));
                }
                return;
            }
            KeyCode::Backspace => {
                if group == ActionMenuGroup::Root {
                    self.action_menu.reset();
                    self.dispatch(Action::CloseMode);
                } else {
                    self.action_menu.selected = group_index(group);
                    self.dispatch(Action::OpenActionMenu(ActionMenuGroup::Root));
                }
                return;
            }
            _ => {}
        }
        if !no_ctrl_alt {
            return;
        }
        let KeyCode::Char(ch) = key.code else {
            return;
        };
        if ch == '/' {
            self.action_menu.search_active = true;
            self.action_menu.query.clear();
            self.action_menu.selected = 0;
            return;
        }
        if group == ActionMenuGroup::Root {
            let target = match ch {
                'f' => Some(ActionMenuGroup::File),
                's' => Some(ActionMenuGroup::Secret),
                'b' => Some(ActionMenuGroup::Backups),
                'e' => Some(ActionMenuGroup::Entry),
                'v' => Some(ActionMenuGroup::View),
                _ => None,
            };
            if let Some(target) = target {
                self.action_menu.selected = 0;
                self.dispatch(Action::OpenActionMenu(target));
            }
        } else if self.execute_action_menu_item(group, ch) {
            self.action_menu.reset();
        }
    }

    fn execute_action_menu_item(&mut self, group: ActionMenuGroup, ch: char) -> bool {
        match group {
            ActionMenuGroup::Root => false,
            ActionMenuGroup::File => match ch {
                'e' => {
                    self.open_export_modal();
                    true
                }
                'i' => {
                    self.open_import_modal();
                    true
                }
                _ => false,
            },
            ActionMenuGroup::Secret => match ch {
                's' => {
                    self.dispatch(Action::CloseMode);
                    self.handle_save();
                    true
                }
                'r' => {
                    self.dispatch(Action::CloseMode);
                    self.handle_reload();
                    true
                }
                'x' => {
                    self.dispatch(Action::CloseMode);
                    self.handle_reset();
                    true
                }
                'd' => {
                    self.dispatch(Action::CloseMode);
                    self.open_selected_diff();
                    true
                }
                'u' => {
                    self.dispatch(Action::CloseMode);
                    self.dispatch(Action::Undo);
                    true
                }
                'R' => {
                    self.dispatch(Action::CloseMode);
                    self.dispatch(Action::Redo);
                    true
                }
                _ => false,
            },
            ActionMenuGroup::Backups => match ch {
                'k' => {
                    self.dispatch(Action::CloseMode);
                    self.open_key_backups();
                    true
                }
                'a' => {
                    self.dispatch(Action::CloseMode);
                    self.perform_open_backups(BackupScope::Overall);
                    true
                }
                _ => false,
            },
            ActionMenuGroup::Entry => match ch {
                'a' => {
                    self.dispatch(Action::CloseMode);
                    self.add_new_entry();
                    true
                }
                'n' => {
                    self.dispatch(Action::CloseMode);
                    self.begin_edit(EditingField::Name);
                    true
                }
                'y' => {
                    self.dispatch(Action::CloseMode);
                    self.copy_selected_value();
                    true
                }
                'v' => {
                    self.dispatch(Action::CloseMode);
                    self.open_view_value_modal();
                    true
                }
                'd' => {
                    self.dispatch(Action::CloseMode);
                    self.delete_selected_entry();
                    true
                }
                _ => false,
            },
            ActionMenuGroup::View => match ch {
                'm' => {
                    self.dispatch(Action::CloseMode);
                    self.dispatch(Action::CycleMaskMode);
                    self.set_info(format!("Mask mode: {}.", self.state.mask_mode.label()));
                    true
                }
                't' => {
                    self.open_theme_select();
                    true
                }
                'r' => {
                    self.dispatch(Action::OpenResize);
                    true
                }
                '?' => {
                    self.help_scroll = 0;
                    self.dispatch(Action::OpenHelp);
                    true
                }
                _ => false,
            },
        }
    }

    fn handle_resize_key(&mut self, key: KeyEvent) {
        let no_ctrl_alt = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        match key.code {
            KeyCode::Enter | KeyCode::Esc => self.dispatch(Action::CloseMode),
            KeyCode::Left => self.dispatch(Action::AdjustNameColumn(-1)),
            KeyCode::Right => self.dispatch(Action::AdjustNameColumn(1)),
            KeyCode::Char('h') if no_ctrl_alt => self.dispatch(Action::AdjustNameColumn(-1)),
            KeyCode::Char('l') if no_ctrl_alt => self.dispatch(Action::AdjustNameColumn(1)),
            _ => {}
        }
    }

    fn handle_browse_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let no_ctrl_alt = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);

        if ctrl {
            match key.code {
                KeyCode::Char('u' | 'U') => {
                    self.dispatch(Action::Undo);
                    return;
                }
                KeyCode::Char('r' | 'R') => {
                    self.dispatch(Action::Redo);
                    return;
                }
                KeyCode::Char('s' | 'S') => {
                    self.handle_save();
                    return;
                }
                KeyCode::Char('t' | 'T') => {
                    self.open_theme_select();
                    return;
                }
                _ => {}
            }
        }

        match key.code {
            KeyCode::Tab => {
                let next = if self.state.focus_zone == FocusZone::Toolbar {
                    FocusZone::List
                } else {
                    FocusZone::Toolbar
                };
                self.dispatch(Action::FocusZone(next));
                return;
            }
            KeyCode::Char(':') if no_ctrl_alt => {
                self.action_menu.reset();
                self.dispatch(Action::OpenActionMenu(ActionMenuGroup::Root));
                return;
            }
            KeyCode::Char('/') if no_ctrl_alt => {
                self.text_field = Some(TextFieldState::new(self.state.filter.clone()));
                self.dispatch(Action::OpenFilter);
                return;
            }
            KeyCode::Char('b') if no_ctrl_alt => {
                self.open_key_backups();
                return;
            }
            KeyCode::Esc if !self.state.filter.is_empty() => {
                self.dispatch(Action::SetFilter(String::new()));
                return;
            }
            _ => {}
        }

        if self.state.focus_zone == FocusZone::Toolbar {
            match key.code {
                KeyCode::Left => self.dispatch(Action::ToolbarMove(-1)),
                KeyCode::Right => self.dispatch(Action::ToolbarMove(1)),
                KeyCode::Char('h') if no_ctrl_alt => self.dispatch(Action::ToolbarMove(-1)),
                KeyCode::Char('l') if no_ctrl_alt => self.dispatch(Action::ToolbarMove(1)),
                KeyCode::Down => self.dispatch(Action::FocusZone(FocusZone::List)),
                KeyCode::Enter => self.activate_toolbar(),
                _ => {}
            }
            return;
        }

        let count = self.filtered_entries().len();
        match key.code {
            KeyCode::Up => {
                if self.state.selected_index == 0 || count == 0 {
                    self.dispatch(Action::FocusZone(FocusZone::Toolbar));
                } else {
                    self.dispatch(Action::ListMove {
                        delta: -1,
                        count: Some(count),
                    });
                }
            }
            KeyCode::Down => {
                self.dispatch(Action::ListMove {
                    delta: 1,
                    count: Some(count),
                });
            }
            KeyCode::PageUp => {
                let delta = -(self.state.viewport_rows as isize);
                self.dispatch(Action::ListMove {
                    delta,
                    count: Some(count),
                });
            }
            KeyCode::PageDown => {
                let delta = self.state.viewport_rows as isize;
                self.dispatch(Action::ListMove {
                    delta,
                    count: Some(count),
                });
            }
            KeyCode::Home => {
                self.dispatch(Action::ListTo {
                    index: 0,
                    count: Some(count),
                });
            }
            KeyCode::End => {
                self.dispatch(Action::ListTo {
                    index: count.saturating_sub(1),
                    count: Some(count),
                });
            }
            KeyCode::Enter if shift => {
                self.begin_edit(EditingField::Name);
            }
            KeyCode::Enter => {
                if let Some((id, binary, value)) = self.selected_entry_id_and_binary() {
                    if binary {
                        self.open_value_modal(id, ModalSub::View);
                    } else if is_json(&value) || value.contains('\n') {
                        self.open_value_modal(id, ModalSub::Edit);
                    } else {
                        self.begin_edit(EditingField::Value);
                    }
                }
            }
            KeyCode::F(2) => {
                self.begin_edit(EditingField::Name);
            }
            KeyCode::Delete | KeyCode::Backspace => {
                self.delete_selected_entry();
            }
            KeyCode::Char('a') if no_ctrl_alt => {
                self.add_new_entry();
            }
            KeyCode::Char('d') if no_ctrl_alt => {
                self.open_selected_diff();
            }
            KeyCode::Char('v') if no_ctrl_alt => {
                self.open_view_value_modal();
            }
            KeyCode::Char('y') if no_ctrl_alt => {
                self.copy_selected_value();
            }
            KeyCode::Char('n') if no_ctrl_alt => {
                self.begin_edit(EditingField::Name);
            }
            KeyCode::Char('k') if no_ctrl_alt => {
                if self.state.selected_index == 0 || count == 0 {
                    self.dispatch(Action::FocusZone(FocusZone::Toolbar));
                } else {
                    self.dispatch(Action::ListMove {
                        delta: -1,
                        count: Some(count),
                    });
                }
            }
            KeyCode::Char('j') if no_ctrl_alt => {
                self.dispatch(Action::ListMove {
                    delta: 1,
                    count: Some(count),
                });
            }
            _ => {}
        }
    }

    fn render(&mut self, frame: &mut Frame) {
        let size = frame.area();
        if size.width < 40 || size.height < 10 {
            let msg = Paragraph::new(Line::from(Span::styled(
                format!(
                    "Terminal too small ({}×{}, min 40×10)",
                    size.width, size.height
                ),
                Style::default().fg(self.theme.warn),
            )))
            .alignment(Alignment::Center);
            let y = size.y + size.height / 2;
            frame.render_widget(
                msg,
                Rect {
                    x: size.x,
                    y,
                    width: size.width,
                    height: 1,
                },
            );
            return;
        }

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(2),
                Constraint::Min(4),
                Constraint::Length(2),
            ])
            .split(size);

        let middle_area = chunks[1];
        let show_filter = matches!(self.state.mode, Mode::Filter) || !self.state.filter.is_empty();
        let list_body_rows = middle_area
            .height
            .saturating_sub(if show_filter { 5 } else { 4 })
            .max(1) as usize;
        if self.state.viewport_rows != list_body_rows {
            self.dispatch(Action::SetViewportRows(list_body_rows));
        }

        let dirty = self.dirty();
        render_toolbar(frame, chunks[0], &self.state, dirty, self.mock, &self.theme);

        let has_overlay = self.state.loading
            || !matches!(
                self.state.mode,
                Mode::Browse
                    | Mode::Resize
                    | Mode::Filter
                    | Mode::EditName { .. }
                    | Mode::EditValue { .. }
            );
        let dim_list = has_overlay && !matches!(self.state.mode, Mode::ActionMenu { .. });

        self.render_middle_list(frame, middle_area, show_filter, dim_list);
        if has_overlay {
            self.render_overlay(frame, middle_area);
        }

        let help = if matches!(self.state.mode, Mode::Browse) {
            if self.state.focus_zone == FocusZone::Toolbar {
                ": actions · ←/→ select · Enter open · Tab/↓ list · Ctrl+S save · Ctrl+T theme · ? help · Ctrl+Q quit"
            } else if cfg!(target_os = "macos") {
                ": actions · ↑/↓ row · Enter edit · v view · n/⇧Enter rename · a add · d diff · Del del · y copy · b backups · Ctrl+S save · ? help"
            } else {
                ": actions · ↑/↓ row · Enter edit · v view · n/F2 rename · a add · d diff · Del del · y copy · b backups · Ctrl+S save · ? help"
            }
        } else if matches!(self.state.mode, Mode::Resize) {
            "←/→ or h/l resize split · Enter/Esc done"
        } else {
            ""
        };
        render_status_bar(frame, chunks[2], &self.state, dirty, help, &self.theme);
    }

    fn render_middle_list(&self, frame: &mut Frame, area: Rect, show_filter: bool, dim: bool) {
        let filtered = self.filtered_entries();
        let selected_index = if filtered.is_empty() {
            0
        } else {
            self.state.selected_index.min(filtered.len() - 1)
        };

        let box_title = match (&self.state.current_secret, &self.state.current_namespace) {
            (Some(sec), Some(ns)) => format!("{ns}/{sec}"),
            (Some(sec), None) => sec.clone(),
            (None, _) => "no secret loaded".to_string(),
        };
        let extra = self.state.current_secret.as_ref().map(|_| {
            format!(
                "{} key{}",
                filtered.len(),
                if filtered.len() == 1 { "" } else { "s" }
            )
        });

        let inner = render_titled_box(
            frame,
            area,
            &box_title,
            extra.as_deref(),
            self.theme.border,
            self.theme.accent,
            None,
        );
        if inner.height == 0 || inner.width == 0 {
            return;
        }

        let list_area = if show_filter && inner.height > 1 {
            let parts = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Length(1), Constraint::Min(1)])
                .split(inner);
            let default_tf = TextFieldState::new(&self.state.filter);
            let tf = if matches!(self.state.mode, Mode::Filter) {
                self.text_field.as_ref().unwrap_or(&default_tf)
            } else {
                &default_tf
            };
            render_filter_bar(
                frame,
                parts[0],
                FilterBarProps {
                    query: &self.state.filter,
                    field: tf,
                    active: matches!(self.state.mode, Mode::Filter),
                    match_count: filtered.len(),
                    total: self.state.entries.len(),
                    theme: &self.theme,
                },
            );
            parts[1]
        } else {
            inner
        };

        let (editing_id, editing_field) = match &self.state.mode {
            Mode::EditName { entry_id } => (Some(entry_id.as_str()), Some(EditingField::Name)),
            Mode::EditValue { entry_id } => (Some(entry_id.as_str()), Some(EditingField::Value)),
            _ => (None, None),
        };

        let empty_hint = if self.state.filter.is_empty() {
            None
        } else {
            Some("no entries match the search")
        };

        render_secret_list(
            frame,
            list_area,
            &filtered,
            &self.state.original,
            selected_index,
            !dim && self.state.focus_zone == FocusZone::List,
            editing_id,
            editing_field,
            self.text_field.as_ref(),
            empty_hint,
            dim,
            self.state.mask_mode,
            self.state.name_column_offset,
            &self.theme,
        );
    }

    fn render_overlay(&mut self, frame: &mut Frame, middle_area: Rect) {
        let modal_w = ((middle_area.width as usize * 75) / 100)
            .max(20)
            .min(middle_area.width as usize) as u16;
        let modal_h = ((middle_area.height as usize * 85) / 100)
            .max(6)
            .min(middle_area.height as usize) as u16;
        let wide_w = ((middle_area.width as usize * 98) / 100)
            .max(20)
            .min(middle_area.width as usize) as u16;
        let wide_h = ((middle_area.height as usize * 96) / 100)
            .max(6)
            .min(middle_area.height as usize) as u16;

        if self.state.loading {
            let loading_w = ((middle_area.width as usize * 55) / 100)
                .clamp(20, 52)
                .min(middle_area.width as usize) as u16;
            let loading_h = 7u16.min(middle_area.height);
            let rect = centered_rect(middle_area, loading_w, loading_h);
            self.render_loading_modal(frame, rect);
            return;
        }

        match &self.state.mode {
            Mode::Select { .. } => {
                if let Some(sel) = &self.select_state {
                    let rect = centered_rect(middle_area, modal_w, modal_h);
                    render_select_list(frame, rect, sel, &self.theme);
                }
            }
            Mode::ThemeSelect => {
                if let Some(sel) = &self.select_state {
                    let h = ((THEME_NAMES.len() + 5) as u16).min(modal_h);
                    let rect = centered_rect(middle_area, modal_w, h);
                    render_select_list(frame, rect, sel, &self.theme);
                }
            }
            Mode::ValueModal { entry_id, sub } => {
                if let (Some(entry), Some(vm)) = (
                    self.state.entries.iter().find(|e| e.id == *entry_id),
                    &mut self.value_modal,
                ) {
                    let wide = is_json(&entry.value);
                    let rect = if wide {
                        centered_rect(middle_area, wide_w, wide_h)
                    } else {
                        centered_rect(middle_area, modal_w, modal_h)
                    };
                    render_value_editor_modal(
                        frame,
                        rect,
                        entry,
                        *sub,
                        self.state.mask_mode,
                        vm,
                        &self.theme,
                    );
                }
            }
            Mode::ConfirmSave => {
                let changes = compute_changes(&self.state.original, &self.state.entries);
                let rect = centered_rect(middle_area, wide_w, wide_h);
                render_diff_confirm_modal(
                    frame,
                    rect,
                    &changes,
                    &self.state.original,
                    self.state.restart_on_save,
                    &mut self.confirm_save_scroll,
                    &mut self.confirm_save_preview_scroll,
                    self.confirm_save_focus_preview,
                    &self.theme,
                );
            }
            Mode::ConfirmDiscard { pending } => {
                let rect = centered_rect(middle_area, modal_w, 5u16.min(middle_area.height));
                let inner = render_titled_box(
                    frame,
                    rect,
                    "Discard unsaved changes?",
                    None,
                    self.theme.error,
                    self.theme.error,
                    Some(self.theme.panel),
                );
                let verb = if matches!(pending, PendingAction::Quit) {
                    "Quit"
                } else {
                    "Continue"
                };
                let lines = vec![
                    Line::from(format!("You have unsaved edits. {verb} and lose them?")),
                    Line::from(Span::styled(
                        "y confirm · n/Esc cancel",
                        Style::default().add_modifier(Modifier::DIM),
                    )),
                ];
                frame.render_widget(Paragraph::new(lines), inner);
            }
            Mode::ConfirmEditExit {
                entry_id,
                target,
                old_text,
                new_text,
            } => {
                let entry_key = self
                    .state
                    .entries
                    .iter()
                    .find(|e| e.id == *entry_id)
                    .map(|e| e.key.as_str())
                    .unwrap_or("");
                let is_multiline = *target != EditExitTarget::Name
                    && (old_text.contains('\n')
                        || new_text.contains('\n')
                        || is_json(old_text)
                        || is_json(new_text));
                let (w, h) = if is_multiline {
                    (
                        wide_w.min(middle_area.width),
                        wide_h.min(middle_area.height),
                    )
                } else {
                    let h = 10u16.min(middle_area.height);
                    (modal_w.max(52).min(middle_area.width), h)
                };
                let rect = centered_rect(middle_area, w, h);
                render_edit_confirm_modal(
                    frame,
                    rect,
                    *target,
                    entry_key,
                    old_text,
                    new_text,
                    self.edit_confirm_focus,
                    &mut self.edit_confirm_scroll,
                    &self.theme,
                );
            }
            Mode::AuthError { message, .. } => {
                self.render_auth_error_modal(frame, middle_area, modal_w, message);
            }
            Mode::RestartProgress { items } => {
                let h = ((items.len() + 5) as u16).max(6).min(middle_area.height);
                let rect = centered_rect(middle_area, modal_w, h);
                self.render_restart_progress_modal(frame, rect, items);
            }
            Mode::BackupModal => {
                if let Some(bm) = &mut self.backup_modal {
                    let rect = centered_rect(middle_area, wide_w, wide_h);
                    render_backup_modal(frame, rect, bm, &self.state.entries, &self.theme);
                }
            }
            Mode::ExportModal => {
                if let Some(em) = &self.export_modal {
                    let h = 11u16.min(modal_h).max(6).min(middle_area.height);
                    let rect = centered_rect(middle_area, modal_w, h);
                    render_export_modal(frame, rect, em, &self.state.entries, &self.theme);
                }
            }
            Mode::ImportModal => {
                if let Some(im) = &self.import_modal {
                    let h = 14u16.min(modal_h).max(6).min(middle_area.height);
                    let rect = centered_rect(middle_area, modal_w, h);
                    render_import_modal(frame, rect, im, &self.theme);
                }
            }
            Mode::KeyDiff { entry_id } => {
                if let Some(entry) = self.state.entries.iter().find(|e| e.id == *entry_id) {
                    let orig = entry
                        .original_key
                        .as_deref()
                        .and_then(|ok| self.state.original.iter().find(|o| o.key == ok));
                    let wide = is_json(&entry.value) || orig.is_some_and(|o| is_json(&o.value));
                    let rect = if wide {
                        centered_rect(middle_area, wide_w, wide_h)
                    } else {
                        centered_rect(middle_area, modal_w, modal_h)
                    };
                    render_key_diff_modal(
                        frame,
                        rect,
                        entry,
                        orig,
                        &mut self.key_diff_scroll,
                        &self.theme,
                    );
                }
            }
            Mode::ActionMenu { group } => {
                render_action_menu(frame, middle_area, *group, &self.action_menu, &self.theme);
            }
            Mode::Help => {
                let rect = centered_rect(middle_area, modal_w, modal_h);
                render_help_modal(frame, rect, &mut self.help_scroll, &self.theme);
            }
            _ => {}
        }
    }

    fn render_loading_modal(&self, frame: &mut Frame, area: Rect) {
        frame.render_widget(Clear, area);
        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(self.theme.accent).bg(self.theme.panel))
            .style(Style::default().bg(self.theme.panel));
        frame.render_widget(block, area);

        let inner = Rect {
            x: area.x + 2,
            y: area.y + 1,
            width: area.width.saturating_sub(4),
            height: area.height.saturating_sub(2),
        };
        if inner.width == 0 || inner.height == 0 {
            return;
        }

        let scan_inner = (inner.width as usize).max(SCAN_W + 2);
        let travel = scan_inner.saturating_sub(SCAN_W).max(1);
        let cycle = travel * 2;
        let raw = self.ball_tick % cycle;
        let pos = if raw <= travel { raw } else { cycle - raw };
        let trail = scan_inner.saturating_sub(pos + SCAN_W);

        let dim_accent = Style::default()
            .fg(self.theme.accent)
            .add_modifier(Modifier::DIM);
        let accent = Style::default().fg(self.theme.accent);
        let bold_accent = accent.add_modifier(Modifier::BOLD);

        let scan_line = Line::from(vec![
            Span::styled("─".repeat(pos), Style::default().fg(self.theme.border)),
            Span::styled("░", dim_accent),
            Span::styled("▒", accent),
            Span::styled("▓", accent),
            Span::styled("█", bold_accent),
            Span::styled("▓", accent),
            Span::styled("▒", accent),
            Span::styled("░", dim_accent),
            Span::styled("─".repeat(trail), Style::default().fg(self.theme.border)),
        ]);

        let msg = self.state.loading_message.as_deref().unwrap_or("Loading…");

        let lines = vec![
            scan_line,
            Line::default(),
            Line::from(msg.to_string()),
            Line::default(),
            Line::from(Span::styled(
                "^q quit",
                Style::default().fg(self.theme.muted),
            )),
        ];
        frame.render_widget(Paragraph::new(lines), inner);
    }

    fn render_auth_error_modal(
        &self,
        frame: &mut Frame,
        middle_area: Rect,
        modal_w: u16,
        message: &str,
    ) {
        let width = modal_w.max(36).min(middle_area.width);
        let content_w = width.saturating_sub(4).max(10) as usize;
        let max_msg_lines = middle_area.height.saturating_sub(9).max(1) as usize;
        let sanitized = crate::util::text::sanitize_for_terminal(message);
        let wrapped = wrap_error_lines(&sanitized, content_w, max_msg_lines);

        // borders (2) + msg lines + blank (1) + helper (1) + blank (1) + buttons (1) + footer (1)
        let desired_h = (wrapped.len() as u16).saturating_add(7);
        let rect = centered_rect(middle_area, width, desired_h.min(middle_area.height));
        let inner = render_titled_box(
            frame,
            rect,
            "Authentication required",
            None,
            self.theme.error,
            self.theme.error,
            Some(self.theme.panel),
        );

        let dim = Style::default().fg(self.theme.muted);
        let primary_style = if self.auth_error_focus == AuthErrorButton::SignIn {
            Style::default()
                .bg(self.theme.accent)
                .fg(self.theme.on)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
                .fg(self.theme.accent)
                .add_modifier(Modifier::BOLD)
        };
        let retry_style = if self.auth_error_focus == AuthErrorButton::Retry {
            Style::default()
                .bg(self.theme.accent)
                .fg(self.theme.on)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(self.theme.muted)
        };
        let cancel_style = if self.auth_error_focus == AuthErrorButton::Cancel {
            Style::default()
                .bg(self.theme.error)
                .fg(self.theme.on)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(self.theme.muted)
        };

        let sign_in_label = if inner.width >= 52 {
            " Sign in with Google [l] "
        } else {
            " Sign in [l] "
        };
        let sign_in_span = if self.auth_error_focus == AuthErrorButton::SignIn {
            Span::styled(format!("▸{sign_in_label}"), primary_style)
        } else {
            Span::styled(format!("[{sign_in_label}]"), primary_style)
        };
        let retry_span = if self.auth_error_focus == AuthErrorButton::Retry {
            Span::styled("▸ Retry [r] ", retry_style)
        } else {
            Span::styled("[ Retry [r] ]", retry_style)
        };
        let cancel_span = if self.auth_error_focus == AuthErrorButton::Cancel {
            Span::styled("▸ Cancel [Esc] ", cancel_style)
        } else {
            Span::styled("[ Cancel [Esc] ]", cancel_style)
        };

        let mut lines: Vec<Line> = wrapped.into_iter().map(Line::from).collect();
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "Sign in runs gcloud auth login in your browser, then retries.",
            dim,
        )));
        lines.push(Line::from(""));
        lines.push(
            Line::from(vec![
                sign_in_span,
                Span::raw("  "),
                retry_span,
                Span::raw("  "),
                cancel_span,
            ])
            .alignment(Alignment::Center),
        );
        lines.push(
            Line::from(Span::styled(
                "Tab/←/→ select · Enter confirm · l sign in · r retry · Esc dismiss",
                dim,
            ))
            .alignment(Alignment::Center),
        );

        frame.render_widget(Paragraph::new(lines), inner);
    }

    fn render_restart_progress_modal(&self, frame: &mut Frame, area: Rect, items: &[RestartItem]) {
        let extra = format!(
            "{} deployment{}",
            items.len(),
            if items.len() == 1 { "" } else { "s" }
        );
        let inner = render_titled_box(
            frame,
            area,
            "Rolling restart",
            Some(&extra),
            self.theme.border,
            self.theme.accent,
            Some(self.theme.panel),
        );
        if inner.width == 0 || inner.height == 0 {
            return;
        }

        let all_done = items
            .iter()
            .all(|i| matches!(i.status, RestartStatus::Done | RestartStatus::Error));
        let done_count = items
            .iter()
            .filter(|i| i.status == RestartStatus::Done)
            .count();
        let err_count = items
            .iter()
            .filter(|i| i.status == RestartStatus::Error)
            .count();

        let dim = Style::default().add_modifier(Modifier::DIM);
        let mut lines = Vec::new();
        for item in items {
            let (icon, color) = match item.status {
                RestartStatus::Running => (
                    SPINNER[self.restart_tick % SPINNER.len()],
                    self.theme.accent,
                ),
                RestartStatus::Done => ("✓", self.theme.success),
                RestartStatus::Error => ("✗", self.theme.error),
                RestartStatus::Pending => ("·", self.theme.accent),
            };
            let mut spans = vec![
                Span::styled(icon, Style::default().fg(color)),
                Span::raw(format!(
                    " {}",
                    crate::util::text::sanitize_single_line(&item.name)
                )),
            ];
            if item.status != RestartStatus::Pending {
                let label = match item.status {
                    RestartStatus::Running => " running",
                    RestartStatus::Done => " done",
                    RestartStatus::Error => " error",
                    RestartStatus::Pending => "",
                };
                spans.push(Span::styled(label, dim));
            }
            lines.push(Line::from(spans));
        }
        lines.push(Line::default());

        if all_done {
            let mut summary = String::new();
            if done_count > 0 {
                summary.push_str(&format!("{done_count} restarted"));
            }
            if err_count > 0 {
                if done_count > 0 {
                    summary.push_str(", ");
                }
                summary.push_str(&format!("{err_count} failed"));
            }
            summary.push_str(" — Enter/Esc to close");
            lines.push(Line::from(summary));
        } else {
            lines.push(Line::from(Span::styled(
                "Esc to dismiss (restart continues in background)",
                dim,
            )));
        }
        frame.render_widget(Paragraph::new(lines), inner);
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

fn wrap_error_lines(text: &str, max_width: usize, max_lines: usize) -> Vec<String> {
    if max_width == 0 || max_lines == 0 {
        return Vec::new();
    }
    let mut lines: Vec<String> = Vec::new();
    for raw_line in text.split('\n') {
        if raw_line.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut current = String::new();
        let mut current_w = 0usize;
        for word in raw_line.split_whitespace() {
            let word_w = crate::util::text::display_width(word);
            let sep = if current.is_empty() { 0 } else { 1 };
            if current_w + sep + word_w <= max_width {
                if sep == 1 {
                    current.push(' ');
                    current_w += 1;
                }
                current.push_str(word);
                current_w += word_w;
            } else {
                if !current.is_empty() {
                    lines.push(current);
                    current = String::new();
                    current_w = 0;
                }
                if word_w <= max_width {
                    current.push_str(word);
                    current_w = word_w;
                } else {
                    for ch in word.chars() {
                        let cw = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
                        if current_w + cw > max_width && !current.is_empty() {
                            lines.push(current);
                            current = String::new();
                            current_w = 0;
                        }
                        current.push(ch);
                        current_w += cw;
                    }
                }
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    if lines.len() > max_lines {
        lines.truncate(max_lines);
        if let Some(last) = lines.last_mut() {
            *last = crate::util::text::truncate_display(&format!("{last}…"), max_width);
        }
    }
    lines
}

fn centered_rect(area: Rect, width: u16, height: u16) -> Rect {
    let w = width.min(area.width);
    let h = height.min(area.height);
    let x = area.x + (area.width.saturating_sub(w)) / 2;
    let y = area.y + (area.height.saturating_sub(h)) / 2;
    Rect {
        x,
        y,
        width: w,
        height: h,
    }
}

fn restore_terminal(kitty_enabled: bool) {
    let _ = disable_raw_mode();
    let mut out = io::stdout();
    if kitty_enabled {
        let _ = execute!(out, PopKeyboardEnhancementFlags);
    }
    let _ = execute!(
        out,
        crossterm::cursor::Show,
        DisableMouseCapture,
        DisableBracketedPaste,
        LeaveAlternateScreen
    );
}

struct TermGuard {
    kitty_enabled: bool,
}

impl Drop for TermGuard {
    fn drop(&mut self) {
        restore_terminal(self.kitty_enabled);
    }
}

/// Run the interactive Ratatui TUI against the default kubeconfig.
pub async fn run() -> anyhow::Result<()> {
    run_with_options(false).await
}

/// Run the interactive Ratatui TUI, optionally using the in-memory mock backend.
pub async fn run_with_options(mock: bool) -> anyhow::Result<()> {
    let kitty_enabled = matches!(supports_keyboard_enhancement(), Ok(true));
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_terminal(kitty_enabled);
        prev_hook(info);
    }));

    enable_raw_mode()?;
    let _guard = TermGuard { kitty_enabled };
    let mut stdout = io::stdout();
    execute!(
        stdout,
        EnterAlternateScreen,
        EnableBracketedPaste,
        EnableMouseCapture
    )?;
    if kitty_enabled {
        let _ = execute!(
            stdout,
            PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
        );
    }
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let res = run_loop(&mut terminal, mock).await;
    let _ = terminal.show_cursor();
    res
}

async fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    mock: bool,
) -> anyhow::Result<()> {
    let mut app = App::new_with_mock(mock);
    app.spawn_init();

    let (term_tx, mut term_rx) = mpsc::unbounded_channel::<Event>();
    let paused = Arc::new(AtomicBool::new(false));
    let stop = Arc::new(AtomicBool::new(false));

    let paused_reader = paused.clone();
    let stop_reader = stop.clone();
    std::thread::spawn(move || {
        while !stop_reader.load(Ordering::Relaxed) {
            if paused_reader.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            if matches!(poll(Duration::from_millis(50)), Ok(true))
                && let Ok(ev) = read()
                && term_tx.send(ev).is_err()
            {
                break;
            }
        }
    });

    let mut tick_interval = tokio::time::interval(Duration::from_millis(60));

    loop {
        if app.needs_clear {
            app.needs_clear = false;
            let _ = terminal.clear();
        }
        terminal.draw(|f| app.render(f))?;

        if app.should_quit {
            break;
        }

        let needs_tick = app.state.loading
            || matches!(app.state.mode, Mode::RestartProgress { .. })
            || app.status_deadline.is_some();

        tokio::select! {
            Some(app_ev) = app.rx.recv() => {
                app.handle_event(app_ev);
                while let Ok(more) = app.rx.try_recv() {
                    app.handle_event(more);
                }
            }
            Some(term_ev) = term_rx.recv() => {
                match term_ev {
                    Event::Key(key) => {
                        let size = terminal.size()?;
                        app.handle_key(key, terminal, &paused, (size.width, size.height));
                    }
                    Event::Paste(text) => {
                        app.handle_paste(&text);
                    }
                    Event::Mouse(mouse) => {
                        app.handle_mouse(mouse);
                    }
                    Event::Resize(_, _) => {}
                    _ => {}
                }
            }
            _ = tokio::signal::ctrl_c() => {
                app.should_quit = true;
            }
            _ = tick_interval.tick(), if needs_tick => {
                if app.state.loading {
                    app.ball_tick = app.ball_tick.wrapping_add(1);
                }
                if matches!(app.state.mode, Mode::RestartProgress { .. }) {
                    app.restart_tick = app.restart_tick.wrapping_add(1);
                }
                if let Some(deadline) = app.status_deadline
                    && Instant::now() >= deadline
                {
                    app.dispatch(Action::SetStatus(None));
                }
            }
        }
    }

    stop.store(true, Ordering::Relaxed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyModifiers;

    use super::*;

    #[test]
    fn vertical_focus_transitions_between_toolbar_and_list() {
        let mut app = App::new();
        app.end_loading();
        app.dispatch(Action::LoadedSecret {
            loaded: LoadedSecret {
                name: "app".to_string(),
                namespace: "default".to_string(),
                secret_type: "Opaque".to_string(),
                resource_version: Some("1".to_string()),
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
            },
            focus_list: false,
        });
        assert_eq!(app.state.focus_zone, FocusZone::Toolbar);

        // Up in toolbar stays in toolbar
        app.handle_browse_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(app.state.focus_zone, FocusZone::Toolbar);

        // Down in toolbar moves focus to list (top row)
        app.handle_browse_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(app.state.focus_zone, FocusZone::List);
        assert_eq!(app.state.selected_index, 0);

        // Down moves to second row; Up moves back to first row (still in list)
        app.handle_browse_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(app.state.selected_index, 1);
        app.handle_browse_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(app.state.focus_zone, FocusZone::List);
        assert_eq!(app.state.selected_index, 0);

        // Up on top row moves focus back to toolbar
        app.handle_browse_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(app.state.focus_zone, FocusZone::Toolbar);

        // Tab still switches to List
        app.handle_browse_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.state.focus_zone, FocusZone::List);

        // Alt+h / Option+h ('˙') rotates mask mode: Smart -> Reveal -> HideAll -> Smart
        assert_eq!(app.state.mask_mode, MaskMode::Smart);
        app.send_key(
            KeyEvent::new(KeyCode::Char('h'), KeyModifiers::ALT),
            (100, 30),
        );
        assert_eq!(app.state.mask_mode, MaskMode::Reveal);
        app.send_key(
            KeyEvent::new(KeyCode::Char('˙'), KeyModifiers::NONE),
            (100, 30),
        );
        assert_eq!(app.state.mask_mode, MaskMode::HideAll);
        app.send_key(
            KeyEvent::new(KeyCode::Char('H'), KeyModifiers::ALT),
            (100, 30),
        );
        assert_eq!(app.state.mask_mode, MaskMode::Smart);

        // Bare 'H' (ANSI CSI Home trailing byte) must NOT rotate mask mode
        app.send_key(
            KeyEvent::new(KeyCode::Char('H'), KeyModifiers::SHIFT),
            (100, 30),
        );
        assert_eq!(app.state.mask_mode, MaskMode::Smart);
        app.send_key(
            KeyEvent::new(KeyCode::Char('H'), KeyModifiers::NONE),
            (100, 30),
        );
        assert_eq!(app.state.mask_mode, MaskMode::Smart);

        // Shift+Enter edits the key name
        app.handle_browse_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT));
        assert!(matches!(app.state.mode, Mode::EditName { .. }));
    }

    #[test]
    fn browse_modifier_keybindings_and_csi_safety() {
        let mut app = App::new_with_mock(true);
        app.end_loading();
        app.dispatch(Action::LoadedSecret {
            loaded: LoadedSecret {
                name: "app".to_string(),
                namespace: "default".to_string(),
                secret_type: "Opaque".to_string(),
                resource_version: Some("1".to_string()),
                entries: vec![
                    Entry {
                        id: "e1".to_string(),
                        key: "ALPHA".to_string(),
                        value: "one".to_string(),
                        original_key: Some("ALPHA".to_string()),
                        binary: false,
                        raw_bytes: None,
                    },
                    Entry {
                        id: "e2".to_string(),
                        key: "BETA".to_string(),
                        value: "two".to_string(),
                        original_key: Some("BETA".to_string()),
                        binary: false,
                        raw_bytes: None,
                    },
                ],
            },
            focus_list: true,
        });

        // Bare CSI trap and removed action keys do NOTHING in Browse mode (List focus)
        let before_cols = app.state.name_column_offset;
        for bare in [
            'B', 'H', '[', ']', 'E', 'I', 'T', 't', 's', 'r', 'x', '<', '>',
        ] {
            app.send_key(
                KeyEvent::new(KeyCode::Char(bare), KeyModifiers::NONE),
                (120, 32),
            );
            assert_eq!(
                app.state.mode,
                Mode::Browse,
                "bare '{bare}' must not leave Browse mode"
            );
            assert_eq!(app.state.mask_mode, MaskMode::Smart);
            assert_eq!(app.state.name_column_offset, before_cols);
            assert_eq!(app.state.entries.len(), 2);
        }

        // Removed Ctrl/Alt chords do NOTHING in Browse mode
        for ev in [
            KeyEvent::new(KeyCode::Char('T'), KeyModifiers::SHIFT),
            KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL),
            KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL),
            KeyEvent::new(KeyCode::Char('x'), KeyModifiers::CONTROL),
            KeyEvent::new(KeyCode::Char('v'), KeyModifiers::CONTROL),
            KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL),
            KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL),
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::ALT),
            KeyEvent::new(KeyCode::Char('r'), KeyModifiers::ALT),
            KeyEvent::new(KeyCode::Char('b'), KeyModifiers::ALT),
            KeyEvent::new(KeyCode::Char('a'), KeyModifiers::ALT),
            KeyEvent::new(KeyCode::Char('d'), KeyModifiers::ALT),
            KeyEvent::new(KeyCode::Char('n'), KeyModifiers::ALT),
            KeyEvent::new(KeyCode::Char('['), KeyModifiers::ALT),
            KeyEvent::new(KeyCode::Char(']'), KeyModifiers::ALT),
        ] {
            app.send_key(ev, (120, 32));
            assert_eq!(app.state.mode, Mode::Browse, "{ev:?} must be ignored");
            assert_eq!(app.state.entries.len(), 2);
            assert_eq!(app.state.name_column_offset, before_cols);
        }

        // Vim j/k/h/l and safe list letters ignored when CONTROL or ALT is held
        app.send_key(
            KeyEvent::new(KeyCode::Char('j'), KeyModifiers::ALT),
            (120, 32),
        );
        assert_eq!(app.state.selected_index, 0);
        app.send_key(
            KeyEvent::new(KeyCode::Char('j'), KeyModifiers::CONTROL),
            (120, 32),
        );
        assert_eq!(app.state.selected_index, 0);
        app.send_key(
            KeyEvent::new(KeyCode::Char(':'), KeyModifiers::ALT),
            (120, 32),
        );
        assert_eq!(app.state.mode, Mode::Browse);

        // Ctrl+T opens theme selector
        app.send_key(
            KeyEvent::new(KeyCode::Char('t'), KeyModifiers::CONTROL),
            (120, 32),
        );
        assert_eq!(app.state.mode, Mode::ThemeSelect);
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));

        // `:` Action Menu -> `f` File -> `e` Export / `i` Import
        app.send_key(
            KeyEvent::new(KeyCode::Char(':'), KeyModifiers::NONE),
            (120, 32),
        );
        assert_eq!(
            app.state.mode,
            Mode::ActionMenu {
                group: ActionMenuGroup::Root
            }
        );
        app.send_key(
            KeyEvent::new(KeyCode::Char('f'), KeyModifiers::NONE),
            (120, 32),
        );
        assert_eq!(
            app.state.mode,
            Mode::ActionMenu {
                group: ActionMenuGroup::File
            }
        );
        // Backspace goes back to Root
        app.send_key(
            KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE),
            (120, 32),
        );
        assert_eq!(
            app.state.mode,
            Mode::ActionMenu {
                group: ActionMenuGroup::Root
            }
        );
        // Backspace at Root cancels to Browse
        app.send_key(
            KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE),
            (120, 32),
        );
        assert_eq!(app.state.mode, Mode::Browse);

        // `: f e` -> ExportModal
        for ch in [':', 'f', 'e'] {
            app.send_key(
                KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE),
                (120, 32),
            );
        }
        assert_eq!(app.state.mode, Mode::ExportModal);
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));

        // `: f i` -> ImportModal
        for ch in [':', 'f', 'i'] {
            app.send_key(
                KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE),
                (120, 32),
            );
        }
        assert_eq!(app.state.mode, Mode::ImportModal);
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));

        // Direct `v` opens ValueModal (View)
        app.send_key(
            KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE),
            (120, 32),
        );
        assert!(matches!(
            app.state.mode,
            Mode::ValueModal {
                sub: ModalSub::View,
                ..
            }
        ));
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));

        // Direct `n` opens EditName
        app.send_key(
            KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE),
            (120, 32),
        );
        assert!(matches!(app.state.mode, Mode::EditName { .. }));
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));

        // Direct `a` adds entry
        app.send_key(
            KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE),
            (120, 32),
        );
        assert!(matches!(app.state.mode, Mode::EditName { .. }));
        assert_eq!(app.state.entries.len(), 3);
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));
        app.dispatch(Action::Undo);
        assert_eq!(app.state.entries.len(), 2);

        // `: v r` enters Resize mode; h/l/Left/Right resize; Enter/Esc exits
        for ch in [':', 'v', 'r'] {
            app.send_key(
                KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE),
                (120, 32),
            );
        }
        assert_eq!(app.state.mode, Mode::Resize);
        let c0 = app.state.name_column_offset;
        app.send_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE), (120, 32));
        assert_eq!(app.state.name_column_offset, c0 + 1);
        app.send_key(
            KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE),
            (120, 32),
        );
        assert_eq!(app.state.name_column_offset, c0 + 2);
        app.send_key(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE), (120, 32));
        assert_eq!(app.state.name_column_offset, c0 + 1);
        app.send_key(
            KeyEvent::new(KeyCode::Char('h'), KeyModifiers::NONE),
            (120, 32),
        );
        assert_eq!(app.state.name_column_offset, c0);
        app.send_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), (120, 32));
        assert_eq!(app.state.mode, Mode::Browse);

        // Dirty edits: `d` opens KeyDiff, `Ctrl+S` opens ConfirmSave, `: s x` Reset, `: s r` Reload
        app.dispatch(Action::CommitValue {
            entry_id: "e1".to_string(),
            value: "changed".to_string(),
        });
        app.send_key(KeyEvent::new(KeyCode::Home, KeyModifiers::NONE), (120, 32));
        app.send_key(
            KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE),
            (120, 32),
        );
        assert!(matches!(app.state.mode, Mode::KeyDiff { .. }));
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));

        app.send_key(
            KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            (120, 32),
        );
        assert_eq!(app.state.mode, Mode::ConfirmSave);
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));

        for ch in [':', 's', 'x'] {
            app.send_key(
                KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE),
                (120, 32),
            );
        }
        assert!(matches!(app.state.mode, Mode::ConfirmDiscard { .. }));
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));

        for ch in [':', 's', 'r'] {
            app.send_key(
                KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE),
                (120, 32),
            );
        }
        assert!(matches!(
            app.state.mode,
            Mode::ConfirmDiscard {
                pending: PendingAction::Reload
            }
        ));
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));

        // Toolbar Alt+h ignored by vim 'h' (does not move toolbar index)
        app.dispatch(Action::FocusZone(FocusZone::Toolbar));
        app.dispatch(Action::ToolbarMove(2));
        let idx = app.state.toolbar_index;
        app.send_key(
            KeyEvent::new(KeyCode::Char('h'), KeyModifiers::ALT),
            (120, 32),
        );
        assert_eq!(app.state.toolbar_index, idx);
        assert_eq!(app.state.mask_mode, MaskMode::Reveal);
    }

    #[test]
    fn action_menu_all_groups_and_subcommands() {
        let mut app = App::new_with_mock(true);
        app.end_loading();
        app.dispatch(Action::LoadedSecret {
            loaded: LoadedSecret {
                name: "app".to_string(),
                namespace: "default".to_string(),
                secret_type: "Opaque".to_string(),
                resource_version: Some("1".to_string()),
                entries: vec![
                    Entry {
                        id: "e1".to_string(),
                        key: "ALPHA".to_string(),
                        value: "one".to_string(),
                        original_key: Some("ALPHA".to_string()),
                        binary: false,
                        raw_bytes: None,
                    },
                    Entry {
                        id: "e2".to_string(),
                        key: "BETA".to_string(),
                        value: "two".to_string(),
                        original_key: Some("BETA".to_string()),
                        binary: false,
                        raw_bytes: None,
                    },
                ],
            },
            focus_list: true,
        });

        // Escape cancels from root and subgroup
        app.send_key(
            KeyEvent::new(KeyCode::Char(':'), KeyModifiers::NONE),
            (120, 32),
        );
        assert_eq!(
            app.state.mode,
            Mode::ActionMenu {
                group: ActionMenuGroup::Root
            }
        );
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));
        assert_eq!(app.state.mode, Mode::Browse);

        app.send_key(
            KeyEvent::new(KeyCode::Char(':'), KeyModifiers::NONE),
            (120, 32),
        );
        app.send_key(
            KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE),
            (120, 32),
        );
        assert_eq!(
            app.state.mode,
            Mode::ActionMenu {
                group: ActionMenuGroup::Entry
            }
        );
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));
        assert_eq!(app.state.mode, Mode::Browse);

        // `: e a` add, `: e n` rename, `: e v` view, `: e d` delete, `: s u` undo, `: s R` redo
        for ch in [':', 'e', 'a'] {
            app.send_key(
                KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE),
                (120, 32),
            );
        }
        assert!(matches!(app.state.mode, Mode::EditName { .. }));
        assert_eq!(app.state.entries.len(), 3);
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));
        assert_eq!(app.state.entries.len(), 2);

        for ch in [':', 'e', 'n'] {
            app.send_key(
                KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE),
                (120, 32),
            );
        }
        assert!(matches!(app.state.mode, Mode::EditName { .. }));
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));

        for ch in [':', 'e', 'v'] {
            app.send_key(
                KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE),
                (120, 32),
            );
        }
        assert!(matches!(
            app.state.mode,
            Mode::ValueModal {
                sub: ModalSub::View,
                ..
            }
        ));
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));

        for ch in [':', 'e', 'd'] {
            app.send_key(
                KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE),
                (120, 32),
            );
        }
        assert_eq!(app.state.mode, Mode::Browse);
        assert_eq!(app.state.entries.len(), 1);

        for ch in [':', 's', 'u'] {
            app.send_key(
                KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE),
                (120, 32),
            );
        }
        assert_eq!(app.state.entries.len(), 2);

        for ch in [':', 's', 'R'] {
            app.send_key(
                KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE),
                (120, 32),
            );
        }
        assert_eq!(app.state.entries.len(), 1);

        // Undo back to 2
        app.send_key(
            KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL),
            (120, 32),
        );
        assert_eq!(app.state.entries.len(), 2);

        // `: v m` cycles masking, `: v t` opens theme select, `: v ?` opens help
        assert_eq!(app.state.mask_mode, MaskMode::Smart);
        for ch in [':', 'v', 'm'] {
            app.send_key(
                KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE),
                (120, 32),
            );
        }
        assert_eq!(app.state.mode, Mode::Browse);
        assert_eq!(app.state.mask_mode, MaskMode::Reveal);

        for ch in [':', 'v', 't'] {
            app.send_key(
                KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE),
                (120, 32),
            );
        }
        assert_eq!(app.state.mode, Mode::ThemeSelect);
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));

        for ch in [':', 'v', '?'] {
            app.send_key(
                KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE),
                (120, 32),
            );
        }
        assert_eq!(app.state.mode, Mode::Help);
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));
        assert_eq!(app.state.mode, Mode::Browse);

        // `: b` opens Backups group (`k` / `a`)
        app.send_key(
            KeyEvent::new(KeyCode::Char(':'), KeyModifiers::NONE),
            (120, 32),
        );
        app.send_key(
            KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE),
            (120, 32),
        );
        assert_eq!(
            app.state.mode,
            Mode::ActionMenu {
                group: ActionMenuGroup::Backups
            }
        );
        app.send_key(
            KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE),
            (120, 32),
        );
        assert_eq!(
            app.state.mode,
            Mode::ActionMenu {
                group: ActionMenuGroup::Root
            }
        );
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));

        // Render ActionMenu and Resize mode without panicking
        {
            let backend = ratatui::backend::TestBackend::new(100, 30);
            let mut terminal = Terminal::new(backend).unwrap();

            app.dispatch(Action::OpenActionMenu(ActionMenuGroup::Root));
            terminal.draw(|f| app.draw_frame(f)).unwrap();
            let root_text: String = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect();
            assert!(root_text.contains("Actions"));
            assert!(root_text.contains("File"));
            assert!(root_text.contains("Secret"));
            assert!(root_text.contains("Backups"));
            assert!(root_text.contains("Entry"));
            assert!(root_text.contains("View"));

            app.dispatch(Action::OpenActionMenu(ActionMenuGroup::File));
            terminal.draw(|f| app.draw_frame(f)).unwrap();
            let file_text: String = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect();
            assert!(file_text.contains("Actions › File"));
            assert!(file_text.contains("←/Bksp back · / search · Esc cancel"));

            app.dispatch(Action::OpenResize);
            terminal.draw(|f| app.draw_frame(f)).unwrap();
            let resize_text: String = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect();
            assert!(resize_text.contains("RESIZE"));
            assert!(resize_text.contains("resize split"));
        }
    }

    #[test]
    fn action_menu_arrow_navigation_and_search() {
        let mut app = App::new_with_mock(true);
        app.end_loading();
        app.dispatch(Action::LoadedSecret {
            loaded: LoadedSecret {
                name: "app".to_string(),
                namespace: "default".to_string(),
                secret_type: "Opaque".to_string(),
                resource_version: Some("1".to_string()),
                entries: vec![Entry {
                    id: "e1".to_string(),
                    key: "ALPHA".to_string(),
                    value: "one".to_string(),
                    original_key: Some("ALPHA".to_string()),
                    binary: false,
                    raw_bytes: None,
                }],
            },
            focus_list: true,
        });

        // Open Root menu with `:` -> selected starts at 0 (File)
        app.send_key(
            KeyEvent::new(KeyCode::Char(':'), KeyModifiers::NONE),
            (120, 32),
        );
        assert_eq!(
            app.state.mode,
            Mode::ActionMenu {
                group: ActionMenuGroup::Root
            }
        );
        assert_eq!(app.action_menu.selected, 0);

        // `Up` wraps from 0 to 4 (View), `Down` wraps back to 0 (File)
        app.send_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE), (120, 32));
        assert_eq!(app.action_menu.selected, 4);
        app.send_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE), (120, 32));
        assert_eq!(app.action_menu.selected, 0);

        // `Left` in Root is a no-op
        app.send_key(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE), (120, 32));
        assert_eq!(
            app.state.mode,
            Mode::ActionMenu {
                group: ActionMenuGroup::Root
            }
        );

        // Move to View (index 4) and drill in with `Right`
        app.send_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE), (120, 32));
        app.send_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE), (120, 32));
        assert_eq!(
            app.state.mode,
            Mode::ActionMenu {
                group: ActionMenuGroup::View
            }
        );
        assert_eq!(app.action_menu.selected, 0);

        // `Left` returns to Root restoring highlight on View (index 4)
        app.send_key(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE), (120, 32));
        assert_eq!(
            app.state.mode,
            Mode::ActionMenu {
                group: ActionMenuGroup::Root
            }
        );
        assert_eq!(app.action_menu.selected, 4);

        // `Enter` opens View, move down twice to Resize (`r`), `Enter` activates Resize mode
        app.send_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), (120, 32));
        assert_eq!(
            app.state.mode,
            Mode::ActionMenu {
                group: ActionMenuGroup::View
            }
        );
        app.send_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE), (120, 32));
        app.send_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE), (120, 32));
        assert_eq!(app.action_menu.selected, 2);
        app.send_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), (120, 32));
        assert_eq!(app.state.mode, Mode::Resize);
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));
        assert_eq!(app.state.mode, Mode::Browse);

        // Search mode: `/` filters across all groups
        app.send_key(
            KeyEvent::new(KeyCode::Char(':'), KeyModifiers::NONE),
            (120, 32),
        );
        app.send_key(
            KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE),
            (120, 32),
        );
        assert!(app.action_menu.is_searching());

        // Type `exp` -> matches File › Export
        for ch in ['e', 'x', 'p'] {
            app.send_key(
                KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE),
                (120, 32),
            );
        }
        let exp_matches = search_items(&app.action_menu.query);
        assert_eq!(exp_matches.len(), 1);
        assert_eq!(exp_matches[0].group, ActionMenuGroup::File);
        assert_eq!(exp_matches[0].item.key, "e");

        // Render search popup cleanly
        {
            let backend = ratatui::backend::TestBackend::new(100, 30);
            let mut terminal = Terminal::new(backend).unwrap();
            terminal.draw(|f| app.draw_frame(f)).unwrap();
            let text: String = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect();
            assert!(text.contains("Actions › Search"));
            assert!(text.contains("Search: exp"));
            assert!(text.contains("File › Export"));
            assert!(text.contains("Esc clear search"));
        }

        // First `Esc` clears search without closing menu; second `Esc` closes menu
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));
        assert!(!app.action_menu.is_searching());
        assert_eq!(
            app.state.mode,
            Mode::ActionMenu {
                group: ActionMenuGroup::Root
            }
        );
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));
        assert_eq!(app.state.mode, Mode::Browse);

        // Search by shortcut key sequence `fe` -> executes Export modal on `Enter`
        app.send_key(
            KeyEvent::new(KeyCode::Char(':'), KeyModifiers::NONE),
            (120, 32),
        );
        app.send_key(
            KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE),
            (120, 32),
        );
        for ch in ['f', 'e'] {
            app.send_key(
                KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE),
                (120, 32),
            );
        }
        assert_eq!(search_items(&app.action_menu.query).len(), 1);
        app.send_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), (120, 32));
        assert_eq!(app.state.mode, Mode::ExportModal);
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (120, 32));
        assert_eq!(app.state.mode, Mode::Browse);

        // Search with no matches renders empty state safely
        app.send_key(
            KeyEvent::new(KeyCode::Char(':'), KeyModifiers::NONE),
            (120, 32),
        );
        app.send_key(
            KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE),
            (120, 32),
        );
        for ch in ['z', 'z', 'z'] {
            app.send_key(
                KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE),
                (120, 32),
            );
        }
        {
            let backend = ratatui::backend::TestBackend::new(100, 30);
            let mut terminal = Terminal::new(backend).unwrap();
            terminal.draw(|f| app.draw_frame(f)).unwrap();
            let text: String = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect();
            assert!(text.contains("No matching commands."));
        }
    }

    #[test]
    fn linux_keybindings_repeat_f2_alt_and_uppercase_ctrl() {
        let mut app = App::new();
        app.end_loading();
        app.dispatch(Action::LoadedSecret {
            loaded: LoadedSecret {
                name: "app".to_string(),
                namespace: "default".to_string(),
                secret_type: "Opaque".to_string(),
                resource_version: Some("1".to_string()),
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
            },
            focus_list: true,
        });

        // KeyEventKind::Repeat (emitted by Kitty/WezTerm/Foot/Ghostty on Linux) is accepted
        let mut repeat_down = KeyEvent::new(KeyCode::Down, KeyModifiers::NONE);
        repeat_down.kind = KeyEventKind::Repeat;
        app.send_key(repeat_down, (100, 30));
        assert_eq!(app.state.selected_index, 1);

        // KeyEventKind::Release is still ignored
        let mut release_up = KeyEvent::new(KeyCode::Up, KeyModifiers::NONE);
        release_up.kind = KeyEventKind::Release;
        app.send_key(release_up, (100, 30));
        assert_eq!(app.state.selected_index, 1);

        // Alt+h rotates mask mode on Linux
        assert_eq!(app.state.mask_mode, MaskMode::Smart);
        app.send_key(
            KeyEvent::new(KeyCode::Char('h'), KeyModifiers::ALT),
            (100, 30),
        );
        assert_eq!(app.state.mask_mode, MaskMode::Reveal);

        // F2 enters inline key-name edit mode (fallback for Shift+Enter on VTE/xterm/tmux)
        app.send_key(KeyEvent::new(KeyCode::F(2), KeyModifiers::NONE), (100, 30));
        assert!(matches!(app.state.mode, Mode::EditName { .. }));
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));
        assert!(matches!(app.state.mode, Mode::Browse));

        // Delete and Backspace delete selected entry; Ctrl+U (uppercase CapsLock too) undoes
        app.send_key(
            KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE),
            (100, 30),
        );
        assert_eq!(app.state.entries.len(), 1);
        app.send_key(
            KeyEvent::new(KeyCode::Char('U'), KeyModifiers::CONTROL),
            (100, 30),
        );
        assert_eq!(app.state.entries.len(), 2);

        app.send_key(
            KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE),
            (100, 30),
        );
        assert_eq!(app.state.entries.len(), 1);
        app.send_key(
            KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL),
            (100, 30),
        );
        assert_eq!(app.state.entries.len(), 2);
    }

    #[test]
    fn auth_error_modal_renders_sign_in_button_and_wraps_multiline_output() {
        let mut app = App::new_with_mock(true);
        app.end_loading();
        let err = K8sErr {
            message: "ERROR: (gcloud.auth.print-access-token) You do not currently have an active account selected.\nPlease run: gcloud auth login\n\x1b[31mRAW_ANSI\x1b[0m"
                .to_string(),
            is_auth: true,
        };
        app.set_auth_or_error(err, RetryAction::LoadNamespaces);
        assert!(app.needs_clear);
        assert_eq!(app.auth_error_focus, AuthErrorButton::SignIn);
        assert!(matches!(app.state.mode, Mode::AuthError { .. }));

        let backend = ratatui::backend::TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| app.draw_frame(f)).unwrap();

        let buf = terminal.backend().buffer();
        let mut text = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                text.push_str(buf[(x, y)].symbol());
            }
            text.push('\n');
        }
        assert!(text.contains("Authentication required"));
        assert!(text.contains("Sign in with Google [l]"));
        assert!(text.contains("Retry [r]"));
        assert!(text.contains("Cancel [Esc]"));
        assert!(text.contains("active account"));
        // ESC sequences must be neutralized
        assert!(!text.contains('\x1b'));
    }

    #[test]
    fn auth_error_modal_button_focus_navigation_and_actions() {
        let mut app = App::new_with_mock(true);
        app.end_loading();
        app.set_auth_or_error(
            K8sErr {
                message: "Authentication failed.".to_string(),
                is_auth: true,
            },
            RetryAction::LoadNamespaces,
        );
        assert_eq!(app.auth_error_focus, AuthErrorButton::SignIn);

        app.send_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE), (100, 30));
        assert_eq!(app.auth_error_focus, AuthErrorButton::Retry);

        app.send_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE), (100, 30));
        assert_eq!(app.auth_error_focus, AuthErrorButton::Cancel);

        app.send_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE), (100, 30));
        assert_eq!(app.auth_error_focus, AuthErrorButton::SignIn);

        app.send_key(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE), (100, 30));
        assert_eq!(app.auth_error_focus, AuthErrorButton::Cancel);

        // Enter on Cancel dismisses modal
        app.send_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), (100, 30));
        assert!(matches!(app.state.mode, Mode::Browse));

        // Re-open, verify Esc dismisses
        app.set_auth_or_error(
            K8sErr {
                message: "Authentication failed.".to_string(),
                is_auth: true,
            },
            RetryAction::LoadNamespaces,
        );
        assert_eq!(app.auth_error_focus, AuthErrorButton::SignIn);
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));
        assert!(matches!(app.state.mode, Mode::Browse));

        // Re-open, verify 'r' triggers retry (closes modal and sets loading)
        app.set_auth_or_error(
            K8sErr {
                message: "Authentication failed.".to_string(),
                is_auth: true,
            },
            RetryAction::LoadNamespaces,
        );
        app.send_key(
            KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE),
            (100, 30),
        );
        assert!(matches!(app.state.mode, Mode::Browse));
    }

    #[test]
    fn wrap_error_lines_handles_long_words_and_truncation() {
        let lines = wrap_error_lines("one two three four five six seven", 12, 2);
        assert_eq!(lines.len(), 2);
        assert!(lines[1].ends_with('…'));

        let long_word = "a".repeat(30);
        let lines = wrap_error_lines(&long_word, 10, 5);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].len(), 10);
    }

    fn make_loaded_secret(name: &str, key: &str, value: &str) -> LoadedSecret {
        LoadedSecret {
            name: name.to_string(),
            namespace: "default".to_string(),
            secret_type: "Opaque".to_string(),
            resource_version: Some("1".to_string()),
            entries: vec![Entry {
                id: "e1".to_string(),
                key: key.to_string(),
                value: value.to_string(),
                original_key: Some(key.to_string()),
                binary: false,
                raw_bytes: None,
            }],
        }
    }

    #[test]
    fn stale_secret_loaded_is_ignored_and_preserves_edits() {
        let mut app = App::new_with_mock(true);
        app.end_loading();
        app.dispatch(Action::LoadedSecret {
            loaded: make_loaded_secret("app", "TOKEN", "orig"),
            focus_list: true,
        });

        // Simulate user editing the entry (creating dirty state + undo entry)
        app.dispatch(Action::CommitValue {
            entry_id: "e1".to_string(),
            value: "edited".to_string(),
        });
        app.dispatch(Action::OpenHelp);
        assert!(app.dirty());
        assert!(app.state.undo_stack.can_undo());
        assert_eq!(app.state.mode, Mode::Help);

        // Advance generation so `stale_gen` is older than current `load_generation`
        let stale_gen = app.load_generation;
        app.next_load_generation();
        app.begin_loading(None);

        app.handle_event(AppEvent::SecretLoaded {
            generation: stale_gen,
            namespace: "default".to_string(),
            name: "app".to_string(),
            focus_list: true,
            result: Ok(make_loaded_secret("app", "TOKEN", "server-old")),
        });

        // Loading counter must still be decremented even for stale events
        assert!(!app.state.loading);
        assert_eq!(app.loading_ops, 0);
        // Edits, original, undo stack, and mode must be untouched
        assert!(app.dirty());
        assert_eq!(app.state.entries[0].value, "edited");
        assert_eq!(app.state.original[0].value, "orig");
        assert!(app.state.undo_stack.can_undo());
        assert_eq!(app.state.mode, Mode::Help);
    }

    #[test]
    fn concurrent_loads_keep_loading_true_until_all_finish_including_errors() {
        let mut app = App::new_with_mock(true);
        app.end_loading();
        assert!(!app.state.loading);
        assert_eq!(app.loading_ops, 0);

        // Start 3 concurrent loads: namespaces, secrets, secret
        let secret_gen = app.next_load_generation();
        app.begin_loading(None); // namespaces
        app.begin_loading(None); // secrets
        app.begin_loading(None); // secret
        assert!(app.state.loading);
        assert_eq!(app.loading_ops, 3);

        // First finishes (NamespacesLoaded Ok) -> still loading
        app.handle_event(AppEvent::NamespacesLoaded(Ok(vec!["default".to_string()])));
        assert!(app.state.loading);
        assert_eq!(app.loading_ops, 2);

        // Second finishes (SecretsLoaded Err) -> still loading
        app.handle_event(AppEvent::SecretsLoaded {
            namespace: "default".to_string(),
            result: Err(K8sErr {
                message: "boom".to_string(),
                is_auth: false,
            }),
        });
        assert!(app.state.loading);
        assert_eq!(app.loading_ops, 1);

        // Third finishes (SecretLoaded Ok) -> loading clears
        app.handle_event(AppEvent::SecretLoaded {
            generation: secret_gen,
            namespace: "default".to_string(),
            name: "app".to_string(),
            focus_list: false,
            result: Ok(make_loaded_secret("app", "TOKEN", "val")),
        });
        assert!(!app.state.loading);
        assert_eq!(app.loading_ops, 0);
        assert_eq!(app.state.entries[0].value, "val");
    }

    #[test]
    fn retry_load_secret_when_dirty_prompts_confirm_discard() {
        let mut app = App::new_with_mock(true);
        app.end_loading();
        app.dispatch(Action::SetCurrentNamespace(Some("default".to_string())));
        app.dispatch(Action::LoadedSecret {
            loaded: make_loaded_secret("app", "TOKEN", "orig"),
            focus_list: true,
        });
        app.dispatch(Action::CommitValue {
            entry_id: "e1".to_string(),
            value: "edited".to_string(),
        });
        assert!(app.dirty());

        // Trigger AuthError with RetryAction::LoadSecret for the current secret
        app.set_auth_or_error(
            K8sErr {
                message: "Authentication failed.".to_string(),
                is_auth: true,
            },
            RetryAction::LoadSecret {
                namespace: "default".to_string(),
                name: "app".to_string(),
            },
        );
        app.send_key(
            KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE),
            (100, 30),
        );

        assert_eq!(
            app.state.mode,
            Mode::ConfirmDiscard {
                pending: PendingAction::Reload
            }
        );
        assert!(!app.state.loading);
        assert_eq!(app.loading_ops, 0);
        assert_eq!(app.state.entries[0].value, "edited");
    }

    #[test]
    fn confirm_discard_rejects_enter_and_only_discards_on_y() {
        let mut app = App::new_with_mock(true);
        app.end_loading();
        app.dispatch(Action::LoadedSecret {
            loaded: make_loaded_secret("app", "TOKEN", "orig"),
            focus_list: true,
        });
        app.dispatch(Action::CommitValue {
            entry_id: "e1".to_string(),
            value: "edited".to_string(),
        });
        app.dispatch(Action::RequestDiscard(PendingAction::Reset));

        // Bare Enter must NOT discard edits or close the modal
        app.send_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), (100, 30));
        assert_eq!(
            app.state.mode,
            Mode::ConfirmDiscard {
                pending: PendingAction::Reset
            }
        );
        assert!(app.dirty());
        assert_eq!(app.state.entries[0].value, "edited");

        // 'n' cancels and preserves edits
        app.send_key(
            KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE),
            (100, 30),
        );
        assert_eq!(app.state.mode, Mode::Browse);
        assert!(app.dirty());

        // Re-open, Esc cancels and preserves edits
        app.dispatch(Action::RequestDiscard(PendingAction::Reset));
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));
        assert_eq!(app.state.mode, Mode::Browse);
        assert!(app.dirty());

        // Re-open, 'y' confirms and resets edits
        app.dispatch(Action::RequestDiscard(PendingAction::Reset));
        app.send_key(
            KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE),
            (100, 30),
        );
        assert_eq!(app.state.mode, Mode::Browse);
        assert!(!app.dirty());
        assert_eq!(app.state.entries[0].value, "orig");
    }

    fn buffer_text(terminal: &Terminal<ratatui::backend::TestBackend>) -> String {
        let buf = terminal.backend().buffer();
        let mut out = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn confirm_esc_unchanged_closes_immediately_for_all_editors() {
        let mut app = App::new_with_mock(true);
        app.end_loading();
        app.dispatch(Action::LoadedSecret {
            loaded: make_loaded_secret("app", "LOG_LEVEL", "info"),
            focus_list: true,
        });

        // Inline value edit, no change -> closes immediately
        app.begin_edit(EditingField::Value);
        assert!(matches!(app.state.mode, Mode::EditValue { .. }));
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));
        assert_eq!(app.state.mode, Mode::Browse);

        // Inline key name edit, no change -> closes immediately
        app.begin_edit(EditingField::Name);
        assert!(matches!(app.state.mode, Mode::EditName { .. }));
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));
        assert_eq!(app.state.mode, Mode::Browse);

        // ValueModal opened in Edit mode, no change -> closes immediately
        app.open_value_modal("e1".to_string(), ModalSub::Edit);
        assert!(matches!(
            app.state.mode,
            Mode::ValueModal {
                sub: ModalSub::Edit,
                ..
            }
        ));
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));
        assert_eq!(app.state.mode, Mode::Browse);
    }

    #[test]
    fn confirm_esc_inline_value_diff_keep_discard_and_back() {
        let mut app = App::new_with_mock(true);
        app.end_loading();
        app.dispatch(Action::LoadedSecret {
            loaded: make_loaded_secret("app", "LOG_LEVEL", "info"),
            focus_list: true,
        });

        // Edit value -> "info!", press Esc -> opens ConfirmEditExit with diff
        app.begin_edit(EditingField::Value);
        app.send_key(
            KeyEvent::new(KeyCode::Char('!'), KeyModifiers::NONE),
            (100, 30),
        );
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));
        assert!(matches!(
            &app.state.mode,
            Mode::ConfirmEditExit {
                target: EditExitTarget::Value,
                old_text,
                new_text,
                ..
            } if old_text == "info" && new_text == "info!"
        ));

        let backend = ratatui::backend::TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| app.draw_frame(f)).unwrap();
        let screen = buffer_text(&terminal);
        assert!(screen.contains("Keep changes?"));
        assert!(screen.contains("- info"));
        assert!(screen.contains("+ info!"));

        // Esc in confirm modal returns to EditValue with draft intact
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));
        assert!(matches!(app.state.mode, Mode::EditValue { .. }));
        assert_eq!(app.text_field.as_ref().unwrap().value, "info!");

        // Press Esc again, then 'd' discards the edit
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));
        app.send_key(
            KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE),
            (100, 30),
        );
        assert_eq!(app.state.mode, Mode::Browse);
        assert_eq!(app.state.entries[0].value, "info");

        // Edit again, press Esc, then Tab->Tab->Enter (Back), Esc, Enter (Keep)
        app.begin_edit(EditingField::Value);
        app.send_key(
            KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE),
            (100, 30),
        );
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));
        assert_eq!(app.edit_confirm_focus, EditConfirmButton::Keep);
        app.send_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE), (100, 30));
        assert_eq!(app.edit_confirm_focus, EditConfirmButton::Discard);
        app.send_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE), (100, 30));
        assert_eq!(app.edit_confirm_focus, EditConfirmButton::Back);
        app.send_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), (100, 30));
        assert!(matches!(app.state.mode, Mode::EditValue { .. }));
        assert_eq!(app.text_field.as_ref().unwrap().value, "info2");

        // Press Esc, then 'y' commits the change
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));
        app.send_key(
            KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE),
            (100, 30),
        );
        assert_eq!(app.state.mode, Mode::Browse);
        assert_eq!(app.state.entries[0].value, "info2");
    }

    #[test]
    fn confirm_esc_key_name_diff_keep_discard_and_validation() {
        let mut app = App::new_with_mock(true);
        app.end_loading();
        let mut loaded = make_loaded_secret("app", "OLD_KEY", "val");
        loaded.entries.push(Entry {
            id: "e2".to_string(),
            key: "OTHER_KEY".to_string(),
            value: "v2".to_string(),
            original_key: Some("OTHER_KEY".to_string()),
            binary: false,
            raw_bytes: None,
        });
        app.dispatch(Action::LoadedSecret {
            loaded,
            focus_list: true,
        });

        // Rename OLD_KEY -> OLD_KEY2, Esc shows name diff, 'n' discards
        app.begin_edit(EditingField::Name);
        app.send_key(
            KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE),
            (100, 30),
        );
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));
        assert!(matches!(
            &app.state.mode,
            Mode::ConfirmEditExit {
                target: EditExitTarget::Name,
                old_text,
                new_text,
                ..
            } if old_text == "OLD_KEY" && new_text == "OLD_KEY2"
        ));
        let backend = ratatui::backend::TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| app.draw_frame(f)).unwrap();
        let screen = buffer_text(&terminal);
        assert!(screen.contains("- OLD_KEY"));
        assert!(screen.contains("+ OLD_KEY2"));

        app.send_key(
            KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE),
            (100, 30),
        );
        assert_eq!(app.state.mode, Mode::Browse);
        assert_eq!(app.state.entries[0].key, "OLD_KEY");

        // Rename OLD_KEY -> OTHER_KEY (duplicate), Keep rejects and keeps draft in EditName
        app.begin_edit(EditingField::Name);
        app.text_field.as_mut().unwrap().value = "OTHER_KEY".to_string();
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));
        app.send_key(
            KeyEvent::new(KeyCode::Char('k'), KeyModifiers::NONE),
            (100, 30),
        );
        assert!(matches!(app.state.mode, Mode::EditName { .. }));
        assert_eq!(app.state.entries[0].key, "OLD_KEY");
        assert!(
            app.state
                .status
                .as_ref()
                .is_some_and(|s| s.kind == StatusKind::Error && s.text.contains("Duplicate"))
        );

        // Fix name to UNIQUE_KEY, Esc -> Enter commits rename
        app.text_field.as_mut().unwrap().value = "UNIQUE_KEY".to_string();
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));
        app.send_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), (100, 30));
        assert_eq!(app.state.mode, Mode::Browse);
        assert_eq!(app.state.entries[0].key, "UNIQUE_KEY");
    }

    #[test]
    fn confirm_esc_value_modal_diff_keep_and_discard() {
        let mut app = App::new_with_mock(true);
        app.end_loading();
        app.dispatch(Action::LoadedSecret {
            loaded: make_loaded_secret("app", "CONFIG_NOTE", "line1\nline2"),
            focus_list: true,
        });

        // Open ValueModal in Edit mode, modify draft, Esc -> ConfirmEditExit
        app.open_value_modal("e1".to_string(), ModalSub::Edit);
        app.send_key(
            KeyEvent::new(KeyCode::Char('!'), KeyModifiers::NONE),
            (100, 30),
        );
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));
        assert!(matches!(
            &app.state.mode,
            Mode::ConfirmEditExit {
                target: EditExitTarget::ValueModal,
                old_text,
                new_text,
                ..
            } if old_text == "line1\nline2" && new_text == "line1\nline2!"
        ));

        let backend = ratatui::backend::TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| app.draw_frame(f)).unwrap();
        let screen = buffer_text(&terminal);
        assert!(screen.contains("- line2"));
        assert!(screen.contains("+ line2!"));

        // Discard restores Browse without modifying entry
        app.send_key(
            KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE),
            (100, 30),
        );
        assert_eq!(app.state.mode, Mode::Browse);
        assert_eq!(app.state.entries[0].value, "line1\nline2");

        // Open again, modify, Esc -> Back returns to ValueModal Edit with draft intact
        app.open_value_modal("e1".to_string(), ModalSub::Edit);
        app.send_key(
            KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE),
            (100, 30),
        );
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));
        assert!(matches!(
            app.state.mode,
            Mode::ValueModal {
                sub: ModalSub::Edit,
                ..
            }
        ));
        assert_eq!(app.value_modal.as_ref().unwrap().draft, "line1\nline2?");

        // Esc -> 'y' commits the change to entries
        app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));
        app.send_key(
            KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE),
            (100, 30),
        );
        assert_eq!(app.state.mode, Mode::Browse);
        assert_eq!(app.state.entries[0].value, "line1\nline2?");
    }

    #[test]
    fn all_diff_views_show_unmasked_values_when_masked() {
        for mask_mode in [MaskMode::Smart, MaskMode::HideAll] {
            let mut app = App::new_with_mock(true);
            app.end_loading();
            app.state.mask_mode = mask_mode;
            app.dispatch(Action::LoadedSecret {
                loaded: make_loaded_secret("app", "API_KEY", "sk-old-secret"),
                focus_list: true,
            });

            // Browse list itself still masks the value.
            let backend = ratatui::backend::TestBackend::new(100, 30);
            let mut terminal = Terminal::new(backend).unwrap();
            terminal.draw(|f| app.draw_frame(f)).unwrap();
            let browse_screen = buffer_text(&terminal);
            assert!(
                !browse_screen.contains("sk-old-secret"),
                "browse list should remain masked in {mask_mode:?}"
            );

            // 1. edit_confirm_modal (Esc confirm diff) shows unmasked old & new values.
            app.begin_edit(EditingField::Value);
            app.text_field.as_mut().unwrap().value = "sk-new-secret".to_string();
            app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));
            assert!(matches!(app.state.mode, Mode::ConfirmEditExit { .. }));
            terminal.draw(|f| app.draw_frame(f)).unwrap();
            let edit_confirm = buffer_text(&terminal);
            assert!(
                edit_confirm.contains("- sk-old-secret"),
                "edit_confirm_modal should show unmasked old value in {mask_mode:?}"
            );
            assert!(
                edit_confirm.contains("+ sk-new-secret"),
                "edit_confirm_modal should show unmasked new value in {mask_mode:?}"
            );
            assert!(!edit_confirm.contains("masked — press Alt+h"));

            // Commit edit via 'y'.
            app.send_key(
                KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE),
                (100, 30),
            );
            assert_eq!(app.state.mode, Mode::Browse);

            // 2. key_diff_modal ('d') shows unmasked old & new values.
            app.open_selected_diff();
            assert!(matches!(app.state.mode, Mode::KeyDiff { .. }));
            terminal.draw(|f| app.draw_frame(f)).unwrap();
            let key_diff = buffer_text(&terminal);
            assert!(
                key_diff.contains("- sk-old-secret"),
                "key_diff_modal should show unmasked old value in {mask_mode:?}"
            );
            assert!(
                key_diff.contains("+ sk-new-secret"),
                "key_diff_modal should show unmasked new value in {mask_mode:?}"
            );
            assert!(!key_diff.contains("masked — press Alt+h"));
            app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));

            // 3. diff_confirm_modal (Ctrl+S save review) shows unmasked old & new values.
            app.state.mode = Mode::ConfirmSave;
            terminal.draw(|f| app.draw_frame(f)).unwrap();
            let save_diff = buffer_text(&terminal);
            assert!(
                save_diff.contains("- sk-old-secret"),
                "diff_confirm_modal should show unmasked old value in {mask_mode:?}"
            );
            assert!(
                save_diff.contains("+ sk-new-secret"),
                "diff_confirm_modal should show unmasked new value in {mask_mode:?}"
            );
            assert!(!save_diff.contains("masked — press Alt+h"));
            app.send_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), (100, 30));

            // 4. backup_modal shows unmasked snapshot & current values.
            let snap = crate::k8s::types::BackupSnapshot {
                backup_time: "2026-01-01T00:00:00Z".to_string(),
                sort_ts: 0,
                entries: vec![Entry {
                    id: "b1".to_string(),
                    key: "API_KEY".to_string(),
                    value: "sk-backup-secret".to_string(),
                    original_key: Some("API_KEY".to_string()),
                    binary: false,
                    raw_bytes: None,
                }],
            };
            app.backup_modal = Some(BackupModalState::new(
                "app",
                vec![snap],
                BackupScope::Overall,
            ));
            app.state.mode = Mode::BackupModal;
            terminal.draw(|f| app.draw_frame(f)).unwrap();
            let backup_screen = buffer_text(&terminal);
            assert!(
                backup_screen.contains("sk-backup-secret"),
                "backup_modal should show unmasked value in {mask_mode:?}"
            );
        }
    }
}
