## MODIFIED Requirements

### Requirement: Save Diff Confirmation Modal
Before writing to the cluster, the application SHALL display a wide split-pane `ConfirmSave` modal with a selectable changes list (36%), a formatted diff preview (64%), and a rolling-restart toggle defaulting to enabled.

#### Scenario: Reviewing and confirming pending changes
- **WHEN** `ConfirmSave` opens
- **THEN** the left pane lists pending changes with `+`/`-`/`~`/`»` markers (with `*` on renamed entries whose value also changed) and the right pane renders the masked, JSON-pretty-printed LCS line diff for the selected change
- **AND** `Tab`/`Left`/`Right` switches focus between panes, `Up`/`Down`/`j`/`k` navigates or scrolls, and `PgUp`/`PgDn` scrolls the preview by `±10`
- **AND** `y`/`Enter` applies the patch, `Space`/`r` toggles the `[x]`/`[ ]` rolling-restart checkbox, and `n`/`Esc` cancels
