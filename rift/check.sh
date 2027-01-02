#!/bin/sh
# Test what you changed since main. `rift/check.sh artwork` runs one group,
# `rift/check.sh all` everything. GitHub runs the rest on the pull request.
set -eu
cd "$(dirname "$0")"

# Always the whole workspace: with -p, Cargo builds the dependencies again
# with other features.
rust() { cargo test --locked --workspace "$@"; }
interface() {
  [ -d ui/node_modules ] || npm --prefix ui ci
  npm --prefix ui test
  (cd ui && npx tsc --noEmit)
}

case "${1-}" in
  "") ;;
  all) cargo fmt --check; rust; interface; exit ;;
  ui) interface; exit ;;
  *) rust --test "$1"; exit ;;
esac

base=$(git merge-base HEAD origin/main)
files=$( (git diff --name-only --relative "$base"; git ls-files --others --exclude-standard) | sort -u)
groups=""
for file in $files; do
  case "$file" in
    Cargo.*|crates/core/Cargo.toml|desktop/Cargo.toml) groups="$groups everything" ;;
    crates/core/tests/*.rs) groups="$groups $(basename "$file" .rs)" ;;
    crates/core/src/emulators/*) groups="$groups emulators" ;;
    crates/core/src/ports/*|crates/core/src/native.rs|crates/core/src/saves.rs) groups="$groups ports" ;;
    crates/core/src/projects/*) groups="$groups projects" ;;
    crates/core/src/covers.rs|crates/core/src/portraits.rs|crates/core/src/lookup.rs|crates/core/src/gamedb.rs|crates/core/src/pictures.rs|crates/core/src/iidb.rs|crates/core/src/catalogue.rs|crates/core/src/artwork.rs)
      groups="$groups artwork" ;;
    crates/core/src/engine/ports.rs) groups="$groups ports engine" ;;
    crates/core/src/engine/projects.rs) groups="$groups projects engine" ;;
    crates/core/*) groups="$groups engine" ;;
    catalogue/*) groups="$groups projects" ;;
    desktop/*) groups="$groups desktop" ;;
    ui/*) groups="$groups ui" ;;
  esac
done
groups=$(printf '%s\n' $groups | sort -u)
[ -n "$groups" ] || { echo "Nothing in rift/ changed."; exit; }
echo "Testing:" $groups

tests=""
everything=""
for group in $groups; do
  case "$group" in
    ui) interface ;;
    desktop) tests="$tests --bin rift" ;;
    everything) everything=1 ;;
    # The unit tests take a second, and most modules have some.
    *) tests="$tests --lib --test $group" ;;
  esac
done
if [ -n "$tests$everything" ]; then
  cargo fmt --check
  if [ -n "$everything" ]; then
    rust
  else
    # --lib may be given once.
    case "$tests" in *--lib*) tests="--lib $(echo "$tests" | sed 's/ --lib//g')" ;; esac
    rust $tests
  fi
fi
