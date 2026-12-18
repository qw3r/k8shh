# Tasks

## 1. Cross-Platform Keybindings

- [ ] 1.1 Enable Kitty keyboard enhancement (`DISAMBIGUATE_ESCAPE_CODES`) conditionally and accept `KeyEventKind::Repeat` events.
- [ ] 1.2 Add `F2` and `n` as key-name edit triggers alongside `Shift+Enter` and display OS-aware keybind legends (`Alt+h`, `F2/n` on Linux).

## 2. Linux Packaging and Release Metadata

- [ ] 2.1 Add Debian `.deb` and Arch Linux `.pkg.tar.zst` / `PKGBUILD` build jobs to release workflow and document install instructions in `README.md`.
- [ ] 2.2 Update Homebrew formula and Arch `PKGBUILD` to v3.1.0.
