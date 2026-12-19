# Proposal

## Why

Release v3.2.0 hardens `k8shh` against terminal escape injection, BiDi spoofing, symlink/permission attacks, oversized payloads, stale-write races, and secret leakage during search/auth errors, while adding armored Base64 editing and hex dump inspection for binary secret values.

## What Changes

- Harden terminal output/paste sanitization, `gcloud` subprocess env, OSC 52 size limits, KeyDiff LCS bounds, `HideAll` search filtering, optimistic concurrency (`resourceVersion` + 409), backup DNS/size/snapshot caps, and atomic private file writes.
- Add binary armored Base64 preview/editing and 16-byte hex dump toggle in `ValueModal`.
- Exempt `escher` keys from whole-object JSON masking so inner non-secret metadata stays visible.
- Update mock fixtures (`ESCHER_KEY_POOL`, `FLIPPER_*`) and CI release workflow hardening (`.github/workflows/update-packaging.yml`, `--repo` flag).

## Capabilities

### New Capabilities

<!-- None. -->

### Modified Capabilities

- `cli-and-terminal-lifecycle`: Add terminal output and bracketed paste sanitization.
- `cluster-navigation-and-auth`: Redact credentials/exec-plugin output in auth errors and sanitize `gcloud auth login` environment.
- `secret-browsing-and-inline-editing`: Add OSC 52 `56,000`-byte cap, `[bin]` Base64 + byte-length preview, and KeyDiff LCS fallback guard.
- `value-editor-modal`: Add binary armored Base64 preview/editing and 16-byte hex+ASCII dump toggle.
- `secret-masking`: Add `escher` whole-object exemption and `HideAll` search-filter probe protection.
- `safe-save-and-rollout-restart`: Add `metadata.resourceVersion` optimistic concurrency, HTTP 409 handling, and Base64 binary upserts in `data`.
- `backup-history-and-restore`: Add `253`-char DNS name guard, `16 MiB` payload cap, and `500`-snapshot cap.
- `configuration-persistence-and-theming`: Add symlink-refusing atomic private file writes (`0o700`/`0o600`).
- `mock-cluster-and-verification`: Update mock fixtures for singular `ESCHER_KEY_POOL` and `FLIPPER_*` keys.

## Impact

- Updates core modules across `src/`, `tests/`, `spec/traces/`, `Cargo.toml`, `Cargo.lock`, `packaging/arch/PKGBUILD`, and `.github/workflows/`.
