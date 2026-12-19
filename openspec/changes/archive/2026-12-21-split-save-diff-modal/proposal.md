# Proposal

## Why

The flat single-pane save confirmation modal made reviewing large multi-key or JSON diffs tedious. Splitting `ConfirmSave` into a selectable changes list alongside a formatted diff preview lets users inspect each pending change clearly before writing to the cluster.

## What Changes

- Upgrade `ConfirmSave` to a wide split-pane modal (`36%` selectable changes list / `64%` formatted masked/JSON/LCS diff preview).
- Support `Tab`/`Left`/`Right` pane focus, `Up`/`Down`/`j`/`k` navigation or scrolling, and `PgUp`/`PgDn` preview scrolling (`±10`).

## Capabilities

### New Capabilities

<!-- None. -->

### Modified Capabilities

- `safe-save-and-rollout-restart`: Update `Save Diff Confirmation Modal` to specify the split 36/64 selectable list and formatted preview.

## Impact

- Updates `src/app.rs` and `src/components/diff_confirm_modal.rs`.
