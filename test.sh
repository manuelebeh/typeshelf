#!/usr/bin/env bash
# Runs what CI checks on this system, except activating a real font, which changes the fonts of the session.
# Prints only what fails; exits 0 when all is well, 1 when a check fails, 2 when it cannot run.
# Changes nothing in the repository, apart from build caches.
set -u
cd "$(dirname "$0")" || exit 2
[ -x node_modules/.bin/tsc ] || { echo "test.sh: run npm ci first" >&2; exit 2; }
command -v cargo >/dev/null || { echo "test.sh: cargo not found" >&2; exit 2; }

# With a template: without one, macOS ignores TMPDIR, which a sandbox may impose. Not named after the app: it
# skips the fonts of folders called typeshelf…, and a test would fail.
work=$(mktemp -d "${TMPDIR:-/tmp}/checks.XXXXXX") || exit 2
trap 'rm -rf "$work"' EXIT
mkdir "$work/failed" "$work/tmp"

check() { # name, command…
  local name=$1
  shift
  "$@" >"$work/$name.log" 2>&1 || touch "$work/failed/$name"
}

build() { node_modules/.bin/tsc --noEmit && node_modules/.bin/vite build --logLevel warn --outDir "$work/dist"; }

# Each plugin carries copies of plugins/shared: compares them with fresh ones, made aside.
plugin_copies() {
  mkdir "$work/sync" && cp -R package.json plugins "$work/sync/" || return 1
  (cd "$work/sync" && npm run --silent plugins:sync) || return 1
  diff -rq -x .DS_Store plugins "$work/sync/plugins" || { echo "Run: npm run plugins:sync"; return 1; }
}

plugin_syntax() {
  local status=0 file
  for file in plugins/shared/*.js plugins/*/index.js plugins/figma/code.js plugins/sketch/Typeshelf.sketchplugin/Contents/Sketch/*.js; do
    node --check "$file" || status=1
  done
  return $status
}

in_rust() { (cd src-tauri && "$@"); }
# The tests leave folders in the temporary directory: give them one that goes away.
rust_tests() { in_rust env TMPDIR="$work/tmp" cargo test --quiet; }

check build build &
check translations node tools/check-i18n.mjs &
check commands node tools/check-commands.mjs &
check hooks node --test tools/hooks/block-commands.test.mjs &
check plugin-copies plugin_copies &
check plugin-syntax plugin_syntax &
check rust-format in_rust cargo fmt --check &
# One after the other: they share the build directory.
check rust-lint in_rust cargo clippy --quiet --all-targets -- -D warnings
check rust-tests rust_tests
wait

[ -n "${TYPESHELF_TEST_FONTS:-}" ] || echo "note: the end-to-end test did not run, TYPESHELF_TEST_FONTS is not set" >&2

status=0
for failure in "$work"/failed/*; do
  [ -e "$failure" ] || continue
  name=$(basename "$failure")
  printf '\n=== %s failed\n' "$name"
  tail -n 60 "$work/$name.log"
  status=1
done
exit $status
