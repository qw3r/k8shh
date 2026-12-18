# Design

## Context

`k8shh` v3.0.0 completes the Rust transition by removing leftover TypeScript files and adding masking, backups, undo/redo, clipboard copy, key diff, Help, and offline mock testing.

## Goals / Non-Goals

**Goals:**
- Prevent accidental secret exposure on screen via default `Smart` masking and `HideAll` mode.
- Allow browsing and staging restores from `<secret>-backup` without ever auto-writing to the cluster.
- Make editing forgiving via 200-step undo/redo at both list and editor levels, plus origin-aware `Esc` and JSON validation in `ValueModal`.

**Non-Goals:**
- Enforcing `FLIPPER_*` exemption or Quint model-based testing (added in v3.1.1).
- Binary armored editing or defensive backup/clipboard/paste size caps (added in v3.2.0).

## Decisions

- **OSC 52 Clipboard**: Emits terminal escape sequence directly to stdout so copying works over SSH and tmux without external binaries.
- **Staged Local Backup Restores**: Restores only mutate `state.entries` (pushing an undo snapshot) and rely on the existing Save diff confirmation flow.
- **Mock Backend**: Ships deterministic fixtures (`mock-staging`/`storefront`/`payments`, `mock-prod`/`core`) so E2E journeys and fuzzing run offline.

## Risks / Trade-offs

- Some Linux terminals need extra keybinding fallbacks (`F2`/`n` for rename, `Alt+h`), addressed in v3.1.0.
