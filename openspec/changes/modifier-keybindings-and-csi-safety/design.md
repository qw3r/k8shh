# Design

## Context

When a terminal sends ANSI CSI escape sequences—such as Down Arrow (`ESC [ B`), Home (`ESC [ H`), or any arrow/Home/End key (`ESC [ <final>`)—high key-repeat rates or latency spikes can cause the parser to split the sequence. The trailing byte (`B`, `H`, `[`, etc.) can then arrive as a standalone key event. In `k8shh`, `Browse` mode and `BackupModal` previously listened for bare `B`, `H`, and `[`, making accidental modal openings and mode switches reproducible simply by holding an arrow key.

Rather than forcing every common action onto hard-to-remember `Ctrl`/`Alt` chords, this design adopts a **k9s-style `:` (colon) which-key action menu (`Mode::ActionMenu`)**, an interactive **Resize mode (`Mode::Resize`)**, and **simple ANSI-safe direct keys** for frequent list operations.

## Goals / Non-Goals

**Goals:**
- Eliminate all ANSI split escape sequence traps (`B`, `H`, `[`, `]`) in `Browse` mode and `BackupModal`.
- Provide a discoverable, floating bottom which-key menu via `:` (`Mode::ActionMenu`) with five logical groups (`f`, `s`, `b`, `e`, `v`).
- Move column resizing into an explicit interactive mode (`Mode::Resize`, entered via `: v r`) with clear visual feedback.
- Keep Reload intentionally non-direct (`: s r` only) to prevent accidental cluster reloads from discarding/conflicting with mental context.
- Keep frequent safe operations one keypress away in `Browse` (`Ctrl+S`, `Ctrl+T`, `Ctrl+U`, `Ctrl+R`, `b`, `a`, `d`, `Delete`/`Backspace`, `v`, `y`, `n`/`F2`/`Shift+Enter`, `/`, `?`, `Alt+h`/`Alt+H`/`˙`, `:`).
- Guard all bare letter handlers in `Browse` with `!CONTROL && !ALT`.

**Non-Goals:**
- Changing in-modal single-key shortcuts that do not share `ESC [ X` navigation traps (e.g., `e`, `p`, `m`, `x`, `y` inside `ValueModal`; `r`, `R`, `v`, `y` inside `BackupModal`; `y`/`n`/`Space`/`r` inside `ConfirmSave`). Only bare `B` in `BackupModal` is removed because it directly shares the `ESC [ B` trap (`Alt+Shift+B` / `ı` is kept).
- Changing cursor movement or navigation keys (`↑↓←→`, `PgUp/PgDn`, `Home/End`, `Tab`, `Enter`, `Shift+Enter`, `F2`, `Esc`).
- Altering save safety invariants, export/import formats, or CLI flags.

## Decisions

### 1. `:` (Colon) Which-Key Action Menu (`Mode::ActionMenu`)

Pressing `:` in `Browse` mode (when `!CONTROL && !ALT`) opens a floating bottom popup framed cleanly above the status bar.
- In top-level menu state: pressing a group key (`f`, `s`, `b`, `e`, `v`) enters that group; `Esc` cancels back to `Browse`; `Bksp` also cancels from top-level (or goes back when inside a group).
- Inside a group state: `Bksp` returns to the top-level menu; `Esc` cancels directly back to `Browse`; pressing a subcommand key runs the action immediately and transitions to the target mode (or back to `Browse`).

| Group | Key | Label / Action | Notes |
| --- | --- | --- | --- |
| **`f` File** | `e` | Export secret (JSON / `.env`) | Opens `ExportModal` |
| | `i` | Import secret (JSON / `.env`) | Opens `ImportModal` |
| **`s` Secret / Cluster** | `s` | Save changes (review diff & patch) | Also `Ctrl+S` |
| | `r` | Reload from cluster | **Subcommand only — NO dedicated shortcut** |
| | `x` | Reset local edits | Opens discard/reset flow |
| | `d` | Diff selected key | Also `d` |
| | `u` | Undo | Also `Ctrl+U` |
| | `R` | Redo | Also `Ctrl+R` |
| **`b` Backups / History** | `k` | History for selected key | Also `b` |
| | `a` | All backups for loaded secret | Replaces bare `B` trap |
| **`e` Entry** | `a` | Add new secret entry | Also `a` |
| | `n` | Rename selected key | Also `n` / `F2` / `Shift+Enter` |
| | `y` | Copy selected value (OSC 52) | Also `y` |
| | `v` | View value in modal | Also `v` |
| | `d` | Delete selected entry | Also `Delete` / `Backspace` |
| **`v` View & Display** | `m` | Cycle masking | Also `Alt+h` / `Alt+H` / `˙` (replaces bare `H`) |
| | `t` | Theme selector | Also `Ctrl+T` |
| | `r` | Enter Resize mode | Enters `Mode::Resize` (replaces bare `[`/`]`) |
| | `?` | Help cheatsheet | Also `?` |

### 2. Interactive Resize Mode (`Mode::Resize`)

Entered via `: v r` (`ActionMenu` → `v` → `r`).
- Displays a clear resize bar/indicator in the status bar/overlay (e.g., `RESIZE` badge + `←/→ or h/l resize · Enter/Esc done`).
- `←` / `h` shrinks the `NAME` column width (within minimum column bounds).
- `→` / `l` grows the `NAME` column width (within minimum column bounds).
- `Enter` or `Esc` exits `Mode::Resize` back to `Browse`.
- No bare `[` or `]` bindings exist in `Browse` mode.

