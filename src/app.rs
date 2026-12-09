use std::io::{self, Stdout};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, poll, read};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};
use ratatui::{Frame, Terminal};
use tokio::sync::{Mutex, mpsc};

use crate::components::diff_confirm_modal::render_diff_confirm_modal;
use crate::components::filter_bar::render_filter_bar;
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
use crate::k8s::client::{K8sClient, describe_error, is_auth_error};
use crate::k8s::secrets::{build_merge_patch, compute_changes, find_duplicate_keys, is_dirty};
use crate::k8s::types::{ContextInfo, Entry, LoadedSecret, SecretRef};
use crate::state::config::{load_config, save_theme_name};
use crate::state::persistence::{
    LastSelection, PerContextSelection, get_per_context_selection, load_last_selection,
    save_last_selection,
};
use crate::state::store::{
    Action, AppState, FocusZone, ModalSub, Mode, PendingAction, RestartItem, RestartStatus,
    RetryAction, SelectKind, Status, StatusKind, TOOLBAR_CONTROLS, ToolbarControl, reduce,
};
use crate::theme::{THEME_NAMES, Theme, apply_theme, resolve_theme};
use crate::util::json::is_json;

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

pub enum AppEvent {
    InitDone {
        client: Arc<Mutex<K8sClient>>,
        contexts: Vec<ContextInfo>,
        current_context: Option<String>,
        current_namespace: Option<String>,
        remembered_secret: Option<String>,
    },
    InitError(String),
    NamespacesLoaded(Result<Vec<String>, K8sErr>),
    SecretsLoaded {
        namespace: String,
        result: Result<Vec<SecretRef>, K8sErr>,
    },
    SecretLoaded {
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
}

pub struct App {
    pub state: AppState,
    pub theme: Theme,
    pub theme_name: String,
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
}

impl App {
    pub fn new() -> Self {
        let cfg = load_config();
        let (canonical_theme, theme) = resolve_theme(cfg.theme.as_deref());
        let (tx, rx) = mpsc::unbounded_channel();

        let mut state = AppState::default();
        state.loading = true;
        state.loading_message = Some("Loading kubeconfig…".to_string());

        Self {
            state,
            theme,
            theme_name: canonical_theme.to_string(),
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
        }
    }

