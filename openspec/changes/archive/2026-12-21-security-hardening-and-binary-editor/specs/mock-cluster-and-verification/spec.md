## MODIFIED Requirements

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
