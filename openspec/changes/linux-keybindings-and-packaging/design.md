# Design

## Context

macOS terminals deliver distinct Option glyphs (`⌥h`, `⌥f`) and often distinguish `Shift+Enter`, while many Linux terminals send `Alt+` modifiers and collapse `Shift+Enter` into `Enter`.

## Goals / Non-Goals

**Goals:**
- Provide ergonomic keybindings on both macOS and Linux without breaking existing macOS shortcuts.
- Ship native `.deb` and Arch Linux packages alongside `.tar.gz` and Homebrew formulas.

**Non-Goals:**
- Changing core secret editing or Kubernetes API behavior.

## Decisions

- **Kitty Enhancement + Repeat Events**: Enable `DISAMBIGUATE_ESCAPE_CODES` conditionally when the terminal reports support and pop it cleanly on teardown.
- **Fallback Rename Keys**: Bind `F2` and `n` in addition to `Shift+Enter` to enter `EditName`.
- **OS-Aware Legends**: Render `⌥h`/`⇧Enter` on macOS and `Alt+h`/`F2/n` elsewhere.

## Risks / Trade-offs

- Terminals without Kitty protocol support still require `F2` or `n` for renaming keys.
