# Design

## Context

When a terminal sends ANSI CSI escape sequences—such as Down Arrow (`ESC [ B`), Home (`ESC [ H`), or any arrow/Home/End key (`ESC [ <final>`)—high key-repeat rates or latency spikes can cause the parser to split the sequence. The trailing byte (`B`, `H`, `[`, etc.) can then arrive as a standalone key event. In `k8shh`, `Browse` mode and `BackupModal` previously listened for bare `B`, `H`, and `[`, making accidental modal openings and mode switches reproducible simply by holding an arrow key.

This design migrates all `Browse` action shortcuts to `Ctrl` or `Alt` modifiers while honoring terminal/readline and macOS OS/Cocoa conventions.

## Goals / Non-Goals

**Goals:**
- Eliminate all ANSI split escape sequence traps (`B`, `H`, `[`) in `Browse` mode and `BackupModal`.
- Require `Ctrl` or `Alt` for all `Browse` actions (except `/` filter, `?` help, `<`/`>` column resize, and navigation keys).
- Provide macOS Option-character fallbacks (`⌥s`=`ß`, `⌥r`=`®`, `⌥b`=`∫`, `⌥⇧B`=`ı`, `⌥h`=`˙`, `⌥a`=`å`, `⌥d`=`∂`, `⌥v`=`√`) so shortcuts work whether Option-as-Meta is enabled or disabled.
- Guard vim navigation (`h`/`j`/`k`/`l`) with `!CONTROL && !ALT`.
- Respect shell/readline/terminal builtins and macOS OS/Cocoa builtins.

**Non-Goals:**
- Changing in-modal single-key shortcuts that do not share `ESC [ X` navigation traps (e.g., `e`, `p`, `m`, `x`, `y` inside `ValueModal`; `r`, `R`, `v`, `y` inside `BackupModal`; `y`/`n`/`Space`/`r` inside `ConfirmSave`). Only `B` in `BackupModal` is changed because it directly shares the `ESC [ B` trap.
- Changing cursor movement or navigation keys (`↑↓←→`, `PgUp/PgDn`, `Home/End`, `Tab`, `Enter`, `Shift+Enter`, `F2`, `Esc`).
- Altering save safety invariants, export/import formats, or CLI flags.

## Decisions

### 1. Approved `Browse` Keymap

| Action | New Binding(s) | macOS Option Fallback | Replaces | Rationale |
| --- | --- | --- | --- | --- |
| Quit | `Ctrl+Q` / `Ctrl+C` | — | (unchanged) | Existing standard quit bindings. |
| Undo / Redo (list) | `Ctrl+U` / `Ctrl+R` | — | (unchanged) | Existing list undo/redo bindings. |
| Delete entry | `Ctrl+D` | — | (unchanged) | Existing delete binding. |
| Open theme selector | `Ctrl+T` | — | `T` / `t` | Global shortcut outside text-editing modes; free of readline/terminal conflicts. |
| Copy value (OSC 52) | `Ctrl+Y` | — | `y` | Free of conflict in `Browse` mode. |
| View value (read-only) | `Ctrl+V` | `Alt+v` / `√` | `v` | `Alt+v`/`√` fallback covers terminals that intercept `Ctrl+V` as `lnext`. |
| Reset local edits | `Ctrl+X` | — | `x` | Free of conflict in `Browse` mode. |
| Export secret | `Ctrl+O` | — | `E` | Avoids `Ctrl+E` (end-of-line) and `⌥e` (macOS dead key). |
| Import secret | `Ctrl+G` | — | `I` | Avoids `Ctrl+I`/`Tab` (`0x09`) and `⌥i` (macOS dead key). |
| Save (diff & confirm) | `Alt+s` | `ß` | `s` | Avoids `Ctrl+S` (XOFF terminal flow control). |
| Reload secret | `Alt+r` | `®` | `r` | Avoids `Ctrl+R` (already Redo). |
| Key backups | `Alt+b` | `∫` | `b` | Avoids `Ctrl+B` (readline backward-char). |
| Overall backups | `Alt+Shift+B` | `ı` | `B` (also in `backup_modal.rs`) | Eliminates `ESC [ B` trap in both `Browse` and `BackupModal`. |
| Cycle masking | `Alt+h` | `˙` | `H` (drop bare `H`) | Eliminates `ESC [ H` trap; avoids `Ctrl+H` (Backspace `0x08`). |
| Add new entry | `Alt+a` | `å` | `a` | Avoids `Ctrl+A` (beginning-of-line). |
| Edit key name inline | `Shift+Enter` / `F2` / `Alt+n` | — | `n` | `Shift+Enter`/`F2` are primary since `⌥n` is a macOS dead key; avoids `Ctrl+N` (next-line). |
| View key diff | `Alt+d` | `∂` | `d` | Avoids `Ctrl+D` (already Delete entry). |
| Resize NAME column | `Alt+[` / `Alt+]` (or `<` / `>`) | — | `[` (drop bare `[`) | Eliminates `ESC [` prefix trap; avoids `Ctrl+[` (`Esc`). |
| Filter / search | `/` | — | (unchanged) | Safe from `ESC [ X` sequences. |
| Help cheatsheet | `?` | — | (unchanged) | Safe from `ESC [ X` sequences. |
| Navigation | `↑↓←→`, `PgUp/PgDn`, `Home/End`, `Tab`, `Enter`, `Shift+Enter`, `F2`, `Esc` | — | (unchanged) | Standard navigation; vim `h/j/k/l` guarded with `!CONTROL && !ALT`. |

