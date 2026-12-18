# Proposal

## Why

On Linux terminals (VTE/GNOME Terminal, xterm, tmux), `Shift+Enter` is often indistinguishable from `Enter` and Option-key glyphs differ from macOS `Alt+`. Release v3.1.0 improves cross-platform keybindings, enables Kitty keyboard enhancement when supported, and adds Debian `.deb` and Arch Linux packaging.

## What Changes

- Update `cli-and-terminal-lifecycle` to enable Kitty `DISAMBIGUATE_ESCAPE_CODES`, accept `Repeat` key events, and show OS-aware keybind legends (`Alt+h`, `F2/n` on Linux).
- Update `secret-browsing-and-inline-editing` so `F2` and `n` trigger inline key-name editing alongside `Shift+Enter`.
- Add Debian `.deb` and Arch Linux `.pkg.tar.zst` / `PKGBUILD` release artifacts and update packaging metadata.

## Capabilities

### New Capabilities

<!-- None. -->

### Modified Capabilities

- `cli-and-terminal-lifecycle`: Enable Kitty keyboard enhancement, accept `Repeat` key events, and display OS-aware keybind legends.
- `secret-browsing-and-inline-editing`: Support `F2` and `n` alongside `Shift+Enter` for inline key-name editing.

## Impact

- Updates `src/app.rs`, `src/components/{help_modal,multiline_editor,select_list,text_field,value_editor_modal}.rs`, `.github/workflows/release.yml`, `packaging/arch/PKGBUILD`, `Formula/k8shh.rb`, and `README.md`.