### 3. Direct Keys in List / Browse View

All bare letter keys in `Browse` mode are guarded with `!key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)`.

| Action | Direct Binding(s) | Action Menu | Notes |
| --- | --- | --- | --- |
| Open Action Menu | `:` | — | Opens `Mode::ActionMenu` |
| Quit | `Ctrl+Q` / `Ctrl+C` | — | Unchanged |
| Save (diff & confirm) | `Ctrl+S` | `: s s` | Works in raw mode with `IXON` disabled by crossterm |
| Reload from cluster | *(none)* | `: s r` | **Subcommand only — NO dedicated shortcut** |
| Reset local edits | *(none)* | `: s x` | Via Action Menu |
| Theme selector | `Ctrl+T` | `: v t` | Global outside text-editing modes; replaces bare `T`/`t` |
| Undo / Redo | `Ctrl+U` / `Ctrl+R` | `: s u` / `: s R` | Unchanged direct bindings |
| Key history (backups) | `b` (lowercase) | `: b k` | Safe from `ESC [ B` trap (uppercase `B` removed) |
| Overall backups | *(none — toolbar button ok)* | `: b a` | Bare `B` removed in `Browse` and `BackupModal` (`BackupModal` keeps `Alt+Shift+B` / `ı`) |
| Add new entry | `a` | `: e a` | Safe bare lowercase list key |
| Diff selected key | `d` | `: s d` | Safe bare lowercase list key |
| Delete selected entry | `Delete` / `Backspace` | `: e d` | Fast & undoable via `Ctrl+U` |
| View value in modal | `v` | `: e v` | Safe bare lowercase list key |
| Copy value (OSC 52) | `y` | `: e y` | Safe bare lowercase list key |
| Rename selected key | `n` / `F2` / `Shift+Enter` | `: e n` | Safe bare lowercase list key + standard keys |
| Export secret | *(none)* | `: f e` | Via Action Menu |
| Import secret | *(none)* | `: f i` | Via Action Menu |
| Cycle masking | `Alt+h` / `Alt+H` / `˙` | `: v m` | Bare `H` removed (`ESC [ H` trap) |
| Filter / search | `/` | — | Unchanged |
| Help cheatsheet | `?` | `: v ?` | Unchanged |
| Resize columns | *(none)* | `: v r` | Enters `Mode::Resize`; bare `[` / `]` removed |
| Navigation | `↑`/`↓`/`j`/`k`, `←`/`→`/`h`/`l`, `PgUp`/`PgDn`/`Home`/`End`, `Tab`, `Enter`, `Shift+Enter`/`F2`, `Esc` | — | Unchanged; bare letters guarded with `!CONTROL && !ALT` |

### 4. ANSI CSI Safety

- Removing bare `B` (`ESC [ B`), `H` (`ESC [ H`), and `[` / `]` (`ESC [ ...`) eliminates the exact single-byte payloads emitted by Down Arrow, Home, and the CSI introducer.
- Removing bare uppercase `E`, `I`, `T` (and bare `t`, `s`, `r`, `x`) further reduces accidental triggers from stray bytes.
- Keeping lowercase safe keys (`b`, `a`, `d`, `v`, `y`, `n`) provides crisp single-key ergonomics without overlapping CSI arrow/Home/End final bytes (`A`, `B`, `C`, `D`, `F`, `H`).
- Guarding all bare letters (`h`, `j`, `k`, `l`, `b`, `a`, `d`, `v`, `y`, `n`) with `!CONTROL && !ALT` guarantees `Alt+h` / `Ctrl+*` chords never leak into bare-letter handlers.
- Note on `Ctrl+S`: `crossterm` disables terminal `IXON` software flow control when entering raw mode, so `Ctrl+S` arrives cleanly as a key event instead of freezing the terminal with XOFF.

### 5. `BackupModal` Scope Switch

In `src/components/backup_modal.rs`, bare `B` is removed to prevent the `ESC [ B` split-escape trap while navigating the backup list. Switching from `Key` scope to `Overall` scope remains bound to `Alt+Shift+B` (and macOS `ı`).

## Risks / Trade-offs

- **Extra keypress for infrequent actions**: Export (`: f e`), Import (`: f i`), Reload (`: s r`), Reset (`: s x`), Overall backups (`: b a`), and Resize (`: v r`) require 3 keypresses. Mitigation: the floating which-key popup displays every available key immediately, and frequent list actions remain 1 keypress.
- **Accidental `Delete`/`Backspace` deletes**: Users pressing `Backspace` on a list row delete immediately. Mitigation: deletion is non-destructive locally and immediately undoable with `Ctrl+U` (or `: s u`), and never writes to the cluster until Save (`Ctrl+S` / `: s s`).
- **Two-stage Escape in Action Menu**: Users inside a group might press `Bksp` to go back or `Esc` to cancel completely. Mitigation: the popup footer clearly shows `Bksp back · Esc cancel`.
- **Resizing inside `Mode::Resize`**: Users unfamiliar with modal resize might look for `[`/`]`. Mitigation: `: v r` is prominently shown in the `v` View & Display menu and Help cheatsheet, and `Mode::Resize` displays an unmistakable resize bar.
