# k8shh

Interactive Kubernetes **secret editor** in your terminal, built in Rust with [Ratatui](https://ratatui.rs/), [Crossterm](https://docs.rs/crossterm), [kube-rs](https://kube.rs/), and [Tokio](https://tokio.rs/).

It treats a Secret's `data` keys as an application's environment variables: pick a context → namespace → secret, then edit each `NAME = VALUE` pair. Large/JSON values can be opened in a fullscreen modal, pretty-printed, and edited. Saving shows a diff and writes back **only the changed keys** via a merge patch.

## Install (Homebrew)

Releases ship prebuilt native binaries for macOS (Apple Silicon & Intel) and Linux (x86_64). Once a release is published:

```sh
brew tap qw3r/k8shh https://github.com/qw3r/k8shh
brew install k8shh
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

Browse list: `↑/↓` or `j/k` move · `PgUp/PgDn` · `Home/End` · `Enter` open value editor · `n` edit name · `v` inline-edit value · `a` add · `d` delete · `s` save · `r` reload · `x` reset · `Tab` switch panes · `q` quit.

Value modal — view: `e` edit · `p` pretty (JSON) · `m` minify (JSON) · `↑/↓` scroll · `Esc` close. Edit: type freely · arrows move the cursor · `Enter` newline · `Esc` back to view.

Save confirm: `y`/`Enter` to apply · `n`/`Esc` to cancel.

## Safety

- Nothing is written to the cluster until you confirm the diff on **Save**.
- Only changed/added/removed keys are patched (`stringData` for upserts, `data: { key: null }` for deletes); other keys are left untouched.
- Non-UTF8 (binary) secret values are shown read-only to avoid corrupting them.

## Releasing

Releases are built by GitHub Actions (`.github/workflows/release.yml`) on `v*` tag pushes. It compiles release binaries for `aarch64-apple-darwin`, `x86_64-apple-darwin`, and `x86_64-unknown-linux-gnu`, packages `.tar.gz` + `.sha256` artifacts, creates a **draft** GitHub release, and updates `Formula/k8shh.rb` on the default branch.

To cut a release:

1. Bump `version` in `Cargo.toml` and commit.
2. Tag and push:
   ```sh
   git tag vX.Y.Z
   git push --follow-tags
   ```
3. Review and publish the draft release on GitHub to make `brew install` live.
