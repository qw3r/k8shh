# Proposal

## Why

Port `k8shh` from the TypeScript/Ink prototype to a native Rust/Ratatui terminal application with a clean reducer architecture, isolated Kubernetes client facade, and zero-dependency binary distribution.

## What Changes

- Introduce the Rust/Ratatui TUI core preserving all existing secret editing, diff confirmation, rolling restart, configuration, persistence, and theming capabilities.
- Replace Node/npm build and release scripts with Cargo/mise tooling.

## Capabilities

### New Capabilities

- `cli-and-terminal-lifecycle`: CLI flags, TTY guard, terminal setup/teardown, responsive 3-band layout, status messages, blocking KITT loading modal, and floating dimmed overlays.
- `cluster-navigation-and-auth`: Lazy kubeconfig loading, startup and transactional context switching, namespace and `Opaque` secret discovery, typeahead pickers, and `AuthError` recovery with `gcloud auth login`.
- `secret-browsing-and-inline-editing`: Secret UTF-8/binary decoding, stable entry identity, two-zone focus and toolbar controls, `NAME = VALUE` list rendering, column resizing, live filtering, add/delete, and inline editing.
- `value-editor-modal`: Fullscreen `ValueModal` with `View`/`Edit` sub-modes, JSON object/array detection, pretty/minify formatting, syntax highlighting, and multiline text editing.
- `safe-save-and-rollout-restart`: Dirty detection, `ConfirmDiscard` guards, pre-save validation, `ConfirmSave` diff modal with restart-on-save toggle, minimal JSON merge patches, and dependent Deployment rolling restarts.
- `configuration-persistence-and-theming`: XDG `config.toml` seeding/parsing, `last-selection.json` per-context memory, six built-in color themes, `NO_COLOR` support, and live theme picker.

### Modified Capabilities

<!-- None — initial OpenSpec baseline at the Rust port. -->

## Impact

- Replaces TypeScript sources and tooling with Rust (`src/`, `Cargo.toml`, `Cargo.lock`, updated `mise.toml`, `Formula/k8shh.rb`, and `.github/workflows/release.yml`).
