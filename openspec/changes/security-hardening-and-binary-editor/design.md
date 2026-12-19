# Design

## Context

`k8shh` v3.2.0 performs a comprehensive security hardening pass across terminal rendering, subprocess invocation, cluster merge patches, masking, backup parsing, config persistence, and CI packaging, alongside armored binary viewing/editing.

## Goals / Non-Goals

**Goals:**
- Prevent terminal escape injection, BiDi spoofing, symlink overwrites, and OOM from oversized backups/pastes/diffs.
- Eliminate silent overwrites of concurrent cluster edits via `metadata.resourceVersion`.
- Enable safe inspection and editing of binary secret entries without corrupting raw bytes.

**Non-Goals:**
- Redesigning the save confirmation modal into a split selectable preview (done in the next change).

## Decisions

- **Atomic private writes**: Refuse symlinks via `symlink_metadata`, create dirs `0o700`, write `create_new` sibling temp file `0o600`, flush, and atomically rename.
- **Armored binary editing**: Base64-encode raw bytes in `ValueModal`; preserve exact bytes if unchanged; decode forgiving Base64 back to binary when non-UTF8 or containing NUL.
- **Defensive limits**: Paste `1 MiB`, OSC 52 `56,000` bytes, backup JSON `16 MiB` / `500` snapshots / `253`-char name, KeyDiff LCS `2000`/`250,000`.

## Risks / Trade-offs

- Mock `patch_secret` does not currently enforce 409 `resourceVersion` checks or binary Base64 upserts.
