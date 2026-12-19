# Tasks

## 1. FLIPPER_ Smart Mask Exemption

- [ ] 1.1 Exempt keys starting with `FLIPPER_` (case-sensitive) in `Smart` masking mode in `src/util/mask.rs` and verify with unit tests.

## 2. Quint Formal Model and MBT Conformance

- [ ] 2.1 Add `spec/k8shh.qnt`, `spec/README.md`, and generated traces under `spec/traces/`.
- [ ] 2.2 Implement `tests/quint_mbt.rs` and `mise.toml` `test:mbt` task asserting lockstep conformance and all safety invariants.
- [ ] 2.3 Bump release version to v3.1.1.
