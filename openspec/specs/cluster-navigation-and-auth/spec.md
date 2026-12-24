# cluster-navigation-and-auth Specification

## Purpose
Defines lazy kubeconfig loading, startup and context switching semantics, namespace and Opaque secret discovery, typeahead selection pickers, authentication error detection, and the `gcloud auth login` retry flow.

## Requirements

### Requirement: Lazy Kubeconfig Loading and API Timeouts
The application SHALL read the user's default kubeconfig (`$KUBECONFIG` colon-separated merge or `~/.kube/config`) without eagerly connecting or executing auth plugins during initialization, and SHALL apply a 30-second read timeout to cluster API requests.

#### Scenario: Initialization defers network and exec plugin calls
- **WHEN** the application starts
- **THEN** it reads the kubeconfig file and lists declared contexts (`name`, `cluster`, `user`) before attempting cluster connections

### Requirement: Startup Resolution and Transactional Context Switching
On startup, the application SHALL resolve the initial context, namespace, and secret using persisted selection when valid, falling back to kubeconfig defaults. Switching contexts MUST be transactional so a failed switch preserves the previous connection.

#### Scenario: Persisted selection restored on startup
- **WHEN** `last-selection.json` specifies a context that still exists in kubeconfig
- **THEN** the application selects that context, prefers the persisted namespace if matching, and auto-loads the persisted secret if both context and namespace match

#### Scenario: Context switch preserves state on failure
- **WHEN** building the new context's client fails
- **THEN** the previous active context and client remain intact and an error status is shown

### Requirement: Namespace and Opaque Secret Discovery
The application SHALL list namespaces sorted ascending and list only `Opaque` secrets sorted ascending, always excluding names ending in `"-backup"` plus any configured `exclude_suffixes`.

#### Scenario: Secret list filtering and sorting
- **WHEN** secrets are loaded for a namespace
- **THEN** only `type=Opaque` secrets are returned sorted ascending, excluding `"-backup"` and configured suffixes

### Requirement: Typeahead Selection Pickers
Context, Namespace, and Secret pickers SHALL provide live case-insensitive substring filtering, keyboard navigation, a `(current)` marker, and dirty-state protection when switching away from unsaved edits.

#### Scenario: Filtering and selecting in a picker
- **WHEN** a `Select` picker is open
- **THEN** the current active value is pre-selected with `" (current)"`, typing filters case-insensitively, and selecting a different item while dirty opens `ConfirmDiscard`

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
