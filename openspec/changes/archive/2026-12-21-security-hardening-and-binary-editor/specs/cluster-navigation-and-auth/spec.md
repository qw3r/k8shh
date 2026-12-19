## MODIFIED Requirements

### Requirement: Authentication Error Detection, Redaction, and Recovery
The application SHALL detect expired credentials or exec-plugin failures, redact sensitive details from error messages, and present an `AuthError` modal supporting retry and sanitized `gcloud auth login` re-authentication.

#### Scenario: Auth error triggers modal with retry action
- **WHEN** a cluster operation fails with HTTP 401, a client authentication error, or an error chain containing `"exec plugin"` or `"gke-gcloud-auth-plugin"`
- **THEN** the `AuthError` modal opens preserving the failed operation
- **AND** raw exec-plugin output is suppressed and any URL passwords in displayed messages are redacted as `••••`
- **AND** pressing `Enter` or `r` retries the operation and `Esc` dismisses the modal

#### Scenario: Re-authentication via gcloud suspends TUI safely
- **WHEN** the user presses `l` in the `AuthError` modal
- **THEN** the application suspends the TUI and runs `gcloud auth login` with `PYTHONPATH`, `PYTHONSTARTUP`, `CLOUDSDK_PYTHON`, `LD_PRELOAD`, and `DYLD_INSERT_LIBRARIES` removed from the environment
- **AND** after `gcloud` exits, the TUI is restored and auto-retries on exit code `0`
