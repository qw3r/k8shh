# mock-cluster-and-verification Specification

## Purpose
Defines the deterministic offline `--mock` cluster fixtures and behaviors used for development and testing, along with the automated verification contract for E2E journeys, fuzzing, and recorded regression replays.

## Requirements

### Requirement: Deterministic Offline Mock Cluster
When launched with `--mock`, the application SHALL provide an in-memory cluster with two contexts, three namespaces, realistic secrets (including singular `ESCHER_KEY_POOL`, `FLIPPER_*` flags, and binary `TLS_RAW_KEY`), companion `-backup` secrets, and dependent deployments without contacting any real cluster.

#### Scenario: Mock startup fixtures and namespaces
- **WHEN** the application starts with `--mock`
- **THEN** it selects context `mock-staging`, namespace `storefront`, and auto-loads secret `storefront` (including `ESCHER_KEY_POOL`, `FLIPPER_CHECKOUT_TOKEN_V2`, `FLIPPER_NEW_SEARCH`, and binary `TLS_RAW_KEY`)
- **AND** `storefront` provides `storefront-backup` (5 snapshots) and `no-backup-secret`, with deployments `storefront-api` and `storefront-worker`
- **AND** namespace `payments` provides `payments-api`, `payments-api-backup` (2 snapshots), and `payments-gateway`; context `mock-prod` / namespace `core` provides `core-config`

#### Scenario: Mock save creates backup snapshot and restart simulates latency
- **WHEN** the user saves changes in `--mock` mode
- **THEN** the mock patch updates `stringData`, removes `null` deletes, increments `resource_version`, and automatically appends a new snapshot to `<secret>-backup`
- **WHEN** the user triggers a deployment restart in `--mock` mode
- **THEN** each deployment sleeps `150ms` between `Running` and `Done`

### Requirement: Multi-Layer Verification Contract
Any rebuild of `k8shh` SHALL support automated verification through formal model-based trace conformance, E2E terminal rendering journeys, deterministic fuzzing, and recorded regression replays.

#### Scenario: E2E and fuzz suite coverage
- **WHEN** running the automated test suite
- **THEN** E2E tests verify startup smart masking, search filtering, JSON validation, origin-aware `Esc`, add/rename/delete/undo/redo/save-backup, backup browsing/restore, help scroll clamping, and `Ctrl+Q` quit behavior
- **AND** deterministic randomized fuzzing and recorded regression JSON replays assert structural invariants at every step

#### Scenario: Quint MBT conformance coverage
- **WHEN** running `cargo test --test quint_mbt`
- **THEN** saved ITF traces (`spec/traces/*.itf.json`) and optional live Quint traces replay against the real reducer, merge-patch builder, and masking engine asserting lockstep state equality and all safety invariants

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
