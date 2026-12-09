# Tasks

## 1. Core Domain, Config, and K8s Client

- [ ] 1.1 Port domain types, secret decoding, diff computation, and merge-patch builder to Rust and verify with unit tests.
- [ ] 1.2 Port `config.toml` seeding/loading, `last-selection.json` persistence, and theme palettes with `NO_COLOR` support.
- [ ] 1.3 Port `K8sClient` (kubeconfig, context switching, namespaces, Opaque secrets, secret read/patch, Deployment restart, auth error detection).

## 2. Build Tooling and Release Pipeline

- [ ] 2.1 Remove TypeScript/npm tooling and update `mise.toml`, `README.md`, `CLAUDE.md`, `Formula/k8shh.rb`, and release workflow for Rust.

## 3. Ratatui TUI and CLI

- [ ] 3.1 Implement CLI flags, TTY guard, terminal setup/teardown, and async event loop in `src/main.rs` and `src/app.rs`.
- [ ] 3.2 Implement toolbar, status bar, titled box, filter bar, select list, text field, secret list/row, multiline editor, value modal, and diff confirm modal.
