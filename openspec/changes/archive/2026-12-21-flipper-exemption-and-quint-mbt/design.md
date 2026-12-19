# Design

## Context

`k8shh` v3.1.1 refines `Smart` masking ergonomics for `FLIPPER_*` flags and introduces formal verification via Quint (`spec/k8shh.qnt`) replayed against the real Rust reducer, patch builder, and masking engine.

## Goals / Non-Goals

**Goals:**
- Keep `FLIPPER_*` keys readable in `Smart` mode while continuing to hide them in `HideAll` mode.
- Formalize and continuously verify 8 core state, masking, and merge-patch invariants via checked-in ITF traces and optional live Quint runs.

**Non-Goals:**
- Changing non-`FLIPPER_` masking heuristics or `escher` JSON partial masking (added in v3.2.0).

## Decisions

- **Case-sensitive `FLIPPER_` prefix check**: Evaluated before sensitive key-name and token-prefix heuristics inside `Smart` mode only.
- **Lockstep MBT Driver**: Replays Quint ITF traces (`spec/traces/trace0..4.itf.json`) directly against `state::store::reduce`, `build_merge_patch`, and `mask_value_for_display`.

## Risks / Trade-offs

- If the Quint CLI is not installed locally, `quint_live_conformance` skips gracefully while `quint_saved_traces_conformance` always runs.
