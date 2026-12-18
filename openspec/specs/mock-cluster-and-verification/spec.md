# mock-cluster-and-verification Specification

## Purpose
Defines the deterministic offline `--mock` cluster fixtures and behaviors used for development and testing, along with the automated verification contract for E2E journeys, fuzzing, and recorded regression replays.

## Requirements

### Requirement: Deterministic Offline Mock Cluster
When launched with `--mock`, the application SHALL provide an in-memory cluster with two contexts, three namespaces, realistic secrets, companion `-backup` secrets, and dependent deployments without contacting any real cluster.

#### Scenario: Mock startup fixtures and namespaces
- **WHEN** the application starts with `--mock`
- **THEN** it selects context `mock-staging`, namespace `storefront`, and auto-loads secret `storefront`
- **AND** `storefront` provides `storefront-backup` (5 snapshots) and `no-backup-secret`, with deployments `storefront-api` and `storefront-worker`
- **AND** namespace `payments` provides `payments-api`, `payments-api-backup` (2 snapshots), and `payments-gateway`; context `mock-prod` / namespace `core` provides `core-config`

#### Scenario: Mock save creates backup snapshot and restart simulates latency
- **WHEN** the user saves changes in `--mock` mode
- **THEN** the mock patch updates `stringData`, removes `null` deletes, increments `resource_version`, and automatically appends a new snapshot to `<secret>-backup`
- **WHEN** the user triggers a deployment restart in `--mock` mode
- **THEN** each deployment sleeps `150ms` between `Running` and `Done`

### Requirement: Multi-Layer Verification Contract
Any rebuild of `k8shh` SHALL support automated verification through E2E terminal rendering journeys, deterministic fuzzing, and recorded regression replays.

#### Scenario: E2E and fuzz suite coverage
- **WHEN** running the automated test suite
- **THEN** E2E tests verify startup smart masking, search filtering, JSON validation, origin-aware `Esc`, add/rename/delete/undo/redo/save-backup, backup browsing/restore, help scroll clamping, and `Ctrl+Q` quit behavior
- **AND** deterministic randomized fuzzing and recorded regression JSON replays assert structural invariants at every step
