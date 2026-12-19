# safe-save-and-rollout-restart Specification

## Purpose
Defines dirty-state detection, discard confirmation guards, pre-save validation, the save diff confirmation modal, minimal JSON merge patches, dependent Deployment discovery, and sequential rolling restarts with live progress reporting.

## Requirements

### Requirement: Dirty Detection and Discard Confirmation Guards
The application SHALL compute `Added`, `Removed`, `Changed`, and `Renamed` differences between the cluster snapshot and working copy. Destructive transitions while dirty MUST prompt with the `ConfirmDiscard` modal before proceeding.

#### Scenario: Discard guard protects unsaved changes
- **WHEN** unsaved changes exist and the user initiates `Reload`, `Reset`, switching context/namespace/secret, or quitting
- **THEN** the `ConfirmDiscard` modal opens asking for confirmation before proceeding

### Requirement: Pre-Save Validation
The application SHALL block opening the save review modal if no secret is loaded, any key name is blank, duplicate trimmed keys exist, or there are no effective changes.

#### Scenario: Validation failures prevent saving
- **WHEN** any entry has a blank key or duplicate trimmed key
- **THEN** save is blocked with an error status message
- **WHEN** the computed diff is empty
- **THEN** status reads `"No changes to save."`

### Requirement: Save Diff Confirmation Modal
Before writing to the cluster, the application SHALL display a `ConfirmSave` diff modal showing pending changes and a rolling-restart toggle defaulting to enabled.

#### Scenario: Reviewing and confirming pending changes
- **WHEN** `ConfirmSave` opens
- **THEN** pending changes are listed with `+`/`-`/`~`/`»` markers and a `[x]`/`[ ]` rolling-restart toggle
- **AND** `y`/`Enter` applies the patch, `Space`/`r` toggles restart, and `n`/`Esc` cancels

### Requirement: Minimal JSON Merge Patch
The application MUST write only changed, added, renamed, or removed keys via a JSON merge patch (`stringData` for text upserts, Base64 `data` for binary upserts, `data: { key: null }` for deletes/old rename keys) carrying `metadata.resourceVersion` when non-empty. A key MUST NEVER be simultaneously upserted and deleted in the same patch.

#### Scenario: Patch writes only modified keys
- **WHEN** a save is confirmed
- **THEN** modified text entries go in `stringData`, modified binary entries are Base64-encoded in `data`, removed keys emit `null` in `data`, any key in `stringData` is stripped from `data` deletions, and `metadata.resourceVersion` is included on non-empty patches
- **AND** the secret is re-read after a successful patch

#### Scenario: Conflict returns reload guidance
- **WHEN** the cluster responds with HTTP 409 Conflict
- **THEN** the save fails with sticky error `"Conflict (409): secret was modified in the cluster since it was loaded — press r to reload."`

### Requirement: Dependent Deployment Discovery and Rolling Restart
The application SHALL discover `apps/v1` Deployments in the secret's namespace that reference the secret and restart them sequentially via a strategic merge patch setting `spec.template.metadata.annotations["kubectl.kubernetes.io/restartedAt"]`.

#### Scenario: Standalone restart with live progress modal
- **WHEN** the user activates the `Restart` toolbar control and dependent Deployments are found
- **THEN** the `RestartProgress` modal shows each Deployment transitioning through `Pending`, `Running`, and `Done` or `Error`
