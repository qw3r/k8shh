# k8shh

Interactive Kubernetes **secret editor** in your terminal, built in Rust with [Ratatui](https://ratatui.rs/), [Crossterm](https://docs.rs/crossterm), [kube-rs](https://kube.rs/), and [Tokio](https://tokio.rs/).

It treats a Secret's `data` keys as an application's environment variables: pick a context → namespace → secret, then edit each `NAME = VALUE` pair. Large/JSON values can be opened in a fullscreen modal, pretty-printed, and edited. Saving shows a diff and writes back **only the changed keys** via a merge patch.

## Install

Releases ship prebuilt native binaries for **macOS** (Apple Silicon & Intel) and **Linux** (x86_64: `.deb`, Arch `.pkg.tar.zst` / `PKGBUILD`, and `.tar.gz`).

### macOS & Linux (Homebrew)

```sh
brew tap qw3r/k8shh https://github.com/qw3r/k8shh
brew install k8shh
```

### Ubuntu / Debian (`.deb`)

Download the `.deb` package from the [Releases](https://github.com/qw3r/k8shh/releases) page and install it with `apt`:

```sh
sudo apt install ./k8shh_<version>_amd64.deb
```

### Arch Linux (`.pkg.tar.zst` or `PKGBUILD`)

Download the `.pkg.tar.zst` package from the [Releases](https://github.com/qw3r/k8shh/releases) page and install it with `pacman`:

```sh
sudo pacman -U k8shh-<version>-1-x86_64.pkg.tar.zst
```

Or build and install from [`packaging/arch/PKGBUILD`](packaging/arch/PKGBUILD) (or the `PKGBUILD` attached to each release):

```sh
cd packaging/arch && makepkg -si
```

### Generic Linux (`.tar.gz`)

```sh
tar -xzf k8shh-<version>-x86_64-unknown-linux-gnu.tar.gz
sudo install -m 755 k8shh-<version>-x86_64-unknown-linux-gnu/k8shh /usr/local/bin/k8shh
```

## Requirements

- A working `kubectl` context (this app reads your default kubeconfig — the same `$KUBECONFIG` / `~/.kube/config` that kubectl uses). No cluster credentials are stored by this tool.
- Rust toolchain (managed via [mise](https://mise.jdx.dev) or `rustup`) if building from source.

## Getting started

```sh
mise install        # installs stable Rust (from mise.toml)
mise run dev        # cargo run
```

Other tasks:

```sh
mise run start          # cargo run (alias of dev)
mise run typecheck      # cargo check
mise run build          # cargo build
mise run build:release  # cargo build --release
mise run test           # cargo test
mise run lint           # cargo clippy --all-targets
mise run fmt            # cargo fmt
```

You can also run Cargo directly (`cargo run`, `cargo test`, `cargo clippy --all-targets`, `cargo fmt`).

## Keybindings

- **Browse list**: `↑/↓` or `j/k` move (`↑` at top returns to toolbar, `↓` in toolbar enters list) · `PgUp/PgDn` · `Home/End` · `Enter` edit value (opens JSON/multiline in editor modal, inline otherwise) · `v` view value · `Shift+Enter` / `F2` / `n` edit key name · `a` add · `Ctrl+d` delete · `d` diff selected key · `y` copy value · `b`/`B` backups (key / overall) · `/` search · `Ctrl+u`/`Ctrl+r` undo/redo · `Alt+h` (`⌥h` on macOS) / `H` cycle secret masking · `s` save · `r` reload · `x` reset · `Tab` switch panes · `?` help · `Ctrl+q` quit.
- **Value modal**: View: `e` edit · `p`/`m` pretty/minify JSON · `y` copy · `↑/↓` scroll · `Esc` close. Edit: type freely · `Alt+f` (`⌥f` on macOS) toggle JSON format · `Ctrl+u`/`Ctrl+r` undo/redo · `Esc` commit & return to origin (validates JSON first).
- **Save confirm**: `↑/↓` scroll diff · `y`/`Enter` apply · `n`/`Esc` cancel.

> **Linux terminal note**: `k8shh` enables Kitty keyboard enhancement (`DISAMBIGUATE_ESCAPE_CODES`) when supported and accepts `KeyEventKind::Repeat` events. On terminals that do not distinguish `Shift+Enter` (such as VTE/GNOME Terminal, xterm, or tmux), use `F2` or `n` to edit a key name.

## Safety

- Nothing is written to the cluster until you confirm the diff on **Save**.
- Only changed/added/removed keys are patched (`stringData` for upserts, `data: { key: null }` for deletes); other keys are left untouched.
- Non-UTF8 (binary) secret values are shown read-only to avoid corrupting them.

## Releasing

Releases are built by GitHub Actions (`.github/workflows/release.yml`) on `v*` tag pushes. It compiles release binaries for `aarch64-apple-darwin`, `x86_64-apple-darwin`, and `x86_64-unknown-linux-gnu`, packages `.tar.gz`, Debian/Ubuntu `.deb`, and Arch Linux `.pkg.tar.zst` + `PKGBUILD` (with `.sha256` checksums), creates a **draft** GitHub release, and updates `Formula/k8shh.rb` and `packaging/arch/PKGBUILD` on the default branch.

To cut a release:

1. Bump `version` in `Cargo.toml` and commit.
2. Tag and push:
   ```sh
   git tag vX.Y.Z
   git push --follow-tags
   ```
3. Review and publish the draft release on GitHub to make `brew install` live.
