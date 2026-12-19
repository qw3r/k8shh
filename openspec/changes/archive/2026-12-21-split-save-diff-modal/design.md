# Design

## Context

When saving multiple keys or large JSON configs, a flat diff requires excessive scrolling. A split-pane modal mirrors the backup browser UX and reuses the existing LCS line diff and JSON formatting helpers.

## Goals / Non-Goals

**Goals:**
- Let users select any pending change in the left pane (`36%`) and immediately inspect its masked, pretty-printed LCS diff in the right pane (`64%`).
- Preserve the existing restart-on-save toggle (`Space`/`r`) and `y`/`Enter` confirm / `n`/`Esc` cancel bindings.

**Non-Goals:**
- Allowing per-key exclusion/unstaging from inside `ConfirmSave`.

## Decisions

- **36/64 Split Layout**: Uses the wide overlay size (`98% × 96%`) with independent vertical scrollbars and explicit pane focus border highlighting.
- **Mask-Aware Preview**: Reuses `mask_value_for_display` and JSON pretty-printing so hidden values remain concealed during save review.

## Risks / Trade-offs

- Very small terminals fall back cleanly without panicking.
