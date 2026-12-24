## MODIFIED Requirements

### Requirement: Minimal JSON Merge Patch
The application MUST write only changed, added, renamed, or removed keys via a JSON merge patch (`stringData` for text upserts, Base64 `data` for binary upserts, `data: { key: null }` for deletes/old rename keys) carrying `metadata.resourceVersion` when non-empty. A key MUST NEVER be simultaneously upserted and deleted in the same patch.

#### Scenario: Patch writes only modified keys
- **WHEN** a save is confirmed (via `Ctrl+S` or `: s s`)
- **THEN** modified text entries go in `stringData`, modified binary entries are Base64-encoded in `data`, removed keys emit `null` in `data`, any key in `stringData` is stripped from `data` deletions, and `metadata.resourceVersion` is included on non-empty patches
- **AND** the secret is re-read after a successful patch

#### Scenario: Conflict returns reload guidance
- **WHEN** the cluster responds with HTTP 409 Conflict
- **THEN** the save fails with sticky error `"Conflict (409): secret was modified in the cluster since it was loaded — use : s r to reload."`
