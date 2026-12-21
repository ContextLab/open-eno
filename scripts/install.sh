#!/usr/bin/env bash
# Build the open-eno Mac app from source and put it in the Applications folder.
#
# Safe to run again: each step looks at what is already there. A second run brings the
# source up to date, builds what changed and replaces the installed app.
#
#   OPEN_ENO_HOME   where the source is kept        (default: ~/.open-eno)
#   OPEN_ENO_REF    the branch or tag to build      (default: main)
#   OPEN_ENO_APPS   where the app is put            (default: /Applications)
#
# It never asks for an administrator password: an account that may not write to the
# Applications folder is told so, and can name another folder with OPEN_ENO_APPS. It needs the network to fetch the source,
# the Rust toolchain if there is none, and the Rust packages the app is built from.
set -euo pipefail

REPO="https://github.com/ContextLab/open-eno.git"
TAURI_CLI="2.13.1"
HOME_DIR="${OPEN_ENO_HOME:-$HOME/.open-eno}"
REF="${OPEN_ENO_REF:-main}"
APPS="${OPEN_ENO_APPS:-/Applications}"
SRC="$HOME_DIR/src"

say() { printf '\n==> %s\n' "$*"; }
stop() { printf '\nopen-eno install: %s\n' "$*" >&2; exit 1; }

[ "$(uname -s)" = "Darwin" ] || stop "this version is for macOS only."

# The compiler and git come with Apple's command line tools. Installing them shows a system
# window, so it is left to the person.
xcode-select -p >/dev/null 2>&1 || stop "Apple's command line tools are missing. Run 'xcode-select --install', then run this again."
command -v git >/dev/null 2>&1 || stop "git was not found."

# Looked at before the long build, not after it.
mkdir -p "$APPS" 2>/dev/null || true
[ -d "$APPS" ] && [ -w "$APPS" ] || stop "this account may not write to $APPS. Set OPEN_ENO_APPS to a folder of your own (for example \"\$HOME/Applications\") and run this again."

# Rust, from rustup's own installer, only when there is no cargo.
if ! command -v cargo >/dev/null 2>&1 && [ -x "$HOME/.cargo/bin/cargo" ]; then
  export PATH="$HOME/.cargo/bin:$PATH"
fi
if ! command -v cargo >/dev/null 2>&1; then
  say "Installing the Rust toolchain with rustup"
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
  export PATH="$HOME/.cargo/bin:$PATH"
fi
command -v cargo >/dev/null 2>&1 || stop "cargo was not found after installing Rust."

# The source: cloned the first time, brought up to date afterwards.
if [ -d "$SRC/.git" ]; then
  say "Updating the source in $SRC"
  git -C "$SRC" fetch --quiet --tags origin
else
  [ -e "$SRC" ] && stop "$SRC exists and is not a checkout of open-eno. Move it away or set OPEN_ENO_HOME."
  say "Fetching the source into $SRC"
  mkdir -p "$HOME_DIR"
  git clone --quiet "$REPO" "$SRC"
fi
if [ -n "$(git -C "$SRC" status --porcelain)" ]; then
  stop "$SRC has changes of your own. Commit or remove them, or set OPEN_ENO_HOME to another folder."
fi
git -C "$SRC" checkout --quiet "$REF"
# A branch is moved to where the remote has it; a tag or a commit stays where it is.
if git -C "$SRC" show-ref --verify --quiet "refs/remotes/origin/$REF"; then
  git -C "$SRC" merge --quiet --ff-only "origin/$REF"
fi

# The build tool, at the version the app was built and tested with.
if [ "$(cargo tauri --version 2>/dev/null)" != "tauri-cli $TAURI_CLI" ]; then
  say "Installing tauri-cli $TAURI_CLI"
  cargo install tauri-cli --version "$TAURI_CLI" --locked
fi

say "Building the app (several minutes the first time)"
(cd "$SRC/app/src-tauri" && cargo tauri build --bundles app)
BUILT="$SRC/app/src-tauri/target/release/bundle/macos/open-eno.app"
[ -d "$BUILT" ] || stop "the build ended without $BUILT."

say "Putting the app in $APPS"
rm -rf "$APPS/open-eno.app.new"
cp -R "$BUILT" "$APPS/open-eno.app.new"
rm -rf "$APPS/open-eno.app"
mv "$APPS/open-eno.app.new" "$APPS/open-eno.app"

say "Done: $APPS/open-eno.app ($(git -C "$SRC" rev-parse --short HEAD))"
printf 'Open it from the Finder, or with:  open "%s/open-eno.app"\n' "$APPS"
