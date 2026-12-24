## 1. Kubeconfig Exec Plugin Hardening

- [x] 1.1 Force `ExecInteractiveMode::Never` via `non_interactive_kubeconfig` in `src/k8s/client.rs` when building `Config::from_custom_kubeconfig`.
- [x] 1.2 Add unit tests for `non_interactive_kubeconfig_forces_exec_never` and `auth_error_detection_and_sanitization`.

## 2. AuthError Modal UI & Terminal Hygiene

- [x] 2.1 Add `needs_clear` flag in `App` and call `terminal.clear()` in `run_loop` when set; flush stdout before invoking `gcloud auth login`.
- [x] 2.2 Add `AuthErrorButton` (`SignIn`, `Retry`, `Cancel`) and `auth_error_focus` navigation (`Tab`/`BackTab`/`Left`/`Right`, `Enter`) while preserving `l`/`r`/`Esc`.
- [x] 2.3 Implement `render_auth_error_modal` and `wrap_error_lines` with terminal sanitization and ellipsis truncation.
- [x] 2.4 Add unit tests for modal rendering, ANSI neutralization, button focus navigation, and line wrapping.
