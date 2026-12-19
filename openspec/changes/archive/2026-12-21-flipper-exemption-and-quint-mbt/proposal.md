# Proposal

## Why

Feature-flag keys prefixed with `FLIPPER_` are not sensitive credentials and were unnecessarily obscured in `Smart` mask mode. In addition, adding a formal Quint model and model-based testing (MBT) harness ensures core safety invariants hold across every reachable state transition.

## What Changes

- Update `secret-masking` to exempt `FLIPPER_*` keys (case-sensitive prefix) from `Smart` masking.
- Extend `mock-cluster-and-verification` with explicit core safety invariants and Quint MBT lockstep conformance verification.

## Capabilities

### New Capabilities

<!-- None. -->

### Modified Capabilities

- `secret-masking`: Add `FLIPPER_*` prefix exemption in `Smart` masking mode.
- `mock-cluster-and-verification`: Add formal Core Safety Invariants and update the verification contract to include Quint MBT conformance.

## Impact

- Updates `src/util/mask.rs`, `src/state/store.rs`, `mise.toml`, `Cargo.toml`, `Cargo.lock`, and `packaging/arch/PKGBUILD`.
- Adds `spec/k8shh.qnt`, `spec/README.md`, `spec/traces/*.itf.json`, and `tests/quint_mbt.rs`.