    fn dispatch(&mut self, action: Action) {
        let track_status = matches!(
            &action,
            Action::SetStatus(Some(_)) | Action::SavedOk { .. } | Action::ResetEdits
        );
        let clear_status = matches!(&action, Action::SetStatus(None));

        reduce(&mut self.state, action);

        if clear_status {
            self.status_deadline = None;
        } else if track_status {
            if let Some(st) = &self.state.status {
                if st.kind == StatusKind::Error {
                    self.status_deadline = None;
                } else {
                    self.status_deadline = Some(Instant::now() + Duration::from_secs(3));
                }
            }
        }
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
        tokio::spawn(async move {
            let mut client = match K8sClient::new().await {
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

            if let Some(ctx) = &context
                && Some(ctx.as_str()) != kube_current.as_deref()
                && let Err(e) = client.set_context(ctx).await
            {
                let _ = tx.send(AppEvent::InitError(describe_error(&e)));
                return;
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

            let _ = tx.send(AppEvent::InitDone {
                client: Arc::new(Mutex::new(client)),
                contexts,
                current_context: context,
                current_namespace: ns,
                remembered_secret,
            });
        });
    }

    fn spawn_load_namespaces(&mut self) {
        let Some(client) = self.client.clone() else {
            return;
        };
        self.dispatch(Action::SetLoading {
            loading: true,
            message: None,
        });
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let guard = client.lock().await;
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
        self.dispatch(Action::SetLoading {
            loading: true,
            message: None,
        });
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
        self.dispatch(Action::SetLoading {
            loading: true,
            message: None,
        });
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let guard = client.lock().await;
            let res = guard
                .read_secret(&namespace, &name)
                .await
                .map_err(|e| K8sErr::from_anyhow(&e));
            let _ = tx.send(AppEvent::SecretLoaded {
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
        self.dispatch(Action::SetLoading {
            loading: true,
            message: None,
        });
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
        let patch = build_merge_patch(&self.state.original, &self.state.entries);
        self.dispatch(Action::SetLoading {
            loading: true,
            message: Some("Saving changes…".to_string()),
        });
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let guard = client.lock().await;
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
        self.dispatch(Action::SetLoading {
            loading: true,
            message: Some("Finding deployments…".to_string()),
        });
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

    fn handle_event(&mut self, ev: AppEvent) {
        match ev {
            AppEvent::InitDone {
                client,
                contexts,
                current_context,
                current_namespace,
                remembered_secret,
            } => {
                self.client = Some(client);
                self.dispatch(Action::SetLoading {
                    loading: false,
                    message: None,
                });
                self.dispatch(Action::SetContexts {
                    contexts,
                    current: current_context.clone(),
                });
                if current_context.is_none() {
                    self.set_info(
                        "No current context set — press Enter on “context” to choose one.",
                    );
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
                self.spawn_load_namespaces();
                if let Some(ns) = current_namespace {
                    self.spawn_load_secrets(ns.clone());
                    if let Some(sec) = remembered_secret {
                        self.spawn_load_secret(ns, sec, false);
                    }
                }
            }
            AppEvent::InitError(msg) => {
                self.dispatch(Action::SetLoading {
                    loading: false,
                    message: None,
                });
                self.set_error(msg);
            }
            AppEvent::NamespacesLoaded(res) => {
                self.dispatch(Action::SetLoading {
                    loading: false,
                    message: None,
                });
                match res {
                    Ok(namespaces) => self.dispatch(Action::SetNamespaces(namespaces)),
                    Err(err) => self.set_auth_or_error(err, RetryAction::LoadNamespaces),
                }
            }
            AppEvent::SecretsLoaded { namespace, result } => {
                self.dispatch(Action::SetLoading {
                    loading: false,
                    message: None,
                });
                match result {
                    Ok(secrets) => self.dispatch(Action::SetSecrets(secrets)),
                    Err(err) => self.set_auth_or_error(err, RetryAction::LoadSecrets { namespace }),
                }
            }
            AppEvent::SecretLoaded {
                namespace,
                name,
                focus_list,
                result,
            } => {
                self.dispatch(Action::SetLoading {
                    loading: false,
                    message: None,
                });
                match result {
                    Ok(loaded) => {
                        let ctx = self.state.current_context.clone();
                        self.dispatch(Action::LoadedSecret { loaded, focus_list });
                        self.dispatch(Action::SetStatus(None));
                        save_last_selection(&LastSelection {
                            context: ctx,
                            namespace: Some(namespace),
                            secret: Some(name),
                            per_context: None,
                        });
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
                self.dispatch(Action::SetLoading {
                    loading: false,
                    message: None,
                });
                if let Err(msg) = result {
                    self.set_error(msg);
                    return;
                }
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
                self.dispatch(Action::SetLoading {
                    loading: false,
                    message: None,
                });
                match result {
                    Ok((loaded, note)) => {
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
                self.dispatch(Action::SetLoading {
                    loading: false,
                    message: None,
                });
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
                    e.key.to_lowercase().contains(&q) || e.value.to_lowercase().contains(&q)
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
        if self
            .state
            .entries
            .iter()
            .any(|e| e.key.trim().is_empty())
        {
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
                self.spawn_load_secret(namespace, name, true)
            }
            RetryAction::Save => self.handle_save(),
            RetryAction::Restart => self.perform_restart(),
        }
    }

    fn run_gcloud_login(
        &mut self,
        retry: RetryAction,
        terminal: &mut Terminal<CrosstermBackend<Stdout>>,
        paused: &Arc<AtomicBool>,
    ) {
        paused.store(true, Ordering::SeqCst);
        self.dispatch(Action::CloseMode);
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
        println!("\nRunning: gcloud auth login\n");

        let status = std::process::Command::new("gcloud")
            .args(["auth", "login"])
            .status();

        let _ = execute!(io::stdout(), EnterAlternateScreen);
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
            self.value_modal = Some(ValueModalState::new(entry));
            self.dispatch(Action::OpenValueModal { entry_id, sub });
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

    fn handle_key(
        &mut self,
        key: KeyEvent,
        terminal: &mut Terminal<CrosstermBackend<Stdout>>,
        paused: &Arc<AtomicBool>,
        term_size: (u16, u16),
    ) {
        if key.kind != KeyEventKind::Press {
            return;
        }

        if self.state.loading {
            if key.code == KeyCode::Char('q') {
                self.should_quit = true;
            }
            return;
        }

        let is_text_editing = matches!(
            self.state.mode,
            Mode::EditName { .. } | Mode::EditValue { .. } | Mode::Filter
        );
        if !is_text_editing && key.code == KeyCode::Char('T') {
            self.open_theme_select();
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
                if let Some(tf) = &mut self.text_field {
                    match tf.handle_key(key) {
                        TextFieldAction::Submit(k) => {
                            self.text_field = None;
                            self.dispatch(Action::CommitName { entry_id, key: k });
                        }
                        TextFieldAction::Cancel => {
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
                        TextFieldAction::Changed(_) | TextFieldAction::None => {}
                    }
                }
            }
            Mode::EditValue { entry_id } => {
                if let Some(tf) = &mut self.text_field {
                    match tf.handle_key(key) {
                        TextFieldAction::Submit(v) => {
                            self.text_field = None;
                            self.dispatch(Action::CommitValue { entry_id, value: v });
                        }
                        TextFieldAction::Cancel => {
                            self.text_field = None;
                            self.dispatch(Action::CloseMode);
                        }
                        TextFieldAction::Changed(_) | TextFieldAction::None => {}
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
                        ValueModalAction::None => {}
                    }
                }
            }
            Mode::ConfirmSave => {
                let has_changes = !compute_changes(&self.state.original, &self.state.entries).is_empty();
                match key.code {
                    KeyCode::Esc | KeyCode::Char('n') => self.dispatch(Action::CloseMode),
                    KeyCode::Char(' ') | KeyCode::Char('r') => {
                        self.dispatch(Action::ToggleRestartOnSave);
                    }
                    KeyCode::Enter | KeyCode::Char('y') => {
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
                KeyCode::Enter | KeyCode::Char('y') => self.run_pending(pending),
                _ => {}
            },
            Mode::AuthError { retry, .. } => match key.code {
                KeyCode::Esc => self.dispatch(Action::CloseMode),
                KeyCode::Char('l') => self.run_gcloud_login(retry, terminal, paused),
                KeyCode::Enter | KeyCode::Char('r') => self.run_retry(retry),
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
            Mode::Browse => self.handle_browse_key(key),
        }
    }

    fn handle_browse_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('q') => {
                self.handle_quit();
                return;
            }
            KeyCode::Tab => {
                let next = if self.state.focus_zone == FocusZone::Toolbar {
                    FocusZone::List
                } else {
                    FocusZone::Toolbar
                };
                self.dispatch(Action::FocusZone(next));
                return;
            }
            KeyCode::Char('s') => {
                self.handle_save();
                return;
            }
            KeyCode::Char('r') => {
                self.handle_reload();
                return;
            }
            KeyCode::Char('x') => {
                self.handle_reset();
                return;
            }
            KeyCode::Char('t') => {
                self.open_theme_select();
                return;
            }
            KeyCode::Char('/') => {
                self.text_field = Some(TextFieldState::new(self.state.filter.clone()));
                self.dispatch(Action::OpenFilter);
                return;
            }
            KeyCode::Esc if !self.state.filter.is_empty() => {
                self.dispatch(Action::SetFilter(String::new()));
                return;
            }
            _ => {}
        }

        let count = self.filtered_entries().len();
        match key.code {
            KeyCode::Up => {
                self.dispatch(Action::ListMove {
                    delta: -1,
                    count: Some(count),
                });
                return;
            }
            KeyCode::Down => {
                self.dispatch(Action::ListMove {
                    delta: 1,
                    count: Some(count),
                });
                return;
            }
            KeyCode::PageUp => {
                let delta = -(self.state.viewport_rows as isize);
                self.dispatch(Action::ListMove {
                    delta,
                    count: Some(count),
                });
                return;
            }
            KeyCode::PageDown => {
                let delta = self.state.viewport_rows as isize;
                self.dispatch(Action::ListMove {
                    delta,
                    count: Some(count),
                });
                return;
            }
            KeyCode::Home => {
                self.dispatch(Action::ListTo {
                    index: 0,
                    count: Some(count),
                });
                return;
            }
            KeyCode::End => {
                self.dispatch(Action::ListTo {
                    index: count.saturating_sub(1),
                    count: Some(count),
                });
                return;
            }
            _ => {}
        }

        if self.state.focus_zone == FocusZone::Toolbar {
            match key.code {
                KeyCode::Left | KeyCode::Char('h') => self.dispatch(Action::ToolbarMove(-1)),
                KeyCode::Right | KeyCode::Char('l') => self.dispatch(Action::ToolbarMove(1)),
                KeyCode::Enter => self.activate_toolbar(),
                _ => {}
            }
            return;
        }

        // List zone
        match key.code {
            KeyCode::Enter | KeyCode::Char('v') => {
                if let Some((id, binary, value)) = self.selected_entry_id_and_binary() {
                    if !binary && is_json(&value) {
                        self.open_value_modal(id, ModalSub::Edit);
                    } else {
                        self.begin_edit(EditingField::Value);
                    }
                }
            }
            KeyCode::Char('k') | KeyCode::Char('n') => {
                self.begin_edit(EditingField::Name);
            }
            KeyCode::Char('j') => {
                self.dispatch(Action::ListMove {
                    delta: 1,
                    count: Some(count),
                });
            }
            KeyCode::Char('a') => {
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
            KeyCode::Char('d') => {
                if let Some((id, _, _)) = self.selected_entry_id_and_binary() {
                    self.dispatch(Action::DeleteEntry(id));
                }
            }
            KeyCode::Char('[') | KeyCode::Char('<') => {
                self.dispatch(Action::AdjustNameColumn(-1));
            }
            KeyCode::Char(']') | KeyCode::Char('>') => {
                self.dispatch(Action::AdjustNameColumn(1));
            }
            _ => {}
        }
    }

    fn render(&mut self, frame: &mut Frame) {
        let size = frame.area();
        if size.width < 20 || size.height < 8 {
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
        render_toolbar(frame, chunks[0], &self.state, dirty, &self.theme);

        let has_overlay = self.state.loading
            || !matches!(
                self.state.mode,
                Mode::Browse | Mode::Filter | Mode::EditName { .. } | Mode::EditValue { .. }
            );

        self.render_middle_list(frame, middle_area, show_filter, has_overlay);
        if has_overlay {
            self.render_overlay(frame, middle_area);
        }

        let help = if matches!(self.state.mode, Mode::Browse) {
            if self.state.focus_zone == FocusZone::Toolbar {
                "←/→ select · Enter open · Tab list · s save · r reload · x reset · T theme · q quit"
            } else {
                "↑/↓ row · Enter edit · k key · v value · Tab toolbar · / search · a add · d del · s save · [/] col · T theme · q quit"
            }
        } else {
            ""
        };
        render_status_bar(frame, chunks[2], &self.state, dirty, help, &self.theme);
    }

    fn render_middle_list(
        &self,
        frame: &mut Frame,
        area: Rect,
        show_filter: bool,
        dim: bool,
    ) {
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
                &self.state.filter,
                tf,
                matches!(self.state.mode, Mode::Filter),
                filtered.len(),
                self.state.entries.len(),
                &self.theme,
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
            self.state.name_column_offset,
            &self.theme,
        );
    }

    fn render_overlay(&self, frame: &mut Frame, middle_area: Rect) {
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
                .min(52)
                .max(20)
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
                    &self.value_modal,
                ) {
                    let wide = is_json(&entry.value);
                    let rect = if wide {
                        centered_rect(middle_area, wide_w, wide_h)
                    } else {
                        centered_rect(middle_area, modal_w, modal_h)
                    };
                    render_value_editor_modal(frame, rect, entry, *sub, vm, &self.theme);
                }
            }
            Mode::ConfirmSave => {
                let changes = compute_changes(&self.state.original, &self.state.entries);
                let rect = centered_rect(middle_area, modal_w, modal_h);
                render_diff_confirm_modal(
                    frame,
                    rect,
                    &changes,
                    self.state.restart_on_save,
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
                        "y/Enter confirm · n/Esc cancel",
                        Style::default().add_modifier(Modifier::DIM),
                    )),
                ];
                frame.render_widget(Paragraph::new(lines), inner);
            }
            Mode::AuthError { message, .. } => {
                let rect = centered_rect(middle_area, modal_w, 6u16.min(middle_area.height));
                let inner = render_titled_box(
                    frame,
                    rect,
                    "Authentication error",
                    None,
                    self.theme.error,
                    self.theme.error,
                    Some(self.theme.panel),
                );
                let dim = Style::default().add_modifier(Modifier::DIM);
                let lines = vec![
                    Line::from(message.clone()),
                    Line::from(Span::styled(
                        "Log in with gcloud (opens your browser), then the action retries.",
                        dim,
                    )),
                    Line::from(Span::styled(
                        "l gcloud auth login · Enter/r retry · Esc dismiss",
                        dim,
                    )),
                ];
                frame.render_widget(Paragraph::new(lines), inner);
            }
            Mode::RestartProgress { items } => {
                let h = ((items.len() + 5) as u16)
                    .max(6)
                    .min(middle_area.height);
                let rect = centered_rect(middle_area, modal_w, h);
                self.render_restart_progress_modal(frame, rect, items);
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

        let msg = self
            .state
            .loading_message
            .as_deref()
            .unwrap_or("Loading…");

        let lines = vec![
            scan_line,
            Line::default(),
            Line::from(msg.to_string()),
            Line::default(),
            Line::from(Span::styled(
                "q quit",
                Style::default().fg(self.theme.muted),
            )),
        ];
        frame.render_widget(Paragraph::new(lines), inner);
    }

    fn render_restart_progress_modal(
        &self,
        frame: &mut Frame,
        area: Rect,
        items: &[RestartItem],
    ) {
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
                RestartStatus::Done => ("✓", Color::Green),
                RestartStatus::Error => ("✗", Color::Red),
                RestartStatus::Pending => ("·", self.theme.accent),
            };
            let mut spans = vec![
                Span::styled(icon, Style::default().fg(color)),
                Span::raw(format!(" {}", item.name)),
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

fn restore_terminal() {
    let _ = disable_raw_mode();
    let _ = execute!(io::stdout(), LeaveAlternateScreen);
}

/// Run the interactive Ratatui TUI.
pub async fn run() -> anyhow::Result<()> {
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_terminal();
        prev_hook(info);
    }));

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let res = run_loop(&mut terminal).await;

    restore_terminal();
    let _ = terminal.show_cursor();
    res
}

async fn run_loop(terminal: &mut Terminal<CrosstermBackend<Stdout>>) -> anyhow::Result<()> {
    let mut app = App::new();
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
        terminal.draw(|f| app.render(f))?;

        if app.should_quit {
            break;
        }

        tokio::select! {
            Some(app_ev) = app.rx.recv() => {
                app.handle_event(app_ev);
                while let Ok(more) = app.rx.try_recv() {
                    app.handle_event(more);
                }
            }
            Some(term_ev) = term_rx.recv() => {
                if let Event::Key(key) = term_ev {
                    let size = terminal.size()?;
                    app.handle_key(key, terminal, &paused, (size.width, size.height));
                }
            }
            _ = tick_interval.tick() => {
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
