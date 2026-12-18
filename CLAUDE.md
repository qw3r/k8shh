# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Commands

Toolchain is managed by [mise](https://mise.jdx.dev) (pins stable Rust via `mise.toml`) or standard `rustup`/`cargo`.

```sh
mise install          # install stable Rust toolchain
mise run dev          # cargo run (launch the TUI)
mise run typecheck    # cargo check
mise run build        # cargo build
mise run build:release # cargo build --release
mise run test         # cargo test
mise run lint         # cargo clippy --all-targets
mise run fmt          # cargo fmt
```

Run a specific unit test or module's tests:
```sh
cargo test k8s::secrets
```

Release workflow (creates a draft GitHub release with native tarballs and updates `Formula/k8shh.rb`):
```sh
# Bump version in Cargo.toml, commit, then:
git tag vX.Y.Z
git push --follow-tags
```

## Architecture

This is a Rust terminal application built with [Ratatui](https://ratatui.rs/) and [Crossterm](https://docs.rs/crossterm) on top of [Tokio](https://tokio.rs/) and [kube-rs](https://kube.rs/) (using `rustls-tls`). State is driven by a pure reducer (`state::store::reduce`) over `AppState` and `Action`.

**Directory layout (`src/`):**
- `src/main.rs` — binary entry point (`k8shh`), CLI flags, terminal setup/teardown, and async event loop.
- `src/lib.rs` — library crate root exporting `app`, `components`, `k8s`, `state`, `theme`, and `util`.
- `src/theme.rs` — built-in color themes (`Theme`, `SyntaxTheme`, `resolve_theme`, `apply_theme`).
- `src/k8s/client.rs` — `K8sClient` wrapping `kube::Client` (loads default kubeconfig like `kubectl`). The UI never calls `kube` directly.
- `src/k8s/secrets.rs` — pure functions for decoding/encoding secret data, diff computation (`compute_changes`), duplicate key detection, and building JSON merge patches (`build_merge_patch`). Only changed keys are patched.
- `src/k8s/types.rs` — shared domain types (`Entry`, `SecretRef`, `ContextInfo`, `LoadedSecret`, `EntryChange`, `MergePatchBody`).
- `src/state/store.rs` — `AppState`, `Action`, `Mode` state machine, and pure `reduce(&mut AppState, Action)`.
- `src/state/config.rs` — loads `~/.config/k8shh/config.toml` via `toml`/`serde`, seeding a commented default on first run. Controls excluded secret suffixes and saved theme.
- `src/state/persistence.rs` — saves/restores per-context namespace & secret selections in `~/.config/k8shh/last-selection.json`.
- `src/util/json.rs` — JSON detection, pretty-printing, and minifying helpers.
- `src/util/json_highlight.rs` — syntax highlighting for JSON values into Ratatui `Line<'static>`.

**Mode state machine (`Mode` in `src/state/store.rs`):**
`AppState::mode` drives which overlay or view consumes keyboard input. `Mode::Browse` is the default; modal/editing variants (`Filter`, `Select`, `EditName`, `EditValue`, `ValueModal`, `ConfirmSave`, `ConfirmDiscard`, `AuthError`, `RestartProgress`, `ThemeSelect`) each hold exclusive input control.

**Entry identity:**
`Entry.id` is a stable process-unique ID used for selection tracking. `Entry.original_key` tracks the key as loaded from the cluster (`None` = newly added), allowing diff and merge-patch logic to distinguish renames from add+delete.

**Error handling:**
`describe_error(&anyhow::Error)` in `src/k8s/client.rs` is the canonical helper for formatting `kube` / cluster errors, and `is_auth_error` detects expired credentials so the UI can enter `Mode::AuthError` with a `RetryAction`.
