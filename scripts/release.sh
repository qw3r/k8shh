#!/usr/bin/env bash
set -euo pipefail

repo_root="$(git rev-parse --show-toplevel)"
cd "$repo_root"

die() {
  echo "error: $*" >&2
  exit 1
}

warn() {
  echo "warning: $*" >&2
}

read_cargo_version() {
  awk '
    /^\[package\]$/ { in_pkg = 1; next }
    /^\[/ { in_pkg = 0 }
    in_pkg && /^version *=/ {
      sub(/^[^"]*"/, "")
      sub(/".*$/, "")
      print
      exit
    }
  ' Cargo.toml
}

is_semver() {
  [[ "$1" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
}

compute_next_version() {
  local current="$1"
  local spec="$2"
  local major minor patch
  IFS='.' read -r major minor patch <<< "$current"

  case "$spec" in
    patch)
      echo "${major}.${minor}.$((patch + 1))"
      ;;
    minor)
      echo "${major}.$((minor + 1)).0"
      ;;
    major)
      echo "$((major + 1)).0.0"
      ;;
    *)
      if is_semver "$spec"; then
        echo "$spec"
      else
        die "invalid version bump '${spec}' (expected patch, minor, major, or X.Y.Z)"
      fi
      ;;
  esac
}

update_cargo_toml_version() {
  local new_version="$1"
  local tmp
  tmp="$(mktemp "${TMPDIR:-/tmp}/Cargo.toml.XXXXXX")"
  awk -v new_ver="$new_version" '
    /^\[package\]$/ { in_pkg = 1; print; next }
    /^\[/ { in_pkg = 0; print; next }
    in_pkg && !done && /^version *=/ {
      print "version = \"" new_ver "\""
      done = 1
      next
    }
    { print }
    END {
      if (!done) exit 1
    }
  ' Cargo.toml > "$tmp" || { rm -f "$tmp"; die "failed to update [package].version in Cargo.toml"; }
  mv "$tmp" Cargo.toml
}

check_clean_tree() {
  local dry_run="$1"
  if [[ -n "$(git status --porcelain)" ]]; then
    if [[ "$dry_run" == "true" ]]; then
      warn "working tree has uncommitted changes (real run would abort)"
    else
      die "working tree is dirty; commit or stash changes before releasing"
    fi
  fi
}

cmd_help() {
  cat <<'EOF'
Usage:
  mise run release:bump <patch|minor|major|X.Y.Z> [--dry-run]
  mise run release:tag [--dry-run]

Two-step release flow (safe with branch protection on main):
  1. release:bump  Creates chore/release-vX.Y.Z from up-to-date origin/main,
                   updates Cargo.toml and Cargo.lock, runs fmt/clippy/test,
                   commits, pushes the branch, and opens a PR targeting main.
                   Does NOT touch Formula/k8shh.rb or packaging/arch/PKGBUILD.
  2. release:tag   After the release PR is merged, fetches origin --tags,
                   verifies main is up to date and vX.Y.Z does not exist,
                   runs tests, creates lightweight tag vX.Y.Z, and pushes
                   only the tag to trigger release.yml.

After release.yml finishes, publish the draft GitHub Release to trigger
update-packaging.yml (which updates Formula/k8shh.rb and packaging/arch/PKGBUILD).
EOF
}

cmd_bump() {
  local spec=""
  local dry_run="false"

  while [[ $# -gt 0 ]]; do
    case "$1" in
      --dry-run)
        dry_run="true"
        shift
        ;;
      -h|--help)
        cmd_help
        exit 0
        ;;
      -*)
        die "unknown option for release:bump: $1"
        ;;
      *)
        if [[ -n "$spec" ]]; then
          die "unexpected extra argument: $1"
        fi
        spec="$1"
        shift
        ;;
    esac
  done

  if [[ -z "$spec" ]]; then
    die "missing bump target (expected patch, minor, major, or X.Y.Z)"
  fi

  local current_ver next_ver branch tag
  current_ver="$(read_cargo_version)"
  is_semver "$current_ver" || die "could not parse X.Y.Z version from Cargo.toml (got '${current_ver}')"

  next_ver="$(compute_next_version "$current_ver" "$spec")"
  if [[ "$next_ver" == "$current_ver" ]]; then
    die "next version (${next_ver}) matches current Cargo.toml version"
  fi

  branch="chore/release-v${next_ver}"
  tag="v${next_ver}"

  check_clean_tree "$dry_run"

  if [[ "$dry_run" == "true" ]]; then
    local current_branch
    current_branch="$(git branch --show-current)"
    if [[ "$current_branch" != "main" ]]; then
      warn "current branch is '${current_branch}', not 'main' (real run checks out and fast-forwards main)"
    fi
    if git show-ref --verify --quiet "refs/heads/${branch}"; then
      warn "branch '${branch}' already exists locally (real run would abort)"
    fi
    if git show-ref --verify --quiet "refs/tags/${tag}"; then
      warn "tag '${tag}' already exists locally"
    fi

    cat <<EOF
[dry-run] release:bump ${spec}
  current version : ${current_ver}
  next version    : ${next_ver}
  branch          : ${branch}
  commit message  : chore(release): v${next_ver}
  PR base         : main
  planned steps:
    1. git fetch origin && git checkout main && git pull --ff-only origin main
    2. git checkout -b ${branch}
    3. Update Cargo.toml [package].version -> ${next_ver}
    4. cargo check --quiet (refresh Cargo.lock)
    5. Verify Formula/k8shh.rb and packaging/arch/PKGBUILD are untouched
    6. cargo fmt --check
    7. cargo clippy --locked --all-targets -- -D warnings
    8. cargo test --locked --quiet
    9. git add Cargo.toml Cargo.lock && git commit -m "chore(release): v${next_ver}"
   10. git push -u origin ${branch}
   11. gh pr create --base main --head ${branch} --title "chore(release): v${next_ver}"
  no files or git state were modified.
EOF
    return 0
  fi

  echo "Fetching origin and syncing main..."
  git fetch origin
  git checkout main
  git pull --ff-only origin main

  if git show-ref --verify --quiet "refs/heads/${branch}"; then
    die "local branch '${branch}' already exists"
  fi
  if [[ -n "$(git ls-remote --heads origin "refs/heads/${branch}")" ]]; then
    die "remote branch 'origin/${branch}' already exists"
  fi

  current_ver="$(read_cargo_version)"
  is_semver "$current_ver" || die "could not parse X.Y.Z version from Cargo.toml (got '${current_ver}')"
  next_ver="$(compute_next_version "$current_ver" "$spec")"
  if [[ "$next_ver" == "$current_ver" ]]; then
    die "next version (${next_ver}) matches current Cargo.toml version"
  fi
  branch="chore/release-v${next_ver}"

  echo "Creating branch ${branch} (${current_ver} -> ${next_ver})..."
  git checkout -b "$branch"

  echo "Updating Cargo.toml to ${next_ver}..."
  update_cargo_toml_version "$next_ver"

  echo "Refreshing Cargo.lock..."
  cargo check --quiet

  echo "Running checks (fmt, clippy, test)..."
  cargo fmt --check
  cargo clippy --locked --all-targets -- -D warnings
  cargo test --locked --quiet

  echo "Committing and pushing ${branch}..."
  git add Cargo.toml Cargo.lock
  git commit -m "chore(release): v${next_ver}"
  git push -u origin "$branch"

  echo "Opening pull request targeting main..."
  gh pr create \
    --base main \
    --head "$branch" \
    --title "chore(release): v${next_ver}" \
    --body "Bump version from \`${current_ver}\` to \`${next_ver}\`.

Note: \`Formula/k8shh.rb\` and \`packaging/arch/PKGBUILD\` are intentionally left untouched; \`update-packaging.yml\` updates them after the GitHub Release is published.

After this PR merges, run:
\`\`\`sh
mise run release:tag
\`\`\`"
}

cmd_tag() {
  local dry_run="false"

  while [[ $# -gt 0 ]]; do
    case "$1" in
      --dry-run)
        dry_run="true"
        shift
        ;;
      -h|--help)
        cmd_help
        exit 0
        ;;
      *)
        die "unknown argument for release:tag: $1"
        ;;
    esac
  done

  local version tag current_branch local_exists remote_check
  version="$(read_cargo_version)"
  is_semver "$version" || die "could not parse X.Y.Z version from Cargo.toml (got '${version}')"
  tag="v${version}"

  check_clean_tree "$dry_run"

  if [[ "$dry_run" == "true" ]]; then
    current_branch="$(git branch --show-current)"
    local_exists="no"
    if git rev-parse -q --verify "refs/tags/${tag}" >/dev/null; then
      local_exists="yes"
      warn "tag '${tag}' already exists locally (real run would abort)"
    fi
    if [[ "$current_branch" != "main" ]]; then
      warn "current branch is '${current_branch}', not 'main' (real run checks out and fast-forwards main)"
    fi

    cat <<EOF
[dry-run] release:tag
  current branch  : ${current_branch}
  Cargo.toml ver  : ${version}
  tag             : ${tag} (lightweight)
  exists locally  : ${local_exists}
  remote check    : skipped in --dry-run (real run fetches origin --tags and checks ls-remote)
  planned steps:
    1. git fetch origin --tags
    2. git checkout main && git pull --ff-only origin main
    3. Verify ${tag} does not exist locally or on origin
    4. cargo test --locked --quiet
    5. git tag ${tag}
    6. git push origin ${tag}  (pushes only the tag, never main)
  reminder:
    After release.yml creates the draft release for ${tag}, publish it to
    trigger update-packaging.yml (Homebrew formula & Arch PKGBUILD PR).
  no files, tags, or git state were modified.
EOF
    return 0
  fi

  echo "Fetching origin and tags..."
  git fetch origin --tags
  git checkout main
  git pull --ff-only origin main

  current_branch="$(git branch --show-current)"
  if [[ "$current_branch" != "main" ]]; then
    die "expected to be on 'main', got '${current_branch}'"
  fi

  version="$(read_cargo_version)"
  is_semver "$version" || die "could not parse X.Y.Z version from Cargo.toml (got '${version}')"
  tag="v${version}"

  if git rev-parse -q --verify "refs/tags/${tag}" >/dev/null; then
    die "tag '${tag}' already exists locally"
  fi
  remote_check="$(git ls-remote --tags origin "refs/tags/${tag}")"
  if [[ -n "$remote_check" ]]; then
    die "tag '${tag}' already exists on origin"
  fi

  echo "Running tests on main (${version})..."
  cargo test --locked --quiet

  echo "Creating lightweight tag ${tag} on main and pushing only the tag..."
  git tag "$tag"
  git push origin "$tag"

  cat <<EOF

Pushed tag ${tag} to origin.
Next step: once the 'release' GitHub Actions workflow finishes and creates the
draft release for ${tag}, publish it in GitHub to trigger 'update-packaging.yml'
(which opens a PR updating Formula/k8shh.rb and packaging/arch/PKGBUILD).
EOF
}

if [[ $# -lt 1 ]]; then
  cmd_help
  exit 1
fi

subcommand="$1"
shift

case "$subcommand" in
  bump)
    cmd_bump "$@"
    ;;
  tag)
    cmd_tag "$@"
    ;;
  help|-h|--help)
    cmd_help
    ;;
  *)
    die "unknown subcommand '${subcommand}' (expected bump, tag, or help)"
    ;;
esac
