# Design

## Non-Interactive Exec Auth Plugin Sanitization

`src/k8s/client.rs` adds `non_interactive_kubeconfig(&Kubeconfig) -> Kubeconfig`, which clones the kubeconfig and sets `exec.interactive_mode = Some(ExecInteractiveMode::Never)` on every `auth_info` that configures an `exec` plugin. `K8sClient` uses this copy when constructing `Config::from_custom_kubeconfig`, keeping the original kubeconfig untouched while preventing plugins from inheriting the TTY.

## Terminal Clear and Auth Login Flush

- `App` tracks `needs_clear: bool`. Setting an auth error marks `needs_clear = true` so `run_loop` calls `terminal.clear()` immediately before the next draw, clearing any stray terminal output.
- `run_gcloud_login` flushes `io::stdout()` after printing the banner and before spawning `gcloud auth login`.

## AuthError Modal UI and Focus State

- `AuthErrorButton` enum (`SignIn` default, `Retry`, `Cancel`) with `next()` and `prev()` helpers.
- `App` tracks `auth_error_focus: AuthErrorButton`, reset to `SignIn` whenever `set_auth_or_error` opens `Mode::AuthError`.
- Key handling in `Mode::AuthError`:
  - `Tab` / `Right`: `next()`
  - `BackTab` / `Left`: `prev()`
  - `Enter`: activates the focused button (`SignIn` runs `gcloud auth login`, `Retry` runs retry, `Cancel` closes the modal)
  - Direct shortcuts preserved: `l` (sign in), `r` (retry), `Esc` (dismiss)
- `render_auth_error_modal` sanitizes the message via `sanitize_for_terminal`, wraps lines to modal width via `wrap_error_lines` (truncating with `…` if exceeding available height), and renders the three action buttons with the primary `Sign in with Google [l]` label (or compact `Sign in [l]` on narrower panes).