Bare `b` in `Browse` `Toolbar` focus is also removed so `Alt+Shift+B` (`ı`) is the single shortcut for overall backups.

### 2. Reserved Builtins & Dead Keys

We intentionally avoid:
- **Shell / readline / terminal builtins**: `Ctrl+A`, `Ctrl+E`, `Ctrl+B`, `Ctrl+F`, `Ctrl+P`, `Ctrl+N`, `Ctrl+K`, `Ctrl+U` (already Undo in `k8shh`), `Ctrl+W`, `Ctrl+R` (already Redo in `k8shh`), `Ctrl+C` (Quit), `Ctrl+Z`, `Ctrl+S` (XOFF), `Ctrl+Q` (Quit), `Ctrl+I` (`Tab`, `0x09`), `Ctrl+M` (`Enter`, `0x0D`), `Ctrl+J` (`LF`, `0x0A`), `Ctrl+H` (`Backspace`, `0x08`), `Ctrl+[` (`Esc`, `0x1B`), `Ctrl+\` (`SIGQUIT`).
- **macOS OS / Cocoa builtins**: `Ctrl+Space` (input source switch), `Ctrl+Arrow` (Mission Control / Spaces), Cocoa text keys (`Ctrl+A/E/B/F/N/P/K/D`), and `Option` dead keys (`⌥e`, `⌥i`, `⌥u`, `⌥n`, ``⌥` ``) when Option-as-Meta is disabled.

### 3. ANSI CSI Safety

- Removing bare `B` (`ESC [ B`), `H` (`ESC [ H`), and `[` (`ESC [ ...`) eliminates the exact single-byte payloads emitted by Down Arrow, Home, and the CSI introducer.
- Removing all other bare letter triggers (`E`, `I`, `T`, `t`, `s`, `r`, `b`, `a`, `n`, `d`, `v`, `y`, `x`) ensures no split CSI final byte (`A`–`Z`, `a`–`z`) can invoke a `Browse` action.
- Guarding vim `h`/`j`/`k`/`l` with `!key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)` ensures `Alt+h` (cycle masking) never accidentally moves toolbar focus left.

### 4. Matching Helper & Modularity

In `src/app.rs` (and shared helper where `backup_modal.rs` matches `Alt+Shift+B`), match `Alt+<ch>` cleanly with case sensitivity where required:
- Lowercase `Alt+<ch>`: matches `KeyCode::Char(c)` (lowercase or uppercase when `ALT` is set and `SHIFT` is not required) plus the macOS Option character fallback (e.g., `KeyCode::Char('ß')` for `Alt+s`).
- `Alt+Shift+B`: matches `KeyCode::Char('B')` with `ALT` (or `KeyCode::Char('b')` with `ALT | SHIFT`) or macOS `KeyCode::Char('ı')`.
- `Alt+h`: matches `KeyCode::Char('h' | 'H')` with `ALT` and without `SHIFT` (or `KeyCode::Char('˙')`).
- `Ctrl+V`: matches `KeyCode::Char('v' | 'V')` with `CONTROL`, with fallback `Alt+v` (`ALT`) or `√`.

Wait: for `Alt+b` vs `Alt+Shift+B`, check `SHIFT` explicitly:
- `Alt+Shift+B` (`Overall` backups) MUST be checked before `Alt+b` (`Key` backups), matching `(Char('B') && ALT) || (Char('b') && ALT && SHIFT) || Char('ı')`.
- `Alt+b` (`Key` backups) matches `Char('b') && ALT && !SHIFT` or `Char('∫')`.
That guarantees `Alt+Shift+B` never falls through to `Alt+b`.

### 5. `crossterm` Note

`main` is already on `crossterm` `0.29.0` (`8bbbf81`), and `k8shh` already enables Kitty keyboard enhancement (`DISAMBIGUATE_ESCAPE_CODES`) when supported and ignores `KeyEventKind::Release`. That helps on modern terminals, while removing bare `B`/`H`/`[` guarantees safety even on legacy terminals without Kitty keyboard protocol support.

## Risks / Trade-offs

- **Muscle memory**: Users accustomed to bare `s`, `r`, `b`, `B`, `H`, `E`, `I`, `T`, `a`, `d`, `v`, `y`, `x`, `n`, `[` must adopt `Ctrl`/`Alt` modifiers. Mitigation: update the status bar legend, `Help` modal, and error messages (e.g., HTTP 409 reload hint).
- **Terminal `Ctrl+V` interception**: Some terminals treat `Ctrl+V` as `lnext` (literal next character). Mitigation: `Alt+v` / `√` is supported as a fallback for `View` mode.
- **macOS `Option` dead key `⌥n`**: `⌥n` is a dead key on US macOS layouts when Option-as-Meta is disabled. Mitigation: `Shift+Enter` and `F2` are documented as primary bindings for inline key rename, with `Alt+n` as an additional binding for Linux/Option-as-Meta users.
- **Linux/macOS `Alt+[` in terminals without Kitty protocol**: `ESC [` is the CSI introducer; in legacy terminals sending `Alt+[` emits `ESC ESC [` or `ESC [`. Mitigation: `<` and `>` remain supported for resizing the `NAME` column in all terminals.
