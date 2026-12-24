## MODIFIED Requirements

### Requirement: Authentication Error Detection, Redaction, and Recovery
The application SHALL detect expired credentials or exec-plugin failures, force exec auth plugins to `interactiveMode: Never` so they cannot corrupt the alternate screen, sanitize and wrap error details in the `AuthError` modal, and present selectable `Sign in`, `Retry`, and `Cancel` buttons alongside `l`, `r`, and `Esc` shortcuts.

#### Scenario: Auth error triggers modal with retry action
- **WHEN** a cluster operation fails with HTTP 401, a client authentication error, or an error chain containing `"exec plugin"` or `"gke-gcloud-auth-plugin"`
- **THEN** the `AuthError` modal opens preserving the failed operation
- **AND** raw exec-plugin output is suppressed and any URL passwords in displayed messages are redacted as `••••`
- **AND** pressing `r` retries the operation, `Enter` activates the focused button, and `Esc` dismisses the modal

#### Scenario: Exec auth plugins run non-interactively
- **WHEN** `K8sClient` builds a cluster configuration from a kubeconfig containing `exec` auth plugins
- **THEN** all `exec.interactive_mode` fields on the cloned kubeconfig are set to `ExecInteractiveMode::Never` before calling `Config::from_custom_kubeconfig`

#### Scenario: Auth error modal displays wrapped error and selectable buttons
- **WHEN** a cluster operation fails with HTTP 401, a client authentication error, or an error chain containing `"exec plugin"` or `"gke-gcloud-auth-plugin"`
- **THEN** the `AuthError` modal (`Authentication required`) opens with `needs_clear` set so the terminal clears before drawing
- **AND** the error message is sanitized with `sanitize_for_terminal` and wrapped with `wrap_error_lines`
- **AND** `Sign in with Google [l]` (or `Sign in [l]` on narrow widths), `Retry [r]`, and `Cancel [Esc]` buttons are rendered with `Sign in` focused by default
- **AND** `Tab`/`BackTab`/`Left`/`Right` cycle focus, `Enter` activates the focused button, `l` signs in, `r` retries, and `Esc` dismisses the modal

#### Scenario: Re-authentication via gcloud suspends TUI safely
- **WHEN** the user triggers sign-in via `l` or `Enter` on the focused `Sign in` button in the `AuthError` modal
- **THEN** the application suspends the TUI, prints the login banner, flushes stdout, and runs `gcloud auth login` with `PYTHONPATH`, `PYTHONSTARTUP`, `CLOUDSDK_PYTHON`, `LD_PRELOAD`, and `DYLD_INSERT_LIBRARIES` removed from the environment
- **AND** after `gcloud` exits, the TUI is restored and auto-retries on exit code `0`
