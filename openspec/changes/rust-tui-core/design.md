# Design

## Context

`k8shh` v2.1.0 is implemented in TypeScript/Ink. Porting to Rust (Ratatui, Crossterm, Tokio, kube-rs) yields a single self-contained native binary with lower startup latency, strong typing, and reliable terminal lifecycle handling.

## Goals / Non-Goals

**Goals:**
- Separate pure state reduction (`state::store`), cluster access (`k8s`), reusable TUI widgets (`components`), and async event loop (`app`).
- Enforce explicit `Mode` state-machine routing so only the active overlay consumes keyboard input.
- Preserve dual entry identity (`id` + `original_key`) for accurate rename vs add+delete diffs and minimal merge patches.

**Non-Goals:**
- Creating or deleting entire Kubernetes Secrets.
- Multi-secret bulk editing or full `apply` replacement writes.
- Backup history browsing, smart value masking, or offline mock mode (deferred to subsequent changes).

## Decisions

- **Pure Reducer + Mode State Machine**: Single `AppState` updated via `reduce(state, action)` with an exclusive `Mode` enum.
- **Minimal Merge Patch**: Writes only changed keys via `stringData` for upserts and `data: { key: null }` for deletions/old rename keys.
- **Exact Theme Palettes**: Ships `crush` (default), `amber`, `catppuccin-mocha`, `tokyo-night`, `nord`, and `dracula`, with `NO_COLOR` resolving all roles to terminal `Reset`.

## Risks / Trade-offs

- Terminal key-event differences across macOS and Linux will be addressed in a follow-up change.
- Non-Deployment workloads (StatefulSets, DaemonSets) are not discovered for rollout restart.
