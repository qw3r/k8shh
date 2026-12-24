# Proposal

## Why

When using `gke-gcloud-auth-plugin` (or other exec auth plugins) with `interactiveMode` set to `IfAvailable`, `Always`, or unset, `kube-client` can let the plugin inherit the terminal's stdin/stderr and write directly to the alternate screen. This corrupts the TUI display and prevents `k8shh` from cleanly capturing and presenting the authentication error. In addition, the `AuthError` modal only showed single-line dim text hints without selectable action buttons, making the `gcloud auth login` recovery path less discoverable.

## What Changes

- Force `interactiveMode: Never` on all kubeconfig `exec` auth plugins before passing the kubeconfig copy to `kube::Config::from_custom_kubeconfig`, so plugin stderr/stdin is piped instead of corrupting the TUI alternate screen.
- Request a full terminal redraw (`needs_clear` -> `terminal.clear()`) when transitioning into `Mode::AuthError`, and flush stdout before invoking `gcloud auth login`.
- Upgrade the `AuthError` modal (`Authentication required`) to:
  - Sanitize and word-wrap multi-line error messages using `sanitize_for_terminal` and `wrap_error_lines`.
  - Render selectable action buttons (`Sign in with Google [l]` / `Sign in [l]`, `Retry [r]`, `Cancel [Esc]`) with `AuthErrorButton` focus cycling via `Tab`/`BackTab`/`Left`/`Right` and activation via `Enter`, while preserving `l`, `r`, and `Esc` shortcuts.
- Add unit tests for `non_interactive_kubeconfig`, auth error detection/sanitization, modal rendering/wrapping, button focus navigation, and `wrap_error_lines`.

## Capabilities

### Modified Capabilities

- `cluster-navigation-and-auth`: Enforce non-interactive exec auth plugins, terminal clearing on auth error, wrapped sanitized error rendering, and selectable Sign-In/Retry/Cancel buttons in the `AuthError` modal.
