## ADDED Requirements

### Requirement: Core Safety Invariants
The application's state reducer, editor modals, masking engine, and merge-patch builder MUST uphold structural and safety invariants across all reachable states and input sequences.

#### Scenario: Structural state invariants
- **WHEN** any sequence of actions executes
- **THEN** every entry in `entries` has a unique `id`
- **AND** `selected_index` is `0` when `entries` is empty and strictly less than `entries.len()` otherwise
- **AND** whenever the active mode references an `entry_id` (`EditName`, `EditValue`, `ValueModal`, `KeyDiff`), that entry exists in `entries`

#### Scenario: Data safety invariants
- **WHEN** evaluating save, masking, and edit invariants
- **THEN** `ConfirmSave` is unreachable while clean, with blank keys, or with duplicate non-blank keys
- **AND** a clean working copy produces an empty merge patch (`upserts` and `deletes` empty)
- **AND** binary values are never silently corrupted by non-binary actions, `FLIPPER_*` keys are never masked in `Smart` mode, and after save `original` matches the cluster secret

## MODIFIED Requirements

### Requirement: Multi-Layer Verification Contract
Any rebuild of `k8shh` SHALL support automated verification through formal model-based trace conformance, E2E terminal rendering journeys, deterministic fuzzing, and recorded regression replays.

#### Scenario: E2E and fuzz suite coverage
- **WHEN** running the automated test suite
- **THEN** E2E tests verify startup smart masking, search filtering, JSON validation, origin-aware `Esc`, add/rename/delete/undo/redo/save-backup, backup browsing/restore, help scroll clamping, and `Ctrl+Q` quit behavior
- **AND** deterministic randomized fuzzing and recorded regression JSON replays assert structural invariants at every step

#### Scenario: Quint MBT conformance coverage
- **WHEN** running `cargo test --test quint_mbt`
- **THEN** saved ITF traces (`spec/traces/*.itf.json`) and optional live Quint traces replay against the real reducer, merge-patch builder, and masking engine asserting lockstep state equality and all safety invariants
