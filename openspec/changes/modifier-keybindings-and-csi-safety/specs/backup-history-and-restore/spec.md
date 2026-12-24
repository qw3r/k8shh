## MODIFIED Requirements

### Requirement: Key-Scoped Deduplicated Backup History
Pressing lowercase `b` (or `: b k` via the Action Menu) on a named entry in `Browse` List focus SHALL open `BackupModal` in key scope, deduplicating consecutive unchanged snapshots into `Added` (`+`), `Modified` (`~`), and `Removed` (`-`) change points. Bare `b` MUST be guarded with `!CONTROL && !ALT`.

#### Scenario: Key history layout and switching to overall view
- **WHEN** `BackupModal` opens in `Key` scope
- **THEN** the left pane (`34%`, `"History"`) lists change points newest-first with `+`/`~`/`-` tags and `" ="` when matching the current working copy
- **AND** the right pane (`66%`, `"Value / Diff"`) shows backup, previous backup, and current working copy
- **AND** pressing `Alt+Shift+B` (or macOS `ı`) switches to `Overall` scope positioned at the corresponding snapshot
- **AND** pressing bare `B` inside `BackupModal` does not switch scope (avoiding the `ESC [ B` split-escape trap)

### Requirement: Overall Backup Browser, View Modes, and Detail Inspection
Selecting `: b a` in the Action Menu (or activating the toolbar `Backups` button) SHALL open `BackupModal` in overall scope, displaying snapshots newest-first with summary diff badges and three cyclable right-pane view modes. Bare `B` MUST NOT open `BackupModal` in `Browse` mode or switch scope in `BackupModal`.

#### Scenario: Cycling view modes and inspecting a key
- **WHEN** `BackupModal` is in `Overall` scope
- **THEN** the left pane (`32%`, `"Snapshots"`) displays each snapshot timestamp with badge `init`, `same`, or `+<A> ~<C> -<R>`
- **AND** pressing `v` cycles the right pane (`68%`) through `Diff vs Prev` → `Diff vs Current` → `All Keys`
- **AND** pressing `Enter` on the right pane opens full-pane key detail inspection (`Esc`, `q`, or `Enter` returns)

### Requirement: Backup Search, Copy, and Staged Local Restore
`BackupModal` SHALL support live case-insensitive search, OSC 52 copying of non-binary backup values, and staging single-key or full-snapshot restores into the local working copy without auto-saving to the cluster.

#### Scenario: Filtering backup history and snapshots
- **WHEN** the user presses `/` in `BackupModal`
- **THEN** typing filters key points or snapshots/items case-insensitively
- **AND** `Enter` keeps the filter; `Esc` clears an active filter first, and a second `Esc` or `q` closes the modal

#### Scenario: Staging single-key or full-snapshot restore
- **WHEN** the user presses `r` (or `Enter` on Key-scope left pane)
- **THEN** the selected key's value (or removal) is staged into the working copy (undoable) while keeping `BackupModal` open
- **WHEN** the user presses `R` in `Overall` scope
- **THEN** the entire selected snapshot is materialized into the working copy, the modal closes, and no cluster write occurs until `Save` (`Ctrl+S` or `: s s`)
- **WHEN** the user presses `y` on a non-binary backup value
- **THEN** the value is copied via OSC 52
