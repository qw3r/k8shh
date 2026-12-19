# backup-history-and-restore Specification

## Purpose
Defines companion `<secret>-backup` Secret discovery and JSON parsing, key-scoped deduplicated change history, overall snapshot browsing with diff and detail inspection modes, backup search, OSC 52 copy, and staged local restoration into the working copy.

## Requirements

### Requirement: Companion Backup Secret Discovery and Parsing
The application SHALL load backup history from the companion Secret `<secret>-backup`'s `BACKUP` key in the same namespace, enforcing defensive name, size, and snapshot limits and sorting snapshots newest-first.

#### Scenario: Missing or empty backup secret
- **WHEN** `<secret>-backup` exceeds 253 characters or returns HTTP 404
- **THEN** status reads `"No backup secret (<secret>-backup) found."` and the modal does not open
- **WHEN** the `BACKUP` payload is empty
- **THEN** status reads `"No backups stored in <secret>-backup."`
- **WHEN** the `BACKUP` payload exceeds `16 MiB` (`16,777,216` bytes)
- **THEN** an error rejects the oversized payload
- **WHEN** the JSON array contains more than `500` snapshots
- **THEN** only the newest `500` snapshots are retained

#### Scenario: Timestamp parsing and value decoding
- **WHEN** parsing each snapshot `{ backupTime, data }`
- **THEN** RFC-3339 timestamps and epoch seconds/milliseconds format in local time as `%Y-%m-%d %H:%M:%S`
- **AND** Base64 string values decode into UTF-8 text or binary entries

### Requirement: Key-Scoped Deduplicated Backup History
Pressing `b` on a named entry in `Browse` List focus SHALL open `BackupModal` in key scope, deduplicating consecutive unchanged snapshots into `Added` (`+`), `Modified` (`~`), and `Removed` (`-`) change points.

#### Scenario: Key history layout and switching to overall view
- **WHEN** `BackupModal` opens in `Key` scope
- **THEN** the left pane (`34%`, `"History"`) lists change points newest-first with `+`/`~`/`-` tags and `" ="` when matching the current working copy
- **AND** the right pane (`66%`, `"Value / Diff"`) shows backup, previous backup, and current working copy
- **AND** pressing `B` switches to `Overall` scope positioned at the corresponding snapshot

### Requirement: Overall Backup Browser, View Modes, and Detail Inspection
Pressing `B` (or activating the toolbar `Backups` button) SHALL open `BackupModal` in overall scope, displaying snapshots newest-first with summary diff badges and three cyclable right-pane view modes.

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
- **THEN** the entire selected snapshot is materialized into the working copy, the modal closes, and no cluster write occurs until `Save` (`s`)
- **WHEN** the user presses `y` on a non-binary backup value
- **THEN** the value is copied via OSC 52
