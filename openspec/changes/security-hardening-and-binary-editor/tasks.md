# Tasks

## 1. Security Hardening

- [ ] 1.1 Harden terminal/paste sanitization, BiDi stripping, and `1 MiB` paste cap in `src/util/text.rs`.
- [ ] 1.2 Harden auth error redaction and sanitize `gcloud auth login` environment in `src/k8s/client.rs` and `src/app.rs`.
- [ ] 1.3 Enforce `56,000`-byte OSC 52 cap, KeyDiff LCS `2000`/`250,000` guard, `HideAll` search protection, and `escher` exemption.
- [ ] 1.4 Add `metadata.resourceVersion` optimistic concurrency, HTTP 409 message, Base64 binary upserts, and backup `253`/`16 MiB`/`500` caps.
- [ ] 1.5 Implement symlink-refusing atomic `0o700`/`0o600` config and persistence writes and harden CI release workflows.

## 2. Binary Armored Preview and Editor

- [ ] 2.1 Implement binary armored Base64 editing and 16-byte hex dump toggle (`x`/`Alt+f`) in `ValueModal` and `[bin]` Base64 preview in `secret_row.rs`.
- [ ] 2.2 Update mock fixtures (`ESCHER_KEY_POOL`, `FLIPPER_*`), traces, E2E/MBT tests, and release v3.2.0.
