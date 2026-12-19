## MODIFIED Requirements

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
