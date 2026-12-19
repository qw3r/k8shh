# Tasks

## 1. Split Save Diff Confirmation Modal

- [x] 1.1 Refactor `src/components/diff_confirm_modal.rs` into a 36/64 split selectable list + formatted masked/JSON/LCS diff preview with scrollbars.
- [x] 1.2 Wire pane focus (`Tab`/`Left`/`Right`), selection/scroll (`Up`/`Down`/`j`/`k`), and `PgUp`/`PgDn` preview scrolling in `src/app.rs` and verify existing E2E tests pass.
